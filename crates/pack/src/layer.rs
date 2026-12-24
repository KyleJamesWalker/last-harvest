//! Reads the content layer a host shares: a pack like any other, but from someone on the network, so held to tighter
//! limits than a pack the player chose, and refused whole over anything the game wouldn't use.

use std::collections::HashMap;
use std::io::Cursor;

use crate::pak::{ATLAS, FONT, MANIFEST, Pak, SOUNDS, unzip};

/// The most bytes a layer can be as sent.
pub const LAYER_MAX: usize = 16 << 20;
const MAX_UNPACKED: u64 = 32 << 20;
const MAX_FILE: u64 = 8 << 20;
const MAX_FILES: usize = 512;
const MAX_NAME: usize = 96;
/// Tables, maps and other text.
const MAX_TEXT: usize = 1 << 20;
const MAX_SOUNDS: usize = 64;
/// All its pictures' pixels together, 4 bytes each once decoded.
const MAX_PIXELS: u64 = 4 << 20;

/// Reads a layer. An error names no file, since the player's logs mustn't list a host's content.
pub fn read_layer(bytes: &[u8]) -> Result<Pak, &'static str> {
    if bytes.len() > LAYER_MAX {
        return Err("too big");
    }
    // The archive reader takes in every entry's header before saying how many there are.
    if bytes.windows(4).filter(|w| *w == b"PK\x01\x02").count() > MAX_FILES {
        return Err("too many files");
    }
    let files = unzip(Cursor::new(bytes), MAX_FILE, MAX_UNPACKED).map_err(|_| "it won't unpack")?;
    check_files(&files)?;
    let pak = Pak::of(files).map_err(|_| "its manifest won't read")?;
    if !pak.unread().is_empty() {
        return Err("it has a file the game doesn't read");
    }
    pak.check_mod().map_err(|_| "its tables won't read")?;
    if pak.sprites().iter().any(Result::is_err) {
        return Err("its sprites won't read");
    }
    Ok(pak)
}

fn check_files(files: &HashMap<String, Vec<u8>>) -> Result<(), &'static str> {
    let (mut sounds, mut pixels) = (0, 0u64);
    for (name, bytes) in files {
        if name.len() > MAX_NAME || !name.bytes().all(|b| b.is_ascii_graphic() || b == b' ') {
            return Err("a file's name is wrong");
        }
        if [ATLAS, FONT].contains(&name.as_str()) {
            return Err("it has a file a host can't share");
        }
        if name.ends_with(".png") {
            pixels += picture_pixels(bytes).ok_or("a picture won't read")?;
            if pixels > MAX_PIXELS {
                return Err("its pictures are too big");
            }
        } else if name.starts_with(SOUNDS) {
            sounds += 1;
            if sounds > MAX_SOUNDS {
                return Err("too many sounds");
            }
        } else if bytes.len() > MAX_TEXT || std::str::from_utf8(bytes).is_err() {
            return Err("a table won't read");
        }
    }
    if !files.contains_key(MANIFEST) {
        return Err("its manifest won't read");
    }
    Ok(())
}

/// How many pixels a PNG says it has, from its header.
fn picture_pixels(png: &[u8]) -> Option<u64> {
    let header = png.get(..24)?;
    if &header[..8] != b"\x89PNG\r\n\x1a\n" || &header[12..16] != b"IHDR" {
        return None;
    }
    let side = |at: usize| u32::from_be_bytes(header[at..at + 4].try_into().unwrap()) as u64;
    Some(side(16) * side(20))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{card, mod_manifest, prop, write};

    fn zip(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut all = vec![(MANIFEST.to_string(), mod_manifest("shared").into_bytes())];
        all.extend(files.iter().map(|(n, b)| (n.to_string(), b.clone())));
        let mut out = Cursor::new(Vec::new());
        write(&mut out, &all).unwrap();
        out.into_inner()
    }

    fn whole() -> Vec<u8> {
        zip(&[
            (
                "enemies/test.enemy.png",
                card::write("[test]\nhp 9\n", 48, 80, &[255; 48 * 80 * 4]).unwrap(),
            ),
            (
                "props/crate.prop.png",
                prop::write("[crate]", 8, 8, &[255; 256]).unwrap(),
            ),
            (
                "add/powerups.txt",
                b"[test_hat]\nname Hat\nkind passive\nicon WHITE\narmor 1\n".to_vec(),
            ),
            ("sounds/shot.ogg", vec![1; 300]),
        ])
    }

    #[test]
    fn a_whole_layer_reads() {
        let pak = read_layer(&whole()).unwrap();
        assert_eq!(pak.paths().len(), 5);
    }

    #[test]
    fn a_layer_says_where_it_comes_from_in_short_plain_words() {
        let origin = |lines: &str| {
            let manifest = format!("{}{lines}", mod_manifest("shared"));
            let mut out = Cursor::new(Vec::new());
            write(&mut out, &[(MANIFEST.to_string(), manifest.into_bytes())]).unwrap();
            read_layer(&out.into_inner()).unwrap().origin()
        };
        let o =
            origin("from = \"the test shop\"\nfrom_es = \"la tienda\"\nsteam_app = 480\n").unwrap();
        assert_eq!(
            (o.from.base(), o.from.line("es")),
            ("the test shop", Some("la tienda"))
        );
        assert_eq!(o.steam_app, Some(480));
        assert_eq!(
            origin("from = \"x\"\nsteam_app = \"480/../x\"\n")
                .unwrap()
                .steam_app,
            None
        );
        assert!(origin("steam_app = 480\n").is_none());
        assert!(origin(&format!("from = \"{}\"\n", "x".repeat(41))).is_none());
    }

    #[test]
    fn a_layer_over_a_limit_or_with_a_stray_file_is_refused() {
        let blank = |w, h| {
            let mut out = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
            out.extend(u32::to_be_bytes(w));
            out.extend(u32::to_be_bytes(h));
            out
        };
        for (files, says) in [
            (vec![("run.sh", b"x".to_vec())], "doesn't read"),
            (vec![("../powerups.txt", b"x".to_vec())], "doesn't read"),
            (vec![("maps/\u{e9}.map.txt", b"x".to_vec())], "name"),
            (vec![(ATLAS, vec![0; 9])], "can't share"),
            (vec![(FONT, vec![0; 9])], "can't share"),
            (vec![("tuning.txt", vec![b'#'; MAX_TEXT + 1])], "table"),
            (vec![("tuning.txt", vec![0xFF])], "table"),
            (
                vec![("powerups.txt", b"[pistol]\nkind x\n".to_vec())],
                "tables",
            ),
            (
                vec![("enemies/a.enemy.png", blank(u32::MAX, u32::MAX))],
                "too big",
            ),
            (
                vec![
                    ("enemies/a.enemy.png", blank(2048, 1024)),
                    ("enemies/b.enemy.png", blank(2048, 1025)),
                ],
                "too big",
            ),
            (vec![("enemies/a.enemy.png", b"GIF89a".to_vec())], "picture"),
            (
                vec![("sounds/a.ogg", vec![0; MAX_FILE as usize + 1])],
                "unpack",
            ),
            (
                vec![("sprites/NONE/stand.txt", b"slab 2".to_vec())],
                "sprites",
            ),
        ] {
            let e = read_layer(&zip(&files)).err().unwrap();
            assert!(e.contains(says), "{}: {e}", files[0].0);
        }
        let names: Vec<String> = (0..MAX_FILES)
            .map(|i| format!("maps/{i}.map.txt"))
            .collect();
        let many: Vec<(&str, Vec<u8>)> = names.iter().map(|n| (n.as_str(), Vec::new())).collect();
        assert_eq!(read_layer(&zip(&many)).err(), Some("too many files"));
        assert_eq!(read_layer(&vec![0; LAYER_MAX + 1]).err(), Some("too big"));
    }

    #[test]
    fn a_damaged_layer_is_read_or_refused_and_never_panics() {
        let whole = whole();
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = |n: usize| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng % n as u64) as usize
        };
        for _ in 0..3_000 {
            let mut bytes = whole.clone();
            for _ in 0..=next(6) {
                let at = next(bytes.len());
                match next(4) {
                    0 => bytes[at] = next(256) as u8,
                    1 => bytes[at] ^= 1 << next(8),
                    2 => bytes.truncate(at.max(1)),
                    _ => {
                        let end = (at + 4).min(bytes.len());
                        bytes[at..end].fill([0, 0xFF][next(2)]);
                    }
                }
            }
            read_layer(&bytes).ok();
        }
    }
}
