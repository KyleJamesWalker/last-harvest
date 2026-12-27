//! What the player hears about a mod pack, card, prop or map dropped on the window: the platform checks and copies
//! the file, and this page asks first, says why one is refused, and offers the restart that loads it.

use crate::draw::{Align, Canvas};
use crate::input::{Buttons, Input};
use crate::menu::{self, Page};
use crate::strings::{tr, trf};
use crate::{DIM, Game, HOT, SCREEN_W, Sfx, State, WHITE, font};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inside {
    Enemies,
    Players,
    Props,
    Maps,
    Farms,
    Sprites,
    Sounds,
    Tables,
}

impl Inside {
    fn said(self, n: usize) -> String {
        let key = match self {
            Inside::Enemies => "dropped.enemies",
            Inside::Players => "dropped.players",
            Inside::Props => "dropped.props",
            Inside::Maps => "dropped.maps",
            Inside::Farms => "dropped.farms",
            Inside::Sprites => "dropped.sprites",
            Inside::Sounds => "dropped.sounds",
            Inside::Tables => "dropped.tables",
        };
        trf(key, &[&n])
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fate {
    New,
    /// It would take the place of this file.
    Replaces(String),
    Already,
    Refused(String),
}

/// A dropped file, as the platform found it.
#[derive(Clone, Debug)]
pub struct Dropped {
    pub file: String,
    /// What its author called it.
    pub name: String,
    pub inside: Vec<(Inside, usize)>,
    pub fate: Fate,
}

impl Dropped {
    fn asks(&self) -> bool {
        matches!(self.fate, Fate::New | Fate::Replaces(_))
    }
}

#[derive(Default)]
pub(crate) struct Drops {
    on_show: Option<Dropped>,
    answer: Option<bool>,
    /// The names of those copied since the page opened.
    added: Vec<String>,
    pub(crate) restart: bool,
}

fn shown(text: &str) -> String {
    text.chars()
        .map(|c| if font::drawable(c) { c } else { '?' })
        .collect()
}

impl Game {
    /// Whether the title can ask about a dropped file now: not in a run, a lobby or another question.
    pub fn takes_dropped(&self) -> bool {
        matches!(self.state, State::Title)
            && self.rebind.is_none()
            && self.drops.on_show.is_none()
            && !matches!(
                self.page,
                Page::Share
                    | Page::Separate
                    | Page::Online
                    | Page::Join
                    | Page::Lobby
                    | Page::Relay
                    | Page::Publish
            )
    }

    /// Shows a dropped file, once `takes_dropped` says it may.
    pub fn offer_dropped(&mut self, dropped: Dropped) {
        self.sounds.push(if dropped.asks() {
            Sfx::MenuOpen
        } else {
            Sfx::Miss
        });
        self.drops.on_show = Some(dropped);
        self.page = Page::Dropped;
    }

    /// The player's answer, once, to a dropped file that was asked about: true to copy it.
    pub fn take_dropped_answer(&mut self) -> Option<bool> {
        self.drops.answer.take()
    }

    /// The file the player said yes to is in place; a pack's `key` turns it on if it was off.
    pub fn dropped_added(&mut self, name: &str, key: Option<&str>) {
        if let Some(key) = key {
            self.save.mods_off.set(key, false, |_| false);
        }
        self.drops.added.push(shown(name));
    }

    /// True once the player asked to start the game again; the platform saves first.
    pub fn restart_asked(&self) -> bool {
        self.drops.restart
    }

    pub(crate) fn dropped_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        let hit = |button, rect| {
            input.pressed.contains(button) || tapped.is_some_and(|p| menu::inside(p, rect))
        };
        if self.drops.on_show.is_none() && self.drops.added.is_empty() {
            self.page = Page::Main;
            return;
        }
        let asks = self.drops.on_show.as_ref().is_none_or(Dropped::asks);
        let (yes, no) = if asks {
            (
                hit(Buttons::A, menu::SHARE_YES),
                hit(Buttons::B, menu::SHARE_NO),
            )
        } else {
            let ok = hit(Buttons::A, menu::OK) || input.pressed.contains(Buttons::B);
            (false, ok)
        };
        if !yes && !no {
            return;
        }
        self.sounds
            .push(if yes { Sfx::MenuOpen } else { Sfx::MenuBack });
        match self.drops.on_show.take() {
            Some(d) if d.asks() => self.drops.answer = Some(yes),
            Some(_) => {}
            None => {
                self.drops.restart = yes;
                self.drops.added.clear();
                self.page = Page::Main;
            }
        }
    }

    pub(crate) fn draw_dropped(&self, c: &mut Canvas) {
        let mid = SCREEN_W / 2.0;
        c.clear = menu::NIGHT;
        self.draw_night(c, [924.0, 84.0], 1.0, 620.0, false);
        let [x, y, w, _] = menu::SHARE_PANEL;
        c.rect(x, y, w, 480.0, [0.08, 0.08, 0.1, 0.8]);
        let room = w - 60.0;
        let line = |c: &mut Canvas, text: &str, at: f32, size: f32, color| {
            menu::fit_label(c, text, mid, y + at, size, room, color, Align::Center);
        };
        let wrapped = |c: &mut Canvas, text: &str, at: f32, lines: usize| {
            let center = Align::Center;
            menu::wrap_label(c, text, mid, y + at, 30.0, room, lines, WHITE, center);
        };
        let title = |c: &mut Canvas, key: &'static str| {
            menu::fit_label(c, tr(key), mid, 48.0, 52.0, room, WHITE, Align::Center);
        };
        let Some(d) = &self.drops.on_show else {
            title(c, "dropped.added");
            menu::wrap_label(
                c,
                &self.drops.added.join(", "),
                mid,
                y + 40.0,
                36.0,
                room,
                4,
                HOT,
                Align::Center,
            );
            wrapped(c, tr("dropped.restart_why"), 210.0, 3);
            menu::button(c, menu::SHARE_YES, tr("dropped.restart"), true);
            menu::button(c, menu::SHARE_NO, tr("dropped.later"), false);
            return;
        };
        let file = shown(&d.file);
        let name = if d.name.is_empty() {
            file.clone()
        } else {
            shown(&d.name)
        };
        let ask = match &d.fate {
            Fate::New | Fate::Replaces(_) => "dropped.ask",
            Fate::Already => "dropped.already",
            Fate::Refused(_) => "dropped.refused",
        };
        title(c, ask);
        line(c, &name, 40.0, 44.0, HOT);
        if name != file {
            line(c, &file, 100.0, 24.0, DIM);
        }
        if let Fate::Refused(why) = &d.fate {
            wrapped(c, &shown(why), 180.0, 7);
        } else {
            let inside: Vec<String> = d.inside.iter().map(|&(i, n)| i.said(n)).collect();
            wrapped(c, &inside.join(", "), 170.0, 3);
            if let Fate::Replaces(old) = &d.fate {
                wrapped(c, &trf("dropped.replaces", &[&shown(old)]), 320.0, 3);
            }
        }
        if d.asks() {
            menu::button(c, menu::SHARE_YES, tr("dropped.yes"), true);
            menu::button(c, menu::SHARE_NO, tr("dropped.no"), false);
        } else {
            menu::button(c, menu::OK, tr("dropped.ok"), true);
        }
    }
}
