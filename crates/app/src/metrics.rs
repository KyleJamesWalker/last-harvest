//! Play stats and crash reports for a metrics backend outside this repository, kept and sent only while the player
//! shares them (`Save::metrics`) and the backend has a sink (`Metrics::collects`).
//!
//! Every event carries `schema` (`SCHEMA`), `version` (the release), `device` (`<os>-<arch>`) and `launch_id`, and no
//! name or id of the player or the device. `launch_id` is random, made fresh each time the game starts and never kept
//! past that run of the program, so one launch's events can be read together and no two launches can be tied. A
//! night's reports also share a `run_id`, made fresh for each night. The events:
//!
//! | Event | Sent | Fields |
//! |---|---|---|
//! | `install` | once, when the player first shares | the common ones |
//! | `launch` | once a launch, as it starts sharing | `launches`, `lifetime_secs` |
//! | `playtime` | each `PLAYTIME_CHUNK` seconds the game runs | `secs`, `lifetime_secs` |
//! | `exit` | at a clean exit, such as Quit, or when a phone puts the game away or a web page is hidden or closed | `secs` (this launch's play), `launches`, `lifetime_secs` |
//! | `run_end` | as a run ends | `difficulty`, `won`, `secs`, `kills`, `level`, `dps`, `broke`, `build` (`id:level` with spaces between), `character`, `map` (`farm` for the generated one), `night` (`normal`, `daily`, `couch` or `online`), `players`, `modded`, `grenade_damage` and `grenade_kills` (barrels' too) |
//! | `build_pick` | as a run ends, one per powerup the first player ended with | `powerup`, `level`, `difficulty`, `won`, `secs`, `damage`, `kills`, `held_secs` |
//! | `death` | as a run ends, one per player who fell | `killer` (an enemy's id, `<id>:shot` for what it threw, or `own_blast`), `secs` (when), `character` (the first player's), `map`, `night`, `difficulty`, `won` |
//! | `card` | as a run ends, one per powerup whose card came up | `powerup`, `offered`, `taken`, `level` (when first taken, 0 for never), `difficulty`, `won`, `secs` |
//! | `note` | as a player sends one from the pause menu | `note` (up to 280 characters), `tags` (`fun`, `confusing`, `bug`, `too_strong`, `too_weak`, with commas between), `difficulty`, `secs`, `character`, `map`, `night` |
//!
//! Anything a mod or the player made goes as `custom`, never by its name. A co-op night is sent once, by the host, and
//! cards a bot was dealt aren't counted.
//!
//! `launches` counts this install's launches since it began sharing, and `lifetime_secs` its play since then. Play
//! time is kept to the second on the device but always sent rounded to the nearest minute (`ROUND_SECS`), every
//! `lifetime_secs` and `secs`, so no sent time is precise enough to tell one player from another. A phone
//! or page that puts the game away more than once sends one `exit` each time, the latest with the most. Both counts live
//! only in the outbox, so they say how long one install has played without any id: turning sharing off deletes them,
//! and they start again from zero. A browser keeps no outbox, so there they count one visit. At an exit the outbox
//! gets up to `EXIT_WAIT` to send what it holds, so a player who never comes back still sends their `exit`. `won` and
//! `broke` are 1 or 0.
//!
//! Events wait in an outbox, `metrics.txt` in the store folder, so they outlast a night offline and a power-off (play time is written at most each `PLAYTIME_CHUNK`); the backend gets them a batch at a time, and each batch stays until the backend
//! answers its id. A panic writes a crash report into `crashes/` for the next start to send. Withdrawing consent
//! deletes the outbox and every crash report not yet sent.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use last_harvest_game::{Ask, CardCount, Consent, Fall, Note, Run, Told, Work};
use last_harvest_platform::{Event, Field, Metrics};

pub const SCHEMA: f64 = 1.0;
/// Most events in one batch.
pub const BATCH: usize = 50;
/// Events the outbox keeps; past that the oldest go.
pub const MAX_EVENTS: usize = 2000;
/// Crash reports the outbox keeps; past that the oldest go.
pub const MAX_CRASHES: usize = 4;
/// Longest crash report, in bytes; the rest is cut.
pub const CRASH_MAX: usize = 16 * 1024;
pub const PLAYTIME_CHUNK: f32 = 300.0;
/// Seconds a smaller batch waits for more events before it goes.
pub const FLUSH_EVERY: f32 = 60.0;
/// Seconds before a batch the backend hasn't answered is sent again.
pub const RETRY: f32 = 60.0;
/// Play time is sent rounded to the nearest this many seconds: a minute.
pub const ROUND_SECS: f64 = 60.0;
/// Longest an exit waits for the backend to take what the outbox holds.
pub const EXIT_WAIT: std::time::Duration = std::time::Duration::from_millis(1500);

const OUTBOX: &str = "metrics.txt";
const CRASHES: &str = "crashes";

/// Whether a panic may write a crash report; the panic hook can't reach the save.
static SHARING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, PartialEq)]
enum Item {
    Event(Event),
    Crash(String),
}

/// A batch handed to the backend and not yet answered: its id, how many items from the front it holds, and its age.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flight {
    id: u64,
    items: usize,
    age: f32,
}

/// The outbox, and the one gate between the game and the metrics backend.
pub struct Telemetry {
    store: Option<PathBuf>,
    items: VecDeque<Item>,
    next_id: u64,
    flight: Option<Flight>,
    since_flush: f32,
    installed: bool,
    playtime: f32,
    /// Seconds played while sharing, over every launch; kept in the outbox.
    lifetime: f64,
    /// Launches that shared; kept in the outbox.
    launches: u64,
    /// This launch has sent its `launch`.
    launched: bool,
    /// Seconds this launch has played while sharing.
    this_launch: f64,
    loaded: bool,
    dirty: bool,
    purged: bool,
}

impl Telemetry {
    /// An outbox kept in `store`, or in memory alone for none.
    pub fn new(store: Option<PathBuf>) -> Self {
        Self {
            store,
            items: VecDeque::new(),
            next_id: 1,
            flight: None,
            since_flush: 0.0,
            installed: false,
            playtime: 0.0,
            lifetime: 0.0,
            launches: 0,
            launched: false,
            this_launch: 0.0,
            loaded: false,
            dirty: false,
            purged: false,
        }
    }

    /// Once a frame: keeps what this frame's asks and `dt` seconds of play add, if the player shares, then hands the
    /// backend its next batch and drops what it answered.
    pub fn frame(&mut self, consent: Consent, asks: &[Ask], backend: &mut dyn Metrics, dt: f32) {
        let sharing = consent == Consent::Yes && backend.collects();
        SHARING.store(sharing, Ordering::Relaxed);
        if !sharing {
            if consent == Consent::No && !self.purged {
                self.purge();
            }
            return;
        }
        self.purged = false;
        if !self.loaded {
            self.load();
        }
        let mut checkpoint = false;
        if !self.installed {
            self.installed = true;
            self.push(Item::Event(install()));
            checkpoint = true;
        }
        if !self.launched {
            self.launched = true;
            self.launches += 1;
            self.push(Item::Event(launch(self.launches, self.lifetime)));
            checkpoint = true;
        }
        for ask in asks {
            if let Ask::Note(n) = ask {
                self.push(Item::Event(note(n)));
                self.since_flush = FLUSH_EVERY;
                checkpoint = true;
            }
            if let Ask::RunEnded(run, told) = ask {
                let id = random_id();
                for e in night(run, told) {
                    self.push(Item::Event(with_run(e, &id)));
                }
                // Players often leave as a run ends, so it doesn't wait for a fuller batch.
                self.since_flush = FLUSH_EVERY;
                checkpoint = true;
            }
        }
        self.playtime += dt;
        self.lifetime += f64::from(dt);
        self.this_launch += f64::from(dt);
        if self.playtime >= PLAYTIME_CHUNK {
            self.playtime -= PLAYTIME_CHUNK;
            self.push(Item::Event(playtime(PLAYTIME_CHUNK, self.lifetime)));
            checkpoint = true;
        }
        checkpoint |= self.deliver(backend, dt);
        if checkpoint {
            self.write();
        }
    }

    /// Notes the exit and keeps the outbox and the play time not yet sent, at a clean exit or when a phone puts the
    /// game away.
    pub fn exiting(&mut self) {
        if self.launched {
            self.push(Item::Event(exit(
                self.this_launch,
                self.launches,
                self.lifetime,
            )));
        }
        if self.loaded {
            self.dirty = true;
            self.write();
        }
    }

    /// After `exiting`, gives `backend` up to `wait` to take what the outbox holds, a batch at a time, so an exit is
    /// sent now rather than at the next launch, which may never come. What it doesn't take stays for the next launch.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn send_before_exit(&mut self, backend: &mut dyn Metrics, wait: std::time::Duration) {
        if !self.loaded || !backend.collects() {
            return;
        }
        let end = std::time::Instant::now() + wait;
        while !self.items.is_empty() && std::time::Instant::now() < end {
            self.since_flush = FLUSH_EVERY;
            self.deliver(backend, 0.0);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.write();
    }

    /// Notes the exit and sends everything at once, for a web page that may never run again. What waits behind a batch
    /// still in flight goes without waiting for its own answer, so it is lost if it doesn't arrive.
    pub fn leaving(&mut self, backend: &mut dyn Metrics) {
        if !self.launched || !backend.collects() {
            return;
        }
        self.exiting();
        self.deliver(backend, 0.0);
        if let Some(f) = self.flight {
            self.send(backend, f.id, f.items);
            let behind: Vec<Event> = self
                .items
                .drain(f.items..)
                .filter_map(|i| match i {
                    Item::Event(e) => Some(e),
                    Item::Crash(_) => None,
                })
                .collect();
            for events in behind.chunks(BATCH) {
                backend.send(self.next_id, events);
                self.next_id += 1;
            }
        } else {
            self.since_flush = FLUSH_EVERY;
            self.deliver(backend, 0.0);
        }
    }

    /// Takes the backend's answers, sends a batch again that went unanswered, and sends the next; true once an
    /// answer took items out. A new batch's id reaches disk before the backend sees it, so no restart reuses it.
    fn deliver(&mut self, backend: &mut dyn Metrics, dt: f32) -> bool {
        let mut done = false;
        while let Some(id) = backend.poll_sent() {
            if let Some(f) = self.flight.filter(|f| f.id == id) {
                self.items.drain(..f.items);
                self.flight = None;
                self.dirty = true;
                done = true;
            }
        }
        self.since_flush += dt;
        match &mut self.flight {
            Some(f) => {
                f.age += dt;
                if f.age >= RETRY {
                    f.age = 0.0;
                    let f = *f;
                    self.send(backend, f.id, f.items);
                }
            }
            None => {
                let events = self
                    .items
                    .iter()
                    .take_while(|i| matches!(i, Item::Event(_)))
                    .take(BATCH)
                    .count();
                let due = match self.items.front() {
                    Some(Item::Crash(_)) => Some(1),
                    Some(_) if events == BATCH || self.since_flush >= FLUSH_EVERY => Some(events),
                    _ => None,
                };
                if let Some(n) = due {
                    let id = self.next_id;
                    self.next_id += 1;
                    self.dirty = true;
                    self.flight = Some(Flight {
                        id,
                        items: n,
                        age: 0.0,
                    });
                    self.write();
                    self.send(backend, id, n);
                    self.since_flush = 0.0;
                }
            }
        }
        done
    }

    fn send(&self, backend: &mut dyn Metrics, id: u64, n: usize) {
        match self.items.front() {
            Some(Item::Crash(report)) => backend.send_crash(id, report),
            Some(Item::Event(_)) => {
                let events: Vec<Event> = self
                    .items
                    .iter()
                    .take(n)
                    .filter_map(|i| match i {
                        Item::Event(e) => Some(e.clone()),
                        Item::Crash(_) => None,
                    })
                    .collect();
                backend.send(id, &events);
            }
            None => {}
        }
    }

    /// Adds an item, dropping the oldest of its kind past the cap; a batch in flight that loses one is sent anew.
    fn push(&mut self, item: Item) {
        let crash = matches!(item, Item::Crash(_));
        self.items.push_back(item);
        let (cap, kind) = if crash {
            (MAX_CRASHES, true)
        } else {
            (MAX_EVENTS, false)
        };
        let count = |items: &VecDeque<Item>| {
            items
                .iter()
                .filter(|i| matches!(i, Item::Crash(_)) == kind)
                .count()
        };
        while count(&self.items) > cap {
            let at = self
                .items
                .iter()
                .position(|i| matches!(i, Item::Crash(_)) == kind)
                .expect("over the cap, so one is there");
            if self.flight.is_some_and(|f| at < f.items) {
                self.flight = None;
            }
            self.items.remove(at);
        }
        self.dirty = true;
    }

    /// Reads the outbox and the crash reports a panic left, which then live in the outbox alone.
    fn load(&mut self) {
        self.loaded = true;
        let Some(dir) = self.store.clone() else {
            return;
        };
        if let Ok(text) = fs::read_to_string(dir.join(OUTBOX)) {
            self.read_text(&text);
        }
        let staged = staged_crashes(&dir.join(CRASHES));
        for (_, report) in &staged {
            self.push(Item::Crash(report.clone()));
        }
        if !staged.is_empty() {
            self.dirty = true;
            if self.write() {
                for (path, _) in staged {
                    fs::remove_file(path).ok();
                }
            }
        }
    }

    /// Writes the outbox if it changed; true once it is on disk.
    fn write(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        let Some(dir) = &self.store else {
            self.dirty = false;
            return true;
        };
        let path = dir.join(OUTBOX);
        match write_synced(&path, self.to_text().as_bytes()) {
            Ok(()) => {
                self.dirty = false;
                true
            }
            Err(e) => {
                crate::log!("metrics: {}: {e}", path.display());
                false
            }
        }
    }

    /// Forgets everything kept and deletes it from disk.
    fn purge(&mut self) {
        if let Some(dir) = &self.store
            && (self.loaded || dir.join(OUTBOX).exists() || dir.join(CRASHES).exists())
        {
            fs::remove_file(dir.join(OUTBOX)).ok();
            fs::remove_dir_all(dir.join(CRASHES)).ok();
        }
        *self = Self::new(self.store.take());
        self.purged = true;
    }

    fn to_text(&self) -> String {
        let mut text = format!(
            "schema={SCHEMA}\ninstalled={}\nnext={}\nplaytime={:.0}\nlifetime={:.0}\nlaunches={}\n",
            if self.installed { "yes" } else { "no" },
            self.next_id,
            self.playtime,
            self.lifetime,
            self.launches
        );
        for item in &self.items {
            match item {
                Item::Event(e) => {
                    text += "event=";
                    text += &escape(&e.name);
                    for (key, field) in &e.fields {
                        text += "\t";
                        text += &escape(key);
                        text += &match field {
                            Field::Text(t) => format!("=t:{}", escape(t)),
                            Field::Number(n) => format!("=n:{n}"),
                        };
                    }
                    text += "\n";
                }
                Item::Crash(r) => text += &format!("crash={}\n", escape(r)),
            }
        }
        text
    }

    /// Lines that won't read are skipped.
    fn read_text(&mut self, text: &str) {
        for (key, value) in text.lines().filter_map(|l| l.split_once('=')) {
            match key {
                "installed" => self.installed = value == "yes",
                "next" => self.next_id = value.parse().unwrap_or(self.next_id),
                "playtime" => {
                    self.playtime = value
                        .parse::<f32>()
                        .unwrap_or(0.0)
                        .clamp(0.0, PLAYTIME_CHUNK)
                }
                "lifetime" => {
                    self.lifetime = value
                        .parse::<f64>()
                        .ok()
                        .filter(|s| s.is_finite())
                        .unwrap_or(0.0)
                        .max(0.0)
                }
                "launches" => self.launches = value.parse().unwrap_or(0),
                "event" => {
                    if let Some(e) = event_from_text(value) {
                        self.push(Item::Event(e));
                    }
                }
                "crash" => self.push(Item::Crash(unescape(value))),
                _ => {}
            }
        }
        self.dirty = false;
    }

    #[cfg(test)]
    fn kept(&self) -> usize {
        self.items.len()
    }
}

/// The SD card is vfat and may lose power at any moment, so sync a temp file, rename it, then sync the folder.
pub(crate) fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    fs::rename(&tmp, path)?;
    if let Some(parent) = path.parent() {
        fs::File::open(parent).and_then(|d| d.sync_all()).ok();
    }
    Ok(())
}

fn event_from_text(text: &str) -> Option<Event> {
    let mut parts = text.split('\t');
    let name = unescape(parts.next().filter(|n| !n.is_empty())?);
    let fields = parts
        .map(|p| {
            let (key, value) = p.split_once('=')?;
            let field = match value.split_once(':')? {
                ("t", t) => Field::Text(unescape(t)),
                ("n", n) => Field::Number(n.parse().ok()?),
                _ => return None,
            };
            Some((unescape(key), field))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Event { name, fields })
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            '\t' => out += "\\t",
            '\r' => out += "\\r",
            _ => out.push(ch),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn device() -> String {
    format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH)
}

/// 16 random hex digits. An id made for the play stats is never kept.
pub fn random_id() -> String {
    #[cfg(target_arch = "wasm32")]
    let n = {
        let half = || (js_sys::Math::random() * 4_294_967_296.0) as u64;
        (half() << 32) | half()
    };
    #[cfg(not(target_arch = "wasm32"))]
    let n = {
        use std::hash::{BuildHasher, Hasher};
        use std::sync::atomic::AtomicU64;
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
        h.write_u32(std::process::id());
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        h.finish()
    };
    format!("{n:016x}")
}

/// This launch's id: random, made at its first use and kept only in memory.
pub fn launch_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(random_id)
}

fn with_run(mut e: Event, run_id: &str) -> Event {
    e.fields.push(("run_id".into(), Field::Text(run_id.into())));
    e
}

fn event(name: &str, fields: Vec<(&str, Field)>) -> Event {
    let mut all = vec![
        ("schema".to_string(), Field::Number(SCHEMA)),
        ("version".to_string(), Field::Text(crate::VERSION.into())),
        ("device".to_string(), Field::Text(device())),
        ("launch_id".to_string(), Field::Text(launch_id().into())),
    ];
    all.extend(fields.into_iter().map(|(k, f)| (k.to_string(), f)));
    Event {
        name: name.into(),
        fields: all,
    }
}

fn number(n: impl Into<f64>) -> Field {
    Field::Number(n.into())
}

pub fn install() -> Event {
    event("install", vec![])
}

/// `secs` of play as sent: rounded to the nearest `ROUND_SECS`.
fn rounded(secs: f64) -> Field {
    number((secs.max(0.0) / ROUND_SECS).round() * ROUND_SECS)
}

pub fn playtime(secs: f32, lifetime: f64) -> Event {
    event(
        "playtime",
        vec![
            ("secs", number(secs.round())),
            ("lifetime_secs", rounded(lifetime)),
        ],
    )
}

pub fn launch(launches: u64, lifetime: f64) -> Event {
    event(
        "launch",
        vec![
            ("launches", number(launches as f64)),
            ("lifetime_secs", rounded(lifetime)),
        ],
    )
}

pub fn exit(secs: f64, launches: u64, lifetime: f64) -> Event {
    event(
        "exit",
        vec![
            ("secs", rounded(secs)),
            ("launches", number(launches as f64)),
            ("lifetime_secs", rounded(lifetime)),
        ],
    )
}

/// The powerups a run ended with, by the id the stats may name, and each one's level.
fn kit(run: &Run) -> Vec<(String, u8)> {
    run.kit
        .iter()
        .flatten()
        .filter_map(|&(def, level)| Some((last_harvest_game::told_powerup(def as usize)?, level)))
        .collect()
}

/// Everything a night sends as it ends, but its `run_id`.
pub fn night(run: &Run, told: &Told) -> Vec<Event> {
    let mut all = vec![run_end(run, told)];
    all.extend(build_picks(run, told));
    all.extend(told.falls.iter().map(|f| death(run, told, f)));
    all.extend(told.cards.iter().map(|c| card(run, c)));
    all
}

/// The fields every event of a night starts with.
fn of_night(run: &Run, secs: u32) -> Vec<(&'static str, Field)> {
    vec![
        ("difficulty", Field::Text(run.difficulty.key().into())),
        ("won", number(u8::from(run.won))),
        ("secs", rounded(secs.into())),
    ]
}

fn text(t: &str) -> Field {
    Field::Text(t.into())
}

fn run_end(run: &Run, told: &Told) -> Event {
    let build: Vec<String> = kit(run)
        .into_iter()
        .map(|(id, level)| format!("{id}:{level}"))
        .collect();
    let mut fields = of_night(run, run.secs);
    fields.extend([
        ("kills", number(run.kills)),
        ("level", number(run.level)),
        ("dps", number(run.dps)),
        ("broke", number(u8::from(run.broke))),
        ("build", Field::Text(build.join(" "))),
        ("character", text(&told.character)),
        ("map", text(&told.map)),
        ("night", text(told.night)),
        ("players", number(told.players)),
        ("modded", number(u8::from(told.modded))),
        ("grenade_damage", number(told.grenades.damage)),
        ("grenade_kills", number(told.grenades.kills)),
    ]);
    event("run_end", fields)
}

fn build_picks(run: &Run, told: &Told) -> Vec<Event> {
    kit(run)
        .into_iter()
        .zip(
            told.kit
                .iter()
                .copied()
                .chain(std::iter::repeat(Work::default())),
        )
        .map(|((id, level), work)| {
            let mut fields = of_night(run, run.secs);
            fields.extend([
                ("powerup", Field::Text(id)),
                ("level", number(level)),
                ("damage", number(work.damage)),
                ("kills", number(work.kills)),
                ("held_secs", rounded(work.held.into())),
            ]);
            event("build_pick", fields)
        })
        .collect()
}

fn death(run: &Run, told: &Told, fall: &Fall) -> Event {
    let mut fields = of_night(run, fall.secs);
    fields.extend([
        ("killer", text(&fall.by)),
        ("character", text(&told.character)),
        ("map", text(&told.map)),
        ("night", text(told.night)),
    ]);
    event("death", fields)
}

fn note(n: &Note) -> Event {
    let fields = vec![
        ("note", text(&n.text)),
        ("tags", Field::Text(n.tags.join(","))),
        ("difficulty", text(n.run.difficulty.key())),
        ("secs", rounded(n.run.secs.into())),
        ("character", text(&n.told.character)),
        ("map", text(&n.told.map)),
        ("night", text(n.told.night)),
    ];
    event("note", fields)
}

fn card(run: &Run, c: &CardCount) -> Event {
    let mut fields = of_night(run, run.secs);
    fields.extend([
        ("powerup", text(&c.powerup)),
        ("offered", number(c.offered)),
        ("taken", number(c.taken)),
        ("level", number(c.first_at)),
    ]);
    event("card", fields)
}

/// A crash report: the release, the device, the panic and a backtrace, cut to `CRASH_MAX` bytes.
pub fn crash_report(panic: &str, backtrace: &str) -> String {
    let mut report = format!(
        "version={}\ndevice={}\nlaunch={}\n{panic}\n{backtrace}\n",
        crate::VERSION,
        device(),
        launch_id()
    );
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        report = crate::user_folder::hide_player(report);
    }
    if report.len() > CRASH_MAX {
        let mut cut = CRASH_MAX;
        while !report.is_char_boundary(cut) {
            cut -= 1;
        }
        report.truncate(cut);
    }
    report
}

/// Writes `report` into `crashes/` under `store` for the next start to send.
pub fn stage_crash(store: &Path, report: &str, unix: u64) -> std::io::Result<PathBuf> {
    let dir = store.join(CRASHES);
    fs::create_dir_all(&dir)?;
    let path = (0..100)
        .map(|n| dir.join(format!("crash-{unix}-{n:02}.txt")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("crash-{unix}-99.txt")));
    fs::write(&path, report)?;
    Ok(path)
}

/// The crash reports waiting in `dir`, oldest first.
fn staged_crashes(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "txt"))
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|p| Some((p.clone(), fs::read_to_string(&p).ok()?)))
        .collect()
}

/// Chains a panic hook over the current one that, while the player shares, stages a crash report under `store`.
/// Only the first call installs it, as Android may start the game again in one process.
#[cfg(not(target_arch = "wasm32"))]
pub fn install_crash_hook(store: PathBuf) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if SHARING.load(Ordering::Relaxed) {
                let report = crash_report(
                    &crate::pak::guarded_words(info).unwrap_or_else(|| info.to_string()),
                    &std::backtrace::Backtrace::force_capture().to_string(),
                );
                stage_crash(&store, &report, crate::log::unix_now()).ok();
            }
            before(info);
        }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use last_harvest_platform::{Call, NoOp, Recorder};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lh-metrics-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ping(n: u32) -> Event {
        event("ping", vec![("n", number(n))])
    }

    #[test]
    fn nothing_is_kept_or_sent_until_the_player_shares() {
        let dir = temp("unasked");
        for consent in [Consent::Unasked, Consent::No] {
            let seen = Recorder::new();
            let mut backend = seen.clone();
            let mut t = Telemetry::new(Some(dir.clone()));
            for _ in 0..100 {
                t.frame(consent, &[], &mut backend, PLAYTIME_CHUNK);
            }
            t.exiting();
            assert!(seen.calls().is_empty(), "{consent:?}");
            assert_eq!(t.kept(), 0);
        }
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "no file");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_backend_with_no_sink_gets_nothing_and_nothing_grows() {
        let dir = temp("noop");
        let mut t = Telemetry::new(Some(dir.clone()));
        for _ in 0..100 {
            t.frame(Consent::Yes, &[], &mut NoOp, PLAYTIME_CHUNK);
        }
        t.exiting();
        assert_eq!(t.kept(), 0);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn events_kept_offline_outlast_a_restart_and_go_once_in_order_when_online() {
        let dir = temp("offline");
        let seen = Recorder::new();
        let mut backend = seen.clone();
        seen.set_online(false);
        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut backend, 1.0);
        for n in 0..(BATCH as u32 + 10) {
            t.push(Item::Event(ping(n)));
        }
        for _ in 0..10 {
            t.frame(Consent::Yes, &[], &mut backend, RETRY);
        }
        assert!(seen.delivered().is_empty());
        t.exiting();
        drop(t);

        seen.set_online(true);
        let mut t = Telemetry::new(Some(dir.clone()));
        for _ in 0..4 {
            t.frame(Consent::Yes, &[], &mut backend, FLUSH_EVERY);
        }
        let names: Vec<String> = seen.delivered().iter().map(|e| e.name.clone()).collect();
        assert_eq!(names[0], "install", "installed once, before the rest");
        assert_eq!(names.iter().filter(|n| *n == "install").count(), 1);
        let pings: Vec<Field> = seen
            .delivered()
            .iter()
            .filter(|e| e.name == "ping")
            .map(|e| e.field("n").unwrap().clone())
            .collect();
        assert_eq!(
            pings,
            (0..(BATCH as u32 + 10)).map(number).collect::<Vec<_>>(),
            "each once, in order"
        );
        assert!(
            seen.calls()
                .iter()
                .all(|c| !matches!(c, Call::Send(_, e) if e.len() > BATCH)),
            "batched"
        );
        assert_eq!(t.kept(), 0);
        let mut again = Telemetry::new(Some(dir.clone()));
        again.load();
        assert_eq!(again.kept(), 0, "the delivered are gone from disk too");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_batch_id_outlasts_a_power_off_so_the_next_start_never_reuses_it() {
        let dir = temp("batch-ids");
        let seen = Recorder::new();
        seen.set_online(false);
        let mut backend = seen.clone();
        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut backend, FLUSH_EVERY);
        drop(t);
        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut backend, FLUSH_EVERY);
        let ids: Vec<u64> = seen
            .calls()
            .iter()
            .filter_map(|c| match c {
                Call::Send(id, _) => Some(*id),
                _ => None,
            })
            .collect();
        assert_eq!(ids, [1, 2]);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn play_time_goes_in_chunks_with_the_common_fields() {
        let seen = Recorder::new();
        let mut backend = seen.clone();
        let mut t = Telemetry::new(None);
        t.frame(Consent::Yes, &[], &mut backend, PLAYTIME_CHUNK - 1.0);
        t.frame(Consent::Yes, &[], &mut backend, 2.0);
        t.frame(Consent::Yes, &[], &mut backend, FLUSH_EVERY);
        let got = seen.delivered();
        let names: Vec<&str> = got.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["install", "launch", "playtime"]);
        assert_eq!(got[2].field("secs"), Some(&number(PLAYTIME_CHUNK)));
        assert_eq!(got[2].field("lifetime_secs"), Some(&number(300)));
        for e in &got {
            assert_eq!(e.field("schema"), Some(&number(SCHEMA)));
            assert!(e.field("version").is_some() && e.field("device").is_some());
            assert_eq!(e.field("launch_id"), Some(&Field::Text(launch_id().into())));
        }
    }

    #[test]
    fn play_time_is_sent_to_the_nearest_minute_and_kept_to_the_second() {
        assert_eq!(rounded(29.0), number(0));
        assert_eq!(rounded(31.0), number(60));
        assert_eq!(rounded(89.0), number(60));
        assert_eq!(rounded(91.0), number(120));
        assert_eq!(rounded(-5.0), number(0));

        let dir = temp("exact");
        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut Recorder::new(), 0.0);
        t.frame(Consent::Yes, &[], &mut Recorder::new(), 97.0);
        t.exiting();
        let t = {
            let mut t = Telemetry::new(Some(dir.clone()));
            t.load();
            t
        };
        assert_eq!(t.lifetime, 97.0, "the device keeps the seconds");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ids_are_random_hex_and_never_kept() {
        let a = random_id();
        assert_eq!(a.len(), 16);
        assert!(a.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(a, random_id());
        assert_eq!(launch_id(), launch_id(), "one id for the whole launch");

        let dir = temp("ids");
        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut Recorder::new(), 0.0);
        t.exiting();
        let kept = fs::read_to_string(dir.join(OUTBOX)).unwrap();
        let after_header: String = kept.lines().take(6).collect::<Vec<_>>().join("\n");
        assert!(!after_header.contains("id"), "{after_header}");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_quit_sends_its_exit_before_the_game_closes() {
        let seen = Recorder::new();
        let mut backend = seen.clone();
        let mut t = Telemetry::new(Some(temp("quit")));
        t.frame(Consent::Yes, &[], &mut backend, 0.0);
        t.frame(Consent::Yes, &[], &mut backend, 90.0);
        t.exiting();
        // Ends once the outbox is empty; the long limit only lets a slow disk finish.
        t.send_before_exit(&mut backend, std::time::Duration::from_secs(60));
        let names: Vec<String> = seen.delivered().into_iter().map(|e| e.name).collect();
        assert_eq!(names, ["install", "launch", "exit"]);
        assert!(t.items.is_empty());
        fs::remove_dir_all(t.store.as_ref().unwrap()).ok();
    }

    /// Takes batches and answers nothing, as a page that is closing never hears back.
    #[derive(Default)]
    struct Silent(Vec<(u64, Vec<String>)>);

    impl Metrics for Silent {
        fn collects(&self) -> bool {
            true
        }

        fn send(&mut self, batch: u64, events: &[Event]) {
            self.0
                .push((batch, events.iter().map(|e| e.name.clone()).collect()));
        }
    }

    #[test]
    fn a_page_going_away_sends_its_exit_at_once_even_behind_a_batch_in_flight() {
        let mut quick = Silent::default();
        let mut t = Telemetry::new(None);
        t.frame(Consent::Yes, &[], &mut quick, 0.0);
        t.frame(Consent::Yes, &[], &mut quick, 20.0);
        assert!(quick.0.is_empty(), "nothing was due yet");
        t.leaving(&mut quick);
        assert_eq!(quick.0.len(), 1);
        assert_eq!(quick.0[0].1, ["install", "launch", "exit"]);

        let mut backend = Silent::default();
        let mut t = Telemetry::new(None);
        t.frame(Consent::Yes, &[], &mut backend, FLUSH_EVERY);
        let first = backend.0[0].0;
        backend.0.clear();
        t.leaving(&mut backend);
        assert_eq!(backend.0[0].0, first, "offered again under its own id");
        assert_eq!(backend.0[1].1, ["exit"]);
        assert_ne!(backend.0[1].0, first);

        let mut unasked = Silent::default();
        let mut t = Telemetry::new(None);
        t.frame(Consent::Unasked, &[], &mut unasked, FLUSH_EVERY);
        t.leaving(&mut unasked);
        let mut off = Telemetry::new(None);
        off.frame(Consent::Yes, &[], &mut unasked, 0.0);
        off.frame(Consent::No, &[], &mut unasked, 0.0);
        off.leaving(&mut unasked);
        assert!(unasked.0.is_empty(), "nothing goes without consent");
    }

    #[test]
    fn a_run_that_ends_is_sent_at_once_won_or_lost() {
        for won in [true, false] {
            let mut backend = Silent::default();
            let mut t = Telemetry::new(None);
            t.frame(Consent::Yes, &[], &mut backend, 0.0);
            assert!(backend.0.is_empty());
            let run = last_harvest_game::Run {
                won,
                ..Default::default()
            };
            t.frame(
                Consent::Yes,
                &[Ask::RunEnded(run, Default::default())],
                &mut backend,
                0.016,
            );
            assert_eq!(backend.0[0].1[..3], ["install", "launch", "run_end"]);
        }
    }

    #[test]
    fn launches_and_lifetime_play_outlast_a_restart_and_go_when_sharing_stops() {
        let dir = temp("launches");
        let seen = Recorder::new();
        let mut backend = seen.clone();
        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut backend, 0.0);
        t.frame(Consent::Yes, &[], &mut backend, 1000.0);
        t.exiting();
        drop(t);

        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut backend, 0.0);
        t.frame(Consent::Yes, &[], &mut backend, 300.0);
        t.exiting();
        // A phone puts the game away and brings it back: the same launch, a later exit.
        t.frame(Consent::Yes, &[], &mut backend, 300.0);
        t.exiting();
        t.frame(Consent::Yes, &[], &mut backend, FLUSH_EVERY);
        t.frame(Consent::Yes, &[], &mut backend, FLUSH_EVERY);
        let got = seen.delivered();
        // Delivery is at least once: a batch sent just before an exit goes again after it.
        let of = |name: &str| -> Vec<(Option<Field>, Option<Field>, Option<Field>)> {
            let mut v: Vec<_> = got
                .iter()
                .filter(|e| e.name == name)
                .map(|e| {
                    (
                        e.field("launches").cloned(),
                        e.field("lifetime_secs").cloned(),
                        e.field("secs").cloned(),
                    )
                })
                .collect();
            v.dedup();
            v
        };
        assert_eq!(
            of("launch"),
            [
                (Some(number(1)), Some(number(0)), None),
                (Some(number(2)), Some(number(1020)), None),
            ],
            "counted across the restart, rounded to the minute; a phone's return is no new launch"
        );
        assert_eq!(
            of("exit"),
            [
                (Some(number(1)), Some(number(1020)), Some(number(1020))),
                (Some(number(2)), Some(number(1320)), Some(number(300))),
                (Some(number(2)), Some(number(1620)), Some(number(600))),
            ],
            "each launch's own play, to the minute"
        );
        for e in &got {
            let ids: Vec<&str> = e
                .fields
                .iter()
                .map(|(k, _)| k.as_str())
                .filter(|k| k.contains("id"))
                .collect();
            assert_eq!(ids, ["launch_id"], "no id but the launch's: {}", e.name);
        }

        t.frame(Consent::No, &[], &mut backend, 1.0);
        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut backend, 0.0);
        assert_eq!(
            (t.launches, t.lifetime),
            (1, 0.0),
            "turning sharing off forgets them"
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn the_outbox_drops_its_oldest_past_the_cap() {
        let mut t = Telemetry::new(None);
        for n in 0..(MAX_EVENTS as u32 + 5) {
            t.push(Item::Event(ping(n)));
        }
        for n in 0..(MAX_CRASHES + 2) {
            t.push(Item::Crash(format!("crash {n}")));
        }
        assert_eq!(t.kept(), MAX_EVENTS + MAX_CRASHES);
        assert_eq!(t.items.front(), Some(&Item::Event(ping(5))));
        assert!(t.items.contains(&Item::Crash("crash 2".into())));
        assert!(!t.items.contains(&Item::Crash("crash 1".into())));
    }

    #[test]
    fn withdrawing_consent_deletes_the_outbox_and_staged_crashes() {
        let dir = temp("purge");
        let seen = Recorder::new();
        seen.set_online(false);
        let mut backend = seen.clone();
        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut backend, PLAYTIME_CHUNK);
        stage_crash(&dir, "boom", 1).unwrap();
        assert!(dir.join(OUTBOX).exists());
        t.frame(Consent::No, &[], &mut backend, 1.0);
        assert_eq!(t.kept(), 0);
        assert!(!dir.join(OUTBOX).exists() && !dir.join(CRASHES).exists());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_staged_crash_goes_alone_on_the_next_start_and_is_then_deleted() {
        let dir = temp("crash");
        let report = crash_report("panicked at src/x.rs:1:1:\nboom", "0: main\n\tat x");
        assert!(report.contains("boom") && report.contains("version="));
        let staged = stage_crash(&dir, &report, 1795237918).unwrap();
        let seen = Recorder::new();
        let mut backend = seen.clone();
        let mut t = Telemetry::new(Some(dir.clone()));
        t.frame(Consent::Yes, &[], &mut backend, 0.0);
        assert!(!staged.exists(), "moved into the outbox");
        for _ in 0..3 {
            t.frame(Consent::Yes, &[], &mut backend, FLUSH_EVERY);
        }
        assert_eq!(seen.crashes(), [report]);
        assert!(
            seen.calls()
                .iter()
                .any(|c| matches!(c, Call::SendCrash(..)))
        );
        assert_eq!(t.kept(), 0);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_long_crash_report_is_cut_on_a_character() {
        let report = crash_report(&"é".repeat(CRASH_MAX), "");
        assert!(report.len() <= CRASH_MAX && report.len() > CRASH_MAX - 4);
    }

    #[test]
    fn the_outbox_text_round_trips_tabs_newlines_and_numbers() {
        let mut t = Telemetry::new(None);
        t.installed = true;
        t.next_id = 42;
        t.push(Item::Event(Event {
            name: "odd\tname".into(),
            fields: vec![
                ("a b".into(), Field::Text("x\\y\nz:\tw=v".into())),
                ("n".into(), Field::Number(-1.5)),
            ],
        }));
        t.push(Item::Crash("line 1\nline\t2\\".into()));
        let mut back = Telemetry::new(None);
        back.read_text(&t.to_text());
        assert_eq!(back.items, t.items);
        assert_eq!((back.installed, back.next_id), (true, 42));
        back.read_text("event=\nevent=x\tbad\ncrash\njunk=1\n");
        assert_eq!(back.kept(), 2, "bad lines are skipped");
    }
}
