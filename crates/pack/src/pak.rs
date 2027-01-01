//! Reading and writing packs.

use std::collections::HashMap;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use last_harvest_game::data::Origin;
use last_harvest_game::detail::Detail;
use last_harvest_game::{Words, art, drawable, languages};

use crate::card::Kind;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

pub const FORMAT: u32 = 1;
/// The most a pack's file, and a whole pack, can hold once unpacked.
const MAX_FILE: u64 = 32 << 20;
const MAX_PACK: u64 = 128 << 20;
/// The most files a pack read from a folder can hold, and the deepest they may lie.
const MAX_FOLDER_FILES: usize = 4096;
const MAX_FOLDER_DEPTH: usize = 4;
/// Most characters in where content says it comes from.
const FROM_MAX: usize = 40;
pub const MANIFEST: &str = "manifest.toml";
pub const ATLAS: &str = "art/atlas.rgba";
pub const FONT: &str = "fonts/AtkinsonHyperlegible-Regular.ttf";
pub const POWERUPS: &str = "powerups.txt";
pub const ENEMIES: &str = "enemies.txt";
pub const PROPS_TABLE: &str = "props.txt";
pub const TUNING: &str = "tuning.txt";
pub const EFFECTS: &str = "effects.txt";
pub const GROUND: &str = "ground.txt";
pub const FARM: &str = "farm.txt";
pub const STRINGS: &str = "strings.txt";
/// A pack's own farms: `farms/<id>.txt` and `farms/<id>.ground.txt`.
pub const FARMS: &str = last_harvest_game::FARM_DIR;
pub const SOUNDS: &str = "sounds/";
pub const ENEMY_CARDS: &str = "enemies/";
pub const PLAYER_CARDS: &str = "players/";
/// Changes to the game's own sprites: `sprites/<NAME>/0.png`, `1.png` and so on, `stand.txt`, `clear.txt`,
/// `depth.txt`, `outline.txt`, `top.png`, `back0.png`, `back1.png` and so on, and `detail.txt`.
pub const SPRITES: &str = "sprites/";
pub const STAND_FILE: &str = "stand.txt";
pub const DEPTH_FILE: &str = "depth.txt";
pub const OUTLINE_FILE: &str = "outline.txt";
/// A sprite's Top strip, which its `depth.txt` colors its depth from.
pub const TOP_FILE: &str = "top.png";
/// What a sprite's frame `k` shows from behind.
pub fn back_file(k: usize) -> String {
    format!("back{k}.png")
}

/// The frame a file is the back of, if it is one.
pub fn back_of(file: &str) -> Option<usize> {
    let k = file.strip_prefix("back")?.strip_suffix(".png")?;
    let k = k.parse().ok()?;
    (back_file(k) == file).then_some(k)
}

pub const CLEAR_FILE: &str = "clear.txt";
/// How finely a sprite's pictures are drawn; a pack's folder without one is on the older grid.
pub const DETAIL_FILE: &str = last_harvest_game::detail::FILE;
/// Sections a mod adds to the table of the same name, such as `add/powerups.txt`.
pub const ADD: &str = "add/";

/// The manifest of a mod pack named `id`.
pub fn mod_manifest(id: &str) -> String {
    format!("id = \"{id}\"\nversion = \"1\"\nformat = {FORMAT}\n")
}

/// The manifest of a mod pack `id` that the game's menu lists as `name`.
pub fn named_mod_manifest(id: &str, name: &str) -> String {
    versioned_mod_manifest(id, name, "1")
}

/// `named_mod_manifest` for a pack at `version`.
pub fn versioned_mod_manifest(id: &str, name: &str, version: &str) -> String {
    let plain = |text: &str| {
        let text: String = text
            .chars()
            .filter(|c| !matches!(c, '"' | '#') && !c.is_control())
            .collect();
        text.trim().to_string()
    };
    format!(
        "id = \"{id}\"\nname = \"{}\"\nversion = \"{}\"\nformat = {FORMAT}\n",
        plain(name),
        plain(version)
    )
}

/// The release a base pack is built for: `LAST_HARVEST_VERSION` when the packer was built, else `dev`.
pub const VERSION: &str = match option_env!("LAST_HARVEST_VERSION") {
    Some(v) if !v.is_empty() => v,
    _ => "dev",
};

/// The manifest of the base pack built for this binary.
pub fn manifest() -> String {
    format!(
        "id = \"game_data\"\nversion = \"{}\"\nformat = {FORMAT}\n\n[atlas]\nwidth = {}\nheight = {}\nhash = \"{:016x}\"\n",
        VERSION,
        art::ATLAS_W,
        art::ATLAS_H,
        art::ART_HASH,
    )
}

/// Media that deflate would barely shrink, only slow down.
fn stored(path: &str) -> bool {
    [".ogg", ".png", ".wav"]
        .iter()
        .any(|ext| path.ends_with(ext))
}

/// Writes `files` in the order given, with fixed timestamps so the same files give the same bytes.
pub fn write(out: impl Write + Seek, files: &[(String, Vec<u8>)]) -> zip::result::ZipResult<()> {
    let mut zip = ZipWriter::new(out);
    for (path, bytes) in files {
        let method = if stored(path) {
            CompressionMethod::Stored
        } else {
            CompressionMethod::Deflated
        };
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .last_modified_time(DateTime::default())
            .unix_permissions(0o644);
        zip.start_file(path, options)?;
        zip.write_all(bytes)?;
    }
    zip.finish()?;
    Ok(())
}

fn too_big(name: &str, max_file: u64, max_all: u64) -> String {
    format!(
        "{name} makes the pack bigger than the game reads: {} MB a file, {} MB in all",
        max_file >> 20,
        max_all >> 20
    )
}

/// Unpacks every file, none over `max_file` and no more than `max_all` together.
pub(crate) fn unzip(
    r: impl Read + Seek,
    max_file: u64,
    max_all: u64,
) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut zip = ZipArchive::new(r).map_err(|e| e.to_string())?;
    let mut files = HashMap::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        total = total.saturating_add(entry.size());
        if entry.size() > max_file || total > max_all {
            return Err(too_big(&name, max_file, max_all));
        }
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        // A pack may come from anyone: read no more than a file declares, whatever its data would unpack to.
        let declared = entry.size();
        (&mut entry)
            .take(declared)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{name}: {e}"))?;
        files.insert(name, bytes);
    }
    Ok(files)
}

/// Where a pack can be read again.
#[derive(Clone)]
pub enum Home {
    /// The pack's file, or its folder unzipped.
    At(PathBuf),
    BuiltIn(&'static [u8]),
}

impl Home {
    /// The one file `path` of the pack, or None once it's gone.
    pub fn read(&self, path: &str) -> Option<Vec<u8>> {
        fn unzip_one(r: impl Read + Seek, path: &str) -> Option<Vec<u8>> {
            let mut zip = ZipArchive::new(r).ok()?;
            let entry = zip.by_name(path).ok()?;
            read_most(entry)
        }
        fn read_most(r: impl Read) -> Option<Vec<u8>> {
            let mut bytes = Vec::new();
            r.take(MAX_FILE + 1).read_to_end(&mut bytes).ok()?;
            (bytes.len() as u64 <= MAX_FILE).then_some(bytes)
        }
        match self {
            Home::At(dir) if dir.is_dir() => read_most(std::fs::File::open(dir.join(path)).ok()?),
            Home::At(file) => unzip_one(std::fs::File::open(file).ok()?, path),
            Home::BuiltIn(bytes) => unzip_one(std::io::Cursor::new(bytes), path),
        }
    }
}

/// A pack read into memory, its files by path.
#[derive(Clone)]
pub struct Pak {
    files: HashMap<String, Vec<u8>>,
    home: Option<Home>,
}

impl Pak {
    pub fn open(path: &Path) -> Result<Self, String> {
        let pak = Self::read(std::fs::File::open(path).map_err(|e| e.to_string())?)?;
        Ok(pak.with_home(Home::At(path.into())))
    }

    /// This pack, to be read again from `home`.
    pub fn with_home(self, home: Home) -> Self {
        Self {
            home: Some(home),
            ..self
        }
    }

    pub fn home(&self) -> Option<&Home> {
        self.home.as_ref()
    }

    /// Reads every file and checks the manifest: its format, and that an atlas was built for this binary's sprite layout.
    pub fn read(r: impl Read + Seek) -> Result<Self, String> {
        Self::of(unzip(r, MAX_FILE, MAX_PACK)?)
    }

    /// A mod pack left unzipped: `dir` holds what the pack would. Its hidden files are passed over, and a link is
    /// refused, so nothing outside `dir` is read.
    pub fn read_folder(dir: &Path) -> Result<Self, String> {
        let mut files = HashMap::new();
        let mut total = 0;
        let home = Home::At(dir.into());
        let mut dirs = vec![(dir.to_path_buf(), String::new(), 1)];
        while let Some((dir, under, depth)) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                let name = entry.file_name();
                let name = name.to_str().ok_or("a file's name is not UTF-8")?;
                if name.starts_with('.') {
                    continue;
                }
                let path = format!("{under}{name}");
                // Not following links, unlike `Path::metadata`.
                let kind = entry.file_type().map_err(|e| format!("{path}: {e}"))?;
                if kind.is_dir() {
                    if depth >= MAX_FOLDER_DEPTH {
                        return Err(format!("{path} lies deeper than a pack's folders go"));
                    }
                    dirs.push((entry.path(), format!("{path}/"), depth + 1));
                    continue;
                }
                if !kind.is_file() {
                    return Err(format!("{path} is not a plain file"));
                }
                if files.len() >= MAX_FOLDER_FILES {
                    return Err(format!("it holds more than {MAX_FOLDER_FILES} files"));
                }
                let mut bytes = Vec::new();
                std::fs::File::open(entry.path())
                    .and_then(|f| f.take(MAX_FILE + 1).read_to_end(&mut bytes))
                    .map_err(|e| format!("{path}: {e}"))?;
                total += bytes.len() as u64;
                if bytes.len() as u64 > MAX_FILE || total > MAX_PACK {
                    return Err(too_big(&path, MAX_FILE, MAX_PACK));
                }
                files.insert(path, bytes);
            }
        }
        Ok(Self::of(files)?.with_home(home))
    }

    pub(crate) fn of(files: HashMap<String, Vec<u8>>) -> Result<Self, String> {
        let text = files.get(MANIFEST).ok_or("no manifest.toml")?;
        let text = std::str::from_utf8(text).map_err(|_| "manifest.toml is not UTF-8")?;
        let format = value(text, "", "format")
            .and_then(|v| v.parse::<u32>().ok())
            .ok_or("manifest.toml has no format")?;
        if format != FORMAT {
            return Err(format!(
                "format {format}, but this build reads format {FORMAT}"
            ));
        }
        if files.contains_key(ATLAS)
            && value(text, "atlas", "hash") != Some(&format!("{:016x}", art::ART_HASH))
        {
            return Err("its atlas was built for a different build of the game".into());
        }
        Ok(Self { files, home: None })
    }

    /// A mod made of `files` by their paths in it, such as the card editor's work, held in memory.
    pub fn from_files(files: Vec<(String, Vec<u8>)>) -> Self {
        Self {
            files: files.into_iter().collect(),
            home: None,
        }
    }

    /// No files, for mods to lay over when there's no base pack.
    pub fn empty() -> Self {
        Self {
            files: HashMap::new(),
            home: None,
        }
    }

    /// Lays a mod over this pack, all but its manifest; on an error only its `add/` sections are left out.
    pub fn overlay(&mut self, mut top: Pak) -> Result<(), String> {
        top.files.remove(MANIFEST);
        for (name, _) in art::ALL {
            self.drop_other_detail(name, &top);
        }
        let (add, files) = top.files.into_iter().partition(|(p, _)| p.starts_with(ADD));
        self.files.extend(files);
        self.add_sections(add)
    }

    /// Drops this pack's pictures of a sprite that `top` draws at another detail, since a folder has only one.
    fn drop_other_detail(&mut self, name: &str, top: &Pak) {
        let dir = format!("{SPRITES}{name}/");
        let picture = |p: &str| p.starts_with(&dir) && p.ends_with(".png");
        let detail = |pak: &Pak| match pak.files.get(&format!("{dir}{DETAIL_FILE}")) {
            Some(b) => Detail::parse(&String::from_utf8_lossy(b)).ok(),
            None => Some(last_harvest_game::untagged_detail(name)),
        };
        if top.files.keys().any(|p| picture(p)) && detail(self) != detail(top) {
            self.files
                .retain(|p, _| !picture(p) && *p != format!("{dir}{DETAIL_FILE}"));
        }
    }

    fn add_sections(&mut self, add: HashMap<String, Vec<u8>>) -> Result<(), String> {
        let mut add: Vec<(String, Vec<u8>)> = add.into_iter().collect();
        sort_by_name(&mut add);
        let mut tables = HashMap::new();
        for (path, sections) in &add {
            let file = &path[ADD.len()..];
            let own = self.get(file).map_or(Ok(None), |b| {
                std::str::from_utf8(b)
                    .map(Some)
                    .map_err(|_| format!("{file} is not UTF-8"))
            })?;
            let base = own
                .or(last_harvest_game::built_in_table(file))
                .unwrap_or_default();
            let sections =
                std::str::from_utf8(sections).map_err(|_| format!("{path} is not UTF-8"))?;
            let whole = last_harvest_game::table_with(file, base, sections)
                .map_err(|e| format!("{path}: {e}"))?;
            tables.insert(file.to_string(), whole.into_bytes());
        }
        if tables.contains_key(POWERUPS) || tables.contains_key(EFFECTS) {
            let table = |file: &str| {
                let own = tables.get(file).map(Vec::as_slice).or(self.get(file));
                own.and_then(|b| std::str::from_utf8(b).ok())
                    .or(last_harvest_game::built_in_table(file))
                    .unwrap_or_default()
            };
            last_harvest_game::check_effect_names(table(POWERUPS), table(EFFECTS))?;
            last_harvest_game::check_shot_names(table(ENEMIES), table(EFFECTS))?;
        }
        self.files.extend(tables);
        Ok(())
    }

    /// The paths the game reads nothing from, such as a card with a misspelt ending.
    pub fn unread(&self) -> Vec<&str> {
        let read = |path: &str| {
            let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (d, n));
            let ends = |exts: &[&str]| exts.iter().any(|e| name.ends_with(e));
            match dir {
                "" => path == MANIFEST || last_harvest_game::TABLES.contains(&path),
                "art" | "fonts" => [ATLAS, FONT].contains(&path),
                "add" => last_harvest_game::ADDABLE.contains(&name),
                "enemies" => ends(&[Kind::Enemy.extension()]),
                "players" => ends(&[Kind::Player.extension()]),
                "props" => ends(&[crate::prop::EXTENSION]),
                "maps" => ends(&[last_harvest_game::MAP_EXTENSION]),
                "sounds" => ends(&[".ogg", ".wav"]),
                "farms" => last_harvest_game::farm_of_file(path).is_some(),
                _ => path.starts_with(SPRITES),
            }
        };
        self.paths().into_iter().filter(|p| !read(p)).collect()
    }

    /// Whether a mod may change what a night plays. Only sounds, texts, the font and the atlas's pixels can't: a sprite
    /// or a card also sets sizes, and may bring rules.
    pub fn changes_play(&self) -> bool {
        let unread = self.unread();
        self.paths().into_iter().any(|p| {
            ![MANIFEST, STRINGS, FONT, ATLAS].contains(&p)
                && !p.starts_with(SOUNDS)
                && !unread.contains(&p)
        })
    }

    /// Whether a mod's files that replace the game's own would read: its atlas the right size, its tables UTF-8 that
    /// parse.
    pub fn check_mod(&self) -> Result<(), String> {
        if self
            .get(ATLAS)
            .is_some_and(|a| a.len() != (art::ATLAS_W * art::ATLAS_H * 4) as usize)
        {
            return Err("its atlas is the wrong size for this build".into());
        }
        if let Some((_, e)) = self.unread_tables().into_iter().next() {
            return Err(e);
        }
        let mut tables = Pak::empty();
        for (path, bytes) in &self.files {
            if path.starts_with(ADD) || last_harvest_game::TABLES.contains(&path.as_str()) {
                tables.files.insert(path.clone(), bytes.clone());
            }
        }
        let mut laid = Pak::empty();
        laid.overlay(tables)?;
        if let Some((_, e)) = laid.table_problems().into_iter().next() {
            return Err(e);
        }
        self.farms()
            .into_iter()
            .find_map(Result::err)
            .map_or(Ok(()), Err)
    }

    /// The pack's own farms, by id, each one or why it won't read. Reads none of the game's data.
    pub fn farms(&self) -> Vec<Result<last_harvest_game::data::FarmFile, String>> {
        let mut paths: Vec<&str> = self
            .files
            .keys()
            .map(String::as_str)
            .filter(|p| p.strip_prefix(FARMS).is_some_and(|n| !n.contains('/')))
            .collect();
        paths.sort_unstable();
        let mut ids: Vec<Result<&str, String>> = paths.iter().map(|p| last_harvest_game::farm_of_file(p).map(|(id, _)| id).ok_or_else(|| format!("{p}: a farm's files are farms/<id>.txt and farms/<id>{}, its id 1 to {} of a-z, 0-9 and _", last_harvest_game::FARM_GROUND_END, last_harvest_game::FARM_ID_MAX))).collect();
        ids.dedup();
        let text = |path: String| -> Result<Option<String>, String> {
            let Some(bytes) = self.get(&path) else {
                return Ok(None);
            };
            let text =
                String::from_utf8(bytes.to_vec()).map_err(|_| format!("{path} is not UTF-8"))?;
            last_harvest_game::check_table(&path, &text)?;
            Ok(Some(text))
        };
        ids.into_iter()
            .map(|id| {
                let id = id?;
                let (farm, ground) = (
                    text(last_harvest_game::farm_file(id, false))?,
                    text(last_harvest_game::farm_file(id, true))?,
                );
                Ok(last_harvest_game::data::FarmFile {
                    id: id.to_string(),
                    farm,
                    ground,
                })
            })
            .collect()
    }

    /// The pack's changes to the game's own sprites, by name, each one or why it won't read. Reads none of the game's
    /// data.
    pub fn sprites(&self) -> Vec<Result<last_harvest_game::data::SpriteFiles, String>> {
        let mut names: Vec<&str> = self
            .files
            .keys()
            .filter_map(|p| Some(p.strip_prefix(SPRITES)?.split_once('/')?.0))
            .collect();
        names.sort_unstable();
        names.dedup();
        names.into_iter().map(|name| self.sprite(name)).collect()
    }

    fn sprite(&self, name: &str) -> Result<last_harvest_game::data::SpriteFiles, String> {
        let dir = format!("{SPRITES}{name}/");
        let Some((_, arts)) = art::ALL.iter().find(|(n, _)| *n == name) else {
            return Err(format!("{dir}: the game has no sprite {name}"));
        };
        let text = |file: &str| -> Result<Option<String>, String> {
            self.get(&format!("{dir}{file}"))
                .map(|b| {
                    String::from_utf8(b.to_vec()).map_err(|_| format!("{dir}{file} is not UTF-8"))
                })
                .transpose()
        };
        let mut frames = Vec::new();
        while let Some(bytes) = self.get(&format!("{dir}{}.png", frames.len())) {
            let path = format!("{dir}{}.png", frames.len());
            frames.push(crate::card::decode_plain(
                &path,
                bytes,
                last_harvest_game::SPRITE_MAX_FRAME,
            )?);
        }
        let own = if frames.is_empty() {
            arts.len()
        } else {
            frames.len()
        };
        let mut backs = Vec::new();
        for k in 0..own {
            let path = format!("{dir}{}", back_file(k));
            let back = self
                .get(&path)
                .map(|b| crate::card::decode_plain(&path, b, last_harvest_game::SPRITE_MAX_FRAME));
            backs.push(back.transpose()?);
        }
        let last = backs.iter().rposition(Option::is_some);
        backs.truncate(last.map_or(0, |k| k + 1));
        let known = |file: &str| {
            [
                TOP_FILE,
                STAND_FILE,
                CLEAR_FILE,
                DEPTH_FILE,
                OUTLINE_FILE,
                DETAIL_FILE,
            ]
            .contains(&file)
                || back_of(file).is_some_and(|k| k < own)
                || file
                    .strip_suffix(".png")
                    .and_then(|n| n.parse::<usize>().ok())
                    .is_some_and(|n| n < frames.len())
        };
        if let Some(stray) = self.files.keys().find(|p| {
            p.strip_prefix(dir.as_str())
                .is_some_and(|file| !known(file))
        }) {
            return Err(format!(
                "{stray}: a sprite's folder holds 0.png, 1.png and so on with none missing, back0.png and so on for them, {TOP_FILE}, {STAND_FILE}, {CLEAR_FILE}, {DEPTH_FILE}, {OUTLINE_FILE} and {DETAIL_FILE}"
            ));
        }
        Ok(last_harvest_game::data::SpriteFiles {
            name: name.to_string(),
            frames,
            stand: text(STAND_FILE)?,
            clear: text(CLEAR_FILE)?,
            depth: text(DEPTH_FILE)?,
            outline: text(OUTLINE_FILE)?,
            detail: text(DETAIL_FILE)?,
            backs,
            top: Some(format!("{dir}{TOP_FILE}"))
                .and_then(|path| Some((self.get(&path)?, path)))
                .map(|(b, path)| {
                    crate::card::decode_plain(&path, b, last_harvest_game::SPRITE_MAX_FRAME)
                })
                .transpose()?,
        })
    }

    /// Each of the game's tables in this pack that wouldn't parse on its own, and why.
    fn unread_tables(&self) -> Vec<(&'static str, String)> {
        let check = |file: &'static str| {
            let e = match std::str::from_utf8(self.get(file)?) {
                Ok(text) => last_harvest_game::check_table(file, text).err()?,
                Err(_) => format!("{file} is not UTF-8"),
            };
            Some((file, e))
        };
        [
            PROPS_TABLE,
            POWERUPS,
            ENEMIES,
            EFFECTS,
            GROUND,
            FARM,
            TUNING,
            STRINGS,
        ]
        .into_iter()
        .filter_map(check)
        .collect()
    }

    /// Each of the game's tables in this pack that wouldn't read, and why, so a base pack can leave out just those.
    /// Reads none of the game's data, so it can run before `data::install`.
    pub fn table_problems(&self) -> Vec<(&'static str, String)> {
        let mut problems = self.unread_tables();
        let refused = |file| problems.iter().any(|(f, _)| *f == file);
        let effects = match self.get(EFFECTS).map(std::str::from_utf8) {
            Some(Ok(text)) if !refused(EFFECTS) => text,
            _ => last_harvest_game::built_in_table(EFFECTS).unwrap_or_default(),
        };
        type Check = fn(&str, &str) -> Result<(), String>;
        let names: [(&'static str, Check); 2] = [
            (POWERUPS, last_harvest_game::check_effect_names),
            (ENEMIES, last_harvest_game::check_shot_names),
        ];
        let bad: Vec<_> = names
            .into_iter()
            .filter(|(file, _)| !refused(file))
            .filter_map(|(file, check)| {
                let text = std::str::from_utf8(self.get(file)?).ok()?;
                Some((file, check(text, effects).err()?))
            })
            .collect();
        problems.extend(bad);
        problems
    }

    /// Empties each sound file, keeping its name, for a pack kept only for its data.
    pub fn without_sounds(mut self) -> Self {
        for (path, bytes) in &mut self.files {
            if path.starts_with(SOUNDS) {
                *bytes = Vec::new();
            }
        }
        self
    }

    /// This pack's files by path, in order, to write another from.
    pub fn into_files(self) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<_> = self.files.into_iter().collect();
        sort_by_name(&mut files);
        files
    }

    /// Every file's path, sorted.
    pub fn paths(&self) -> Vec<&str> {
        let mut paths: Vec<&str> = self.files.keys().map(String::as_str).collect();
        paths.sort_unstable();
        paths
    }

    /// The release its manifest names, for a base pack.
    pub fn version(&self) -> Option<&str> {
        self.manifest_value("version")
    }

    pub fn id(&self) -> Option<&str> {
        self.manifest_value("id").filter(|v| !v.is_empty())
    }

    pub fn name(&self) -> Option<&str> {
        self.manifest_value("name").filter(|v| !v.is_empty())
    }

    /// Where content says it comes from: `from`, with `from_es` and the like, and `steam_app`.
    pub fn origin(&self) -> Option<Origin> {
        let said = |key: &str| {
            let text = self.manifest_value(key)?;
            let fits = text.chars().count() <= FROM_MAX && text.chars().all(drawable);
            (fits && !text.is_empty()).then(|| text.to_string())
        };
        let mut from = Words::from(said("from")?.as_str());
        for (code, _) in languages() {
            if let Some(text) = said(&format!("from_{code}")) {
                from.set(Some(code), text);
            }
        }
        let steam_app = self
            .manifest_value("steam_app")
            .and_then(|n| n.parse().ok());
        Some(Origin { from, steam_app })
    }

    fn manifest_value(&self, key: &str) -> Option<&str> {
        value(std::str::from_utf8(self.get(MANIFEST)?).ok()?, "", key)
    }

    pub fn get(&self, path: &str) -> Option<&[u8]> {
        self.files.get(path).map(Vec::as_slice)
    }

    pub fn take(&mut self, path: &str) -> Option<Vec<u8>> {
        self.files.remove(path)
    }

    /// The names of the files right inside `dir`.
    pub fn names(&self, dir: &str) -> Vec<String> {
        let inside = |p: &String| Some(p.strip_prefix(dir)?.to_string());
        self.files
            .keys()
            .filter_map(inside)
            .filter(|n| !n.is_empty() && !n.contains('/'))
            .collect()
    }

    /// Takes every file directly under `dir`, by its name within it, sorted by name.
    pub fn take_dir(&mut self, dir: &str) -> Vec<(String, Vec<u8>)> {
        let names: Vec<String> = self
            .files
            .keys()
            .filter(|p| {
                p.strip_prefix(dir)
                    .is_some_and(|n| !n.is_empty() && !n.contains('/'))
            })
            .cloned()
            .collect();
        let mut taken: Vec<(String, Vec<u8>)> = names
            .into_iter()
            .map(|p| (p[dir.len()..].to_string(), self.files.remove(&p).unwrap()))
            .collect();
        sort_by_name(&mut taken);
        taken
    }
}

/// Puts files in the order the game reads a pack's: by file name.
pub fn sort_by_name<T>(files: &mut [(String, T)]) {
    files.sort_by(|a, b| a.0.cmp(&b.0));
}

/// The value of `key` under `[section]`, or at the top for "", from the flat `key = value` lines manifests use.
fn value<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut current = "";
    for line in text.lines().map(|l| l.split('#').next().unwrap().trim()) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name.trim();
        } else if current == section
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == key
        {
            return Some(v.trim().trim_matches('"'));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
        let files: Vec<(String, Vec<u8>)> = files
            .iter()
            .map(|(p, b)| (p.to_string(), b.to_vec()))
            .collect();
        let mut buf = Cursor::new(Vec::new());
        write(&mut buf, &files).unwrap();
        buf.into_inner()
    }

    fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(rgba)
            .unwrap();
        out
    }

    #[test]
    fn a_folder_reads_as_its_pack_and_no_further_than_a_pack_may_go() {
        let dir = std::env::temp_dir().join(format!("lh-folder-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let lay = |path: &str, bytes: &[u8]| {
            let to = dir.join(path);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, bytes).unwrap();
        };
        let manifest = mod_manifest("oak");
        lay(MANIFEST, manifest.as_bytes());
        lay("sprites/CAR_H/0.png", b"x");
        lay(".git/config", b"hidden");
        let read = || Pak::read_folder(&dir);
        assert_eq!(read().unwrap().paths(), [MANIFEST, "sprites/CAR_H/0.png"]);
        lay("a/b/c/d/e.txt", b"deep");
        assert!(read().err().unwrap().contains("deeper"));
        std::fs::remove_dir_all(dir.join("a")).unwrap();
        let big = std::fs::File::create(dir.join("big.ogg")).unwrap();
        big.set_len(MAX_FILE + 1).unwrap();
        assert!(read().err().unwrap().contains("bigger"));
        std::fs::remove_file(dir.join("big.ogg")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/hosts", dir.join("strings.txt")).unwrap();
            assert!(read().err().unwrap().contains("not a plain file"));
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_mod_changes_play_unless_it_holds_only_sounds_texts_the_font_or_the_atlas() {
        let changes = |paths: &[&str]| {
            let files = paths.iter().map(|p| (p.to_string(), b"x".to_vec()));
            Pak::from_files(files.collect()).changes_play()
        };
        assert!(!changes(&[
            MANIFEST,
            STRINGS,
            FONT,
            ATLAS,
            "sounds/shot.ogg",
            "read me.md"
        ]));
        for path in [
            TUNING,
            "add/powerups.txt",
            "enemies/a.enemy.png",
            "players/a.player.png",
            "props/a.prop.png",
            "maps/a.map.txt",
            "sprites/fence/0.png",
        ] {
            assert!(changes(&[MANIFEST, path]), "{path}");
        }
    }

    #[test]
    fn a_sprites_change_round_trips_and_a_later_pack_replaces_it_file_by_file() {
        let frame = [0x5A, 0x6E, 0x3C, 255, 0, 0, 0, 0];
        let first = pack(&[
            (MANIFEST, mod_manifest("first").as_bytes()),
            ("sprites/CAR_H/0.png", &png(2, 1, &frame)),
            ("sprites/CAR_H/stand.txt", b"prop 4\n"),
        ]);
        let mut base = Pak::read(Cursor::new(first)).unwrap();
        let car = base.sprites().remove(0).unwrap();
        assert_eq!(
            car,
            last_harvest_game::data::SpriteFiles {
                name: "CAR_H".into(),
                frames: vec![([2, 1], frame.to_vec())],
                stand: Some("prop 4\n".into()),
                clear: None,
                ..Default::default()
            }
        );
        let strip = png(2, 1, &frame);
        let later = pack(&[
            (MANIFEST, mod_manifest("later").as_bytes()),
            ("sprites/CAR_H/stand.txt", b"slab 2\n"),
            ("sprites/CAR_H/clear.txt", b"#5A6E3C\n"),
            ("sprites/CAR_H/outline.txt", b"thin\n"),
            ("sprites/CAR_H/depth.txt", b"tops\n"),
            ("sprites/CAR_H/top.png", &strip),
            ("sprites/CAR_H/back0.png", &strip),
        ]);
        base.overlay(Pak::read(Cursor::new(later)).unwrap())
            .unwrap();
        let car = base.sprites().remove(0).unwrap();
        assert_eq!(car.frames.len(), 1, "the first pack's frame stays");
        assert_eq!(
            (
                car.stand.as_deref(),
                car.clear.as_deref(),
                car.outline.as_deref()
            ),
            (Some("slab 2\n"), Some("#5A6E3C\n"), Some("thin\n"))
        );
        assert_eq!(car.depth.as_deref(), Some("tops\n"));
        assert_eq!(car.top, Some(([2, 1], frame.to_vec())));
        assert_eq!(car.backs, [Some(([2, 1], frame.to_vec()))]);
    }

    #[test]
    fn a_later_pack_at_another_detail_replaces_a_sprites_pictures_and_keeps_its_texts() {
        let (coarse, fine) = (png(2, 1, &[90; 8]), png(4, 2, &[90; 32]));
        let old = || {
            Pak::from_files(vec![
                ("sprites/CAR_H/0.png".into(), coarse.clone()),
                ("sprites/CAR_H/top.png".into(), coarse.clone()),
                ("sprites/CAR_H/stand.txt".into(), b"prop 4".to_vec()),
            ])
        };
        let new = |detail: &str| {
            Pak::from_files(vec![
                ("sprites/CAR_H/0.png".into(), fine.clone()),
                ("sprites/CAR_H/detail.txt".into(), detail.into()),
            ])
        };
        let mut pak = old();
        pak.overlay(new("1\n")).unwrap();
        let car = pak.sprites().remove(0).unwrap();
        assert_eq!(car.frames[0].0, [4, 2]);
        assert_eq!(car.detail.as_deref(), Some("1\n"));
        assert_eq!((car.top, car.stand.as_deref()), (None, Some("prop 4")));

        let mut pak = old();
        pak.overlay(new("0.5\n")).unwrap();
        let car = pak.sprites().remove(0).unwrap();
        assert!(car.top.is_some(), "a pack without a detail is at 0.5");

        let mut pak = new("1");
        pak.overlay(old()).unwrap();
        let car = pak.sprites().remove(0).unwrap();
        assert_eq!((car.frames[0].0, car.detail), ([2, 1], None));
    }

    #[test]
    fn a_sprites_change_that_wont_read_is_left_out_and_the_pack_kept() {
        for (path, says) in [
            ("sprites/NO_SUCH_SPRITE/stand.txt", "the game has no sprite"),
            ("sprites/CAR_H/1.png", "none missing"),
            ("sprites/CAR_H/roof.png", "none missing"),
            ("sprites/CAR_H/top.png", "PNG"),
            ("sprites/CAR_H/back0.png", "PNG"),
            ("sprites/CAR_H/back99.png", "none missing"),
            ("sprites/CAR_H/back00.png", "none missing"),
        ] {
            let bytes = pack(&[
                (MANIFEST, mod_manifest("bad").as_bytes()),
                (path, b"ground"),
                ("sprites/HOUSE/stand.txt", b"ground"),
            ]);
            let pak = Pak::read(Cursor::new(bytes)).unwrap();
            assert!(pak.check_mod().is_ok(), "{path}");
            let read = pak.sprites();
            let e = read.iter().find_map(|r| r.clone().err()).unwrap();
            assert!(e.contains(says), "{path}: {e}");
            assert!(
                read.iter()
                    .any(|r| r.as_ref().is_ok_and(|s| s.name == "HOUSE"))
            );
        }
    }

    #[test]
    fn media_is_stored_and_text_and_the_atlas_are_deflated() {
        let bytes = pack(&[
            (MANIFEST, manifest().as_bytes()),
            (ATLAS, &[0; 64]),
            ("sounds/shot.ogg", &[1; 64]),
        ]);
        let mut zip = ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(
            zip.by_name(ATLAS).unwrap().compression(),
            CompressionMethod::Deflated,
            "mostly clear pixels, it packs small"
        );
        assert_eq!(
            zip.by_name("sounds/shot.ogg").unwrap().compression(),
            CompressionMethod::Stored
        );
        assert_eq!(
            zip.by_name(MANIFEST).unwrap().compression(),
            CompressionMethod::Deflated
        );
    }

    #[test]
    fn the_same_files_give_the_same_bytes() {
        let files = [(POWERUPS, b"grenades 1".as_slice())];
        assert_eq!(pack(&files), pack(&files));
    }

    #[test]
    fn reads_back_what_was_written() {
        let bytes = pack(&[
            (MANIFEST, manifest().as_bytes()),
            (ATLAS, &[7; 16]),
            ("sounds/shot.ogg", b"a"),
            ("sounds/shot-2.ogg", b"b"),
            ("sounds/deep/x.ogg", b"c"),
        ]);
        let mut pak = Pak::read(Cursor::new(bytes)).unwrap();
        assert_eq!(pak.take(ATLAS), Some(vec![7; 16]));
        assert_eq!(pak.take(ATLAS), None);
        let sounds = pak.take_dir(SOUNDS);
        assert_eq!(
            sounds,
            [
                ("shot-2.ogg".to_string(), b"b".to_vec()),
                ("shot.ogg".to_string(), b"a".to_vec())
            ]
        );
    }

    #[test]
    fn rejects_an_atlas_from_another_build() {
        let stale = manifest().replace(&format!("{:016x}", art::ART_HASH), "0000000000000000");
        let err = Pak::read(Cursor::new(pack(&[
            (MANIFEST, stale.as_bytes()),
            (ATLAS, &[0; 4]),
        ])))
        .err()
        .unwrap();
        assert!(err.contains("different build"), "{err}");
        assert!(
            Pak::read(Cursor::new(pack(&[(MANIFEST, stale.as_bytes())]))).is_ok(),
            "a pack without an atlas doesn't care"
        );
    }

    #[test]
    fn rejects_other_formats_and_missing_manifests() {
        let newer = manifest().replace(&format!("format = {FORMAT}"), "format = 99");
        assert!(
            Pak::read(Cursor::new(pack(&[(MANIFEST, newer.as_bytes())])))
                .err()
                .unwrap()
                .contains("format 99")
        );
        assert!(Pak::read(Cursor::new(pack(&[(POWERUPS, b"x")]))).is_err());
    }

    #[test]
    fn a_mod_replaces_files_at_the_same_path_and_adds_the_rest() {
        let base = pack(&[
            (MANIFEST, manifest().as_bytes()),
            ("sounds/shot.ogg", b"base"),
            (POWERUPS, b"base"),
        ]);
        let top = pack(&[
            (MANIFEST, mod_manifest("loud").as_bytes()),
            ("sounds/shot.ogg", b"mod"),
            ("sounds/kill-ghoul.ogg", b"new"),
        ]);
        let mut pak = Pak::read(Cursor::new(base)).unwrap();
        pak.overlay(Pak::read(Cursor::new(top)).unwrap()).unwrap();
        assert_eq!(pak.take(POWERUPS), Some(b"base".to_vec()));
        assert_eq!(
            pak.take_dir(SOUNDS),
            [
                ("kill-ghoul.ogg".to_string(), b"new".to_vec()),
                ("shot.ogg".to_string(), b"mod".to_vec())
            ]
        );
        assert_eq!(
            pak.version(),
            Some(VERSION),
            "the base keeps its own manifest"
        );
    }

    #[test]
    fn a_mods_added_sections_join_the_tables_under_it() {
        let gun =
            "[test_gun]\nname Test gun\nkind weapon\nicon WHITE\ndoes gun\nbullet test_shot\n";
        let mut pak = Pak::from_files(vec![(
            POWERUPS.into(),
            include_bytes!("../../game/powerups.txt").to_vec(),
        )]);
        let first = Pak::from_files(vec![
            ("add/powerups.txt".into(), gun.into()),
            (
                "add/effects.txt".into(),
                b"[test_shot]\nlength 9\n".to_vec(),
            ),
        ]);
        assert_eq!(first.check_mod(), Ok(()));
        pak.overlay(first).unwrap();
        pak.overlay(Pak::from_files(vec![(
            "add/powerups.txt".into(),
            b"# A comment may come first.\n[test_hat]\nname Hat\nkind passive\nicon WHITE\narmor 1\n".to_vec(),
        )]))
        .unwrap();
        let text = |file| std::str::from_utf8(pak.get(file).unwrap()).unwrap();
        for id in ["[pistol]", "[test_gun]", "[test_hat]"] {
            assert_eq!(text(POWERUPS).matches(id).count(), 1, "{id}");
        }
        assert!(text(EFFECTS).contains("[test_shot]") && text(EFFECTS).contains("[bullet]"));
        assert!(pak.paths().iter().all(|p| !p.starts_with(ADD)));
        assert_eq!(pak.table_problems(), []);
    }

    #[test]
    fn added_sections_that_wont_read_name_their_own_line_and_change_nothing() {
        for (file, text, says) in [
            (
                "add/powerups.txt",
                "\n[test_hat]\nkind passive\nicon WHITE\nmax none\n",
                "add/powerups.txt: 5: ",
            ),
            (
                "add/powerups.txt",
                "slots weapons 9\n[test_hat]\nkind passive\n",
                "add/powerups.txt: 1: only sections",
            ),
            (
                "add/effects.txt",
                "# none\n",
                "add/effects.txt: no [section]",
            ),
            (
                "add/effects.txt",
                "[a]\nart WHITE\n[a]\nart WHITE\n",
                "add/effects.txt: 3: [a] appears twice",
            ),
            (
                "add/powerups.txt",
                "[test_gun]\nkind weapon\nicon WHITE\ndoes gun\nbullet nowhere\n",
                "no [nowhere] in effects.txt",
            ),
            ("add/enemies.txt", "[x]\n", "add/enemies.txt: only "),
        ] {
            let top = || Pak::from_files(vec![(file.into(), text.into())]);
            let e = top().check_mod().unwrap_err();
            assert!(e.contains(says), "{file}: {e}");
            let mut pak = Pak::empty();
            assert_eq!(pak.overlay(top()), Err(e));
            assert!(pak.paths().is_empty());
        }
    }

    #[test]
    fn a_file_the_game_reads_nothing_from_is_named() {
        let files = [
            MANIFEST,
            POWERUPS,
            "add/powerups.txt",
            "enemies/ghoul.enemy.png",
            "farms/kd.ground.txt",
            "sprites/CAR_H/0.png",
            "README.md",
            "add/tuning.txt",
            "enemies/ghoul.png",
            "enemies/more/ghoul.enemy.png",
            "enemy/ghoul.enemy.png",
        ];
        let pak = Pak::from_files(files.map(|p| (p.to_string(), Vec::new())).to_vec());
        assert_eq!(
            pak.unread(),
            [
                "README.md",
                "add/tuning.txt",
                "enemies/ghoul.png",
                "enemies/more/ghoul.enemy.png",
                "enemy/ghoul.enemy.png",
            ]
        );
    }

    #[test]
    fn a_file_bigger_than_the_game_reads_turns_the_pack_away() {
        let zeros = vec![0u8; (MAX_FILE + 1) as usize];
        let bytes = pack(&[(MANIFEST, manifest().as_bytes()), (POWERUPS, &zeros)]);
        assert!(bytes.len() < 1 << 20, "it packs small");
        assert!(
            Pak::read(Cursor::new(bytes))
                .err()
                .unwrap()
                .contains("bigger than the game reads")
        );
    }

    #[test]
    fn a_mod_that_would_break_the_game_is_refused() {
        let check = |files: &[(&str, &[u8])]| {
            let mut all = vec![(MANIFEST, mod_manifest("m").into_bytes())];
            all.extend(files.iter().map(|(p, b)| (*p, b.to_vec())));
            let all: Vec<(&str, &[u8])> = all.iter().map(|(p, b)| (*p, b.as_slice())).collect();
            Pak::read(Cursor::new(pack(&all))).unwrap().check_mod()
        };
        assert!(check(&[(ENEMIES, include_bytes!("../../game/enemies.txt"))]).is_ok());
        assert!(
            check(&[(ENEMIES, b"[x]\nlook NOPE")])
                .unwrap_err()
                .contains("enemies.txt")
        );
        assert!(
            check(&[(POWERUPS, b"[x]\nkind sideways")])
                .unwrap_err()
                .contains("powerups.txt")
        );
        assert!(
            check(&[(ENEMIES, &[0xff, 0xfe])])
                .unwrap_err()
                .contains("UTF-8")
        );
        let powerups = include_str!("../../game/powerups.txt");
        let typo = powerups.replacen("bullet    pistol_shot", "bullet    pistol_shoot", 1);
        let line = 1 + typo
            .lines()
            .position(|l| l.contains("pistol_shoot"))
            .unwrap();
        assert_eq!(
            check(&[(POWERUPS, typo.as_bytes())]),
            Err(format!(
                "powerups.txt:{line}: bullet pistol_shoot: no [pistol_shoot] in effects.txt"
            ))
        );
        let effects = format!(
            "{}\n[pistol_shoot]\nart BULLET",
            include_str!("../../game/effects.txt")
        );
        assert!(
            check(&[(POWERUPS, typo.as_bytes()), (EFFECTS, effects.as_bytes())]).is_ok(),
            "a mod's bullet may fly as its own effects.txt's section"
        );
        assert!(check(&[(POWERUPS, powerups.as_bytes())]).is_ok());
        let enemies = format!(
            "{}\nranged 60\nshot thorn\n",
            include_str!("../../game/enemies.txt")
        );
        let effects = format!(
            "{}\n[thorn]\nart BULLET",
            include_str!("../../game/effects.txt")
        );
        assert!(
            check(&[(ENEMIES, enemies.as_bytes())])
                .unwrap_err()
                .ends_with("shot thorn: no [thorn] in effects.txt")
        );
        assert!(check(&[(ENEMIES, enemies.as_bytes()), (EFFECTS, effects.as_bytes())]).is_ok());
    }

    #[test]
    fn a_packs_farms_pair_by_id_and_name_the_file_that_wont_read() {
        let farm = include_bytes!("../../game/farm.txt").to_vec();
        let ground = b"[k]\nname Cane\nart SOIL\ncell field\n".to_vec();
        let pak = Pak::from_files(vec![
            ("farms/kd.txt".into(), farm.clone()),
            ("farms/kd.ground.txt".into(), ground),
            ("farms/odd.ground.txt".into(), b"[k]\nwings 2".to_vec()),
            ("farms/only.txt".into(), farm),
        ]);
        let farms = pak.farms();
        let kd = farms[0].as_ref().unwrap();
        assert_eq!(
            (kd.id.as_str(), kd.farm.is_some(), kd.ground.is_some()),
            ("kd", true, true)
        );
        assert!(
            farms[1]
                .as_ref()
                .unwrap_err()
                .starts_with("farms/odd.ground.txt:2: "),
            "{:?}",
            farms[1]
        );
        assert_eq!(
            farms[2]
                .as_ref()
                .map(|f| (f.farm.is_some(), f.ground.is_none())),
            Ok((true, true))
        );
        assert!(
            pak.check_mod()
                .unwrap_err()
                .starts_with("farms/odd.ground.txt")
        );
    }

    #[test]
    fn a_named_mod_keeps_its_id_and_name() {
        let named = Pak::read(Cursor::new(pack(&[(
            MANIFEST,
            named_mod_manifest("thanksgiving", "Thanks \"giving\" #1").as_bytes(),
        )])))
        .unwrap();
        assert_eq!(
            (named.id(), named.name()),
            (Some("thanksgiving"), Some("Thanks giving 1"))
        );
        let old = Pak::read(Cursor::new(pack(&[(
            MANIFEST,
            mod_manifest("my-cards").as_bytes(),
        )])))
        .unwrap();
        assert_eq!((old.id(), old.name()), (Some("my-cards"), None));
        assert_eq!(Pak::from_files(Vec::new()).id(), None);
    }

    #[test]
    fn manifest_values_come_from_their_section() {
        let text = "format = 1 # comment\n[atlas]\nhash = \"ab\"\n[other]\nhash = \"cd\"\n";
        assert_eq!(value(text, "", "format"), Some("1"));
        assert_eq!(value(text, "atlas", "hash"), Some("ab"));
        assert_eq!(value(text, "", "hash"), None);
    }
}
