//! The hooks a store or console plugs into. Each hook is a trait whose methods all default to doing nothing, so a
//! backend overrides only what its platform offers, and `Platform` is the one handle the app holds. `NoOp` is the
//! public build's backend; `Recorder` keeps every call for tests to check. Nothing here calls a vendor's SDK: those
//! backends live outside this repository.
//!
//! No call blocks. Anything a platform answers later, such as a cloud file, is asked for and then polled.

mod publish;

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;

pub use publish::{Audience, Draft, Ledger, Published, Unpublished};

/// Achievements by the id `achievements.txt` gives them.
pub trait Achievements {
    /// Unlocks `id`. The game asks again for ones already unlocked, so a backend must take a repeat as a no-op.
    fn unlock(&mut self, _id: &str) {}
}

/// Files kept in the platform's cloud, by name.
pub trait CloudSaves {
    /// Starts fetching `name`; the answer comes from `poll_cloud`.
    fn fetch(&mut self, _name: &str) {}
    /// Replaces `name` in the cloud with `bytes`.
    fn store(&mut self, _name: &str, _bytes: &[u8]) {}
    /// The next fetch that has finished, if any.
    fn poll_cloud(&mut self) -> Option<CloudFile> {
        None
    }
}

/// A fetched cloud file: its bytes, or none when the cloud has no file by that name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudFile {
    pub name: String,
    pub bytes: Option<Vec<u8>>,
}

/// A sink for metrics events and crash reports. Consent, batching and the offline queue are the caller's: it hands
/// over one batch at a time and offers it again, with the same id, until `poll_sent` answers that id.
pub trait Metrics {
    /// Whether this backend has a sink. Without one the game never asks the player to share, and keeps nothing.
    fn collects(&self) -> bool {
        false
    }
    /// Whether stats are on until the player turns them off, so the first launch shows a notice saying so, rather than
    /// off until the player says yes to a question. The free builds' sink says yes; a store's keeps the question.
    fn on_by_default(&self) -> bool {
        false
    }
    /// Starts delivering a batch of events.
    fn send(&mut self, _batch: u64, _events: &[Event]) {}
    /// Starts delivering a crash report: the panic, a backtrace, the release and the platform, as text.
    fn send_crash(&mut self, _batch: u64, _report: &str) {}
    /// The next batch or crash report delivered, by the id it was sent with. A backend that is offline answers
    /// nothing until it has delivered.
    fn poll_sent(&mut self) -> Option<u64> {
        None
    }
}

/// One metrics event: its name and fields, as `last_harvest::metrics` documents them.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub name: String,
    pub fields: Vec<(String, Field)>,
}

impl Event {
    pub fn field(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|(k, _)| k == key).map(|(_, f)| f)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Text(String),
    Number(f64),
}

/// The platform's own overlay and store page.
pub trait StoreOverlay {
    /// Opens the game's store page in the overlay; false where the platform has none.
    fn open_store(&mut self) -> bool {
        false
    }
    /// The overlay is covering the game.
    fn overlay_open(&self) -> bool {
        false
    }
}

/// The daily night's board, one per UTC day, keyed by the date as `YYYY-MM-DD`.
pub trait Leaderboards {
    /// Posts a finished daily run's score to `day`'s board; higher is better, and the board keeps a player's best.
    /// Bit 56 is reaching dawn, bits 32 to 55 are the kills and the low 32 the seconds survived.
    fn submit_daily(&mut self, _day: &str, _score: u64) {}
    /// Starts fetching `day`'s board; the answer comes from `poll_board`.
    fn fetch_daily(&mut self, _day: &str) {}
    /// The next board fetched, if any.
    fn poll_board(&mut self) -> Option<Board> {
        None
    }
}

/// A day's board: its date and the top scores, best first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    pub day: String,
    pub entries: Vec<(String, u64)>,
}

/// The game's buttons, as `Glyphs` names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Button {
    A,
    B,
    X,
    Y,
    L1,
    R1,
    L2,
    R2,
    Select,
    Start,
}

/// What the platform's input layer calls each game button.
pub trait InputGlyphs {
    /// The label to show for `button`, or none to keep the game's own. `button` is the pad button the game reads, before
    /// the player's own remap; the app asks every half second or so, so answer from a cache.
    fn glyph(&self, _button: Button) -> Option<String> {
        None
    }
}

/// One thing players made and shared through the store, that this player subscribed to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The store's number for it, which never changes.
    pub number: u64,
    /// Changes whenever its files do, such as the time the store last updated them.
    pub updated: u64,
    /// Its files, or none until the store has all of them in place.
    pub folder: Option<PathBuf>,
}

/// What players make for each other: each item is a folder laid out as a mod pack.
pub trait PlayerMade {
    /// The player's subscriptions. Read before the game's data loads, before any `tick`, and again every few seconds.
    fn items(&self) -> Vec<Item> {
        Vec::new()
    }
    /// Whether `browse_items` has anything to open.
    fn offers_items(&self) -> bool {
        false
    }
    /// Shows the store's page of what players made.
    fn browse_items(&mut self) {}
    /// Shows the page of the item with this number.
    fn open_item(&mut self, _number: u64) {}
    /// Whether this player can publish packs of their own now.
    fn publishes(&self) -> bool {
        false
    }
    /// Shows what a player agrees to by publishing.
    fn open_terms(&mut self) {}
    /// Starts to publish `draft`, which `poll_published` answers; false when it can't now, or one is on its way.
    fn publish(&mut self, _draft: Draft) -> bool {
        false
    }
    /// How much of it is sent, in percent, once that is known.
    fn sent(&self) -> Option<u8> {
        None
    }
    fn poll_published(&mut self) -> Option<Result<Published, Unpublished>> {
        None
    }
}

/// An ad to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ad {
    /// Between two runs.
    Between,
    /// One the player chose to watch, for a reward.
    Reward,
}

/// What a platform with ads can show now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AdState {
    /// The player bought the game free of ads.
    pub removed: bool,
    /// An ad of each kind is loaded.
    pub reward: bool,
    pub between: bool,
}

/// Ads, and the purchase that removes them. Consent to them is the backend's own, apart from play stats'.
pub trait Ads {
    /// None where the platform has no ads: the game then never mentions them.
    fn ads(&self) -> Option<AdState> {
        None
    }
    /// Shows a loaded ad. The game stands still until `poll_ad` answers, so every call needs an answer, a failure too.
    fn show_ad(&mut self, _ad: Ad) {}
    /// Whether the ad that has just closed was watched to its end, if one has.
    fn poll_ad(&mut self) -> Option<bool> {
        None
    }
}

/// Every hook, behind the one handle the app holds.
pub trait Platform:
    Achievements + CloudSaves + Metrics + StoreOverlay + InputGlyphs + Leaderboards + PlayerMade + Ads
{
    /// Called once a frame, for platforms that pump callbacks.
    fn tick(&mut self) {}

    /// What the store calls the account playing, to show the player; never log it. None when it has no accounts.
    fn account_name(&self) -> Option<String> {
        None
    }
}

/// The public build's backend: every hook does nothing.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoOp;

impl Achievements for NoOp {}
impl CloudSaves for NoOp {}
impl Metrics for NoOp {}
impl StoreOverlay for NoOp {}
impl InputGlyphs for NoOp {}
impl Leaderboards for NoOp {}
impl PlayerMade for NoOp {}
impl Ads for NoOp {}
impl Platform for NoOp {}

/// One call a `Recorder` saw.
#[derive(Clone, Debug, PartialEq)]
pub enum Call {
    Unlock(String),
    Fetch(String),
    Store(String, Vec<u8>),
    Send(u64, Vec<Event>),
    SendCrash(u64, String),
    OpenStore,
    ShowAd(Ad),
    SubmitDaily(String, u64),
    FetchDaily(String),
    BrowseItems,
    OpenItem(u64),
    OpenTerms,
    /// The title, if it was given, and the folder sent.
    Publish(Option<String>, PathBuf),
}

#[derive(Default)]
struct Log {
    ads: Option<AdState>,
    /// How each ad shown ended, oldest first.
    watched: VecDeque<bool>,
    calls: Vec<Call>,
    ticks: u64,
    offline: bool,
    sent: VecDeque<u64>,
    delivered: Vec<Event>,
    crashes: Vec<String>,
    cloud: BTreeMap<String, Vec<u8>>,
    fetched: VecDeque<CloudFile>,
    glyphs: BTreeMap<Button, String>,
    overlay: bool,
    boards: BTreeMap<String, Vec<(String, u64)>>,
    fetched_boards: VecDeque<Board>,
    account: Option<String>,
    items: Option<Vec<Item>>,
    publishes: bool,
    uploaded: Option<u8>,
    draft: Option<Draft>,
    published: VecDeque<Result<Published, Unpublished>>,
}

/// A backend for tests: it keeps every call, and answers from what the test set up. Clones share one log, so a test
/// keeps a clone and hands the other to the code under test.
#[derive(Clone, Default)]
pub struct Recorder {
    log: Rc<RefCell<Log>>,
}

impl Recorder {
    pub fn set_ads(&self, ads: Option<AdState>) {
        self.log.borrow_mut().ads = ads;
    }

    /// Closes the ad on show, watched to its end or not.
    pub fn close_ad(&self, watched: bool) {
        self.log.borrow_mut().watched.push_back(watched);
    }

    pub fn new() -> Self {
        Self::default()
    }

    /// Every call so far, in order.
    pub fn calls(&self) -> Vec<Call> {
        self.log.borrow().calls.clone()
    }

    /// Each achievement unlocked, once, sorted.
    pub fn unlocked(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .log
            .borrow()
            .calls
            .iter()
            .filter_map(|c| match c {
                Call::Unlock(id) => Some(id.clone()),
                _ => None,
            })
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    pub fn ticks(&self) -> u64 {
        self.log.borrow().ticks
    }

    /// What the cloud holds under `name`, from the start or a `store`.
    pub fn cloud(&self, name: &str) -> Option<Vec<u8>> {
        self.log.borrow().cloud.get(name).cloned()
    }

    pub fn put_cloud(&self, name: &str, bytes: &[u8]) {
        self.log
            .borrow_mut()
            .cloud
            .insert(name.into(), bytes.to_vec());
    }

    pub fn set_glyph(&self, button: Button, label: &str) {
        self.log.borrow_mut().glyphs.insert(button, label.into());
    }

    pub fn set_overlay(&self, open: bool) {
        self.log.borrow_mut().overlay = open;
    }

    pub fn set_account(&self, name: &str) {
        self.log.borrow_mut().account = Some(name.into());
    }

    /// Offline, batches and crash reports are taken but never delivered or answered.
    pub fn set_online(&self, online: bool) {
        self.log.borrow_mut().offline = !online;
    }

    /// Every event delivered, in order, a batch sent twice twice over.
    pub fn delivered(&self) -> Vec<Event> {
        self.log.borrow().delivered.clone()
    }

    /// Every crash report delivered, in order.
    pub fn crashes(&self) -> Vec<String> {
        self.log.borrow().crashes.clone()
    }

    /// What a fetch of `day`'s board answers, before the scores submitted since.
    pub fn set_board(&self, day: &str, entries: &[(&str, u64)]) {
        self.log.borrow_mut().boards.insert(
            day.into(),
            entries.iter().map(|&(n, s)| (n.into(), s)).collect(),
        );
    }

    /// The subscriptions it answers with, which also makes it offer the page of them.
    pub fn set_items(&self, items: Vec<Item>) {
        self.log.borrow_mut().items = Some(items);
    }

    pub fn set_publishes(&self, on: bool) {
        self.log.borrow_mut().publishes = on;
    }

    pub fn set_sent(&self, percent: u8) {
        self.log.borrow_mut().uploaded = Some(percent);
    }

    /// Ends the draft on its way with `end`, keeping its number in the ledger, and gives the draft back.
    pub fn finish_draft(&self, end: Result<Published, Unpublished>) -> Option<Draft> {
        let mut log = self.log.borrow_mut();
        let mut draft = log.draft.take()?;
        if let Ok(p) = &end {
            draft.ledger.keep(p.number).ok()?;
        }
        log.published.push_back(end);
        Some(draft)
    }

    fn push(&self, call: Call) {
        self.log.borrow_mut().calls.push(call);
    }
}

impl Achievements for Recorder {
    fn unlock(&mut self, id: &str) {
        self.push(Call::Unlock(id.into()));
    }
}

impl CloudSaves for Recorder {
    fn fetch(&mut self, name: &str) {
        self.push(Call::Fetch(name.into()));
        let bytes = self.cloud(name);
        self.log.borrow_mut().fetched.push_back(CloudFile {
            name: name.into(),
            bytes,
        });
    }

    fn store(&mut self, name: &str, bytes: &[u8]) {
        self.push(Call::Store(name.into(), bytes.to_vec()));
        self.put_cloud(name, bytes);
    }

    fn poll_cloud(&mut self) -> Option<CloudFile> {
        self.log.borrow_mut().fetched.pop_front()
    }
}

impl Metrics for Recorder {
    fn collects(&self) -> bool {
        true
    }

    fn send(&mut self, batch: u64, events: &[Event]) {
        self.push(Call::Send(batch, events.to_vec()));
        let mut log = self.log.borrow_mut();
        if !log.offline {
            log.delivered.extend_from_slice(events);
            log.sent.push_back(batch);
        }
    }

    fn send_crash(&mut self, batch: u64, report: &str) {
        self.push(Call::SendCrash(batch, report.into()));
        let mut log = self.log.borrow_mut();
        if !log.offline {
            log.crashes.push(report.into());
            log.sent.push_back(batch);
        }
    }

    fn poll_sent(&mut self) -> Option<u64> {
        self.log.borrow_mut().sent.pop_front()
    }
}

impl StoreOverlay for Recorder {
    fn open_store(&mut self) -> bool {
        self.push(Call::OpenStore);
        true
    }

    fn overlay_open(&self) -> bool {
        self.log.borrow().overlay
    }
}

impl InputGlyphs for Recorder {
    fn glyph(&self, button: Button) -> Option<String> {
        self.log.borrow().glyphs.get(&button).cloned()
    }
}

impl Leaderboards for Recorder {
    fn submit_daily(&mut self, day: &str, score: u64) {
        self.push(Call::SubmitDaily(day.into(), score));
        let mut log = self.log.borrow_mut();
        let board = log.boards.entry(day.into()).or_default();
        match board.iter_mut().find(|(n, _)| n == "you") {
            Some((_, best)) => *best = (*best).max(score),
            None => board.push(("you".into(), score)),
        }
        board.sort_by_key(|e| std::cmp::Reverse(e.1));
    }

    fn fetch_daily(&mut self, day: &str) {
        self.push(Call::FetchDaily(day.into()));
        let mut log = self.log.borrow_mut();
        let entries = log.boards.get(day).cloned().unwrap_or_default();
        log.fetched_boards.push_back(Board {
            day: day.into(),
            entries,
        });
    }

    fn poll_board(&mut self) -> Option<Board> {
        self.log.borrow_mut().fetched_boards.pop_front()
    }
}

impl PlayerMade for Recorder {
    fn items(&self) -> Vec<Item> {
        self.log.borrow().items.clone().unwrap_or_default()
    }

    fn offers_items(&self) -> bool {
        self.log.borrow().items.is_some()
    }

    fn browse_items(&mut self) {
        self.push(Call::BrowseItems);
    }

    fn open_item(&mut self, number: u64) {
        self.push(Call::OpenItem(number));
    }

    fn publishes(&self) -> bool {
        self.log.borrow().publishes
    }

    fn open_terms(&mut self) {
        self.push(Call::OpenTerms);
    }

    fn publish(&mut self, draft: Draft) -> bool {
        self.push(Call::Publish(draft.title.clone(), draft.folder.clone()));
        let mut log = self.log.borrow_mut();
        let free = log.publishes && log.draft.is_none();
        if free {
            log.draft = Some(draft);
        }
        free
    }

    fn sent(&self) -> Option<u8> {
        self.log.borrow().uploaded
    }

    fn poll_published(&mut self) -> Option<Result<Published, Unpublished>> {
        self.log.borrow_mut().published.pop_front()
    }
}

impl Ads for Recorder {
    fn ads(&self) -> Option<AdState> {
        self.log.borrow().ads
    }

    fn show_ad(&mut self, ad: Ad) {
        self.push(Call::ShowAd(ad));
    }

    fn poll_ad(&mut self) -> Option<bool> {
        self.log.borrow_mut().watched.pop_front()
    }
}

impl Platform for Recorder {
    fn tick(&mut self) {
        self.log.borrow_mut().ticks += 1;
    }

    fn account_name(&self) -> Option<String> {
        self.log.borrow().account.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exercise(p: &mut dyn Platform) {
        p.tick();
        p.unlock("first_night");
        p.fetch("save.txt");
        p.store("save.txt", b"volume=6\n");
        p.send(
            7,
            &[Event {
                name: "run_end".into(),
                fields: vec![("kills".into(), Field::Number(12.0))],
            }],
        );
        p.open_store();
    }

    #[test]
    fn the_no_op_backend_answers_nothing() {
        let mut p = NoOp;
        exercise(&mut p);
        assert!(!p.collects());
        assert_eq!(p.poll_sent(), None);
        assert_eq!(p.poll_cloud(), None);
        assert!(!p.open_store() && !p.overlay_open());
        assert_eq!(p.glyph(Button::A), None);
        p.submit_daily("2026-12-02", 9);
        p.fetch_daily("2026-12-02");
        assert_eq!(p.poll_board(), None);
        p.browse_items();
        assert!(p.items().is_empty() && !p.offers_items());
    }

    #[test]
    fn the_recorder_keeps_the_best_daily_score_on_each_days_board() {
        let seen = Recorder::new();
        seen.set_board("2026-12-02", &[("ana", 50)]);
        let mut p: Box<dyn Platform> = Box::new(seen.clone());
        p.submit_daily("2026-12-02", 70);
        p.submit_daily("2026-12-02", 20);
        p.fetch_daily("2026-12-02");
        p.fetch_daily("2026-12-03");
        assert_eq!(
            p.poll_board(),
            Some(Board {
                day: "2026-12-02".into(),
                entries: vec![("you".into(), 70), ("ana".into(), 50)],
            })
        );
        assert_eq!(
            p.poll_board().unwrap().entries,
            [],
            "a new day starts empty"
        );
        assert_eq!(
            seen.calls()[..2],
            [
                Call::SubmitDaily("2026-12-02".into(), 70),
                Call::SubmitDaily("2026-12-02".into(), 20)
            ]
        );
        assert_eq!(seen.calls()[3], Call::FetchDaily("2026-12-03".into()));
    }

    #[test]
    fn the_recorder_keeps_every_call_in_order_for_its_clones() {
        let seen = Recorder::new();
        let mut p: Box<dyn Platform> = Box::new(seen.clone());
        exercise(p.as_mut());
        p.unlock("first_night");
        assert_eq!(seen.ticks(), 1);
        assert_eq!(
            seen.calls()[..3],
            [
                Call::Unlock("first_night".into()),
                Call::Fetch("save.txt".into()),
                Call::Store("save.txt".into(), b"volume=6\n".to_vec()),
            ]
        );
        assert!(matches!(seen.calls()[3], Call::Send(7, ref e) if e[0].name == "run_end"));
        assert_eq!(seen.calls()[4], Call::OpenStore);
        assert_eq!(seen.unlocked(), ["first_night"], "a repeat unlocks once");
    }

    #[test]
    fn the_recorder_answers_a_fetch_from_its_cloud_on_the_next_poll() {
        let seen = Recorder::new();
        seen.put_cloud("save.txt", b"old");
        let mut p = seen.clone();
        assert_eq!(p.poll_cloud(), None, "nothing until a fetch");
        p.fetch("save.txt");
        p.fetch("other.txt");
        assert_eq!(
            p.poll_cloud(),
            Some(CloudFile {
                name: "save.txt".into(),
                bytes: Some(b"old".to_vec())
            })
        );
        assert_eq!(p.poll_cloud().unwrap().bytes, None);
        p.store("save.txt", b"new");
        assert_eq!(seen.cloud("save.txt").as_deref(), Some(&b"new"[..]));
    }

    #[test]
    fn the_recorder_answers_a_batch_only_once_it_is_online() {
        let seen = Recorder::new();
        let mut p = seen.clone();
        let e = Event {
            name: "playtime".into(),
            fields: vec![("secs".into(), Field::Number(300.0))],
        };
        assert!(p.collects());
        seen.set_online(false);
        p.send(1, std::slice::from_ref(&e));
        p.send_crash(2, "boom");
        assert_eq!(p.poll_sent(), None);
        assert!(seen.delivered().is_empty() && seen.crashes().is_empty());
        seen.set_online(true);
        p.send(1, std::slice::from_ref(&e));
        p.send_crash(2, "boom");
        assert_eq!(
            (p.poll_sent(), p.poll_sent(), p.poll_sent()),
            (Some(1), Some(2), None)
        );
        assert_eq!(seen.delivered(), std::slice::from_ref(&e));
        assert_eq!(seen.crashes(), ["boom"]);
        assert_eq!(e.field("secs"), Some(&Field::Number(300.0)));
    }

    #[test]
    fn the_recorder_answers_glyphs_and_the_overlay_as_set() {
        let seen = Recorder::new();
        seen.set_glyph(Button::A, "Cross");
        seen.set_overlay(true);
        let p: Box<dyn Platform> = Box::new(seen.clone());
        assert_eq!(p.glyph(Button::A).as_deref(), Some("Cross"));
        assert_eq!(p.glyph(Button::B), None);
        assert!(p.overlay_open());
    }
}
