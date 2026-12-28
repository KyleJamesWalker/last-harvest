//! What a mod editor takes in and hands out: the game data its previews use, packs and loose files brought in, and
//! the player's work as a pack.

use last_harvest_game::art::{self, ATLAS_H, ATLAS_W};
use last_harvest_game::data::{self, Data};
use last_harvest_pack::{ATLAS, Pak, prop};

use crate::editor::{Editor, Incoming, Went};
use crate::modstore::Files;
use crate::store::cards;

/// The id in the manifest of the game's own data.
const GAME_DATA: &str = "game_data";

/// Installs the sprite atlas of `pak`, a game_data.pak, or a plain one when there's none or it can't be used; returns
/// why it couldn't be, and the pack's sounds.
pub fn install_data(pak: Option<Vec<u8>>) -> Result<(Option<String>, Files), String> {
    let size = (ATLAS_W * ATLAS_H * 4) as usize;
    let (mut sounds, mut note, mut atlas) = (Files::new(), None, None);
    match pak.map(|bytes| Pak::read(std::io::Cursor::new(bytes))) {
        Some(Ok(mut p)) => {
            atlas = p.take(ATLAS).filter(|a| a.len() == size);
            sounds = p.take_dir(last_harvest_pack::SOUNDS);
            if atlas.is_none() {
                note = Some("Your game data has no sprites this editor can use".to_string());
            }
        }
        Some(Err(e)) => note = Some(format!("Your game data isn't for this editor: {e}")),
        None => {}
    }
    data::install(Data {
        atlas: Some(atlas.unwrap_or_else(plain_ground).into()),
        ..Data::default()
    })?;
    Ok((note, sounds))
}

/// An atlas with none of the game's art in it but flat colors where the ground tiles go, so a card in the
/// previews walks on a plain floor rather than in the dark, and the white square black 3D sides are drawn with.
fn plain_ground() -> Vec<u8> {
    const FLAT: [(&str, [u8; 3]); 8] = [
        ("DIRT", [74, 60, 44]),
        ("DIRT_TUFTS", [74, 60, 44]),
        ("GRASS", [66, 84, 52]),
        ("PATH", [110, 96, 70]),
        ("ROAD_V", [52, 52, 58]),
        ("ROAD_H", [52, 52, 58]),
        ("SOIL", [88, 64, 44]),
        ("WHITE", [255, 255, 255]),
    ];
    let mut atlas = vec![0; (ATLAS_W * ATLAS_H * 4) as usize];
    for (name, frames) in art::ALL {
        let Some((_, [r, g, b])) = FLAT.iter().find(|(n, _)| n == name) else {
            continue;
        };
        for a in frames.iter() {
            let [x, y, w, h] = a.rect().map(usize::from);
            for row in y..y + h {
                for px in atlas
                    [(row * ATLAS_W as usize + x) * 4..(row * ATLAS_W as usize + x + w) * 4]
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                {
                    px.copy_from_slice(&[*r, *g, *b, 255]);
                }
            }
        }
    }
    atlas
}

/// What a mod pack brings, for Import. Its `add/` sections come as the whole files they make, laid into the ones
/// `kept` gives, and its `strings.txt` as the whole file its lines make over the game's.
pub fn incoming(bytes: &[u8], kept: impl Fn(&str) -> Option<String>) -> Result<Incoming, String> {
    use last_harvest_pack::{
        ADD, ATLAS, ENEMY_CARDS, FARMS, FONT, MANIFEST, MAPS, PLAYER_CARDS, PROPS, SOUNDS, SPRITES,
        STRINGS,
    };
    let mut pack = Pak::read(std::io::Cursor::new(bytes))?;
    if pack.id() == Some(GAME_DATA) {
        return Err("it's the game's own data, not a mod pack".into());
    }
    let mut left_out = Vec::new();
    // Import says itself what is wrong with a file in one of these.
    let tried = [ENEMY_CARDS, PLAYER_CARDS, PROPS, MAPS, SOUNDS];
    let unread: Vec<String> = pack
        .unread()
        .into_iter()
        .filter(|p| !tried.iter().any(|dir| p.starts_with(dir)))
        .map(String::from)
        .collect();
    for path in unread {
        pack.take(&path);
        left_out.push((path, "the game reads no such file".to_string()));
    }
    for path in [ATLAS, FONT] {
        if pack.take(path).is_some() {
            left_out.push((path.to_string(), "this editor can't keep it".to_string()));
        }
    }
    let manifest = pack
        .get(MANIFEST)
        .and_then(|b| String::from_utf8(b.to_vec()).ok());
    let text = |path: &str| Some(std::str::from_utf8(pack.get(path)?).ok()?.to_string());
    let mut parts: Vec<(String, String)> = last_harvest_game::ADDABLE
        .into_iter()
        .filter(|f| pack.get(f).is_none())
        .filter_map(|f| Some((f.to_string(), text(&format!("{ADD}{f}"))?)))
        .collect();
    let laid: Files = parts
        .iter()
        .filter_map(|(f, _)| Some((f.clone(), kept(f)?.into_bytes())))
        .collect();
    let words = text(STRINGS)
        .and_then(|t| Some((last_harvest_game::whole_strings(&t).ok()?, t)))
        .map(|(whole, t)| {
            parts.push((STRINGS.to_string(), t));
            whole.into_bytes()
        });
    let mut pak = Pak::from_files(laid);
    pak.overlay(pack)?;
    let mut cards = pak.take_dir(ENEMY_CARDS);
    cards.extend(pak.take_dir(PLAYER_CARDS));
    let mut tables: Files = last_harvest_game::TABLES
        .into_iter()
        .filter_map(|file| {
            let own = pak.take(file)?;
            let whole = words.clone().filter(|_| file == STRINGS);
            Some((file.to_string(), whole.unwrap_or(own)))
        })
        .collect();
    let farms = pak.take_dir(FARMS).into_iter();
    tables.extend(farms.map(|(name, bytes)| (format!("{FARMS}{name}"), bytes)));
    let (maps, props, sounds) = (
        pak.take_dir(MAPS),
        pak.take_dir(PROPS),
        pak.take_dir(SOUNDS),
    );
    let paths: Vec<String> = pak.paths().into_iter().map(String::from).collect();
    let (mut sprites, mut deeper) = (Files::new(), Vec::new());
    for path in paths {
        match pak.take(&path) {
            Some(bytes) if path.starts_with(SPRITES) => sprites.push((path, bytes)),
            _ => deeper.push((path, "the game reads no such file".to_string())),
        }
    }
    left_out.extend(deeper);
    Ok(Incoming {
        cards,
        sounds,
        maps,
        tables,
        props,
        sprites,
        manifest,
        parts,
        left_out,
    })
}

/// A mod pack named after `name` holding `files` by their paths in it.
pub fn pack_of(name: &str, mut files: Files) -> Result<Vec<u8>, String> {
    let id = name.strip_suffix(".pak").unwrap_or(name);
    files.insert(
        0,
        (
            last_harvest_pack::MANIFEST.to_string(),
            last_harvest_pack::mod_manifest(id).into_bytes(),
        ),
    );
    let mut out = std::io::Cursor::new(Vec::new());
    last_harvest_pack::write(&mut out, &files).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// Every card as one mod pack with `manifest`, enemy cards under `enemies/`, player cards under `players/` and
/// their death sounds and the sounds made on the sound pages under `sounds/`, ready for the game's data/mods.
fn mod_pack(
    manifest: String,
    cards: &[(String, Vec<u8>)],
    sounds: &[(String, Vec<u8>)],
    extra: &[(String, Vec<u8>)],
) -> Result<Vec<u8>, String> {
    use last_harvest_pack::card::Kind;
    let mut files = vec![(
        last_harvest_pack::MANIFEST.to_string(),
        manifest.into_bytes(),
    )];
    for (file, bytes) in cards {
        let dir = match Kind::of(file) {
            Some(Kind::Player) => last_harvest_pack::PLAYER_CARDS,
            _ => last_harvest_pack::ENEMY_CARDS,
        };
        files.push((format!("{dir}{file}"), bytes.clone()));
    }
    files.extend(sounds.iter().map(|(file, bytes)| {
        (
            format!("{}{file}", last_harvest_pack::SOUNDS),
            bytes.clone(),
        )
    }));
    files.extend(extra.iter().cloned());
    let mut out = std::io::Cursor::new(Vec::new());
    last_harvest_pack::write(&mut out, &files).map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// What the manifest `text` calls its pack, else its id.
pub fn name_in(text: &str) -> Option<String> {
    let pak = manifest_only(text);
    pak.name().or(pak.id()).map(str::to_string)
}

pub fn id_in(text: &str) -> Option<String> {
    manifest_only(text).id().map(str::to_string)
}

fn manifest_only(text: &str) -> Pak {
    let file = last_harvest_pack::MANIFEST.to_string();
    Pak::from_files(vec![(file, text.as_bytes().to_vec())])
}

/// The manifest and file name for a pack called `name`: those of the pack it was opened from, `kept`, while it goes
/// by the same name, else new ones at that pack's version.
fn manifest_of(name: &str, kept: Option<String>) -> (String, String) {
    use last_harvest_pack::browser::pack_file;
    let same = |m: &String| name_in(m).is_some_and(|n| n == name.trim());
    if let Some(m) = kept.as_ref().filter(|m| same(m)) {
        return (m.clone(), pack_file(&id_in(m).unwrap_or_default()).1);
    }
    let (id, file) = pack_file(name);
    let shown = if name.trim().is_empty() { &id } else { name };
    let kept = manifest_only(kept.as_deref().unwrap_or_default());
    let version = kept.version().unwrap_or("1");
    let text = last_harvest_pack::versioned_mod_manifest(&id, shown, version);
    (text, file)
}

/// Whether `bytes` is a picture with no card's or prop's words in it, under a name that doesn't promise them.
fn is_plain(name: &str, bytes: &[u8]) -> bool {
    let low = name.to_ascii_lowercase();
    let finished = [prop::EXTENSION, ".enemy.png", ".player.png"];
    low.ends_with(".png")
        && !finished.iter().any(|end| low.ends_with(end))
        && cards::identify(name, bytes).is_err()
        && prop::read(name, bytes).is_err()
}

/// Adds a finished map, prop or card to `what`.
fn sort_in(what: &mut Incoming, name: String, bytes: Vec<u8>) {
    let list = if name.ends_with(last_harvest_game::MAP_EXTENSION) {
        &mut what.maps
    } else if name.ends_with(prop::EXTENSION) || prop::read(&name, &bytes).is_ok() {
        &mut what.props
    } else {
        &mut what.cards
    };
    list.push((name, bytes));
}

/// Takes in a file as Import does: a pack, a map, a prop, a card, a picture for the open sky, or one to make a prop of.
pub fn import(editor: &mut Editor, name: &str, bytes: &[u8]) -> Went {
    if name.ends_with(".pak") {
        return match incoming(bytes, |file| editor.changed_table(file)) {
            Ok(what) if what.is_empty() => {
                editor.say(format!("{name} holds nothing for a mod editor"));
                Went::Refused(Vec::new())
            }
            Ok(what) => editor.import_all(name, what),
            Err(e) => {
                editor.say(format!("{name}: {e}"));
                Went::Refused(Vec::new())
            }
        };
    }
    if is_plain(name, bytes) {
        if editor.is_sky() {
            return editor.import_sky(name, bytes);
        }
        let unread = editor.add_pictures(vec![(name.to_string(), bytes.to_vec())]);
        return match &unread[..] {
            [] => Went::Page,
            [(_, why), ..] => {
                editor.say(format!("{name}: {why}"));
                Went::Refused(unread)
            }
        };
    }
    let mut what = Incoming::default();
    sort_in(&mut what, name.to_string(), bytes.to_vec());
    editor.import_all(name, what)
}

/// Takes in files picked or dropped together: the finished ones as one import, each pack after them, and the plain
/// pictures on the page that makes props of them.
pub fn import_files(editor: &mut Editor, files: Files) {
    if let [(name, bytes)] = &files[..] {
        import(editor, name, bytes);
        return;
    }
    let (mut what, mut plain, mut packs) = (Incoming::default(), Files::new(), Files::new());
    for (name, bytes) in files {
        if name.ends_with(".pak") {
            packs.push((name, bytes));
        } else if is_plain(&name, &bytes) {
            plain.push((name, bytes));
        } else {
            sort_in(&mut what, name, bytes);
        }
    }
    let finished = !what.is_empty() || !packs.is_empty();
    let mut waits = !what.is_empty() && editor.import_all("the files", what) == Went::Waits;
    let mut packs = packs.into_iter();
    while !waits && let Some((name, bytes)) = packs.next() {
        waits = import(editor, &name, &bytes) == Went::Waits;
    }
    if waits {
        editor.after_held(packs.collect());
    }
    if plain.is_empty() {
        return;
    }
    let before = editor.said().filter(|_| finished && !waits);
    let before = before.map(str::to_string);
    let unread = editor.add_pictures(plain);
    if !editor.picturing()
        && let Some((name, why)) = unread.first()
    {
        editor.say(format!("Left out {name}: {why}"));
    }
    if let Some(before) = before {
        let now = editor.said().unwrap_or_default().to_string();
        editor.say(format!("{before}. {now}"));
    }
}

/// What's open as a file to save: a map as a pack, a prop or a card. Says why when it can't be.
pub fn export(editor: &mut Editor) -> Option<(String, Vec<u8>)> {
    if editor.map_source().is_some() {
        let (name, files) = editor.export_map()?;
        match pack_of(&name, files) {
            Ok(bytes) => Some((name, bytes)),
            Err(e) => {
                editor.say(format!("Couldn't pack the map: {e}"));
                None
            }
        }
    } else if crate::store::props::id(&editor.sprite.name).is_some() {
        editor.export_prop()
    } else {
        editor.export_card()
    }
}

/// Everything kept.
pub struct Pack {
    pub file: String,
    pub bytes: Vec<u8>,
    /// What it holds, such as `2 cards, 1 map and 3 data files`.
    pub holds: String,
}

/// How many of each kind of thing a pack of `cards`, `sounds` and the files `extra` holds.
fn tally(cards: usize, sounds: usize, extra: &Files) -> String {
    let under = |dir: &str| extra.iter().filter(|(p, _)| p.starts_with(dir)).count();
    let (maps, props) = (
        under(last_harvest_pack::MAPS),
        under(last_harvest_pack::PROPS),
    );
    let changes = extra.iter().filter_map(|(p, _)| {
        p.strip_prefix(last_harvest_pack::SPRITES)?
            .split('/')
            .next()
    });
    let sprites = changes.collect::<std::collections::BTreeSet<_>>().len();
    let tables = extra.len() - maps - props - under(last_harvest_pack::SPRITES);
    let mut parts: Vec<String> = [
        (cards, "card"),
        (maps, "map"),
        (props, "prop"),
        (sprites, "changed sprite"),
        (tables, "data file"),
        (sounds, "sound"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, one)| format!("{n} {one}{}", if n == 1 { "" } else { "s" }))
    .collect();
    let last = parts.pop().unwrap_or_default();
    match parts.is_empty() {
        true => last,
        false => format!("{} and {last}", parts.join(", ")),
    }
}

/// All the player's work as one pack named as they named it. Says why when there's none.
pub fn export_all(editor: &mut Editor) -> Option<Pack> {
    let extra = editor.all_maps_and_props();
    let cards = editor.all_cards();
    if cards.is_empty() && editor.card_unsaved() {
        return None;
    }
    let sounds = editor.all_sounds();
    if cards.is_empty() && extra.is_empty() && sounds.is_empty() {
        editor.say("Nothing is saved to make a pack of yet");
        return None;
    }
    let (manifest, file) = manifest_of(&editor.pack_name(), editor.pack_manifest());
    match mod_pack(manifest, &cards, &sounds, &extra) {
        Ok(bytes) => {
            let holds = tally(cards.len(), sounds.len(), &extra);
            Some(Pack { file, bytes, holds })
        }
        Err(e) => {
            editor.say(format!("Couldn't pack the cards: {e}"));
            None
        }
    }
}

/// A night on everything saved, for Play pack.
pub struct Night {
    pub pack: Pack,
    /// A save's text naming the map and player to start with.
    pub picks: String,
}

/// The night Play pack starts, on the open map or as the open player card. Says why when there's none: something
/// unsaved, nothing kept, or a pack the game would refuse.
pub fn night(editor: &mut Editor) -> Option<Night> {
    if editor.unsaved() {
        editor.say("Save first: Play pack plays what is saved");
        return None;
    }
    let pack = export_all(editor)?;
    let read = Pak::read(std::io::Cursor::new(&pack.bytes[..])).and_then(|p| p.check_mod());
    if let Err(e) = read {
        editor.say(format!("The game can't play it: {e}"));
        return None;
    }
    let (map, player) = (editor.open_map_id(), editor.open_player_id());
    let on = match (&map, &player) {
        (Some(id), _) => format!(" on {id}"),
        (_, Some(id)) => format!(" as {id}"),
        _ => String::new(),
    };
    editor.say(format!("Starting a night{on} with {}", pack.holds));
    let picks = format!(
        "map={}\nplayer={}\n",
        map.unwrap_or_default(),
        player.unwrap_or_default()
    );
    Some(Night { pack, picks })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_is_told_by_each_kind_of_thing_in_it() {
        let files = |paths: &[&str]| -> Files {
            paths.iter().map(|p| (p.to_string(), Vec::new())).collect()
        };
        assert_eq!(tally(1, 0, &files(&[])), "1 card");
        assert_eq!(
            tally(
                0,
                0,
                &files(&["sprites/CAR_H/0.png", "sprites/CAR_H/1.png"])
            ),
            "1 changed sprite"
        );
        let all = [
            "maps/yard.map.txt",
            "props/post.prop.png",
            "props/jar.prop.png",
            "sprites/CAR_H/0.png",
            "tuning.txt",
            "farms/kd.ground.txt",
        ];
        assert_eq!(
            tally(2, 3, &files(&all)),
            "2 cards, 1 map, 2 props, 1 changed sprite, 2 data files and 3 sounds"
        );
    }
}
