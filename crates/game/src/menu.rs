//! The title's bottom-screen menu and its pages; Settings also opens over a paused run.

use crate::board::{self, Board};
use crate::controls::{ACTIONS, BINDABLE, Controls};
use crate::data::FoundPack;
use crate::draw::{Align, Canvas, Color, Face, Frame};
use crate::fmath as fm;
use crate::harvest::{self, roster};
use crate::input::{Buttons, Input};
use crate::pad::{self, PadFamily};
use crate::save::{Consent, LEVELS};
use crate::strings::{tr, trf};
use crate::{DIM, Game, HOT, SCREEN_H, SCREEN_W, Sfx, WHITE};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Page {
    #[default]
    Main,
    Settings,
    Enemies,
    Mods,
    Stats,
    History,
    Credits,
    HowTo,
    Online,
    Join,
    Lobby,
    Relay,
    Replays,
    /// Play's page: the player cards, map and difficulty, then Start.
    Setup,
    /// The first launch's question, share play stats and crash reports or not; or, where they are on by default, the
    /// notice that says so.
    Share,
    /// Another device reset the progress: whether to reset here too or bring it back everywhere.
    ResetElsewhere,
    /// Whether to copy progress made while no account was known into this account's save.
    Separate,
    /// The daily night: its lock or its start, today's best and the day's board.
    Daily,
    /// A note about the night paused under it.
    Note,
    /// A file dropped on the window.
    Dropped,
    /// Publishing a pack of the player's own through the store.
    Publish,
}

const MAIN: [(Page, &str); 8] = [
    (Page::Setup, "menu.play"),
    (Page::HowTo, "menu.how_to"),
    (Page::Settings, "menu.settings"),
    (Page::Stats, "menu.stats"),
    (Page::Credits, "menu.credits"),
    (Page::Online, "menu.online"),
    (Page::Daily, "menu.daily"),
    (Page::Main, "menu.quit"),
];
/// The last row, shown only where the game can quit.
const QUIT_ROW: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Setting {
    TopBrightness,
    BottomBrightness,
    Music,
    Effects,
    Mouse,
    Rumble,
    Fps,
    Fullscreen,
    FrameCap,
    Screens,
    CornerMap,
    Touch,
    Grenades,
    Shake,
    Flashes,
    Shapes,
    TextSize,
    Language,
    Controls,
    Enemies,
    Mods,
    Folder,
    Relay,
    Share,
    Reset,
}

impl Setting {
    const ALL: [Setting; 25] = [
        Setting::TopBrightness,
        Setting::BottomBrightness,
        Setting::Music,
        Setting::Effects,
        Setting::Mouse,
        Setting::Rumble,
        Setting::Fullscreen,
        Setting::Fps,
        Setting::FrameCap,
        Setting::Screens,
        Setting::CornerMap,
        Setting::Touch,
        Setting::Grenades,
        Setting::Shake,
        Setting::Flashes,
        Setting::Shapes,
        Setting::TextSize,
        Setting::Language,
        Setting::Controls,
        Setting::Enemies,
        Setting::Mods,
        Setting::Folder,
        Setting::Relay,
        Setting::Share,
        Setting::Reset,
    ];

    fn name(self) -> &'static str {
        match self {
            Setting::TopBrightness => tr("settings.top_brightness"),
            Setting::BottomBrightness => tr("settings.bottom_brightness"),
            Setting::Music => tr("settings.music"),
            Setting::Effects => tr("settings.effects"),
            Setting::Mouse => tr("settings.mouse"),
            Setting::Rumble => tr("settings.rumble"),
            Setting::Fps => tr("settings.fps"),
            Setting::Fullscreen => tr("settings.fullscreen"),
            Setting::FrameCap => tr("settings.frame_cap"),
            Setting::Screens => tr("settings.screens"),
            Setting::CornerMap => tr("settings.corner_map"),
            Setting::Touch => tr("settings.touch"),
            Setting::Grenades => tr("settings.grenades"),
            Setting::Shake => tr("settings.shake"),
            Setting::Flashes => tr("settings.flashes"),
            Setting::Shapes => tr("settings.shapes"),
            Setting::TextSize => tr("settings.text_size"),
            Setting::Language => tr("settings.language"),
            Setting::Controls => tr("settings.controls"),
            Setting::Enemies => tr("settings.enemies"),
            Setting::Mods => tr("settings.mods"),
            Setting::Folder => tr("settings.folder"),
            Setting::Relay => tr("settings.relay"),
            Setting::Share => tr("settings.share"),
            Setting::Reset => tr("settings.reset"),
        }
    }
}

/// The title's night sky.
pub(crate) const NIGHT: Color = [0.06, 0.07, 0.11, 1.0];
/// The Play button, as x, y, width and height.
const PLAY: [f32; 4] = [212.0, 30.0, 600.0, 100.0];
/// The rows under Play.
pub(crate) const ROWS_TOP: f32 = 170.0;
pub(crate) const ROW_H: f32 = 60.0;
/// Where the main page says the game data is missing, under its rows.
const MISSING_Y: f32 = 590.0;
/// The settings rows; a run's settings leave out Enemies and Reset.
const SET_TOP: f32 = 96.0;
const SET_H: f32 = 62.0;
/// Settings rows shown at once; the list scrolls past that.
const SET_ROWS: usize = 10;
/// Enemy rows that fit above the Back button; the list scrolls past that.
const ENEMY_ROWS: usize = 8;
const MOD_ROWS: usize = 7;
/// Controls rows shown at once; the list scrolls past that.
const CONTROL_ROWS: usize = 9;
/// Seconds the Controls page waits for the button to bind.
const REBIND_WAIT: f32 = 5.0;
const NOTE_SHOWN: f32 = 3.0;
/// The arrows either side of a level bar, as x centres.
pub(crate) const LESS_X: f32 = 600.0;
pub(crate) const MORE_X: f32 = 940.0;
pub(crate) const BACK: [f32; 4] = [362.0, 660.0, 300.0, 76.0];
/// Stats' button to the run history, right of Back; on History, the button to its next page.
const HISTORY: [f32; 4] = [702.0, 660.0, 300.0, 76.0];
/// Stats' button to the saved replays, left of Back.
const REPLAYS: [f32; 4] = [22.0, 660.0, 300.0, 76.0];
#[derive(Clone, Copy)]
enum ModAction {
    /// Opens the store's page of packs.
    More,
    /// Opens the mod editor.
    Edit,
    Publish,
    Restart,
}

/// Beside Back on a list longer than its window: a page up and a page down, for touch.
pub(crate) const PAGE_UP: [f32; 4] = REPLAYS;
pub(crate) const PAGE_DOWN: [f32; 4] = HISTORY;
/// The Stats page's rows; the mods' names go under the last, above the buttons.
const STATS_TOP: f32 = 100.0;
const STATS_H: f32 = 52.0;
const REPLAY_TOP: f32 = 96.0;
const REPLAY_H: f32 = 54.0;
/// Runs on each History page.
const HISTORY_PAGE: usize = 5;
/// The how-to page's rows: an icon's box, then each row's top and the size of its text.
const HOW_TO_ICON: f32 = 76.0;
const HOW_TO_TOP: f32 = 92.0;
const HOW_TO_H: f32 = 94.0;
pub(crate) const HOW_TO_SIZE: f32 = 30.0;
pub(crate) const HOW_TO_ROOM: f32 = SCREEN_W - 80.0 - HOW_TO_ICON - 24.0;

/// The play stats notice: unchecked, and the checkbox rather than OK in focus.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Notice {
    off: bool,
    on_box: bool,
}

/// The dark panel behind the first launch's words.
pub(crate) const SHARE_PANEL: [f32; 4] = [72.0, 132.0, 880.0, 400.0];
/// The notice's checkbox row and OK button.
pub(crate) const NOTICE_BOX: [f32; 4] = [292.0, 452.0, 440.0, 64.0];
pub(crate) const NOTICE_OK: [f32; 4] = [352.0, 636.0, 320.0, 92.0];
/// The first launch's Share and Don't share buttons.
pub(crate) const SHARE_YES: [f32; 4] = [112.0, 636.0, 360.0, 92.0];
pub(crate) const SHARE_NO: [f32; 4] = [552.0, 636.0, 360.0, 92.0];
pub(crate) const OK: [f32; 4] = [332.0, 636.0, 360.0, 92.0];
/// Where the privacy policy lives, shown under the notice.
pub const PRIVACY_URL: &str = "github.com/KyleJamesWalker/last-harvest/blob/main/PRIVACY.md";

/// Seconds a first press on reset waits for the second.
pub(crate) const RESET_CONFIRM: f32 = 3.0;
pub(crate) const RESET_SHOWN: f32 = 3.0;

pub(crate) fn inside([x, y]: [f32; 2], [rx, ry, w, h]: [f32; 4]) -> bool {
    (rx..rx + w).contains(&x) && (ry..ry + h).contains(&y)
}

fn replay_row(i: usize) -> [f32; 4] {
    [
        40.0,
        REPLAY_TOP + i as f32 * REPLAY_H,
        SCREEN_W - 80.0,
        REPLAY_H - 8.0,
    ]
}

pub(crate) fn main_row(i: usize) -> [f32; 4] {
    if i == 0 {
        PLAY
    } else {
        [
            212.0,
            ROWS_TOP + (i - 1) as f32 * ROW_H,
            600.0,
            ROW_H - 12.0,
        ]
    }
}

/// Covers the run a page opens over.
pub(crate) fn hide_run(c: &mut Canvas) {
    c.rect(0.0, 0.0, SCREEN_W, SCREEN_H, NIGHT);
}

fn nights_and_kills(save: &crate::Save) -> String {
    let sum = |of: fn(&crate::save::Records) -> u32| {
        let all = save.records.iter().map(|(_, r)| of(r));
        all.fold(0, u32::saturating_add)
    };
    trf("separate.found", &[&sum(|r| r.nights), &sum(|r| r.kills)])
}

/// Row `i` of `n`, which shrink to fit above the Back button.
pub(crate) fn setting_row(i: usize, n: usize) -> [f32; 4] {
    let h = SET_H.min((BACK[1] - 8.0 - SET_TOP) / n.max(1) as f32);
    [40.0, SET_TOP + i as f32 * h, SCREEN_W - 80.0, h - 12.0]
}

#[cfg(test)]
pub(crate) fn control_row(row: usize) -> [f32; 4] {
    setting_row(row, CONTROL_ROWS)
}

/// The first row shown of `n` in a window `window` rows tall that showed from `top`: it moves only as far as keeps
/// row `sel` in view.
pub(crate) fn top_row(top: usize, sel: usize, n: usize, window: usize) -> usize {
    let top = if sel < top {
        sel
    } else if sel >= top + window {
        sel + 1 - window
    } else {
        top
    };
    top.min(n.saturating_sub(window))
}

/// The chosen row and the first row shown after a tap at `p` on the paging buttons, which move the window a whole
/// window up or down from `top`, keeping the chosen row's place in it.
fn paged(p: [f32; 2], sel: usize, top: usize, n: usize, window: usize) -> Option<(usize, usize)> {
    let last = n.saturating_sub(window);
    let to = if n <= window {
        return None;
    } else if inside(p, PAGE_UP) && top > 0 {
        top.saturating_sub(window)
    } else if inside(p, PAGE_DOWN) && top < last {
        (top + window).min(last)
    } else {
        return None;
    };
    Some(((to + sel.saturating_sub(top)).min(n - 1), to))
}

/// The paging buttons beside Back, on a list of `n` longer than its `window`, showing from `top`.
fn draw_paging(c: &mut Canvas, top: usize, n: usize, window: usize) {
    if n <= window {
        return;
    }
    for (rect, text, live) in [
        (PAGE_UP, "menu.page_up", top > 0),
        (PAGE_DOWN, "menu.page_down", top + window < n),
    ] {
        let [x, y, w, h] = rect;
        board::draw(c, [x, y, w, h], Board::Plain);
        c.label(
            tr(text),
            x + w / 2.0,
            y + h / 2.0 - 20.0,
            36.0,
            if live { WHITE } else { DIM },
            Align::Center,
        );
    }
}

/// The Controls page, open over the Settings list: the row chosen, the seconds left to press the button that row
/// should take, and a word on what the last change did.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rebind {
    row: usize,
    top: usize,
    waiting: f32,
    note: String,
    note_t: f32,
}

impl Rebind {
    pub(crate) fn tick(&mut self, dt: f32) {
        self.waiting = (self.waiting - dt).max(0.0);
        self.note_t = (self.note_t - dt).max(0.0);
    }

    pub(crate) fn waiting(&self) -> bool {
        self.waiting > 0.0
    }

    fn say(&mut self, note: impl Into<String>) {
        self.note = note.into();
        self.note_t = NOTE_SHOWN;
    }
}

fn action_name(game: Buttons) -> &'static str {
    ACTIONS.iter().find(|a| a.0 == game).map_or("", |a| tr(a.1))
}

impl Game {
    /// A run's settings leave out Enemies, Game folder and Reset, and Game folder shows only where the
    /// platform lets the player choose one; a phone whose screen takes touches has Touch controls and
    /// Grenades where others have Screens; screen brightness shows only where the platform sets the backlights.
    pub(crate) fn settings_list(&self) -> Vec<Setting> {
        let phone = self.is_phone();
        Setting::ALL
            .into_iter()
            .filter(|s| match s {
                Setting::Enemies | Setting::Reset => !self.settings_in_run,
                Setting::Mods => {
                    !self.settings_in_run
                        && (!self.packs.is_empty()
                            || self.items_offered
                            || self.edits_packs
                            || self.publishes)
                }
                Setting::Folder => !self.settings_in_run && self.folder.is_some(),
                Setting::Relay => !self.settings_in_run && self.online_available(),
                Setting::Share => self.metrics_offered,
                Setting::TopBrightness | Setting::BottomBrightness => self.has_backlights(),
                Setting::Mouse => self.mouse,
                Setting::FrameCap => self.has_frame_caps(),
                Setting::Fullscreen => self.windowed,
                Setting::Screens => !phone,
                Setting::CornerMap => self.one_screen(),
                Setting::Touch => phone && self.touch_screen(),
                Setting::Grenades => phone && self.has_touch(),
                _ => true,
            })
            .collect()
    }

    /// Now and then one of the dead behind the title moans, off to one side.
    fn title_moan(&mut self, dt: f32) {
        const EVERY: f32 = 11.0;
        let nth = (self.clock / EVERY).floor();
        let roll = |k: f32| (fm::sin((nth + k) * 12.9898) * 43758.547).fract().abs();
        let at = nth * EVERY + 3.0 + roll(1.0) * 6.0;
        if self.clock >= at && self.clock - dt < at {
            self.sounds.push(Sfx::Moan {
                pan: (roll(2.0) * 160.0 - 80.0) as i8,
                gain: (70.0 + roll(3.0) * 60.0) as u8,
            });
        }
    }

    /// The title screen: Up and Down choose a row, A or a tap opens.
    pub(crate) fn title(&mut self, input: &Input, dt: f32) {
        self.reset_armed = (self.reset_armed - dt).max(0.0);
        self.reset_shown = (self.reset_shown - dt).max(0.0);
        self.title_moan(dt);
        let tapped = input.touch.filter(|_| input.touch_started);
        let back = input.pressed.contains(Buttons::B) || tapped.is_some_and(|p| inside(p, BACK));
        if self.page == Page::Main && self.metrics_offered && self.save.metrics == Consent::Unasked
        {
            self.page = Page::Share;
            return;
        }
        if self.page == Page::Main && self.reset_elsewhere.is_some() {
            self.page = Page::ResetElsewhere;
            return;
        }
        if self.page == Page::Main && self.separate.is_some() {
            self.page = Page::Separate;
            return;
        }
        match self.page {
            Page::Main => self.main_page(input, tapped),
            Page::Settings => {
                if self.settings(0, input, tapped) {
                    self.page = Page::Main;
                }
            }
            Page::Enemies => {
                if self.enemies_page(input, tapped) {
                    self.page = Page::Settings;
                }
            }
            Page::Mods => {
                if self.mods_page(input, tapped) {
                    self.page = Page::Settings;
                }
            }
            Page::Stats | Page::Credits if back => {
                self.page = Page::Main;
                self.credits_page = 0;
                self.sounds.push(Sfx::MenuBack);
            }
            Page::Stats
                if input.pressed.contains(Buttons::A)
                    || tapped.is_some_and(|p| inside(p, HISTORY)) =>
            {
                self.page = Page::History;
                self.history_page = 0;
                self.sounds.push(Sfx::MenuOpen);
            }
            Page::Stats
                if input.pressed.contains(Buttons::X)
                    || tapped.is_some_and(|p| inside(p, REPLAYS)) =>
            {
                self.page = Page::Replays;
                self.replays_asked = true;
                self.sounds.push(Sfx::MenuOpen);
            }
            Page::Replays if back => {
                self.page = Page::Stats;
                self.saved_replays.clear();
                self.sounds.push(Sfx::MenuBack);
            }
            Page::Replays => self.replays_page(input, tapped),
            Page::Dropped => self.dropped_page(input, tapped),
            Page::Publish => self.publish_page(input, tapped),
            Page::Note => self.page = Page::Main,
            Page::History if back => {
                self.page = Page::Stats;
                self.sounds.push(Sfx::MenuBack);
            }
            Page::History => {
                let next = input.pressed.any(Buttons::RIGHT | Buttons::R1 | Buttons::A)
                    || tapped.is_some_and(|p| inside(p, HISTORY));
                let by = next as i32 - input.pressed.any(Buttons::LEFT | Buttons::L1) as i32;
                let pages = self.history_pages() as i32;
                if by != 0 && pages > 1 {
                    self.history_page = (self.history_page as i32 + by).rem_euclid(pages) as usize;
                    self.sounds.push(Sfx::MenuMove);
                }
            }
            Page::Stats => {}
            Page::Credits => self.credits_input(input, tapped),
            Page::Online => self.online_page(input, tapped),
            Page::Join => self.join_page(input, tapped),
            Page::Lobby => self.lobby_page(input, tapped),
            Page::Relay => self.relay_page(input, tapped),
            Page::HowTo
                if tapped.is_some()
                    || input.pressed.any(
                        Buttons::A | Buttons::B | Buttons::X | Buttons::Y | Buttons::START,
                    ) =>
            {
                self.close_how_to(input.pressed.contains(Buttons::B));
            }
            Page::HowTo => {}
            Page::Setup => self.setup_page(input, tapped),
            Page::Share => self.share_page(input, tapped),
            Page::Separate => self.separate_page(input, tapped),
            Page::ResetElsewhere => self.reset_elsewhere_page(input, tapped),
            Page::Daily => self.daily_page(input, tapped),
        }
    }

    /// A or Share shares play stats, B or Don't share doesn't; either way the title opens, and Settings can change it.
    ///
    /// Where stats are on by default it is a notice instead.
    fn share_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        if self.metrics_on_by_default {
            return self.notice_page(input, tapped);
        }
        let hit = |button, rect| {
            input.pressed.contains(button) || tapped.is_some_and(|p| inside(p, rect))
        };
        if hit(Buttons::A, SHARE_YES) {
            self.share(true);
        } else if hit(Buttons::B, SHARE_NO) {
            self.share(false);
        }
    }

    /// A or Copy folds the separate save's progress into this one, B or Don't copy leaves both as they are.
    fn separate_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        let hit = |button, rect| {
            input.pressed.contains(button) || tapped.is_some_and(|p| inside(p, rect))
        };
        let copy = hit(Buttons::A, SHARE_YES);
        if !copy && !hit(Buttons::B, SHARE_NO) {
            return;
        }
        if let Some((_, other)) = self.separate.take().filter(|_| copy) {
            self.save = self.save.with_separate(&other);
            self.how_to_due &= !self.save.how_to_seen;
            self.ask_achievements();
        }
        self.separate_answer = Some(copy);
        self.page = Page::Main;
        self.sounds
            .push(if copy { Sfx::MenuOpen } else { Sfx::MenuBack });
    }

    /// A brings the progress back on every device, X resets here too. B does neither, so leaving a menu can't erase it.
    fn reset_elsewhere_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        let hit = |button, rect| {
            input.pressed.contains(button) || tapped.is_some_and(|p| inside(p, rect))
        };
        let back = hit(Buttons::A, SHARE_YES);
        if !back && !hit(Buttons::X, SHARE_NO) {
            return;
        }
        if let Some(other) = self.reset_elsewhere.take() {
            self.save = if back {
                self.save.brought_back(&other)
            } else {
                crate::Save {
                    device: None,
                    ..self.save.with_progress_of(&other)
                }
            };
            self.ask_achievements();
        }
        self.page = Page::Main;
        self.sounds.push(Sfx::MenuOpen);
    }

    /// The notice that stats are on: OK, in focus, keeps what the checkbox above it says, which starts checked. The
    /// D-pad moves between them, A or a tap picks, and B does nothing, so turning stats off is a choice made on purpose.
    fn notice_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        let was = self.notice;
        if input.pressed.any(Buttons::UP | Buttons::LEFT) {
            self.notice.on_box = true;
        } else if input.pressed.any(Buttons::DOWN | Buttons::RIGHT) {
            self.notice.on_box = false;
        }
        if let Some(p) = tapped.or(input.hover) {
            if inside(p, NOTICE_BOX) {
                self.notice.on_box = true;
            } else if inside(p, NOTICE_OK) {
                self.notice.on_box = false;
            }
        }
        if self.notice != was {
            self.sounds.push(Sfx::MenuMove);
        }
        let picked = input.pressed.contains(Buttons::A)
            || tapped.is_some_and(|p| inside(p, NOTICE_BOX) || inside(p, NOTICE_OK));
        if !picked {
            return;
        }
        if self.notice.on_box {
            self.notice.off = !self.notice.off;
            self.sounds.push(Sfx::MenuMove);
        } else {
            self.share(!self.notice.off);
            self.notice = Notice::default();
        }
    }

    fn share(&mut self, on: bool) {
        self.save.metrics = if on { Consent::Yes } else { Consent::No };
        self.page = Page::Main;
        self.sounds
            .push(if on { Sfx::MenuOpen } else { Sfx::MenuBack });
    }

    /// Marks the how-to page seen; a first Start that opened it goes on into the run, or back to Play's page if B
    /// backed out.
    fn close_how_to(&mut self, back: bool) {
        self.save.how_to_seen = true;
        self.how_to_due = false;
        let then_play = std::mem::take(&mut self.how_to_then_play);
        self.page = if then_play && back {
            Page::Setup
        } else {
            Page::Main
        };
        if then_play && !back {
            self.open(crate::Scene::Harvest);
        } else {
            self.sounds.push(Sfx::MenuBack);
        }
    }

    fn main_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        let step = input.pressed.contains(Buttons::DOWN) as i32
            - input.pressed.contains(Buttons::UP) as i32;
        if step != 0 {
            self.row = (self.row as i32 + step).rem_euclid(self.main_rows() as i32) as usize;
            self.sounds.push(Sfx::MenuMove);
            return;
        }
        if let Some(i) = input
            .hover
            .and_then(|p| (0..self.main_rows()).find(|&i| inside(p, main_row(i))))
            .filter(|&i| i != self.row)
        {
            self.row = i;
            self.sounds.push(Sfx::MenuMove);
        }
        let chosen = match tapped {
            Some(p) => (0..self.main_rows()).find(|&i| inside(p, main_row(i))),
            None => input
                .pressed
                .any(Buttons::START | Buttons::A)
                .then_some(self.row),
        };
        match chosen {
            Some(0) if crate::data::load_report().missing_pack.is_some() => {
                self.sounds.push(Sfx::Miss);
            }
            Some(0) => {
                self.row = 0;
                self.open_setup();
            }
            Some(QUIT_ROW) => {
                self.quit_asked = true;
                self.sounds.push(Sfx::MenuBack);
            }
            Some(i) if MAIN[i].0 == Page::Daily => {
                self.row = i;
                self.open_daily_page();
            }
            Some(i) => {
                self.row = i;
                self.page = MAIN[i].0;
                self.how_to_then_play = false;
                if self.page == Page::Settings {
                    self.open_settings(false);
                }
                self.sounds.push(Sfx::MenuOpen);
            }
            None => {}
        }
    }

    /// Moves the map runs start on `by` along Random and the hand-made maps.
    pub(crate) fn step_map(&mut self, by: i32) {
        let maps = crate::data::maps();
        let at = maps
            .iter()
            .position(|m| m.id == self.save.map.as_str())
            .map_or(0, |i| i + 1) as i32;
        let next = (at + by).rem_euclid(maps.len() as i32 + 1) as usize;
        self.save.map =
            crate::save::LookId::new(next.checked_sub(1).map_or("", |i| maps[i].id.as_str()));
        self.sounds.push(Sfx::MenuMove);
    }

    fn main_rows(&self) -> usize {
        if self.can_quit { MAIN.len() } else { QUIT_ROW }
    }

    pub(crate) fn open_settings(&mut self, in_run: bool) {
        self.settings_in_run = in_run;
        self.rebind = None;
        self.setting = 0;
        self.setting_top = 0;
        self.reset_armed = 0.0;
    }

    /// Up and Down choose, Left and Right (or the arrows) change, A toggles; returns true once B leaves.
    /// `input` is the pad of the player in `seat`.
    pub(crate) fn settings(
        &mut self,
        seat: usize,
        input: &Input,
        tapped: Option<[f32; 2]>,
    ) -> bool {
        if self.rebind.is_some() {
            if self.controls_page(seat, input, tapped) {
                self.rebind = None;
            }
            return false;
        }
        let list = self.settings_list();
        if input.pressed.any(Buttons::B | Buttons::START) || tapped.is_some_and(|p| inside(p, BACK))
        {
            self.reset_armed = 0.0;
            self.sounds.push(Sfx::MenuBack);
            return true;
        }
        let step = input.pressed.contains(Buttons::DOWN) as i32
            - input.pressed.contains(Buttons::UP) as i32;
        let (n, shown) = (list.len(), list.len().min(SET_ROWS));
        if step != 0 {
            self.setting = (self.setting as i32 + step).rem_euclid(list.len() as i32) as usize;
            self.setting_top = top_row(self.setting_top, self.setting, n, SET_ROWS);
            self.reset_armed = 0.0;
            self.sounds.push(Sfx::MenuMove);
            return false;
        }
        let first = top_row(self.setting_top, self.setting, n, SET_ROWS);
        self.setting_top = first;
        let row_at = |p: [f32; 2]| {
            (first..n.min(first + SET_ROWS)).find(|&i| inside(p, setting_row(i - first, shown)))
        };
        if let Some(i) = input.hover.and_then(row_at).filter(|&i| i != self.setting) {
            self.setting = i;
            self.reset_armed = 0.0;
            self.sounds.push(Sfx::MenuMove);
        }
        let mut by = input.pressed.contains(Buttons::RIGHT) as i32
            - input.pressed.contains(Buttons::LEFT) as i32;
        let mut press = input.pressed.contains(Buttons::A);
        if let Some(p) = tapped {
            if let Some((i, top)) = paged(p, self.setting, first, n, SET_ROWS) {
                (self.setting, self.setting_top) = (i, top);
                self.reset_armed = 0.0;
                self.sounds.push(Sfx::MenuMove);
                return false;
            }
            let Some(i) = row_at(p) else {
                return false;
            };
            self.setting = i;
            match p[0] {
                x if (x - LESS_X).abs() < 60.0 => by = -1,
                x if (x - MORE_X).abs() < 60.0 => by = 1,
                _ => press = true,
            }
        }
        let level = |v: u8, lo: u8| v.saturating_add_signed(by as i8).clamp(lo, LEVELS);
        match list[self.setting] {
            Setting::TopBrightness if by != 0 => {
                self.save.brightness[0] = level(self.save.brightness[0], 1)
            }
            Setting::BottomBrightness if by != 0 => {
                self.save.brightness[1] = level(self.save.brightness[1], 1)
            }
            Setting::Music if by != 0 => {
                self.save.music = level(self.save.music, 0);
                self.sounds.push(Sfx::MenuMove);
                return false;
            }
            Setting::Effects if by != 0 => {
                self.save.effects = level(self.save.effects, 0);
                self.sounds.push(Sfx::MenuMove);
                return false;
            }
            Setting::Mouse if by != 0 => self.save.mouse = level(self.save.mouse, 1),
            Setting::Rumble if by != 0 || press => {
                self.save.rumble = !self.save.rumble;
                if self.save.rumble {
                    self.rumble = 0.2;
                }
            }
            Setting::Fps if by != 0 || press => self.save.fps = !self.save.fps,
            Setting::Fullscreen if by != 0 || press => self.save.fullscreen = !self.save.fullscreen,
            Setting::FrameCap if by != 0 || press => {
                self.save.frame_cap = self.save.frame_cap.step(if by == 0 { 1 } else { by })
            }
            Setting::Share if by != 0 || press => {
                self.save.metrics = if self.save.metrics == Consent::Yes {
                    Consent::No
                } else {
                    Consent::Yes
                }
            }
            Setting::Screens if by != 0 || press => self.save.one_screen = !self.save.one_screen,
            Setting::CornerMap if by != 0 || press => self.save.corner_map = !self.save.corner_map,
            Setting::Touch if by != 0 || press => {
                self.save.touch = self.save.touch.step(if by == 0 { 1 } else { by })
            }
            Setting::Grenades if by != 0 || press => {
                self.save.touch_grenades = !self.save.touch_grenades
            }
            Setting::Shake if by != 0 || press => self.save.shake = !self.save.shake,
            Setting::Flashes if by != 0 || press => self.save.flashes = !self.save.flashes,
            Setting::Shapes if by != 0 || press => self.save.shapes = !self.save.shapes,
            Setting::TextSize if by != 0 || press => {
                self.save.text = self.save.text.step(if by == 0 { 1 } else { by })
            }
            Setting::Language if by != 0 || press => {
                let by = if by == 0 { 1 } else { by };
                self.save.language = crate::strings::step(self.save.language, by);
                crate::strings::speak(self.save.language);
            }
            Setting::Controls if by > 0 || press => {
                self.rebind = Some(Rebind::default());
                self.sounds.push(Sfx::MenuOpen);
                return false;
            }
            Setting::Enemies if by > 0 || press => {
                self.page = Page::Enemies;
                (self.enemy, self.enemy_top) = (0, 0);
                self.sounds.push(Sfx::MenuOpen);
                return false;
            }
            Setting::Mods if by > 0 || press => {
                self.page = Page::Mods;
                (self.mod_row, self.mod_top) = (0, 0);
                self.sounds.push(Sfx::MenuOpen);
                return false;
            }
            Setting::Relay if press || by > 0 => {
                self.open_relay(Page::Settings);
                return false;
            }
            Setting::Folder if press => {
                self.folder_asked = true;
                self.sounds.push(Sfx::MenuOpen);
                return false;
            }
            Setting::Reset if press && self.reset_armed > 0.0 => {
                self.save = self.save.without_progress();
                self.reset_armed = 0.0;
                self.reset_shown = RESET_SHOWN;
                self.sounds.push(Sfx::Turn);
                return false;
            }
            Setting::Reset if press => self.reset_armed = RESET_CONFIRM,
            _ => return false,
        }
        self.sounds.push(Sfx::MenuMove);
        false
    }

    /// Up and Down choose a game button's job, then A or a tap waits for the pad button or key to send it, which
    /// swaps with the job that had it; the last row restores them all. Returns true once B leaves.
    fn controls_page(&mut self, seat: usize, input: &Input, tapped: Option<[f32; 2]>) -> bool {
        let Some(mut r) = self.rebind.take() else {
            return true;
        };
        let leave = self.rebind_input(&mut r, seat, input, tapped);
        self.rebind = Some(r);
        leave
    }

    fn rebind_input(
        &mut self,
        r: &mut Rebind,
        seat: usize,
        input: &Input,
        tapped: Option<[f32; 2]>,
    ) -> bool {
        let rows = ACTIONS.len() + 1;
        if r.waiting() {
            if tapped.is_some() {
                r.waiting = 0.0;
                self.sounds.push(Sfx::MenuBack);
            } else if let Some(&pad) = BINDABLE
                .iter()
                .find(|&&b| self.raw_pressed[seat].contains(b))
            {
                let (game, name) = ACTIONS[r.row];
                match self.save.controls.bind(game, pad) {
                    Some(other) => r.say(trf("controls.swapped", &[&action_name(other)])),
                    None => r.say(trf("controls.no_change", &[&tr(name)])),
                }
                r.waiting = 0.0;
                self.sounds.push(Sfx::MenuOpen);
            }
            return false;
        }
        if input.pressed.any(Buttons::B | Buttons::START) || tapped.is_some_and(|p| inside(p, BACK))
        {
            self.sounds.push(Sfx::MenuBack);
            return true;
        }
        let step = input.pressed.contains(Buttons::DOWN) as i32
            - input.pressed.contains(Buttons::UP) as i32;
        if step != 0 {
            r.row = (r.row as i32 + step).rem_euclid(rows as i32) as usize;
            r.top = top_row(r.top, r.row, rows, CONTROL_ROWS);
            self.sounds.push(Sfx::MenuMove);
            return false;
        }
        let first = top_row(r.top, r.row, rows, CONTROL_ROWS);
        r.top = first;
        if let Some((i, top)) = tapped.and_then(|p| paged(p, r.row, first, rows, CONTROL_ROWS)) {
            (r.row, r.top) = (i, top);
            self.sounds.push(Sfx::MenuMove);
            return false;
        }
        let chosen = match tapped {
            Some(p) => (first..rows.min(first + CONTROL_ROWS))
                .find(|&i| inside(p, setting_row(i - first, CONTROL_ROWS))),
            None => input.pressed.contains(Buttons::A).then_some(r.row),
        };
        match chosen {
            Some(i) if i == ACTIONS.len() => {
                r.row = i;
                self.save.controls = Controls::default();
                r.say(tr("controls.all_back"));
                self.sounds.push(Sfx::MenuMove);
            }
            Some(i) => {
                r.row = i;
                r.waiting = REBIND_WAIT;
                r.note_t = 0.0;
                self.sounds.push(Sfx::MenuOpen);
            }
            None => {}
        }
        false
    }

    /// Up and Down choose a kind, A, Left, Right or a tap turns it on or off; returns true once B leaves.
    fn enemies_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) -> bool {
        let count = roster().enemies.len();
        if input.pressed.any(Buttons::B | Buttons::START) || tapped.is_some_and(|p| inside(p, BACK))
        {
            self.sounds.push(Sfx::MenuBack);
            return true;
        }
        let step = input.pressed.contains(Buttons::DOWN) as i32
            - input.pressed.contains(Buttons::UP) as i32;
        if step != 0 {
            self.enemy = (self.enemy as i32 + step).rem_euclid(count as i32) as usize;
            self.enemy_top = top_row(self.enemy_top, self.enemy, count, ENEMY_ROWS);
            self.sounds.push(Sfx::MenuMove);
            return false;
        }
        let first = top_row(self.enemy_top, self.enemy, count, ENEMY_ROWS);
        self.enemy_top = first;
        if let Some((i, top)) = tapped.and_then(|p| paged(p, self.enemy, first, count, ENEMY_ROWS))
        {
            (self.enemy, self.enemy_top) = (i, top);
            self.sounds.push(Sfx::MenuMove);
            return false;
        }
        if let Some(i) = input
            .hover
            .and_then(|p| {
                (first..count.min(first + ENEMY_ROWS))
                    .find(|&i| inside(p, setting_row(i - first, ENEMY_ROWS)))
            })
            .filter(|&i| i != self.enemy)
        {
            self.enemy = i;
            self.sounds.push(Sfx::MenuMove);
        }
        let toggle = match tapped {
            Some(p) => (first..count.min(first + ENEMY_ROWS))
                .find(|&i| inside(p, setting_row(i - first, ENEMY_ROWS)))
                .inspect(|&i| self.enemy = i)
                .is_some(),
            None => input
                .pressed
                .any(Buttons::A | Buttons::LEFT | Buttons::RIGHT),
        };
        if toggle {
            let flipped = self.save.enemies_off ^ 1 << self.enemy;
            if roster().all_off(flipped) {
                self.sounds.push(Sfx::Miss);
            } else {
                self.save.enemies_off = flipped;
                self.sounds.push(Sfx::MenuMove);
            }
        }
        false
    }

    /// Whether the save asks for the pack on at the next start.
    fn pack_wanted(&self, p: &FoundPack) -> bool {
        !self.save.mods_off.is_off(&p.key)
    }

    /// Whether the next start would load other packs than this one did.
    fn packs_pending(&self) -> bool {
        self.items_changed || self.packs.iter().any(|p| self.pack_wanted(p) != p.on)
    }

    /// The Mod packs page's rows under the packs.
    fn mod_actions(&self) -> Vec<ModAction> {
        let more = self.items_offered.then_some(ModAction::More);
        let restart = (self.restarts && self.packs_pending()).then_some(ModAction::Restart);
        let publish = self.publishes.then_some(ModAction::Publish);
        let edit = self.edits_packs.then_some(ModAction::Edit);
        more.into_iter()
            .chain(edit)
            .chain(publish)
            .chain(restart)
            .collect()
    }

    /// Up and Down choose a row. A, Left, Right or a tap turns a pack on or off from the next start, and A or a tap
    /// does what a row under the packs says; returns true once B leaves.
    fn mods_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) -> bool {
        let actions = self.mod_actions();
        let count = self.packs.len() + actions.len();
        self.mod_row = self.mod_row.min(count.saturating_sub(1));
        if input.pressed.any(Buttons::B | Buttons::START) || tapped.is_some_and(|p| inside(p, BACK))
        {
            self.sounds.push(Sfx::MenuBack);
            return true;
        }
        if count == 0 {
            return false;
        }
        let step = input.pressed.contains(Buttons::DOWN) as i32
            - input.pressed.contains(Buttons::UP) as i32;
        if step != 0 {
            self.mod_row = (self.mod_row as i32 + step).rem_euclid(count as i32) as usize;
            self.mod_top = top_row(self.mod_top, self.mod_row, count, MOD_ROWS);
            self.sounds.push(Sfx::MenuMove);
            return false;
        }
        let first = top_row(self.mod_top, self.mod_row, count, MOD_ROWS);
        self.mod_top = first;
        if let Some((i, top)) = tapped.and_then(|p| paged(p, self.mod_row, first, count, MOD_ROWS))
        {
            (self.mod_row, self.mod_top) = (i, top);
            self.sounds.push(Sfx::MenuMove);
            return false;
        }
        if let Some(i) = input
            .hover
            .and_then(|p| {
                (first..count.min(first + MOD_ROWS))
                    .find(|&i| inside(p, setting_row(i - first, MOD_ROWS)))
            })
            .filter(|&i| i != self.mod_row)
        {
            self.mod_row = i;
            self.sounds.push(Sfx::MenuMove);
        }
        let toggle = match tapped {
            Some(p) => (first..count.min(first + MOD_ROWS))
                .find(|&i| inside(p, setting_row(i - first, MOD_ROWS)))
                .inspect(|&i| self.mod_row = i)
                .is_some(),
            None => input
                .pressed
                .any(Buttons::A | Buttons::LEFT | Buttons::RIGHT),
        };
        if toggle && let Some(i) = self.mod_row.checked_sub(self.packs.len()) {
            if tapped.is_none() && !input.pressed.contains(Buttons::A) {
                return false;
            }
            match actions[i] {
                ModAction::More => self.asks.push(crate::Ask::BrowseItems),
                ModAction::Edit => self.asks.push(crate::Ask::EditPacks),
                ModAction::Publish => self.open_publish(),
                ModAction::Restart => self.drops.restart = true,
            }
            self.sounds.push(Sfx::MenuOpen);
        } else if toggle {
            let pack = &self.packs[self.mod_row];
            let off = self.pack_wanted(pack);
            let packs = &self.packs;
            if self
                .save
                .mods_off
                .set(&pack.key, off, |k| !packs.iter().any(|p| p.key == k))
            {
                self.sounds.push(Sfx::MenuMove);
            } else {
                self.sounds.push(Sfx::Miss);
            }
        }
        false
    }

    pub(crate) fn draw_menu(&self, f: &mut Frame) {
        let c = &mut f.bottom;
        if !self.title_on_one() {
            self.draw_backdrop(c);
        }
        match self.page {
            Page::Main => self.draw_main(c),
            Page::Settings => self.draw_settings(c),
            Page::Enemies => self.draw_enemies(c),
            Page::Mods => self.draw_mods(c),
            Page::Stats => self.draw_stats(c),
            Page::History => self.draw_history(c),
            Page::Credits => self.draw_credits(c),
            Page::HowTo => self.draw_how_to(c),
            Page::Online => self.draw_online(c),
            Page::Join => self.draw_join(c),
            Page::Lobby => self.draw_lobby(c),
            Page::Relay => self.draw_relay(c),
            Page::Replays => self.draw_replays(c),
            Page::Setup => self.draw_setup(c),
            Page::Share => self.draw_share(c),
            Page::Separate => self.draw_separate(c),
            Page::ResetElsewhere => self.draw_reset_elsewhere(c),
            Page::Daily => self.draw_daily(c),
            Page::Dropped => self.draw_dropped(c),
            Page::Publish => self.draw_publish(c),
            Page::Note => {}
        }
    }

    /// The title's night, darkened to read over, behind every page.
    fn draw_backdrop(&self, c: &mut Canvas) {
        c.clear = NIGHT;
        self.draw_night(c, [924.0, 84.0], 1.0, 640.0, true);
        c.rect(0.0, 0.0, SCREEN_W, SCREEN_H, [0.03, 0.03, 0.05, 0.55]);
    }

    /// What Settings hides of the run it opens over.
    fn draw_run_back(&self, c: &mut Canvas) {
        if self.settings_in_run {
            hide_run(c);
        }
    }

    /// The first launch's question, or the notice where stats are on by default, over the title's night.
    fn draw_share(&self, c: &mut Canvas) {
        let mid = SCREEN_W / 2.0;
        c.clear = NIGHT;
        self.draw_night(c, [924.0, 84.0], 1.0, 620.0, false);
        let [x, y, w, h] = SHARE_PANEL;
        c.rect(x, y, w, h, [0.08, 0.08, 0.1, 0.8]);
        let Notice { off, on_box } = self.notice;
        let notice = self.metrics_on_by_default;
        let (title, text, lines) = match (notice, off) {
            (false, _) => ("share.title", "share.text", 9),
            (true, false) => ("share.notice_title", "share.notice_text", 6),
            (true, true) => ("share.notice_off_title", "share.notice_text", 6),
        };
        c.label(tr(title), mid, 48.0, 52.0, WHITE, Align::Center);
        wrap_label(
            c,
            tr(text),
            mid,
            y + 20.0,
            32.0,
            w - 60.0,
            lines,
            WHITE,
            Align::Center,
        );
        if !notice {
            button(c, SHARE_YES, tr("share.yes"), true);
            button(c, SHARE_NO, tr("share.no"), false);
            return;
        }
        fit_label(
            c,
            &trf("share.policy", &[&PRIVACY_URL]),
            mid,
            414.0,
            22.0,
            w - 40.0,
            DIM,
            Align::Center,
        );
        let [x, y, w, h] = NOTICE_BOX;
        if on_box {
            board::draw(c, [x, y, w, h], Board::Lit);
        }
        let color = if on_box { HOT } else { WHITE };
        let (left, top) = (x + 70.0, y + 14.0);
        c.rect(left, top, 36.0, 36.0, color);
        c.rect(left + 3.0, top + 3.0, 30.0, 30.0, [0.08, 0.08, 0.1, 1.0]);
        if !off {
            for (i, j) in [(1, 4), (2, 5), (3, 6), (4, 5), (5, 4), (6, 3), (7, 2)] {
                let (i, j) = (i as f32 * 4.0, j as f32 * 4.0);
                c.rect(left + i, top + j - 2.0, 4.0, 8.0, color);
            }
        }
        fit_label(
            c,
            tr("settings.share"),
            left + 54.0,
            y + 16.0,
            32.0,
            w - 134.0,
            color,
            Align::Left,
        );
        button(c, NOTICE_OK, tr("share.ok"), !on_box);
    }

    fn draw_reset_elsewhere(&self, c: &mut Canvas) {
        let mid = SCREEN_W / 2.0;
        c.clear = NIGHT;
        self.draw_night(c, [924.0, 84.0], 1.0, 620.0, false);
        let [x, y, w, _] = SHARE_PANEL;
        c.rect(x, y, w, 480.0, [0.08, 0.08, 0.1, 0.8]);
        let room = w - 60.0;
        let center = Align::Center;
        fit_label(c, tr("reset.title"), mid, 48.0, 52.0, room, WHITE, center);
        let why = tr("reset.why");
        wrap_label(c, why, mid, y + 16.0, 32.0, room, 3, WHITE, center);
        let has = nights_and_kills(&self.save);
        fit_label(c, &has, mid, y + 156.0, 36.0, room, HOT, center);
        let how = tr("reset.how");
        wrap_label(c, how, mid, y + 236.0, 28.0, room, 5, DIM, center);
        button(c, SHARE_YES, tr("reset.back"), true);
        button(c, SHARE_NO, tr("reset.too"), false);
    }

    fn draw_separate(&self, c: &mut Canvas) {
        let Some((account, other)) = &self.separate else {
            return;
        };
        let mid = SCREEN_W / 2.0;
        c.clear = NIGHT;
        self.draw_night(c, [924.0, 84.0], 1.0, 620.0, false);
        let [x, y, w, _] = SHARE_PANEL;
        c.rect(x, y, w, 480.0, [0.08, 0.08, 0.1, 0.8]);
        c.label(tr("separate.title"), mid, 48.0, 52.0, WHITE, Align::Center);
        let found = nights_and_kills(other);
        wrap_label(
            c,
            tr("separate.why"),
            mid,
            y + 16.0,
            32.0,
            w - 60.0,
            3,
            WHITE,
            Align::Center,
        );
        fit_label(
            c,
            &found,
            mid,
            y + 176.0,
            32.0,
            w - 60.0,
            DIM,
            Align::Center,
        );
        fit_label(
            c,
            &trf("separate.ask", &[account]),
            mid,
            y + 226.0,
            36.0,
            w - 60.0,
            HOT,
            Align::Center,
        );
        wrap_label(
            c,
            tr("separate.how"),
            mid,
            y + 284.0,
            30.0,
            w - 60.0,
            4,
            WHITE,
            Align::Center,
        );
        button(c, SHARE_YES, tr("separate.yes"), true);
        button(c, SHARE_NO, tr("separate.no"), false);
    }

    fn draw_main(&self, c: &mut Canvas) {
        let pulse = 0.55 + 0.45 * fm::sin(self.clock * 3.0).abs();
        let missing = crate::data::load_report().missing_pack.as_deref();
        for (i, (_, name)) in MAIN.iter().enumerate().take(self.main_rows()) {
            let [x, y, w, h] = main_row(i);
            let on = i == self.row;
            let off = i == 0 && missing.is_some();
            board::draw(
                c,
                [x, y, w, h],
                if off { Board::Off } else { Board::on(on) },
            );
            let color = if off {
                DIM
            } else if on {
                [HOT[0], HOT[1], HOT[2], if i == 0 { pulse } else { 1.0 }]
            } else {
                WHITE
            };
            let size = if i == 0 { 52.0 } else { 42.0 };
            c.label(
                tr(name),
                x + w / 2.0,
                y + h / 2.0 - size / 2.0,
                size,
                color,
                Align::Center,
            );
        }
        if let Some(how) = missing {
            let (y, mid, red) = (MISSING_Y, SCREEN_W / 2.0, [1.0, 0.55, 0.5, 1.0]);
            c.rect(
                mid - 420.0,
                y - 10.0,
                840.0,
                150.0,
                [0.45, 0.12, 0.12, 0.35],
            );
            c.label(tr("menu.no_pak"), mid, y + 6.0, 44.0, red, Align::Center);
            wrap_label(c, how, mid, y + 62.0, 28.0, 800.0, 2, WHITE, Align::Center);
            return;
        }
        if self.title_on_one() && !self.has_touch() {
            c.hint(
                tr("menu.hint_walk"),
                SCREEN_W / 2.0,
                SCREEN_H - 86.0,
                36.0,
                DIM,
                Align::Center,
            );
            c.hint(
                tr("menu.hint_map"),
                SCREEN_W / 2.0,
                SCREEN_H - 44.0,
                36.0,
                DIM,
                Align::Center,
            );
            return;
        }
        c.hint(
            tr("menu.hint_strafe"),
            SCREEN_W / 2.0,
            SCREEN_H - 84.0,
            24.0,
            DIM,
            Align::Center,
        );
        c.hint(
            tr("menu.hint_pick"),
            SCREEN_W / 2.0,
            SCREEN_H - 50.0,
            24.0,
            DIM,
            Align::Center,
        );
    }

    pub(crate) fn draw_settings(&self, c: &mut Canvas) {
        if let Some(r) = &self.rebind {
            return self.draw_controls(c, r);
        }
        self.draw_run_back(c);
        c.label(
            tr("menu.settings"),
            SCREEN_W / 2.0,
            24.0,
            48.0,
            WHITE,
            Align::Center,
        );
        let list = self.settings_list();
        let first = top_row(self.setting_top, self.setting, list.len(), SET_ROWS);
        let shown = list.len().min(SET_ROWS);
        for (i, &s) in list.iter().enumerate().skip(first).take(SET_ROWS) {
            let [x, y, w, h] = setting_row(i - first, shown);
            let on = i == self.setting;
            board::draw(c, [x, y, w, h], Board::on(on));
            let mid = y + h / 2.0;
            let armed = s == Setting::Reset && self.reset_armed > 0.0;
            let red = [1.0, 0.45, 0.4, 1.0];
            let name = if armed {
                pad::menu_hint(if self.syncs {
                    tr("settings.press_again_all")
                } else {
                    tr("settings.press_again")
                })
            } else {
                s.name().to_string()
            };
            c.label(
                name,
                x + 30.0,
                mid - 20.0,
                38.0,
                if armed {
                    red
                } else if on {
                    HOT
                } else {
                    WHITE
                },
                Align::Left,
            );
            let (value, lo) = match s {
                Setting::TopBrightness => (self.save.brightness[0], 1),
                Setting::BottomBrightness => (self.save.brightness[1], 1),
                Setting::Music => (self.save.music, 0),
                Setting::Effects => (self.save.effects, 0),
                Setting::Mouse => (self.save.mouse, 1),
                Setting::Rumble
                | Setting::Fps
                | Setting::Fullscreen
                | Setting::CornerMap
                | Setting::Share
                | Setting::Shake
                | Setting::Flashes
                | Setting::Shapes => {
                    let v = match s {
                        Setting::Rumble => self.save.rumble,
                        Setting::Fps => self.save.fps,
                        Setting::Fullscreen => self.save.fullscreen,
                        Setting::Share => self.save.metrics == Consent::Yes,
                        Setting::Shake => self.save.shake,
                        Setting::Flashes => self.save.flashes,
                        Setting::Shapes => self.save.shapes,
                        _ => self.save.corner_map,
                    };
                    c.label(
                        if v {
                            tr("settings.on")
                        } else {
                            tr("settings.off")
                        },
                        (LESS_X + MORE_X) / 2.0,
                        mid - 20.0,
                        38.0,
                        if v { HOT } else { DIM },
                        Align::Center,
                    );
                    continue;
                }
                Setting::Screens
                | Setting::Touch
                | Setting::Grenades
                | Setting::TextSize
                | Setting::Language
                | Setting::FrameCap => {
                    let label = match s {
                        Setting::FrameCap => self.save.frame_cap.name(),
                        Setting::Screens if self.save.one_screen => tr("settings.one"),
                        Setting::Screens => tr("settings.two"),
                        Setting::Touch => self.save.touch.name(),
                        Setting::TextSize => self.save.text.name(),
                        Setting::Language => crate::strings::language_name(),
                        _ if self.save.touch_grenades => tr("settings.by_touch"),
                        _ => tr("settings.by_pad"),
                    };
                    c.label(
                        label,
                        (LESS_X + MORE_X) / 2.0,
                        mid - 20.0,
                        38.0,
                        HOT,
                        Align::Center,
                    );
                    continue;
                }
                Setting::Controls => {
                    let changed = !self.save.controls.is_default();
                    c.label(
                        if changed {
                            tr("settings.changed")
                        } else {
                            tr("settings.default")
                        },
                        x + w - 30.0,
                        mid - 20.0,
                        38.0,
                        if changed { HOT } else { DIM },
                        Align::Right,
                    );
                    continue;
                }
                Setting::Enemies => {
                    let r = roster();
                    let on = (0..r.enemies.len())
                        .filter(|i| self.save.enemies_off & 1 << i == 0)
                        .count();
                    c.label(
                        trf("settings.some_on", &[&on, &r.enemies.len()]),
                        x + w - 30.0,
                        mid - 20.0,
                        38.0,
                        if on < r.enemies.len() { HOT } else { DIM },
                        Align::Right,
                    );
                    continue;
                }
                Setting::Mods => {
                    let pending = self.packs_pending();
                    let on = self.packs.iter().filter(|p| self.pack_wanted(p)).count();
                    let text = if pending {
                        tr("settings.restart").to_string()
                    } else {
                        trf("settings.some_on", &[&on, &self.packs.len()])
                    };
                    c.label(
                        text,
                        x + w - 30.0,
                        mid - 20.0,
                        38.0,
                        if pending || on < self.packs.len() {
                            HOT
                        } else {
                            DIM
                        },
                        Align::Right,
                    );
                    continue;
                }
                Setting::Folder => {
                    let (name, color) = match self.folder.as_deref() {
                        Some("") | None => (tr("settings.choose"), HOT),
                        Some(name) => (name, if on { HOT } else { WHITE }),
                    };
                    fit_label(
                        c,
                        name,
                        x + w - 30.0,
                        mid - 20.0,
                        38.0,
                        w - 420.0,
                        color,
                        Align::Right,
                    );
                    continue;
                }
                Setting::Relay => {
                    let relay = self.save.relay.as_str();
                    let (name, color) = if relay.is_empty() {
                        (tr("settings.this_machine"), DIM)
                    } else {
                        (relay, if on { HOT } else { WHITE })
                    };
                    fit_label(
                        c,
                        name,
                        x + w - 30.0,
                        mid - 20.0,
                        38.0,
                        w - 420.0,
                        color,
                        Align::Right,
                    );
                    continue;
                }
                Setting::Reset => {
                    let hint = if armed {
                        tr("settings.reset_armed")
                    } else {
                        tr("settings.reset_safe")
                    };
                    c.label(
                        hint,
                        x + w - 30.0,
                        mid - 14.0,
                        24.0,
                        if armed { red } else { DIM },
                        Align::Right,
                    );
                    continue;
                }
            };
            let arrow = |live: bool| if live { HOT } else { [1.0, 1.0, 1.0, 0.15] };
            c.label(
                "<",
                LESS_X,
                mid - 24.0,
                44.0,
                arrow(value > lo),
                Align::Center,
            );
            c.label(
                ">",
                MORE_X,
                mid - 24.0,
                44.0,
                arrow(value < LEVELS),
                Align::Center,
            );
            let (left, span) = (LESS_X + 40.0, MORE_X - LESS_X - 80.0);
            let cell = span / LEVELS as f32;
            for l in 0..LEVELS {
                let lit = l < value;
                c.rect(
                    left + l as f32 * cell + 3.0,
                    mid - 14.0,
                    cell - 6.0,
                    28.0,
                    if lit { HOT } else { [1.0, 1.0, 1.0, 0.12] },
                );
            }
        }
        draw_paging(c, first, list.len(), SET_ROWS);
        back_button(c);
    }

    /// Each job with the pad button that does it, named as the last pad used names it, and the key where there is
    /// a keyboard; the row awaiting a button pulses.
    fn draw_controls(&self, c: &mut Canvas, r: &Rebind) {
        self.draw_run_back(c);
        c.label(
            tr("settings.controls"),
            SCREEN_W / 2.0,
            24.0,
            48.0,
            WHITE,
            Align::Center,
        );
        let family = pad::last_pad();
        let (pad_x, key_x) = if self.keyboard {
            (700.0, 880.0)
        } else {
            (840.0, 0.0)
        };
        let head = 74.0;
        c.label(family.name(), pad_x, head, 22.0, DIM, Align::Center);
        if self.keyboard {
            c.label(tr("controls.keys"), key_x, head, 22.0, DIM, Align::Center);
        }
        let (status, color) = if r.waiting() {
            (
                trf(
                    "controls.press",
                    &[&tr(ACTIONS[r.row].1), &r.waiting.ceil()],
                ),
                HOT,
            )
        } else if r.note_t > 0.0 {
            (r.note.clone(), HOT)
        } else {
            (pad::menu_hint(tr("controls.hint")), DIM)
        };
        fit_label(
            c,
            &status,
            40.0,
            head,
            22.0,
            pad_x - 120.0,
            color,
            Align::Left,
        );
        let pulse = 0.5 + 0.5 * fm::sin(self.clock * 6.0).abs();
        let rows = ACTIONS.len() + 1;
        let first = top_row(r.top, r.row, rows, CONTROL_ROWS);
        draw_paging(c, first, rows, CONTROL_ROWS);
        for (row, i) in (first..rows.min(first + CONTROL_ROWS)).enumerate() {
            let [x, y, w, h] = setting_row(row, CONTROL_ROWS);
            let sel = i == r.row;
            let armed = sel && r.waiting();
            board::draw(c, [x, y, w, h], Board::on(sel));
            if armed {
                c.rect(x, y, w, h, [1.0, 0.85, 0.3, 0.3 * pulse]);
            }
            let mid = y + h / 2.0;
            let name_color = if sel { HOT } else { WHITE };
            let Some(&(game, name)) = ACTIONS.get(i) else {
                c.label(
                    tr("controls.default"),
                    x + 30.0,
                    mid - 20.0,
                    38.0,
                    name_color,
                    Align::Left,
                );
                let same = self.save.controls.is_default();
                c.label(
                    if same {
                        tr("controls.in_use")
                    } else {
                        tr("controls.put_back")
                    },
                    x + w - 30.0,
                    mid - 14.0,
                    26.0,
                    if same { DIM } else { HOT },
                    Align::Right,
                );
                continue;
            };
            fit_label(
                c,
                tr(name),
                x + 30.0,
                mid - 20.0,
                38.0,
                pad_x - 100.0 - x,
                name_color,
                Align::Left,
            );
            let moved = self.save.controls.physical(game) != game;
            let shown = if armed {
                pad::Label::Own("?")
            } else {
                pad::label_as(family, game)
            };
            fit_label(
                c,
                &shown,
                pad_x,
                mid - 20.0,
                38.0,
                170.0,
                if armed || moved { HOT } else { WHITE },
                Align::Center,
            );
            if self.keyboard {
                fit_label(
                    c,
                    &pad::label_as(PadFamily::Keyboard, game),
                    key_x,
                    mid - 20.0,
                    38.0,
                    170.0,
                    if moved { HOT } else { DIM },
                    Align::Center,
                );
            }
        }
        back_button(c);
    }

    fn draw_enemies(&self, c: &mut Canvas) {
        let r = roster();
        c.label(
            tr("settings.enemies"),
            SCREEN_W / 2.0,
            24.0,
            48.0,
            WHITE,
            Align::Center,
        );
        let first = top_row(self.enemy_top, self.enemy, r.enemies.len(), ENEMY_ROWS);
        draw_paging(c, first, r.enemies.len(), ENEMY_ROWS);
        for (row, i) in (first..r.enemies.len().min(first + ENEMY_ROWS)).enumerate() {
            let [x, y, w, h] = setting_row(row, ENEMY_ROWS);
            let (sel, on) = (i == self.enemy, self.save.enemies_off & 1 << i == 0);
            board::draw(c, [x, y, w, h], Board::on(sel));
            let [cr, cg, cb, _] = self.mix_shade(i);
            c.rect(x, y, 10.0, h, [cr, cg, cb, if on { 1.0 } else { 0.25 }]);
            let e = &r.enemies[i];
            let icon = e.look.walk[0][0];
            let scale = (h - 16.0) / icon.h();
            c.art(
                icon,
                x + 20.0,
                y + 8.0,
                scale,
                false,
                if on { WHITE } else { [1.0, 1.0, 1.0, 0.3] },
            );
            let left = x + 40.0 + icon.w() * scale;
            fit_label(
                c,
                e.name.show(),
                left,
                y + h / 2.0 - 20.0,
                38.0,
                (LESS_X + MORE_X) / 2.0 - 60.0 - left,
                if sel {
                    HOT
                } else if on {
                    WHITE
                } else {
                    DIM
                },
                Align::Left,
            );
            c.label(
                if on {
                    tr("settings.on")
                } else {
                    tr("settings.off")
                },
                (LESS_X + MORE_X) / 2.0,
                y + h / 2.0 - 20.0,
                38.0,
                if on { HOT } else { DIM },
                Align::Center,
            );
            if !e.built_in {
                c.label(
                    tr("enemies.card"),
                    x + w - 24.0,
                    y + h / 2.0 - 14.0,
                    26.0,
                    DIM,
                    Align::Right,
                );
            }
        }
        back_button(c);
    }

    /// Each pack by name, with its file and key under it, whether it plays from the next start, and a note on any
    /// that the next start changes.
    fn draw_mods(&self, c: &mut Canvas) {
        c.label(
            tr("settings.mods"),
            SCREEN_W / 2.0,
            24.0,
            48.0,
            WHITE,
            Align::Center,
        );
        let actions = self.mod_actions();
        let count = self.packs.len() + actions.len();
        let chosen = self.mod_row.min(count.saturating_sub(1));
        let first = top_row(self.mod_top, chosen, count, MOD_ROWS);
        draw_paging(c, first, count, MOD_ROWS);
        for (row, i) in (first..count.min(first + MOD_ROWS)).enumerate() {
            let [x, y, w, h] = setting_row(row, MOD_ROWS);
            let Some(p) = self.packs.get(i) else {
                let sel = i == chosen;
                board::draw(c, [x, y, w, h], Board::on(sel));
                let text = match actions[i - self.packs.len()] {
                    ModAction::More => tr("mods.more"),
                    ModAction::Edit => tr("mods.edit"),
                    ModAction::Publish => tr("mods.publish"),
                    ModAction::Restart => tr("mods.restart_now"),
                };
                let color = if sel { HOT } else { WHITE };
                fit_label(
                    c,
                    text,
                    SCREEN_W / 2.0,
                    y + h / 2.0 - 18.0,
                    32.0,
                    w - 48.0,
                    color,
                    Align::Center,
                );
                continue;
            };
            let (sel, on) = (i == chosen, self.pack_wanted(p));
            board::draw(c, [x, y, w, h], Board::on(sel));
            let room = w - 260.0;
            fit_label(
                c,
                &p.name,
                x + 24.0,
                y + 1.0,
                28.0,
                room,
                if sel {
                    HOT
                } else if on {
                    WHITE
                } else {
                    DIM
                },
                Align::Left,
            );
            let stem = p.file.strip_suffix(".pak").unwrap_or(&p.file);
            let under = if let Some(number) = p.item {
                trf("mods.item", &[&number])
            } else if crate::save::pack_key(stem) == p.key {
                p.file.clone()
            } else {
                trf("mods.id", &[&p.file, &p.key])
            };
            fit_label(c, &under, x + 24.0, y + 30.0, 18.0, room, DIM, Align::Left);
            c.label(
                if on {
                    tr("settings.on")
                } else {
                    tr("settings.off")
                },
                x + w - 24.0,
                y + 1.0,
                28.0,
                if on { HOT } else { DIM },
                Align::Right,
            );
            if on != p.on {
                c.label(
                    if on {
                        tr("mods.on_after")
                    } else {
                        tr("mods.off_after")
                    },
                    x + w - 24.0,
                    y + 30.0,
                    18.0,
                    HOT,
                    Align::Right,
                );
            }
        }
        let [_, y, _, h] = setting_row(count.min(MOD_ROWS), MOD_ROWS);
        let pending = self.packs_pending();
        let note = if self.items_changed {
            tr("mods.arrived")
        } else if pending {
            tr("mods.restart")
        } else {
            tr("mods.applies")
        };
        fit_label(
            c,
            note,
            SCREEN_W / 2.0,
            y + h / 2.0 - 12.0,
            24.0,
            SCREEN_W - 80.0,
            if pending { HOT } else { DIM },
            Align::Center,
        );
        back_button(c);
    }

    /// Player 1's card walking on the top screen, turning through its facings, under its name.
    pub(crate) fn draw_player(&self, c: &mut Canvas) {
        let looks = crate::player_looks();
        let id = self.shown_card(0);
        let Some(p) = looks.iter().find(|l| l.id == id).or(looks.first()) else {
            return;
        };
        let lock = self.card_lock(&p.id);
        c.rect(0.0, 560.0, SCREEN_W, 208.0, [0.1, 0.08, 0.07, 1.0]);
        let (facing, flip) =
            [(0, false), (1, false), (2, false), (1, true)][(self.clock / 1.5) as usize % 4];
        let walk = &p.look.walk[facing];
        let frame = crate::harvest::strolling(walk, self.clock);
        let scale = 300.0 / frame.h().max(frame.w());
        if lock.is_some() {
            c.circle(SCREEN_W / 2.0, 450.0, 150.0, crate::setup::MOON);
        }
        c.art(
            frame,
            SCREEN_W / 2.0 - frame.w() * scale / 2.0,
            600.0 - frame.h() * scale,
            scale,
            flip,
            if lock.is_some() {
                crate::setup::SHADE
            } else {
                WHITE
            },
        );
        fit_label(
            c,
            p.name.show(),
            SCREEN_W / 2.0,
            40.0,
            64.0,
            SCREEN_W - 80.0,
            HOT,
            Align::Center,
        );
        let (said, color) = match &lock {
            Some(how) => (trf("player.locked", &[how]), HOT),
            None => (p.about.show().to_string(), WHITE),
        };
        wrap_label(
            c,
            &said,
            SCREEN_W / 2.0,
            118.0,
            28.0,
            SCREEN_W - 80.0,
            2,
            color,
            Align::Center,
        );
        let note = if looks.len() > 1 {
            trf(
                "player.which",
                &[
                    &(looks.iter().position(|l| l.id == p.id).unwrap_or(0) + 1),
                    &looks.len(),
                ],
            )
        } else {
            tr("player.add_more").to_string()
        };
        c.label(note, SCREEN_W / 2.0, 200.0, 26.0, DIM, Align::Center);
        if lock.is_some() {
            return;
        }
        let d = self.save.difficulty;
        let start = p.start_names(d.tier());
        let kit = if start.is_empty() {
            tr("player.no_weapons").to_string()
        } else {
            start.join(", ")
        };
        fit_label(
            c,
            &trf("player.starts", &[&d.name(), &kit]),
            SCREEN_W / 2.0,
            240.0,
            28.0,
            SCREEN_W - 80.0,
            WHITE,
            Align::Center,
        );
    }

    /// Kind `i`'s colour in the spawn mix, and on its row of the list: `HOT` when highlighted.
    fn mix_shade(&self, i: usize) -> Color {
        const SHADES: [[f32; 4]; 4] = [
            [0.55, 0.62, 0.78, 1.0],
            [0.5, 0.75, 0.55, 1.0],
            [0.78, 0.5, 0.62, 1.0],
            [0.62, 0.55, 0.85, 1.0],
        ];
        if i == self.enemy {
            HOT
        } else {
            SHADES[i % SHADES.len()]
        }
    }

    /// How a night's spawns split between the kinds left on, dusk to dawn across the foot of the top screen.
    fn draw_spawn_mix(&self, c: &mut Canvas) {
        const COLUMNS: usize = 60;
        let r = roster();
        let [x, y, w, h] = [40.0, 664.0, SCREEN_W - 80.0, 64.0];
        c.label(tr("enemies.mix"), x, 628.0, 26.0, DIM, Align::Left);
        let col = w / COLUMNS as f32;
        for k in 0..COLUMNS {
            let minutes = (k as f32 + 0.5) / COLUMNS as f32 * crate::harvest::night_minutes();
            let mut top = y + h;
            for (i, share) in r
                .shares(minutes, self.save.enemies_off)
                .into_iter()
                .enumerate()
            {
                let tall = share * h;
                if tall > 0.0 {
                    c.rect(
                        x + k as f32 * col,
                        top - tall,
                        col + 0.5,
                        tall,
                        self.mix_shade(i),
                    );
                }
                top -= tall;
            }
        }
        c.label(tr("enemies.dusk"), x, y + h + 4.0, 22.0, DIM, Align::Left);
        c.label(
            tr("enemies.dawn"),
            x + w,
            y + h + 4.0,
            22.0,
            DIM,
            Align::Right,
        );
    }

    /// The highlighted kind walking on the top screen, turning through its facings, beside its numbers.
    pub(crate) fn draw_enemy(&self, c: &mut Canvas) {
        let r = roster();
        let Some(e) = r.enemies.get(self.enemy) else {
            return;
        };
        let on = self.save.enemies_off & 1 << self.enemy == 0;
        c.rect(0.0, 560.0, SCREEN_W, 208.0, [0.1, 0.08, 0.07, 1.0]);
        let turn = (self.clock / 1.5) as usize % 4;
        let (facing, flip) = [(0, false), (1, false), (2, false), (1, true)][turn];
        let walk = &e.look.walk[facing];
        let frame = walk[(self.clock * 8.0 * e.speed / 20.0) as usize % walk.len()];
        let scale = 300.0 / frame.h().max(frame.w());
        c.art(
            frame,
            280.0 - frame.w() * scale / 2.0,
            600.0 - frame.h() * scale,
            scale,
            flip,
            if on { WHITE } else { [0.35, 0.35, 0.4, 1.0] },
        );
        if !on {
            c.label(
                tr("enemies.off"),
                280.0,
                400.0,
                64.0,
                [1.0, 0.45, 0.4, 1.0],
                Align::Center,
            );
        }
        wrap_label(
            c,
            e.about.show(),
            280.0,
            60.0,
            30.0,
            480.0,
            3,
            WHITE,
            Align::Center,
        );
        self.draw_spawn_mix(c);
        fit_label(
            c,
            e.name.show(),
            560.0,
            60.0,
            64.0,
            SCREEN_W - 560.0 - 24.0,
            HOT,
            Align::Left,
        );
        let night = crate::harvest::night_minutes();
        let arrives = match r.arrivals(self.enemy, night, self.save.enemies_off) {
            None => trf("enemies.share", &[&0]),
            Some(a) => {
                let percent = |share: f32| (share * 100.0).round();
                let share = match (percent(a.least), percent(a.most)) {
                    (_, 0.0) => tr("enemies.share_under").to_string(),
                    (least, most) if least == most => trf("enemies.share", &[&most]),
                    (least, most) => trf("enemies.share_range", &[&least, &most]),
                };
                if a.from > 0.0 {
                    trf(
                        "enemies.share_from",
                        &[&share, &((a.from * 10.0).round() / 10.0)],
                    )
                } else {
                    share
                }
            }
        };
        let rows = [
            (tr("enemies.health"), e.hp.to_string()),
            (tr("enemies.speed"), e.speed.to_string()),
            (tr("enemies.bite"), e.damage.to_string()),
            (tr("enemies.hearts"), e.xp.to_string()),
            (tr("enemies.weight"), e.mass.to_string()),
        ];
        for (i, (name, value)) in rows.iter().enumerate() {
            let y = 160.0 + i as f32 * 56.0;
            c.label(*name, 560.0, y, 36.0, DIM, Align::Left);
            c.label(value.clone(), 900.0, y, 36.0, WHITE, Align::Right);
        }
        fit_label(
            c,
            &arrives,
            560.0,
            450.0,
            28.0,
            SCREEN_W - 560.0 - 24.0,
            DIM,
            Align::Left,
        );
        let traits = [
            (e.heavy, tr("enemies.staggers")),
            (r.leader == self.enemy, tr("enemies.leads")),
            (r.harvester == self.enemy, tr("enemies.rises")),
            (!e.built_in, tr("enemies.from_card")),
        ];
        for (i, (_, line)) in traits.iter().filter(|t| t.0).enumerate() {
            c.label(
                *line,
                560.0,
                500.0 + i as f32 * 36.0,
                28.0,
                HOT,
                Align::Left,
            );
        }
    }

    fn draw_stats(&self, c: &mut Canvas) {
        let s = self.save.records(self.save.difficulty);
        let (open, all, _) = harvest::unlocked(&self.progress());
        let rows = [
            (
                tr("stats.longest"),
                format!("{}:{:02}", s.best / 60, s.best % 60),
            ),
            (tr("stats.level"), s.best_level.to_string()),
            (tr("stats.kills"), s.kills.to_string()),
            (tr("stats.nights"), s.nights.to_string()),
            (tr("stats.dawns"), s.dawns.to_string()),
            (
                tr("stats.breakers"),
                trf("stats.to_dawn", &[&s.breakers, &s.breaker_dawns]),
            ),
            (tr("stats.dps"), s.best_dps.to_string()),
            (tr("stats.unlocked"), trf("stats.of", &[&open, &all])),
            (
                tr("stats.cards"),
                crate::data::load_report().cards.to_string(),
            ),
            (
                tr("settings.mods"),
                crate::data::load_report().mods.len().to_string(),
            ),
        ];
        fit_label(
            c,
            &trf("stats.title", &[&self.save.difficulty.name()]),
            SCREEN_W / 2.0,
            24.0,
            48.0,
            SCREEN_W - 80.0,
            WHITE,
            Align::Center,
        );
        for (i, (name, value)) in rows.iter().enumerate() {
            let y = STATS_TOP + i as f32 * STATS_H;
            let row = [120.0, y - 5.0, SCREEN_W - 240.0, STATS_H - 4.0];
            board::draw(c, row, Board::Off);
            c.label(*name, 160.0, y, 36.0, DIM, Align::Left);
            c.label(value.clone(), SCREEN_W - 160.0, y, 36.0, HOT, Align::Right);
        }
        let mods = &crate::data::load_report().mods;
        if !mods.is_empty() {
            let line: String = mods
                .iter()
                .map(|m| m.trim_end_matches(".pak"))
                .collect::<Vec<_>>()
                .join(", ")
                .chars()
                .take(60)
                .collect();
            c.label(
                line,
                SCREEN_W - 160.0,
                STATS_TOP + rows.len() as f32 * STATS_H - 8.0,
                24.0,
                DIM,
                Align::Right,
            );
        }
        let report = crate::data::load_report();
        if !report.version.is_empty() {
            fit_label(
                c,
                &trf("stats.version", &[&report.versions()]),
                24.0,
                36.0,
                24.0,
                300.0,
                DIM,
                Align::Left,
            );
        }
        back_button(c);
        let [x, y, w, h] = REPLAYS;
        board::draw(c, [x, y, w, h], Board::Plain);
        c.label(
            pad::menu_hint(tr("stats.replays")),
            x + w / 2.0,
            y + h / 2.0 - 22.0,
            40.0,
            WHITE,
            Align::Center,
        );
        let [x, y, w, h] = HISTORY;
        board::draw(c, [x, y, w, h], Board::Plain);
        c.label(
            pad::menu_hint(tr("stats.history")),
            x + w / 2.0,
            y + h / 2.0 - 22.0,
            40.0,
            WHITE,
            Align::Center,
        );
    }

    /// The how-to page's rows, each an icon and a line or two, worded for touch, one screen or two.
    pub(crate) fn how_to_lines(&self) -> [(Option<crate::art::Art>, String); 6] {
        use crate::art;
        let touch = self.how_to_by_touch();
        let r = roster();
        let harvester = r.enemies.get(r.harvester).map(|e| e.look.walk[0][0]);
        let looks = crate::player_looks();
        let id = self.seat_card(0);
        let player = looks
            .iter()
            .find(|l| l.id == id)
            .or(looks.first())
            .map(|p| p.look.walk[0][0]);
        let (walk, cards, grenades, map) = if touch {
            (
                tr("how_to.touch_walk"),
                tr("how_to.touch_cards"),
                if self.save.touch_grenades {
                    tr("how_to.touch_grenades")
                } else {
                    tr("how_to.pad_grenades")
                },
                tr("how_to.touch_map"),
            )
        } else {
            let walk = tr("how_to.walk");
            let cards = tr("how_to.cards");
            if self.one_screen() {
                (walk, cards, tr("how_to.one_grenades"), tr("how_to.one_map"))
            } else {
                (walk, cards, tr("how_to.two_grenades"), tr("how_to.two_map"))
            }
        };
        [
            (player, walk),
            (Some(art::ICON_PISTOL), tr("how_to.weapons")),
            (Some(art::ZOMBIE_HEART[0]), cards),
            (Some(art::GRENADE), grenades),
            (Some(art::TOUCH_MAP), map),
            (harvester, tr("how_to.dawn")),
        ]
        .map(|(icon, text)| (icon, pad::hint(text)))
    }

    /// The on-screen controls are up, so the how-to page names them rather than the pad's buttons.
    fn how_to_by_touch(&self) -> bool {
        self.is_phone() && self.has_touch() && !self.touchpad.hidden
    }

    /// How to play, a row per lesson with its picture, over a button that leaves or, on a first Play, plays.
    fn draw_how_to(&self, c: &mut Canvas) {
        c.label(
            tr("menu.how_to"),
            SCREEN_W / 2.0,
            20.0,
            48.0,
            WHITE,
            Align::Center,
        );
        for (i, (icon, text)) in self.how_to_lines().iter().enumerate() {
            let y = HOW_TO_TOP + i as f32 * HOW_TO_H;
            board::draw(c, [40.0, y, SCREEN_W - 80.0, HOW_TO_H - 12.0], Board::Plain);
            if let Some(icon) = *icon {
                let scale = (HOW_TO_ICON - 16.0) / icon.w().max(icon.h());
                c.art(
                    icon,
                    40.0 + (HOW_TO_ICON - icon.w() * scale) / 2.0 + 8.0,
                    y + (HOW_TO_H - 12.0 - icon.h() * scale) / 2.0,
                    scale,
                    false,
                    WHITE,
                );
            }
            let shown = wrap_size(text, HOW_TO_SIZE, HOW_TO_ROOM, 2);
            let lines = wrapped(text, shown, HOW_TO_ROOM, 2).len() as f32;
            let top = y + (HOW_TO_H - 12.0 - lines * shown * 1.25) / 2.0 + 2.0;
            wrap_label(
                c,
                text,
                40.0 + HOW_TO_ICON + 24.0,
                top,
                HOW_TO_SIZE,
                HOW_TO_ROOM,
                2,
                WHITE,
                Align::Left,
            );
        }
        if !self.how_to_then_play {
            return back_button(c);
        }
        let [x, y, w, h] = BACK;
        board::draw(c, [x, y, w, h], Board::Lit);
        c.label(
            if self.how_to_by_touch() {
                tr("menu.play").to_string()
            } else {
                pad::menu_hint(tr("how_to.play"))
            },
            x + w / 2.0,
            y + h / 2.0 - 22.0,
            40.0,
            HOT,
            Align::Center,
        );
    }

    fn replays_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        let n = self.saved_replays.len();
        let step = input.pressed.contains(Buttons::DOWN) as i32
            - input.pressed.contains(Buttons::UP) as i32;
        if step != 0 && n > 0 {
            self.replay_row = (self.replay_row as i32 + step).rem_euclid(n as i32) as usize;
            self.sounds.push(Sfx::MenuMove);
            return;
        }
        if let Some(i) = input
            .hover
            .and_then(|p| (0..n).find(|&i| inside(p, replay_row(i))))
            .filter(|&i| i != self.replay_row)
        {
            self.replay_row = i;
            self.sounds.push(Sfx::MenuMove);
        }
        let chosen = match tapped {
            Some(p) => (0..n)
                .find(|&i| inside(p, replay_row(i)))
                .or_else(|| inside(p, HISTORY).then_some(self.replay_row)),
            None => input
                .pressed
                .any(Buttons::A | Buttons::START)
                .then_some(self.replay_row),
        };
        if let Some(i) = chosen.filter(|&i| i < n) {
            self.replay_row = i;
            self.watch_replay(i);
        }
    }

    /// The replays this device keeps, newest first, a line each; one from another build says why it won't play.
    fn draw_replays(&self, c: &mut Canvas) {
        c.label(
            tr("replays.title"),
            SCREEN_W / 2.0,
            24.0,
            48.0,
            WHITE,
            Align::Center,
        );
        if self.saved_replays.is_empty() {
            c.label(
                tr("replays.none"),
                SCREEN_W / 2.0,
                280.0,
                36.0,
                DIM,
                Align::Center,
            );
            c.label(
                tr("replays.kept"),
                SCREEN_W / 2.0,
                336.0,
                28.0,
                DIM,
                Align::Center,
            );
        }
        for (i, saved) in self.saved_replays.iter().enumerate() {
            let [x, y, w, h] = replay_row(i);
            let on = i == self.replay_row;
            board::draw(c, [x, y, w, h], Board::on(on));
            let (text, color) = match &saved.line {
                Ok(line) => (line.clone(), if on { HOT } else { WHITE }),
                Err(e) => (
                    format!(
                        "{}: {e}",
                        crate::watch::when(&saved.name).unwrap_or_else(|| saved.name.clone())
                    ),
                    [1.0, 0.55, 0.5, 1.0],
                ),
            };
            fit_label(
                c,
                &text,
                x + 16.0,
                y + h / 2.0 - 15.0,
                30.0,
                w - 32.0,
                color,
                Align::Left,
            );
        }
        back_button(c);
        if !self.saved_replays.is_empty() {
            let [x, y, w, h] = HISTORY;
            board::draw(c, [x, y, w, h], Board::Plain);
            c.label(
                pad::menu_hint(tr("replays.watch")),
                x + w / 2.0,
                y + h / 2.0 - 22.0,
                40.0,
                WHITE,
                Align::Center,
            );
        }
    }

    fn history_pages(&self) -> usize {
        self.save.runs().count().div_ceil(HISTORY_PAGE).max(1)
    }

    /// The last runs, newest first, a page at a time: difficulty, how it ended, how long, the level reached and
    /// damage a second, over the powerups it ended with.
    fn draw_history(&self, c: &mut Canvas) {
        c.label(
            tr("history.title"),
            SCREEN_W / 2.0,
            24.0,
            48.0,
            WHITE,
            Align::Center,
        );
        board::draw(c, [40.0, 88.0, SCREEN_W - 80.0, 560.0], Board::Off);
        let cols: [(f32, &str, Align); 5] = [
            (60.0, tr("history.difficulty"), Align::Left),
            (300.0, tr("history.result"), Align::Left),
            (640.0, tr("history.time"), Align::Right),
            (790.0, tr("history.level"), Align::Right),
            (964.0, tr("history.dps"), Align::Right),
        ];
        for (x, name, align) in cols {
            c.label(name, x, 96.0, 28.0, DIM, align);
        }
        let runs: Vec<_> = self.save.runs().collect();
        if runs.is_empty() {
            c.label(
                tr("history.none"),
                SCREEN_W / 2.0,
                300.0,
                36.0,
                DIM,
                Align::Center,
            );
        }
        let page = self.history_page.min(self.history_pages() - 1);
        for (i, r) in runs
            .iter()
            .skip(page * HISTORY_PAGE)
            .take(HISTORY_PAGE)
            .enumerate()
        {
            let y = 136.0 + i as f32 * 104.0;
            let cells = [
                r.difficulty.name().to_string(),
                (if r.won {
                    tr("history.won")
                } else {
                    tr("history.lost")
                })
                .to_string(),
                format!("{}:{:02}", r.secs / 60, r.secs % 60),
                r.level.to_string(),
                r.dps.to_string(),
            ];
            for (k, ((x, _, align), text)) in cols.into_iter().zip(cells).enumerate() {
                let color = if r.won { HOT } else { WHITE };
                match k {
                    0 => fit_label(c, &text, x, y, 34.0, 230.0, color, align),
                    _ => c.label(text, x, y, 34.0, color, align),
                }
            }
            let kit = r.kit.iter().flatten().map(|&(d, l)| (d as usize, l as u32));
            harvest::powerup_icons(c, 60.0, y + 44.0, 40.0, kit, 1.0);
        }
        back_button(c);
        if self.history_pages() > 1 {
            let [x, y, w, h] = HISTORY;
            board::draw(c, [x, y, w, h], Board::Plain);
            c.label(
                trf("history.page", &[&(page + 1), &self.history_pages()]),
                x + w / 2.0,
                y + h / 2.0 - 18.0,
                32.0,
                WHITE,
                Align::Center,
            );
            c.label(
                tr("history.turn_page"),
                24.0,
                SCREEN_H - 52.0,
                24.0,
                DIM,
                Align::Left,
            );
        }
    }
}

/// Draws `text` within `room` pixels at the player's text size: smaller, down to two thirds of `size`, then cut short,
/// keeping its middle where a label of `size` at `y` would have it. Widths are estimated, since a label isn't measured
/// until it's drawn.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fit_label(
    c: &mut Canvas,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    room: f32,
    color: Color,
    align: Align,
) {
    let (text, fits) = fitted(text, crate::comfort::text(size), room, size * 2.0 / 3.0);
    c.label_face(
        Face::of(size),
        text,
        x,
        y + (size - fits) / 2.0,
        fits,
        color,
        align,
    );
}

/// Draws `text` at the player's text size, cut short with an ellipsis where it would pass `room` pixels.
#[allow(clippy::too_many_arguments)]
pub(crate) fn cut_label(
    c: &mut Canvas,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    room: f32,
    color: Color,
    align: Align,
) {
    let (text, fits) = fitted(text, crate::comfort::text(size), room, size);
    c.label_face(
        Face::of(size),
        text,
        x,
        y - (fits - size) / 2.0,
        fits,
        color,
        align,
    );
}

/// The player's text size for `text` wrapped to `lines` of `room`, or `size` where the larger one would leave a line
/// to shrink or cut.
pub(crate) fn wrap_size(text: &str, size: f32, room: f32, lines: usize) -> f32 {
    let big = crate::comfort::text(size);
    let fits = |l: &String| l.chars().count() as f32 * EM * big <= room;
    if wrapped(text, big, room, lines).iter().all(fits) {
        big
    } else {
        size
    }
}

/// Draws `text` word-wrapped to `room` pixels, in at most `lines` lines of `size` from `y` down, the last one fitted
/// as `fit_label` fits it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wrap_label(
    c: &mut Canvas,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    room: f32,
    lines: usize,
    color: Color,
    align: Align,
) {
    let shown = wrap_size(text, size, room, lines);
    for (i, line) in wrapped(text, shown, room, lines).into_iter().enumerate() {
        let (line, fits) = fitted(&line, shown, room, size * 2.0 / 3.0);
        c.label_face(
            Face::Reading,
            line,
            x,
            y + (shown - fits) / 2.0 + i as f32 * shown * 1.25,
            fits,
            color,
            align,
        );
    }
}

/// A question's or a notice's button, lit when it's the one in focus.
pub(crate) fn button(c: &mut Canvas, [x, y, w, h]: [f32; 4], text: &str, on: bool) {
    board::draw(c, [x, y, w, h], Board::on(on));
    c.menu_hint(
        text,
        x + w / 2.0,
        y + h / 2.0 - 21.0,
        42.0,
        if on { HOT } else { WHITE },
        Align::Center,
    );
}

/// `text` split between words into at most `lines` lines that each fit `room` pixels at `size`; the last takes
/// whatever is left, for `fitted` to shrink or cut.
pub(crate) fn wrapped(text: &str, size: f32, room: f32, lines: usize) -> Vec<String> {
    let max = (room / (size * EM)) as usize;
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let full = out.len() == lines;
        match out.last_mut() {
            Some(line) if full || line.chars().count() + 1 + word.chars().count() <= max => {
                line.push(' ');
                line.push_str(word);
            }
            _ => out.push(word.to_string()),
        }
    }
    out
}

/// A label's width per pixel of size, roughly, for the font's average letter.
pub(crate) const EM: f32 = 0.56;

/// `text` and a size, from `size` down to `least`, that fit `room` pixels, cut short with an ellipsis if even `least`
/// doesn't.
pub(crate) fn fitted(text: &str, size: f32, room: f32, least: f32) -> (String, f32) {
    let n = text.chars().count();
    let fits = size.min(room / (n.max(1) as f32 * EM)).max(least);
    let max = (room / (fits * EM) + 1e-3) as usize;
    let shown = if n <= max {
        text.to_string()
    } else {
        text.chars()
            .take(max.saturating_sub(3))
            .collect::<String>()
            .trim_end()
            .to_string()
            + "..."
    };
    if crate::fit::text_width(&shown, fits) > room {
        // Wide letters take more than the estimate.
        return crate::fit::line(text, fits, room, least);
    }
    (shown, fits)
}

pub(crate) fn back_button(c: &mut Canvas) {
    let [x, y, w, h] = BACK;
    board::draw(c, [x, y, w, h], Board::Plain);
    c.label(
        pad::menu_hint(tr("menu.back")),
        x + w / 2.0,
        y + h / 2.0 - 22.0,
        40.0,
        WHITE,
        Align::Center,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_shrinks_to_fit_then_cuts_short() {
        assert_eq!(
            fitted("Big", 64.0, 440.0, 40.0),
            ("Big".to_string(), 64.0),
            "a short name keeps its size"
        );
        let (text, size) = fitted("Ghoul of the North", 64.0, 440.0, 40.0);
        assert!((40.0..64.0).contains(&size) && text == "Ghoul of the North");
        for n in 20..=40 {
            let name = "x".repeat(n);
            let (text, size) = fitted(&name, 64.0, 944.0, 64.0 * 2.0 / 3.0);
            assert!(size > 64.0 * 2.0 / 3.0 || text == name || text.ends_with("..."));
            if size > 64.0 * 2.0 / 3.0 {
                assert_eq!(text, name, "shrunk to fit, it isn't also cut");
            }
        }
        let (text, size) = fitted(
            "Ghoul of the Northern Fields and Far Beyond",
            64.0,
            440.0,
            40.0,
        );
        assert_eq!(size, 40.0);
        assert!(
            text.ends_with("...") && text.chars().count() as f32 * 0.56 * size <= 440.0,
            "{text}"
        );
    }

    #[test]
    fn a_long_about_wraps_between_words_and_the_rest_goes_on_the_last_line() {
        let about = "Slow and huge; it bites hard, shrugs off knockback and leads the hordes.";
        let lines = wrapped(about, 30.0, 480.0, 3);
        assert_eq!(lines.join(" "), about, "nothing is lost or split mid-word");
        assert!(
            lines.len() > 1
                && lines
                    .iter()
                    .all(|l| l.chars().count() as f32 * EM * 30.0 <= 480.0),
            "{lines:?}"
        );
        assert_eq!(wrapped("", 30.0, 480.0, 3), Vec::<String>::new());
        let squeezed = wrapped(&"word ".repeat(40), 30.0, 480.0, 2);
        assert_eq!(
            squeezed.len(),
            2,
            "the last line takes the rest, for fit_label to cut"
        );
    }
}
