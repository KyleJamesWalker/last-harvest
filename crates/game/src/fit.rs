//! Fits words to the room a layout has for them, by the widths of the font they draw in.

use crate::draw::{Face, SIGN_SCALE};
use crate::sets::PerSet;

/// The characters the text texture may hold: ASCII and the accented Latin letters. Any other draws as a space.
const KNOWN: usize = 0x180;

static WIDTHS: PerSet<Vec<f32>> = PerSet::new();
static SIGN_WIDTHS: PerSet<Vec<f32>> = PerSet::new();

/// How far each known character moves the pen, per pixel of text size.
fn widths(font: &[u8]) -> Option<Vec<f32>> {
    let face = ttf_parser::Face::parse(font, 0).ok()?;
    let em = f32::from(face.units_per_em());
    let wide = |c: char| {
        // An ASCII letter the font lacks draws as its blank box, the first glyph.
        let blank = c.is_ascii().then_some(ttf_parser::GlyphId(0));
        let glyph = face.glyph_index(c).or(blank)?;
        Some(f32::from(face.glyph_hor_advance(glyph)?) / em)
    };
    let space = wide(' ')?;
    let known = (0..KNOWN as u32).map(|c| {
        let c = char::from_u32(c).filter(|c| !c.is_control());
        c.and_then(wide).unwrap_or(space)
    });
    Some(known.collect())
}

/// How wide `text` draws per pixel of its size, in the face that text of `size` takes.
pub(crate) fn em(text: &str, size: f32) -> f32 {
    em_in(Face::of(size), text)
}

/// How wide `text` draws in `face`, per pixel of its size.
pub(crate) fn em_in(face: Face, text: &str) -> f32 {
    if face == Face::Sign
        && let Some(font) = crate::data::sign_font()
    {
        let widths = SIGN_WIDTHS.get_or_init(|| widths(font).expect("the signs' font reads"));
        return sum(widths, text) * SIGN_SCALE;
    }
    let widths = WIDTHS.get_or_init(|| {
        widths(crate::data::font())
            .or_else(|| widths(crate::data::built_in_font()))
            .expect("the game's own font reads")
    });
    sum(widths, text)
}

fn sum(widths: &[f32], text: &str) -> f32 {
    let wide = |c: char| widths.get(c as usize).unwrap_or(&widths[' ' as usize]);
    text.chars().map(wide).sum()
}

/// The largest size up to `size` at which `text` fits `room`.
pub(crate) fn largest(text: &str, size: f32, room: f32) -> f32 {
    let fits = size.min(room / em(text, size).max(1e-3));
    // Shrunk out of the signs' sizes, it draws in the reading face.
    fits.min(room / em(text, fits).max(1e-3))
}

/// How wide `text` draws at `size`, in canvas pixels.
pub fn text_width(text: &str, size: f32) -> f32 {
    em(text, size) * size
}

/// `text`, cut short with an ellipsis if it is wider than `room` at `size`.
pub(crate) fn cut(text: &str, size: f32, room: f32) -> String {
    if text_width(text, size) <= room {
        return text.to_string();
    }
    let mut wide = text_width("...", size);
    if wide > room {
        return String::new();
    }
    let fits = |c: &char| {
        wide += text_width(c.encode_utf8(&mut [0; 4]), size);
        wide <= room
    };
    let kept: String = text.chars().take_while(fits).collect();
    format!("{}...", kept.trim_end())
}

/// `text` and a size, from `size` down to `least`, that fit `room`, cut short if even `least` doesn't.
pub(crate) fn line(text: &str, size: f32, room: f32, least: f32) -> (String, f32) {
    let fits = largest(text, size, room).max(least.min(size));
    // A hair of slack, as the size that just fits rounds either way.
    (cut(text, fits, room + 0.01), fits)
}

/// `text` split into a line for each of `rooms` that fits it at `size`, or None when it takes more. It splits between
/// the parts three spaces set apart when that is enough, else between words.
pub(crate) fn split(text: &str, size: f32, rooms: &[f32]) -> Option<Vec<String>> {
    ["   ", " "]
        .iter()
        .find_map(|gap| split_at(text, gap, size, rooms).filter(|(_, rest)| rest.is_empty()))
        .map(|(lines, _)| lines)
}

/// The lines `rooms` hold of `text` split at `gap`, and what is left over.
fn split_at(text: &str, gap: &str, size: f32, rooms: &[f32]) -> Option<(Vec<String>, String)> {
    let mut parts = text.split(gap).filter(|p| !p.is_empty()).peekable();
    let mut lines = Vec::new();
    for &room in rooms {
        let mut line = String::new();
        while let Some(part) = parts.peek() {
            let more = if line.is_empty() {
                part.to_string()
            } else {
                format!("{line}{gap}{part}")
            };
            if text_width(&more, size) > room {
                break;
            }
            line = more;
            parts.next();
        }
        if line.is_empty() {
            break;
        }
        lines.push(line);
    }
    (!lines.is_empty()).then(|| (lines, parts.collect::<Vec<_>>().join(gap)))
}

/// The lines `rooms` hold of `text` at `size`, the last cut short.
pub(crate) fn split_and_cut(text: &str, size: f32, rooms: &[f32]) -> Vec<String> {
    let Some((last, before)) = rooms.split_last() else {
        return Vec::new();
    };
    let (mut lines, rest) = match split_at(text, " ", size, before) {
        Some((lines, rest)) if lines.len() == before.len() => (lines, rest),
        _ => {
            let first = rooms[0];
            return vec![cut(text, size, first)];
        }
    };
    if !rest.is_empty() {
        lines.push(cut(&rest, size, *last));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_shrinks_to_its_room_then_is_cut_short() {
        let text = "A spread of pellets";
        let full = text_width(text, 20.0);
        assert_eq!(line(text, 20.0, full + 1.0, 10.0), (text.into(), 20.0));
        let (same, size) = line(text, 20.0, full * 0.75, 10.0);
        assert!(same == text && (size - 15.0).abs() < 0.01, "{size}");
        let (short, size) = line(text, 20.0, full * 0.25, 10.0);
        assert!(short.ends_with("...") && size == 10.0, "{short}");
        assert!(text_width(&short, size) <= full * 0.25 + 0.01);
        assert_eq!(line(text, 20.0, 1.0, 10.0).0, "", "no room at all");
    }

    #[test]
    fn words_split_between_parts_first_and_never_pass_their_room() {
        let text = "Damage 12 > 14   Cooldown 0.6s > 0.5s";
        let room = text_width("Damage 12 > 14   Cooldown", 20.0);
        assert_eq!(
            split(text, 20.0, &[room, room]).unwrap(),
            ["Damage 12 > 14", "Cooldown 0.6s > 0.5s"]
        );
        assert_eq!(split(text, 20.0, &[room]), None);
        for text in ["W".repeat(200), "wide words ".repeat(40), text.repeat(9)] {
            for rooms in [&[300.0][..], &[120.0, 500.0], &[500.0, 80.0]] {
                let lines = split_and_cut(&text, 20.0, rooms);
                assert!(lines.last().unwrap().ends_with("..."), "{lines:?}");
                for (l, room) in lines.iter().zip(rooms) {
                    assert!(text_width(l, 20.0) <= *room, "{l:?} in {room}");
                }
            }
        }
    }
}
