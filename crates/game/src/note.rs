//! The page over a paused night where a player who shares play stats writes a short note about it.

use crate::board::{self, Board};
use crate::harvest::Harvest;
use crate::menu::{self, Page, inside, setting_row};
use crate::online_menu::{Entry, Typed};
use crate::strings::tr;
use crate::{
    Align, Ask, Buttons, Canvas, Consent, DIM, Game, HOT, Input, Run, SCREEN_W, Sfx, Told, WHITE,
    pad,
};

pub(crate) const NOTE_MAX: usize = 280;
/// On the pause menu, below its rows.
pub(crate) const OPEN: [f32; 4] = [262.0, 712.0, 500.0, 48.0];
const KEYS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789 .,'-!?&";
const KEY_COLS: usize = 11;
/// Each tag as it is sent, and its key in strings.txt.
const TAGS: [(&str, &str); 5] = [
    ("fun", "note.fun"),
    ("confusing", "note.confusing"),
    ("bug", "note.bug"),
    ("too_strong", "note.too_strong"),
    ("too_weak", "note.too_weak"),
];
/// The words, the tags, then Send.
const ROWS: usize = TAGS.len() + 2;
const SEND: usize = ROWS - 1;

/// What a player wrote, with the night it is about as it stood.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub tags: Vec<&'static str>,
    pub run: Run,
    pub told: Told,
}

#[derive(Default)]
pub(crate) struct Writing {
    text: String,
    tags: [bool; TAGS.len()],
    row: usize,
    typing: Option<Entry>,
    sent: bool,
}

impl Writing {
    pub(crate) fn types(&self) -> bool {
        self.typing.is_some()
    }

    fn end_typing(&mut self, keep: bool) {
        if let Some(entry) = self.typing.take()
            && keep
        {
            self.text = entry.text.trim().to_string();
        }
    }
}

impl Game {
    /// Notes go out with the play stats, so only a player who shares those can send one.
    pub(crate) fn takes_notes(&self) -> bool {
        self.metrics_offered && self.save.metrics == Consent::Yes
    }

    /// The pause menu's own press or tap for a note.
    pub(crate) fn asks_for_note(&self, h: &Harvest, input: &Input) -> bool {
        let tapped = input.touch.filter(|_| input.touch_started);
        self.takes_notes()
            && h.menu_open()
            && !h.in_photo()
            && (input.pressed.contains(Buttons::Y) || tapped.is_some_and(|p| inside(p, OPEN)))
    }

    pub(crate) fn open_note(&mut self) {
        self.page = Page::Note;
        self.writing = Writing::default();
        self.sounds.push(Sfx::MenuOpen);
    }

    pub(crate) fn typed_note(&mut self, text: &str) {
        if let Some(entry) = &mut self.writing.typing
            && entry.typed_words(text, NOTE_MAX)
        {
            self.writing.end_typing(true);
        }
    }

    /// Runs the page over the night `h`; true once it closes.
    pub(crate) fn note_page(&mut self, h: &Harvest, input: &Input) -> bool {
        let tapped = input.touch.filter(|_| input.touch_started);
        if self.writing.typing.is_some() {
            self.type_note(input, tapped);
            return false;
        }
        let tap = |r| tapped.is_some_and(|p| inside(p, r));
        if self.writing.sent {
            let done = input.pressed.any(Buttons::A | Buttons::B | Buttons::START) || tap(menu::OK);
            if done {
                self.sounds.push(Sfx::MenuBack);
            }
            return done;
        }
        if input.pressed.any(Buttons::B | Buttons::START) || tap(menu::BACK) {
            self.sounds.push(Sfx::MenuBack);
            return true;
        }
        let w = &mut self.writing;
        let step = input.pressed.contains(Buttons::DOWN) as i32
            - input.pressed.contains(Buttons::UP) as i32;
        if step != 0 {
            w.row = (w.row as i32 + step).rem_euclid(ROWS as i32) as usize;
            self.sounds.push(Sfx::MenuMove);
            return false;
        }
        let over = |p: [f32; 2]| (0..ROWS).find(|&i| inside(p, setting_row(i, ROWS)));
        if let Some(i) = input.hover.and_then(over)
            && i != w.row
        {
            w.row = i;
            self.sounds.push(Sfx::MenuMove);
        }
        let hit = tapped.and_then(over);
        w.row = hit.unwrap_or(w.row);
        if hit.is_none() && !input.pressed.contains(Buttons::A) {
            return false;
        }
        let sound = match w.row {
            0 => {
                let text = w.text.clone();
                w.typing = Some(Entry { text, at: 0 });
                Sfx::MenuOpen
            }
            SEND if w.text.is_empty() && !w.tags.contains(&true) => {
                w.row = 0;
                Sfx::Miss
            }
            SEND => {
                w.sent = true;
                let picked = TAGS.iter().zip(w.tags).filter(|(_, on)| *on);
                self.asks.push(Ask::Note(Box::new(Note {
                    text: std::mem::take(&mut w.text),
                    tags: picked.map(|((tag, _), _)| *tag).collect(),
                    run: h.so_far(),
                    told: h.told(),
                })));
                Sfx::MenuOpen
            }
            i => {
                w.tags[i - 1] ^= true;
                Sfx::MenuMove
            }
        };
        self.sounds.push(sound);
        false
    }

    fn type_note(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        let Some(entry) = &mut self.writing.typing else {
            return;
        };
        let was = entry.text.chars().count();
        let did = entry.input(input, tapped, KEYS, KEY_COLS, NOTE_MAX, &mut self.sounds);
        if entry.text.chars().count() > was {
            entry.capitalize();
        }
        let keep = match did {
            Typed::Done => true,
            Typed::Back => false,
            Typed::Nothing => return,
        };
        self.writing.end_typing(keep);
        self.sounds
            .push(if keep { Sfx::MenuOpen } else { Sfx::MenuBack });
    }

    pub(crate) fn draw_note(&self, c: &mut Canvas) {
        let mid = SCREEN_W / 2.0;
        let room = SCREEN_W - 80.0;
        let w = &self.writing;
        menu::hide_run(c);
        let heading = |c: &mut Canvas, text: &str| {
            menu::fit_label(c, text, mid, 24.0, 48.0, room, WHITE, Align::Center);
        };
        if let Some(entry) = &w.typing {
            heading(c, tr("note.words"));
            board::draw(c, [40.0, 90.0, room, 130.0], Board::Off);
            let shown = tail(&format!("{}_", entry.text));
            let (size, lines) = (24.0, 4);
            let inner = SCREEN_W - 120.0;
            menu::wrap_label(
                c,
                &shown,
                mid,
                100.0,
                size,
                inner,
                lines,
                HOT,
                Align::Center,
            );
            entry.draw(c, KEYS, KEY_COLS);
            return;
        }
        if w.sent {
            heading(c, tr("note.sent"));
            let why = tr("note.sent_why");
            menu::wrap_label(c, why, mid, 240.0, 32.0, room, 4, WHITE, Align::Center);
            menu::button(c, menu::OK, tr("note.back"), true);
            return;
        }
        heading(c, tr("note.title"));
        for i in 0..ROWS {
            let [x, y, rw, rh] = setting_row(i, ROWS);
            let on = i == w.row;
            board::draw(c, [x, y, rw, rh], Board::on(on));
            let color = if on { HOT } else { WHITE };
            let top = y + rh / 2.0 - 17.0;
            let inner = rw - 48.0;
            if i == SEND {
                let send = tr("note.send");
                menu::fit_label(c, send, mid, top - 3.0, 36.0, inner, color, Align::Center);
                continue;
            }
            let (name, value, shade) = match i {
                0 if w.text.is_empty() => (tr("note.words"), tr("note.empty"), DIM),
                0 => (tr("note.words"), w.text.as_str(), color),
                _ if w.tags[i - 1] => (tr(TAGS[i - 1].1), tr("note.yes"), HOT),
                _ => (tr(TAGS[i - 1].1), tr("note.no"), DIM),
            };
            menu::fit_label(c, name, x + 24.0, top, 30.0, 330.0, color, Align::Left);
            let value = if i == 0 { start(value) } else { value.into() };
            let right = x + rw - 24.0;
            menu::fit_label(c, &value, right, top, 30.0, rw - 400.0, shade, Align::Right);
        }
        let plea = tr("note.plea");
        menu::wrap_label(c, plea, mid, 570.0, 26.0, room, 2, DIM, Align::Center);
        menu::back_button(c);
    }
}

/// The pause menu's way in.
pub(crate) fn draw_open(c: &mut Canvas) {
    board::draw(c, OPEN, Board::Off);
    let [x, y, w, _] = OPEN;
    let text = pad::menu_hint(tr("note.open"));
    let mid = x + w / 2.0;
    menu::fit_label(c, &text, mid, y + 9.0, 28.0, w - 40.0, WHITE, Align::Center);
}

/// As much of the end of `text` as the typing board holds.
fn tail(text: &str) -> String {
    const HOLDS: usize = 200;
    let n = text.chars().count();
    text.chars().skip(n.saturating_sub(HOLDS)).collect()
}

fn start(text: &str) -> String {
    const HOLDS: usize = 30;
    if text.chars().count() <= HOLDS {
        return text.into();
    }
    text.chars().take(HOLDS - 3).chain("...".chars()).collect()
}
