//! Settings and records kept between runs, as `key=value` lines.

use std::collections::{BTreeMap, BTreeSet};

use crate::Difficulty;
use crate::controls::Controls;
use crate::daily::{Day, Score};
use crate::harvest::{
    RUN_KIT, Run, found_from_ids, found_ids, off_from_ids, off_ids, powerup_id, powerup_index,
};
use crate::shares::{Shares, Totals, valid_device};
use crate::strings::{Language, tr};
use crate::tuning::{PRESET_ID_MAX, PRESETS_MAX};

pub const LEVELS: u8 = 10;
pub const MOUSE_DEFAULT: u8 = 5;
/// Runs the history keeps.
pub const HISTORY: usize = 10;
/// Most characters a run's powerups take in its `run=` line.
const KIT_TEXT_MAX: usize = 240;
/// Record slots: room for every difficulty this build loads and as many from a newer build or a mod pack.
pub const RECORD_SLOTS: usize = 2 * PRESETS_MAX;
/// Most counters a record keeps that this build doesn't know.
const KEPT_COUNTERS_MAX: usize = 16;
/// Most found powerups a record keeps that this build doesn't know: as many as one build can have.
const KEPT_FOUND_MAX: usize = 64;
/// Most characters in the name of a counter or powerup this build doesn't know.
const KEPT_NAME_MAX: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Save {
    /// The music, the ambience and the drone under it, in 0..=LEVELS.
    pub music: u8,
    pub effects: u8,
    /// Per-screen brightness in 1..=LEVELS, top first.
    pub brightness: [u8; 2],
    pub rumble: bool,
    /// The frame-rate overlay, which Select also toggles.
    pub fps: bool,
    /// The game fills the screen, on a computer.
    pub fullscreen: bool,
    /// Runs play on the top screen alone.
    pub one_screen: bool,
    /// On one screen, the small map in the corner of the view ahead.
    pub corner_map: bool,
    /// On a phone, holding the grenade button shows the map and a tap throws; else it aims in slowed time.
    pub touch_grenades: bool,
    /// On a phone's screen, whether the on-screen controls show.
    pub touch: TouchControls,
    pub difficulty: Difficulty,
    /// Each difficulty's records and unlocks, by its id; an empty id is a free slot.
    pub records: [(PresetId, Records); RECORD_SLOTS],
    /// How many times progress has been reset; a merge keeps only the progress of the copy reset more often.
    pub reset: u32,
    /// This save's own random id for its share of the totals; a merge never takes the other copy's.
    pub device: Option<String>,
    /// Zombie kinds turned off, kept by id.
    pub enemies_off: u64,
    /// The player's look, by id; the farmer's is empty.
    pub player: LookId,
    /// The hand-made map runs start on, by id; empty for a generated farm.
    pub map: LookId,
    /// The last runs, newest first.
    pub history: [Option<PastRun>; HISTORY],
    /// The how-to-play page has been shown, so the first Play no longer opens it.
    pub how_to_seen: bool,
    /// Which pad button sends each game button.
    pub controls: Controls,
    /// Mouse-look speed in 1..=LEVELS.
    pub mouse: u8,
    /// The online relay's address; empty for `netplay::DEFAULT_RELAY`.
    pub relay: Relay,
    /// The room code this device last hosted, and the one it last joined.
    pub hosted: Option<last_harvest_lobby::RoomCode>,
    pub joined: Option<last_harvest_lobby::RoomCode>,
    /// Mod packs turned off from the next start, by key.
    pub mods_off: ModsOff,
    /// Whether the player shares play stats and crash reports.
    pub metrics: Consent,
    /// Runs ended where the platform shows ads between them.
    pub ad_runs: u32,
    /// Camera shake, recoil and the punch-in on big hits.
    pub shake: bool,
    /// Bright lights from shots and blasts, and the screen-wide flashes of a hit or a screenshot.
    pub flashes: bool,
    /// Shapes and patterns beside the cues that otherwise differ only by color.
    pub shapes: bool,
    pub text: TextSize,
    /// The most frames a second the platform draws, where it offers a cap; the game's step rate stays the same.
    pub frame_cap: FrameCap,
    /// The language chosen in Settings; None follows the device's.
    pub language: Option<Language>,
    /// The best daily run, and its day.
    pub daily: Option<(Day, Score)>,
    /// The data its powerups' and enemies' places are in, so saves of two sets of data never compare equal.
    pub set: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameCap {
    #[default]
    Sixty,
    Thirty,
}

impl FrameCap {
    const ALL: [FrameCap; 2] = [FrameCap::Sixty, FrameCap::Thirty];

    pub fn fps(self) -> u32 {
        match self {
            FrameCap::Sixty => 60,
            FrameCap::Thirty => 30,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FrameCap::Sixty => "60 fps",
            FrameCap::Thirty => "30 fps",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.fps().to_string() == key)
    }

    /// `by` along the caps, wrapping.
    pub fn step(self, by: i32) -> Self {
        Self::ALL[(self as i32 + by).rem_euclid(Self::ALL.len() as i32) as usize]
    }
}

/// How large the game draws its small text; titles keep their size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextSize {
    #[default]
    Normal,
    Large,
}

impl TextSize {
    const ALL: [TextSize; 2] = [TextSize::Normal, TextSize::Large];

    pub fn key(self) -> &'static str {
        match self {
            TextSize::Normal => "normal",
            TextSize::Large => "large",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TextSize::Normal => tr("settings.text_normal"),
            TextSize::Large => tr("settings.text_large"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// `by` along the sizes, wrapping.
    pub fn step(self, by: i32) -> Self {
        Self::ALL[(self as i32 + by).rem_euclid(Self::ALL.len() as i32) as usize]
    }
}

/// The player's answer to sharing play stats and crash reports. Only `Yes` shares anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Consent {
    #[default]
    Unasked,
    Yes,
    No,
}

/// Auto shows the on-screen controls and hides them at gamepad or keyboard input until the next touch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TouchControls {
    #[default]
    Auto,
    On,
    Off,
}

impl TouchControls {
    const ALL: [TouchControls; 3] = [TouchControls::Auto, TouchControls::On, TouchControls::Off];

    pub fn key(self) -> &'static str {
        match self {
            TouchControls::Auto => "auto",
            TouchControls::On => "on",
            TouchControls::Off => "off",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TouchControls::Auto => tr("settings.auto"),
            TouchControls::On => tr("settings.on"),
            TouchControls::Off => tr("settings.off"),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.key() == key)
    }

    /// `by` along Auto, On and Off, wrapping.
    pub fn step(self, by: i32) -> Self {
        Self::ALL[(self as i32 + by).rem_euclid(Self::ALL.len() as i32) as usize]
    }

    /// Whether the controls show on a screen that takes touches.
    pub fn shown(self) -> bool {
        self != TouchControls::Off
    }

    /// Whether gamepad or keyboard input hides them until the next touch.
    pub fn hide_at_other_input(self) -> bool {
        self == TouchControls::Auto
    }
}

pub const RELAY_MAX: usize = 96;

/// The relay's address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relay {
    bytes: [u8; RELAY_MAX],
    len: u8,
}

impl Default for Relay {
    fn default() -> Self {
        Self {
            bytes: [0; RELAY_MAX],
            len: 0,
        }
    }
}

impl Relay {
    /// Printable ASCII with no spaces, cut to `RELAY_MAX`; anything else is left out.
    pub fn new(text: &str) -> Self {
        let mut out = Self::default();
        for b in text
            .bytes()
            .filter(|b| b.is_ascii_graphic())
            .take(RELAY_MAX)
        {
            out.bytes[out.len as usize] = b;
            out.len += 1;
        }
        out
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }
}

pub const MODS_OFF_MAX: usize = 16;
pub const PACK_KEY_MAX: usize = 32;

/// Lowercase letters, digits and `_`; each run of anything else becomes one `-`.
pub fn pack_key(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().flat_map(char::to_lowercase) {
        if out.len() >= PACK_KEY_MAX {
            break;
        }
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// The mod packs turned off, by key.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct ModsOff {
    keys: [[u8; PACK_KEY_MAX]; MODS_OFF_MAX],
    lens: [u8; MODS_OFF_MAX],
}

impl std::fmt::Debug for ModsOff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.keys()).finish()
    }
}

impl ModsOff {
    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for key in text
            .split(',')
            .map(str::trim)
            .filter(|k| !k.is_empty() && pack_key(k) == *k)
        {
            out.push(key);
        }
        out
    }

    fn push(&mut self, key: &str) {
        let Some(at) = self.lens.iter().position(|&l| l == 0) else {
            return;
        };
        if !self.is_off(key) {
            self.keys[at][..key.len()].copy_from_slice(key.as_bytes());
            self.lens[at] = key.len() as u8;
        }
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.keys
            .iter()
            .zip(self.lens)
            .take_while(|(_, l)| *l > 0)
            .map(|(k, l)| std::str::from_utf8(&k[..l as usize]).unwrap_or(""))
    }

    pub fn is_off(&self, key: &str) -> bool {
        self.keys().any(|k| k == key)
    }

    /// With the list full, turning one off drops the first key `gone` accepts; false when there is none.
    pub fn set(&mut self, key: &str, off: bool, gone: impl Fn(&str) -> bool) -> bool {
        let mut kept: Vec<String> = self
            .keys()
            .filter(|k| *k != key)
            .map(String::from)
            .collect();
        if off {
            if kept.len() >= MODS_OFF_MAX {
                let Some(at) = kept.iter().position(|k| gone(k)) else {
                    return false;
                };
                kept.remove(at);
            }
            kept.push(pack_key(key));
        }
        *self = Self::parse(&kept.join(","));
        true
    }

    pub fn to_text(&self) -> String {
        self.keys().collect::<Vec<_>>().join(",")
    }
}

/// The save's `mods_off` keys, read without the game's data, which isn't installed yet when the app needs them.
pub fn mods_off_in(save: &str) -> Vec<String> {
    let line = save
        .lines()
        .filter_map(|l| l.split_once('='))
        .rfind(|(k, _)| k.trim() == "mods_off");
    line.map(|(_, v)| ModsOff::parse(v.trim()).keys().map(String::from).collect())
        .unwrap_or_default()
}

/// A player look's id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LookId {
    bytes: [u8; crate::PLAYER_ID_MAX],
    len: u8,
}

impl LookId {
    /// An id as a player card can have it; anything longer or with other characters is the farmer's.
    pub fn new(id: &str) -> Self {
        let fits = id.len() <= crate::PLAYER_ID_MAX
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        let mut out = Self::default();
        if fits {
            out.bytes[..id.len()].copy_from_slice(id.as_bytes());
            out.len = id.len() as u8;
        }
        out
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }
}

/// A difficulty's id.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PresetId {
    bytes: [u8; PRESET_ID_MAX],
    len: u8,
}

impl PresetId {
    /// An id as `tuning.txt` can have it, else empty.
    pub fn new(id: &str) -> Self {
        let mut out = Self::default();
        if crate::tuning::valid_preset_id(id) {
            out.bytes[..id.len()].copy_from_slice(id.as_bytes());
            out.len = id.len() as u8;
        }
        out
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.len as usize]).unwrap_or("")
    }
}

/// A run in the history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PastRun {
    /// None on a difficulty this build doesn't load.
    run: Option<Run>,
    /// Its `run=` line, with any powerups this build doesn't know.
    line: String,
    /// Every build that wrote it since it was played keeps powerups it doesn't know, so none are missing.
    whole: bool,
}

impl PastRun {
    fn to_text(&self) -> String {
        let whole = if self.whole { "run_kit=whole\n" } else { "" };
        format!("run={}\n{whole}", self.line)
    }

    /// Whether `other` is this run after a build that lacks some of its powerups dropped them.
    fn is_fuller_than(&self, other: &PastRun) -> bool {
        let (Some((mine, held)), Some((theirs, left))) =
            (self.line.rsplit_once(','), other.line.rsplit_once(','))
        else {
            return false;
        };
        let mut held = held.split(' ');
        !other.whole && mine == theirs && left.split_whitespace().all(|w| held.any(|h| h == w))
    }
}

/// What a record holds that this build doesn't know, from a newer build or a mod pack.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    counters: BTreeMap<String, u64>,
    found: BTreeSet<String>,
}

impl Kept {
    /// Keeps the first names in order, so which ones a full list drops doesn't depend on the order they came in.
    fn trim(&mut self) {
        while self.counters.len() > KEPT_COUNTERS_MAX {
            self.counters.pop_last();
        }
        while self.found.len() > KEPT_FOUND_MAX {
            self.found.pop_last();
        }
    }

    fn max(&self, o: &Self) -> Self {
        let mut out = self.clone();
        for (word, &n) in &o.counters {
            let mine = out.counters.entry(word.clone()).or_default();
            *mine = n.max(*mine);
        }
        out.found.extend(o.found.iter().cloned());
        out.trim();
        out
    }
}

fn valid_kept_name(name: &str) -> bool {
    (1..=KEPT_NAME_MAX).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The ids in a `found` list that the book doesn't have.
fn unknown_found(ids: &str) -> BTreeSet<String> {
    ids.split(',')
        .map(str::trim)
        .filter(|id| valid_kept_name(id) && powerup_index(id).is_none())
        .map(String::from)
        .collect()
}

/// What one difficulty's nights have earned: its records, and the counts and finds that unlock powerups.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Records {
    /// Longest night survived, in seconds.
    pub best: u32,
    /// Zombies killed over every run, highest level reached, nights played, nights survived and nights with a level breaker.
    pub kills: u32,
    pub best_level: u32,
    pub nights: u32,
    pub dawns: u32,
    pub breakers: u32,
    pub breaker_dawns: u32,
    /// Powerups taken from a find card, kept by id.
    pub found: u64,
    /// Most damage a second over a whole run.
    pub best_dps: u32,
    pub shares: Shares,
    pub kept: Kept,
}

impl Records {
    fn to_text(&self) -> String {
        let known = found_ids(self.found);
        let found: Vec<&str> = std::iter::once(known.as_str())
            .filter(|ids| !ids.is_empty())
            .chain(self.kept.found.iter().map(String::as_str))
            .collect();
        let counters: String = self
            .kept
            .counters
            .iter()
            .map(|(word, n)| format!(" {word}:{n}"))
            .collect();
        format!(
            "best:{} kills:{} level:{} nights:{} dawns:{} breakers:{} breaker_dawns:{} dps:{} found:{}{counters}",
            self.best,
            self.kills,
            self.best_level,
            self.nights,
            self.dawns,
            self.breakers,
            self.breaker_dawns,
            self.best_dps,
            found.join(",")
        )
    }

    fn totals(&self) -> Totals {
        Totals {
            kills: self.kills,
            nights: self.nights,
            dawns: self.dawns,
            breakers: self.breakers,
            breaker_dawns: self.breaker_dawns,
        }
    }

    fn with_totals(self, t: Totals) -> Self {
        Self {
            kills: t.kills,
            nights: t.nights,
            dawns: t.dawns,
            breakers: t.breakers,
            breaker_dawns: t.breaker_dawns,
            ..self
        }
    }

    /// The best of both, with the totals each earned apart added up.
    fn merged(&self, o: &Records) -> Self {
        let (shares, totals) =
            Shares::merge((&self.shares, self.totals()), (&o.shares, o.totals()));
        Self {
            best: self.best.max(o.best),
            best_level: self.best_level.max(o.best_level),
            found: self.found | o.found,
            best_dps: self.best_dps.max(o.best_dps),
            shares,
            kept: self.kept.max(&o.kept),
            ..Self::default()
        }
        .with_totals(totals)
    }

    /// Numbers that don't read are left at 0, and whole numbers under words it doesn't know are kept.
    fn from_text(text: &str) -> Self {
        let mut r = Self::default();
        for (key, value) in text.split_whitespace().filter_map(|w| w.split_once(':')) {
            let n = || value.parse().unwrap_or(0);
            match key {
                "best" => r.best = n(),
                "kills" => r.kills = n(),
                "level" => r.best_level = n(),
                "nights" => r.nights = n(),
                "dawns" => r.dawns = n(),
                "breakers" => r.breakers = n(),
                "breaker_dawns" => r.breaker_dawns = n(),
                "dps" => r.best_dps = n(),
                "found" => {
                    r.found = found_from_ids(value);
                    r.kept.found = unknown_found(value);
                }
                _ => {
                    if let Ok(n) = value.parse()
                        && valid_kept_name(key)
                    {
                        r.kept.counters.insert(key.to_string(), n);
                    }
                }
            }
        }
        r.kept.trim();
        r
    }
}

impl Default for Save {
    fn default() -> Self {
        Self {
            music: 6,
            effects: 6,
            brightness: [4, 4],
            rumble: true,
            fps: false,
            fullscreen: false,
            one_screen: false,
            corner_map: true,
            touch_grenades: true,
            touch: TouchControls::Auto,
            difficulty: Difficulty::default(),
            records: std::array::from_fn(|_| Default::default()),
            reset: 0,
            device: None,
            enemies_off: 0,
            player: LookId::default(),
            map: LookId::default(),
            history: [const { None }; HISTORY],
            how_to_seen: false,
            controls: Controls::default(),
            mouse: MOUSE_DEFAULT,
            relay: Relay::default(),
            hosted: None,
            joined: None,
            mods_off: ModsOff::default(),
            metrics: Consent::Unasked,
            ad_runs: 0,
            shake: true,
            flashes: true,
            shapes: false,
            text: TextSize::Normal,
            frame_cap: FrameCap::Sixty,
            language: None,
            daily: None,
            set: crate::data::set_number(),
        }
    }
}

impl Save {
    pub fn to_text(&self) -> String {
        let mut controls = if self.controls.is_default() {
            String::new()
        } else {
            format!("controls={}\n", self.controls.key())
        };
        if self.fullscreen {
            controls += "fullscreen=on\n";
        }
        if self.frame_cap != FrameCap::default() {
            controls += &format!("frame_cap={}\n", self.frame_cap.fps());
        }
        if let Some(language) = self.language {
            controls += &format!("language={}\n", language.as_str());
        }
        if self.mouse != MOUSE_DEFAULT {
            controls += &format!("mouse={}\n", self.mouse);
        }
        if self.relay.len > 0 {
            controls += &format!("relay={}\n", self.relay.as_str());
        }
        if !self.mods_off.to_text().is_empty() {
            controls += &format!("mods_off={}\n", self.mods_off.to_text());
        }
        for (key, code) in [("hosted", self.hosted), ("joined", self.joined)] {
            if let Some(code) = code {
                controls += &format!("{key}={code}\n");
            }
        }
        if let Some((day, score)) = self.daily {
            controls += &format!("daily={} {}\n", day.0, score.to_text());
        }
        if self.reset > 0 {
            controls += &format!("reset={}\n", self.reset);
        }
        if let Some(device) = &self.device {
            controls += &format!("device={device}\n");
        }
        match self.metrics {
            Consent::Unasked => {}
            Consent::Yes => controls += "metrics=share\n",
            Consent::No => controls += "metrics=off\n",
        }
        if self.ad_runs > 0 {
            controls += &format!("ad_runs={}\n", self.ad_runs);
        }
        format!(
            "music={}\neffects={}\nbrightness_top={}\nbrightness_bottom={}\nrumble={}\nfps={}\nlayout={}\ncorner_map={}\ngrenades={}\ntouch={}\nshake={}\nflashes={}\nshapes={}\ntext={}\ndifficulty={}\nenemies_off={}\nplayer={}\nmap={}\nhow_to={}\n{controls}{}{}",
            self.music,
            self.effects,
            self.brightness[0],
            self.brightness[1],
            on_off(self.rumble),
            on_off(self.fps),
            if self.one_screen { "one" } else { "two" },
            on_off(self.corner_map),
            if self.touch_grenades { "touch" } else { "pad" },
            self.touch.key(),
            on_off(self.shake),
            on_off(self.flashes),
            on_off(self.shapes),
            self.text.key(),
            self.difficulty.key(),
            off_ids(self.enemies_off),
            self.player.as_str(),
            self.map.as_str(),
            if self.how_to_seen { "seen" } else { "due" },
            self.records
                .iter()
                .filter(|(id, _)| id.len > 0)
                .map(|(id, r)| {
                    let shares = r.shares.to_text(id.as_str());
                    format!("record.{}={}\n{shares}", id.as_str(), r.to_text())
                })
                .collect::<String>(),
            self.history
                .iter()
                .flatten()
                .map(PastRun::to_text)
                .collect::<String>()
        )
    }

    /// Sets `d`'s totals to `now`, noting what this device added.
    pub(crate) fn earn(&mut self, d: Difficulty, now: Totals) {
        let device = self.device.clone();
        if let Some(r) = self.records_mut(d) {
            let was = r.totals();
            if let Some(device) = device {
                r.shares.earn(&device, was, now);
            }
            *r = r.clone().with_totals(now);
        }
    }

    /// Adds a finished run to the history and the best damage a second.
    pub fn record(&mut self, run: Run) {
        if let Some(r) = self.records_mut(run.difficulty) {
            r.best_dps = r.best_dps.max(run.dps);
        }
        self.history.rotate_right(1);
        self.history[0] = Some(PastRun {
            run: Some(run),
            line: run_text(&run),
            whole: true,
        });
    }

    /// The history's runs on difficulties this build loads, newest first.
    pub fn runs(&self) -> impl Iterator<Item = &Run> {
        self.history.iter().flatten().filter_map(|r| r.run.as_ref())
    }

    /// The run records and found powerups wiped, keeping the settings, and marked so a merge doesn't bring them back.
    /// It takes a new device id, so what it earns next adds to its old share if another copy brings that back.
    pub fn without_progress(&self) -> Self {
        Self {
            records: Save::default().records,
            history: Save::default().history,
            reset: self.reset.saturating_add(1),
            device: None,
            ..self.clone()
        }
    }

    /// This save's settings for a night on `picks`' map and player that leaves no trace: no progress, and nothing turned
    /// off.
    pub fn for_trial(&self, picks: &Save) -> Self {
        let fresh = Save::default();
        Self {
            map: picks.map,
            player: picks.player,
            difficulty: picks.difficulty,
            records: fresh.records,
            history: fresh.history,
            daily: fresh.daily,
            reset: fresh.reset,
            device: fresh.device,
            enemies_off: fresh.enemies_off,
            mods_off: fresh.mods_off,
            metrics: fresh.metrics,
            how_to_seen: true,
            ..self.clone()
        }
    }

    /// This save with `other`'s progress folded in, keeping this save's settings: each best the higher of the two, the
    /// totals added up as `shares` tells, found powerups and the how-to page combined, and `other`'s runs that this
    /// history lacks after its own. A copy
    /// reset more often than the other wins outright: its progress replaces the other's. Counters, powerups and runs
    /// this build doesn't know merge the same way, so a counter from a newer build must be one where higher is better.
    /// A run that an older build stripped of powerups is the same run, and keeps the fuller list.
    pub fn with_progress_of(&self, other: &Save) -> Self {
        let mut out = self.clone();
        out.how_to_seen |= other.how_to_seen;
        out.daily = self.daily.max(other.daily);
        match other.reset.cmp(&self.reset) {
            std::cmp::Ordering::Less => return out,
            std::cmp::Ordering::Greater => {
                out.records = other.records.clone();
                out.history = other.history.clone();
                out.reset = other.reset;
                return out;
            }
            std::cmp::Ordering::Equal => {}
        }
        for (id, theirs) in other.records.iter().filter(|(id, _)| id.len > 0) {
            if let Some(r) = out.records_kept(id.as_str()) {
                *r = r.merged(theirs);
                r.shares.trim(self.device.as_deref().unwrap_or_default());
            }
        }
        let mut runs: Vec<PastRun> = self.history.iter().flatten().cloned().collect();
        let mut unmatched: Vec<usize> = (0..runs.len()).collect();
        let mut rest = Vec::new();
        for run in other.history.iter().flatten() {
            match unmatched.iter().position(|&i| runs[i].line == run.line) {
                Some(at) => runs[unmatched.remove(at)].whole |= run.whole,
                None => rest.push(run),
            }
        }
        for run in rest {
            let closest = (0..unmatched.len())
                .filter(|&at| {
                    let mine = &runs[unmatched[at]];
                    mine.is_fuller_than(run) || run.is_fuller_than(mine)
                })
                .min_by_key(|&at| runs[unmatched[at]].line.len().abs_diff(run.line.len()));
            match closest {
                Some(at) => {
                    let mine = &mut runs[unmatched.remove(at)];
                    if run.is_fuller_than(mine) {
                        *mine = run.clone();
                    }
                }
                None => runs.push(run.clone()),
            }
        }
        out.history = Save::default().history;
        for (slot, run) in out.history.iter_mut().zip(runs) {
            *slot = Some(run);
        }
        out
    }

    /// This save with the progress of one kept apart on the same device folded in as `with_progress_of` does, except
    /// that how often each was reset doesn't matter: the two were never copies of each other.
    pub fn with_separate(&self, other: &Save) -> Self {
        self.with_progress_of(&Self {
            reset: self.reset,
            ..other.clone()
        })
    }

    /// `other` was reset since this copy last met it, and merging would clear progress that `other` doesn't have.
    pub fn would_be_reset_by(&self, other: &Save) -> bool {
        other.reset > self.reset
            && self.brought_back(other).progress() != self.with_progress_of(other).progress()
    }

    /// This save's progress kept through `other`'s reset, with what was earned since the reset added.
    pub fn brought_back(&self, other: &Save) -> Self {
        Self {
            reset: other.reset,
            ..self.clone()
        }
        .with_progress_of(other)
    }

    /// The records and runs alone, over default settings.
    pub fn progress(&self) -> Self {
        Self {
            records: self.records.clone(),
            history: self.history.clone(),
            ..Self::default()
        }
    }

    /// What `d`'s nights have earned so far.
    pub fn records(&self, d: Difficulty) -> Records {
        self.records
            .iter()
            .find(|(id, _)| id.as_str() == d.key())
            .map(|(_, r)| r.clone())
            .unwrap_or_default()
    }

    /// `d`'s records to change: its own slot, else a free one, else one whose difficulty isn't loaded.
    pub fn records_mut(&mut self, d: Difficulty) -> Option<&mut Records> {
        self.records_for(d.key(), |id| Difficulty::from_key(id).is_some())
    }

    /// `key`'s records to keep from another copy: a difficulty this build loads may take the slot of one it doesn't,
    /// but one it doesn't load only gets its own slot or a free one.
    fn records_kept(&mut self, key: &str) -> Option<&mut Records> {
        let loaded = |id: &str| Difficulty::from_key(id).is_some();
        if loaded(key) {
            self.records_for(key, loaded)
        } else {
            self.records_for(key, |_| true)
        }
    }

    fn records_for(&mut self, key: &str, loaded: impl Fn(&str) -> bool) -> Option<&mut Records> {
        let at = self
            .records
            .iter()
            .position(|(id, _)| id.as_str() == key)
            .or_else(|| self.records.iter().position(|(id, _)| id.len == 0))
            .or_else(|| self.records.iter().position(|(id, _)| !loaded(id.as_str())))?;
        if self.records[at].0.as_str() != key {
            self.records[at] = (PresetId::new(key), Records::default());
        }
        Some(&mut self.records[at].1)
    }

    /// Unknown keys and bad values fall back to the defaults, so an old or damaged file still loads; a file from
    /// before `how_to` counts it seen once a night has been played.
    pub fn parse(text: &str) -> Self {
        let mut save = Self::default();
        let mut runs = 0;
        let mut last_run = None;
        let mut how_to = None;
        let (mut volume, mut music, mut effects) = (None, None, None);
        let level = |v: &str| v.parse::<u8>().ok().map(|v| v.min(LEVELS));
        let mut shares = Vec::new();
        let (mut legacy, mut any_record) = (Records::default(), false);
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            match key.trim() {
                "volume" => volume = level(value),
                "music" => music = level(value),
                "effects" => effects = level(value),
                "brightness_top" => {
                    save.brightness[0] =
                        value.parse().unwrap_or(save.brightness[0]).clamp(1, LEVELS)
                }
                "brightness_bottom" => {
                    save.brightness[1] =
                        value.parse().unwrap_or(save.brightness[1]).clamp(1, LEVELS)
                }
                "mouse" => save.mouse = value.parse().unwrap_or(save.mouse).clamp(1, LEVELS),
                "rumble" => save.rumble = value == "on",
                "fps" => save.fps = value == "on",
                "fullscreen" => save.fullscreen = value == "on",
                "layout" => save.one_screen = value == "one",
                "corner_map" => save.corner_map = value != "off",
                "grenades" => save.touch_grenades = value != "pad",
                "touch" => save.touch = TouchControls::from_key(value).unwrap_or(save.touch),
                "shake" => save.shake = value != "off",
                "flashes" => save.flashes = value != "off",
                "shapes" => save.shapes = value == "on",
                "text" => save.text = TextSize::from_key(value).unwrap_or(save.text),
                "frame_cap" => save.frame_cap = FrameCap::from_key(value).unwrap_or(save.frame_cap),
                "language" => save.language = Language::new(value),
                "best" => legacy.best = value.parse().unwrap_or(legacy.best),
                "difficulty" => {
                    save.difficulty = Difficulty::from_key(value).unwrap_or(save.difficulty)
                }
                "kills" => legacy.kills = value.parse().unwrap_or(legacy.kills),
                "best_level" => legacy.best_level = value.parse().unwrap_or(legacy.best_level),
                "nights" => legacy.nights = value.parse().unwrap_or(legacy.nights),
                "dawns" => legacy.dawns = value.parse().unwrap_or(legacy.dawns),
                "breakers" => legacy.breakers = value.parse().unwrap_or(legacy.breakers),
                "breaker_dawns" => {
                    legacy.breaker_dawns = value.parse().unwrap_or(legacy.breaker_dawns)
                }
                "found" => {
                    legacy.found = found_from_ids(value);
                    legacy.kept.found = unknown_found(value);
                    legacy.kept.trim();
                }
                "enemies_off" => save.enemies_off = off_from_ids(value),
                "player" => save.player = LookId::new(value),
                "map" => save.map = LookId::new(value),
                "best_dps" => legacy.best_dps = value.parse().unwrap_or(legacy.best_dps),
                key if key.starts_with("record.") => {
                    let id = &key["record.".len()..];
                    if crate::tuning::valid_preset_id(id)
                        && let Some(r) = save.records_kept(id)
                    {
                        *r = Records::from_text(value);
                        any_record = true;
                    }
                }
                key if key.starts_with("share.") => {
                    if let Some((id, device)) = key["share.".len()..].rsplit_once('.') {
                        shares.push((id, device, value));
                    }
                }
                "device" => save.device = valid_device(value).then(|| value.to_string()),
                "how_to" => how_to = Some(value != "due"),
                "controls" => save.controls = Controls::from_key(value).unwrap_or_default(),
                "relay" => save.relay = Relay::new(value),
                "mods_off" => save.mods_off = ModsOff::parse(value),
                "ad_runs" => save.ad_runs = value.parse().unwrap_or(0),
                "metrics" => {
                    save.metrics = match value {
                        "share" => Consent::Yes,
                        "off" => Consent::No,
                        _ => Consent::Unasked,
                    }
                }
                "daily" => {
                    save.daily = value.split_once(' ').and_then(|(day, score)| {
                        Some((Day(day.parse().ok()?), Score::from_text(score)?))
                    })
                }
                "hosted" => save.hosted = last_harvest_lobby::RoomCode::parse(value).ok(),
                "joined" => save.joined = last_harvest_lobby::RoomCode::parse(value).ok(),
                "reset" => save.reset = value.parse().unwrap_or(0),
                "run" => {
                    last_run = None;
                    if runs < HISTORY
                        && let Some(run) = run_from_text(value)
                    {
                        save.history[runs] = Some(run);
                        last_run = Some(runs);
                        runs += 1;
                    }
                }
                "run_kit" => {
                    if let Some(run) = last_run.and_then(|i| save.history[i].as_mut()) {
                        run.whole = value == "whole";
                    }
                }
                _ => {}
            }
        }
        for (id, device, value) in shares {
            let slot = save.records.iter_mut().find(|(key, _)| key.as_str() == id);
            if let Some((_, r)) = slot {
                r.shares.read(device, value);
            }
        }
        for (_, r) in &mut save.records {
            r.shares.trim(save.device.as_deref().unwrap_or_default());
            *r = r.clone().with_totals(r.shares.at_least(r.totals()));
        }
        // A save from before difficulties had their own records earned them on every one it could play.
        if !any_record && legacy != Records::default() {
            for key in ["easy", "normal", "hard"] {
                if let Some(r) = save.records_for(key, |_| true) {
                    *r = legacy.clone();
                }
            }
        }
        save.music = music.or(volume).unwrap_or(save.music);
        save.effects = effects.or(volume).unwrap_or(save.effects);
        save.how_to_seen = how_to.unwrap_or(save.records.iter().any(|(_, r)| r.nights > 0));
        save
    }
}

/// A run as `difficulty,won|lost,level,seconds,damage a second,kills,powerups`, the powerups as `id:level` with
/// spaces between.
fn run_text(r: &Run) -> String {
    let kit = r
        .kit
        .iter()
        .flatten()
        .filter_map(|&(d, l)| Some((powerup_id(d as usize)?, l)));
    run_line(r.difficulty.key(), r, kit)
}

/// `r` as a `run=` line, on `difficulty` and with `held` in place of its own.
fn run_line<'a>(difficulty: &str, r: &Run, held: impl Iterator<Item = (&'a str, u8)>) -> String {
    let mut kit = String::new();
    for (id, level) in held {
        let one = format!("{id}:{level}");
        if kit.len() + one.len() + 1 > KIT_TEXT_MAX {
            break;
        }
        if !kit.is_empty() {
            kit.push(' ');
        }
        kit.push_str(&one);
    }
    format!(
        "{difficulty},{},{},{},{},{},{kit}",
        if r.won { "won" } else { "lost" },
        r.level,
        r.secs,
        r.dps,
        r.kills
    )
}

/// The powerups a `run=` line names that the book still has, at most `RUN_KIT`.
fn kit_from_text(text: &str) -> [Option<(u16, u8)>; RUN_KIT] {
    let mut kit = [None; RUN_KIT];
    let held = text.split_whitespace().filter_map(|w| {
        let (id, level) = w.split_once(':')?;
        Some((powerup_index(id)? as u16, level.parse::<u8>().ok()?))
    });
    for (slot, held) in kit.iter_mut().zip(held) {
        *slot = Some(held);
    }
    kit
}

fn run_from_text(text: &str) -> Option<PastRun> {
    let f: Vec<&str> = text.split(',').map(str::trim).collect();
    let (difficulty, result, level, secs, dps, kills, kit) = match f[..] {
        [a, b, c, d, e, g] => (a, b, c, d, e, g, ""),
        [a, b, c, d, e, g, k] => (a, b, c, d, e, g, k),
        _ => return None,
    };
    let won = match result {
        "won" => true,
        "lost" => false,
        _ => return None,
    };
    let known = Difficulty::from_key(difficulty);
    let run = Run {
        difficulty: known.unwrap_or_default(),
        won,
        level: level.parse().ok()?,
        secs: secs.parse().ok()?,
        dps: dps.parse().ok()?,
        kills: kills.parse().ok()?,
        kit: kit_from_text(kit),
        broke: false,
    };
    let held = kit.split_whitespace().filter_map(|w| {
        let (id, level) = w.split_once(':')?;
        Some((id, level.parse().ok()?))
    });
    crate::tuning::valid_preset_id(difficulty).then(|| PastRun {
        run: known.map(|_| run),
        line: run_line(
            difficulty,
            &run,
            held.filter(|(id, _)| powerup_index(id).is_some() || valid_kept_name(id)),
        ),
        whole: false,
    })
}

fn on_off(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let mut save = Save {
            mouse: 8,
            music: 3,
            effects: 9,
            brightness: [7, 2],
            rumble: false,
            fps: true,
            fullscreen: true,
            one_screen: true,
            corner_map: false,
            touch_grenades: false,
            touch: TouchControls::Off,
            difficulty: Difficulty::HARD,
            enemies_off: 0b10,
            player: LookId::new("jo"),
            map: LookId::new("old_farm"),
            how_to_seen: true,
            controls: Controls::default(),
            relay: Relay::new("wss://relay.example.com"),
            hosted: last_harvest_lobby::RoomCode::parse("ACDEF").ok(),
            joined: last_harvest_lobby::RoomCode::parse("FEDCA").ok(),
            shake: false,
            flashes: false,
            shapes: true,
            text: TextSize::Large,
            frame_cap: FrameCap::Thirty,
            language: Language::new("es"),
            ..Save::default()
        };
        assert!(save.hosted.is_some() && save.joined.is_some());
        *save.records_mut(Difficulty::HARD).unwrap() = Records {
            best: 41,
            kills: 900,
            best_level: 12,
            nights: 7,
            dawns: 1,
            breakers: 3,
            breaker_dawns: 1,
            found: 0b1010_0000_0000,
            ..Records::default()
        };
        *save.records_mut(Difficulty::DEAD).unwrap() = Records {
            kills: 5,
            nights: 1,
            best_dps: 70,
            ..Records::default()
        };
        assert_eq!(Save::parse(&save.to_text()), save);
    }

    #[test]
    fn shake_flashes_and_text_size_round_trip_and_an_old_or_odd_save_keeps_the_defaults() {
        let old = Save::parse("volume=3\nrumble=off\nlayout=one\ncorner_map=off\n");
        assert!(old.shake && old.flashes, "on in a save from before them");
        assert_eq!(old.text, TextSize::Normal);
        assert_eq!(old.music, 3, "and the rest still loads");
        let odd = Save::parse("shake=\nflashes=dim\ntext=huge\n");
        assert!(odd.shake && odd.flashes && odd.text == TextSize::Normal);
        for (shake, flashes, text) in [
            (false, true, TextSize::Normal),
            (true, false, TextSize::Normal),
            (true, true, TextSize::Large),
        ] {
            let save = Save {
                shake,
                flashes,
                text,
                ..Save::default()
            };
            let back = Save::parse(&save.to_text());
            assert_eq!(
                (back.shake, back.flashes, back.text),
                (shake, flashes, text)
            );
        }
        let text = Save::default().to_text();
        assert!(
            text.contains("shake=on\n")
                && text.contains("flashes=on\n")
                && text.contains("text=normal\n"),
            "{text}"
        );
        assert_eq!(TextSize::Normal.step(1), TextSize::Large);
        assert_eq!(TextSize::Normal.step(-1), TextSize::Large, "wraps");
    }

    #[test]
    fn the_daily_best_round_trips_and_a_merge_keeps_the_newer_day_then_the_better_score() {
        assert!(!Save::default().to_text().contains("daily="));
        let best = |day, kills| Save {
            daily: Some((
                Day(day),
                Score {
                    won: false,
                    kills,
                    secs: 300,
                },
            )),
            ..Save::default()
        };
        let save = best(20_424, 80);
        assert_eq!(Save::parse(&save.to_text()).daily, save.daily);
        assert_eq!(Save::parse("daily=20424 1 x 600\n").daily, None);
        assert_eq!(
            best(20_424, 80).with_progress_of(&best(20_424, 90)).daily,
            best(20_424, 90).daily
        );
        assert_eq!(
            best(20_425, 10).with_progress_of(&best(20_424, 90)).daily,
            best(20_425, 10).daily
        );
    }

    #[test]
    fn shapes_for_colors_round_trips_and_stays_off_in_an_old_or_odd_save() {
        assert!(
            !Save::parse("volume=3\nflashes=off\n").shapes,
            "off in a save from before it"
        );
        assert!(!Save::parse("shapes=\n").shapes && !Save::parse("shapes=yes\n").shapes);
        for shapes in [false, true] {
            let save = Save {
                shapes,
                ..Save::default()
            };
            assert_eq!(Save::parse(&save.to_text()).shapes, shapes);
        }
        assert!(Save::default().to_text().contains("shapes=off\n"));
    }

    #[test]
    fn the_frame_cap_round_trips_and_an_old_or_odd_save_keeps_sixty() {
        assert!(
            !Save::default().to_text().contains("frame_cap="),
            "the default writes nothing"
        );
        for cap in [FrameCap::Sixty, FrameCap::Thirty] {
            let save = Save {
                frame_cap: cap,
                fps: true,
                ..Save::default()
            };
            let back = Save::parse(&save.to_text());
            assert_eq!(
                (back.frame_cap, back.fps),
                (cap, true),
                "apart from the FPS overlay"
            );
        }
        assert_eq!(Save::parse("volume=3\n").frame_cap, FrameCap::Sixty);
        assert_eq!(Save::parse("frame_cap=45\n").frame_cap, FrameCap::Sixty);
        assert_eq!(Save::parse("frame_cap=30\n").frame_cap.fps(), 30);
        assert_eq!(FrameCap::Thirty.step(1), FrameCap::Sixty, "wraps");
    }

    #[test]
    fn the_controls_round_trip_and_an_old_or_odd_save_keeps_the_default() {
        let mut save = Save::default();
        assert!(
            !save.to_text().contains("controls="),
            "the default writes nothing"
        );
        save.controls.bind(crate::Buttons::X, crate::Buttons::R1);
        assert!(
            save.to_text()
                .contains("controls=a b r1 y l1 x l2 r2 select start\n"),
            "{}",
            save.to_text()
        );
        assert_eq!(Save::parse(&save.to_text()), save);
        assert_eq!(
            Save::parse("volume=3\nlayout=one").controls,
            Controls::default(),
            "a save from before the setting"
        );
        assert_eq!(
            Save::parse("controls=a a x y l1 r1 l2 r2 select start").controls,
            Controls::default(),
            "a button twice"
        );
    }

    #[test]
    fn a_powerup_the_book_lacks_stays_found_and_a_kind_the_roster_lacks_drops() {
        let (rifle, crows) = (found_from_ids("rifle"), found_from_ids("crows"));
        assert!(rifle.count_ones() == 1 && crows.count_ones() == 1 && rifle != crows);
        let kinds = off_ids(u64::MAX);
        let kind = kinds.rsplit(',').next().unwrap();
        let save = Save::parse(&format!(
            "record.normal=found:rifle,laser_from_v9,crows\nenemies_off=dragon,{kind}"
        ));
        assert_eq!(
            save.records(Difficulty::NORMAL).found,
            rifle | crows,
            "an unknown powerup sets no bit, and every other starts unfound"
        );
        assert_eq!(
            save.enemies_off,
            off_from_ids(kind),
            "an unknown kind is dropped, and every other starts on"
        );
        assert_eq!(save.enemies_off.count_ones(), 1);
        let text = save.to_text();
        assert!(
            text.contains("found:rifle,crows,laser_from_v9\n"),
            "the next save keeps it: {text}"
        );
        assert!(!text.contains("dragon"), "{text}");
        assert_eq!(Save::parse(&text), save);
    }

    #[test]
    fn mods_off_round_trip_keep_unknown_keys_and_read_without_the_data() {
        assert!(
            !Save::default().to_text().contains("mods_off"),
            "nothing off writes nothing"
        );
        let mut save = Save::default();
        assert!(save.mods_off.set("thanksgiving", true, |_| false));
        assert!(save.mods_off.set("my-cards", true, |_| false));
        let text = save.to_text();
        assert!(text.contains("mods_off=thanksgiving,my-cards\n"), "{text}");
        assert_eq!(Save::parse(&text), save);
        assert_eq!(mods_off_in(&text), ["thanksgiving", "my-cards"]);
        assert_eq!(
            Save::parse("mods_off=gone, Bad Key,ok").mods_off.to_text(),
            "gone,ok",
            "an unknown pack stays off; a bad key drops"
        );
        assert!(save.mods_off.set("thanksgiving", false, |_| false));
        assert_eq!(save.mods_off.to_text(), "my-cards");
        assert!(mods_off_in("volume=3").is_empty());
    }

    #[test]
    fn a_full_list_drops_a_pack_no_longer_found_before_refusing() {
        let mut off = ModsOff::default();
        for i in 0..MODS_OFF_MAX {
            assert!(off.set(&format!("p{i}"), true, |_| false));
        }
        assert!(!off.set("new", true, |_| false), "no room and nothing gone");
        assert!(off.set("new", true, |k| k == "p3"));
        assert!(off.is_off("new") && !off.is_off("p3"));
    }

    #[test]
    fn a_pack_key_is_its_name_cut_to_letters_digits_and_dashes() {
        assert_eq!(pack_key("Thanksgiving"), "thanksgiving");
        assert_eq!(
            pack_key("  Night of the Living Dead! "),
            "night-of-the-living-dead"
        );
        assert_eq!(pack_key("my_cards.pak"), "my_cards-pak");
        assert_eq!(pack_key("!!!"), "");
        assert!(pack_key(&"a".repeat(80)).len() <= PACK_KEY_MAX);
    }

    #[test]
    fn the_touch_controls_round_trip_and_an_old_or_odd_save_keeps_auto() {
        for touch in TouchControls::ALL {
            let save = Save {
                touch,
                ..Save::default()
            };
            assert_eq!(Save::parse(&save.to_text()).touch, touch);
        }
        assert_eq!(
            Save::parse("volume=3\nlayout=one").touch,
            TouchControls::Auto,
            "a save from before the setting"
        );
        assert_eq!(Save::parse("touch=sometimes").touch, TouchControls::Auto);
        assert_eq!(TouchControls::Auto.step(-1), TouchControls::Off);
        assert_eq!(TouchControls::Off.step(1), TouchControls::Auto);
    }

    fn run(secs: u32, dps: u32) -> Run {
        Run {
            secs,
            kills: 7,
            level: 3,
            won: secs >= 600,
            difficulty: Difficulty::HARD,
            dps,
            kit: [None; RUN_KIT],
            broke: false,
        }
    }

    fn past(run: Run) -> PastRun {
        PastRun {
            run: Some(run),
            line: run_text(&run),
            whole: false,
        }
    }

    fn recorded(run: Run) -> PastRun {
        PastRun {
            whole: true,
            ..past(run)
        }
    }

    fn holding(pairs: &[(&str, u8)]) -> [Option<(u16, u8)>; RUN_KIT] {
        let mut kit = [None; RUN_KIT];
        for (slot, &(id, level)) in kit.iter_mut().zip(pairs) {
            *slot = Some((powerup_index(id).unwrap() as u16, level));
        }
        kit
    }

    #[test]
    fn merging_takes_the_higher_record_and_every_unlock_and_keeps_this_saves_settings() {
        let mut mine = Save {
            music: 2,
            difficulty: Difficulty::HARD,
            mods_off: ModsOff::parse("old_pack"),
            ..Save::default()
        };
        *mine.records_mut(Difficulty::NORMAL).unwrap() = Records {
            kills: 100,
            nights: 5,
            found: 0b01,
            ..Records::default()
        };
        mine.records_mut(Difficulty::HARD).unwrap().best = 300;
        mine.record(Run {
            broke: true,
            ..run(300, 40)
        });
        let mut theirs = Save {
            music: 9,
            mods_off: ModsOff::parse("new_pack"),
            how_to_seen: true,
            ..Save::default()
        };
        *theirs.records_mut(Difficulty::NORMAL).unwrap() = Records {
            kills: 50,
            nights: 9,
            found: 0b10,
            ..Records::default()
        };
        theirs.records_mut(Difficulty::EASY).unwrap().dawns = 2;
        theirs.record(run(300, 40));
        theirs.record(run(600, 90));

        let merged = mine.with_progress_of(&theirs);
        assert_eq!(
            merged.records(Difficulty::NORMAL),
            Records {
                kills: 100,
                nights: 9,
                found: 0b11,
                ..Records::default()
            }
        );
        assert_eq!(merged.records(Difficulty::HARD).best, 300);
        assert_eq!(merged.records(Difficulty::EASY).dawns, 2);
        assert!(merged.how_to_seen);
        assert_eq!(
            merged.runs().map(|r| r.secs).collect::<Vec<_>>(),
            [300, 600],
            "this save's runs first, then the other's it lacks, once each"
        );
        assert_eq!(
            Save {
                records: mine.records.clone(),
                history: mine.history.clone(),
                how_to_seen: mine.how_to_seen,
                ..merged.clone()
            },
            mine,
            "every setting stays this save's"
        );
        assert_eq!(
            merged.with_progress_of(&theirs),
            merged,
            "merging twice adds nothing"
        );
    }

    #[test]
    fn a_runs_powerups_round_trip_by_id() {
        let mut save = Save::default();
        let kit = holding(&[
            ("pistol", 3),
            ("knife", 1),
            ("crows", 5),
            ("hollow_points", 2),
        ]);
        save.record(Run {
            kit,
            ..run(300, 40)
        });
        let text = save.to_text();
        assert!(
            text.contains("run=hard,lost,3,300,40,7,pistol:3 knife:1 crows:5 hollow_points:2\n"),
            "{text}"
        );
        assert_eq!(Save::parse(&text).runs().next().unwrap().kit, kit);
    }

    #[test]
    fn a_powerup_the_book_no_longer_has_is_skipped_and_the_run_kept() {
        let save =
            Save::parse("run=hard,lost,3,300,40,7,pistol:3 laser_from_v9:4 knife:x crows:5\n");
        assert_eq!(
            save.runs().next().unwrap().kit,
            holding(&[("pistol", 3), ("crows", 5)])
        );
    }

    #[test]
    fn a_full_kit_keeps_its_line_short() {
        let ids: Vec<&str> = (0..40).filter_map(powerup_id).collect();
        let pairs: Vec<(&str, u8)> = ids.iter().map(|&id| (id, 9)).collect();
        let kit = holding(&pairs);
        assert_eq!(
            kit.iter().flatten().count(),
            RUN_KIT,
            "at most RUN_KIT kept"
        );
        let mut save = Save::default();
        save.record(Run {
            kit,
            ..run(300, 40)
        });
        let line = save
            .to_text()
            .lines()
            .find(|l| l.starts_with("run="))
            .unwrap()
            .to_string();
        assert!(line.len() <= KIT_TEXT_MAX + 60, "{line}");
    }

    #[test]
    fn the_history_keeps_the_last_runs_newest_first_and_the_best_damage_a_second() {
        let mut save = Save::default();
        for k in 0..HISTORY as u32 + 2 {
            save.record(run(100 + k, 50 - k));
        }
        assert_eq!(save.records(Difficulty::HARD).best_dps, 50);
        assert_eq!(
            save.history[0],
            Some(recorded(run(
                100 + HISTORY as u32 + 1,
                50 - HISTORY as u32 - 1
            ))),
            "newest first"
        );
        assert_eq!(
            save.history[HISTORY - 1],
            Some(recorded(run(102, 48))),
            "the oldest two dropped"
        );
        save.record(run(600, 90));
        assert_eq!(Save::parse(&save.to_text()), save);
        assert_eq!(save.without_progress().history, Save::default().history);
        assert_eq!(
            save.without_progress().records(Difficulty::HARD).best_dps,
            0
        );
    }

    #[test]
    fn a_save_from_before_the_history_loads_with_none() {
        let old = "volume=3\nbest=320\ndifficulty=hard\nkills=40\nbest_level=6\nnights=4\ndawns=0\nfound=\nplayer=\nmap=\n";
        let save = Save::parse(old);
        let hard = save.records(Difficulty::HARD);
        assert_eq!((save.music, hard.best, hard.best_level), (3, 320, 6));
        assert_eq!((hard.best_dps, save.history), (0, Save::default().history));
    }

    #[test]
    fn an_old_saves_records_and_unlocks_carry_to_easy_normal_and_hard() {
        let old = "difficulty=normal\nbest=320\nkills=40\nbest_level=6\nnights=4\ndawns=1\nbreakers=2\nbreaker_dawns=1\nfound=rifle\nbest_dps=55\n";
        let save = Save::parse(old);
        let want = Records {
            best: 320,
            kills: 40,
            best_level: 6,
            nights: 4,
            dawns: 1,
            breakers: 2,
            breaker_dawns: 1,
            found: found_from_ids("rifle"),
            best_dps: 55,
            ..Records::default()
        };
        for d in [Difficulty::EASY, Difficulty::NORMAL, Difficulty::HARD] {
            assert_eq!(save.records(d), want, "{}", d.key());
        }
        for d in [Difficulty::STROLL, Difficulty::BRUTAL, Difficulty::DEAD] {
            assert_eq!(
                save.records(d),
                Records::default(),
                "{} starts fresh",
                d.key()
            );
        }
        assert!(save.how_to_seen);
        let again = Save::parse(&save.to_text());
        assert_eq!(again, save, "the next save keeps them per difficulty");
        assert!(!save.to_text().contains("\nkills="), "{}", save.to_text());
        assert_eq!(
            Save::parse(&format!("{old}record.hard=kills:3\n")).records(Difficulty::EASY),
            Records::default(),
            "a save with its own records reads only those"
        );
    }

    #[test]
    fn a_difficulty_a_mod_no_longer_adds_keeps_its_records() {
        let save = Save::parse("record.nightmare=kills:12 nights:2\nrecord.Bad-Id=kills:9\n");
        assert!(
            save.to_text()
                .contains("record.nightmare=best:0 kills:12 level:0 nights:2"),
            "{}",
            save.to_text()
        );
        assert!(!save.to_text().contains("Bad-Id"));
    }

    #[test]
    fn a_damaged_history_line_is_dropped_and_the_rest_kept() {
        let save = Save::parse(
            "run=hard,lost,3,100,40,7\nrun=Night-mare,lost,3,100,40,7\nrun=easy,maybe,1,1,1,1\nrun=easy,won,3\nrun=normal,won,9,600,80,12\n",
        );
        assert_eq!(save.history[0], Some(past(run(100, 40))));
        assert_eq!(
            save.history[1],
            Some(past(Run {
                difficulty: Difficulty::NORMAL,
                won: true,
                level: 9,
                secs: 600,
                dps: 80,
                kills: 12,
                kit: [None; RUN_KIT],
                ..Run::default()
            })),
            "a line from before powerups loads with none"
        );
        assert_eq!(save.history[2], None);
    }

    #[test]
    fn how_to_play_round_trips_and_an_old_save_counts_it_seen_once_a_night_was_played() {
        for seen in [false, true] {
            let save = Save {
                how_to_seen: seen,
                ..Save::default()
            };
            assert_eq!(Save::parse(&save.to_text()).how_to_seen, seen);
        }
        assert!(
            !Save::default().how_to_seen && !Save::parse("").how_to_seen,
            "a new player hasn't seen it"
        );
        assert!(
            Save::parse("volume=3\nnights=4\n").how_to_seen,
            "an old save that has played"
        );
        assert!(
            !Save::parse("volume=3\nnights=0\n").how_to_seen,
            "an old save that never played"
        );
        assert!(Save::parse("nights=0\nhow_to=seen\n").how_to_seen);
        assert!(!Save::parse("nights=4\nhow_to=due\n").how_to_seen);
        assert!(
            Save {
                how_to_seen: true,
                ..Save::default()
            }
            .without_progress()
            .how_to_seen,
            "a reset keeps it"
        );
    }

    #[test]
    fn sharing_round_trips_and_anything_unclear_reads_as_unasked_never_yes() {
        for metrics in [Consent::Unasked, Consent::Yes, Consent::No] {
            let save = Save {
                metrics,
                ..Save::default()
            };
            assert_eq!(Save::parse(&save.to_text()).metrics, metrics);
            assert_eq!(save.without_progress().metrics, metrics, "a reset keeps it");
            for cloud in [Consent::Unasked, Consent::Yes, Consent::No] {
                for reset in [0, 1, 2] {
                    let other = Save {
                        metrics: cloud,
                        reset,
                        ..Save::default()
                    };
                    let mine = Save {
                        reset: 1,
                        ..save.clone()
                    };
                    assert_eq!(
                        mine.with_progress_of(&other).metrics,
                        metrics,
                        "consent is per device: a cloud copy never changes it, reset more, less or as often"
                    );
                }
            }
        }
        for text in [
            "",
            "metrics=\n",
            "metrics=on\n",
            "metrics=yes\n",
            "metrics=SHARE\n",
        ] {
            assert_eq!(Save::parse(text).metrics, Consent::Unasked, "{text:?}");
        }
    }

    fn with_kills(mut save: Save, d: Difficulty, kills: u32) -> Save {
        save.records_mut(d).unwrap().kills += kills;
        save.record(run(kills, 1));
        save
    }

    #[test]
    fn the_reset_count_round_trips_and_a_save_from_before_it_reads_as_never_reset() {
        assert_eq!(Save::parse("volume=3\n").reset, 0);
        assert!(!Save::default().to_text().contains("reset="));
        let reset = Save::default().without_progress().without_progress();
        assert_eq!(reset.reset, 2);
        assert_eq!(Save::parse(&reset.to_text()), reset);
        assert_eq!(Save::parse("reset=oops\n").reset, 0);
    }

    #[test]
    fn a_merge_keeps_the_progress_of_the_copy_reset_more_often() {
        let played = with_kills(Save::default(), Difficulty::NORMAL, 100);
        let reset = Save {
            music: 9,
            ..played.without_progress()
        };

        let kept = reset.with_progress_of(&played);
        assert_eq!(
            kept, reset,
            "an older cloud copy doesn't bring the progress back"
        );
        let taken = played.with_progress_of(&reset);
        assert_eq!(
            taken,
            Save {
                music: played.music,
                ..reset.clone()
            },
            "the other device reset since: its progress comes over, this device's settings stay"
        );

        let a = with_kills(reset.clone(), Difficulty::NORMAL, 5);
        let b = with_kills(taken.clone(), Difficulty::HARD, 7);
        let merged = a.with_progress_of(&b);
        assert_eq!(merged.reset, 1);
        assert_eq!(merged.records(Difficulty::NORMAL).kills, 5);
        assert_eq!(merged.records(Difficulty::HARD).kills, 7);
        assert_eq!(merged.history.iter().flatten().count(), 2);
        let other_way = b.with_progress_of(&a);
        for d in [Difficulty::NORMAL, Difficulty::HARD] {
            assert_eq!(
                other_way.records(d),
                merged.records(d),
                "progress after the reset merges either way"
            );
        }

        for (mine, theirs) in [(&reset, &played), (&played, &reset), (&a, &b)] {
            let once = mine.with_progress_of(theirs);
            assert_eq!(
                once.with_progress_of(theirs),
                once,
                "merging twice adds nothing"
            );
        }
    }

    #[test]
    fn a_reset_drops_the_older_copys_records_even_for_difficulties_this_build_doesnt_know() {
        let mut played = Save::parse("record.from_a_newer_build=kills:9\n");
        played = with_kills(played, Difficulty::NORMAL, 3);
        let reset = played.without_progress();
        assert_eq!(
            reset.with_progress_of(&played).records,
            Save::default().records
        );
        assert_eq!(
            played.with_progress_of(&reset).records,
            Save::default().records
        );
    }

    fn ids(save: &Save) -> Vec<&str> {
        save.records
            .iter()
            .map(|(id, _)| id.as_str())
            .filter(|id| !id.is_empty())
            .collect()
    }

    #[test]
    fn records_this_build_doesnt_know_survive_a_round_trip_and_a_merge() {
        let line = "record.from_a_newer_build=best:5 kills:9 level:2 nights:3 dawns:1 breakers:0 breaker_dawns:0 dps:4 found:\n";
        let theirs = Save::parse(line);
        assert!(theirs.to_text().contains(line), "{}", theirs.to_text());
        let mine = with_kills(Save::default(), Difficulty::NORMAL, 4);
        let merged = mine.with_progress_of(&theirs);
        assert!(merged.to_text().contains(line), "{}", merged.to_text());
        assert_eq!(merged.records(Difficulty::NORMAL).kills, 4);
        let mut played = merged;
        played.records_mut(Difficulty::HARD).unwrap().kills = 1;
        assert!(played.to_text().contains(line), "playing keeps it");
    }

    #[test]
    fn more_unknown_difficulties_than_a_build_loads_are_kept_and_known_ones_win_a_full_table() {
        let many = |n: usize| -> String {
            (0..n)
                .map(|i| format!("record.mod_{i}=kills:{}\n", i + 1))
                .collect()
        };
        let cloud = Save::parse(&many(PRESETS_MAX + 4));
        let mine = with_kills(
            with_kills(Save::default(), Difficulty::EASY, 1),
            Difficulty::NORMAL,
            2,
        );
        let merged = mine.with_progress_of(&cloud);
        assert_eq!(
            ids(&merged).len(),
            ids(&mine).len() + PRESETS_MAX + 4,
            "nothing dropped past 16"
        );
        assert_eq!(Save::parse(&merged.to_text()), merged);

        let full = Save::parse(&many(RECORD_SLOTS + 1));
        assert_eq!(ids(&full).len(), RECORD_SLOTS);
        let merged = mine.with_progress_of(&full);
        assert_eq!(merged.records(Difficulty::EASY).kills, 1);
        assert_eq!(merged.records(Difficulty::NORMAL).kills, 2);
        let merged = full.with_progress_of(&mine);
        assert_eq!(
            merged.records(Difficulty::EASY).kills,
            1,
            "a known difficulty takes an unknown one's slot"
        );
        assert_eq!(merged.records(Difficulty::NORMAL).kills, 2);
        assert_eq!(ids(&merged).len(), RECORD_SLOTS);
    }

    const KNOWN: &str = "best:5 kills:9 level:2 nights:3 dawns:1 breakers:0 breaker_dawns:0 dps:4";

    fn record_line(save: &Save, id: &str) -> String {
        let start = format!("record.{id}=");
        let text = save.to_text();
        text.lines()
            .find_map(|l| l.strip_prefix(&start))
            .unwrap_or_default()
            .to_string()
    }

    fn run_lines(save: &Save) -> Vec<String> {
        let text = save.to_text();
        text.lines()
            .filter_map(|l| l.strip_prefix("run="))
            .map(String::from)
            .collect()
    }

    #[test]
    fn a_save_with_nothing_unknown_is_written_byte_for_byte_as_before() {
        let text = "music=3\neffects=6\nbrightness_top=4\nbrightness_bottom=4\nrumble=on\nfps=off\nlayout=two\ncorner_map=on\ngrenades=touch\ntouch=auto\nshake=on\nflashes=on\nshapes=off\ntext=normal\ndifficulty=hard\nenemies_off=\nplayer=\nmap=\nhow_to=seen\nreset=2\nrecord.normal=best:41 kills:900 level:12 nights:7 dawns:1 breakers:3 breaker_dawns:1 dps:80 found:rifle,crows\nrecord.hard=best:0 kills:5 level:0 nights:1 dawns:0 breakers:0 breaker_dawns:0 dps:40 found:\nrun=hard,lost,3,300,40,7,pistol:3 knife:1\nrun=normal,won,9,600,80,12,\n";
        assert_eq!(Save::parse(text).to_text(), text);
    }

    #[test]
    fn counters_this_build_doesnt_know_survive_a_round_trip_and_a_merge_takes_the_higher() {
        let line = format!("{KNOWN} found: fish:12 owls:3");
        let a = Save::parse(&format!("record.normal={line}\n"));
        assert_eq!(record_line(&a, "normal"), line);
        assert_eq!(Save::parse(&a.to_text()), a);

        let b = Save::parse("record.normal=fish:7 owls:8 bats:1 found:\n");
        let merged = a.with_progress_of(&b);
        assert_eq!(
            record_line(&merged, "normal"),
            format!("{KNOWN} found: bats:1 fish:12 owls:8")
        );
        assert_eq!(b.with_progress_of(&a).records, merged.records, "either way");
        assert_eq!(merged.with_progress_of(&b), merged, "and only once");
        assert_eq!(merged.with_progress_of(&a), merged);
        assert_eq!(merged.with_progress_of(&merged), merged);

        let played = with_kills(merged, Difficulty::NORMAL, 1);
        assert!(record_line(&played, "normal").ends_with(" bats:1 fish:12 owls:8"));
    }

    #[test]
    fn powerups_this_build_doesnt_know_stay_found_through_a_round_trip_and_a_merge() {
        let a = Save::parse("record.normal=found:rifle,zap_v9,laser_v9\n");
        let b = Save::parse("record.normal=found:crows,ice_v9,zap_v9\n");
        let merged = a.with_progress_of(&b);
        assert!(
            record_line(&merged, "normal").ends_with(" found:rifle,crows,ice_v9,laser_v9,zap_v9"),
            "{}",
            merged.to_text()
        );
        assert_eq!(b.with_progress_of(&a).records, merged.records);
        assert_eq!(merged.with_progress_of(&b), merged);
        assert_eq!(Save::parse(&merged.to_text()), merged);

        let only = Save::parse("record.normal=found:zap_v9\n");
        assert!(record_line(&only, "normal").ends_with(" found:zap_v9"));
        let old = Save::parse("nights=2\nfound=rifle,zap_v9\n");
        for id in ["easy", "normal", "hard"] {
            assert!(
                record_line(&old, id).ends_with(" found:rifle,zap_v9"),
                "a save from before difficulties had their own records"
            );
        }
    }

    #[test]
    fn runs_on_a_difficulty_this_build_doesnt_load_stay_in_the_history_in_their_place() {
        let lines = [
            "nightmare,won,12,600,90,300,pistol:3 zap_v9:2",
            "hard,lost,3,300,40,7,pistol:3",
            "abyss,lost,2,60,5,1,",
        ];
        let text: String = lines.iter().map(|l| format!("run={l}\n")).collect();
        let mut save = Save::parse(&text);
        assert_eq!(run_lines(&save), lines);
        assert_eq!(Save::parse(&save.to_text()), save);
        assert_eq!(
            save.runs().map(|r| r.secs).collect::<Vec<_>>(),
            [300],
            "only the run it knows is read"
        );
        assert_eq!(save.records, Save::default().records);

        for k in 0..HISTORY as u32 - 2 {
            save.record(run(100 + k, 1));
        }
        assert_eq!(run_lines(&save).len(), HISTORY);
        assert_eq!(
            run_lines(&save)[HISTORY - 2..],
            lines[..2],
            "the oldest leaves first, known or not"
        );
    }

    #[test]
    fn a_merge_keeps_each_sides_unknown_runs_once_within_the_history_limit() {
        let a =
            Save::parse("run=nightmare,won,12,600,90,300,zap_v9:2\nrun=hard,lost,3,300,40,7,\n");
        let b = Save::parse("run=abyss,lost,2,60,5,1,\nrun=nightmare,won,12,600,90,300,zap_v9:2\n");
        let mut merged = a.with_progress_of(&b);
        let want = [
            "nightmare,won,12,600,90,300,zap_v9:2",
            "hard,lost,3,300,40,7,",
            "abyss,lost,2,60,5,1,",
        ];
        assert_eq!(run_lines(&merged), want);
        let sorted = |save: &Save| {
            let mut lines = run_lines(save);
            lines.sort();
            lines
        };
        assert_eq!(sorted(&b.with_progress_of(&a)), sorted(&merged));
        for _ in 0..5 {
            merged = Save::parse(&merged.with_progress_of(&b).to_text());
            merged = Save::parse(&merged.with_progress_of(&a).to_text());
        }
        assert_eq!(run_lines(&merged), want, "syncing again adds nothing");

        let many: String = (0..HISTORY)
            .map(|k| format!("run=abyss,lost,2,{k},5,1,\n"))
            .collect();
        let full = a.with_progress_of(&Save::parse(&many));
        assert_eq!(run_lines(&full).len(), HISTORY);
        assert_eq!(run_lines(&full)[..2], want[..2]);
    }

    /// What a released build that loads no `lost` powerup and no `run_kit` line stores after it syncs `cloud` into
    /// its own runs: it matches runs by their whole text.
    fn old_build_syncs(own: &mut Vec<String>, cloud: &str, lost: &str) -> String {
        let read = |line: &str| {
            let (head, kit) = line.rsplit_once(',').unwrap();
            let kit: Vec<&str> = kit
                .split(' ')
                .filter(|w| w.split(':').next() != Some(lost))
                .collect();
            format!("{head},{}", kit.join(" "))
        };
        let mut unmatched = own.clone();
        for run in cloud.lines().filter_map(|l| l.strip_prefix("run=")) {
            let run = read(run);
            match unmatched.iter().position(|r| *r == run) {
                Some(at) => {
                    unmatched.swap_remove(at);
                }
                None => own.push(run),
            }
        }
        own.truncate(HISTORY);
        own.iter().map(|r| format!("run={r}\n")).collect()
    }

    #[test]
    fn a_run_synced_with_a_build_that_lacks_its_powerup_stays_one_row() {
        // One this build has in its book, and one it keeps by name.
        for lost in ["crows", "zap_v9"] {
            let line = format!("hard,lost,3,300,40,7,pistol:3 {lost}:5 knife:1");
            let mut new = Save::parse(&format!("run={line}\n"));
            let mut old = Vec::new();
            let mut cloud = new.to_text();
            for sync in 0..12 {
                cloud = old_build_syncs(&mut old, &cloud, lost);
                new = Save::parse(&new.with_progress_of(&Save::parse(&cloud)).to_text());
                assert_eq!(run_lines(&new), [line.as_str()], "sync {sync}");
                cloud = new.to_text();
            }
            assert_eq!(old, ["hard,lost,3,300,40,7,pistol:3 knife:1"]);

            let stripped = Save::parse(&format!("run={}\n", old[0]));
            assert_eq!(
                run_lines(&stripped.with_progress_of(&new)),
                [line.as_str()],
                "a copy that only saw the shorter one takes the powerup back"
            );
        }
    }

    #[test]
    fn runs_alike_but_for_their_powerups_stay_apart() {
        let lines = |text: &str| run_lines(&Save::parse(text));
        let both = |a: &str, b: &str| {
            let (a, b) = (Save::parse(a), Save::parse(b));
            let mut merged = a.with_progress_of(&b);
            assert_eq!(run_lines(&b.with_progress_of(&a)).len(), 2);
            for _ in 0..3 {
                merged = Save::parse(&merged.to_text())
                    .with_progress_of(&b)
                    .with_progress_of(&a);
            }
            assert_eq!(run_lines(&merged).len(), 2, "{}", merged.to_text());
        };
        let full = "run=hard,lost,3,300,40,7,pistol:3 crows:5\n";
        for other in [
            "hard,lost,3,300,40,8,pistol:3",
            "hard,lost,3,301,40,7,pistol:3",
            "hard,won,3,300,40,7,pistol:3",
            "normal,lost,3,300,40,7,pistol:3",
            "hard,lost,3,300,40,7,pistol:2",
            "hard,lost,3,300,40,7,pistol:3 knife:1",
        ] {
            both(full, &format!("run={other}\n"));
        }

        let mut a = Save::default();
        a.record(Run {
            kit: holding(&[("pistol", 3), ("crows", 5)]),
            ..run(300, 40)
        });
        let mut b = Save::default();
        b.record(Run {
            kit: holding(&[("pistol", 3)]),
            ..run(300, 40)
        });
        both(&a.to_text(), &b.to_text());

        // Two runs in one copy are two runs, even once an older build has made them read the same.
        let two = format!("{full}run=hard,lost,3,300,40,7,pistol:3\n");
        let mut old = Vec::new();
        let mut new = Save::parse(&two);
        for _ in 0..12 {
            let cloud = old_build_syncs(&mut old, &new.to_text(), "crows");
            new = new.with_progress_of(&Save::parse(&cloud));
            assert_eq!(run_lines(&new), lines(&two));
        }
    }

    #[test]
    fn a_reset_clears_what_this_build_doesnt_know_and_an_older_copy_cant_bring_it_back() {
        let played = Save::parse(
            "record.normal=kills:3 fish:12 found:zap_v9\nrecord.abyss=fish:2 found:zap_v9\nrun=abyss,lost,2,60,5,1,\n",
        );
        let reset = played.without_progress();
        assert_eq!(
            reset,
            Save {
                reset: 1,
                how_to_seen: played.how_to_seen,
                ..Save::default()
            }
        );
        assert_eq!(reset.with_progress_of(&played), reset);
        assert_eq!(played.with_progress_of(&reset), reset);
    }

    #[test]
    fn malformed_words_and_runs_are_dropped_not_kept_as_unknown() {
        let save = Save::parse(&format!(
            "record.normal=kills:oops fish:many owls:-1 b@ts:4 :5 {}:6 found:b@d,,{}\n",
            "w".repeat(KEPT_NAME_MAX + 1),
            "p".repeat(KEPT_NAME_MAX + 1)
        ));
        assert_eq!(save.records, {
            let mut empty = Save::default();
            empty.records_mut(Difficulty::NORMAL);
            empty.records
        });
        let save = Save::parse(
            "run=abyss,maybe,1,1,1,1\nrun=abyss,won,3\nrun=abyss,won,x,1,1,1\nrun=abyss,won,1,1,1,1,,\nrun=Abyss!,won,1,1,1,1\nrun=hard,won,x,1,1,1\n",
        );
        assert_eq!(save.history, Save::default().history);
        let save = Save::parse("run=abyss,won,1,1,1,1,pistol:3 zap_v9 knife:x b@d:2\n");
        assert_eq!(run_lines(&save), ["abyss,won,1,1,1,1,pistol:3"]);
    }

    #[test]
    fn a_damaged_file_cant_grow_what_is_kept_without_bound() {
        let flood = |from: usize| {
            let words: String = (from..from + 5000).map(|i| format!(" w{i}:{i}")).collect();
            let ids: String = (from..from + 5000).map(|i| format!("p{i},")).collect();
            let kit: String = (from..from + 5000).map(|i| format!("p{i}:1 ")).collect();
            let runs: String = (0..500)
                .map(|i| format!("run=abyss,lost,1,{i},1,1,{kit}\n"))
                .collect();
            Save::parse(&format!("record.normal=found:{ids}{words}\n{runs}"))
        };
        let (a, b) = (flood(0), flood(2500));
        let merged = a.with_progress_of(&b);
        for save in [&a, &b, &merged] {
            let kept = save.records(Difficulty::NORMAL).kept;
            assert_eq!(
                (kept.counters.len(), kept.found.len()),
                (KEPT_COUNTERS_MAX, KEPT_FOUND_MAX)
            );
            let runs = run_lines(save);
            assert_eq!(runs.len(), HISTORY);
            assert!(runs.iter().all(|r| r.len() <= KIT_TEXT_MAX + 60));
            assert_eq!(Save::parse(&save.to_text()), *save);
        }
        assert_eq!(b.with_progress_of(&a).records, merged.records);
        assert_eq!(merged.with_progress_of(&b), merged);
    }

    #[test]
    fn an_old_volume_sets_both_music_and_effects_unless_a_new_key_says_otherwise() {
        let old = Save::parse("volume=3\nrumble=off\n");
        assert_eq!((old.music, old.effects), (3, 3));
        let saved = Save::parse(&old.to_text());
        assert_eq!(saved, old, "an old save keeps its level once written again");
        assert!(!old.to_text().contains("volume="));
        for text in ["volume=3\nmusic=8\n", "music=8\nvolume=3\n"] {
            let s = Save::parse(text);
            assert_eq!((s.music, s.effects), (8, 3), "{text:?}");
        }
        let s = Save::parse("volume=oops\neffects=99\n");
        assert_eq!((s.music, s.effects), (Save::default().music, LEVELS));
    }

    #[test]
    fn damaged_files_fall_back_per_field() {
        let save = Save::parse("volume=99\nbrightness_top=0\nbest=oops\njunk\nbrightness_bottom=8");
        assert_eq!(
            save,
            Save {
                music: LEVELS,
                effects: LEVELS,
                brightness: [1, 8],
                ..Save::default()
            }
        );
    }
}
