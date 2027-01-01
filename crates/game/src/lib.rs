//! The game, free of any platform. Each frame `App::tick` (crates/app/src/desktop.rs; `frame` in `web.rs`) calls
//! `Game::update`, which dispatches on `State` to the title, gallery, hardware page or a run's `Harvest::update`,
//! and the app renders what `Game::draw` returns.

pub mod alpha;
pub mod art;
pub mod back;
mod blocks;
mod board;
mod comfort;
mod controls;
mod credit;
mod credits;
mod daily;
pub mod data;
pub mod detail;
mod difficulty;
mod draw;
mod dropped;
mod fit;
pub mod fmath;
mod font;
mod gallery;
mod hardware;
mod harvest;
mod icon;
mod input;
mod keys;
#[cfg(test)]
mod language_tests;
mod menu;
pub mod netplay;
#[cfg(test)]
mod netplay_tests;
pub mod netsync;
mod note;
mod online_menu;
mod osd;
pub mod pad;
#[cfg(test)]
mod pad_menu_tests;
pub mod paint;
pub mod photo;
mod publish;
mod rng;
mod room;
mod save;
pub mod scene3d;
mod sets;
mod setup;
mod sfx;
mod shares;
mod stand;
mod strings;
mod style;
mod system;
mod teammate_seat;
pub mod touch;
pub mod tuning;
mod watch;
pub mod worn;

pub use art::Stand;
pub use controls::Controls;
use controls::Scope;
pub use credits::credit_crates;
pub use daily::{Day, Score as DailyScore};
pub use difficulty::{Difficulty, Tier};
pub use draw::{Align, Canvas, Color, Face, Frame, SIGN_SCALE, Shape};
pub use dropped::{Dropped, Fate, Inside};
pub use fit::text_width;
pub use font::drawable;
pub use harvest::achievements;
pub use harvest::map_sky;
pub use harvest::online;
pub use harvest::powerup_id;
pub use harvest::replay;
pub use harvest::showcase::{CropShow, Figure, Showcase};
pub use harvest::{
    ABOUT_MAX, CARD_FLAGS, CARD_MAX_FRAME, CARD_NUMBERS, CardFields, MAX_PLAYER_WALK, MAX_WALK,
    PLAYER_BASE_KEYS, PLAYER_ID_MAX, PlayerFields, PlayerLook, SHOT_EVERY, SHOT_SPEED, SPIT,
    SpawnMix, card_fields, card_frame_most, card_takes, check_tables, default_start, flash_pixel,
    frame_limits, hurt_pixel, kill_sound, kill_sounds, kill_weight, night_minutes, player_fields,
    player_looks, player_powerups, player_sheet, set_card_field, set_player_farm, set_player_start,
    spawn_mix, step_fps, use_player_farm, weapon_slots, weapons,
};
pub use harvest::{
    ADDABLE, Progress, RangeSetup, Run, Unlock, effects_with, powerups_with, sandbox, table_with,
    teammate,
};
pub use harvest::{CAUSES, Cause, Death, death_in};
pub use harvest::{CardCount, Fall, Told, Work, told_powerup};
pub use harvest::{
    CropSway, EveryGround, FARM_DIR, FARM_GROUND_END, FARM_ID_MAX, GROUND_LINES, GroundLine,
    LIGHT_COLORS, Light, MAP_EXTENSION, MAP_MAX, MAP_MIN, MapSource, PROP_BLOCKS_HELP, PROP_MAX_HP,
    PropKind, PropLine, PropTough, TABLES, built_in_table, check_effect_names,
    check_effect_names_beside, check_map, check_map_on_any_farm, check_own_table, check_shot_names,
    check_table, default_prop_depth, farm_file, farm_ids, farm_of_file, map_ground, map_props,
    parse_prop_blocks, parse_props, prop_blocks_text, set_farm, set_map_ground, table_kind,
    unloaded_ground_props, use_farm, use_farm_text, valid_farm_id, valid_map_id, with_ground,
};
pub use harvest::{
    DEFAULT_ARM, DEFAULT_SOUND_DELAY, WeaponLevels, powerup_zones, sound_group, sound_groups,
    unlock_conditions, valid_sound_group, weapon_aims, weapon_behaviours, weapon_lands,
    weapon_levels, weapon_patterns, weapon_sound_names, weapon_stats, weapon_targets,
};
pub use harvest::{DEFAULT_FPS as EFFECT_FPS, PECK_FPS, attack_fps, walk_fps, zombie_step_fps};
pub use harvest::{
    NamedProp, PROP_MAX_FRAME, PROP_MAX_FRAMES, PROP_PREFIX, PropByViews, PropFields,
    load_props_for_checks, named_props, prop_fields, prop_text, set_props, turned_depth,
};
pub use harvest::{SHOT_SPRITES, Shot, shot_named, shot_sprite_names};
pub use harvest::{SPRITE_MAX_FRAME, untagged_detail};
pub use harvest::{SwingShow, outlined, swing_shown};
pub use input::{Buttons, Input, InputTracker, MAX_TOUCHES, RawInput};
pub use keys::key_button;
pub use note::Note;
pub use pad::PadFamily;
pub use publish::{Audience, License, OwnPack, PackWords, PublishAsk, Sending};
pub use save::{
    Consent, FrameCap, Kept, ModsOff, PastRun, Records, Save, TextSize, TouchControls, mods_off_in,
    pack_key,
};
pub use sets::Held;
pub use sfx::{
    BEDS, CUES, DAWN_MUSIC, MAX_SOUND_SECONDS, NIGHT_MUSIC, SOUND_JITTER, SOUND_MIX, SOUND_RATES,
    Sfx, map_music, sound_loops,
};
pub use stand::turned;
pub use strings::{
    Language, Words, changed as changed_strings, languages, same as same_strings,
    set_device_language, whole as whole_strings,
};
pub use style::{Depth, FIGURE_DEPTH, Outline, Style};
pub use system::{Ads, Ask, Battery, Offer, Outputs, System};

use crate::fmath as fm;
use crate::strings::{tr, trf};
use menu::Page;
use rng::Rng;
pub use save::LEVELS;

pub const SCREEN_W: f32 = 1024.0;
pub const SCREEN_H: f32 = 768.0;
/// The most players who share one screen, each on their own pad.
pub const SEATS: usize = 4;

/// Kill ticks closer together than this blur into one buzz.
const TICK_GAP: f32 = 0.15;
const VOLUME_SHOWN: f32 = 1.2;
const MOUSE_TURN: f32 = 0.0025;
/// The most kinds walking the title's horizon besides the filler between them.
const MAX_TITLE_KINDS: usize = 5;
const WHITE: Color = [1.0, 1.0, 1.0, 1.0];
const HOT: Color = [1.0, 0.85, 0.2, 1.0];
const DIM: Color = [1.0, 1.0, 1.0, 0.55];

/// What the app saves after a draw that asked for a screenshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    /// Both screens, as drawn.
    Screens,
    /// Photo mode's top screen alone, with its middle square beside it.
    Photo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Title,
    /// The game: survive the night on a generated farm.
    Harvest,
    /// Debug: the game on the top screen alone, with the map on L1 and grenades aimed on L2.
    Single,
    /// Debug walk around a generated farm with no zombies.
    Farm,
    /// Debug frame-rate benchmark: the same frozen swarm every run, on a farm this many tiles wide and tall.
    Bench([usize; 2]),
    /// The benchmark's horde standing in a field of the corn ground's crop, past the view's reach on every side.
    BenchCorn([usize; 2]),
    /// Debug view of every sprite in the art catalog.
    Gallery,
    /// Debug check of every hardware feature, and where screen brightness is set.
    Hardware,
    /// Debug close-up of one figure, in 3D and flat, for making icons.
    Icon,
    /// The weapon range: one weapon, as `Game::set_range` gives it, against a ring of zombies.
    Range,
    /// Today's daily night, by the clock `Game::set_clock` gives.
    Daily,
}

impl Scene {
    pub fn from_name(name: &str) -> Option<Scene> {
        Some(match name {
            "title" | "menu" => Scene::Title,
            "harvest" | "play" => Scene::Harvest,
            "single" => Scene::Single,
            "farm" => Scene::Farm,
            "bench" => Scene::Bench(harvest::MAP_SIZE),
            "bench-corn" => Scene::BenchCorn(harvest::MAP_SIZE),
            _ if name.starts_with("bench-corn-") => {
                let (w, h) = name["bench-corn-".len()..].split_once('x')?;
                Scene::BenchCorn([w.parse().ok()?, h.parse().ok()?])
            }
            _ if name.starts_with("bench-") => {
                let (w, h) = name["bench-".len()..].split_once('x')?;
                Scene::Bench([w.parse().ok()?, h.parse().ok()?])
            }
            "art" => Scene::Gallery,
            "hardware" => Scene::Hardware,
            "icon" => Scene::Icon,
            "range" => Scene::Range,
            "daily" => Scene::Daily,
            _ => return None,
        })
    }
}

enum State {
    Title,
    Harvest(Box<harvest::Harvest>),
    Gallery(gallery::Gallery),
    Hardware(hardware::Hardware),
    Icon(Box<icon::Icon>),
    /// A saved replay played back, from the Replays page.
    Watch(Box<watch::Watching>),
}

pub struct Game {
    state: State,
    rng: Rng,
    paused: bool,
    input: Input,
    system: System,
    rumble: f32,
    /// Each seat's motor pulses as (start, end) on `clock`.
    pulses: [Vec<(f32, f32)>; SEATS],
    clock: f32,
    last_tick: [f32; SEATS],
    sounds: Vec<Sfx>,
    save: Save,
    volume_shown: f32,
    leds: [bool; 2],
    /// Every powerup on offer, whatever the save says, for trying them out.
    unlock_all: bool,
    /// Powerups every run starts with, as `Harvest::with_kit` reads them.
    kit: String,
    /// Seconds into the night every run starts at, for trying out late-night play.
    start_t: f32,
    /// A bench scene just opened and hasn't reported its flow-field timing yet.
    bench_due: bool,
    /// A thrown grenade is never spent, for trying out aiming.
    endless: bool,
    /// Scripted players every run starts with beside the local one.
    bots: usize,
    /// What the range scene tries.
    range: RangeSetup,
    /// The `single` scene is open, which plays on one screen whatever Settings says.
    single_scene: bool,
    /// A phone's window, in pixels: one canvas, on-screen controls, runs on one screen.
    phone: Option<[f32; 2]>,
    /// The platform sets the screens' backlights, so Settings offers their brightness.
    backlights: bool,
    /// The platform holds its frame rate to `Save::frame_cap`, so Settings offers it.
    frame_caps: bool,
    /// The platform can switch its window to the whole screen, so Settings offers it.
    windowed: bool,
    /// The phone's screen takes touches, so Settings offers the on-screen controls and touch grenades.
    touch_ui: bool,
    /// The main menu offers Quit, where the platform can close the game.
    can_quit: bool,
    quit_asked: bool,
    touchpad: touch::Touchpad,
    /// Seconds left to confirm wiping the records and found powerups.
    reset_armed: f32,
    /// Seconds left of the title's word that progress was erased.
    reset_shown: f32,
    page: Page,
    /// The highlighted row on the title's main page and on the settings page.
    row: usize,
    /// The History page on show.
    history_page: usize,
    credits_page: usize,
    setting: usize,
    /// The highlighted kind on the Enemies page.
    enemy: usize,
    mod_row: usize,
    /// The first row the Settings, Enemies and Mod packs lists show.
    setting_top: usize,
    enemy_top: usize,
    mod_top: usize,
    /// The mod packs found as the game started, on or off.
    packs: Vec<data::FoundPack>,
    /// Settings is open over a paused run, rather than from the title.
    settings_in_run: bool,
    /// R2 asked for a screenshot, which the app takes after the next draw.
    shot: bool,
    /// Seconds left of the white flash that says a screenshot was taken.
    shot_flash: f32,
    /// The platform saves screenshots, so photo mode can take one.
    captures: bool,
    /// A web page can open beside the game.
    opens_links: bool,
    /// A button or stick has been used since launch, so Off can't strand a touch-only player.
    pad_seen: bool,
    /// The game folder's name, empty until one is chosen; None where the platform has no folder to choose.
    folder: Option<String>,
    /// Settings asked the platform to choose the game folder.
    folder_asked: bool,
    /// The loaded save hasn't seen the how-to page, so the first Play opens it.
    how_to_due: bool,
    /// The how-to page on show was opened by Play, so leaving it starts the run.
    how_to_then_play: bool,
    /// The Controls page, open over Settings.
    rebind: Option<menu::Rebind>,
    /// Each seat's pad buttons pressed this frame before the controls table turned them into game buttons.
    raw_pressed: [Buttons; SEATS],
    /// The platform has a keyboard, so the Controls page shows each job's key.
    keyboard: bool,
    /// The platform has a mouse, so Settings offers its speed.
    mouse: bool,
    /// Where the mouse last pointed, and wheel steps not yet spent.
    hover_at: Option<[f32; 2]>,
    wheel: f32,
    /// Players sharing the screen, as the platform seated them at the title.
    players: usize,
    /// The fewest views a run shows, for trying split-screen with scripted players in the views past the seated ones.
    split: usize,
    /// Where each view sits in the window while a run is split, as x, y, width and height, player 1's first.
    view_rects: Vec<[f32; 4]>,
    /// What players 2 onward press this frame, by seat, in game buttons.
    others: Vec<Input>,
    /// The labels on the pads of players 2 onward, by seat; player 1's are `pad::active`.
    seat_pads: [Option<PadFamily>; SEATS],
    /// What each seat's EAST and SOUTH send until they lift, settled as they went down.
    marked: [[Buttons; 2]; SEATS],
    net: Option<Box<netplay::Net>>,
    online: online_menu::Online,
    /// Every night is recorded, each replay headed by these lines; none records nothing.
    replay_info: Option<Vec<(String, String)>>,
    replays: Vec<Vec<u8>>,
    /// The replays the platform kept, newest first, for the Replays page.
    saved_replays: Vec<watch::Saved>,
    replay_row: usize,
    /// The Replays page opened and wants the platform's replays.
    replays_asked: bool,
    /// The highlighted row on Play's page.
    setup_row: usize,
    /// The card each seat past player 1 picked on Play's page; none dresses them as `with_players` does.
    seat_looks: [Option<save::LookId>; SEATS],
    /// The locked card each seat is looking at on Play's page, which it can't play.
    looked_at: [Option<save::LookId>; SEATS],
    /// What the game wants of the platform's store or console hooks, until the app takes it.
    asks: Vec<Ask>,
    /// The platform has somewhere to send play stats, so the game asks the player whether to share them.
    metrics_offered: bool,
    items_offered: bool,
    edits_packs: bool,
    items_changed: bool,
    restarts: bool,
    /// The account to copy progress to and the separate save it would come from, until the player answers.
    separate: Option<(String, Save)>,
    separate_answer: Option<bool>,
    /// A synced copy that was reset, until the player says whether to reset here too.
    reset_elsewhere: Option<Save>,
    /// The save syncs with other devices, so a reset reaches them.
    syncs: bool,
    /// Play stats are on until the player turns them off: the first launch shows a notice rather than a question.
    metrics_on_by_default: bool,
    /// The platform's ads; none where it has none, and then nothing about them shows.
    ads: Option<Ads>,
    /// The ad on show; the game stands still until `offer_done`.
    offer: Option<Offer>,
    /// An ad is due once the player leaves the run that just ended.
    break_due: bool,
    /// The play stats notice's checkbox and focus.
    notice: menu::Notice,
    /// The platform's overlay covers the game.
    overlay: bool,
    /// Files dropped on the window.
    drops: dropped::Drops,
    /// Publishing a pack of the player's own.
    publish: publish::Publish,
    publishes: bool,
    writing: note::Writing,
    /// The UTC day by the platform's clock; none until a shell sets it.
    today: Option<Day>,
    /// The day's board by its date, as the platform last fetched it.
    daily_board: Option<(String, Vec<(String, DailyScore)>)>,
    /// Start went in for the overlay and the run has yet to show its pause, which an online client waits on the host for.
    overlay_paused: bool,
}

/// Where the title's menu sits on the top screen when one screen shows both, and its scale.
const TITLE_MENU: ([f32; 2], f32) = ([(SCREEN_W - SCREEN_W * 0.75) / 2.0, 170.0], 0.75);

/// A touch on the top screen as one on the title's menu placed over it, if it lands there.
fn title_menu_touch([x, y]: [f32; 2]) -> Option<[f32; 2]> {
    let ([ax, ay], k) = TITLE_MENU;
    let p = [(x - ax) / k, (y - ay) / k];
    ((0.0..SCREEN_W).contains(&p[0]) && (0.0..SCREEN_H).contains(&p[1])).then_some(p)
}

impl Game {
    pub fn new(seed: u64) -> Self {
        data::drop_shared();
        comfort::set(comfort::Comfort::default());
        strings::speak(None);
        Self {
            state: State::Title,
            rng: Rng::new(seed),
            paused: false,
            input: Input::default(),
            system: System::default(),
            rumble: 0.0,
            pulses: Default::default(),
            clock: 0.0,
            last_tick: [f32::MIN; SEATS],
            sounds: Vec::new(),
            save: Save::default(),
            volume_shown: 0.0,
            leds: [false; 2],
            unlock_all: false,
            kit: String::new(),
            start_t: 0.0,
            bench_due: false,
            endless: false,
            bots: 0,
            range: RangeSetup::default(),
            single_scene: false,
            phone: None,
            backlights: true,
            frame_caps: false,
            windowed: false,
            touch_ui: true,
            can_quit: false,
            quit_asked: false,
            drops: Default::default(),
            touchpad: touch::Touchpad::default(),
            reset_armed: 0.0,
            reset_shown: 0.0,
            page: Page::Main,
            row: 0,
            history_page: 0,
            credits_page: 0,
            setting: 0,
            enemy: 0,
            mod_row: 0,
            setting_top: 0,
            enemy_top: 0,
            mod_top: 0,
            packs: data::load_report().packs.clone(),
            settings_in_run: false,
            shot: false,
            shot_flash: 0.0,
            captures: false,
            opens_links: false,
            pad_seen: false,
            folder: None,
            folder_asked: false,
            how_to_due: false,
            how_to_then_play: false,
            rebind: None,
            raw_pressed: [Buttons::NONE; SEATS],
            keyboard: false,
            mouse: false,
            hover_at: None,
            wheel: 0.0,
            players: 1,
            split: 1,
            view_rects: Vec::new(),
            others: Vec::new(),
            seat_pads: [None; SEATS],
            marked: [[Buttons::NONE; 2]; SEATS],
            net: None,
            online: online_menu::Online::default(),
            replay_info: None,
            replays: Vec::new(),
            saved_replays: Vec::new(),
            replay_row: 0,
            replays_asked: false,
            setup_row: 0,
            seat_looks: [None; SEATS],
            looked_at: [None; SEATS],
            asks: Vec::new(),
            metrics_offered: false,
            publish: Default::default(),
            publishes: false,
            writing: Default::default(),
            items_offered: false,
            edits_packs: false,
            items_changed: false,
            restarts: false,
            separate: None,
            separate_answer: None,
            reset_elsewhere: None,
            syncs: false,
            metrics_on_by_default: false,
            ads: None,
            offer: None,
            break_due: false,
            notice: menu::Notice::default(),
            overlay: false,
            overlay_paused: false,
            today: None,
            daily_board: None,
        }
    }

    /// The platform has a sink for play stats: the title asks once whether to share them, and Settings offers it.
    pub fn set_metrics_offered(&mut self, on: bool) {
        self.metrics_offered = on;
    }

    /// The store has a page of packs players made, which the Mod packs page opens.
    pub fn set_items_offered(&mut self, on: bool) {
        self.items_offered = on;
    }

    /// The mod editor came with this build, so the Mod packs page opens it.
    pub fn set_edits_packs(&mut self, on: bool) {
        self.edits_packs = on;
    }

    /// The packs in the mods folder or from the store aren't the ones this start loaded.
    pub fn set_items_changed(&mut self, on: bool) {
        self.items_changed = on;
    }

    /// The platform starts the game again when `restart_asked`, so the Mod packs page offers it.
    pub fn set_restarts(&mut self, on: bool) {
        self.restarts = on;
    }

    /// Play stats are on until the player turns them off, as in the free builds: the first launch shows a notice that
    /// they are on and where Settings turns them off, and its OK starts them, in place of the question.
    pub fn set_metrics_on_by_default(&mut self, on: bool) {
        self.metrics_on_by_default = on;
    }

    /// The platform's ads as they stand, each frame; none where it has none.
    pub fn set_ads(&mut self, ads: Option<Ads>) {
        self.ads = ads;
    }

    /// The ad `Ask::Offer` asked for has closed; `earned` when it was watched to its end.
    pub fn offer_done(&mut self, earned: bool) {
        if let (Some(offer), true) = (self.offer.take(), earned)
            && let State::Harvest(h) = &mut self.state
        {
            h.grant(offer, &mut self.sounds);
        }
    }

    /// Asks the platform for `offer`'s ad and stands still until it has closed.
    fn show(&mut self, offer: Offer) {
        self.offer = Some(offer);
        self.asks.push(Ask::Offer(offer));
    }

    /// Counts a run that ended toward the next ad between runs.
    fn count_run(&mut self) {
        if self.ads.is_none_or(|a| a.removed) {
            return;
        }
        self.save.ad_runs = self.save.ad_runs.saturating_add(1);
        let t = tuning::tuning();
        let (after, every) = (t.offer_after as u32, t.offer_every as u32);
        let past = self.save.ad_runs.saturating_sub(after);
        self.break_due |= past > 0 && every > 0 && past.is_multiple_of(every);
    }

    /// The player left the run that ended, so an ad that is due shows if there is one.
    fn left_run(&mut self) {
        if self.break_due && self.ads.is_some_and(|a| a.between && !a.removed) {
            self.break_due = false;
            self.show(Offer::Break);
        }
    }

    /// The platform's overlay is open: while it is, a run in play gets Start, so it pauses and stays paused after.
    pub fn set_overlay(&mut self, open: bool) {
        self.overlay = open;
    }

    /// A run is in play with no menu, photo mode or settings over it, so Start pauses it.
    fn run_in_play(&self) -> bool {
        matches!(&self.state, State::Harvest(h) if !self.over_run() && h.escape() == Buttons::START)
    }

    /// Settings or a note is open; during a run it lies over the pause menu.
    fn over_run(&self) -> bool {
        matches!(self.page, Page::Settings | Page::Note)
    }

    fn draw_over_run(&self, c: &mut Canvas) {
        if self.page == Page::Note {
            self.draw_note(c);
        } else {
            self.draw_settings(c);
        }
    }

    /// The input of whoever has `h`'s menu open.
    fn menu_input<'a>(&'a self, h: &harvest::Harvest, first: &'a Input) -> &'a Input {
        h.menu_player()
            .checked_sub(1)
            .filter(|_| h.views() > 1)
            .and_then(|o| self.others.get(o))
            .unwrap_or(first)
    }

    /// Drains what the game asked of the platform's hooks; the app hands each to its backend.
    pub fn take_asks(&mut self) -> Vec<Ask> {
        std::mem::take(&mut self.asks)
    }

    /// Asks for every achievement the records have earned, over every difficulty, whether or not it was before.
    fn ask_achievements(&mut self) {
        let all = self.progress_over_all();
        self.asks
            .extend(achievements::reached(&all).map(Ask::Unlock));
    }

    /// Every difficulty's records together, which open achievements and player cards.
    pub(crate) fn progress_over_all(&self) -> harvest::Progress {
        let start = harvest::Progress {
            everything: self.unlock_all,
            ..harvest::Progress::default()
        };
        self.save
            .records
            .iter()
            .filter(|(id, _)| !id.as_str().is_empty())
            .fold(start, |p, (_, r)| harvest::Progress {
                kills: p.kills.saturating_add(r.kills),
                best: p.best.max(r.best),
                best_level: p.best_level.max(r.best_level),
                nights: p.nights.saturating_add(r.nights),
                dawns: p.dawns.saturating_add(r.dawns),
                breakers: p.breakers.saturating_add(r.breakers),
                breaker_dawns: p.breaker_dawns.saturating_add(r.breaker_dawns),
                ..p
            })
    }

    /// The end screen's line for the player's own cards that opened since `before`.
    fn opened_since(&self, before: &harvest::Progress) -> Option<String> {
        let now = self.progress_over_all();
        let names: Vec<&str> = harvest::own_player_looks()
            .iter()
            .filter(|l| !l.unlock.met(before) && l.unlock.met(&now))
            .map(|l| l.name.show())
            .collect();
        (!names.is_empty()).then(|| trf("over.opened", &[&names.join(", ")]))
    }

    /// What R2 or photo mode asked to capture, if anything; the app saves the frame it just drew.
    pub fn take_screenshot(&mut self) -> Option<Capture> {
        if !std::mem::take(&mut self.shot) {
            return None;
        }
        self.shot_flash = SHOT_FLASH;
        Some(if self.picturing() {
            Capture::Photo
        } else {
            Capture::Screens
        })
    }

    /// The platform saves what `take_screenshot` asks for, so photo mode offers to take photos.
    pub fn set_captures(&mut self, on: bool) {
        self.captures = on;
    }

    /// The platform lets the player choose a game folder, this one so far, or "" for none yet: Settings shows it.
    pub fn set_folder(&mut self, name: &str) {
        self.folder = Some(name.to_owned());
    }

    /// Settings' Game folder was pressed since the last call: the platform shows its folder picker.
    pub fn take_folder_request(&mut self) -> bool {
        std::mem::take(&mut self.folder_asked)
    }

    fn in_photo(&self) -> bool {
        match &self.state {
            State::Harvest(h) => h.in_photo(),
            State::Watch(w) => w.in_photo(),
            _ => false,
        }
    }

    /// Photo mode or the dawn screen's photos are on show, where a capture is the picture alone.
    fn picturing(&self) -> bool {
        self.in_photo() || matches!(&self.state, State::Harvest(h) if h.in_reel())
    }

    /// This frame is a photo mode capture, drawn with no guides or overlays.
    fn clean(&self) -> bool {
        self.shot && self.captures && self.picturing()
    }

    pub fn load(&mut self, save: Save) {
        self.how_to_due = !save.how_to_seen;
        pad::set_controls(save.controls);
        comfort::set(comfort::Comfort::of(&save));
        strings::speak(save.language);
        self.save = save;
        self.ask_achievements();
    }

    pub fn save(&self) -> &Save {
        &self.save
    }

    /// Gives the save `id` for its share of the totals, unless it has one.
    pub fn set_device(&mut self, id: impl FnOnce() -> String) {
        if self.save.device.is_none() {
            self.save.device = Some(id()).filter(|id| shares::valid_device(id));
        }
    }

    /// Folds another copy of the save, such as the cloud's, into this one's progress; this device's settings stay.
    pub fn merge_save(&mut self, other: &Save) {
        self.save = self.save.with_progress_of(other);
        self.how_to_due &= !self.save.how_to_seen;
        self.ask_achievements();
    }

    /// Folds a synced copy in, unless it was reset and this device still has progress: then the title asks first, and
    /// this is false until the player answers.
    pub fn sync_save(&mut self, other: &Save) -> bool {
        self.syncs = true;
        if self.save.would_be_reset_by(other) {
            self.reset_elsewhere = Some(other.clone());
            return false;
        }
        self.merge_save(other);
        true
    }

    /// The title still has to ask about a reset on another device, so nothing may be sent to the others yet.
    pub fn reset_unanswered(&self) -> bool {
        self.reset_elsewhere.is_some()
    }

    /// Has the title ask once whether to copy the progress of `other`, a save kept apart while no account was known,
    /// into this one, the save of `account`. False, and nothing is asked, when there is nothing in it to gain.
    pub fn offer_progress(&mut self, account: &str, other: &Save) -> bool {
        if self.save.with_separate(other).progress() == self.save.progress() {
            return false;
        }
        let shown = |c| if font::drawable(c) { c } else { '?' };
        self.separate = Some((account.chars().map(shown).collect(), other.clone()));
        true
    }

    /// The player's answer to `offer_progress`, once: true when the progress was copied.
    pub fn take_progress_answer(&mut self) -> Option<bool> {
        self.separate_answer.take()
    }

    pub fn unlock_everything(&mut self) {
        self.unlock_all = true;
    }

    /// Starts every run carrying these powerups: `id` or `id:level`, comma separated.
    pub fn start_with(&mut self, kit: &str) {
        self.kit = kit.to_string();
    }

    /// Starts every run `secs` seconds into the night.
    pub fn start_clock(&mut self, secs: f32) {
        self.start_t = secs.max(0.0);
    }

    pub fn endless_grenades(&mut self, on: bool) {
        self.endless = on;
    }

    /// Starts every run with `n` scripted players beside the local one.
    pub fn add_bots(&mut self, n: usize) {
        self.bots = n;
    }

    /// What the range scene tries: the platform installs a setup's section into the data before the game reads it.
    pub fn set_range(&mut self, setup: RangeSetup) {
        self.range = setup;
    }

    fn progress(&self) -> harvest::Progress {
        self.progress_at(self.save.difficulty)
    }

    /// What `d`'s nights have unlocked.
    fn progress_at(&self, d: Difficulty) -> harvest::Progress {
        let s = self.save.records(d);
        harvest::Progress {
            kills: s.kills,
            best: s.best,
            best_level: s.best_level,
            nights: s.nights,
            dawns: s.dawns,
            breakers: s.breakers,
            breaker_dawns: s.breaker_dawns,
            found: s.found,
            everything: self.unlock_all,
            hidden: harvest::hidden_powerups(&self.seat_card(0)),
        }
    }

    /// One line describing the current scene, for logs.
    pub fn summary(&self) -> String {
        match &self.state {
            State::Title => "title".into(),
            State::Harvest(h) => match self.net_traffic() {
                Some(t) if t.secs > 0.0 => format!(
                    "{} net down={:.0}B/s up={:.0}B/s",
                    h.summary(),
                    t.down as f32 / t.secs,
                    t.up as f32 / t.secs
                ),
                _ => h.summary(),
            },
            State::Gallery(_) => "art".into(),
            State::Hardware(_) => "hardware".into(),
            State::Icon(_) => "icon".into(),
            State::Watch(_) => "replay".into(),
        }
    }

    pub fn set_system(&mut self, system: System) {
        self.system = system;
    }

    /// The labels on the pad or keyboard that last sent input, which every hint that names a button uses.
    pub fn set_pad_family(&mut self, family: PadFamily) {
        pad::set_active(family);
        self.keyboard |= family == PadFamily::Keyboard;
    }

    /// The labels on the pad of the player in `seat`, from 0, which hints in their own view use.
    pub fn set_seat_family(&mut self, seat: usize, family: PadFamily) {
        match seat {
            0 => self.set_pad_family(family),
            _ => {
                if let Some(f) = self.seat_pads.get_mut(seat) {
                    *f = Some(family);
                }
            }
        }
    }

    /// A mouse button was pressed: hints name the keyboard's keys, and the mouse for throwing.
    pub fn mouse_used(&mut self) {
        pad::set_mouse(true);
        self.set_pad_family(PadFamily::Keyboard);
    }

    /// The platform maps a pad's face buttons by the names printed on them, not by position, so hints name them so.
    pub fn set_buttons_by_name(&mut self, on: bool) {
        pad::set_by_name(on);
    }

    /// The platform's own labels for the pad buttons the shell reads as each game button, before the Controls page's
    /// remap. Hints use them over the pad family's, never over the keyboard's; a button left out keeps its own.
    pub fn set_button_labels<'a>(&mut self, labels: impl IntoIterator<Item = (Buttons, &'a str)>) {
        pad::set_platform_labels(labels);
    }

    /// The platform has a keyboard, before any key is pressed.
    pub fn set_keyboard(&mut self, on: bool) {
        self.keyboard = on;
    }

    /// The pad button a keyboard's Esc stands for, so it pauses a run or backs out of a menu and never quits.
    pub fn escape(&self) -> Buttons {
        self.save.controls.physical(match &self.state {
            State::Harvest(h) if !self.over_run() => h.escape(),
            _ => Buttons::B,
        })
    }

    /// A bench scene's flow-field timing, once, the first time it's asked for after the scene opens; `time` runs
    /// the work it's given and returns the seconds it took.
    pub fn bench_report(&mut self, time: impl FnOnce(&mut dyn FnMut()) -> f64) -> Option<String> {
        match &self.state {
            State::Harvest(h) if std::mem::take(&mut self.bench_due) => Some(h.bench_report(time)),
            _ => None,
        }
    }

    /// What the debug pipe's `state` prints, in a harvest.
    pub fn debug_state(&self) -> Option<String> {
        match &self.state {
            State::Harvest(h) => Some(h.debug_state()),
            _ => None,
        }
    }

    pub fn open(&mut self, scene: Scene) {
        self.keep_replays();
        self.bench_due = matches!(scene, Scene::Bench(_) | Scene::BenchCorn(_));
        let seed = self.rng.next_u32() as u64 + 1;
        self.single_scene = scene == Scene::Single;
        harvest::use_farm(None);
        self.state = match scene {
            Scene::Title => {
                self.page = Page::Main;
                State::Title
            }
            Scene::Harvest | Scene::Single => {
                self.sounds.push(Sfx::Start);
                let player = self.seat_card(0);
                let alone = self
                    .ads
                    .filter(|_| self.players.max(self.split) == 1 && self.bots == 0);
                let setup = replay::Setup {
                    map: self.save.map.as_str().to_string(),
                    difficulty: self.save.difficulty,
                    progress: self.progress(),
                    enemies_off: self.save.enemies_off,
                    look: player.clone(),
                    seats: self.seat_cards(self.players).split_off(1),
                    farm: Some(player),
                    kit: self.kit.clone(),
                    start_t: self.start_t,
                    one_screen: self.one_screen(),
                    endless: self.endless,
                    players: self.players,
                    bots: self.bots,
                    views: self.players.max(self.split),
                    uses: alone
                        .filter(|a| !a.removed)
                        .map(|_| tuning::tuning().offer_start as u32),
                    raises: alone.map_or(0, |_| tuning::tuning().offer_raises as u32),
                    ..replay::Setup::night(seed)
                };
                let mut h = setup.build();
                if let Some(info) = &self.replay_info {
                    h.record(info.clone());
                }
                State::Harvest(Box::new(h))
            }
            Scene::Daily => match self.today {
                Some(today) => {
                    self.sounds.push(Sfx::Start);
                    let mut h = daily::setup(today, self.one_screen()).build();
                    if let Some(info) = &self.replay_info {
                        h.record(info.clone());
                    }
                    State::Harvest(Box::new(h))
                }
                None => {
                    self.page = Page::Daily;
                    State::Title
                }
            },
            Scene::Farm => State::Harvest(Box::new(harvest::Harvest::calm(seed))),
            Scene::Bench(size) => State::Harvest(Box::new(harvest::Harvest::bench(size))),
            Scene::BenchCorn(size) => State::Harvest(Box::new(harvest::Harvest::bench_corn(size))),
            Scene::Range => State::Harvest(Box::new(
                harvest::Harvest::range(seed, &self.range).single_screen(self.one_screen()),
            )),
            Scene::Gallery => State::Gallery(gallery::Gallery::default()),
            Scene::Hardware => State::Hardware(hardware::Hardware::default()),
            Scene::Icon => State::Icon(Box::default()),
        };
    }

    /// Runs play on the top screen alone.
    fn one_screen(&self) -> bool {
        self.single_scene || self.save.one_screen || self.phone.is_some()
    }

    /// Plays as on a phone in a window `size` pixels across and down, whose touches come in its pixels.
    pub fn set_phone(&mut self, size: Option<[f32; 2]>) {
        self.phone = size;
    }

    pub fn set_backlights(&mut self, on: bool) {
        self.backlights = on;
    }

    pub fn set_frame_caps(&mut self, on: bool) {
        self.frame_caps = on;
    }

    /// Offers Fullscreen in Settings; the platform follows `fullscreen`.
    pub fn set_windowed(&mut self, on: bool) {
        self.windowed = on;
    }

    pub fn fullscreen(&self) -> bool {
        self.save.fullscreen
    }

    /// Keeps the setting true to a window the player switched by its own buttons.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.save.fullscreen = on;
    }

    pub fn frame_cap(&self) -> FrameCap {
        self.save.frame_cap
    }

    /// Offers Quit in the main menu; the platform closes the game once `quit_asked` says so.
    pub fn set_quit(&mut self, on: bool) {
        self.can_quit = on;
    }

    pub fn quit_asked(&self) -> bool {
        self.quit_asked
    }

    /// How many players the platform has seated; the title names those who joined.
    pub fn set_players(&mut self, n: usize) {
        self.players = n.max(1);
    }

    /// Every run shows at least `n` views, the ones past the seated players driven by `LAST_HARVEST_BOTS`'s players.
    pub fn set_split(&mut self, n: usize) {
        self.split = n.max(1);
    }

    /// How many views the run on show has, one per local player; 1 outside a run.
    pub fn views(&self) -> usize {
        match &self.state {
            State::Harvest(h) => h.views(),
            _ => 1,
        }
    }

    /// Where each view the window splits into sits, in window pixels and player 1's first, so each lays its HUD out to
    /// fit and the pointer lands where player 1's view is drawn.
    pub fn set_view_rects(&mut self, rects: Vec<[f32; 4]>) {
        self.view_rects = rects;
    }

    /// The view whose player works the pause menu, its Settings and photo mode: 0 outside a co-op run.
    pub fn menu_view(&self) -> usize {
        match &self.state {
            State::Harvest(h) if h.views() > 1 => h.menu_player(),
            _ => 0,
        }
    }

    /// Runs a step with each seated player's input, player 1's first.
    pub fn update_all(&mut self, inputs: &[Input], dt: f32) {
        let Some((first, others)) = inputs.split_first() else {
            return;
        };
        self.others = others
            .iter()
            .take(SEATS - 1)
            .enumerate()
            .map(|(i, input)| self.game_buttons(i + 1, input))
            .collect();
        self.update(first, dt);
    }

    fn scope(&self) -> Scope {
        match &self.state {
            State::Title | State::Watch(_) => Scope::Menu,
            State::Harvest(_) if self.over_run() => Scope::Menu,
            State::Harvest(h) => h.scope(),
            State::Gallery(_) | State::Hardware(_) | State::Icon(_) => Scope::Run,
        }
    }

    /// `seat`'s input in game buttons, through the Controls page's table. A press that opens or closes a menu keeps
    /// its job until it lifts.
    fn game_buttons(&mut self, seat: usize, input: &Input) -> Input {
        let scope = self.scope();
        let controls = if matches!(self.state, State::Hardware(_)) {
            Controls::default()
        } else {
            self.save.controls
        };
        let mut out = Input {
            held: controls.apply(input.held),
            pressed: controls.apply(input.pressed),
            ..*input
        };
        self.raw_pressed[seat] = input.pressed;
        let marks = [(Buttons::EAST, Buttons::A), (Buttons::SOUTH, Buttons::B)];
        for ((mark, pad), sends) in marks.into_iter().zip(&mut self.marked[seat]) {
            let (held, pressed) = (input.held.contains(mark), input.pressed.contains(mark));
            if pressed || !held {
                *sends = controls.sends(pad, scope);
            }
            self.raw_pressed[seat].set(pad, input.pressed.any(mark | pad));
            out.held.set(mark, false);
            out.pressed.set(mark, false);
            out.held.set(*sends, out.held.contains(*sends) || held);
            out.pressed
                .set(*sends, out.pressed.contains(*sends) || pressed);
        }
        out
    }

    pub fn record_replays(&mut self, info: Vec<(String, String)>) {
        self.replay_info = Some(info);
    }

    pub fn take_replays(&mut self) -> Vec<Vec<u8>> {
        if let State::Harvest(h) = &mut self.state {
            self.replays.extend(h.take_replays());
        }
        std::mem::take(&mut self.replays)
    }

    /// Ends the recording of the night in play where it stands, then takes every replay.
    pub fn end_replays(&mut self) -> Vec<Vec<u8>> {
        self.keep_replays();
        self.take_replays()
    }

    /// True once each time the Replays page opens: the platform then hands over its replays with `set_saved_replays`.
    pub fn take_replays_request(&mut self) -> bool {
        std::mem::take(&mut self.replays_asked)
    }

    /// The replays the platform keeps, newest first, as file names and bytes after any gzip.
    pub fn set_saved_replays(&mut self, saved: Vec<(String, Vec<u8>)>) {
        self.saved_replays = saved
            .into_iter()
            .map(|(name, raw)| watch::Saved::new(name, raw))
            .collect();
        self.replay_row = self
            .replay_row
            .min(self.saved_replays.len().saturating_sub(1));
    }

    /// Plays saved replay `i` on the run's screens; one that won't read stays on the list with why.
    pub(crate) fn watch_replay(&mut self, i: usize) {
        let Some(opened) = self.saved_replays.get(i).map(watch::Saved::open) else {
            return;
        };
        match opened {
            Ok((r, warn)) => {
                self.keep_replays();
                harvest::use_farm(None);
                self.sounds.push(Sfx::Start);
                self.state = State::Watch(Box::new(watch::Watching::new(r, warn)));
            }
            Err(e) => {
                self.saved_replays[i].line = Err(e);
                self.sounds.push(Sfx::Miss);
            }
        }
    }

    /// Where a replay's controls go: along the foot of the top screen when it's the only one, else atop the bottom.
    fn watch_strip_top(&self) -> Option<f32> {
        self.phone.is_some().then_some(SCREEN_H - watch::STRIP_H)
    }

    pub(crate) fn keep_replays(&mut self) {
        if let State::Harvest(h) = &mut self.state {
            self.replays.extend(h.stop_recording());
        }
    }

    /// The title's main page or Play's page is open, where a pad joins or leaves.
    pub fn at_title(&self) -> bool {
        matches!(self.state, State::Title) && matches!(self.page, Page::Main | Page::Setup)
    }

    /// A run is on, a night or a debug scene that plays like one.
    pub fn in_run(&self) -> bool {
        matches!(self.state, State::Harvest(_))
    }

    /// The title's main page in one window: the top screen with the menu over it, smaller.
    pub(crate) fn title_on_one(&self) -> bool {
        self.phone.is_some() && matches!(self.state, State::Title) && self.page == Page::Main
    }

    /// Plays as on a phone without touch: no on-screen controls, grenades aimed with L2, whatever Settings says.
    pub fn set_touch(&mut self, on: bool) {
        self.touch_ui = on;
    }

    pub(crate) fn touch_screen(&self) -> bool {
        self.touch_ui
    }

    /// The on-screen controls are laid out, as the screen takes touches and Settings leaves them on.
    pub(crate) fn has_touch(&self) -> bool {
        self.touch_ui && self.save.touch.shown()
    }

    pub(crate) fn has_backlights(&self) -> bool {
        self.backlights
    }

    pub(crate) fn has_frame_caps(&self) -> bool {
        self.frame_caps
    }

    pub(crate) fn is_phone(&self) -> bool {
        self.phone.is_some()
    }

    fn phone_layout(&self, size: [f32; 2]) -> touch::Layout {
        if matches!(self.state, State::Watch(_)) {
            let photo = self.in_photo() && self.has_touch();
            return self.fill(touch::layout(size, true, photo, photo));
        }
        let title = self.title_on_one();
        let layout = touch::layout(
            size,
            matches!(self.state, State::Harvest(_)) || title,
            self.has_touch() && !title,
            self.in_photo(),
        );
        let asks =
            |h: &harvest::Harvest| h.choosing() || h.menu_open() || h.raise_asked() || h.over();
        self.fill(layout.quiet(matches!(&self.state, State::Harvest(h) if asks(h))))
    }

    fn fill(&self, layout: touch::Layout) -> touch::Layout {
        if self.touchpad.hidden && self.has_touch() {
            layout.filled()
        } else {
            layout
        }
    }

    /// The input with the on-screen controls' buttons, stick and screen touch in place of raw fingers.
    fn through_touchpad(&mut self, input: &Input, size: [f32; 2]) -> Input {
        self.pad_seen |= input.held != Buttons::NONE
            || input.pressed != Buttons::NONE
            || input.stick != [0.0; 2]
            || input.look != 0.0;
        if self.save.touch == TouchControls::Off
            && !self.pad_seen
            && self.touch_screen()
            && input.touches.iter().any(Option::is_some)
        {
            self.save.touch = TouchControls::Auto;
        }
        if let Some(view) = self.split_view() {
            let at = |p| view_point(view, p);
            let touch = input.touch.and_then(at);
            let mut touches = [None; MAX_TOUCHES];
            touches[0] = touch;
            return Input {
                touch,
                touches,
                touch_started: input.touch_started && touch.is_some(),
                hover: input.hover.and_then(at),
                ..*input
            };
        }
        let layout = self.phone_layout(size);
        let hides = self.save.touch.hide_at_other_input();
        let other = hides
            && (input.held != Buttons::NONE
                || input.stick != [0.0; 2]
                || input.look != 0.0
                || input.mouse && input.hover.is_some());
        self.touchpad.hidden &= hides;
        let pad = self
            .touchpad
            .update(&input.touches, &layout, other, input.mouse);
        let stick = [0, 1].map(|i| (input.stick[i] + pad.stick[i]).clamp(-1.0, 1.0));
        let look = (input.look + pad.look).clamp(-1.0, 1.0);
        let touch = if self.title_on_one() {
            pad.touch.and_then(title_menu_touch)
        } else {
            pad.touch
        };
        let hover = input
            .hover
            .and_then(|p| touch::screen_point(&layout, p))
            .and_then(|p| {
                if self.title_on_one() {
                    title_menu_touch(p)
                } else {
                    Some(p)
                }
            });
        let ends = match &self.state {
            State::Harvest(h) => touch
                .filter(|_| pad.touch_started)
                .and_then(|p| h.over_tap(p)),
            _ => None,
        };
        let touch = touch.filter(|_| ends.is_none());
        let mut touches = [None; MAX_TOUCHES];
        touches[0] = touch;
        Input {
            held: input.held | pad.held,
            pressed: input.pressed | pad.pressed | ends.unwrap_or(Buttons::NONE),
            stick,
            look,
            touch,
            touches,
            touch_started: pad.touch_started && touch.is_some(),
            hover,
            ..*input
        }
    }

    /// Player 1's view while the window splits a run: the pointer works their cards and menus there, and the on-screen
    /// controls aren't drawn.
    fn split_view(&self) -> Option<[f32; 4]> {
        self.view_rects
            .first()
            .copied()
            .filter(|_| self.views() > 1 && self.view_rects.len() > 1)
    }

    /// Keeps the pointer's spot only on frames it moved, and turns wheel steps into Up and Down while a menu, the
    /// cards or photo mode is up.
    fn through_mouse(&mut self, input: &Input) -> Input {
        let hover = input.hover.filter(|&p| Some(p) != self.hover_at);
        self.hover_at = input.hover.or(self.hover_at);
        let mut pressed = input.pressed;
        if self.menu_up() {
            self.wheel += input.wheel;
            if self.wheel.abs() >= 1.0 {
                pressed |= if self.wheel > 0.0 {
                    Buttons::UP
                } else {
                    Buttons::DOWN
                };
                self.wheel -= self.wheel.signum();
            }
        } else {
            self.wheel = 0.0;
        }
        Input {
            pressed,
            hover,
            wheel: 0.0,
            ..*input
        }
    }

    /// A menu, the level-up cards or photo mode is up, where the wheel steps through rows.
    fn menu_up(&self) -> bool {
        match &self.state {
            State::Title => true,
            State::Harvest(h) => self.over_run() || h.menu_open() || h.choosing() || h.in_photo(),
            _ => false,
        }
    }

    /// Whether the vibration motor should be running this frame.
    pub fn rumble(&self) -> bool {
        self.rumble > 0.0 || self.pulsing(0)
    }

    /// Whether the pads of the player in `seat`, from 0, should be buzzing this frame, as Settings allows.
    pub fn rumble_for(&self, seat: usize) -> bool {
        let on = if seat == 0 {
            self.rumble()
        } else {
            self.pulsing(seat)
        };
        on && (self.save.rumble || matches!(self.state, State::Hardware(_)))
    }

    fn pulsing(&self, seat: usize) -> bool {
        self.pulses
            .get(seat)
            .is_some_and(|p| p.iter().any(|&(a, b)| (a..b).contains(&self.clock)))
    }

    fn buzz(&mut self, seat: usize, r: harvest::Rumble) {
        use harvest::Rumble;
        let now = self.clock;
        let pattern: &[(f32, f32)] = match r {
            Rumble::Tick if now - self.last_tick[seat] < TICK_GAP => &[],
            Rumble::Tick => {
                self.last_tick[seat] = now;
                &[(0.0, 0.05)]
            }
            Rumble::Hit => &[(0.0, 0.25)],
            Rumble::Blast => &[(0.0, 0.4)],
            Rumble::Fanfare => &[(0.0, 0.08), (0.14, 0.22), (0.3, 0.5)],
        };
        self.pulses[seat].extend(pattern.iter().map(|&(a, b)| (now + a, now + b)));
    }

    pub fn outputs(&self) -> Outputs {
        let level = |l: u8| l as f32 / LEVELS as f32;
        Outputs {
            rumble: self.rumble_for(0),
            music: level(self.save.music),
            effects: level(self.save.effects),
            dread: match &self.state {
                State::Harvest(h) if !self.paused => h.dread(),
                State::Watch(w) if !self.paused => w.dread(),
                _ => 0.0,
            },
            dawn: match &self.state {
                State::Harvest(h) => h.at_dawn(),
                State::Watch(w) => w.at_dawn(),
                _ => false,
            },
            brightness: self.save.brightness.map(level),
            screens_on: [
                !self.paused,
                !self.paused && !matches!(&self.state, State::Harvest(h) if h.one_screen()),
            ],
            work_led: self.leds[0],
            low_led: self.leds[1],
        }
    }

    /// The map the night is on, or "" off a night and on a generated farm.
    pub fn map_id(&self) -> &str {
        match &self.state {
            State::Harvest(h) => h.map_id(),
            State::Watch(w) => w.map_id(),
            _ => "",
        }
    }

    /// Drains the queued sound cues.
    pub fn take_sounds(&mut self) -> Vec<Sfx> {
        std::mem::take(&mut self.sounds)
    }

    pub fn set_mouse(&mut self, on: bool) {
        self.mouse = on;
    }

    /// The run wants the pointer captured for mouse-look: play is on, with no menu, pause, cards or settings over it.
    pub fn mouse_look(&self) -> bool {
        !self.paused
            && !self.over_run()
            && matches!(&self.state, State::Harvest(h) if h.mouse_looking() && !h.choosing())
    }

    /// Radians of turn per unit of mouse movement, at the Mouse speed setting.
    pub fn mouse_turn(&self) -> f32 {
        let steps = self.save.mouse as i32 - save::MOUSE_DEFAULT as i32;
        MOUSE_TURN
            * std::iter::repeat_n(
                if steps < 0 { 0.8 } else { 1.25 },
                steps.unsigned_abs() as usize,
            )
            .product::<f32>()
    }

    pub fn update(&mut self, input: &Input, dt: f32) {
        self.settle_content();
        if let State::Harvest(h) = &mut self.state {
            h.hold_still();
        }
        pad::set_controls(self.save.controls);
        comfort::set(comfort::Comfort::of(&self.save));
        strings::speak(self.save.language);
        let mapped = self.game_buttons(0, input);
        let input = &mapped;
        let rebinding = self.rebind.as_mut().map(|r| {
            r.tick(dt);
            r.waiting()
        }) == Some(true);
        let padded;
        let input = match self.phone {
            Some(size) => {
                padded = self.through_touchpad(input, size);
                &padded
            }
            None => input,
        };
        let mut moused = self.through_mouse(input);
        if !self.overlay || !self.run_in_play() {
            self.overlay_paused = false;
        } else if !std::mem::replace(&mut self.overlay_paused, true) {
            moused.pressed |= Buttons::START;
        }
        let input = &moused;
        self.paused = input.lid_closed;
        self.input = *input;
        self.rumble = (self.rumble - dt).max(0.0);
        self.clock += dt;
        let now = self.clock;
        for p in &mut self.pulses {
            p.retain(|&(_, end)| end > now);
        }
        self.volume_shown = (self.volume_shown - dt).max(0.0);
        let step = input.pressed.contains(Buttons::VOL_UP) as i8
            - input.pressed.contains(Buttons::VOL_DOWN) as i8;
        if step != 0 {
            for v in [&mut self.save.music, &mut self.save.effects] {
                *v = v.saturating_add_signed(step).min(LEVELS);
            }
            self.volume_shown = VOLUME_SHOWN;
            self.sounds.push(Sfx::MenuMove);
        }
        self.shot_flash = (self.shot_flash - dt).max(0.0);
        // The icon scene keeps R2 for its barricade, so its screenshot stays on R1.
        let shot_key = if matches!(self.state, State::Icon(_)) {
            Buttons::R1
        } else {
            Buttons::R2
        };
        if input.pressed.contains(shot_key)
            && self.captures
            && !matches!(self.state, State::Hardware(_))
            && !self.picturing()
            && !rebinding
        {
            self.shot = true;
            self.sounds.push(Sfx::MenuMove);
        }
        if input.pressed.contains(Buttons::SELECT)
            && !matches!(self.state, State::Hardware(_))
            && !rebinding
        {
            self.save.fps = !self.save.fps;
        }
        if self.paused || self.offer.is_some() {
            self.rumble = 0.0;
            self.pulses.iter_mut().for_each(Vec::clear);
            self.online_away(dt);
            return;
        }
        if input.pressed.any(Buttons::BACK) {
            let online = self.online_run();
            self.open(Scene::Title);
            self.leave_online(online);
            return;
        }
        self.pump_net(dt);
        self.state = match std::mem::replace(&mut self.state, State::Title) {
            State::Title => {
                self.title(input, dt);
                return;
            }
            State::Harvest(mut h) if self.over_run() => {
                let seat = h.menu_player();
                let theirs = seat
                    .checked_sub(1)
                    .and_then(|o| self.others.get(o).copied())
                    .filter(|_| h.views() > 1);
                let (seat, input) = theirs.as_ref().map_or((0, input), |i| (seat, i));
                let closed = if self.page == Page::Note {
                    self.note_page(&h, input)
                } else {
                    self.settings(seat, input, input.touch.filter(|_| input.touch_started))
                };
                if closed {
                    self.page = Page::Main;
                }
                self.hold_online(&h, dt);
                h.set_one_screen(self.one_screen());
                h.set_corner_map(self.save.corner_map);
                State::Harvest(h)
            }
            State::Harvest(h) if self.asks_for_note(&h, self.menu_input(&h, input)) => {
                self.open_note();
                self.hold_online(&h, dt);
                State::Harvest(h)
            }
            State::Harvest(mut h) => {
                h.set_corner_map(self.save.corner_map);
                h.set_takes_notes(self.takes_notes());
                if self.phone.is_some() {
                    h.set_one_screen(true);
                    h.set_touch_aim(self.save.touch_grenades && self.has_touch());
                }
                h.set_touch_keys(self.phone.is_some() && self.has_touch() && !self.touchpad.hidden);
                h.set_saves_photos(self.captures);
                h.set_taps(self.phone.is_none() || self.touch_screen());
                h.set_takes_highlights(true);
                if let Some(ads) = self.ads {
                    h.set_offers_ready(ads.reward && !ads.removed, ads.reward || ads.removed);
                }
                let others = self.others.clone();
                h.set_inputs(&others);
                let flow = match self.step_online(&mut h, input, &others, dt) {
                    Some(flow) => flow,
                    None => h.update(input, dt, &mut self.sounds),
                };
                if flow.capture && self.captures {
                    self.shot = true;
                    self.sounds.push(Sfx::MenuMove);
                } else if flow.capture {
                    h.toggle_guides();
                }
                if let Some(offer) = flow.offer {
                    if self.ads.is_some_and(|a| a.removed) {
                        h.grant(offer, &mut self.sounds);
                    } else {
                        self.show(offer);
                    }
                }
                self.credit_content(&mut h, flow.ended.as_ref(), input);
                if flow.settings {
                    self.page = Page::Settings;
                    self.open_settings(true);
                }
                for (seat, r) in flow.rumble.into_iter().enumerate().take(h.views()) {
                    if let Some(r) = r {
                        self.buzz(seat, r);
                    }
                }
                if let Some(r) = self.save.records_mut(h.difficulty()) {
                    r.found |= flow.found;
                }
                if let Some(run) = flow.ended {
                    let before = self.progress_over_all();
                    let p = self.progress_at(run.difficulty).after(run);
                    if let Some(r) = self.save.records_mut(run.difficulty) {
                        (r.best, r.best_level) = (p.best, p.best_level);
                    }
                    self.save.earn(
                        run.difficulty,
                        shares::Totals {
                            kills: p.kills,
                            nights: p.nights,
                            dawns: p.dawns,
                            breakers: p.breakers,
                            breaker_dawns: p.breaker_dawns,
                        },
                    );
                    h.set_opened(self.opened_since(&before));
                    self.save.record(run);
                    if !h.is_client() {
                        self.asks.push(Ask::RunEnded(run, Box::new(h.told())));
                    }
                    if let Some(day) = h.daily_day() {
                        self.daily_ended(day, &run);
                    }
                    self.ask_achievements();
                    if !h.networked() {
                        self.count_run();
                    }
                } else if flow.quit || !h.over() {
                    self.left_run();
                }
                if flow.quit {
                    self.replays.extend(h.stop_recording());
                    State::Title
                } else {
                    State::Harvest(h)
                }
            }
            State::Gallery(mut g) => {
                g.update(input, dt);
                State::Gallery(g)
            }
            State::Icon(mut i) => {
                i.update(input, dt);
                State::Icon(i)
            }
            State::Watch(mut w) => {
                let top = self.watch_strip_top().unwrap_or(0.0);
                let touch_keys = self.phone.is_some() && self.has_touch() && !self.touchpad.hidden;
                w.set_device(replay::Device {
                    one_screen: self.one_screen(),
                    touch_keys,
                    saves_photos: self.captures,
                    taps: self.phone.is_none() || self.touch_screen(),
                });
                w.set_photo_taps(
                    !self.one_screen() && (self.phone.is_none() || self.touch_screen()),
                );
                let going = w.update(
                    input,
                    input.touch.filter(|_| input.touch_started),
                    top,
                    dt,
                    &mut self.sounds,
                );
                let capture = w.take_capture();
                if capture && self.captures {
                    self.shot = true;
                    self.sounds.push(Sfx::MenuMove);
                } else if capture {
                    w.toggle_guides();
                }
                if going {
                    State::Watch(w)
                } else {
                    self.page = Page::Replays;
                    State::Title
                }
            }
            State::Hardware(mut hw) => {
                let controls = hardware::Controls {
                    sounds: &mut self.sounds,
                    rumble: &mut self.rumble,
                    brightness: &mut self.save.brightness,
                    leds: &mut self.leds,
                };
                hw.update(input, dt, controls);
                State::Hardware(hw)
            }
        };
    }

    /// Draws with what moved in the last step `alpha` of the way from where it was, for a display faster than the step.
    pub fn draw_at(&mut self, alpha: f32) -> Frame {
        let clean = self.clean();
        if let State::Watch(w) = &mut self.state {
            let mut night = Frame::default();
            w.draw(alpha, &mut night, clean);
            let over = self.draw();
            for (to, from) in [
                (&mut night.top, &over.top),
                (&mut night.bottom, &over.bottom),
            ] {
                to.clip(None);
                to.anchor([0.5, 0.5]);
                to.place(from, [0.0, 0.0], 1.0);
            }
            night.phone = over.phone;
            return night;
        }
        let undo = match &mut self.state {
            State::Harvest(h) => h.blend(alpha),
            _ => None,
        };
        let fitted = |v: usize| self.view_rects.get(v).map(|&[.., w, h]| fit([w, h]));
        if let State::Harvest(h) = &mut self.state
            && h.views() > 1
        {
            h.set_canvas(fitted(0));
            let scale = self.view_rects.first().zip(fitted(0));
            comfort::set_view_scale(scale.map(|(r, [w, _])| r[2] / w));
        }
        let one = self
            .phone
            .filter(|_| self.views() == 1)
            .map(|size| self.phone_layout(size))
            .and_then(|l| l.top.or(l.bottom))
            .map(|[.., w, h]| fit([w, h]))
            .filter(|&s| s != [SCREEN_W, SCREEN_H]);
        if let (State::Harvest(h), Some(_)) = (&mut self.state, one) {
            h.set_canvas(one);
        }
        let mut frame = self.draw();
        if let Some(size) = one {
            if let State::Harvest(h) = &mut self.state {
                h.set_canvas(None);
            }
            let menu = frame.phone.as_ref().is_some_and(|p| p.top.is_none());
            let shown = if menu {
                &mut frame.bottom
            } else {
                &mut frame.top
            };
            if shown.size.is_none() {
                shown.refit(size);
            }
        }
        let clean = self.clean();
        if let State::Harvest(h) = &mut self.state
            && h.views() > 1
        {
            frame.views = (1..h.views())
                .map(|v| {
                    let mut f = Frame::default();
                    h.set_canvas(fitted(v));
                    let family = self.seat_pads.get(v).copied().flatten();
                    pad::as_seat(family, || h.draw_view(v, &mut f, clean));
                    f.top
                })
                .collect();
            if h.followed(0) != 0 {
                let mut f = Frame::default();
                h.set_canvas(fitted(0));
                h.draw_view(0, &mut f, clean);
                frame.top = f.top;
            }
            h.set_canvas(None);
            let owner = h.menu_player();
            if self.over_run()
                && let Some(c) = std::iter::once(&mut frame.top)
                    .chain(&mut frame.views)
                    .nth(owner)
            {
                c.anchor([0.5, 0.5]);
                let family = self.seat_pads.get(owner).copied().flatten();
                pad::as_seat(family, || self.draw_over_run(c));
            }
            for (canvas, &[.., w, h]) in std::iter::once(&mut frame.top)
                .chain(&mut frame.views)
                .zip(&self.view_rects)
            {
                canvas.refit(fit([w, h]));
            }
        }
        comfort::set_view_scale(None);
        if let (State::Harvest(h), Some(undo)) = (&mut self.state, undo) {
            h.unblend(undo);
        }
        frame
    }

    pub fn draw(&self) -> Frame {
        let mut f = Frame::default();
        f.top.clear = [0.08, 0.08, 0.1, 1.0];
        f.bottom.clear = [0.12, 0.12, 0.15, 1.0];
        match &self.state {
            State::Title => self.draw_title(&mut f),
            State::Harvest(h) => {
                h.draw(&mut f, self.clean());
                if self.over_run() && h.views() == 1 {
                    let c = if h.one_screen() {
                        &mut f.top
                    } else {
                        &mut f.bottom
                    };
                    c.anchor([0.5, 0.5]);
                    self.draw_over_run(c);
                }
            }
            State::Gallery(g) => g.draw(&mut f),
            State::Icon(i) => i.draw(&mut f),
            State::Watch(w) if w.in_photo() => {
                if !self.clean() {
                    let hints = !self.is_phone() || !self.has_touch() || self.touchpad.hidden;
                    w.draw_photo_lights(&mut f, self.one_screen(), hints);
                }
            }
            State::Watch(w) => {
                let hints = !self.is_phone() || !self.has_touch() || self.touchpad.hidden;
                w.draw_banner(&mut f.top);
                match self.watch_strip_top() {
                    Some(top) => w.draw_strip(&mut f.top, top, hints),
                    None => w.draw_strip(&mut f.bottom, 0.0, hints),
                }
            }
            State::Hardware(hw) => {
                hw.draw(&mut f, &self.system, self.save.brightness, self.leds);
                osd::draw(
                    &mut f.top,
                    &self.input,
                    self.rumble(),
                    self.system.headphones,
                );
                osd::touches(&mut f.bottom, &self.input);
            }
        }
        if self.paused {
            f.top.text_centered(360.0, 16.0, WHITE, tr("title.paused"));
        }
        let clean = self.clean();
        if self.volume_shown > 0.0 && !clean {
            f.top.text_centered(
                40.0,
                8.0,
                WHITE,
                &trf("title.volume", &[&self.save.music, &self.save.effects]),
            );
        }
        if self.shot_flash > 0.0 && !clean && self.save.flashes {
            let a = self.shot_flash / SHOT_FLASH * 0.7;
            f.top.rect(0.0, 0.0, SCREEN_W, SCREEN_H, [1.0, 1.0, 1.0, a]);
            f.bottom
                .rect(0.0, 0.0, SCREEN_W, SCREEN_H, [1.0, 1.0, 1.0, a]);
        }
        if self.save.fps && !clean {
            let top = if matches!(self.state, State::Harvest(_)) {
                PERF_UNDER_KILLS
            } else {
                8.0
            };
            let target = if self.frame_caps {
                self.save.frame_cap.fps()
            } else {
                60
            };
            system::draw_perf(&mut f.top, &self.system, top, target);
        } else if matches!(self.state, State::Title) {
            f.top.anchor([1.0, 0.0]);
            system::draw_battery(&mut f.top, &self.system, 16.0);
            f.top.anchor([0.5, 0.5]);
        }
        if self.title_on_one() {
            let menu = std::mem::take(&mut f.bottom);
            let (at, k) = TITLE_MENU;
            for x in [at[0] + 262.0 * k, at[0] + 734.0 * k] {
                board::post(&mut f.top, x, at[1] + 8.0 * k, 606.0 * k);
            }
            f.top.place(&menu, at, k);
        }
        if let Some(size) = self.phone {
            let layout = self.phone_layout(size);
            let pad = if clean {
                Canvas {
                    clear: [0.0; 4],
                    size: Some(size),
                    ..Default::default()
                }
            } else {
                self.touchpad.draw(&layout)
            };
            f.phone = Some(touch::Phone {
                size,
                top: layout.top,
                bottom: layout.bottom,
                pad,
            });
        }
        f
    }

    /// The title's line of the dead, side on: each kind turned on once, the last kind on between them.
    fn title_walkers(&self) -> Vec<&'static [art::Art]> {
        let r = harvest::roster();
        let on: Vec<usize> = (0..r.enemies.len())
            .filter(|&i| self.save.enemies_off & 1 << i == 0)
            .collect();
        let Some(&filler) = on.last() else {
            return Vec::new();
        };
        let side = |i: usize| r.enemies[i].look.walk[1].as_slice();
        let mut line = vec![side(filler)];
        for &i in on.iter().rev().skip(1).take(MAX_TITLE_KINDS) {
            line.extend([side(i), side(filler)]);
        }
        line
    }

    /// The title's top screen, whatever page is open, with the version in its corner.
    fn draw_title(&self, f: &mut Frame) {
        self.draw_title_top(f);
        let report = data::load_report();
        if !report.version.is_empty() {
            f.top.anchor([0.0, 0.0]);
            f.top.label(
                trf("stats.version", &[&report.versions()]),
                16.0,
                12.0,
                24.0,
                DIM,
                Align::Left,
            );
            f.top.anchor([0.5, 0.5]);
        }
        if let Some(joined) = joined(self.players) {
            f.top.label(
                if self.players == 2 {
                    trf("title.joined_one", &[&joined])
                } else {
                    trf("title.joined_many", &[&joined])
                },
                SCREEN_W / 2.0,
                736.0,
                24.0,
                HOT,
                Align::Center,
            );
        }
    }

    /// How large the canvas a menu fills is: its screen's, or its window's.
    fn stage(&self) -> [f32; 2] {
        self.phone
            .map(|size| self.phone_layout(size))
            .and_then(|l| l.top.or(l.bottom))
            .map_or([SCREEN_W, SCREEN_H], |[.., w, h]| fit([w, h]))
    }

    /// The title's night, across the whole window: a moon `mk` times its usual size at (`mx`, `my`), the dead walking along `ground`, and
    /// fireflies. `dim` darkens the moon, so light letters stay readable over it.
    pub(crate) fn draw_night(
        &self,
        c: &mut Canvas,
        [mx, my]: [f32; 2],
        mk: f32,
        ground: f32,
        dim: bool,
    ) {
        let t = self.clock;
        let [wide, tall] = self.stage();
        let (mx, ground) = (
            mx + (wide - SCREEN_W) * 0.7,
            ground + (tall - SCREEN_H) / 2.0,
        );
        c.laid_out();
        let lit = |rgb: [f32; 3], a: f32| {
            if dim {
                [rgb[0] * 0.5, rgb[1] * 0.5, rgb[2] * 0.55, a]
            } else {
                [rgb[0], rgb[1], rgb[2], a]
            }
        };
        c.circle(mx, my, 90.0 * mk, lit([0.8, 0.8, 0.7], 0.06));
        c.circle(mx, my, 48.0 * mk, lit([0.85, 0.85, 0.75], 1.0));
        c.circle(
            mx - 18.0 * mk,
            my - 12.0 * mk,
            10.0 * mk,
            lit([0.75, 0.75, 0.66], 1.0),
        );
        c.circle(
            mx + 16.0 * mk,
            my + 16.0 * mk,
            7.0 * mk,
            lit([0.75, 0.75, 0.66], 1.0),
        );
        c.rect(0.0, ground, wide, tall - ground, [0.1, 0.08, 0.07, 1.0]);
        let walkers = self.title_walkers();
        // As close together in a wide window as on a screen.
        let line = (walkers.len() as f32 * (wide + 400.0) / (SCREEN_W + 400.0)).round() as usize;
        for (i, frames) in walkers.iter().cycle().take(line).enumerate() {
            let span = wide + 400.0;
            let x = (i as f32 * span / line as f32 + t * 22.0) % span - 200.0;
            let a = frames[(t * 5.0 + i as f32) as usize % frames.len()];
            // Side frames face left, as in the 3D view: flipped, they walk the way they move.
            c.art(
                a,
                x,
                ground - a.h() * 8.0 + 8.0,
                8.0,
                true,
                [0.02, 0.02, 0.03, 1.0],
            );
        }
        for i in 0..(30.0 * wide / SCREEN_W) as usize {
            let seed = i as f32 * 7.31;
            let x = (fm::sin(seed) * 9000.0).fract().abs() * wide + fm::sin(t * 0.3 + seed) * 30.0;
            let y = (fm::cos(seed) * 7000.0).fract().abs() * 560.0
                + fm::cos(t * 0.4 + seed * 2.0) * 20.0;
            let glow = fm::powi(fm::sin(t * 1.7 + seed) * 0.5 + 0.5, 3);
            c.circle(x, y, 3.0 + 3.0 * glow, [0.75, 1.0, 0.45, 0.2 + 0.7 * glow]);
        }
        c.anchor([0.5, 0.5]);
    }

    fn draw_title_top(&self, f: &mut Frame) {
        let t = self.clock;
        f.top.clear = menu::NIGHT;
        if self.page == Page::Enemies {
            self.draw_enemy(&mut f.top);
            self.draw_menu(f);
            return;
        }
        if self.page == Page::Setup {
            self.draw_setup_top(&mut f.top);
            self.draw_menu(f);
            return;
        }
        // On one screen the logo takes the top and a bigger moon sits under it, beside the menu.
        let one = self.title_on_one();
        let ([mx, my], mk, logo_y) = if one {
            ([800.0, 100.0], 2.0, 52.0)
        } else {
            ([840.0, 120.0], 1.0, 240.0)
        };
        self.draw_night(&mut f.top, [mx, my], mk, 600.0, one);
        let flicker = 0.85 + 0.15 * (fm::sin(t * 13.0) * fm::sin(t * 7.3)).abs();
        let bob = if one { 0.0 } else { fm::sin(t * 1.2) * 4.0 };
        f.top.text_centered(
            logo_y + 8.0 + bob,
            20.0,
            [0.0, 0.0, 0.0, 0.7],
            "LAST HARVEST",
        );
        if one {
            let x = (SCREEN_W - crate::font::width("LAST HARVEST") * 20.0) / 2.0;
            for (dx, dy) in [(-6.0, 0.0), (6.0, 0.0), (0.0, -6.0), (0.0, 6.0)] {
                f.top.text(
                    x + dx,
                    logo_y + dy,
                    20.0,
                    [0.04, 0.04, 0.07, 1.0],
                    "LAST HARVEST",
                );
            }
        }
        f.top.text_centered(
            logo_y + bob,
            20.0,
            [flicker, flicker * 0.92, flicker * 0.8, 1.0],
            "LAST HARVEST",
        );
        // On one screen the menu sits under the logo, so the records stay on the Stats page and warnings go between.
        let warn_y = if one { 160.0 } else { 696.0 };
        if !one {
            self.draw_title_records(f);
        }
        if let Some(missing) = &data::load_report().missing_pack {
            let red = [1.0, 0.55, 0.5, 1.0];
            f.top.label(
                tr("title.no_data"),
                SCREEN_W / 2.0,
                warn_y,
                24.0,
                red,
                Align::Center,
            );
            menu::cut_label(
                &mut f.top,
                missing,
                SCREEN_W / 2.0,
                warn_y + 32.0,
                22.0,
                SCREEN_W - 40.0,
                red,
                Align::Center,
            );
        } else if let Some((count, first)) = data::problems() {
            let more = if count > 1 {
                trf("title.bad_files", &[&count])
            } else {
                tr("title.bad_file").to_string()
            };
            let red = [1.0, 0.55, 0.5, 1.0];
            f.top
                .label(more, SCREEN_W / 2.0, warn_y, 24.0, red, Align::Center);
            menu::cut_label(
                &mut f.top,
                &first,
                SCREEN_W / 2.0,
                warn_y + 32.0,
                22.0,
                SCREEN_W - 40.0,
                red,
                Align::Center,
            );
        }
        self.draw_menu(f);
    }

    /// The title's tagline and records under the logo.
    fn draw_title_records(&self, f: &mut Frame) {
        f.top.label(
            tr("title.tagline"),
            SCREEN_W / 2.0,
            400.0,
            44.0,
            DIM,
            Align::Center,
        );
        let best = self.save.records(self.save.difficulty).best;
        if best > 0 {
            let line = trf(
                "title.longest",
                &[&(best / 60), &format_args!("{:02}", best % 60)],
            );
            f.top
                .label(line, SCREEN_W / 2.0, 480.0, 34.0, HOT, Align::Center);
        }
        let (open, all, waiting) = harvest::unlocked(&self.progress());
        let line = match waiting {
            0 => trf("title.unlocked", &[&open, &all]),
            1 => trf("title.unlocked_one", &[&open, &all]),
            n => trf("title.unlocked_many", &[&open, &all, &n]),
        };
        f.top
            .label(line, SCREEN_W / 2.0, 530.0, 28.0, DIM, Align::Center);
        if self.reset_shown > 0.0 {
            let a = self.reset_shown.min(1.0);
            f.top.label(
                tr("title.erased"),
                SCREEN_W / 2.0,
                480.0,
                34.0,
                [1.0, 0.45, 0.4, a],
                Align::Center,
            );
        }
        if let Some((name, how)) = harvest::next_unlock(&self.progress()) {
            f.top.label_fit(
                &trf("title.next", &[&name, &how]),
                SCREEN_W / 2.0,
                566.0,
                24.0,
                SCREEN_W - 48.0,
                DIM,
                Align::Center,
            );
        }
    }
}

/// Screen pixels for a window point inside `view`, whose canvas `fit`s it with the screen's drawing in its middle.
fn view_point([x, y, w, h]: [f32; 4], [px, py]: [f32; 2]) -> Option<[f32; 2]> {
    if !((x..x + w).contains(&px) && (y..y + h).contains(&py)) {
        return None;
    }
    let [cw, ch] = fit([w, h]);
    Some([
        (px - x) / w * cw - (cw - SCREEN_W) / 2.0,
        (py - y) / h * ch - (ch - SCREEN_H) / 2.0,
    ])
}

/// The size a 1024x768 drawing is laid out to for a view `[w, h]` pixels across and down: as wide or as tall as needed.
fn fit([w, h]: [f32; 2]) -> [f32; 2] {
    let aspect = w / h.max(1.0);
    if aspect >= SCREEN_W / SCREEN_H {
        [SCREEN_H * aspect, SCREEN_H]
    } else {
        [SCREEN_W, SCREEN_W / aspect.max(0.01)]
    }
}

/// Players 2 and up, named for the title: "P2", "P2 and P3", "P2, P3 and P4".
fn joined(players: usize) -> Option<String> {
    let names: Vec<String> = (2..=players).map(|n| trf("run.mate", &[&n])).collect();
    let (last, rest) = names.split_last()?;
    Some(if rest.is_empty() {
        last.clone()
    } else {
        trf("title.and", &[&rest.join(", "), &last])
    })
}

/// Where the frame-rate overlay starts during a run, below the kill count.
const PERF_UNDER_KILLS: f32 = 72.0;
/// Seconds the screenshot flash lasts.
const SHOT_FLASH: f32 = 0.25;

#[cfg(test)]
mod tests {
    use super::*;
    use menu::RESET_CONFIRM;

    #[test]
    fn a_run_with_two_seated_shows_two_views_each_laid_out_to_its_size() {
        let mut game = Game::new(4);
        game.set_players(2);
        game.open(Scene::Harvest);
        assert_eq!(game.views(), 2);
        game.set_view_rects(vec![[0.0, 0.0, 640.0, 720.0], [640.0, 0.0, 640.0, 720.0]]);
        let f = game.draw_at(0.0);
        assert_eq!(f.views.len(), 1, "player 2's view");
        assert_eq!(
            (f.top.size, f.views[0].size),
            (Some([1024.0, 1152.0]), Some([1024.0, 1152.0]))
        );
        let mut solo = Game::new(4);
        solo.open(Scene::Harvest);
        assert!(
            solo.views() == 1
                && solo.draw_at(0.0).views.is_empty()
                && solo.draw_at(0.0).top.size.is_none(),
            "one player draws as ever"
        );
    }

    #[test]
    fn settings_from_player_twos_pause_are_theirs_to_work_and_show_in_their_view() {
        let mut game = Game::new(4);
        game.set_phone(Some([1280.0, 720.0]));
        game.set_players(2);
        game.open(Scene::Harvest);
        game.set_view_rects(vec![[0.0, 0.0, 640.0, 720.0], [640.0, 0.0, 640.0, 720.0]]);
        let both = |game: &mut Game, one: Buttons, two: Buttons| {
            game.update_all(
                &[
                    Input {
                        pressed: one,
                        held: one,
                        ..Default::default()
                    },
                    Input {
                        pressed: two,
                        held: two,
                        ..Default::default()
                    },
                ],
                0.016,
            );
        };
        for b in [Buttons::START, Buttons::DOWN, Buttons::A] {
            both(&mut game, Buttons::NONE, b);
        }
        assert_eq!((game.page, game.menu_view()), (Page::Settings, 1));
        both(&mut game, Buttons::DOWN, Buttons::NONE);
        assert_eq!(
            game.setting, 0,
            "player 1's pad leaves player 2's Settings alone"
        );
        both(&mut game, Buttons::NONE, Buttons::DOWN);
        assert_eq!(game.setting, 1);
        let f = game.draw_at(0.0);
        let says = |c: &Canvas| {
            c.shapes
                .iter()
                .any(|s| matches!(s, Shape::Text { text, .. } if text == "Settings"))
        };
        assert!(
            says(&f.views[0]) && !says(&f.top),
            "in player 2's view only"
        );
        both(&mut game, Buttons::NONE, Buttons::B);
        assert_eq!(game.page, Page::Main);
    }

    #[test]
    fn each_seat_buzzes_on_its_own_and_rumble_off_stills_them_all() {
        let mut game = Game::new(4);
        game.buzz(1, harvest::Rumble::Hit);
        assert!(
            game.rumble_for(1) && !game.rumble_for(0) && !game.outputs().rumble,
            "player 2's pad alone"
        );
        game.update(&Input::default(), 0.3);
        assert!(!game.rumble_for(1), "the pulse ends");
        game.buzz(0, harvest::Rumble::Blast);
        assert!(game.rumble_for(0) && game.outputs().rumble && !game.rumble_for(1));
        game.save.rumble = false;
        assert!(!game.rumble_for(0) && !game.outputs().rumble);
    }

    #[test]
    fn a_tall_views_map_fills_it_from_top_to_bottom() {
        let mut game = Game::new(4);
        game.set_phone(Some([1280.0, 720.0]));
        game.set_players(2);
        game.open(Scene::Harvest);
        game.set_view_rects(vec![[0.0, 0.0, 640.0, 720.0], [640.0, 0.0, 640.0, 720.0]]);
        for _ in 0..2 {
            game.update(
                &Input {
                    held: Buttons::L1,
                    ..Default::default()
                },
                0.016,
            );
        }
        let f = game.draw_at(0.0);
        let tiles: Vec<f32> = f
            .top
            .shapes
            .iter()
            .filter_map(|s| {
                if let Shape::Art { y, .. } = s {
                    Some(*y)
                } else {
                    None
                }
            })
            .collect();
        let (top, bottom) = (
            tiles.iter().copied().fold(f32::MAX, f32::min),
            tiles.iter().copied().fold(0.0, f32::max),
        );
        assert_eq!(f.top.size, Some([1024.0, 1152.0]));
        assert!(
            top <= 0.0 && bottom >= 1152.0 - 64.0,
            "the map reaches the view's edges: {top}..{bottom}"
        );
    }

    #[test]
    fn a_split_past_the_seated_players_fills_with_scripted_ones() {
        let mut game = Game::new(4);
        game.add_bots(1);
        game.set_split(2);
        game.open(Scene::Harvest);
        assert_eq!(game.views(), 2);
    }

    #[test]
    fn the_title_names_the_players_who_joined() {
        assert_eq!(
            [1, 2, 3, 4].map(joined),
            [
                None,
                Some("P2".into()),
                Some("P2 and P3".into()),
                Some("P2, P3 and P4".into())
            ]
        );
        let mut game = Game::new(1);
        let says = |game: &Game| {
            game.draw()
                .top
                .shapes
                .iter()
                .any(|s| matches!(s, Shape::Text { text, .. } if text.contains("joined")))
        };
        assert!(!says(&game) && game.at_title() && !game.in_run());
        game.set_players(3);
        assert!(says(&game));
    }

    pub(crate) fn press(game: &mut Game, b: Buttons) {
        game.update(
            &Input {
                pressed: b,
                ..Default::default()
            },
            0.016,
        );
    }

    #[test]
    fn on_a_phone_a_run_has_no_map_key_and_photo_mode_has_change_for_r2() {
        let size = [1080.0, 2400.0];
        let mut game = Game::new(1);
        game.set_phone(Some(size));
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        assert!(matches!(game.state, State::Harvest(_)));
        assert_eq!(
            game.phone_layout(size).key(Buttons::R2),
            None,
            "the paused whole map is gone"
        );
        for b in [Buttons::START, Buttons::DOWN, Buttons::DOWN, Buttons::A] {
            press(&mut game, b);
        }
        assert!(
            game.in_photo() && game.phone_layout(size).key(Buttons::R2).is_some(),
            "photo mode still changes its setting"
        );
    }

    #[test]
    fn on_a_phone_the_map_key_flips_the_map_up_and_a_tap_on_it_throws() {
        let size = [2400.0, 1080.0];
        let mut game = Game::new(1);
        game.set_phone(Some(size));
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        assert!(matches!(game.state, State::Harvest(_)));
        let frame = game.draw();
        let phone = frame.phone.expect("a phone frame");
        assert!(
            phone.top.is_some() && phone.bottom.is_none(),
            "a run shows one screen"
        );
        let layout = touch::layout(size, true, true, false);
        let [kx, ky, ..] = layout.key(Buttons::L2).unwrap();
        let [px, py, pw, ph] = layout.top.unwrap();
        let key = Some([kx + 4.0, ky + 4.0]);
        let mut touches = [None; MAX_TOUCHES];
        touches[0] = key;
        game.update(
            &Input {
                touches,
                ..Default::default()
            },
            0.016,
        );
        game.update(&Input::default(), 0.016);
        game.take_sounds();
        touches[0] = Some([px + pw * 0.6, py + ph * 0.4]);
        game.update(
            &Input {
                touches,
                ..Default::default()
            },
            0.016,
        );
        let flying = |g: &Game| match &g.state {
            State::Harvest(h) => h.grenades_in_the_air(),
            _ => 0,
        };
        assert_eq!(flying(&game), 1, "a tap on the map the key put up throws");
        game.update(&Input::default(), 0.016);
        touches[0] = key;
        game.update(
            &Input {
                touches,
                ..Default::default()
            },
            0.016,
        );
        game.update(&Input::default(), 0.016);
        touches[0] = Some([px + pw * 0.6, py + ph * 0.4]);
        game.update(
            &Input {
                touches,
                ..Default::default()
            },
            0.016,
        );
        assert_eq!(flying(&game), 1, "a tap on the 3D view does not");
    }

    #[test]
    fn on_a_phone_holding_the_grenade_key_throws_ahead_and_longer_throws_further() {
        let size = [2400.0, 1080.0];
        let layout = touch::layout(size, true, true, false);
        let [gx, gy, gw, gh] = layout
            .key(Buttons::R1)
            .expect("a Grenade key for quick throws");
        let hold_at = Some([gx + gw / 2.0, gy + gh / 2.0]);
        let throw_after = |frames: usize| {
            let mut game = Game::new(1);
            game.set_phone(Some(size));
            press(&mut game, Buttons::A);
            press(&mut game, Buttons::A);
            let mut touches = [None; MAX_TOUCHES];
            touches[0] = hold_at;
            for _ in 0..frames {
                game.update(
                    &Input {
                        touches,
                        ..Default::default()
                    },
                    0.016,
                );
            }
            game.update(&Input::default(), 0.016);
            match &game.state {
                State::Harvest(h) => h.last_thrown_distance().expect("a thrown grenade"),
                _ => panic!("not in a run"),
            }
        };
        let short = throw_after(1);
        let long = throw_after(45);
        assert!(
            long > short + 30.0,
            "holding longer throws further: short={short}, long={long}"
        );
    }

    /// A desktop run at the level-up, in one 1280x720 window or two 1024x768 ones, solo or split with a scripted
    /// player 2, as `desktop.rs` sets it up.
    fn mouse_run(one_window: bool, split: bool) -> Game {
        let mut game = Game::new(4);
        game.set_touch(true);
        if one_window {
            game.set_phone(Some([1280.0, 720.0]));
        }
        if split {
            game.add_bots(1);
            game.set_split(2);
        }
        game.open(Scene::Harvest);
        assert_eq!(game.views(), if split { 2 } else { 1 });
        game.set_view_rects(match (one_window, split) {
            (true, true) => vec![[0.0, 0.0, 640.0, 720.0], [640.0, 0.0, 640.0, 720.0]],
            (true, false) => vec![[0.0, 0.0, 1280.0, 720.0]],
            (false, _) => vec![[0.0, 0.0, SCREEN_W, SCREEN_H]],
        });
        let State::Harvest(h) = &mut game.state else {
            panic!("not in a run")
        };
        h.deal_cards_with_rerolls(2);
        game
    }

    /// Where the middle of the level-up key whose label starts `name` is drawn, in the pixels of the window that takes
    /// the mouse, and how many of them a screen pixel spans there.
    fn drawn_key(game: &mut Game, name: &str) -> ([f32; 2], f32) {
        let f = game.draw_at(0.0);
        let label = |c: &Canvas| {
            c.shapes.iter().find_map(|s| match s {
                Shape::Text { text, x, y, .. } if text.starts_with(name) => Some([*x, *y + 20.0]),
                _ => None,
            })
        };
        let (canvas, rect) = match &f.phone {
            Some(_) if game.views() > 1 => (&f.top, game.view_rects[0]),
            Some(phone) => (&f.top, phone.top.expect("a picture")),
            None => (&f.bottom, [0.0, 0.0, SCREEN_W, SCREEN_H]),
        };
        let at =
            label(canvas).unwrap_or_else(|| panic!("{name} isn't drawn where the mouse works"));
        let [cw, ch] = canvas.size.unwrap_or([SCREEN_W, SCREEN_H]);
        let k = rect[2] / cw;
        assert!((k - rect[3] / ch).abs() < 1e-3, "the canvas fills its rect");
        ([rect[0] + at[0] * k, rect[1] + at[1] * k], k)
    }

    /// The mouse moves from `from` to `to` with no button down, then clicks there: hover goes while the button is
    /// down, and the button is a touch.
    fn move_and_click(game: &mut Game, from: [f32; 2], to: [f32; 2]) {
        for i in 0..=8 {
            let k = i as f32 / 8.0;
            let at = [
                from[0] + (to[0] - from[0]) * k,
                from[1] + (to[1] - from[1]) * k,
            ];
            game.update(
                &Input {
                    hover: Some(at),
                    ..Default::default()
                },
                0.016,
            );
        }
        mouse_down_up(game, to, to);
    }

    /// The left button goes down at `down`, the mouse drags to `up`, and the button comes up there.
    fn mouse_down_up(game: &mut Game, down: [f32; 2], up: [f32; 2]) {
        let held = |at: [f32; 2], started: bool| {
            let mut touches = [None; MAX_TOUCHES];
            touches[0] = Some(at);
            Input {
                touch: Some(at),
                touches,
                touch_started: started,
                ..Default::default()
            }
        };
        game.update(&held(down, true), 0.016);
        game.update(
            &held([(down[0] + up[0]) / 2.0, (down[1] + up[1]) / 2.0], false),
            0.016,
        );
        game.update(&held(up, false), 0.016);
        game.update(
            &Input {
                hover: Some(up),
                ..Default::default()
            },
            0.016,
        );
    }

    fn harvest(game: &Game) -> &harvest::Harvest {
        let State::Harvest(h) = &game.state else {
            panic!("not in a run")
        };
        h
    }

    const MOUSE_LAYOUTS: [(bool, bool); 4] =
        [(true, false), (true, true), (false, false), (false, true)];

    #[test]
    fn a_mouse_moving_down_off_the_cards_onto_reroll_or_banish_clicks_the_key_not_the_bottom_card()
    {
        for (one_window, split) in MOUSE_LAYOUTS {
            let case = format!("one window {one_window}, split {split}");
            for key in ["Reroll", "Banish"] {
                let mut game = mouse_run(one_window, split);
                let (at, k) = drawn_key(&mut game, key);
                move_and_click(&mut game, [at[0], at[1] - 140.0 * k], at);
                game.update(&Input::default(), 0.5);
                let h = harvest(&game);
                assert!(h.choosing(), "{case}: clicking {key} took a card");
                if key == "Reroll" {
                    assert_eq!(h.rerolls_left(), 1, "{case}: the click rerolled");
                }
            }
            let mut game = mouse_run(one_window, split);
            let (at, k) = drawn_key(&mut game, "Reroll");
            for _ in 0..2 {
                mouse_down_up(&mut game, at, at);
            }
            game.update(&Input::default(), 0.5);
            let h = harvest(&game);
            assert!(
                h.choosing() && h.rerolls_left() == 1,
                "{case}: a double-click on Reroll rerolls once and takes nothing"
            );
            let card = [at[0], at[1] - 140.0 * k];
            mouse_down_up(&mut game, card, at);
            game.update(&Input::default(), 0.5);
            assert!(
                harvest(&game).choosing(),
                "{case}: a press on the bottom card let go on Reroll takes nothing"
            );
            mouse_down_up(&mut game, card, card);
            game.update(&Input::default(), 0.5);
            assert!(
                !harvest(&game).choosing(),
                "{case}: a click on the bottom card takes it"
            );
        }
    }

    #[test]
    fn on_a_phone_the_end_screen_has_buttons_to_tap() {
        for (at, home) in [([0.32, 0.89], false), ([0.7, 0.89], true)] {
            let size = [1024.0, 768.0];
            let mut game = Game::new(1);
            game.set_phone(Some(size));
            press(&mut game, Buttons::A);
            press(&mut game, Buttons::A);
            game.touchpad.hidden = false;
            game.update(&Input::default(), 0.016);
            let State::Harvest(h) = &mut game.state else {
                panic!("not in a run")
            };
            h.end_for_test(false, harvest::TURNED_FOR_TEST + 2.0);
            let says = |what: &str| {
                game.draw()
                    .top
                    .shapes
                    .iter()
                    .any(|s| matches!(s, Shape::Text { text, .. } if text.contains(what)))
            };
            assert!(says("Try another farm") && !says("A: try"));
            let mut touches = [None; MAX_TOUCHES];
            touches[0] = Some([size[0] * at[0], size[1] * at[1]]);
            game.update(
                &Input {
                    touches,
                    ..Default::default()
                },
                0.016,
            );
            game.update(&Input::default(), 0.016);
            match &game.state {
                State::Harvest(h) => assert!(!home && !h.over(), "a new night"),
                _ => assert!(home, "back at the title"),
            }
        }
    }

    #[test]
    fn on_a_phone_the_grenade_key_does_not_reroll_the_level_up_cards() {
        let size = [2400.0, 1080.0];
        let mut game = Game::new(1);
        game.set_phone(Some(size));
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        let State::Harvest(h) = &mut game.state else {
            panic!("not in a run")
        };
        h.deal_cards_with_rerolls(1);
        let [gx, gy, gw, gh] = touch::layout(size, true, true, false)
            .key(Buttons::R1)
            .expect("a Grenade key");
        let mut touches = [None; MAX_TOUCHES];
        touches[0] = Some([gx + gw / 2.0, gy + gh / 2.0]);
        game.update(
            &Input {
                touches,
                ..Default::default()
            },
            0.016,
        );
        game.update(&Input::default(), 0.016);
        let State::Harvest(h) = &game.state else {
            panic!("not in a run")
        };
        assert!(
            h.choosing() && h.rerolls_left() == 1,
            "a tap on Grenade spent a reroll"
        );
        press(&mut game, Buttons::R1);
        let State::Harvest(h) = &game.state else {
            panic!("not in a run")
        };
        assert_eq!(h.rerolls_left(), 0, "a gamepad's R1 still rerolls");
    }

    #[test]
    fn a_phone_sets_the_grenade_style_where_others_set_the_screens() {
        let mut game = Game::new(1);
        assert!(
            game.settings_list().contains(&menu::Setting::Screens)
                && !game.settings_list().contains(&menu::Setting::Grenades)
        );
        game.set_phone(Some([2400.0, 1080.0]));
        let list = game.settings_list();
        assert!(list.contains(&menu::Setting::Grenades) && !list.contains(&menu::Setting::Screens));
        game.set_phone(None);
        game.set_backlights(false);
        let list = game.settings_list();
        assert!(
            !list.contains(&menu::Setting::TopBrightness)
                && !list.contains(&menu::Setting::BottomBrightness),
            "brightness only where the platform sets the backlights"
        );
        assert!(game.save.touch_grenades, "touch by default");
        let save = Save {
            touch_grenades: false,
            ..game.save.clone()
        };
        assert!(!Save::parse(&save.to_text()).touch_grenades);
    }

    #[test]
    fn settings_turn_the_on_screen_controls_auto_on_or_off() {
        let size = [2400.0, 1080.0];
        let mut game = Game::new(1);
        game.set_phone(Some(size));
        let at = game
            .settings_list()
            .iter()
            .position(|&s| s == menu::Setting::Touch)
            .expect("a phone offers the controls");
        settings_row(&mut game, at);
        assert_eq!(game.save.touch, TouchControls::Auto, "Auto by default");
        press(&mut game, Buttons::RIGHT);
        assert_eq!(game.save.touch, TouchControls::On);
        press(&mut game, Buttons::A);
        assert_eq!(game.save.touch, TouchControls::Off);
        assert!(
            !game.has_touch() && !game.settings_list().contains(&menu::Setting::Grenades),
            "Off leaves out the grenade style"
        );
        assert_eq!(Save::parse(&game.save.to_text()).touch, TouchControls::Off);
        press(&mut game, Buttons::B);
        let phone = game.draw().phone.unwrap();
        assert!(
            phone.top.is_some() && phone.bottom.is_none(),
            "the title as without touch"
        );
        for _ in 0..2 {
            press(&mut game, Buttons::UP);
        }
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        let State::Harvest(_) = &game.state else {
            panic!("a run starts")
        };
        assert_eq!(
            game.phone_layout(size).key(Buttons::L2),
            None,
            "a run without the controls"
        );

        let walk = Input {
            held: Buttons::RIGHT,
            ..Default::default()
        };
        for (touch, hidden) in [(TouchControls::Auto, true), (TouchControls::On, false)] {
            game.load(Save {
                touch,
                ..game.save.clone()
            });
            game.touchpad.hidden = false;
            game.update(&walk, 0.016);
            assert!(game.phone_layout(size).key(Buttons::L2).is_some());
            assert_eq!(
                game.touchpad.hidden, hidden,
                "{touch:?}: the pad hides the controls only in Auto"
            );
        }
        game.touchpad.hidden = true;
        game.update(&walk, 0.016);
        assert!(!game.touchpad.hidden, "On brings them back");

        game.set_touch(false);
        game.load(Save {
            touch: TouchControls::On,
            ..game.save.clone()
        });
        assert!(
            !game.has_touch(),
            "a screen without touch has no controls whatever Settings says"
        );
        game.page = Page::Settings;
        game.open_settings(true);
        assert!(
            !game.settings_list().contains(&menu::Setting::Touch),
            "nor the row"
        );
    }

    #[test]
    fn a_run_fills_the_window_while_the_touch_controls_are_hidden() {
        for size in [[2560.0, 720.0], [1280.0, 720.0], [720.0, 1280.0]] {
            let whole = Some([0.0, 0.0, size[0], size[1]]);
            let mut game = Game::new(1);
            game.set_phone(Some(size));
            press(&mut game, Buttons::A);
            press(&mut game, Buttons::A);
            assert!(matches!(game.state, State::Harvest(_)));
            let top = |g: &Game| g.draw().phone.unwrap().top;
            let walk = Input {
                held: Buttons::UP,
                ..Default::default()
            };
            game.update(&walk, 0.016);
            assert_eq!(top(&game), whole, "{size:?}: played by buttons");

            let corner = [4.0, size[1] - 4.0];
            let mut click = Input {
                mouse: true,
                ..Default::default()
            };
            click.touches[0] = Some(corner);
            game.update(&click, 0.016);
            assert_eq!(top(&game), whole, "{size:?}: a click leaves them hidden");
            game.update(&Input::default(), 0.016);

            finger(&mut game, corner);
            assert_ne!(top(&game), whole, "{size:?}: a finger makes room for them");
            game.update(&Input::default(), 0.016);
            game.update(
                &Input {
                    mouse: true,
                    hover: Some([5.0, 5.0]),
                    ..Default::default()
                },
                0.016,
            );
            assert_eq!(top(&game), whole, "{size:?}: a mouse moving hides them");
        }
    }

    #[test]
    fn a_tap_on_the_middle_of_a_filled_window_is_the_pictures_and_lands_where_it_shows() {
        let size = [720.0, 1280.0];
        let l = touch::layout(size, true, true, false).filled();
        let at = touch::screen_point(&l, [360.0, 640.0]).expect("on the picture");
        assert!((at[0] - SCREEN_W / 2.0).abs() < 1.0 && (at[1] - SCREEN_H / 2.0).abs() < 1.0);
        assert!(
            touch::screen_point(&l, l.stick_at()).is_none(),
            "a thumb still finds the stick"
        );
    }

    fn finger(game: &mut Game, at: [f32; 2]) {
        let mut touches = [None; MAX_TOUCHES];
        touches[0] = Some(at);
        game.update(
            &Input {
                touches,
                ..Default::default()
            },
            0.016,
        );
        game.update(&Input::default(), 0.016);
    }

    #[test]
    fn off_comes_back_to_auto_at_a_touch_until_a_button_or_stick_is_used() {
        let mut game = Game::new(1);
        game.set_phone(Some([720.0, 480.0]));
        game.load(Save {
            touch: TouchControls::Off,
            ..Save::default()
        });
        finger(&mut game, [10.0, 10.0]);
        assert_eq!(
            game.save().touch,
            TouchControls::Auto,
            "a touch-only player is never stranded"
        );

        let mut game = Game::new(1);
        game.set_phone(Some([720.0, 480.0]));
        press(&mut game, Buttons::DOWN);
        game.load(Save {
            touch: TouchControls::Off,
            ..Save::default()
        });
        finger(&mut game, [10.0, 10.0]);
        assert_eq!(
            game.save().touch,
            TouchControls::Off,
            "a pad player's Off stays"
        );
    }

    #[test]
    fn a_tap_on_the_title_menu_over_the_picture_lands_where_it_is_drawn() {
        let size = [720.0, 480.0];
        let mut game = Game::new(1);
        game.set_phone(Some(size));
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::UP);
        game.load(Save {
            touch: TouchControls::Off,
            ..Save::default()
        });
        assert!(game.title_on_one());
        let ([ax, ay], k) = TITLE_MENU;
        let settings = [SCREEN_W / 2.0, menu::ROWS_TOP + menu::ROW_H + 20.0];
        let on_top = [ax + settings[0] * k, ay + settings[1] * k];
        let [px, py, pw, ph] = game.phone_layout(size).top.unwrap();
        finger(
            &mut game,
            [
                px + on_top[0] / SCREEN_W * pw,
                py + on_top[1] / SCREEN_H * ph,
            ],
        );
        assert_eq!(game.page, Page::Settings);
        assert_eq!(
            title_menu_touch([ax - 1.0, ay]),
            None,
            "a tap beside the menu misses it"
        );
    }

    fn recorded_night(ticks: usize) -> Vec<u8> {
        recorded_night_with(ticks, 0)
    }

    pub(crate) fn recorded_night_with(ticks: usize, bots: usize) -> Vec<u8> {
        let mut game = Game::new(11);
        game.add_bots(bots);
        game.record_replays(vec![("game".into(), "test".into())]);
        game.open(Scene::Harvest);
        for i in 0..ticks {
            let held = if i % 200 < 100 {
                Buttons::UP
            } else {
                Buttons::LEFT | Buttons::UP
            };
            game.update(
                &Input {
                    held,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        game.open(Scene::Title);
        game.take_replays().pop().expect("a replay")
    }

    #[test]
    fn stats_opens_the_replays_and_a_replay_plays_to_its_end_without_touching_the_save() {
        let raw = recorded_night(600);
        let mut game = Game::new(3);
        for _ in 0..3 {
            press(&mut game, Buttons::DOWN);
        }
        press(&mut game, Buttons::A);
        assert_eq!(game.page, Page::Stats);
        press(&mut game, Buttons::X);
        assert_eq!(game.page, Page::Replays);
        assert!(
            game.take_replays_request() && !game.take_replays_request(),
            "asked once"
        );
        game.set_saved_replays(vec![("night-1795237918-00.lhr".into(), raw)]);
        assert!(
            game.saved_replays[0]
                .line
                .as_ref()
                .is_ok_and(|l| l.starts_with("2026-11-21 05:11")),
            "{:?}",
            game.saved_replays[0].line
        );
        game.record_replays(vec![("game".into(), "test".into())]);
        let save = game.save().to_text();
        press(&mut game, Buttons::A);
        assert!(matches!(game.state, State::Watch(_)));
        press(&mut game, Buttons::RIGHT);
        press(&mut game, Buttons::RIGHT);
        for _ in 0..200 {
            game.update(&Input::default(), 1.0 / 60.0);
            game.draw_at(0.5);
        }
        let State::Watch(w) = &game.state else {
            panic!("still watching")
        };
        assert!(
            w.ended() && w.drift().is_none(),
            "600 ticks at 4x in 200 frames, matching"
        );
        assert_eq!(game.save().to_text(), save, "the save is untouched");
        assert!(game.take_replays().is_empty(), "watching records nothing");
        press(&mut game, Buttons::B);
        assert!(matches!(game.state, State::Title) && game.page == Page::Replays);
    }

    #[test]
    fn a_replay_that_drifts_stops_where_it_drifted() {
        let mut raw = recorded_night(300);
        let at = raw.len() - 300 + 120;
        raw[at] ^= 0xff;
        let mut game = Game::new(3);
        game.set_saved_replays(vec![("night-1795237918-00.lhr".into(), raw)]);
        game.page = Page::Replays;
        press(&mut game, Buttons::A);
        for _ in 0..300 {
            game.update(&Input::default(), 1.0 / 60.0);
        }
        let State::Watch(w) = &game.state else {
            panic!("watching")
        };
        assert_eq!(w.drift().map(|d| d.tick), Some(120));
        assert!(w.paused() && !w.ended(), "it stops at the drift");
        let f = game.draw_at(1.0);
        assert!(
            f.bottom
                .shapes
                .iter()
                .chain(&f.top.shapes)
                .any(|s| matches!(s, Shape::Text { text, .. } if text.starts_with("Drifted"))),
            "and says where"
        );
    }

    #[test]
    fn a_replay_with_more_players_follows_the_one_chosen_and_still_matches() {
        let raw = recorded_night_with(400, 1);
        let mut game = Game::new(3);
        game.set_saved_replays(vec![("night-1795237918-00.lhr".into(), raw)]);
        game.page = Page::Replays;
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::R1);
        for _ in 0..450 {
            game.update(&Input::default(), 1.0 / 60.0);
            game.draw_at(0.5);
        }
        let f = game.draw_at(1.0);
        assert!(
            f.top
                .shapes
                .iter()
                .any(|s| matches!(s, Shape::Text { text, .. } if text.contains("P2"))),
            "names whose view it is"
        );
        let State::Watch(w) = &game.state else {
            panic!("watching")
        };
        assert!(
            w.ended() && w.drift().is_none(),
            "drawing as P2 changes nothing"
        );
    }

    #[test]
    fn a_tap_on_the_replay_strip_works_its_buttons() {
        let raw = recorded_night(120);
        let mut game = Game::new(3);
        game.set_saved_replays(vec![("night-1795237918-00.lhr".into(), raw)]);
        game.page = Page::Replays;
        press(&mut game, Buttons::A);
        let tap = |game: &mut Game, x: f32, y: f32| {
            game.update(
                &Input {
                    touch: Some([x, y]),
                    touch_started: true,
                    ..Default::default()
                },
                1.0 / 60.0,
            )
        };
        tap(&mut game, 430.0, 90.0);
        let State::Watch(w) = &game.state else {
            panic!("watching")
        };
        assert!(w.paused(), "the third button pauses");
        tap(&mut game, SCREEN_W - 100.0, 90.0);
        assert!(game.in_photo(), "the last opens photo mode");
        press(&mut game, Buttons::B);
        assert!(
            !game.in_photo() && matches!(game.state, State::Watch(_)),
            "B leaves photo mode, not the replay"
        );
        tap(&mut game, 100.0, 90.0);
        assert!(matches!(game.state, State::Title), "the first leaves");
    }

    pub(crate) fn watching(raw: Vec<u8>) -> Game {
        let mut game = Game::new(3);
        game.set_saved_replays(vec![("night-1795237918-00.lhr".into(), raw)]);
        game.page = Page::Replays;
        press(&mut game, Buttons::A);
        assert!(matches!(game.state, State::Watch(_)));
        game
    }

    fn watched(game: &Game) -> &watch::Watching {
        let State::Watch(w) = &game.state else {
            panic!("watching")
        };
        w
    }

    fn hold_for(game: &mut Game, held: Buttons, frames: usize) {
        for _ in 0..frames {
            game.update(
                &Input {
                    held,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            game.draw_at(1.0);
        }
    }

    /// Opens photo mode on the replay where it stands, walks, poses, drops props and changes the time, then leaves.
    fn photo_on_the_replay(game: &mut Game) {
        game.set_captures(true);
        press(game, Buttons::X);
        assert!(
            game.in_photo() && watched(game).paused(),
            "X pauses and opens photo mode"
        );
        let f = game.draw_at(1.0);
        assert!(
            f.top
                .shapes
                .iter()
                .chain(&f.bottom.shapes)
                .any(|s| matches!(s, Shape::Text { text, .. } if text == "PHOTO MODE")),
            "with its guides"
        );
        press(game, Buttons::R2);
        assert!(
            game.take_screenshot().is_none(),
            "R2 changes the setting instead of taking a screenshot"
        );
        for _ in 0..6 {
            press(game, Buttons::L2);
        }
        hold_for(game, Buttons::UP, 90);
        hold_for(game, Buttons::RIGHT, 20);
        press(game, Buttons::L2);
        for _ in 0..3 {
            press(game, Buttons::L2);
        }
        press(game, Buttons::R2);
        hold_for(game, Buttons::LEFT | Buttons::UP, 10);
        press(game, Buttons::L2);
        press(game, Buttons::R2);
        press(game, Buttons::R2);
        press(game, Buttons::R1);
        assert_eq!(
            game.take_screenshot(),
            Some(Capture::Photo),
            "R1 takes a photo"
        );
        press(game, Buttons::B);
        assert!(
            !game.in_photo() && watched(game).paused(),
            "B goes back to the paused replay"
        );
    }

    #[test]
    fn photo_mode_on_a_paused_replay_leaves_it_exactly_where_it_was_and_it_plays_on_matching() {
        let mut game = watching(recorded_night(600));
        game.set_captures(true);
        hold_for(&mut game, Buttons::NONE, 200);
        press(&mut game, Buttons::A);
        let at = watched(&game).at();
        assert!(at.0 > 150, "{at:?}");
        photo_on_the_replay(&mut game);
        assert_eq!(
            watched(&game).at(),
            at,
            "the same tick, and nothing the replay checks moved"
        );
        press(&mut game, Buttons::A);
        hold_for(&mut game, Buttons::NONE, 500);
        assert!(
            watched(&game).ended() && watched(&game).drift().is_none(),
            "it plays to its end matching the recording"
        );
    }

    #[test]
    fn photo_mode_on_a_replay_paused_in_its_own_pause_menu_leaves_that_menu_open() {
        let mut game = Game::new(11);
        game.record_replays(vec![("game".into(), "test".into())]);
        game.open(Scene::Harvest);
        for i in 0..400 {
            let pressed = match i {
                100 => Buttons::START,
                160 => Buttons::A,
                _ => Buttons::NONE,
            };
            game.update(
                &Input {
                    held: Buttons::UP,
                    pressed,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        game.open(Scene::Title);
        let mut game = watching(game.take_replays().pop().expect("a replay"));
        hold_for(&mut game, Buttons::NONE, 130);
        press(&mut game, Buttons::A);
        let at = watched(&game).at();
        assert!(at.2.is_some(), "the recording is in its pause menu: {at:?}");
        photo_on_the_replay(&mut game);
        assert_eq!(watched(&game).at(), at);
        press(&mut game, Buttons::A);
        hold_for(&mut game, Buttons::NONE, 400);
        assert!(watched(&game).ended() && watched(&game).drift().is_none());
    }

    #[test]
    fn photo_mode_on_a_replay_follows_the_player_on_show_and_still_matches() {
        let mut game = watching(recorded_night_with(400, 1));
        press(&mut game, Buttons::R1);
        hold_for(&mut game, Buttons::NONE, 150);
        let at = watched(&game).at();
        photo_on_the_replay(&mut game);
        assert_eq!(watched(&game).at(), at);
        press(&mut game, Buttons::A);
        hold_for(&mut game, Buttons::NONE, 400);
        assert!(watched(&game).ended() && watched(&game).drift().is_none());
    }

    #[test]
    fn a_night_recorded_walking_in_photo_mode_replays_and_photo_mode_over_it_puts_its_own_back() {
        let mut game = Game::new(11);
        game.record_replays(vec![("game".into(), "test".into())]);
        game.open(Scene::Harvest);
        let opens = [
            (60, Buttons::START),
            (61, Buttons::DOWN),
            (62, Buttons::DOWN),
            (63, Buttons::A),
        ];
        let presses: Vec<(usize, Buttons)> = opens
            .into_iter()
            .chain((64..70).map(|i| (i, Buttons::L2)))
            .chain([(220, Buttons::B), (221, Buttons::B)])
            .collect();
        for i in 0..300 {
            let pressed = presses
                .iter()
                .find(|p| p.0 == i)
                .map_or(Buttons::NONE, |p| p.1);
            let held = if (80..200).contains(&i) {
                Buttons::UP | Buttons::RIGHT
            } else {
                Buttons::NONE
            };
            game.update(
                &Input {
                    held,
                    pressed,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert!(!game.in_photo());
        game.open(Scene::Title);
        let mut game = watching(game.take_replays().pop().expect("a replay"));
        hold_for(&mut game, Buttons::NONE, 150);
        press(&mut game, Buttons::A);
        let says_photo = |game: &mut Game| {
            game.draw_at(1.0)
                .top
                .shapes
                .iter()
                .chain(&game.draw_at(1.0).bottom.shapes)
                .any(|s| matches!(s, Shape::Text { text, .. } if text == "PHOTO MODE"))
        };
        assert!(
            says_photo(&mut game),
            "the recording is walking in its own photo mode"
        );
        let at = watched(&game).at();
        photo_on_the_replay(&mut game);
        assert_eq!(watched(&game).at(), at);
        assert!(says_photo(&mut game), "and its own photo mode is back");
        press(&mut game, Buttons::A);
        hold_for(&mut game, Buttons::NONE, 200);
        assert!(
            watched(&game).ended() && watched(&game).drift().is_none(),
            "the walk and the photo mode over it replay matching"
        );
    }

    #[test]
    fn paused_taps_on_back_and_step_step_a_replay_and_photo_mode_opens_there() {
        let mut game = watching(recorded_night(300));
        hold_for(&mut game, Buttons::NONE, 100);
        let tap = |game: &mut Game, i: f32| {
            let x = (SCREEN_W - 972.0) / 2.0 + i * 164.0 + 76.0;
            game.update(
                &Input {
                    touch: Some([x, 90.0]),
                    touch_started: true,
                    ..Default::default()
                },
                1.0 / 60.0,
            )
        };
        tap(&mut game, 2.0);
        let at = watched(&game).at();
        tap(&mut game, 3.0);
        assert_eq!(watched(&game).at().0, at.0 + 1, "Step steps a tick");
        tap(&mut game, 1.0);
        tap(&mut game, 1.0);
        assert_eq!(watched(&game).at().0, at.0 - 1, "Back steps back");
        assert!(watched(&game).paused());
        let stepped = watched(&game).at();
        press(&mut game, Buttons::X);
        assert!(game.in_photo());
        press(&mut game, Buttons::B);
        assert!(!game.in_photo());
        assert_eq!(
            watched(&game).at(),
            stepped,
            "photo mode leaves the stepped tick as it was"
        );
    }

    #[test]
    fn paused_left_and_right_step_a_replay_a_tick_back_and_forth() {
        let mut game = watching(recorded_night(300));
        hold_for(&mut game, Buttons::NONE, 100);
        press(&mut game, Buttons::A);
        let at = watched(&game).at();
        press(&mut game, Buttons::RIGHT);
        let next = watched(&game).at();
        assert_eq!(next.0, at.0 + 1, "Right steps a tick");
        press(&mut game, Buttons::LEFT);
        assert_eq!(
            watched(&game).at(),
            at,
            "Left steps back to exactly where it was"
        );
        press(&mut game, Buttons::LEFT);
        assert_eq!(watched(&game).at().0, at.0 - 1);
        assert!(watched(&game).paused() && watched(&game).drift().is_none());
        press(&mut game, Buttons::RIGHT);
        press(&mut game, Buttons::RIGHT);
        assert_eq!(
            watched(&game).at(),
            next,
            "and forward again to the same night"
        );
    }

    /// Holds `b`, or a touch at `touch`, for `frames`, pressed on the first; where the replay stood after each.
    fn hold_down(
        game: &mut Game,
        b: Buttons,
        touch: Option<[f32; 2]>,
        frames: usize,
    ) -> Vec<(u64, u64, Option<usize>)> {
        (0..frames)
            .map(|i| {
                game.update(
                    &Input {
                        held: b,
                        pressed: if i == 0 { b } else { Buttons::NONE },
                        touch,
                        touch_started: i == 0 && touch.is_some(),
                        ..Default::default()
                    },
                    1.0 / 60.0,
                );
                game.draw_at(1.0);
                watched(game).at()
            })
            .collect()
    }

    #[test]
    fn paused_held_left_and_right_scrub_a_replay_faster_the_longer_they_are_held_and_a_tap_steps_one()
     {
        let mut game = watching(recorded_night(900));
        let mut straight = vec![watched(&game).at()];
        while !watched(&game).ended() {
            game.update(&Input::default(), 1.0 / 60.0);
            straight.push(watched(&game).at());
        }
        let end = straight.len() as u64 - 1;
        assert!(straight.iter().enumerate().all(|(i, a)| a.0 == i as u64));
        let exact = |seen: &[(u64, u64, Option<usize>)]| {
            for a in seen {
                assert_eq!(*a, straight[a.0 as usize], "scrubbed to tick {}", a.0);
            }
        };
        let moves = |from: u64, seen: &[(u64, u64, Option<usize>)]| -> Vec<u64> {
            let mut at = from;
            seen.iter()
                .map(|a| {
                    let d = at.abs_diff(a.0);
                    at = a.0;
                    d
                })
                .collect()
        };
        let back = hold_down(&mut game, Buttons::LEFT, None, 8);
        assert_eq!(back.last().unwrap().0, end - 1, "a tap steps one tick");
        hold_down(&mut game, Buttons::NONE, None, 2);

        let back = hold_down(&mut game, Buttons::LEFT, None, 120);
        exact(&back);
        let d = moves(end - 1, &back);
        assert_eq!(d[..15].iter().sum::<u64>(), 1, "a moment before it scrubs");
        assert_eq!(d[20], 1, "then a tick a frame");
        assert_eq!(d[100..].iter().sum::<u64>(), 8 * 20, "rising to 8 a frame");
        assert!(d.windows(2).all(|w| w[1] + 1 >= w[0]), "never slowing");
        let at = watched(&game).at();
        hold_down(&mut game, Buttons::NONE, None, 5);
        assert_eq!(watched(&game).at(), at, "it stops where it's let go");
        assert!(watched(&game).paused() || watched(&game).ended());

        let on = hold_down(&mut game, Buttons::RIGHT, None, 90);
        exact(&on);
        let d = moves(at.0, &on);
        assert_eq!(d[..15].iter().sum::<u64>(), 1);
        assert!(d[80..].iter().all(|&n| n >= 6), "{d:?}");
        hold_down(&mut game, Buttons::NONE, None, 2);

        let x = |i: f32| (SCREEN_W - 972.0) / 2.0 + i * 164.0 + 76.0;
        let at = watched(&game).at().0;
        let back = hold_down(&mut game, Buttons::NONE, Some([x(1.0), 90.0]), 8);
        assert_eq!(back.last().unwrap().0, at - 1, "a tap on Back steps one");
        hold_down(&mut game, Buttons::NONE, None, 1);
        let back = hold_down(&mut game, Buttons::NONE, Some([x(1.0), 90.0]), 60);
        exact(&back);
        assert!(back.last().unwrap().0 < at - 30, "holding Back scrubs back");
        hold_down(&mut game, Buttons::NONE, None, 1);
        let at = watched(&game).at().0;
        let on = hold_down(&mut game, Buttons::NONE, Some([x(3.0), 90.0]), 60);
        exact(&on);
        assert!(on.last().unwrap().0 > at + 30, "holding Step scrubs on");
        assert!(watched(&game).drift().is_none());
    }

    #[test]
    fn on_a_phone_photo_mode_on_a_replay_has_the_photo_keys() {
        let size = [2400.0, 1080.0];
        let mut game = watching(recorded_night(120));
        game.set_phone(Some(size));
        game.set_touch(true);
        game.save.touch = TouchControls::On;
        assert_eq!(
            game.phone_layout(size).key(Buttons::R2),
            None,
            "watching has only its strip"
        );
        press(&mut game, Buttons::X);
        assert!(
            game.in_photo() && game.phone_layout(size).key(Buttons::R2).is_some(),
            "photo mode has Change"
        );
    }

    #[test]
    fn quit_shows_last_in_the_main_menu_only_where_the_game_can_quit() {
        let mut game = Game::new(1);
        for _ in 0..7 {
            press(&mut game, Buttons::DOWN);
        }
        assert_eq!(game.row, 0, "seven rows wrap back to Play");
        game.set_quit(true);
        for _ in 0..7 {
            press(&mut game, Buttons::DOWN);
        }
        press(&mut game, Buttons::A);
        assert!(game.quit_asked());
    }

    #[test]
    fn one_screen_without_touch_shows_the_title_with_the_menu_over_it() {
        let mut game = Game::new(1);
        game.set_phone(Some([720.0, 480.0]));
        game.set_touch(false);
        let f = game.draw();
        let phone = f.phone.unwrap();
        assert!(
            phone.top.is_some() && phone.bottom.is_none(),
            "the title's screen, not the menu's"
        );
        assert!(
            f.top
                .shapes
                .iter()
                .any(|s| matches!(s, Shape::Text { text, .. } if text == "Play")),
            "with the menu on it"
        );
        for _ in 0..3 {
            press(&mut game, Buttons::DOWN);
        }
        press(&mut game, Buttons::A);
        let phone = game.draw().phone.unwrap();
        assert!(
            phone.top.is_none() && phone.bottom.is_some(),
            "Settings shows full size"
        );
    }

    #[test]
    fn at_every_handheld_shape_one_screen_fills_the_window() {
        let handhelds = [
            [640.0, 480.0],
            [720.0, 720.0],
            [720.0, 480.0],
            [960.0, 544.0],
            [480.0, 640.0],
        ];
        let shapes = (4..=25).map(|tenths| [1000.0 * tenths as f32 / 10.0, 1000.0]);
        for size in handhelds.into_iter().chain(shapes) {
            let mut game = Game::new(1);
            game.set_phone(Some(size));
            game.set_touch(false);
            let check = |game: &mut Game, held: Buttons, what: &str| {
                game.update(
                    &Input {
                        held,
                        ..Default::default()
                    },
                    0.016,
                );
                let phone = game.draw().phone.unwrap();
                let shown: Vec<_> = [phone.top, phone.bottom].into_iter().flatten().collect();
                assert_eq!(shown.len(), 1, "{size:?} {what}: one screen");
                assert_eq!(shown[0], [0.0, 0.0, size[0], size[1]], "{size:?} {what}");
            };
            check(&mut game, Buttons::NONE, "title");
            settings_row(&mut game, 0);
            check(&mut game, Buttons::NONE, "settings");
            press(&mut game, Buttons::B);
            for _ in 0..2 {
                press(&mut game, Buttons::UP);
            }
            press(&mut game, Buttons::A);
            press(&mut game, Buttons::A);
            assert!(matches!(game.state, State::Harvest(_)), "{size:?}: a run");
            check(&mut game, Buttons::NONE, "run");
            for (held, what) in [
                (Buttons::L1, "map"),
                (Buttons::L2, "grenade aim"),
                (Buttons::R1, "quick throw"),
            ] {
                check(&mut game, held, what);
                check(&mut game, Buttons::NONE, what);
            }
            press(&mut game, Buttons::START);
            check(&mut game, Buttons::NONE, "pause");
        }
    }

    #[test]
    fn a_wide_windows_menus_have_the_night_from_edge_to_edge_and_their_rows_in_the_middle() {
        for size in [[5120.0, 1440.0], [1920.0, 1080.0], [720.0, 1280.0]] {
            let mut game = Game::new(1);
            game.set_phone(Some(size));
            game.set_touch(false);
            settings_row(&mut game, 0);
            let f = game.draw_at(1.0);
            let [w, h] = fit(size);
            assert_eq!(f.bottom.size, Some([w, h]), "{size:?}");
            let covers = |s: &Shape| {
                matches!(s, Shape::Rect { x, y, w: rw, h: rh, .. }
                    if *x == 0.0 && *y == 0.0 && *rw == w && *rh == h)
            };
            assert!(f.bottom.shapes.iter().any(covers), "{size:?}");
            let title = f.bottom.shapes.iter().find_map(|s| match s {
                Shape::Text { text, x, .. } if text == "Settings" => Some(*x),
                _ => None,
            });
            assert!(title.is_some_and(|x| (x - w / 2.0).abs() < 0.1), "{size:?}");
        }
    }

    #[test]
    fn the_pause_menu_offers_taps_only_where_the_screen_takes_them() {
        for (touch, taps) in [(false, false), (true, true)] {
            let mut game = Game::new(1);
            game.set_phone(Some([640.0, 480.0]));
            game.set_touch(touch);
            press(&mut game, Buttons::A);
            press(&mut game, Buttons::A);
            press(&mut game, Buttons::START);
            let f = game.draw();
            let shown = f.top.shapes.iter().chain(&f.bottom.shapes).any(
                |s| matches!(s, Shape::Text { text, .. } if text.to_lowercase().contains("tap")),
            );
            assert_eq!(shown, taps, "touch {touch}");
        }
    }

    #[test]
    fn the_hints_name_the_buttons_of_the_pad_last_used() {
        let mut game = Game::new(1);
        game.set_phone(Some([640.0, 480.0]));
        game.set_touch(false);
        let texts = |game: &Game| {
            let f = game.draw();
            f.top
                .shapes
                .iter()
                .chain(&f.bottom.shapes)
                .filter_map(|s| {
                    if let Shape::Text { text, .. } = s {
                        Some(text.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(
            texts(&game).contains("L1: map.") && texts(&game).contains("B: turn around."),
            "{}",
            texts(&game)
        );
        for (family, map, turn) in [
            (PadFamily::Xbox, "LB: map.", "A: turn around."),
            (PadFamily::PlayStation, "L1: map.", "Cross: turn around."),
            (PadFamily::Keyboard, "Tab: map.", "R: turn around."),
        ] {
            game.set_pad_family(family);
            let shown = texts(&game);
            assert!(
                shown.contains(map) && shown.contains(turn),
                "{family:?}: {shown}"
            );
        }
        game.set_pad_family(PadFamily::Nintendo);
    }

    #[test]
    fn the_title_over_the_picture_names_the_pad_keys_in_type_a_handheld_can_read() {
        let size = [640.0, 480.0];
        let mut game = Game::new(1);
        game.set_phone(Some(size));
        game.set_touch(false);
        let f = game.draw();
        let k = size[1] / SCREEN_H;
        let texts: Vec<_> = f
            .top
            .shapes
            .iter()
            .filter_map(|s| {
                if let Shape::Text { text, size, .. } = s {
                    Some((text.clone(), *size))
                } else {
                    None
                }
            })
            .collect();
        let help: Vec<_> = texts
            .iter()
            .filter(|(t, ..)| t.contains("turn around") || t.contains("L2"))
            .collect();
        assert_eq!(help.len(), 2, "two lines of keys: {texts:?}");
        assert!(
            texts.iter().all(|(t, ..)| !t.contains("Tap")),
            "no taps without touch"
        );
        for (text, px) in help {
            assert!(px * k >= 12.0, "{text}: {} window pixels high", px * k);
        }
    }

    #[test]
    fn a_or_a_tap_on_the_title_starts_a_run_and_back_returns() {
        let mut game = Game::new(1);
        press(&mut game, Buttons::A);
        assert!(
            matches!(game.state, State::Title) && game.page == Page::Setup,
            "Play opens its page"
        );
        press(&mut game, Buttons::A);
        assert!(
            matches!(game.state, State::Harvest(_)),
            "on Start, so A again plays"
        );
        press(&mut game, Buttons::BACK);
        assert!(matches!(game.state, State::Title));
        game.update(
            &Input {
                touch: Some([512.0, menu::ROWS_TOP + menu::ROW_H + 20.0]),
                touch_started: true,
                ..Default::default()
            },
            0.016,
        );
        assert_eq!(game.page, Page::Settings, "a tap on a row opens it");
        press(&mut game, Buttons::B);
        let tap = |game: &mut Game, at: [f32; 2]| {
            game.update(
                &Input {
                    touch: Some(at),
                    touch_started: true,
                    ..Default::default()
                },
                0.016,
            )
        };
        tap(&mut game, [512.0, 60.0]);
        assert_eq!(game.page, Page::Setup);
        tap(&mut game, [100.0, 660.0]);
        assert_eq!(game.page, Page::Main, "its Back goes back");
        tap(&mut game, [512.0, 60.0]);
        tap(&mut game, [700.0, 660.0]);
        assert!(
            matches!(game.state, State::Harvest(_)),
            "and a tap on Start plays"
        );
    }

    #[test]
    fn a_finished_run_records_the_longest_night() {
        let mut game = Game::new(1);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        let mut t = InputTracker::default();
        // Tapping A and X every other frame starts the run and picks each level-up, so the run plays out.
        for i in 0..60 * 60 * 15 {
            let held = if i % 2 == 0 {
                Buttons::A | Buttons::X
            } else {
                Buttons::NONE
            };
            game.update(
                &t.frame(RawInput {
                    held,
                    ..Default::default()
                }),
                1.0 / 60.0,
            );
            if game.save().records(game.save().difficulty).best > 0 {
                break;
            }
        }
        assert!(
            game.save().records(Difficulty::EASY).best > 0,
            "the first run is on Easy"
        );
        assert!(
            game.take_asks().contains(&Ask::Unlock("first_night")),
            "and earns its achievement"
        );
        assert!(game.take_asks().is_empty(), "asked once");
    }

    #[test]
    fn a_loaded_save_asks_for_what_every_difficultys_records_have_earned() {
        let mut game = Game::new(1);
        game.unlock_everything();
        game.load(Save::default());
        assert!(game.take_asks().is_empty(), "a try-out earns nothing");
        let mut played = Save::default();
        for (d, kills) in [(Difficulty::EASY, 60), (Difficulty::HARD, 40)] {
            played.records_mut(d).unwrap().kills = kills;
        }
        game.load(played);
        assert_eq!(
            game.take_asks(),
            [Ask::Unlock("kills_100")],
            "kills add up over difficulties"
        );
    }

    #[test]
    fn volume_keys_step_music_and_effects_together_clamp_beep_and_persist() {
        let mut game = Game::new(1);
        game.load(Save {
            music: 2,
            effects: 8,
            ..Save::default()
        });
        press(&mut game, Buttons::VOL_DOWN);
        assert_eq!((game.save().music, game.save().effects), (1, 7));
        for _ in 0..20 {
            press(&mut game, Buttons::VOL_UP);
        }
        assert_eq!((game.outputs().music, game.outputs().effects), (1.0, 1.0));
        assert_eq!((game.save().music, game.save().effects), (LEVELS, LEVELS));
        assert!(
            game.take_sounds()
                .iter()
                .all(|s| matches!(s, Sfx::MenuMove | Sfx::MenuOpen | Sfx::MenuBack))
        );
    }

    #[test]
    fn closing_the_lid_freezes_the_game_and_turns_the_screens_off() {
        let mut game = Game::new(1);
        let input = Input {
            lid_closed: true,
            pressed: Buttons::START,
            ..Default::default()
        };
        game.update(&input, 0.016);
        assert!(matches!(game.state, State::Title));
        assert_eq!(game.outputs().screens_on, [false; 2]);
    }

    #[test]
    fn every_scene_opens_by_name() {
        let mut game = Game::new(1);
        for name in [
            "title",
            "harvest",
            "single",
            "farm",
            "bench",
            "bench-corn",
            "art",
            "icon",
            "range",
            "hardware",
        ] {
            game.open(Scene::from_name(name).unwrap());
        }
        assert!(matches!(game.state, State::Hardware(_)));
    }

    #[test]
    fn the_range_scene_tries_the_weapon_it_was_given() {
        let mut game = Game::new(1);
        game.set_range(RangeSetup::read("shotgun:2").unwrap());
        game.open(Scene::from_name("range").unwrap());
        let State::Harvest(h) = &game.state else {
            panic!("the range is a run")
        };
        assert!(
            h.summary().starts_with("range shotgun 2"),
            "{}",
            h.summary()
        );
    }

    /// Opens Settings, then its Controls page, from the title.
    fn open_controls(game: &mut Game) {
        settings_row(game, 0);
        let row = game
            .settings_list()
            .iter()
            .position(|&s| s == menu::Setting::Controls)
            .expect("Settings lists Controls");
        for _ in 0..row {
            press(game, Buttons::DOWN);
        }
        press(game, Buttons::A);
        assert!(game.rebind.is_some(), "A opens Controls");
    }

    fn note(game: &Game) -> String {
        let f = game.draw();
        f.bottom
            .shapes
            .iter()
            .filter_map(|s| {
                if let Shape::Text { text, .. } = s {
                    Some(text.clone())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn a_job_moves_to_the_button_pressed_and_swaps_with_the_one_there() {
        let mut game = Game::new(1);
        open_controls(&mut game);
        for _ in 0..3 {
            press(&mut game, Buttons::DOWN);
        }
        assert_eq!(controls::ACTIONS[3].0, Buttons::X);
        press(&mut game, Buttons::A);
        assert!(
            note(&game).contains("Press the button for Pick, aim at barrels"),
            "{}",
            note(&game)
        );
        press(&mut game, Buttons::R1);
        let c = game.save().controls;
        assert_eq!(
            (c.physical(Buttons::X), c.physical(Buttons::R1)),
            (Buttons::R1, Buttons::X)
        );
        assert!(
            note(&game).contains("Swapped with Throw ahead, reroll"),
            "{}",
            note(&game)
        );
        assert_eq!(
            Save::parse(&game.save().to_text()).controls,
            c,
            "the save keeps it"
        );

        for _ in 0..3 {
            press(&mut game, Buttons::UP);
        }
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::R2);
        assert_eq!(
            game.take_screenshot(),
            None,
            "a button pressed to bind does nothing else"
        );
        assert_eq!(game.save().controls.physical(Buttons::Y), Buttons::R2);
    }

    #[test]
    fn the_moved_button_does_the_job_and_default_puts_them_back() {
        let mut game = Game::new(1);
        open_controls(&mut game);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::B);
        assert_eq!(
            game.save().controls.physical(Buttons::A),
            Buttons::B,
            "B chooses now"
        );
        assert_eq!(
            game.escape(),
            Buttons::A,
            "and Esc backs out on the button B moved to"
        );
        press(&mut game, Buttons::B);
        assert!(
            game.rebind.as_ref().is_some_and(|r| r.waiting()),
            "the pad's B chose the row instead of leaving"
        );
        press(&mut game, Buttons::B);
        press(&mut game, Buttons::UP);
        press(&mut game, Buttons::UP);
        press(&mut game, Buttons::B);
        assert!(game.save().controls.is_default(), "the Default row");
        press(&mut game, Buttons::B);
        assert!(
            game.rebind.is_none() && game.page == Page::Settings,
            "B leaves Controls for Settings"
        );
    }

    #[test]
    fn a_tap_waits_for_a_button_and_another_tap_gives_up() {
        let mut game = Game::new(1);
        open_controls(&mut game);
        let [x, y, w, h] = menu::control_row(2);
        let at = [x + w / 2.0, y + h / 2.0];
        let tap = |game: &mut Game| {
            game.update(
                &Input {
                    touch: Some(at),
                    touch_started: true,
                    ..Default::default()
                },
                0.016,
            )
        };
        tap(&mut game);
        assert!(game.rebind.as_ref().is_some_and(|r| r.waiting()));
        tap(&mut game);
        assert!(
            game.rebind.as_ref().is_some_and(|r| !r.waiting()) && game.save().controls.is_default()
        );
    }

    /// Opens Settings from the title and moves to its `row`.
    fn settings_row(game: &mut Game, row: usize) {
        for _ in 0..2 {
            press(game, Buttons::DOWN);
        }
        press(game, Buttons::A);
        assert_eq!(game.page, Page::Settings);
        for _ in 0..row {
            press(game, Buttons::DOWN);
        }
    }

    #[test]
    fn reset_takes_two_presses_and_keeps_the_settings() {
        let mut game = Game::new(1);
        let kept = Save {
            music: 2,
            difficulty: Difficulty::HARD,
            ..Save::default()
        };
        let mut played = kept.clone();
        *played.records_mut(Difficulty::HARD).unwrap() = crate::save::Records {
            kills: 900,
            best: 300,
            best_level: 9,
            nights: 4,
            dawns: 1,
            found: 0b110,
            ..Default::default()
        };
        game.load(played);
        settings_row(&mut game, 14);
        press(&mut game, Buttons::A);
        assert_eq!(
            game.save().records(Difficulty::HARD).kills,
            900,
            "one press only asks"
        );
        game.update(&Input::default(), RESET_CONFIRM + 0.1);
        press(&mut game, Buttons::A);
        assert_eq!(
            game.save().records(Difficulty::HARD).kills,
            900,
            "the question times out"
        );
        press(&mut game, Buttons::A);
        assert_eq!(
            *game.save(),
            Save { reset: 1, ..kept },
            "marked so a cloud copy doesn't undo it"
        );
        assert!(game.reset_shown > 0.0, "the title says so");
    }

    #[test]
    fn settings_change_brightness_rumble_and_fps_and_b_goes_back() {
        let mut game = Game::new(1);
        settings_row(&mut game, 0);
        press(&mut game, Buttons::RIGHT);
        assert_eq!(game.save().brightness, [5, 4]);
        for _ in 0..20 {
            press(&mut game, Buttons::LEFT);
        }
        assert_eq!(game.save().brightness[0], 1, "never dark");
        for _ in 0..4 {
            press(&mut game, Buttons::DOWN);
        }
        press(&mut game, Buttons::A);
        assert!(!game.save().rumble);
        game.rumble = 1.0;
        assert!(!game.outputs().rumble, "rumble off keeps the motor still");
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        assert!(game.save().fps);
        press(&mut game, Buttons::B);
        assert_eq!(game.page, Page::Main);
        assert!(matches!(game.state, State::Title));
    }

    #[test]
    fn fullscreen_shows_only_where_the_platform_has_a_window_to_switch() {
        let mut game = Game::new(1);
        let row = |g: &Game| {
            let list = g.settings_list();
            list.iter().position(|&s| s == menu::Setting::Fullscreen)
        };
        assert_eq!(row(&game), None);
        game.set_windowed(true);
        let at = row(&game).expect("the row shows");
        settings_row(&mut game, at);
        assert!(!game.fullscreen());
        press(&mut game, Buttons::A);
        assert!(game.fullscreen());
        assert!(Save::parse(&game.save().to_text()).fullscreen, "kept");
        press(&mut game, Buttons::LEFT);
        assert!(!game.fullscreen());
        assert!(!game.save().to_text().contains("fullscreen"));
    }

    #[test]
    fn the_frame_cap_shows_only_where_the_platform_holds_it_and_changes_by_pad_and_by_tap() {
        let mut game = Game::new(1);
        assert!(!game.settings_list().contains(&menu::Setting::FrameCap));
        game.set_frame_caps(true);
        let at = game
            .settings_list()
            .iter()
            .position(|&s| s == menu::Setting::FrameCap)
            .expect("the row shows");
        settings_row(&mut game, at);
        press(&mut game, Buttons::A);
        assert_eq!(game.save().frame_cap, crate::FrameCap::Thirty);
        press(&mut game, Buttons::LEFT);
        assert_eq!(game.save().frame_cap, crate::FrameCap::Sixty);

        game.draw();
        let list = game.settings_list();
        let [x, y, _, h] = menu::setting_row(at - game.setting_top, list.len().min(10));
        game.update(
            &Input {
                touch: Some([x + 40.0, y + h / 2.0]),
                touch_started: true,
                ..Default::default()
            },
            0.016,
        );
        game.update(&Input::default(), 0.016);
        assert_eq!(
            game.save().frame_cap,
            crate::FrameCap::Thirty,
            "a tap steps it"
        );
        assert_eq!(
            Save::parse(&game.save().to_text()).frame_cap,
            crate::FrameCap::Thirty
        );
    }

    #[test]
    fn music_and_effects_each_change_only_their_own_level_by_pad_and_by_tap() {
        let mut game = Game::new(1);
        let (music, effects) = (game.save().music, game.save().effects);
        let at = game
            .settings_list()
            .iter()
            .position(|&s| s == menu::Setting::Music)
            .unwrap();
        assert_eq!(game.settings_list()[at + 1], menu::Setting::Effects);
        settings_row(&mut game, at);
        press(&mut game, Buttons::RIGHT);
        assert_eq!(
            (game.save().music, game.save().effects),
            (music + 1, effects)
        );
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::LEFT);
        press(&mut game, Buttons::LEFT);
        assert_eq!(
            (game.save().music, game.save().effects),
            (music + 1, effects - 2)
        );

        game.draw();
        let tap = |game: &mut Game, row: usize, x: f32| {
            let n = game.settings_list().len().min(10);
            let [_, y, _, h] = menu::setting_row(row - game.setting_top, n);
            game.update(
                &Input {
                    touch: Some([x, y + h / 2.0]),
                    touch_started: true,
                    ..Default::default()
                },
                0.016,
            );
            game.update(&Input::default(), 0.016);
        };
        tap(&mut game, at, menu::LESS_X);
        tap(&mut game, at + 1, menu::MORE_X);
        assert_eq!(
            (game.save().music, game.save().effects),
            (music, effects - 1)
        );
        let outputs = game.outputs();
        assert_eq!(
            (outputs.music, outputs.effects),
            (
                f32::from(music) / f32::from(LEVELS),
                f32::from(effects - 1) / f32::from(LEVELS)
            )
        );
        let back = Save::parse(&game.save().to_text());
        assert_eq!((back.music, back.effects), (music, effects - 1));
    }

    #[test]
    fn shake_flashes_shapes_and_text_size_change_by_pad_and_by_tap_from_the_title_and_a_run() {
        let row_of = |game: &Game, s: menu::Setting| {
            game.settings_list()
                .iter()
                .position(|&x| x == s)
                .expect("the row shows")
        };
        let mut game = Game::new(1);
        let shake = row_of(&game, menu::Setting::Shake);
        settings_row(&mut game, shake);
        press(&mut game, Buttons::A);
        assert!(!game.save().shake);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::RIGHT);
        assert!(!game.save().flashes);
        press(&mut game, Buttons::DOWN);
        assert!(!game.save().shapes, "off by default");
        press(&mut game, Buttons::A);
        assert!(game.save().shapes);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        assert_eq!(game.save().text, crate::TextSize::Large);
        press(&mut game, Buttons::LEFT);
        assert_eq!(game.save().text, crate::TextSize::Normal);
        let back = Save::parse(&game.save().to_text());
        assert!(!back.shake && !back.flashes && back.shapes);

        game.draw();
        let tap = |game: &mut Game, s: menu::Setting| {
            let list = game.settings_list();
            let first = game.setting_top;
            let at = list.iter().position(|&x| x == s).unwrap();
            let [x, y, _, h] = menu::setting_row(at - first, list.len().min(10));
            let top = game.setting_top;
            game.update(
                &Input {
                    touch: Some([x + 40.0, y + h / 2.0]),
                    touch_started: true,
                    ..Default::default()
                },
                0.016,
            );
            game.update(&Input::default(), 0.016);
            assert_eq!(game.setting_top, top, "a tap on a row shown never scrolls");
        };
        tap(&mut game, menu::Setting::Shake);
        tap(&mut game, menu::Setting::Flashes);
        tap(&mut game, menu::Setting::Shapes);
        tap(&mut game, menu::Setting::TextSize);
        assert!(game.save().shake && game.save().flashes && !game.save().shapes);
        assert_eq!(game.save().text, crate::TextSize::Large);
        press(&mut game, Buttons::B);

        let mut game = Game::new(1);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::START);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        assert_eq!(game.page, Page::Settings);
        for s in [
            menu::Setting::Shake,
            menu::Setting::Flashes,
            menu::Setting::Shapes,
            menu::Setting::TextSize,
        ] {
            game.setting = row_of(&game, s);
            press(&mut game, Buttons::A);
        }
        assert!(!game.save().shake && !game.save().flashes && game.save().shapes);
        assert_eq!(game.save().text, crate::TextSize::Large);
        game.update(&Input::default(), 0.016);
        assert!(
            crate::comfort::get() == crate::comfort::Comfort::of(game.save()),
            "the run draws with them from the next frame"
        );
    }

    /// Every screen a player reads, drawn with `text`: the title, its pages, Settings and Controls, and a run's
    /// HUD, pause menu and level-up cards.
    pub(crate) fn screens_at(text: crate::TextSize) -> Vec<(String, Canvas)> {
        let mut out = Vec::new();
        let mut game = Game::new(1);
        game.load(Save {
            text,
            ..game.save().clone()
        });
        let mut shot = |game: &mut Game, name: &str| {
            game.update(&Input::default(), 0.016);
            let f = game.draw();
            out.push((format!("{name} top"), f.top));
            out.push((format!("{name} bottom"), f.bottom));
        };
        shot(&mut game, "title");
        for page in [
            Page::Settings,
            Page::Enemies,
            Page::Stats,
            Page::History,
            Page::Credits,
            Page::HowTo,
            Page::Setup,
            Page::Share,
            Page::Separate,
            Page::ResetElsewhere,
        ] {
            game.reset_elsewhere = Some(Save::default());
            game.separate = Some(("W".repeat(32), Save::default()));
            game.page = page;
            shot(&mut game, &format!("{page:?}"));
        }
        game.page = Page::Settings;
        game.rebind = Some(menu::Rebind::default());
        shot(&mut game, "controls");
        game.rebind = None;
        game.page = Page::Main;
        game.open(Scene::Harvest);
        for _ in 0..30 {
            game.update(&Input::default(), 0.1);
        }
        shot(&mut game, "run");
        press(&mut game, Buttons::START);
        game.set_metrics_offered(true);
        let shared = game.save.metrics;
        game.save.metrics = Consent::Yes;
        shot(&mut game, "pause");
        press(&mut game, Buttons::Y);
        shot(&mut game, "note");
        press(&mut game, Buttons::A);
        game.typed(&"Oh ho. ".repeat(40));
        shot(&mut game, "note typing");
        game.typed("\r");
        shot(&mut game, "note written");
        for to in [Buttons::UP, Buttons::A] {
            press(&mut game, to);
        }
        shot(&mut game, "note sent");
        press(&mut game, Buttons::B);
        game.save.metrics = shared;
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        shot(&mut game, "run settings");
        press(&mut game, Buttons::B);
        press(&mut game, Buttons::B);
        if let State::Harvest(h) = &mut game.state {
            h.deal_cards_with_rerolls(0);
        }
        shot(&mut game, "cards");
        for won in [true, false] {
            let mut game = Game::new(1);
            game.load(Save {
                text,
                ..game.save().clone()
            });
            game.open(Scene::Harvest);
            for _ in 0..30 {
                game.update(&Input::default(), 0.1);
            }
            if let State::Harvest(h) = &mut game.state {
                h.end_for_test(won, 30.0);
            }
            let f = game.draw();
            out.push((format!("over {won} top"), f.top));
        }
        out
    }

    /// The estimated box of each label left showing on a screen, as left, top, right and bottom, without the line's
    /// leading; what an opaque page drew over is left out.
    pub(crate) fn text_boxes(c: &Canvas) -> Vec<(String, [f32; 4])> {
        let covered = c
            .shapes
            .iter()
            .rposition(|s| {
                matches!(s, Shape::Rect { x, y, w, h, color }
                    if *x <= 0.0 && *y <= 0.0 && *w >= SCREEN_W && *h >= SCREEN_H && color[3] >= 1.0)
            })
            .map_or(0, |i| i + 1);
        c.shapes[covered..]
            .iter()
            .filter_map(|s| match s {
                Shape::Text {
                    text,
                    x,
                    y,
                    size,
                    align,
                    face,
                    ..
                } if !text.trim().is_empty() => {
                    let w = crate::fit::em_in(*face, text) * size;
                    let left = match align {
                        Align::Left => *x,
                        Align::Center => x - w / 2.0,
                        Align::Right => x - w,
                    };
                    let lead = size * 0.15;
                    Some((text.clone(), [left, y + lead, left + w, y + size - lead]))
                }
                _ => None,
            })
            .collect()
    }

    /// Each pair of labels on one screen whose boxes overlap, by screen and the two texts.
    pub(crate) fn overlapping(screens: &[(String, Canvas)]) -> Vec<(String, String, String)> {
        let mut out = Vec::new();
        for (name, c) in screens {
            let boxes = text_boxes(c);
            for (i, (a, p)) in boxes.iter().enumerate() {
                for (b, q) in &boxes[i + 1..] {
                    if p[0] < q[2] && q[0] < p[2] && p[1] < q[3] && q[1] < p[3] {
                        out.push((name.clone(), a.clone(), b.clone()));
                    }
                }
            }
        }
        out
    }

    /// Each label whose estimated box leaves the canvas, by screen and text.
    pub(crate) fn text_outside(screens: &[(String, Canvas)]) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (name, c) in screens {
            for s in &c.shapes {
                let Shape::Text {
                    text,
                    x,
                    y,
                    size,
                    align,
                    face,
                    ..
                } = s
                else {
                    continue;
                };
                let w = crate::fit::em_in(*face, text) * size;
                let left = match align {
                    Align::Left => *x,
                    Align::Center => x - w / 2.0,
                    Align::Right => x - w,
                };
                if left < -1.0
                    || left + w > SCREEN_W + 1.0
                    || *y < -1.0
                    || y + size > SCREEN_H + 1.0
                {
                    out.push((name.clone(), text.clone()));
                }
            }
        }
        out
    }

    #[test]
    fn large_text_grows_every_small_label_and_pushes_none_off_its_screen() {
        let normal = screens_at(crate::TextSize::Normal);
        let large = screens_at(crate::TextSize::Large);
        let smallest = |screens: &[(String, Canvas)]| {
            screens
                .iter()
                .flat_map(|(_, c)| &c.shapes)
                .filter_map(|s| match s {
                    Shape::Text { size, text, .. } if !text.trim().is_empty() => Some(*size),
                    _ => None,
                })
                .fold(f32::MAX, f32::min)
        };
        let was = text_outside(&normal);
        let now: Vec<_> = text_outside(&large)
            .into_iter()
            .filter(|t| !was.contains(t))
            .collect();
        assert!(now.is_empty(), "{now:?}");
        assert!(
            large
                .iter()
                .filter(|(name, _)| name.starts_with("over"))
                .all(|(_, c)| text_boxes(c).iter().any(|(t, _)| t == "Whole run")),
            "the end of a run shows its damage table"
        );
        let crowded = overlapping(&normal);
        let now: Vec<_> = overlapping(&large)
            .into_iter()
            .filter(|t| !crowded.contains(t))
            .collect();
        assert!(now.is_empty(), "labels large text runs together: {now:?}");
        let cut = |screens: &[(String, Canvas)]| {
            screens
                .iter()
                .flat_map(|(_, c)| &c.shapes)
                .filter(|s| matches!(s, Shape::Text { text, .. } if text.ends_with("...")))
                .count()
        };
        assert!(
            cut(&large) <= cut(&normal),
            "large text cuts nothing short that normal shows whole"
        );
        for (n, l) in normal.iter().zip(&large) {
            let (a, b) = (
                smallest(std::slice::from_ref(n)),
                smallest(std::slice::from_ref(l)),
            );
            assert!(b >= a, "{}: {a} -> {b}", n.0);
        }
        let (lo, hi) = (smallest(&normal), smallest(&large));
        assert!(hi > lo, "{lo} -> {hi}");
        assert!(
            hi * 480.0 / SCREEN_H >= 14.0,
            "at least 14 px on a 640x480 screen: {hi}"
        );
        comfort::set(comfort::Comfort::default());
    }

    #[test]
    fn every_row_of_a_long_settings_list_and_of_controls_is_reachable_by_tap_alone() {
        let mut game = Game::new(1);
        game.set_folder("");
        game.packs = vec![data::FoundPack {
            file: "a.pak".into(),
            key: "autumn".into(),
            name: "Autumn".into(),
            item: None,
            on: true,
        }];
        settings_row(&mut game, 0);
        let n = game.settings_list().len();
        assert!(n > 10, "longer than the window: {n}");
        let tap = |game: &mut Game, p: [f32; 2]| {
            game.update(
                &Input {
                    touch: Some(p),
                    touch_started: true,
                    ..Default::default()
                },
                0.016,
            );
            game.update(&Input::default(), 0.016);
        };
        let mid = |r: [f32; 4]| [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0];
        for _ in 0..3 {
            tap(&mut game, mid(menu::PAGE_DOWN));
        }
        assert_eq!(game.setting_top, n - 10, "Down pages to the last window");
        assert_eq!(game.setting, n - 10, "keeping the chosen row's place in it");
        tap(&mut game, mid(menu::setting_row(9, 10)));
        assert_eq!(game.settings_list()[game.setting], menu::Setting::Reset);
        assert!(game.reset_armed > 0.0, "the last row's tap asks to reset");
        game.update(
            &Input {
                hover: Some(mid(menu::setting_row(3, 10))),
                ..Default::default()
            },
            0.016,
        );
        assert_eq!(
            (game.setting, game.setting_top),
            (n - 7, n - 10),
            "pointing at a row shown chooses it without scrolling"
        );
        game.update(
            &Input {
                hover: Some(mid(menu::setting_row(0, 10))),
                ..Default::default()
            },
            0.016,
        );
        game.update(&Input::default(), 0.016);
        assert_eq!((game.setting, game.setting_top), (n - 10, n - 10));
        press(&mut game, Buttons::UP);
        assert_eq!(game.setting_top, n - 11, "Up past the top scrolls by one");
        tap(&mut game, mid(menu::PAGE_DOWN));
        game.setting = n - 1;
        let shown: Vec<String> = game
            .draw()
            .bottom
            .shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert!(shown.iter().any(|t| t == "Reset progress"), "{shown:?}");
        for _ in 0..3 {
            tap(&mut game, mid(menu::PAGE_UP));
        }
        assert_eq!((game.setting_top, game.setting), (0, 9));

        game.setting = game
            .settings_list()
            .iter()
            .position(|&s| s == menu::Setting::Controls)
            .unwrap();
        press(&mut game, Buttons::A);
        assert!(game.rebind.is_some());
        tap(&mut game, mid(menu::PAGE_DOWN));
        tap(&mut game, mid(menu::PAGE_DOWN));
        game.save.controls.bind(Buttons::X, Buttons::R1);
        let [x, y, w, h] = menu::control_row(8);
        tap(&mut game, [x + w / 2.0, y + h / 2.0]);
        assert!(
            game.save().controls.is_default(),
            "the last row, Default, is a tap away"
        );
    }

    #[test]
    fn the_corner_map_row_shows_on_one_screen_and_its_choice_persists() {
        let mut game = Game::new(1);
        assert!(
            !game.settings_list().contains(&menu::Setting::CornerMap),
            "two screens have no corner map"
        );
        game.save.one_screen = true;
        game.page = Page::Settings;
        game.setting = game
            .settings_list()
            .iter()
            .position(|&s| s == menu::Setting::CornerMap)
            .expect("the row");
        press(&mut game, Buttons::A);
        assert!(!game.save.corner_map);
        assert!(!crate::save::Save::parse(&game.save.to_text()).corner_map);
        assert!(
            crate::save::Save::parse("layout=one\n").corner_map,
            "on in an old save"
        );
    }

    #[test]
    fn a_note_from_the_pause_menu_goes_out_with_its_tags_and_only_when_stats_are_shared() {
        let mut game = Game::new(1);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::START);
        press(&mut game, Buttons::Y);
        assert_eq!(game.page, Page::Main, "nothing is shared, so no note");
        game.set_metrics_offered(true);
        game.load(Save {
            metrics: Consent::Yes,
            ..game.save().clone()
        });
        press(&mut game, Buttons::Y);
        assert_eq!(game.page, Page::Note);
        press(&mut game, Buttons::UP);
        press(&mut game, Buttons::A);
        assert!(game.take_asks().is_empty(), "an empty note stays here");
        press(&mut game, Buttons::A);
        assert!(game.wants_text());
        game.typed("Too many crows\r");
        assert!(!game.wants_text());
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        game.draw();
        press(&mut game, Buttons::UP);
        press(&mut game, Buttons::UP);
        press(&mut game, Buttons::A);
        let asks = game.take_asks();
        let [Ask::Note(note)] = asks.as_slice() else {
            panic!("{asks:?}");
        };
        assert_eq!(
            (note.text.as_str(), &*note.tags),
            ("Too many crows", &["fun"][..])
        );
        assert_eq!(
            (note.told.character.as_str(), note.told.night),
            ("farmer", "normal")
        );
        game.draw();
        press(&mut game, Buttons::B);
        assert_eq!(game.page, Page::Main);
        assert!(
            matches!(&game.state, State::Harvest(h) if h.menu_open()),
            "back on the pause menu"
        );
    }

    #[test]
    fn screens_set_to_one_mid_run_darken_the_bottom_screen_and_persist() {
        let mut game = Game::new(1);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        assert_eq!(game.outputs().screens_on, [true; 2]);
        press(&mut game, Buttons::START);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        for _ in 0..6 {
            press(&mut game, Buttons::DOWN);
        }
        assert_eq!(game.settings_list()[game.setting], menu::Setting::Screens);
        press(&mut game, Buttons::A);
        assert!(game.save.one_screen);
        assert!(matches!(&game.state, State::Harvest(h) if h.one_screen()));
        assert_eq!(game.outputs().screens_on, [true, false]);
        assert!(crate::save::Save::parse(&game.save.to_text()).one_screen);
    }

    #[test]
    fn the_pause_menu_opens_settings_over_the_run_without_reset() {
        let mut game = Game::new(1);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::START);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        assert_eq!(game.page, Page::Settings);
        assert_eq!(game.settings_list().len(), 13);
        let t = game.summary();
        game.update(&Input::default(), 1.0);
        assert_eq!(game.summary(), t, "the run stays paused");
        press(&mut game, Buttons::B);
        assert_eq!(game.page, Page::Main);
        assert!(matches!(game.state, State::Harvest(_)));
    }

    #[test]
    fn the_platform_overlay_pauses_play_once_and_leaves_the_menus_and_cards_over_it_alone() {
        let menu_open = |game: &Game| matches!(&game.state, State::Harvest(h) if h.menu_open());
        let mut game = Game::new(1);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        if let State::Harvest(h) = &mut game.state {
            h.deal_cards_with_rerolls(0);
        }
        game.set_overlay(true);
        for _ in 0..5 {
            press(&mut game, Buttons::NONE);
        }
        assert!(matches!(&game.state, State::Harvest(h) if h.choosing() && !h.menu_open()));

        let mut game = Game::new(1);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        game.set_overlay(true);
        for _ in 0..5 {
            press(&mut game, Buttons::NONE);
            assert!(menu_open(&game), "paused, and held open frame after frame");
        }
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        for _ in 0..5 {
            press(&mut game, Buttons::NONE);
        }
        assert_eq!(game.page, Page::Settings);
        press(&mut game, Buttons::B);
        assert!(game.page == Page::Main && menu_open(&game));

        let mut game = Game::new(4);
        game.set_phone(Some([1280.0, 720.0]));
        game.set_players(2);
        game.open(Scene::Harvest);
        game.set_view_rects(vec![[0.0, 0.0, 640.0, 720.0], [640.0, 0.0, 640.0, 720.0]]);
        game.set_overlay(true);
        for _ in 0..5 {
            game.update_all(&[Input::default(), Input::default()], 0.016);
            assert!(menu_open(&game), "a split-screen run pauses and stays so");
        }
    }

    #[test]
    fn the_enemies_page_turns_kinds_off_but_never_the_last() {
        let mut game = Game::new(1);
        settings_row(&mut game, 13);
        press(&mut game, Buttons::A);
        assert_eq!(game.page, Page::Enemies);
        game.draw();
        press(&mut game, Buttons::A);
        assert_eq!(game.save().enemies_off, 0b001);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::RIGHT);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        assert_eq!(game.save().enemies_off, 0b011, "the last kind on stays on");
        assert!(game.take_sounds().contains(&Sfx::Miss));
        let off = Save::parse(&game.save().to_text()).enemies_off;
        assert_eq!(off, 0b011, "and the save keeps them by id");
        press(&mut game, Buttons::B);
        assert_eq!(game.page, Page::Settings);
        press(&mut game, Buttons::B);
        for _ in 0..2 {
            press(&mut game, Buttons::UP);
        }
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        let State::Harvest(h) = &game.state else {
            panic!("a run starts")
        };
        assert_eq!(h.enemies_off(), 0b011, "the run leaves them out");
    }

    #[test]
    fn mod_packs_shows_only_with_packs_and_turns_them_off_from_the_next_start() {
        let mut game = Game::new(1);
        assert!(
            !game.settings_list().contains(&menu::Setting::Mods),
            "no packs, no row"
        );
        let pack = |file: &str, key: &str, on: bool| data::FoundPack {
            file: file.into(),
            key: key.into(),
            name: key.to_uppercase(),
            item: None,
            on,
        };
        game.packs = vec![
            pack("a.pak", "autumn", true),
            pack("b.pak", "thanksgiving", false),
        ];
        game.load(Save {
            mods_off: crate::ModsOff::parse("thanksgiving,gone"),
            ..game.save().clone()
        });
        let row = game
            .settings_list()
            .iter()
            .position(|s| *s == menu::Setting::Mods)
            .expect("the row shows");
        settings_row(&mut game, row);
        press(&mut game, Buttons::A);
        assert_eq!(game.page, Page::Mods);
        game.draw();
        press(&mut game, Buttons::A);
        assert_eq!(
            game.save().mods_off.to_text(),
            "thanksgiving,gone,autumn",
            "an unknown pack stays off"
        );
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::RIGHT);
        assert_eq!(game.save().mods_off.to_text(), "gone,autumn");
        game.draw();
        let [x, y, ..] = menu::setting_row(0, 7);
        game.update(
            &Input {
                touch: Some([x + 40.0, y + 10.0]),
                touch_started: true,
                ..Default::default()
            },
            0.016,
        );
        assert_eq!(
            game.save().mods_off.to_text(),
            "gone",
            "a tap turns it back on"
        );
        assert_eq!(
            Save::parse(&game.save().to_text()).mods_off,
            game.save().mods_off
        );
        press(&mut game, Buttons::B);
        assert_eq!(game.page, Page::Settings);
    }

    #[test]
    fn the_stores_packs_open_its_page_and_offer_a_restart_once_they_change() {
        let mut game = Game::new(1);
        game.set_items_offered(true);
        let row = game
            .settings_list()
            .iter()
            .position(|s| *s == menu::Setting::Mods)
            .expect("the row shows with no packs, to get some");
        settings_row(&mut game, row);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::RIGHT);
        assert!(game.take_asks().is_empty(), "only a press opens the page");
        press(&mut game, Buttons::A);
        assert_eq!(game.take_asks(), [Ask::BrowseItems]);
        game.set_items_changed(true);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        assert_eq!(
            game.take_asks(),
            [Ask::BrowseItems],
            "no restart where the platform has none"
        );
        game.set_restarts(true);
        press(&mut game, Buttons::DOWN);
        assert!(!game.restart_asked());
        press(&mut game, Buttons::A);
        assert!(game.restart_asked());
        game.draw();
    }

    #[test]
    fn the_mod_editor_opens_from_mod_packs_where_the_game_came_with_it() {
        let mut game = Game::new(1);
        let shows = |g: &Game| g.settings_list().contains(&menu::Setting::Mods);
        assert!(!shows(&game));
        game.set_edits_packs(true);
        assert!(shows(&game), "to make a first pack");
        game.page = Page::Mods;
        press(&mut game, Buttons::RIGHT);
        assert!(game.take_asks().is_empty(), "only a press opens it");
        press(&mut game, Buttons::A);
        assert_eq!(game.take_asks(), [Ask::EditPacks]);
        game.draw();
    }

    #[test]
    fn a_pack_is_published_with_the_words_typed_and_its_end_waits_for_the_player() {
        let mut game = Game::new(1);
        game.set_publishes(true);
        game.page = Page::Mods;
        press(&mut game, Buttons::A);
        assert_eq!(game.page, Page::Publish);
        assert_eq!(game.take_publish_ask(), Some(PublishAsk::List));
        game.draw();
        press(&mut game, Buttons::A);
        assert_eq!(game.take_publish_ask(), None, "there is no pack to send");
        let words = PackWords {
            title: "Oak".into(),
            ..PackWords::default()
        };
        let own = |file: &str| OwnPack {
            file: file.into(),
            words: words.clone(),
            published: false,
        };
        game.set_own_packs(vec![own("oak.pak"), own("ash.pak")]);
        press(&mut game, Buttons::RIGHT);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        assert!(game.wants_text());
        game.typed("s of Old\u{8}");
        press(&mut game, Buttons::A);
        game.typed("\r");
        assert!(!game.wants_text());
        for to in [Buttons::DOWN, Buttons::DOWN, Buttons::RIGHT, Buttons::DOWN] {
            press(&mut game, to);
        }
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::RIGHT);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        assert_eq!(game.take_publish_ask(), Some(PublishAsk::Terms));
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        let sent = PackWords {
            title: "Oaks of Ola".into(),
            audience: Audience::Friends,
            mature: true,
            license: License::Cc0,
            ..PackWords::default()
        };
        assert_eq!(
            game.take_publish_ask(),
            Some(PublishAsk::Send("ash.pak".into(), sent))
        );
        game.set_sending(Sending::On(Some(40)));
        press(&mut game, Buttons::B);
        assert_eq!(game.page, Page::Mods, "it carries on without the page");
        game.set_sending(Sending::Hidden);
        press(&mut game, Buttons::A);
        assert_eq!(game.page, Page::Publish);
        assert_eq!(game.take_publish_ask(), None, "the end shows, not the form");
        press(&mut game, Buttons::A);
        assert_eq!(game.take_publish_ask(), Some(PublishAsk::See));
        game.set_sending(Sending::Failed("No.".into()));
        press(&mut game, Buttons::A);
        assert_eq!(
            game.publish.title(),
            "Oaks of Ola",
            "trying again keeps them"
        );
    }

    #[test]
    fn typed_words_start_with_a_capital_as_sentences_do() {
        let mut entry = online_menu::Entry::default();
        for c in "oak. an old one".chars() {
            entry.text.push(c);
            entry.capitalize();
        }
        assert_eq!(entry.text, "Oak. An old one");
    }

    #[test]
    fn game_folder_shows_only_where_the_platform_offers_one_and_asks_it_to_choose() {
        let mut game = Game::new(1);
        assert!(
            !game.settings_list().contains(&menu::Setting::Folder),
            "no folder to choose by default"
        );
        game.set_folder("");
        settings_row(&mut game, 14);
        assert_eq!(game.settings_list()[game.setting], menu::Setting::Folder);
        game.draw();
        press(&mut game, Buttons::A);
        assert!(game.take_folder_request());
        assert!(!game.take_folder_request(), "one press, one picker");
        game.set_folder("Documents/Last Harvest");
        game.draw();
        press(&mut game, Buttons::B);
        for _ in 0..2 {
            press(&mut game, Buttons::UP);
        }
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::START);
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        assert!(
            !game.settings_list().contains(&menu::Setting::Folder),
            "nor over a run"
        );
    }

    #[test]
    fn the_player_row_keeps_the_farmer_when_there_are_no_player_cards() {
        let mut game = Game::new(1);
        game.load(Save {
            how_to_seen: true,
            ..game.save().clone()
        });
        press(&mut game, Buttons::A);
        for _ in 0..3 {
            press(&mut game, Buttons::UP);
        }
        game.draw();
        press(&mut game, Buttons::RIGHT);
        assert_eq!(game.save().player.as_str(), "", "one look to choose from");
        assert!(game.take_sounds().contains(&Sfx::Miss));
        game.load(Save {
            player: save::LookId::new("nobody"),
            ..game.save().clone()
        });
        game.draw();
        press(&mut game, Buttons::START);
        assert!(
            matches!(game.state, State::Harvest(_)),
            "a run with a look that's gone plays as the farmer"
        );
        game.draw();
    }

    #[test]
    fn the_title_walks_each_kind_turned_on_between_the_common_one() {
        let mut game = Game::new(1);
        let names = |g: &Game| g.title_walkers().iter().map(|w| w[0]).collect::<Vec<_>>();
        assert_eq!(
            names(&game),
            [
                art::SKINNY_SIDE[0],
                art::KID_SIDE[0],
                art::SKINNY_SIDE[0],
                art::BIG_SIDE[0],
                art::SKINNY_SIDE[0]
            ]
        );
        game.load(Save {
            enemies_off: 0b010,
            ..game.save().clone()
        });
        assert_eq!(
            names(&game),
            [art::SKINNY_SIDE[0], art::BIG_SIDE[0], art::SKINNY_SIDE[0]],
            "a kind turned off stays off the title"
        );
        game.load(Save {
            enemies_off: 0b100,
            ..game.save().clone()
        });
        assert_eq!(
            names(&game),
            [art::KID_SIDE[0], art::BIG_SIDE[0], art::KID_SIDE[0]],
            "with the common kind off, the last one on fills in"
        );
    }

    #[test]
    fn the_map_row_stays_on_the_random_farm_with_no_maps() {
        let mut game = Game::new(1);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::UP);
        press(&mut game, Buttons::UP);
        for button in [Buttons::A, Buttons::RIGHT, Buttons::LEFT] {
            press(&mut game, button);
            assert_eq!(
                (game.page, game.save.map.as_str()),
                (Page::Setup, ""),
                "it picks, it doesn't open a page"
            );
        }
        game.draw();
        assert!(
            Scene::from_name("bench-100x80") == Some(Scene::Bench([100, 80]))
                && Scene::from_name("bench-1x").is_none()
        );
        assert!(
            Scene::from_name("bench-corn") == Some(Scene::BenchCorn(harvest::MAP_SIZE))
                && Scene::from_name("bench-corn-100x80") == Some(Scene::BenchCorn([100, 80]))
        );
        assert!(Scene::from_name("bench-corn-1x").is_none());
    }

    #[test]
    fn a_bench_reports_its_flow_field_once_timed_by_the_caller() {
        let mut game = Game::new(1);
        assert!(game.bench_report(|_| 0.0).is_none(), "only a bench reports");
        game.open(Scene::Bench([20, 16]));
        let mut ran = false;
        let line = game.bench_report(|work| {
            work();
            ran = true;
            0.01
        });
        assert!(ran);
        let line = line.expect("a bench reports");
        assert!(
            line.starts_with("bench: 20x16 tiles, ")
                && line.ends_with(" props, flow field 0.50 ms"),
            "{line}"
        );
        assert!(game.bench_report(|_| 0.0).is_none(), "and only once");
    }

    pub(crate) fn texts(canvas: &Canvas) -> Vec<String> {
        canvas
            .shapes
            .iter()
            .filter_map(|s| {
                if let Shape::Text { text, .. } = s {
                    Some(text.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn the_first_launch_asks_to_share_play_stats_once_and_only_where_the_platform_collects_them() {
        let mut game = Game::new(1);
        game.load(Save::default());
        press(&mut game, Buttons::DOWN);
        assert_eq!(game.page, Page::Main, "no sink, no question");
        assert!(!game.settings_list().contains(&menu::Setting::Share));
        game.set_metrics_offered(true);
        press(&mut game, Buttons::DOWN);
        assert_eq!(game.page, Page::Share);
        assert!(texts(&game.draw().bottom).contains(&"Share play stats?".to_string()));
        press(&mut game, Buttons::B);
        assert_eq!((game.page, game.save().metrics), (Page::Main, Consent::No));
        press(&mut game, Buttons::DOWN);
        assert_eq!(game.page, Page::Main, "asked once");

        let list = game.settings_list();
        let at = list
            .iter()
            .position(|&s| s == menu::Setting::Share)
            .unwrap();
        game.page = Page::Settings;
        game.open_settings(false);
        game.setting = at;
        press(&mut game, Buttons::A);
        assert_eq!(game.save().metrics, Consent::Yes, "Settings changes it");
        press(&mut game, Buttons::RIGHT);
        assert_eq!(game.save().metrics, Consent::No);

        let mut yes = Game::new(2);
        yes.load(Save::default());
        yes.set_metrics_offered(true);
        press(&mut yes, Buttons::DOWN);
        press(&mut yes, Buttons::A);
        assert_eq!((yes.page, yes.save().metrics), (Page::Main, Consent::Yes));
    }

    #[test]
    fn where_play_stats_are_on_by_default_the_first_launch_says_so_and_only_settings_turns_them_off()
     {
        let mut game = Game::new(1);
        game.load(Save::default());
        game.set_metrics_offered(true);
        game.set_metrics_on_by_default(true);
        press(&mut game, Buttons::DOWN);
        assert_eq!(game.page, Page::Share);
        let shown = texts(&game.draw().bottom);
        assert!(shown.contains(&"Play stats are on".to_string()));
        assert!(shown.iter().any(|t| t.contains(menu::PRIVACY_URL)));
        assert_eq!(
            game.save().metrics,
            Consent::Unasked,
            "nothing goes until the notice is seen"
        );
        press(&mut game, Buttons::B);
        assert_eq!(
            (game.page, game.save().metrics),
            (Page::Share, Consent::Unasked),
            "B doesn't dismiss it"
        );
        press(&mut game, Buttons::A);
        assert_eq!(
            (game.page, game.save().metrics),
            (Page::Main, Consent::Yes),
            "A straight through keeps them on"
        );
        press(&mut game, Buttons::DOWN);
        assert_eq!(game.page, Page::Main, "shown once");

        let at = game
            .settings_list()
            .iter()
            .position(|&s| s == menu::Setting::Share)
            .unwrap();
        game.page = Page::Settings;
        game.open_settings(false);
        game.setting = at;
        press(&mut game, Buttons::A);
        assert_eq!(game.save().metrics, Consent::No, "Settings turns them off");

        let mut off = Game::new(2);
        off.load(Save::default());
        off.set_metrics_offered(true);
        off.set_metrics_on_by_default(true);
        press(&mut off, Buttons::DOWN);
        press(&mut off, Buttons::UP);
        press(&mut off, Buttons::A);
        assert_eq!(
            (off.page, off.save().metrics),
            (Page::Share, Consent::Unasked),
            "the checkbox alone settles nothing"
        );
        assert!(texts(&off.draw().bottom).contains(&"Play stats are off".to_string()));
        press(&mut off, Buttons::A);
        assert!(texts(&off.draw().bottom).contains(&"Play stats are on".to_string()));
        press(&mut off, Buttons::A);
        press(&mut off, Buttons::DOWN);
        press(&mut off, Buttons::A);
        assert_eq!(
            (off.page, off.save().metrics),
            (Page::Main, Consent::No),
            "unchecked, then OK"
        );

        let tap = |game: &mut Game, [x, y, w, h]: [f32; 4]| {
            let input = Input {
                touch: Some([x + w / 2.0, y + h / 2.0]),
                touch_started: true,
                ..Default::default()
            };
            game.update(&input, 0.016);
        };
        let mut tapped = Game::new(3);
        tapped.load(Save::default());
        tapped.set_metrics_offered(true);
        tapped.set_metrics_on_by_default(true);
        press(&mut tapped, Buttons::DOWN);
        tap(&mut tapped, menu::NOTICE_BOX);
        assert_eq!(tapped.save().metrics, Consent::Unasked);
        tap(&mut tapped, menu::NOTICE_OK);
        assert_eq!(
            (tapped.page, tapped.save().metrics),
            (Page::Main, Consent::No)
        );
    }

    #[test]
    fn a_separate_save_is_copied_only_on_a_yes_to_the_account_named_and_nothing_counts_twice() {
        use crate::harvest::{RUN_KIT, Run};
        let run = |kills| Run {
            secs: 400,
            kills,
            level: 5,
            won: false,
            broke: false,
            difficulty: Difficulty::NORMAL,
            dps: 9,
            kit: [None; RUN_KIT],
        };
        let save = |kills: u32, dawns, runs: &[u32]| {
            let mut save = Save::default();
            runs.iter().for_each(|&k| save.record(run(k)));
            let r = save.records_mut(Difficulty::NORMAL).unwrap();
            (r.kills, r.dawns) = (kills, dawns);
            save
        };
        let daily = Some((daily::Day(20_000), daily::Score::default()));
        // The account reset its progress once; the separate save never did.
        let own = Save {
            reset: 1,
            music: 2,
            ..save(100, 1, &[60, 40])
        };
        let other = Save {
            daily,
            ..save(70, 3, &[40, 30])
        };
        let asked = || {
            let mut game = Game::new(1);
            game.load(own.clone());
            assert!(game.offer_progress("Zoë 李", &other));
            press(&mut game, Buttons::A);
            assert_eq!(
                game.page,
                Page::Separate,
                "the press that led here counts for nothing"
            );
            assert_eq!(game.save(), &own);
            game
        };
        let mut no = asked();
        assert!(texts(&no.draw().bottom).iter().any(|t| t.contains("Zoë ?")));
        press(&mut no, Buttons::B);
        assert_eq!(
            (no.page, no.take_progress_answer()),
            (Page::Main, Some(false))
        );
        assert_eq!(no.save(), &own);

        let mut yes = asked();
        press(&mut yes, Buttons::A);
        assert_eq!(
            (yes.page, yes.take_progress_answer()),
            (Page::Main, Some(true))
        );
        let r = yes.save().records(Difficulty::NORMAL);
        assert_eq!((r.kills, r.dawns), (100, 3), "the higher of each");
        let kills: Vec<u32> = yes.save().runs().map(|r| r.kills).collect();
        assert_eq!(kills, [40, 60, 30], "the run in both is there once");
        assert_eq!((yes.save().music, yes.save().reset), (2, 1));
        assert_eq!(yes.save().daily, daily, "a daily night played stays played");
        press(&mut yes, Buttons::DOWN);
        assert_eq!((yes.page, yes.take_progress_answer()), (Page::Main, None));
        assert!(!yes.offer_progress("Zoë", &other), "nothing left to gain");

        for (x, copied) in [(200.0, true), (700.0, false)] {
            let mut tapped = asked();
            tapped.update(
                &Input {
                    touch: Some([x, 680.0]),
                    touch_started: true,
                    ..Input::default()
                },
                0.016,
            );
            assert_eq!(tapped.take_progress_answer(), Some(copied));
        }
    }

    #[test]
    fn the_first_play_shows_how_to_play_then_plays_and_never_again() {
        let mut game = Game::new(1);
        game.load(Save::default());
        press(&mut game, Buttons::A);
        assert_eq!(game.page, Page::Setup, "Play sets the night up first");
        press(&mut game, Buttons::A);
        assert!(
            matches!(game.state, State::Title) && game.page == Page::HowTo,
            "a new save's first Start explains first"
        );
        assert!(texts(&game.draw().bottom).contains(&"A: Play".to_string()));
        press(&mut game, Buttons::A);
        assert!(matches!(game.state, State::Harvest(_)), "then plays");
        assert!(game.save().how_to_seen);
        press(&mut game, Buttons::BACK);
        assert_eq!(game.page, Page::Main, "a night left goes back to the menu");
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        assert!(
            matches!(game.state, State::Harvest(_)),
            "not again this session"
        );
        let mut next = Game::new(2);
        next.load(Save::parse(&game.save().to_text()));
        press(&mut next, Buttons::A);
        press(&mut next, Buttons::A);
        assert!(
            matches!(next.state, State::Harvest(_)),
            "nor from the saved file"
        );
        let mut old = Game::new(3);
        old.load(Save::parse("nights=3\n"));
        press(&mut old, Buttons::A);
        press(&mut old, Buttons::A);
        assert!(
            matches!(old.state, State::Harvest(_)),
            "nor for a save from before it that has played"
        );
    }

    #[test]
    fn b_leaves_the_first_how_to_play_for_the_menu_and_it_counts_as_seen() {
        let mut game = Game::new(1);
        game.load(Save::default());
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::B);
        assert!(
            matches!(game.state, State::Title)
                && game.page == Page::Setup
                && game.save().how_to_seen,
            "back on Play's page"
        );
        press(&mut game, Buttons::A);
        assert!(matches!(game.state, State::Harvest(_)));
    }

    #[test]
    fn how_to_play_opens_from_the_title_and_any_button_or_a_tap_closes_it() {
        for close in [
            Some(Buttons::A),
            Some(Buttons::B),
            Some(Buttons::START),
            None,
        ] {
            let mut game = Game::new(1);
            game.load(Save {
                how_to_seen: true,
                ..Save::default()
            });
            press(&mut game, Buttons::DOWN);
            press(&mut game, Buttons::A);
            assert_eq!(game.page, Page::HowTo);
            let shown = texts(&game.draw().bottom);
            assert!(
                shown.contains(&"How to play".to_string())
                    && shown.contains(&"B: Back".to_string()),
                "{shown:?}"
            );
            match close {
                Some(b) => press(&mut game, b),
                None => game.update(
                    &Input {
                        touch: Some([512.0, 300.0]),
                        touch_started: true,
                        ..Default::default()
                    },
                    0.016,
                ),
            }
            assert!(
                matches!(game.state, State::Title) && game.page == Page::Main,
                "{close:?} goes back to the menu, not into a run"
            );
        }
    }

    #[test]
    fn how_to_play_names_the_buttons_of_the_pad_in_hand() {
        let mut game = Game::new(1);
        game.set_pad_family(PadFamily::Xbox);
        game.page = Page::HowTo;
        game.how_to_then_play = true;
        let page = texts(&game.draw().bottom).join(" ");
        assert!(page.contains("X / B: turn"), "{page}");
        assert!(page.contains("LB: banish"), "{page}");
        assert!(page.contains("A: Play"), "{page}");
        assert!(!page.contains("L1"), "{page}");
        game.set_pad_family(PadFamily::Nintendo);
        let page = texts(&game.draw().bottom).join(" ");
        assert!(page.contains("Y / A: turn") && page.contains("A: Play"));
    }

    #[test]
    fn how_to_play_fits_every_layout_and_names_its_keys() {
        let layouts: [(&str, Option<[f32; 2]>, bool, bool); 5] = [
            ("two screens", None, false, true),
            ("one screen", None, true, true),
            ("phone, touch", Some([2400.0, 1080.0]), false, true),
            ("phone, pad grenades", Some([2400.0, 1080.0]), false, false),
            ("muOS", Some([640.0, 480.0]), false, true),
        ];
        for (what, phone, one_screen, touch_grenades) in layouts {
            let mut game = Game::new(1);
            game.set_phone(phone);
            game.set_touch(what != "muOS");
            game.load(Save {
                one_screen,
                touch_grenades,
                how_to_seen: true,
                ..Save::default()
            });
            game.page = Page::HowTo;
            let lines = game.how_to_lines().map(|l| l.1);
            let all = lines.join(" ");
            for line in &lines {
                let wrapped = menu::wrapped(line, menu::HOW_TO_SIZE, menu::HOW_TO_ROOM, 2);
                assert!(
                    wrapped.iter().all(|l| !menu::fitted(
                        l,
                        menu::HOW_TO_SIZE,
                        menu::HOW_TO_ROOM,
                        menu::HOW_TO_SIZE
                    )
                    .0
                    .ends_with("...")),
                    "{what}: {wrapped:?}"
                );
            }
            assert!(
                all.contains("hearts")
                    && all.contains("Harvester")
                    && all.contains("farmhouse")
                    && all.contains("last seen"),
                "{what}: {all}"
            );
            let (pad, l2) = (all.contains("D-pad"), all.contains("L2"));
            match what {
                "two screens" => assert!(pad && !l2 && all.contains("Tap the map"), "{all}"),
                "one screen" | "muOS" => assert!(pad && l2 && all.contains("L1"), "{what}: {all}"),
                _ => assert!(
                    !pad && all.contains("Drag") && !all.contains("R1"),
                    "{what}: {all}"
                ),
            }
            let f = game.draw();
            let shown: Vec<_> = f
                .phone
                .map(|p| [p.top, p.bottom].into_iter().flatten().count())
                .into_iter()
                .collect();
            assert!(shown.iter().all(|&n| n >= 1), "{what}: the page shows");
            assert!(
                texts(&f.bottom).contains(&"How to play".to_string()),
                "{what}"
            );
        }
    }

    #[test]
    fn stats_and_credits_open_and_close() {
        let mut game = Game::new(1);
        for (downs, page) in [(3, Page::Stats), (1, Page::Credits)] {
            for _ in 0..downs {
                press(&mut game, Buttons::DOWN);
            }
            press(&mut game, Buttons::A);
            assert_eq!(game.page, page);
            game.draw();
            press(&mut game, Buttons::B);
            assert_eq!(game.page, Page::Main);
        }
    }

    #[test]
    fn stats_opens_the_run_history_newest_first_and_b_comes_back() {
        let mut game = Game::new(1);
        game.save.record(harvest::Run {
            secs: 125,
            level: 4,
            difficulty: Difficulty::HARD,
            dps: 37,
            ..Default::default()
        });
        game.save.record(harvest::Run {
            secs: 600,
            level: 9,
            won: true,
            dps: 81,
            ..Default::default()
        });
        for _ in 0..3 {
            press(&mut game, Buttons::DOWN);
        }
        press(&mut game, Buttons::A);
        let text = |game: &Game| {
            game.draw()
                .bottom
                .shapes
                .iter()
                .filter_map(|s| {
                    if let Shape::Text { text, .. } = s {
                        Some(text.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        };
        assert!(
            text(&game).contains(&"81".to_string()),
            "Stats shows the best damage a second"
        );
        press(&mut game, Buttons::A);
        assert_eq!(game.page, Page::History);
        let shown = text(&game);
        let at = |s: &str| {
            shown
                .iter()
                .position(|t| t == s)
                .unwrap_or_else(|| panic!("{s} missing: {shown:?}"))
        };
        assert!(at("Home at dawn") < at("Turned"), "newest first");
        for cell in ["Hard", "2:05", "4", "37", "Easy", "10:00", "9", "81"] {
            at(cell);
        }
        press(&mut game, Buttons::B);
        assert_eq!(game.page, Page::Stats);
        press(&mut game, Buttons::B);
        assert_eq!(game.page, Page::Main);
    }

    #[test]
    fn history_and_stats_pass_over_runs_on_a_difficulty_this_build_doesnt_load() {
        let mut game = Game::new(1);
        let unknown = "run=abyss,won,12,599,90,300,zap_v9:2\n";
        let text = |game: &mut Game, page| {
            game.page = page;
            format!("{:?}", game.draw().bottom.shapes)
        };
        let empty = [Page::Stats, Page::History].map(|p| text(&mut game, p));
        game.load(Save::parse(&unknown.repeat(6)));
        assert_eq!(
            [Page::Stats, Page::History].map(|p| text(&mut game, p)),
            empty
        );
        game.load(Save::parse(&format!(
            "{unknown}run=hard,lost,3,61,40,7,\n{unknown}"
        )));
        let shown = text(&mut game, Page::History);
        assert!(shown.contains("1:01") && !shown.contains("9:59"), "{shown}");
    }

    #[test]
    fn history_shows_each_runs_powerups_five_runs_a_page() {
        let mut game = Game::new(1);
        let pistol = harvest::powerup_index("pistol").unwrap();
        let crows = harvest::powerup_index("crows").unwrap();
        let mut kit = [None; harvest::RUN_KIT];
        kit[0] = Some((pistol as u16, 4));
        kit[1] = Some((crows as u16, 2));
        game.save.record(harvest::Run {
            secs: 61,
            kit,
            ..Default::default()
        });
        for k in 0..6 {
            game.save.record(harvest::Run {
                secs: 100 + k,
                ..Default::default()
            });
        }
        game.page = Page::Stats;
        press(&mut game, Buttons::A);
        let shown = |game: &Game| {
            let f = game.draw();
            let arts: Vec<crate::art::Art> = f
                .bottom
                .shapes
                .iter()
                .filter_map(|s| {
                    if let Shape::Art { art, .. } = s {
                        Some(*art)
                    } else {
                        None
                    }
                })
                .collect();
            let text: Vec<String> = f
                .bottom
                .shapes
                .iter()
                .filter_map(|s| {
                    if let Shape::Text { text, .. } = s {
                        Some(text.clone())
                    } else {
                        None
                    }
                })
                .collect();
            (arts, text)
        };
        let (arts, text) = shown(&game);
        assert!(
            text.contains(&"Page 1 of 2".to_string()) && !text.contains(&"1:01".to_string()),
            "the oldest run is on page two"
        );
        assert!(!arts.contains(&harvest::powerup_icon(pistol)));
        press(&mut game, Buttons::RIGHT);
        let (arts, text) = shown(&game);
        assert!(text.contains(&"1:01".to_string()) && text.contains(&"Page 2 of 2".to_string()));
        assert!(
            arts.contains(&harvest::powerup_icon(pistol))
                && arts.contains(&harvest::powerup_icon(crows)),
            "its powerups as icons"
        );
        assert!(
            text.contains(&"4".to_string()) && text.contains(&"2".to_string()),
            "at their levels"
        );
        press(&mut game, Buttons::RIGHT);
        assert!(
            shown(&game).1.contains(&"Page 1 of 2".to_string()),
            "and round again"
        );
    }

    #[test]
    fn r2_takes_one_screenshot_and_flashes_after_it() {
        let mut game = Game::new(1);
        press(&mut game, Buttons::R2);
        assert_eq!(
            game.take_screenshot(),
            None,
            "a platform that saves no screenshots takes none"
        );
        game.set_captures(true);
        press(&mut game, Buttons::R2);
        assert_eq!(game.take_screenshot(), Some(Capture::Screens));
        assert_eq!(game.take_screenshot(), None, "one press, one shot");
        assert!(game.shot_flash > 0.0);
        press(&mut game, Buttons::R1);
        assert_eq!(game.take_screenshot(), None, "R1 no longer takes one");
        game.open(Scene::Hardware);
        press(&mut game, Buttons::R2);
        assert_eq!(
            game.take_screenshot(),
            None,
            "the hardware check keeps R2 for the motor"
        );
    }

    #[test]
    fn in_a_run_on_either_layout_r2_screenshots_r1_quick_throws_and_no_button_pauses_on_a_map() {
        for one in [false, true] {
            let mut game = Game::new(1);
            game.set_captures(true);
            game.open(Scene::Harvest);
            let State::Harvest(h) = &mut game.state else {
                panic!()
            };
            h.set_one_screen(one);
            press(&mut game, Buttons::R2);
            assert_eq!(
                game.take_screenshot(),
                Some(Capture::Screens),
                "one screen: {one}"
            );
            game.update(
                &Input {
                    held: Buttons::R1,
                    pressed: Buttons::R1,
                    ..Default::default()
                },
                0.016,
            );
            game.update(&Input::default(), 0.016);
            assert!(game.take_screenshot().is_none(), "one screen: {one}");
            assert!(
                matches!(&game.state, State::Harvest(h) if h.grenades_in_the_air() == 1),
                "one screen: {one}: R1 threw"
            );
            let night = |g: &Game| match &g.state {
                State::Harvest(h) => h.night_t(),
                _ => f32::NAN,
            };
            for held in [Buttons::L1, Buttons::R2] {
                let before = night(&game);
                for _ in 0..90 {
                    game.update(
                        &Input {
                            held,
                            ..Default::default()
                        },
                        1.0 / 60.0,
                    );
                }
                assert!(
                    night(&game) > before + 1.0,
                    "one screen: {one}: holding {held:?} never pauses the night"
                );
            }
        }
    }

    #[test]
    fn the_mouse_is_captured_only_while_a_run_plays() {
        let mut game = Game::new(1);
        assert!(!game.mouse_look(), "the title keeps the pointer");
        game.open(Scene::Harvest);
        game.update(&Input::default(), 1.0 / 60.0);
        assert!(game.mouse_look());
        press(&mut game, Buttons::START);
        assert!(!game.mouse_look(), "the pause menu frees it");
    }

    #[test]
    fn hovering_a_title_row_selects_it_once_and_the_wheel_steps_rows() {
        let mut game = Game::new(1);
        let mid = |i: usize| {
            let [x, y, w, h] = menu::main_row(i);
            [x + w / 2.0, y + h / 2.0]
        };
        game.update(
            &Input {
                hover: Some(mid(2)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(game.row, 2);
        press(&mut game, Buttons::UP);
        game.update(
            &Input {
                hover: Some(mid(2)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(
            game.row, 1,
            "a pointer that stays put leaves the keys' choice alone"
        );
        game.update(
            &Input {
                wheel: -1.0,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(game.row, 2);
    }

    #[test]
    fn after_a_click_the_keyboard_hints_name_the_mouse() {
        let mut game = Game::new(1);
        game.set_pad_family(PadFamily::Keyboard);
        assert_eq!(pad::hint("{R1}"), "Space");
        game.mouse_used();
        assert_eq!(
            (pad::hint("{R1}"), pad::hint("{L2}"), pad::hint("{B}")),
            ("Click".into(), "Right-click".into(), "R".into())
        );
        pad::set_mouse(false);
        game.set_pad_family(PadFamily::Nintendo);
    }

    #[test]
    fn mouse_speed_steps_the_turn_per_count() {
        let mut game = Game::new(1);
        let base = game.mouse_turn();
        game.save.mouse = save::MOUSE_DEFAULT + 1;
        assert!(game.mouse_turn() > base);
        game.save.mouse = 1;
        assert!(game.mouse_turn() < base && game.mouse_turn() > 0.0);
    }

    pub(crate) fn in_photo_mode(captures: bool) -> Game {
        let mut game = Game::new(1);
        game.set_captures(captures);
        game.open(Scene::Harvest);
        for b in [Buttons::START, Buttons::DOWN, Buttons::DOWN, Buttons::A] {
            press(&mut game, b);
        }
        assert!(game.in_photo());
        game
    }

    #[test]
    fn a_photo_capture_frame_hides_the_guides_and_every_overlay() {
        let mut game = in_photo_mode(true);
        game.save.fps = true;
        press(&mut game, Buttons::VOL_UP);
        assert!(
            !game.draw().top.shapes.is_empty(),
            "guides, volume and frame rate show while setting up"
        );
        press(&mut game, Buttons::R1);
        let frame = game.draw();
        assert!(
            frame.top.cards.is_some() && frame.top.shapes.is_empty(),
            "the capture is the scene alone"
        );
        assert_eq!(game.take_screenshot(), Some(Capture::Photo));
        assert!(
            !game.draw().top.shapes.is_empty(),
            "and the guides come back after it"
        );
    }

    #[test]
    fn on_a_phone_photo_mode_has_a_named_key_for_each_of_its_buttons_and_only_back_leaves() {
        let size = [2400.0, 1080.0];
        let mut game = in_photo_mode(true);
        game.set_phone(Some(size));
        let (run, photo) = (
            touch::layout(size, true, true, false),
            touch::layout(size, true, true, true),
        );
        let finger = |at: [f32; 2]| {
            let mut touches = [None; MAX_TOUCHES];
            touches[0] = Some(at);
            Input {
                touches,
                ..Default::default()
            }
        };
        let middle = |[x, y, w, h]: touch::Rect| [x + w / 2.0, y + h / 2.0];
        let tap = |game: &mut Game, at: [f32; 2]| {
            game.update(&finger(at), 0.016);
            game.update(&Input::default(), 0.016);
        };
        let help = |game: &Game| {
            game.draw()
                .top
                .shapes
                .iter()
                .filter_map(|s| {
                    if let Shape::Text { text, .. } = s {
                        Some(text.clone())
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        tap(&mut game, middle(run.key(Buttons::B).unwrap()));
        assert!(
            game.in_photo(),
            "where Turn around was leaves photo mode no more"
        );
        assert!(
            help(&game).contains("Setting: choose") && !help(&game).contains("L2"),
            "the guides name the keys: {}",
            help(&game)
        );
        tap(&mut game, middle(photo.key(Buttons::L2).unwrap()));
        tap(&mut game, middle(photo.key(Buttons::R2).unwrap()));
        assert!(help(&game).contains("[Fog: Thick]"), "{}", help(&game));
        let eye = |game: &Game| game.draw().top.cards.unwrap().eye.y;
        let low = eye(&game);
        let height = middle(photo.key(Buttons::L1).unwrap());
        let stick = photo.stick_at();
        let mut both = finger(height);
        both.touches[1] = Some(stick);
        game.update(&both, 0.016);
        both.touches[1] = Some([stick[0], stick[1] - size[1] * 0.2]);
        for _ in 0..30 {
            game.update(&both, 0.016);
        }
        game.update(&Input::default(), 0.016);
        assert!(eye(&game) > low, "Height and the stick raise the camera");
        for _ in 0..4 {
            tap(&mut game, middle(photo.key(Buttons::L2).unwrap()));
        }
        assert!(help(&game).contains("[Place: ahead]"), "{}", help(&game));
        game.update(&finger(stick), 0.016);
        for _ in 0..30 {
            game.update(&finger([stick[0] + size[1] * 0.2, stick[1]]), 0.016);
        }
        game.update(&Input::default(), 0.016);
        assert!(
            !help(&game).contains("[Place: ahead]"),
            "the stick moves the cross"
        );
        tap(&mut game, middle(photo.key(Buttons::X).unwrap()));
        assert!(
            help(&game).contains("[Place: ahead]"),
            "Reset puts it back: {}",
            help(&game)
        );
        assert!(
            game.in_photo() && game.take_screenshot().is_none(),
            "and none of them takes a photo"
        );
        tap(&mut game, middle(photo.key(Buttons::B).unwrap()));
        assert!(!game.in_photo(), "Back leaves");
    }

    /// A game on a night just won, its photos behind the dawn screen.
    pub(crate) fn on_the_night_in_photos(captures: bool) -> Game {
        let mut game = Game::new(1);
        game.set_captures(captures);
        let (h, ..) = harvest::last_stand(true);
        game.state = State::Harvest(Box::new(h));
        press(&mut game, Buttons::NONE);
        assert!(matches!(&game.state, State::Harvest(h) if h.in_reel()));
        game
    }

    #[test]
    fn a_dawn_photo_saves_as_a_photo_without_its_caption() {
        let mut game = on_the_night_in_photos(true);
        assert!(!game.draw().top.shapes.is_empty(), "the caption shows");
        press(&mut game, Buttons::X);
        let frame = game.draw();
        assert!(
            frame.top.cards.is_some() && frame.top.shapes.is_empty(),
            "the capture is the photo alone"
        );
        assert_eq!(game.take_screenshot(), Some(Capture::Photo));
        for _ in 0..90 {
            press(&mut game, Buttons::NONE);
        }
        press(&mut game, Buttons::START);
        assert!(
            matches!(&game.state, State::Harvest(h) if !h.in_reel() && h.night_t() < 1.0),
            "Start still starts the next night"
        );
    }

    #[test]
    fn without_saving_a_dawn_photo_x_hides_its_caption() {
        let mut game = on_the_night_in_photos(false);
        press(&mut game, Buttons::X);
        assert_eq!(game.take_screenshot(), None);
        assert!(game.draw().top.shapes.is_empty());
        press(&mut game, Buttons::X);
        assert!(!game.draw().top.shapes.is_empty());
    }

    #[test]
    fn without_saving_a_photo_r1_hides_the_guides_for_the_players_own_screenshot() {
        let mut game = in_photo_mode(false);
        press(&mut game, Buttons::R1);
        assert_eq!(game.take_screenshot(), None);
        assert!(game.draw().top.shapes.is_empty());
        press(&mut game, Buttons::R1);
        assert!(!game.draw().top.shapes.is_empty());
    }

    #[test]
    fn plays_page_keeps_its_rows_on_the_screen_that_shows_on_every_layout() {
        let layouts: [(&str, Option<[f32; 2]>, bool, bool); 4] = [
            ("two screens", None, true, true),
            ("phone, touch", Some([2400.0, 1080.0]), true, false),
            ("muOS", Some([640.0, 480.0]), false, false),
            ("square", Some([720.0, 720.0]), false, false),
        ];
        for (what, phone, touch, top_shows) in layouts {
            let mut game = Game::new(1);
            game.set_phone(phone);
            game.set_touch(touch);
            press(&mut game, Buttons::A);
            assert_eq!(game.page, Page::Setup, "{what}");
            let f = game.draw();
            let bottom = texts(&f.bottom);
            for want in [
                "Farmer",
                "Map: Random farm",
                Difficulty::EASY.name(),
                "Start",
            ] {
                assert!(
                    bottom.iter().any(|t| t == want),
                    "{what}: {want} in {bottom:?}"
                );
            }
            if let Some(p) = f.phone {
                assert_eq!(
                    (p.top.is_some(), p.bottom.is_some()),
                    (top_shows, true),
                    "{what}"
                );
            }
            assert!(
                texts(&f.top).iter().any(|t| t == "Farmer"),
                "{what}: the card large on top"
            );
        }
    }

    #[test]
    fn plays_page_sets_the_difficulty_and_the_run_uses_it() {
        let mut game = Game::new(1);
        game.load(Save {
            how_to_seen: true,
            ..Save::default()
        });
        assert_eq!(
            game.save().difficulty,
            Difficulty::EASY,
            "a first run starts on Easy"
        );
        press(&mut game, Buttons::A);
        press(&mut game, Buttons::LEFT);
        assert_eq!(
            game.save().difficulty,
            Difficulty::EASY,
            "Left on Start changes nothing"
        );
        press(&mut game, Buttons::UP);
        press(&mut game, Buttons::LEFT);
        press(&mut game, Buttons::LEFT);
        assert_eq!(
            game.save().difficulty,
            Difficulty::STROLL,
            "it stops at the end"
        );
        let tap = |game: &mut Game, x: f32| {
            game.update(
                &Input {
                    touch: Some([x, 520.0]),
                    touch_started: true,
                    ..Default::default()
                },
                0.016,
            )
        };
        for _ in 0..3 {
            tap(&mut game, SCREEN_W - 80.0);
        }
        assert_eq!(game.save().difficulty, Difficulty::HARD);
        tap(&mut game, SCREEN_W / 2.0);
        assert!(
            matches!(game.state, State::Title),
            "a tap on the row doesn't start a run"
        );
        assert!(
            texts(&game.draw().bottom)
                .join(" ")
                .contains(Difficulty::HARD.blurb()),
            "the row says what the difficulty means"
        );
        press(&mut game, Buttons::START);
        assert!(
            game.summary().starts_with("harvest hard "),
            "{}",
            game.summary()
        );
    }
}
