//! How the card editor keeps its work in the browser, which the web game on the same site reads back as a mod: a key
//! per card, prop, map and changed data file, binary files as Base64. The keys are in IndexedDB, and in local storage
//! until the editor next opens where an older one kept them there.

use crate::card::Kind;
use crate::{ENEMY_CARDS, MAPS, PLAYER_CARDS, PROPS, SPRITES, prop};

pub const ENEMY_KEY: &str = "last-harvest-card:";
pub const PLAYER_KEY: &str = "last-harvest-player:";
pub const PROP_KEY: &str = "last-harvest-prop:";
pub const MAP_KEY: &str = "last-harvest-map:";
/// A file of a change to the game's own sprite, as `NAME/0.png` or `NAME/stand.txt`, in Base64.
pub const SPRITE_KEY: &str = "last-harvest-sprite:";
/// A data file the mod changes, by its file name.
pub const TABLE_KEY: &str = "last-harvest-table:";
/// The name Export all gives the pack.
pub const PACK_NAME_KEY: &str = "last-harvest-pack-name";
/// The `manifest.toml` of the pack the editor's work was opened from.
pub const PACK_MANIFEST_KEY: &str = "last-harvest-pack-manifest";
/// What the opened pack held of a data file the editor keeps whole, by its file name: the sections it adds, or its
/// lines of `strings.txt`.
pub const PACK_PART_KEY: &str = "last-harvest-pack-part:";
/// The id of the card editor's work as the web game lays it over the data.
pub const EDITOR_PACK_ID: &str = "card-editor";

/// The id and file name of a pack named `name`; no name gives `my-cards`.
pub fn pack_file(name: &str) -> (String, String) {
    let id = Some(last_harvest_game::pack_key(name))
        .filter(|k| !k.is_empty())
        .unwrap_or_else(|| "my-cards".into());
    let file = format!("{id}.pak");
    (id, file)
}

/// The storage key of a card of `kind`.
pub fn card_key(kind: Kind, id: &str) -> String {
    match kind {
        Kind::Enemy => format!("{ENEMY_KEY}{id}"),
        Kind::Player => format!("{PLAYER_KEY}{id}"),
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Bytes as Base64, for a store that keeps only text.
pub fn to_text(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

/// Each byte's place in the alphabet, or 64 for one outside it.
const DIGITS: [u8; 256] = {
    let mut all = [64; 256];
    let mut i = 0;
    while i < 64 {
        all[ALPHABET[i] as usize] = i as u8;
        i += 1;
    }
    all
};

pub fn from_text(text: &str) -> Option<Vec<u8>> {
    let digit = |c: u8| Some(u32::from(DIGITS[usize::from(c)])).filter(|&v| v < 64);
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for chunk in text.as_bytes().chunks(4) {
        let pad = chunk.iter().filter(|&&c| c == b'=').count();
        if pad > 2 {
            return None;
        }
        let n = chunk
            .iter()
            .take(4 - pad)
            .enumerate()
            .try_fold(0u32, |n, (i, &c)| Some(n | digit(c)? << (18 - 6 * i)))?;
        out.extend((0..3 - pad).map(|i| (n >> (16 - 8 * i)) as u8));
    }
    Some(out)
}

/// Whether `key` is something the card editor keeps: a card, prop, map, data file or the pack's name,
/// manifest and parts.
pub fn is_editor_key(key: &str) -> bool {
    [PACK_NAME_KEY, PACK_MANIFEST_KEY].contains(&key)
        || [
            ENEMY_KEY,
            PLAYER_KEY,
            PROP_KEY,
            MAP_KEY,
            TABLE_KEY,
            SPRITE_KEY,
            PACK_PART_KEY,
        ]
        .iter()
        .any(|p| key.starts_with(p))
}

/// The card editor's work as text by key: `moved` is what it has in IndexedDB, or none while it has all of its work
/// in local storage still. Once moved, local storage adds only keys an older editor saved since.
pub fn work(
    moved: Option<Vec<(String, String)>>,
    local: Vec<(String, String)>,
) -> Vec<(String, String)> {
    let mut all = moved.unwrap_or_default();
    for (key, text) in local {
        if is_editor_key(&key) && !all.iter().any(|(k, _)| *k == key) {
            all.push((key, text));
        }
    }
    all
}

/// The editor's work among `entries`, as the files Export all would pack, by their paths in a pack;
/// other keys are skipped, and an entry that won't decode is noted.
pub fn editor_files(
    entries: impl IntoIterator<Item = (String, String)>,
    problems: &mut Vec<String>,
) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for (key, value) in entries {
        let binary =
            |dir: &str, id: &str, ext: &str| (format!("{dir}{id}{ext}"), from_text(&value));
        let (path, bytes) = if let Some(id) = key.strip_prefix(ENEMY_KEY) {
            binary(ENEMY_CARDS, id, Kind::Enemy.extension())
        } else if let Some(id) = key.strip_prefix(PLAYER_KEY) {
            binary(PLAYER_CARDS, id, Kind::Player.extension())
        } else if let Some(id) = key.strip_prefix(PROP_KEY) {
            binary(PROPS, id, prop::EXTENSION)
        } else if let Some(id) = key.strip_prefix(MAP_KEY) {
            (
                format!("{MAPS}{id}{}", last_harvest_game::MAP_EXTENSION),
                Some(value.into_bytes()),
            )
        } else if let Some(file) = key.strip_prefix(SPRITE_KEY) {
            (format!("{SPRITES}{file}"), from_text(&value))
        } else if let Some(file) = key.strip_prefix(TABLE_KEY) {
            (file.to_string(), Some(value.into_bytes()))
        } else {
            continue;
        };
        match bytes {
            Some(b) => files.push((path, b)),
            None => problems.push(format!("{path}: the card editor's copy is damaged")),
        }
    }
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_name_gives_its_id_and_file() {
        assert_eq!(
            pack_file("Thanksgiving"),
            ("thanksgiving".into(), "thanksgiving.pak".into())
        );
        assert_eq!(
            pack_file("Night of the Dead!"),
            ("night-of-the-dead".into(), "night-of-the-dead.pak".into())
        );
        assert_eq!(pack_file("  "), ("my-cards".into(), "my-cards.pak".into()));
    }

    #[test]
    fn text_round_trips() {
        for n in 0..8 {
            let bytes: Vec<u8> = (0..n).map(|i| (i * 37 + 200) as u8).collect();
            assert_eq!(from_text(&to_text(&bytes)), Some(bytes));
        }
        assert_eq!(from_text("a==="), None);
        assert_eq!(from_text("ab-d"), None);
    }

    #[test]
    fn work_is_read_from_where_the_editor_last_kept_it() {
        let of = |all: &[(&str, &str)]| -> Vec<(String, String)> {
            let own = |(k, t): &(&str, &str)| (format!("{MAP_KEY}{k}"), t.to_string());
            all.iter().map(own).collect()
        };
        let mut old = of(&[("yard", "old"), ("pen", "old")]);
        old.push(("last-harvest-save".into(), "the game's".into()));
        assert_eq!(
            work(None, old.clone()),
            of(&[("yard", "old"), ("pen", "old")])
        );
        assert_eq!(
            work(Some(of(&[("yard", "new")])), old.clone()),
            of(&[("yard", "new"), ("pen", "old")]),
            "never the older copy of one kept since"
        );
        assert_eq!(
            work(Some(of(&[("yard", "new")])), Vec::new()),
            of(&[("yard", "new")])
        );
        assert!(work(Some(Vec::new()), Vec::new()).is_empty());
    }

    #[test]
    fn clearing_takes_every_kind_of_key_the_editor_keeps_and_nothing_else() {
        let mut storage: Vec<String> = vec![
            card_key(Kind::Enemy, "biter"),
            card_key(Kind::Player, "me"),
            format!("{PROP_KEY}crate"),
            format!("{MAP_KEY}yard"),
            format!("{TABLE_KEY}tuning.txt"),
            format!("{TABLE_KEY}farms/kd.ground.txt"),
            format!("{SPRITE_KEY}CAR_H/0.png"),
            PACK_NAME_KEY.to_string(),
            PACK_MANIFEST_KEY.to_string(),
            format!("{PACK_PART_KEY}ground.txt"),
            "save.txt".to_string(),
        ];
        storage.retain(|k| !is_editor_key(k));
        assert_eq!(storage, ["save.txt"]);
    }

    #[test]
    fn the_editors_keys_become_pack_paths() {
        let entries = [
            (card_key(Kind::Enemy, "biter"), to_text(b"png")),
            (card_key(Kind::Player, "me"), to_text(b"me")),
            (format!("{PROP_KEY}crate"), to_text(b"prop")),
            (format!("{MAP_KEY}yard"), "map".to_string()),
            (format!("{TABLE_KEY}tuning.txt"), "t".to_string()),
            (format!("{TABLE_KEY}farms/kd.ground.txt"), "g".to_string()),
            (format!("{SPRITE_KEY}CAR_H/stand.txt"), to_text(b"ground")),
            (format!("{PACK_PART_KEY}ground.txt"), "[g]".to_string()),
            ("save.txt".to_string(), "not the editor's".to_string()),
            (card_key(Kind::Enemy, "bad"), "!!!!".to_string()),
        ];
        let mut problems = Vec::new();
        let files = editor_files(entries.map(|(k, v)| (k, v)), &mut problems);
        let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        let map = format!("maps/yard{}", last_harvest_game::MAP_EXTENSION);
        assert_eq!(
            paths,
            [
                "enemies/biter.enemy.png",
                "farms/kd.ground.txt",
                map.as_str(),
                "players/me.player.png",
                "props/crate.prop.png",
                "sprites/CAR_H/stand.txt",
                "tuning.txt"
            ]
        );
        assert_eq!(files[0].1, b"png");
        assert_eq!(
            problems,
            ["enemies/bad.enemy.png: the card editor's copy is damaged"]
        );
    }
}
