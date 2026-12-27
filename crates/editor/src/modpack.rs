//! What a mod editor takes in and hands out: the game data its previews use, packs and loose files brought in, and
//! the player's work as a pack.

use last_harvest_game::art::{self, ATLAS_H, ATLAS_W};
use last_harvest_game::data::{self, Data};
use last_harvest_pack::{ATLAS, Pak, prop};

use crate::editor::Editor;
use crate::modstore::Files;
use crate::store::cards;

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

/// The cards in a mod pack, the sounds beside them, its maps with any data files it changes, and its props, by
/// file name, then its changes to the game's own sprites by path, for Import.
pub fn cards_in(bytes: &[u8]) -> Result<(Files, Files, Files, Files, Files), String> {
    let mut pak = Pak::empty();
    pak.overlay(Pak::read(std::io::Cursor::new(bytes))?)?;
    let mut cards = pak.take_dir(last_harvest_pack::ENEMY_CARDS);
    cards.extend(pak.take_dir(last_harvest_pack::PLAYER_CARDS));
    let mut maps = pak.take_dir(last_harvest_pack::MAPS);
    maps.extend(
        last_harvest_game::TABLES
            .into_iter()
            .filter_map(|file| Some((file.to_string(), pak.take(file)?))),
    );
    maps.extend(
        pak.take_dir(last_harvest_pack::FARMS)
            .into_iter()
            .map(|(name, bytes)| (format!("{}{name}", last_harvest_pack::FARMS), bytes)),
    );
    let sprites = pak
        .paths()
        .into_iter()
        .filter(|p| p.starts_with(last_harvest_pack::SPRITES))
        .map(String::from)
        .collect::<Vec<_>>()
        .into_iter()
        .filter_map(|p| Some((p.clone(), pak.take(&p)?)))
        .collect();
    Ok((
        cards,
        pak.take_dir(last_harvest_pack::SOUNDS),
        maps,
        pak.take_dir(last_harvest_pack::PROPS),
        sprites,
    ))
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

/// Every card as one mod pack `id` named `name`, enemy cards under `enemies/`, player cards under `players/` and
/// their death sounds and the sounds made on the sound pages under `sounds/`, ready for the game's data/mods.
fn mod_pack(
    id: &str,
    name: &str,
    cards: &[(String, Vec<u8>)],
    sounds: &[(String, Vec<u8>)],
    extra: &[(String, Vec<u8>)],
) -> Result<Vec<u8>, String> {
    use last_harvest_pack::card::Kind;
    let name = if name.trim().is_empty() { id } else { name };
    let mut files = vec![(
        last_harvest_pack::MANIFEST.to_string(),
        last_harvest_pack::named_mod_manifest(id, name).into_bytes(),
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

/// Takes in a file as Import does: a pack, a map, a prop, a card, or a picture for the open sky.
pub fn import(editor: &mut Editor, name: &str, bytes: &[u8]) {
    let one = || vec![(name.to_string(), bytes.to_vec())];
    let none = Vec::new;
    if name.ends_with(".pak") {
        match cards_in(bytes) {
            Ok((cards, _, maps, props, sprites))
                if cards.is_empty() && maps.is_empty() && props.is_empty() =>
            {
                if sprites.is_empty() {
                    editor.say(format!("{name} holds no cards, maps, props or data"));
                } else {
                    editor.import_sprites(name, sprites);
                }
            }
            Ok((cards, sounds, maps, props, sprites)) => {
                if !sprites.is_empty() {
                    editor.import_sprites(name, sprites);
                }
                editor.import_all(name, cards, sounds, maps, props);
            }
            Err(e) => editor.say(format!("{name}: {e}")),
        }
    } else if name.ends_with(last_harvest_game::MAP_EXTENSION) {
        editor.import_all(name, none(), none(), one(), none());
    } else if name.ends_with(prop::EXTENSION) {
        editor.import_all(name, none(), none(), none(), one());
    } else if editor.is_sky() && cards::identify(name, bytes).is_err() {
        editor.import_sky(name, bytes);
    } else {
        editor.import_card(name, bytes);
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
    /// What it holds, such as `2 cards and 1 sounds`.
    pub holds: String,
}

/// All the player's work as one pack named as they named it. Says why when there's none.
pub fn export_all(editor: &mut Editor) -> Option<Pack> {
    let extra = editor.all_maps_and_props();
    let cards = editor.all_cards();
    let sounds = editor.all_sounds();
    if cards.is_empty() && extra.is_empty() && sounds.is_empty() {
        editor.say("Nothing is saved to export yet");
        return None;
    }
    let name = editor.pack_name();
    let (id, file) = last_harvest_pack::browser::pack_file(&name);
    match mod_pack(&id, &name, &cards, &sounds, &extra) {
        Ok(bytes) => {
            let mut holds = format!("{} cards", cards.len());
            if !sounds.is_empty() {
                holds += &format!(" and {} sounds", sounds.len());
            }
            if !extra.is_empty() {
                holds += &format!(", {} maps, props and data files", extra.len());
            }
            Some(Pack { file, bytes, holds })
        }
        Err(e) => {
            editor.say(format!("Couldn't pack the cards: {e}"));
            None
        }
    }
}
