//! A farm's `[light]` colors on its data page: a swatch on each line, and sliders and a hex color beside the lines.

use last_harvest_game::LIGHT_COLORS;

use super::tables::DataEdit;
use super::*;

const SWATCH_BOX: Rect = Rect {
    x: SIDE_X,
    y: CANVAS.y + 48.0,
    w: SIDE_W,
    h: 56.0,
};
const BAR_TOP: f32 = CANVAS.y + 136.0;
const BAR_H: f32 = 26.0;
const BAR_STEP: f32 = 54.0;
const HEX_Y: f32 = BAR_TOP + 4.0 * BAR_STEP - 16.0;
const DONE_Y: f32 = CANVAS.y + 506.0;

/// A light's color open beside the lines.
pub(super) struct Tint {
    /// The line, by its place in the section.
    pub row: usize,
    /// The number a press is sliding, and whether it has moved yet.
    slide: Option<(usize, bool)>,
}

impl Tint {
    pub fn new(row: usize) -> Self {
        Self { row, slide: None }
    }
}

/// How many numbers a line's color takes and the most each can be, for a line that is one.
pub(super) fn tint(d: &DataEdit, key: &str) -> Option<(usize, f32)> {
    if d.section != "light" || last_harvest_game::table_kind(&d.file) != Some("farm.txt") {
        return None;
    }
    let color = key.strip_prefix("dawn_").unwrap_or(key);
    let found = LIGHT_COLORS.iter().find(|(k, ..)| *k == color);
    found.map(|&(_, n, most)| (n, most))
}

/// The number a light's word gives, if it gives one.
fn number(word: Option<&&str>) -> Option<f32> {
    word?.parse().ok().filter(|v: &f32| v.is_finite())
}

/// `v` to `places` decimals, without the zeros at its end.
fn written(v: f32, places: usize) -> String {
    let all = format!("{v:.places$}");
    all.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// `value` with its `at`th number made `new`, and any missing among its `n` made 0.
fn with_number(value: &str, n: usize, at: usize, new: &str) -> String {
    let mut words: Vec<&str> = value.split_whitespace().collect();
    words.resize(words.len().max(n), "0");
    words[at] = new;
    words.join(" ")
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// `value`'s first three numbers as hex; None where one is past 1, which hex can't say, or won't read.
fn hex(value: &str) -> Option<String> {
    let words: Vec<&str> = value.split_whitespace().collect();
    let rgb = [0, 1, 2].map(|i| number(words.get(i)).filter(|v| (0.0..=1.0).contains(v)));
    let [Some(r), Some(g), Some(b)] = rgb.map(|v| v.map(byte)) else {
        return None;
    };
    Some(format!("{r:02X}{g:02X}{b:02X}"))
}

/// `value` with its first three numbers as `text`'s hex color has them, each left as written where it is that already.
fn with_hex(value: &str, n: usize, text: &str) -> Option<String> {
    let digits = text.trim_start_matches('#');
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = value.to_string();
    for i in 0..3 {
        let new = u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok()?;
        let words: Vec<&str> = value.split_whitespace().collect();
        let same = |v: f32| (0.0..=1.0).contains(&v) && byte(v) == new;
        if !number(words.get(i)).is_some_and(same) {
            out = with_number(&out, n, i, &written(f32::from(new) / 255.0, 3));
        }
    }
    Some(out)
}

fn bar(i: usize) -> Rect {
    Rect {
        x: SIDE_X,
        y: BAR_TOP + i as f32 * BAR_STEP,
        w: SIDE_W,
        h: BAR_H,
    }
}

impl Editor {
    /// The line's value as the page has it, with what is being typed for it.
    fn live_value(&self, d: &DataEdit, row: usize) -> Option<String> {
        let e = d.entry(row)?;
        Some(match &self.naming {
            Some((Line::Value, t)) if d.typing == Some(row) => t.clone(),
            Some((Line::Hex, t)) if d.tint.as_ref().is_some_and(|t| t.row == row) => {
                let (n, _) = tint(d, &e.key)?;
                with_hex(&e.value, n, t).unwrap_or(e.value)
            }
            _ => e.value,
        })
    }

    /// The open farm's rules with what is being typed, while its light is the page.
    pub fn light_text(&self) -> Option<String> {
        let d = self.data.as_ref().filter(|_| !self.picturing())?;
        if d.section != "light" || last_harvest_game::table_kind(&d.file) != Some("farm.txt") {
            return None;
        }
        let mut t = d.table.clone();
        match &self.naming {
            Some((Line::Added, line)) if !line.trim().is_empty() => {
                t.add(&d.section, line.trim(), "");
            }
            Some((Line::Value | Line::Hex, _)) => {
                let row = d.typing.or(d.tint.as_ref().map(|t| t.row));
                if let Some((row, v)) = row.and_then(|r| Some((r, self.live_value(d, r)?))) {
                    t.set(&d.section, row, v.trim());
                }
            }
            _ => {}
        }
        Some(t.text)
    }

    /// Whether the light's color being set is the dawn's, while one is.
    pub fn sets_dawn(&self) -> Option<bool> {
        let d = self.data.as_ref()?;
        let typed = d.typing.filter(|_| self.naming.is_some());
        let e = d.entry(typed.or(d.tint.as_ref().map(|t| t.row))?)?;
        tint(d, &e.key).map(|_| e.key.starts_with("dawn_"))
    }

    pub(super) fn tint_buttons(
        &self,
        d: &DataEdit,
        t: &Tint,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        let typed = matches!(self.naming, Some((Line::Hex, _)));
        let now = self.live_value(d, t.row).and_then(|v| hex(&v));
        let label = match (now, typed) {
            (Some(now), true) if self.text() == Some("") => {
                format!("Hex {}  now {now}", self.typed(8))
            }
            (_, true) => format!("Hex {}", self.typed(8)),
            (now, false) => now.map_or("Type a hex color".into(), |h| format!("Hex {h}")),
        };
        push(SIDE_X, HEX_Y, SIDE_W, 34.0, Action::DataHex, &label, typed);
        push(
            SIDE_X + 156.0,
            DONE_Y,
            74.0,
            30.0,
            Action::DataPickDone,
            "Done",
            false,
        );
    }

    /// Starts typing a new hex color in place of the open one, or keeps what is typed when it already is.
    pub(super) fn type_hex(&mut self) {
        if let Some((Line::Hex, text)) = self.naming.take() {
            return self.set_hex(&text);
        }
        let Some(d) = &mut self.data else { return };
        d.typing = None;
        (self.naming, self.cursor) = (Some((Line::Hex, String::new())), CURSOR_END);
    }

    pub(super) fn set_hex(&mut self, text: &str) {
        let Some(d) = &mut self.data else { return };
        let Some(row) = d.tint.as_ref().map(|t| t.row) else {
            return;
        };
        let Some(e) = d.entry(row) else { return };
        let Some((n, _)) = tint(d, &e.key) else {
            return;
        };
        match with_hex(&e.value, n, text) {
            Some(v) if v != e.value => _ = d.change(|t, s| t.set(s, row, &v)),
            Some(_) => {}
            None if text.is_empty() => {}
            None => self.say("A hex color is six digits, such as FF8800"),
        }
    }

    /// Takes hold of the open color's slider at `p`; false when none is there.
    pub(super) fn press_tint(&mut self, p: [f32; 2]) -> bool {
        let Some(d) = &mut self.data else {
            return false;
        };
        let Some(row) = d.tint.as_ref().map(|t| t.row) else {
            return false;
        };
        let count = d.entry(row).and_then(|e| tint(d, &e.key));
        let hit = (0..count.map_or(0, |(n, _)| n)).find(|&i| bar(i).contains(p));
        let (Some(at), Some(t)) = (hit, &mut d.tint) else {
            return false;
        };
        t.slide = Some((at, false));
        self.naming = None;
        self.slide_tint(p);
        true
    }

    /// Slides the color's number in hand to `p`, all of one press as one step to undo.
    pub(super) fn slide_tint(&mut self, p: [f32; 2]) {
        let Some(d) = &mut self.data else { return };
        let Some((row, (at, moved))) = d.tint.as_ref().and_then(|t| Some((t.row, t.slide?))) else {
            return;
        };
        let Some(e) = d.entry(row) else { return };
        let Some((n, most)) = tint(d, &e.key) else {
            return;
        };
        let r = bar(at);
        let v = ((p[0] - r.x) / r.w).clamp(0.0, 1.0) * most;
        let value = with_number(&e.value, n, at, &written(v, 2));
        if value == e.value {
            return;
        }
        if moved {
            d.change_again(|t, s| t.set(s, row, &value));
        } else {
            d.change(|t, s| t.set(s, row, &value));
        }
        if let Some(t) = &mut d.tint {
            t.slide = Some((at, true));
        }
    }

    pub(super) fn let_go_of_tint(&mut self) {
        if let Some(t) = self.data.as_mut().and_then(|d| d.tint.as_mut()) {
            t.slide = None;
        }
    }

    /// The line's color, as near as the screen shows a light past 1.
    pub(super) fn draw_swatch(&self, c: &mut Canvas, d: &DataEdit, row: usize, r: Rect) {
        let value = self.live_value(d, row).unwrap_or_default();
        let words: Vec<&str> = value.split_whitespace().collect();
        let [r8, g8, b8] = [0, 1, 2].map(|i| number(words.get(i)).unwrap_or(0.0).clamp(0.0, 1.0));
        c.rect(r.x, r.y, r.w, r.h, DIM);
        c.rect(
            r.x + 2.0,
            r.y + 2.0,
            r.w - 4.0,
            r.h - 4.0,
            [r8, g8, b8, 1.0],
        );
    }

    pub(super) fn draw_tint(&self, c: &mut Canvas, d: &DataEdit, t: &Tint) {
        let Some(e) = d.entry(t.row) else { return };
        let Some((n, most)) = tint(d, &e.key) else {
            return;
        };
        let mut label = |text: &str, x: f32, y: f32, size: f32, color, align| {
            c.label(text, x, y, size, color, align)
        };
        label(&e.key, SIDE_X, CANVAS.y + 2.0, 20.0, HOT, Align::Left);
        let hint = "The 2.5D view shows it before Save";
        label(hint, SIDE_X, CANVAS.y + 27.0, 14.0, DIM, Align::Left);
        if most > 1.0 {
            let past = "Past the mark is brighter than this";
            label(past, SIDE_X, HEX_Y + 44.0, 14.0, DIM, Align::Left);
        }
        self.draw_swatch(c, d, t.row, SWATCH_BOX);
        let value = self.live_value(d, t.row).unwrap_or_default();
        let words: Vec<&str> = value.split_whitespace().collect();
        let names = ["Red", "Green", "Blue", "How much of it"];
        let inks = [
            [0.8, 0.3, 0.3, 1.0],
            [0.35, 0.7, 0.35, 1.0],
            [0.35, 0.5, 0.9, 1.0],
            DIM,
        ];
        for i in 0..n {
            let r = bar(i);
            let y = r.y - 20.0;
            c.label(names[i], r.x, y, 16.0, TEXT, Align::Left);
            let word = words.get(i).copied().unwrap_or("none");
            c.label(word, r.x + r.w, y, 16.0, TEXT, Align::Right);
            c.rect(r.x, r.y, r.w, r.h, BUTTON);
            let v = number(words.get(i)).unwrap_or(0.0);
            let at = (v / most).clamp(0.0, 1.0) * r.w;
            c.rect(r.x, r.y, at, r.h, inks[i]);
            if most > 1.0 {
                c.rect(r.x + r.w / most, r.y, 1.0, r.h, TEXT);
            }
            c.rect(r.x + (at - 2.0).max(0.0), r.y, 4.0, r.h, [1.0; 4]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_light(modding: bool) -> Editor {
        let dir = super::super::tests::tmp().join(format!("tints-{modding}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = super::super::tests::editor_in(&dir, dir.join("art.txt"));
        if modding {
            e.set_modding();
        }
        e.switch_to("DATA_FARM_LIGHT".into());
        e
    }

    fn row_of(e: &Editor, key: &str) -> usize {
        let d = e.data.as_ref().unwrap();
        let entries = d.table.entries(&d.section);
        entries.iter().position(|e| e.key == key).unwrap()
    }

    fn value(e: &Editor, key: &str) -> String {
        let d = e.data.as_ref().unwrap();
        d.entry(row_of(e, key)).unwrap().value
    }

    #[test]
    fn every_light_color_opens_to_sliders_and_hex_and_keeps_what_it_isnt_told_to_change() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let mut e = on_light(modding);
            for (key, n, most) in LIGHT_COLORS {
                for key in [key.to_string(), format!("dawn_{key}")] {
                    let row = row_of(&e, &key);
                    let d = e.data.as_mut().unwrap();
                    let odd = "1.23456 0.0500 0.333333 0.1".split(' ').take(n);
                    let odd = odd.collect::<Vec<_>>().join(" ");
                    d.change(|t, s| t.set(s, row, &odd));
                    let undo = d.undo.len();
                    e.act(Action::DataTint(row), false);
                    super::super::tests::buttons_fit(&e);
                    assert_eq!(value(&e, &key), odd, "opening rounds nothing");
                    for (i, share) in [(1, 0.5), (1, 1.0), (1, 0.25)] {
                        let r = bar(i);
                        let p = [r.x + r.w * share, r.y + 4.0];
                        if share == 0.5 {
                            e.mouse_down(p, false, false);
                        } else {
                            e.drag(p);
                        }
                    }
                    e.mouse_up();
                    e.drag([SIDE_X, bar(1).y]);
                    let green = written(most / 4.0, 2);
                    assert_eq!(value(&e, &key), odd.replace("0.0500", &green), "{key}");
                    assert_eq!(e.data.as_ref().unwrap().undo.len(), undo + 1);
                    e.key(Key::Undo);
                    assert_eq!(value(&e, &key), odd);
                    assert!(
                        e.data.as_ref().unwrap().tint.is_some(),
                        "undo keeps it open"
                    );

                    e.act(Action::DataHex, false);
                    assert_eq!(e.text(), Some(""), "a light past 1 has no hex");
                    e.set_text("#ff0D80");
                    e.key(Key::Enter);
                    let amount = if n == 4 { " 0.1" } else { "" };
                    assert_eq!(value(&e, &key), format!("1 0.0500 0.502{amount}"));
                    e.act(Action::DataHex, false);
                    assert_eq!(e.text(), Some(""), "a new color needs nothing deleted");
                    let shown = e
                        .buttons()
                        .into_iter()
                        .find(|b| b.action == Action::DataHex);
                    assert!(shown.unwrap().label.contains("now FF0D80"));
                    e.key(Key::Enter);
                    assert_eq!(value(&e, &key), format!("1 0.0500 0.502{amount}"));
                    e.act(Action::DataHex, false);
                    e.set_text("ff");
                    e.key(Key::Enter);
                    assert_eq!(value(&e, &key), format!("1 0.0500 0.502{amount}"));
                    e.key(Key::Escape);
                    assert!(e.data.as_ref().unwrap().tint.is_none());
                }
            }
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            e.act(Action::DataTint(row_of(&e, "fog")), false);
            e.switch_to("DATA_FARM_ROAD".into());
            assert!(e.light_text().is_none());
        }
        // The saves above set the farm every test in the process shares.
        last_harvest_game::set_farm(last_harvest_game::built_in_table("farm.txt").unwrap())
            .unwrap();
    }
}
