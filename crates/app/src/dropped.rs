//! Files dropped on the window: each is read and checked as the game's start checks it, asked about on the title,
//! and copied into its folder. A drop during a run waits for the title.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use last_harvest_game::{Dropped, Fate, Game, Inside, MAP_EXTENSION};
use last_harvest_pack::{self as pack, Pak, card::Kind};

use crate::{log, pak, samples};

/// The most files kept waiting, and the biggest one read.
const MOST: usize = 32;
const MAX_BYTES: u64 = 128 << 20;

/// Where each sort of file goes.
pub struct Folders {
    pub mods: PathBuf,
    pub enemies: PathBuf,
    pub players: PathBuf,
    pub props: PathBuf,
    pub maps: PathBuf,
}

impl Folders {
    pub fn find() -> Option<Self> {
        Some(Self {
            mods: pak::mods_folder()?,
            enemies: pak::cards_folder()?,
            players: pak::players_folder()?,
            props: pak::props_folder()?,
            maps: pak::maps_folder()?,
        })
    }
}

/// A file that may be copied, and where to.
struct Put {
    to: PathBuf,
    bytes: Vec<u8>,
    name: String,
    key: Option<String>,
}

/// What a file turned out to be, before its folder is looked at.
struct Found {
    name: String,
    inside: Vec<(Inside, usize)>,
    folder: PathBuf,
    /// The file name it goes by.
    file: String,
    key: Option<String>,
}

#[derive(Default)]
pub struct Drops {
    waiting: VecDeque<PathBuf>,
    asked: Option<Put>,
}

impl Drops {
    pub fn take(&mut self, path: PathBuf) {
        if self.waiting.len() < MOST {
            self.waiting.push_back(path);
        }
    }

    /// Acts on the player's answer, and asks about the next file once the title can.
    pub fn advance(&mut self, game: &mut Game) {
        if let Some(yes) = game.take_dropped_answer()
            && let Some(put) = self.asked.take().filter(|_| yes)
        {
            match write(&put) {
                Ok(()) => {
                    log!("dropped: added {}", put.to.display());
                    game.dropped_added(&put.name, put.key.as_deref());
                }
                Err(e) => {
                    log!("dropped: {}: {e}", put.to.display());
                    game.offer_dropped(refused(&put.to, format!("It couldn't be copied: {e}")));
                }
            }
        }
        if !self.waiting.is_empty()
            && game.takes_dropped()
            && let Some(folders) = Folders::find()
            && let Some(path) = self.waiting.pop_front()
        {
            let (dropped, put) = look(&path, &folders);
            if let Fate::Refused(why) = &dropped.fate {
                log!("dropped: {}: {why}", dropped.file);
            }
            self.asked = put;
            game.offer_dropped(dropped);
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn refused(path: &Path, why: String) -> Dropped {
    let file = file_name(path);
    // The readers put the file's name first, which the page already shows.
    let why = why.strip_prefix(&format!("{file}: ")).unwrap_or(&why);
    Dropped {
        name: String::new(),
        inside: Vec::new(),
        fate: Fate::Refused(why.to_string()),
        file,
    }
}

/// Writes beside the target first, so a full disk leaves no half file for the next start to read.
fn write(put: &Put) -> std::io::Result<()> {
    if let Some(dir) = put.to.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut part = put.to.clone().into_os_string();
    part.push(".part");
    std::fs::write(&part, &put.bytes)
        .and_then(|()| std::fs::rename(&part, &put.to))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(&part);
        })
}

fn look(path: &Path, folders: &Folders) -> (Dropped, Option<Put>) {
    let (found, bytes) = match read(path).and_then(|b| Ok((find(path, &b, folders)?, b))) {
        Ok(f) => f,
        Err(why) => return (refused(path, why), None),
    };
    let old = already(&found);
    let fate = match &old {
        Some((_, was)) if *was == bytes => Fate::Already,
        Some((file, _)) => Fate::Replaces(file.clone()),
        None => Fate::New,
    };
    let to = found
        .folder
        .join(old.map_or_else(|| found.file.clone(), |(file, _)| file));
    let put = (fate != Fate::Already).then(|| Put {
        to,
        bytes,
        name: found.name.clone(),
        key: found.key,
    });
    let dropped = Dropped {
        file: file_name(path),
        name: found.name,
        inside: found.inside,
        fate,
    };
    (dropped, put)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let about = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !about.is_file() {
        return Err("It's a folder. Drop the files in it instead.".into());
    }
    if about.len() > MAX_BYTES {
        return Err("It's too big.".into());
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

/// A name for a new file, from what its author called it: `Thanksgiving (1).pak` holds `thanksgiving`.
fn plain(id: &str, extension: &str) -> Result<String, String> {
    match last_harvest_game::pack_key(id) {
        key if key.is_empty() => Err("It has no name the game can use.".into()),
        key => Ok(format!("{key}{extension}")),
    }
}

fn find(path: &Path, bytes: &[u8], folders: &Folders) -> Result<Found, String> {
    let file = file_name(path);
    let lower = file.to_lowercase();
    if lower.ends_with(".pak") {
        return find_pack(&file, bytes, &folders.mods);
    }
    if lower.ends_with(MAP_EXTENSION) {
        let text = String::from_utf8(bytes.to_vec()).map_err(|_| "It isn't text.")?;
        let map = last_harvest_game::check_map_on_any_farm(&file, text)?;
        return Ok(Found {
            name: map.name,
            inside: vec![(Inside::Maps, 1)],
            folder: folders.maps.clone(),
            file,
            key: None,
        });
    }
    if lower.ends_with(".png") {
        return find_picture(&file, bytes, folders);
    }
    Err(format!(
        "It isn't a mod pack (.pak), a card or prop (.png), or a map ({MAP_EXTENSION})."
    ))
}

/// A card or a prop, by what its PNG holds, as a browser renames a second download `grim.enemy (1).png`.
fn find_picture(file: &str, bytes: &[u8], folders: &Folders) -> Result<Found, String> {
    let of = |id: &str, name: String, inside, folder: &Path, extension: &str| {
        Ok(Found {
            name,
            inside: vec![(inside, 1)],
            folder: folder.to_path_buf(),
            file: if file.ends_with(extension) {
                file.to_string()
            } else {
                plain(id, extension)?
            },
            key: None,
        })
    };
    let named = Kind::of(file);
    let mut why = None;
    for kind in [Kind::Enemy, Kind::Player] {
        let card = match pack::card::read_as(kind, file, bytes) {
            Ok(c) => c,
            Err(e) => {
                if named == Some(kind) {
                    why = Some(e);
                }
                continue;
            }
        };
        return if kind == Kind::Enemy {
            let f = last_harvest_game::card_fields(&card.text)?;
            let folder = &folders.enemies;
            of(
                &f.id,
                f.name.show().to_string(),
                Inside::Enemies,
                folder,
                kind.extension(),
            )
        } else {
            let f = last_harvest_game::player_fields(&card.text)?;
            let folder = &folders.players;
            of(
                &f.id,
                f.name.show().to_string(),
                Inside::Players,
                folder,
                kind.extension(),
            )
        };
    }
    let extension = pack::prop::EXTENSION;
    match pack::prop::read(file, bytes) {
        Ok(prop) => {
            let id = last_harvest_game::prop_fields(&prop.text)?.id;
            of(&id, id.clone(), Inside::Props, &folders.props, extension)
        }
        Err(e) if file.ends_with(extension) => Err(e),
        Err(_) => Err(why.unwrap_or_else(|| {
            "It's a plain picture. Make it a card or a prop in the card editor first.".into()
        })),
    }
}

fn find_pack(file: &str, bytes: &[u8], folder: &Path) -> Result<Found, String> {
    let mut mods = pak::read_mod(Pak::read(std::io::Cursor::new(bytes)))?;
    if mods.version().is_some() && mods.id().is_none() {
        return Err("It's the game's own data, not a mod pack.".into());
    }
    let (id, name) = (
        mods.id().map(String::from),
        mods.name()
            .map(String::from)
            .or(mods.id().map(String::from)),
    );
    let stem = file[..file.len() - ".pak".len()].to_string();
    let key = pak::pack_id(&mods);
    let count = |mods: &mut Pak, dir: &str, reads: &dyn Fn(&str, &[u8]) -> bool| {
        let files = mods.take_dir(dir);
        files.iter().filter(|(name, b)| reads(name, b)).count()
    };
    let card = |kind: Kind| {
        move |name: &str, b: &[u8]| {
            name.ends_with(kind.extension()) && pack::card::read_as(kind, name, b).is_ok()
        }
    };
    let inside = [
        (
            Inside::Enemies,
            count(&mut mods, pack::ENEMY_CARDS, &card(Kind::Enemy)),
        ),
        (
            Inside::Players,
            count(&mut mods, pack::PLAYER_CARDS, &card(Kind::Player)),
        ),
        (
            Inside::Props,
            count(&mut mods, pack::PROPS, &|name, b| {
                pack::prop::read(name, b).is_ok()
            }),
        ),
        (
            Inside::Maps,
            count(&mut mods, pack::MAPS, &|name, _| {
                name.ends_with(MAP_EXTENSION)
            }),
        ),
        (
            Inside::Farms,
            mods.farms().iter().filter(|f| f.is_ok()).count(),
        ),
        (
            Inside::Sprites,
            mods.sprites().iter().filter(|s| s.is_ok()).count(),
        ),
        (Inside::Sounds, mods.names(pack::SOUNDS).len()),
        (
            Inside::Tables,
            mods.paths()
                .iter()
                .filter(|p| p.starts_with(pack::ADD) || last_harvest_game::TABLES.contains(p))
                .count(),
        ),
    ];
    let inside: Vec<_> = inside.into_iter().filter(|(_, n)| *n > 0).collect();
    if inside.is_empty()
        && [pack::FONT, pack::ATLAS]
            .iter()
            .all(|f| mods.get(f).is_none())
    {
        return Err("There's nothing in it the game can read.".into());
    }
    let called = id.as_deref().filter(|_| key.is_some()).unwrap_or(&stem);
    Ok(Found {
        name: name.unwrap_or_else(|| stem.clone()),
        inside,
        folder: folder.to_path_buf(),
        file: plain(called, ".pak")?,
        key: key.or_else(|| Some(last_harvest_game::pack_key(&stem))),
    })
}

/// The file in the folder that is this one, by its name or, for a pack, its id; and what it holds.
fn already(found: &Found) -> Option<(String, Vec<u8>)> {
    let extension = found.file.find('.').map_or("", |at| &found.file[at..]);
    let files = samples::read_files(&found.folder, &[extension]);
    let same_id = |bytes: &[u8]| {
        extension == ".pak"
            && Pak::read(std::io::Cursor::new(bytes))
                .ok()
                .and_then(|p| pak::pack_id(&p))
                .is_some_and(|id| Some(id) == found.key)
    };
    files
        .into_iter()
        .find(|(name, bytes)| *name == found.file || same_id(bytes))
}
