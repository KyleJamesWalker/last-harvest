//! Cards: a PNG of a figure's frames, five rows down, with its text in a compressed `iTXt` chunk, so one image file
//! shares the art and the numbers together. The rows walk front, side and back, then flash and hurt with one frame per
//! facing; a `last-harvest-rows` chunk of 6 adds a dead row, and one of 9 attack rows under that. A card with a `depth`
//! line of `tops` or `tops+sides` has a Top strip for each row under them all, one below another at the left, each as
//! wide as a frame and 3 game pixels tall. An enemy card's text is its `enemies.txt` section, whose `walk` sets how
//! many frames its walking rows have (3 when left out), and the sheet is as wide as its longest row; a player card's is
//! its id and settings, `walk` among them. Its `shoot` line puts shooting rows, as long as the walking ones, where an
//! enemy's attack rows go.

use last_harvest_game::data::Card;
use last_harvest_game::detail::Detail;
use last_harvest_game::{
    CARD_MAX_FRAME as MAX_FRAME, Depth, FIGURE_DEPTH, MAX_PLAYER_WALK, MAX_WALK,
};

pub const KEYWORD: &str = "last-harvest-enemy";
/// The biggest sheet a card of `kind` can have: its longest walk across and nine rows down, of 64-pixel frames, and a
/// Top strip for each row. Checked before decoding, since a card may come from anyone.
fn max_sheet(kind: Kind) -> [u32; 2] {
    let walk = match kind {
        Kind::Enemy => MAX_WALK,
        Kind::Player => MAX_PLAYER_WALK,
    };
    [
        walk as u32 * MAX_FRAME * MAX_DETAIL,
        9 * (MAX_FRAME + FIGURE_DEPTH) * MAX_DETAIL,
    ]
}
const MAX_DETAIL: u32 = 4;
/// How many of a card's pixels make one game pixel, when more than one. Its own chunk, so a game from before it reads
/// the card, drawn that many times bigger.
const DETAIL_KEYWORD: &str = "last-harvest-detail";
/// How many pixels of a card's or prop's own grid make one game pixel, when more than one. Its own chunk, so a game from
/// before it draws the file at the same size.
const GRID_KEYWORD: &str = "last-harvest-grid";
const ROWS_KEYWORD: &str = "last-harvest-rows";
/// Where a player card wears its ready grenade, as `worn::parse_card` reads it. Its own chunk, so a game from before
/// it reads the card all the same.
const WORN_KEYWORD: &str = "last-harvest-worn";
/// An enemy card's own death sound, an Ogg or WAV file whole: a private ancillary chunk, so a game from before it
/// reads the card all the same.
const SOUND_CHUNK: [u8; 4] = *b"lhSd";
/// The biggest death sound a card may carry. Checked before reading it, since a card may come from anyone.
pub const MAX_SOUND: usize = 512 * 1024;
/// What an enemy card's file name ends in: still a PNG, so it previews anywhere, but named as a card.
pub const EXTENSION: &str = ".enemy.png";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Enemy,
    Player,
}

impl Kind {
    pub fn keyword(self) -> &'static str {
        match self {
            Kind::Enemy => KEYWORD,
            Kind::Player => "last-harvest-player",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Kind::Enemy => EXTENSION,
            Kind::Player => ".player.png",
        }
    }

    /// The kind a file name says a card is.
    pub fn of(name: &str) -> Option<Kind> {
        [Kind::Enemy, Kind::Player]
            .into_iter()
            .find(|k| name.ends_with(k.extension()))
    }

    fn noun(self) -> &'static str {
        match self {
            Kind::Enemy => "an enemy card",
            Kind::Player => "a player card",
        }
    }
}

/// Reads an enemy card; `name` is for messages.
pub fn read(name: &str, bytes: &[u8]) -> Result<Card, String> {
    read_as(Kind::Enemy, name, bytes)
}

/// A card-like PNG as read: its text, its size, its RGBA pixels, and its rows chunk if it has one.
pub(crate) struct Decoded {
    pub text: String,
    pub w: u32,
    pub h: u32,
    pub sheet: Vec<u8>,
    pub rows: Option<String>,
    pub worn: Option<String>,
    pub detail: Result<Detail, String>,
}

/// Reads a plain PNG no bigger than `max` as its size and RGBA; `name` is for messages.
pub(crate) fn decode_plain(
    name: &str,
    bytes: &[u8],
    max: u32,
) -> Result<([u32; 2], Vec<u8>), String> {
    let fail = |e: &dyn std::fmt::Display| format!("{name}: {e}");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| fail(&e))?;
    let (w, h) = (reader.info().width, reader.info().height);
    if w > max || h > max {
        return Err(fail(&format!("{w}x{h} is bigger than {max}x{max}")));
    }
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| fail(&"the image is too big to decode"))?
    ];
    let frame = reader.next_frame(&mut buf).map_err(|e| fail(&e))?;
    buf.truncate(frame.buffer_size());
    let rgba = match frame.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        other => return Err(fail(&format!("unexpected color type {other:?}"))),
    };
    Ok(([w, h], rgba))
}

/// Reads a PNG no bigger than `max` with its text under `keyword`; `noun` and `name` are for messages. The size is
/// checked before decoding, since the file may come from anyone.
pub(crate) fn decode(
    keyword: &str,
    noun: &str,
    name: &str,
    bytes: &[u8],
    max: [u32; 2],
) -> Result<Decoded, String> {
    let fail = |e: &dyn std::fmt::Display| format!("{name}: {e}");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| fail(&e))?;
    let (w, h) = (reader.info().width, reader.info().height);
    if w > max[0] || h > max[1] {
        return Err(fail(&format!(
            "{w}x{h} is bigger than {noun} can be, {}x{}",
            max[0], max[1]
        )));
    }
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| fail(&"the image is too big to decode"))?
    ];
    let frame = reader.next_frame(&mut buf).map_err(|e| fail(&e))?;
    buf.truncate(frame.buffer_size());
    let sheet = match frame.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        other => return Err(fail(&format!("unexpected color type {other:?}"))),
    };
    reader.finish().map_err(|e| fail(&e))?;
    let text = reader
        .info()
        .utf8_text
        .iter()
        .find(|t| t.keyword == keyword)
        .ok_or_else(|| fail(&format!("no {keyword} text, so not {noun}")))?;
    let mut text = text.clone();
    text.decompress_text().map_err(|e| fail(&e))?;
    let text = text.get_text().map_err(|e| fail(&e))?;
    let latin1 = |key: &str| {
        reader
            .info()
            .uncompressed_latin1_text
            .iter()
            .find(|t| t.keyword == key)
            .map(|t| t.text.clone())
    };
    let (rows, worn) = (latin1(ROWS_KEYWORD), latin1(WORN_KEYWORD));
    let detail = detail_of(latin1(DETAIL_KEYWORD), latin1(GRID_KEYWORD));
    Ok(Decoded {
        text,
        w: frame.width,
        h: frame.height,
        sheet,
        rows,
        worn,
        detail,
    })
}

/// The detail a file's chunks say, `Detail::HALF` without any.
fn detail_of(texels: Option<String>, grid: Option<String>) -> Result<Detail, String> {
    let number = |chunk: &Option<String>| chunk.as_ref().map_or(Some(1), |t| t.parse().ok());
    number(&texels)
        .zip(number(&grid))
        .and_then(|(texels, grid)| Detail::of(texels, grid))
        .ok_or_else(|| {
            let said = |chunk: Option<String>| chunk.unwrap_or_else(|| "1".into());
            format!(
                "{DETAIL_KEYWORD} is {:?} and {GRID_KEYWORD} is {:?}, but a detail is 1, 2 or 4 on grid 1, or 2, 4 or 8 on grid 2",
                said(texels),
                said(grid)
            )
        })
}

/// Writes a PNG of an RGBA sheet `w` by `h` with `text` under `keyword`, and rows, worn and detail chunks when given.
#[allow(clippy::too_many_arguments)]
pub(crate) fn encode(
    keyword: &str,
    text: &str,
    w: u32,
    h: u32,
    rows: Option<&str>,
    worn: &str,
    detail: Detail,
    sheet: &[u8],
) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    let mut chunk = png::text_metadata::ITXtChunk::new(keyword, text);
    chunk.compress_text().map_err(|e| e.to_string())?;
    writer.write_text_chunk(&chunk).map_err(|e| e.to_string())?;
    if let Some(rows) = rows {
        writer
            .write_text_chunk(&png::text_metadata::TEXtChunk::new(ROWS_KEYWORD, rows))
            .map_err(|e| e.to_string())?;
    }
    if !worn.is_empty() {
        writer
            .write_text_chunk(&png::text_metadata::TEXtChunk::new(WORN_KEYWORD, worn))
            .map_err(|e| e.to_string())?;
    }
    for (keyword, value) in [(DETAIL_KEYWORD, detail.texels), (GRID_KEYWORD, detail.grid)] {
        if value > 1 {
            let chunk = png::text_metadata::TEXtChunk::new(keyword, value.to_string());
            writer.write_text_chunk(&chunk).map_err(|e| e.to_string())?;
        }
    }
    writer.write_image_data(sheet).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

/// Reads a card of `kind`; `name` is for messages.
pub fn read_as(kind: Kind, name: &str, bytes: &[u8]) -> Result<Card, String> {
    let fail = |e: &dyn std::fmt::Display| format!("{name}: {e}");
    let Decoded {
        text,
        w,
        h,
        sheet,
        rows,
        worn,
        detail,
    } = decode(kind.keyword(), kind.noun(), name, bytes, max_sheet(kind))?;
    let detail = detail.map_err(|e| fail(&e))?;
    if !last_harvest_game::card_takes(detail) {
        return Err(fail(&format!(
            "its detail is {}, but a card's is at most 2",
            detail.name()
        )));
    }
    // A text the game can't read is left to the game to refuse, unless its sheet needs it.
    let shape = shape(kind, &text);
    let misread = |e: String| fail(&shape.as_ref().err().unwrap_or(&e));
    let &Shape { cols, nine } = shape.as_ref().unwrap_or(&Shape {
        cols: 3,
        nine: false,
    });
    let rows = match rows.as_deref().map_or(Ok(5), str::parse::<u32>) {
        Ok(9) if nine => 9,
        Ok(n @ (5 | 6)) if !nine => n,
        _ => {
            let line = match kind {
                Kind::Enemy => "an attack",
                Kind::Player => "a shoot",
            };
            return Err(misread(format!(
                "{ROWS_KEYWORD} is {}, but a card has 5 or 6 rows, or 9 with {line} line",
                rows.as_deref().unwrap_or("missing")
            )));
        }
    };
    let strip = if Depth::painted_in(&text) {
        FIGURE_DEPTH * detail.texels as u32
    } else {
        0
    };
    if w % cols != 0 || h % rows != 0 || h / rows <= strip {
        let strips = if strip > 0 {
            format!(", with a strip {strip} pixels tall for each row")
        } else {
            String::new()
        };
        return Err(misread(format!(
            "{w}x{h} doesn't split into {cols} frames across and {rows} down{strips}"
        )));
    }
    let frame = [w / cols, h / rows - strip];
    let most = last_harvest_game::card_frame_most(detail);
    if frame.iter().any(|&side| side > most) {
        return Err(fail(&format!(
            "its frames are {}x{}, but the game draws them at most {most} pixels a side at detail {}",
            frame[0],
            frame[1],
            detail.name()
        )));
    }
    // A chunk this game can't read only costs the card its grenade's place, so a newer card still loads.
    let worn = worn
        .filter(|w| kind == Kind::Player && last_harvest_game::worn::parse_card(w).is_ok())
        .unwrap_or_default();
    Ok(Card {
        detail,
        worn,
        name: name.to_string(),
        text,
        frame,
        sheet,
    })
}

/// How a card's text says its sheet splits.
pub struct Shape {
    /// Frames across.
    pub cols: u32,
    /// It has all nine rows, the last three an enemy's attack or a player's shooting.
    pub nine: bool,
}

/// How the sheet of a card of `kind` with `text` splits.
pub fn shape(kind: Kind, text: &str) -> Result<Shape, String> {
    let (cols, nine) = match kind {
        Kind::Enemy => {
            let f = last_harvest_game::card_fields(text)?;
            (f.cols(), f.attack > 0)
        }
        Kind::Player => last_harvest_game::player_sheet(text)?,
    };
    Ok(Shape {
        cols: cols as u32,
        nine,
    })
}

/// Writes an enemy card on the older grid from its text and a five-row RGBA sheet `w` by `h` pixels.
pub fn write(text: &str, w: u32, h: u32, sheet: &[u8]) -> Result<Vec<u8>, String> {
    write_as(Kind::Enemy, text, "", Detail::HALF, w, h, 5, sheet)
}

/// Writes a card of `kind` from its text, its worn chunk (none when empty), its detail and an RGBA sheet `w` by `h`
/// pixels, `rows` (5, 6 with a dead row, or 9 with attack or shooting rows) down, then any Top strips.
#[allow(clippy::too_many_arguments)]
pub fn write_as(
    kind: Kind,
    text: &str,
    worn: &str,
    detail: Detail,
    w: u32,
    h: u32,
    rows: u32,
    sheet: &[u8],
) -> Result<Vec<u8>, String> {
    encode(
        kind.keyword(),
        text,
        w,
        h,
        (rows > 5).then(|| rows.to_string()).as_deref(),
        worn,
        detail,
        sheet,
    )
}

/// What a sound file is by its first bytes, `ogg` or `wav`; None for anything else.
pub fn sound_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [b'O', b'g', b'g', b'S', ..] => Some("ogg"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'A',
            b'V',
            b'E',
            ..,
        ] => Some("wav"),
        _ => None,
    }
}

/// A PNG's chunks after its signature, each whole: length, type, data and CRC.
fn chunks(png: &[u8]) -> Result<Vec<&[u8]>, String> {
    let (mut out, mut at) = (
        Vec::new(),
        png.get(..8)
            .filter(|s| *s == b"\x89PNG\r\n\x1a\n")
            .ok_or("not a PNG")?
            .len(),
    );
    while at < png.len() {
        let len = png
            .get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or("the PNG is cut short")?;
        let whole = png
            .get(at..at.saturating_add(len).saturating_add(12))
            .ok_or("the PNG is cut short")?;
        out.push(whole);
        at += whole.len();
    }
    Ok(out)
}

/// A card's own death sound, as its kind (`ogg` or `wav`) and bytes; None when it has none. One too big, damaged
/// or not a sound is refused unread.
pub fn sound(png: &[u8]) -> Result<Option<(&'static str, &[u8])>, String> {
    let Some(whole) = chunks(png)?.into_iter().find(|c| c[4..8] == SOUND_CHUNK) else {
        return Ok(None);
    };
    let data = &whole[8..whole.len() - 4];
    if data.len() > MAX_SOUND {
        return Err(format!(
            "its death sound is {} KB, but a card's may be at most {} KB",
            data.len() / 1024,
            MAX_SOUND / 1024
        ));
    }
    let (body, crc) = whole[4..].split_at(whole.len() - 8);
    if crc32fast::hash(body).to_be_bytes() != crc {
        return Err("its death sound is damaged".into());
    }
    sound_kind(data)
        .map(|k| Some((k, data)))
        .ok_or_else(|| "its death sound isn't an Ogg or WAV".into())
}

/// A card's PNG carrying `sound` as its own death sound in place of any it had, or none.
pub fn with_sound(png: &[u8], sound: Option<&[u8]>) -> Result<Vec<u8>, String> {
    if let Some(s) = sound {
        sound_kind(s).ok_or("a death sound is an Ogg or WAV")?;
        if s.len() > MAX_SOUND {
            return Err(format!(
                "a card's death sound may be at most {} KB",
                MAX_SOUND / 1024
            ));
        }
    }
    let mut out = png[..8].to_vec();
    for whole in chunks(png)? {
        if &whole[4..8] == b"IEND"
            && let Some(s) = sound
        {
            let body = [&SOUND_CHUNK[..], s].concat();
            out.extend((s.len() as u32).to_be_bytes());
            out.extend(&body);
            out.extend(crc32fast::hash(&body).to_be_bytes());
        }
        if whole[4..8] != SOUND_CHUNK {
            out.extend(whole);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An Ogg of `n` bytes, as far as its first bytes say.
    fn ogg(n: usize) -> Vec<u8> {
        [b"OggS".as_slice(), &vec![7; n - 4]].concat()
    }

    #[test]
    fn a_card_carries_its_own_death_sound_and_an_older_reader_never_minds() {
        let sheet = vec![9u8; 3 * 8 * 5 * 8 * 4];
        let plain = write("[ghoul]\nsound kill-ghoul", 24, 40, &sheet).unwrap();
        assert_eq!(sound(&plain), Ok(None));
        let loud = with_sound(&plain, Some(&ogg(MAX_SOUND))).unwrap();
        assert_eq!(sound(&loud), Ok(Some(("ogg", &ogg(MAX_SOUND)[..]))));
        let card = read("ghoul.enemy.png", &loud).unwrap();
        assert_eq!(
            (card.text, card.sheet),
            ("[ghoul]\nsound kill-ghoul".to_string(), sheet),
            "a reader that knows nothing of the chunk reads the card as ever"
        );
        let wav = [b"RIFF\0\0\0\0WAVE".as_slice(), &[1; 20]].concat();
        let swapped = with_sound(&loud, Some(&wav)).unwrap();
        assert_eq!(
            sound(&swapped),
            Ok(Some(("wav", &wav[..]))),
            "a new sound replaces the old"
        );
        assert_eq!(
            with_sound(&swapped, None).unwrap(),
            plain,
            "and none leaves the card as it was"
        );
        assert!(with_sound(&plain, Some(b"ID3 mp3")).is_err());
        assert!(with_sound(&plain, Some(&ogg(MAX_SOUND + 1))).is_err());
    }

    #[test]
    fn a_painted_card_holds_a_strip_for_each_row_and_no_other_does() {
        for kind in [Kind::Enemy, Kind::Player] {
            for (texels, grid) in [(1, 1), (2, 1), (4, 1), (2, 2), (4, 2)] {
                let detail = Detail { texels, grid };
                let d = u32::from(texels);
                let read = |line: &str, rows: u32, strip: u32| {
                    let h = rows * (d + strip);
                    let sheet: Vec<u8> = (0..3 * d * h * 4).map(|i| i as u8).collect();
                    let text = format!("[a]\n{line}");
                    write_as(kind, &text, "", detail, 3 * d, h, rows, &sheet)
                        .and_then(|png| read_as(kind, "a.png", &png))
                        .map(|c| (c.frame, c.sheet.len() == sheet.len()))
                };
                for line in ["", "depth edge", "depth black"] {
                    assert_eq!(read(line, 5, 0), Ok(([d, d], true)), "{line}");
                }
                for line in ["depth tops", "depth tops+sides"] {
                    assert_eq!(read(line, 5, 3 * d), Ok(([d, d], true)), "{line}");
                    assert_eq!(read(line, 6, 3 * d), Ok(([d, d], true)), "{line}");
                    assert!(read(line, 5, 0).is_err(), "{line}, but no strips");
                }
            }
        }
    }

    #[test]
    fn a_death_sound_too_big_or_damaged_is_refused_unread() {
        let plain = write("[a]", 3, 5, &[0; 3 * 5 * 4]).unwrap();
        let big = ogg(MAX_SOUND + 1);
        let body = [b"lhSd".as_slice(), &big].concat();
        let iend = plain.len() - 12;
        let sneaked = [
            &plain[..iend],
            &(big.len() as u32).to_be_bytes(),
            &body,
            &[0; 4],
            &plain[iend..],
        ]
        .concat();
        assert!(
            sound(&sneaked).err().unwrap().contains("at most 512 KB"),
            "the size is refused before the CRC is even checked"
        );
        let mut damaged = with_sound(&plain, Some(&ogg(64))).unwrap();
        damaged[iend + 20] ^= 1;
        assert_eq!(sound(&damaged), Err("its death sound is damaged".into()));
        assert!(sound(&plain[..plain.len() - 3]).is_err(), "a PNG cut short");
    }

    #[test]
    fn a_card_round_trips_its_text_and_frames() {
        let (w, h) = (3 * 12, 5 * 20);
        let sheet: Vec<u8> = (0..w * h)
            .flat_map(|i| [(i % 256) as u8, 7, 9, if i % 3 == 0 { 0 } else { 255 }])
            .collect();
        let text = "[ghoul]\nname Ghoul — fast\nabout Quick, and it never stops.\nhp 40\n";
        let card = read("ghoul.enemy.png", &write(text, w, h, &sheet).unwrap()).unwrap();
        assert_eq!(card.text, text);
        assert_eq!(
            last_harvest_game::card_fields(&card.text).unwrap().about,
            "Quick, and it never stops."
        );
        assert_eq!(card.frame, [12, 20]);
        assert_eq!(card.sheet, sheet);
    }

    #[test]
    fn a_player_card_keeps_its_own_keyword() {
        let sheet = vec![9u8; 3 * 8 * 5 * 8 * 4];
        let bytes = write_as(
            Kind::Player,
            "[jo]\nname Jo\nabout Up early.",
            "",
            Detail::HALF,
            24,
            40,
            5,
            &sheet,
        )
        .unwrap();
        let card = read_as(Kind::Player, "jo.player.png", &bytes).unwrap();
        assert_eq!(
            (card.text.as_str(), card.frame),
            ("[jo]\nname Jo\nabout Up early.", [8, 8])
        );
        assert!(
            read("jo.player.png", &bytes)
                .err()
                .unwrap()
                .contains("not an enemy card"),
            "an enemy card is a different kind"
        );
        assert_eq!(Kind::of("jo.player.png"), Some(Kind::Player));
        assert_eq!(Kind::of("ghoul.enemy.png"), Some(Kind::Enemy));
        assert_eq!(Kind::of("ghoul.png"), None);
    }

    #[test]
    fn a_player_card_keeps_where_it_wears_its_grenade() {
        let sheet = vec![9u8; 3 * 8 * 5 * 8 * 4];
        let card = |kind, worn| {
            read_as(
                kind,
                "jo",
                &write_as(kind, "[jo]", worn, Detail::HALF, 24, 40, 5, &sheet).unwrap(),
            )
            .unwrap()
            .worn
        };
        assert_eq!(
            card(Kind::Player, "front 5 6\nback hide\n"),
            "front 5 6\nback hide\n"
        );
        assert_eq!(card(Kind::Player, ""), "");
        assert_eq!(
            card(Kind::Player, "wings 1 1"),
            "",
            "a chunk it can't read leaves the card, without it"
        );
        assert_eq!(
            card(Kind::Enemy, "front 5 6"),
            "",
            "only a player wears one"
        );
    }

    /// A player card of `side`-pixel frames as it reads back.
    fn round_trip(side: u32, texels: u8, grid: u8) -> Result<Card, String> {
        let sheet = vec![9u8; (3 * side * 5 * side * 4) as usize];
        let detail = Detail { texels, grid };
        let png = write_as(
            Kind::Player,
            "[jo]",
            "",
            detail,
            3 * side,
            5 * side,
            5,
            &sheet,
        );
        read_as(Kind::Player, "jo", &png.unwrap())
    }

    #[test]
    fn a_detail_chunk_lets_frames_run_past_the_limit_up_to_the_texture_cap() {
        for grid in [1, 2] {
            let fine = round_trip(2 * MAX_FRAME, 2, grid).unwrap();
            assert_eq!(fine.detail, Detail { texels: 2, grid });
            assert_eq!(fine.frame, [2 * MAX_FRAME; 2]);
            let over = round_trip(4 * MAX_FRAME, 4, grid).err().unwrap();
            assert!(
                over.contains("at most 128 pixels a side at detail 2"),
                "held to the atlas's 128: {over}"
            );
        }
        let plain = round_trip(2 * MAX_FRAME, 1, 1).err().unwrap();
        assert!(plain.contains("at most 64 pixels"), "{plain}");
    }

    #[test]
    fn a_cards_chunks_say_its_detail_and_one_without_is_as_it_always_was() {
        for (texels, grid) in [(1, 1), (2, 1), (4, 1), (2, 2), (4, 2)] {
            let detail = Detail { texels, grid };
            assert_eq!(round_trip(8, texels, grid).unwrap().detail, detail);
        }
        let fine = round_trip(8, 8, 2).err().unwrap();
        assert!(
            fine.contains("its detail is 4, but a card's is at most 2"),
            "{fine}"
        );
        let bytes = |detail| {
            let sheet = vec![9u8; 24 * 40 * 4];
            write_as(Kind::Player, "[jo]", "", detail, 24, 40, 5, &sheet).unwrap()
        };
        let holds = |detail, keyword: &str| {
            let png = bytes(detail);
            png.windows(keyword.len()).any(|w| w == keyword.as_bytes())
        };
        assert!(!holds(Detail::HALF, DETAIL_KEYWORD) && !holds(Detail::HALF, GRID_KEYWORD));
        let old = Detail { texels: 2, grid: 1 };
        assert!(holds(old, DETAIL_KEYWORD) && !holds(old, GRID_KEYWORD));
        assert!(holds(Detail::PLAIN, DETAIL_KEYWORD) && holds(Detail::PLAIN, GRID_KEYWORD));
        for (texels, grid) in [(3, 1), (8, 1), (1, 2), (2, 3)] {
            let e = round_trip(8, texels, grid).err().unwrap();
            assert!(e.contains("a detail is 1, 2 or 4"), "{e}");
        }
    }

    #[test]
    fn a_rows_chunk_adds_a_dead_row() {
        let sheet = vec![9u8; 3 * 8 * 6 * 8 * 4];
        let bytes = write_as(Kind::Enemy, "[a]", "", Detail::HALF, 24, 48, 6, &sheet).unwrap();
        assert_eq!(read("a.enemy.png", &bytes).unwrap().frame, [8, 8]);
        let five = write("[a]", 24, 48, &sheet).unwrap();
        assert!(
            read("b.enemy.png", &five).is_err(),
            "48 tall with no chunk is five rows, which doesn't split"
        );
    }

    #[test]
    fn nine_rows_and_an_attack_line_go_together() {
        let sheet = vec![9u8; 4 * 8 * 9 * 8 * 4];
        let made = |kind, text: &str, rows| {
            write_as(
                kind,
                text,
                "",
                Detail::HALF,
                32,
                rows * 8,
                rows,
                &sheet[..(32 * rows * 8 * 4) as usize],
            )
            .unwrap()
        };
        let card = read("a", &made(Kind::Enemy, "[a]\nattack 4", 9)).unwrap();
        assert_eq!((card.frame, card.sheet.len()), ([8, 8], sheet.len()));
        for (text, rows) in [
            ("[a]\nattack 4", 5),
            ("[a]\nattack 4", 6),
            ("[a]\nwalk 4", 9),
        ] {
            let e = read("a", &made(Kind::Enemy, text, rows)).err().unwrap();
            assert!(e.contains("9 with an attack line"), "{e}");
        }
        for (text, rows) in [("[a]", 9), ("[a]\nwalk 8\nshoot", 6)] {
            let made = made(Kind::Player, text, rows);
            let e = read_as(Kind::Player, "a", &made).err().unwrap();
            assert!(e.contains("9 with a shoot line"), "{e}");
        }
    }

    #[test]
    fn a_player_card_walks_as_many_frames_as_it_says_and_shoots_in_as_many() {
        let made = |text: &str, across: u32, rows: u32| {
            let (w, h) = (across * 4, rows * 8);
            let sheet = vec![9u8; (w * h * 4) as usize];
            let bytes = write_as(Kind::Player, text, "", Detail::HALF, w, h, rows, &sheet).unwrap();
            read_as(Kind::Player, "a", &bytes).map(|c| c.frame)
        };
        assert_eq!(made("[a]", 3, 5), Ok([4, 8]));
        assert_eq!(made("[a]\nwalk 1", 3, 6), Ok([4, 8]));
        assert_eq!(made("[a]\nwalk 9", 9, 5), Ok([4, 8]));
        assert_eq!(made("[a]\nwalk 9\nshoot", 9, 9), Ok([4, 8]));
        assert_eq!(made("[a]\nwalk 16\nshoot", 16, 9), Ok([4, 8]));
        let narrow = made("[a]\nwalk 9\nshoot", 8, 9).unwrap_err();
        assert!(narrow.contains("9 frames across and 9 down"), "{narrow}");
        let long = made("[a]\nwalk 17\nshoot", 17, 9).unwrap_err();
        assert!(long.contains("walk is 1 to 16"), "{long}");
        assert_eq!(
            [Kind::Enemy, Kind::Player].map(|k| max_sheet(k)[0]),
            [2048, 4096],
            "only a player's sheet is let in so wide"
        );
    }

    #[test]
    fn a_sheet_too_big_for_a_card_is_refused_before_decoding() {
        let mut big = Vec::new();
        let mut encoder = png::Encoder::new(&mut big, 4096, 4);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&vec![0; 4096 * 4 * 4])
            .unwrap();
        assert!(
            read("big.png", &big)
                .err()
                .unwrap()
                .contains("bigger than an enemy card")
        );
    }

    #[test]
    fn plain_images_and_odd_sizes_are_not_cards() {
        let mut plain = Vec::new();
        let mut encoder = png::Encoder::new(&mut plain, 3, 5);
        encoder.set_color(png::ColorType::Rgba);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[0; 60])
            .unwrap();
        assert!(
            read("x.png", &plain)
                .err()
                .unwrap()
                .contains("not an enemy card")
        );
        let odd = write("[a]", 4, 5, &[0; 80]).unwrap();
        assert!(
            read("y.png", &odd)
                .err()
                .unwrap()
                .contains("3 frames across")
        );
        let long = write("[a]\nwalk 5", 5 * 4, 5 * 4, &[0; 5 * 4 * 5 * 4 * 4]).unwrap();
        assert_eq!(
            read("z.png", &long).ok().map(|c| c.frame),
            Some([4, 4]),
            "a five-frame walk makes the sheet five across"
        );
        let wide = write("[a]", 3 * 100, 5 * 10, &vec![0; 3 * 100 * 5 * 10 * 4]).unwrap();
        assert!(
            read("w.png", &wide).err().unwrap().contains("at most 64"),
            "three 100-pixel frames fit the sheet but not the game"
        );
    }
}
