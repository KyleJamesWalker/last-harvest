//! The page that publishes one of the player's own mod packs through the store. The platform checks and sends it;
//! this page takes the words, shows how it goes and says how it went.

use crate::board::{self, Board};
use crate::menu::{self, Page, inside, setting_row};
use crate::online_menu::{Entry, Typed};
use crate::strings::{tr, trf};
use crate::{Align, Buttons, Canvas, DIM, Game, HOT, Input, SCREEN_W, Sfx, WHITE};

const TITLE_MAX: usize = 60;
const ABOUT_MAX: usize = 200;
const KEYS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789 .,'-!?&";
const KEY_COLS: usize = 11;

/// Who sees a published pack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Audience {
    #[default]
    Everyone,
    Friends,
    OnlyMe,
}

impl Audience {
    const ALL: [Audience; 3] = [Audience::Everyone, Audience::Friends, Audience::OnlyMe];

    fn step(self, by: i32) -> Self {
        let at = Self::ALL.iter().position(|a| *a == self).unwrap_or(0) as i32;
        Self::ALL[(at + by).rem_euclid(3) as usize]
    }

    fn name(self) -> &'static str {
        match self {
            Audience::Everyone => tr("publish.everyone"),
            Audience::Friends => tr("publish.friends"),
            Audience::OnlyMe => tr("publish.only_me"),
        }
    }
}

/// What others may do with a pack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum License {
    /// Anything, naming its maker.
    #[default]
    CcBy,
    /// Anything.
    Cc0,
}

impl License {
    pub const ALL: [License; 2] = [License::CcBy, License::Cc0];

    /// Its own name, the same in every language.
    pub fn name(self) -> &'static str {
        match self {
            License::CcBy => "CC BY 4.0",
            License::Cc0 => "CC0",
        }
    }

    fn other(self) -> Self {
        match self {
            License::CcBy => License::Cc0,
            License::Cc0 => License::CcBy,
        }
    }
}

/// What the player says of a pack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackWords {
    pub title: String,
    pub about: String,
    pub audience: Audience,
    pub mature: bool,
    pub license: License,
}

/// A pack of the player's own that can be published.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OwnPack {
    pub file: String,
    /// What was last said of it, or its name before that.
    pub words: PackWords,
    /// It has an item, so publishing it updates that.
    pub published: bool,
}

/// What the page asks of the platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublishAsk {
    /// Fetch the player's packs, for `Game::set_own_packs`.
    List,
    /// Check the pack in this file and send it.
    Send(String, PackWords),
    /// Show the store's page of the pack last sent.
    See,
    Terms,
}

/// How the last pack sent is going.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sending {
    Checking,
    /// So many percent of it, once that is known.
    On(Option<u8>),
    /// It is there, but hidden until the player accepts the store's agreement.
    Hidden,
    Done,
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Pack,
    Title,
    About,
    Audience,
    Mature,
    License,
    Terms,
    Send,
}

const ROWS: [Row; 8] = [
    Row::Pack,
    Row::Title,
    Row::About,
    Row::Audience,
    Row::Mature,
    Row::License,
    Row::Terms,
    Row::Send,
];

#[derive(Default)]
pub(crate) struct Publish {
    packs: Vec<OwnPack>,
    pack: usize,
    row: usize,
    typing: Option<Entry>,
    ask: Option<PublishAsk>,
    sending: Option<Sending>,
    /// The title of the pack last sent.
    sent: String,
}

impl Publish {
    pub(crate) fn types(&self) -> bool {
        self.typing.is_some()
    }

    #[cfg(test)]
    pub(crate) fn title(&self) -> &str {
        &self.packs[self.pack].words.title
    }

    /// The text being typed: the title, or the words about it.
    fn text(&mut self) -> Option<(&mut String, usize)> {
        let words = &mut self.packs.get_mut(self.pack)?.words;
        match ROWS[self.row] {
            Row::Title => Some((&mut words.title, TITLE_MAX)),
            Row::About => Some((&mut words.about, ABOUT_MAX)),
            _ => None,
        }
    }

    fn end_typing(&mut self, keep: bool) {
        let Some(entry) = self.typing.take() else {
            return;
        };
        let typed = entry.text.trim().to_string();
        if keep && let Some((text, _)) = self.text() {
            *text = typed;
        }
    }
}

impl Game {
    /// The store takes packs of the player's own.
    pub fn set_publishes(&mut self, on: bool) {
        self.publishes = on;
    }

    pub fn take_publish_ask(&mut self) -> Option<PublishAsk> {
        self.publish.ask.take()
    }

    /// The player's own packs, as `PublishAsk::List` asks for.
    pub fn set_own_packs(&mut self, packs: Vec<OwnPack>) {
        self.publish.packs = packs;
        self.publish.pack = 0;
    }

    /// How the pack last sent is going, for the page to show.
    pub fn set_sending(&mut self, sending: Sending) {
        if let Sending::Done | Sending::Hidden = sending
            && let Some(p) = self.publish.packs.get_mut(self.publish.pack)
        {
            p.published = true;
        }
        self.publish.sending = Some(sending);
    }

    pub(crate) fn open_publish(&mut self) {
        self.page = Page::Publish;
        if self.publish.sending.is_none() {
            self.publish = Publish {
                ask: Some(PublishAsk::List),
                ..Publish::default()
            };
        }
    }

    pub(crate) fn typed_publish(&mut self, text: &str) {
        let most = self.publish.text().map_or(0, |(_, most)| most);
        if let Some(entry) = &mut self.publish.typing
            && entry.typed_words(text, most)
        {
            self.publish.end_typing(true);
        }
    }

    pub(crate) fn publish_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        if self.publish.typing.is_some() {
            return self.type_words(input, tapped);
        }
        if self.publish.sending.is_some() {
            return self.sending_page(input, tapped);
        }
        if input.pressed.any(Buttons::B | Buttons::START)
            || tapped.is_some_and(|p| inside(p, menu::BACK))
        {
            self.page = Page::Mods;
            self.sounds.push(Sfx::MenuBack);
            return;
        }
        if self.publish.packs.is_empty() {
            return;
        }
        let step = input.pressed.contains(Buttons::DOWN) as i32
            - input.pressed.contains(Buttons::UP) as i32;
        if step != 0 {
            self.publish.row =
                (self.publish.row as i32 + step).rem_euclid(ROWS.len() as i32) as usize;
            self.sounds.push(Sfx::MenuMove);
            return;
        }
        let over = |p: [f32; 2]| (0..ROWS.len()).find(|&i| inside(p, setting_row(i, ROWS.len())));
        if let Some(i) = input.hover.and_then(over)
            && i != self.publish.row
        {
            self.publish.row = i;
            self.sounds.push(Sfx::MenuMove);
        }
        let hit = tapped.and_then(over);
        if let Some(i) = hit {
            self.publish.row = i;
        }
        let press = hit.is_some() || input.pressed.contains(Buttons::A);
        let by = input.pressed.contains(Buttons::RIGHT) as i32
            - input.pressed.contains(Buttons::LEFT) as i32;
        let turn = if press { 1 } else { by };
        let p = &mut self.publish;
        let pack = &mut p.packs[p.pack];
        let sound = match ROWS[p.row] {
            Row::Pack if turn != 0 => {
                let count = p.packs.len() as i32;
                p.pack = (p.pack as i32 + turn).rem_euclid(count) as usize;
                Sfx::MenuMove
            }
            Row::Audience if turn != 0 => {
                pack.words.audience = pack.words.audience.step(turn);
                Sfx::MenuMove
            }
            Row::Mature if turn != 0 => {
                pack.words.mature ^= true;
                Sfx::MenuMove
            }
            Row::License if turn != 0 => {
                pack.words.license = pack.words.license.other();
                Sfx::MenuMove
            }
            Row::Title | Row::About if press => {
                let text = p.text().map(|(t, _)| t.clone()).unwrap_or_default();
                p.typing = Some(Entry { text, at: 0 });
                Sfx::MenuOpen
            }
            Row::Terms if press => {
                p.ask = Some(PublishAsk::Terms);
                Sfx::MenuOpen
            }
            Row::Send if press && pack.words.title.is_empty() => {
                p.row = 1;
                Sfx::Miss
            }
            Row::Send if press => {
                p.sent = pack.words.title.clone();
                p.ask = Some(PublishAsk::Send(pack.file.clone(), pack.words.clone()));
                p.sending = Some(Sending::Checking);
                Sfx::MenuOpen
            }
            _ => return,
        };
        self.sounds.push(sound);
    }

    fn type_words(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        let most = self.publish.text().map_or(0, |(_, most)| most);
        let Some(entry) = &mut self.publish.typing else {
            return;
        };
        let was = entry.text.chars().count();
        let did = entry.input(input, tapped, KEYS, KEY_COLS, most, &mut self.sounds);
        if entry.text.chars().count() > was {
            entry.capitalize();
        }
        match did {
            Typed::Done => {
                self.publish.end_typing(true);
                self.sounds.push(Sfx::MenuOpen);
            }
            Typed::Back => {
                self.publish.end_typing(false);
                self.sounds.push(Sfx::MenuBack);
            }
            Typed::Nothing => {}
        }
    }

    fn sending_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        let hit = |button, rect| {
            input.pressed.contains(button) || tapped.is_some_and(|p| inside(p, rect))
        };
        let on_its_way = matches!(
            self.publish.sending,
            Some(Sending::Checking | Sending::On(_))
        );
        if on_its_way {
            if hit(Buttons::B, menu::OK) {
                self.page = Page::Mods;
                self.sounds.push(Sfx::MenuBack);
            }
            return;
        }
        let failed = matches!(self.publish.sending, Some(Sending::Failed(_)));
        if hit(Buttons::A, menu::SHARE_YES) {
            if failed {
                self.publish.sending = None;
            } else {
                self.publish.ask = Some(PublishAsk::See);
            }
            self.sounds.push(Sfx::MenuOpen);
        } else if hit(Buttons::B, menu::SHARE_NO) {
            self.publish.sending = None;
            self.page = Page::Mods;
            self.sounds.push(Sfx::MenuBack);
        }
    }

    pub(crate) fn draw_publish(&self, c: &mut Canvas) {
        let mid = SCREEN_W / 2.0;
        let p = &self.publish;
        let heading = |c: &mut Canvas, text: &str| {
            let room = SCREEN_W - 80.0;
            menu::fit_label(c, text, mid, 24.0, 48.0, room, WHITE, Align::Center);
        };
        if let Some(entry) = &p.typing {
            heading(
                c,
                match ROWS[p.row] {
                    Row::Title => tr("publish.title"),
                    _ => tr("publish.about"),
                },
            );
            board::draw(c, [40.0, 90.0, SCREEN_W - 80.0, 130.0], Board::Off);
            let shown = format!("{}_", entry.text);
            let room = SCREEN_W - 120.0;
            menu::wrap_label(c, &shown, mid, 104.0, 28.0, room, 3, HOT, Align::Center);
            entry.draw(c, KEYS, KEY_COLS);
            return;
        }
        if let Some(sending) = &p.sending {
            self.draw_sending(c, sending);
            return;
        }
        heading(c, tr("mods.publish"));
        let Some(pack) = p.packs.get(p.pack) else {
            let room = SCREEN_W - 120.0;
            let none = tr("publish.none");
            menu::wrap_label(c, none, mid, 240.0, 32.0, room, 4, WHITE, Align::Center);
            menu::back_button(c);
            return;
        };
        for (i, row) in ROWS.into_iter().enumerate() {
            let [x, y, w, h] = setting_row(i, ROWS.len());
            let on = i == p.row;
            board::draw(c, [x, y, w, h], Board::on(on));
            let color = if on { HOT } else { WHITE };
            let top = y + h / 2.0 - 17.0;
            let words = &pack.words;
            let (name, value) = match row {
                Row::Pack => (tr("publish.pack"), pack.file.as_str()),
                Row::Title => (tr("publish.title"), words.title.as_str()),
                Row::About => (tr("publish.about"), words.about.as_str()),
                Row::Audience => (tr("publish.audience"), words.audience.name()),
                Row::Mature if words.mature => (tr("publish.mature"), tr("publish.yes")),
                Row::Mature => (tr("publish.mature"), tr("publish.no")),
                Row::License => (tr("publish.license"), words.license.name()),
                Row::Terms => {
                    let terms = tr("publish.terms");
                    let room = w - 48.0;
                    menu::fit_label(c, terms, mid, top + 4.0, 24.0, room, color, Align::Center);
                    continue;
                }
                Row::Send => {
                    let send = if pack.published {
                        tr("publish.update")
                    } else {
                        tr("publish.send")
                    };
                    let room = w - 48.0;
                    menu::fit_label(c, send, mid, top - 3.0, 36.0, room, color, Align::Center);
                    continue;
                }
            };
            menu::fit_label(c, name, x + 24.0, top, 30.0, 330.0, color, Align::Left);
            let (value, shade) = if value.is_empty() {
                (tr("publish.empty"), DIM)
            } else {
                (value, color)
            };
            let right = x + w - 24.0;
            menu::fit_label(c, value, right, top, 30.0, w - 400.0, shade, Align::Right);
        }
        menu::back_button(c);
    }

    fn draw_sending(&self, c: &mut Canvas, sending: &Sending) {
        let mid = SCREEN_W / 2.0;
        let [x, y, w, _] = menu::SHARE_PANEL;
        c.rect(x, y, w, 480.0, [0.08, 0.08, 0.1, 0.8]);
        let room = w - 60.0;
        let title = |c: &mut Canvas, text: &str, color| {
            menu::fit_label(c, text, mid, 48.0, 52.0, room, color, Align::Center);
        };
        let wrapped = |c: &mut Canvas, text: &str, at: f32, lines| {
            let center = Align::Center;
            menu::wrap_label(c, text, mid, y + at, 30.0, room, lines, WHITE, center);
        };
        let name = &self.publish.sent;
        menu::fit_label(c, name, mid, y + 26.0, 40.0, room, HOT, Align::Center);
        let buttons = |c: &mut Canvas, yes, no| {
            menu::button(c, menu::SHARE_YES, tr(yes), true);
            menu::button(c, menu::SHARE_NO, tr(no), false);
        };
        match sending {
            Sending::Checking | Sending::On(_) => {
                title(c, tr("publish.sending"), WHITE);
                wrapped(c, tr("publish.carries_on"), 130.0, 2);
                let part = match sending {
                    Sending::On(part) => *part,
                    _ => None,
                };
                let (bx, bw) = (x + 60.0, w - 120.0);
                c.rect(bx, y + 260.0, bw, 40.0, [0.02, 0.02, 0.03, 1.0]);
                if let Some(part) = part {
                    let part = part.min(100);
                    let full = bw * f32::from(part) / 100.0;
                    c.rect(bx, y + 260.0, full, 40.0, HOT);
                    let text = trf("publish.percent", &[&part]);
                    c.label(text, mid, y + 316.0, 30.0, WHITE, Align::Center);
                } else {
                    c.label(
                        tr("publish.checking"),
                        mid,
                        y + 316.0,
                        30.0,
                        DIM,
                        Align::Center,
                    );
                }
                menu::button(c, menu::OK, tr("publish.leave"), true);
            }
            Sending::Done => {
                title(c, tr("publish.done"), [0.55, 0.85, 0.45, 1.0]);
                wrapped(c, tr("publish.done_why"), 150.0, 3);
                buttons(c, "publish.see", "publish.finish");
            }
            Sending::Hidden => {
                title(c, tr("publish.hidden"), HOT);
                wrapped(c, tr("publish.hidden_why"), 150.0, 4);
                buttons(c, "publish.see", "publish.later");
            }
            Sending::Failed(why) => {
                title(c, tr("publish.failed"), [1.0, 0.45, 0.35, 1.0]);
                wrapped(c, why, 130.0, 6);
                buttons(c, "publish.again", "publish.leave");
            }
        }
    }
}
