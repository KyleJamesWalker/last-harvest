//! The keyboard the mod editor draws over its window while a gamepad types.

use last_harvest_game::{Align, Canvas, text_width};
use sprite_editor::editor::Key;
use sprite_editor::typing;

const ROWS: [&str; 5] = [
    "1234567890",
    "qwertyuiop",
    "asdfghjkl'",
    "zxcvbnm,.-",
    "_!?#/+:=()",
];
const WORDS: [(&str, Press); 5] = [
    ("Shift", Press::Shift),
    ("Space", Press::Char(' ')),
    ("Back", Press::Key(Key::Backspace)),
    ("Cancel", Press::Key(Key::Escape)),
    ("Done", Press::Key(Key::Enter)),
];
const LINES: f32 = 7.0;

const PANEL: [f32; 4] = [0.05, 0.05, 0.07, 0.97];
const KEY: [f32; 4] = [0.24, 0.24, 0.29, 1.0];
const TEXT: [f32; 4] = [0.92, 0.92, 0.95, 1.0];
const HOT: [f32; 4] = [0.95, 0.75, 0.3, 1.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Char(char),
    Key(Key),
    Shift,
}

#[derive(Default)]
pub struct Keyboard {
    shift: bool,
}

/// The panel, at the foot of a window of `size`, and the height of a line of it.
fn panel([w, h]: [f32; 2]) -> ([f32; 4], f32) {
    let wide = w.min(760.0);
    let tall = (h * 0.55).min(wide * 0.5);
    ([(w - wide) / 2.0, h - tall, wide, tall], tall / LINES)
}

/// Every key with its rectangle.
fn keys(size: [f32; 2]) -> Vec<(Press, [f32; 4])> {
    let ([x, y, w, _], line) = panel(size);
    let at = |row: usize, k: usize, of: usize| {
        let wide = (w - 16.0) / of as f32;
        let top = y + line * (row + 1) as f32;
        [
            x + 8.0 + wide * k as f32 + 2.0,
            top + 2.0,
            wide - 4.0,
            line - 4.0,
        ]
    };
    let letters = ROWS.iter().enumerate().flat_map(|(r, row)| {
        row.chars()
            .enumerate()
            .map(move |(k, c)| (Press::Char(c), at(r, k, 10)))
    });
    let words = WORDS
        .iter()
        .enumerate()
        .map(|(k, (_, p))| (*p, at(ROWS.len(), k, WORDS.len())));
    letters.chain(words).collect()
}

fn inside([x, y, w, h]: [f32; 4], [px, py]: [f32; 2]) -> bool {
    (x..x + w).contains(&px) && (y..y + h).contains(&py)
}

/// The line of typed text over the keys: its top left, its size and the part of `typed` that shows round `cursor`.
fn typed_line(
    window: [f32; 2],
    typed: &str,
    cursor: usize,
) -> ([f32; 2], f32, std::ops::Range<usize>) {
    let ([x, y, w, _], line) = panel(window);
    let (big, room) = (line * 0.55, w - 32.0);
    let size = (big * room / text_width(typed, big).max(1.0)).clamp(big * 0.7, big);
    let shown = typing::window(typed, cursor, room, size);
    ([x + 16.0, y + (line - size) / 2.0], size, shown)
}

impl Keyboard {
    /// Where the cursor goes for a press at `p` on the typed text, if it is on it.
    pub fn cursor_at(
        &self,
        size: [f32; 2],
        typed: &str,
        cursor: usize,
        p: [f32; 2],
    ) -> Option<usize> {
        let ([x, y, w, _], line) = panel(size);
        if !inside([x, y, w, line], p) {
            return None;
        }
        let ([left, _], big, shown) = typed_line(size, typed, cursor);
        Some(typing::nearest(typed, &[shown], 0, p[0] - left, big))
    }

    /// The key at `p`, if any; none at all when `p` is off the panel.
    pub fn press(&mut self, size: [f32; 2], p: [f32; 2]) -> Option<Option<Press>> {
        if !inside(panel(size).0, p) {
            return None;
        }
        let hit = keys(size).into_iter().find(|(_, r)| inside(*r, p));
        Some(match hit?.0 {
            Press::Shift => {
                self.shift = !self.shift;
                None
            }
            Press::Char(c) => {
                let c = if std::mem::take(&mut self.shift) {
                    c.to_ascii_uppercase()
                } else {
                    c
                };
                Some(Press::Char(c))
            }
            key => Some(key),
        })
    }

    /// Draws it with what's typed so far and its cursor, else at its end, over a window-sized canvas.
    pub fn draw(&self, c: &mut Canvas, size: [f32; 2], typed: &str, cursor: Option<usize>) {
        let ([x, y, w, h], _) = panel(size);
        c.rect(x, y, w, h, PANEL);
        let cursor = cursor.unwrap_or(usize::MAX).min(typed.chars().count());
        let ([left, top], big, shown) = typed_line(size, typed, cursor);
        let before = typing::part(typed, &(shown.start..cursor));
        let at = left + text_width(&before, big);
        c.label(
            typing::part(typed, &shown),
            left,
            top,
            big,
            HOT,
            Align::Left,
        );
        c.rect(at, top - 2.0, 2.0, big + 4.0, HOT);
        for (press, [kx, ky, kw, kh]) in keys(size) {
            let on = press == Press::Shift && self.shift;
            c.rect(kx, ky, kw, kh, if on { HOT } else { KEY });
            let label = match press {
                Press::Char(ch) if ch != ' ' && self.shift => ch.to_ascii_uppercase().to_string(),
                Press::Char(ch) if ch != ' ' => ch.to_string(),
                _ => WORDS
                    .iter()
                    .find(|(_, p)| *p == press)
                    .map_or("", |(l, _)| l)
                    .to_string(),
            };
            let tall = kh * 0.6;
            let color = if on { PANEL } else { TEXT };
            c.label(
                label,
                kx + kw / 2.0,
                ky + (kh - tall) / 2.0 - 1.0,
                tall,
                color,
                Align::Center,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_answers_where_it_is_drawn_and_shift_lasts_one_letter() {
        for size in [[1280.0, 800.0], [1500.0, 794.0], [900.0, 500.0]] {
            let mut k = Keyboard::default();
            let all = keys(size);
            assert_eq!(all.len(), 55);
            for (press, [x, y, w, h]) in &all {
                assert!(
                    *x >= 0.0 && x + w <= size[0] && y + h <= size[1],
                    "{press:?}"
                );
                if *press != Press::Shift {
                    let hit = k.press(size, [x + w / 2.0, y + h / 2.0]);
                    assert_eq!(hit, Some(Some(*press)));
                }
            }
            let middle = |want: Press| {
                let [x, y, w, h] = all.iter().find(|(p, _)| *p == want).unwrap().1;
                [x + w / 2.0, y + h / 2.0]
            };
            assert_eq!(k.press(size, middle(Press::Shift)), Some(None));
            let g = middle(Press::Char('g'));
            assert_eq!(k.press(size, g), Some(Some(Press::Char('G'))));
            assert_eq!(k.press(size, g), Some(Some(Press::Char('g'))));
            assert_eq!(k.press(size, [size[0] / 2.0, 10.0]), None);
        }
    }

    #[test]
    fn a_press_on_the_typed_line_puts_the_cursor_where_it_shows() {
        let typed = "A crow's über-long blurb ".repeat(8);
        for size in [[1280.0, 800.0], [900.0, 500.0]] {
            let k = Keyboard::default();
            for cursor in [0, 57, typed.chars().count()] {
                let ([x, y], big, shown) = typed_line(size, &typed, cursor);
                assert!(shown.start <= cursor && cursor <= shown.end);
                let along = text_width(&typing::part(&typed, &(shown.start..cursor)), big);
                assert!(along <= panel(size).0[2] - 32.0);
                let at = k.cursor_at(size, &typed, cursor, [x + along, y]);
                assert_eq!(at, Some(cursor));
            }
            let ([x, y, w, _], line) = panel(size);
            assert_eq!(
                k.cursor_at(size, &typed, 0, [x + w / 2.0, y + line * 1.5]),
                None
            );
        }
    }
}
