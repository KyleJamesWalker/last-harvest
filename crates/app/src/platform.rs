//! The platform backend this build plugs in, and the one place the game's asks reach it.

use std::cell::Cell;
use std::path::PathBuf;

use crate::metrics::Telemetry;
use last_harvest_game::{Ask, Buttons, Game, Offer};
pub use last_harvest_platform::*;

/// Frames between looks at what the player is subscribed to.
#[cfg(not(target_arch = "wasm32"))]
const ITEMS_EVERY: u32 = 300;
/// Frames between asks for the button labels, which change only when the player's pad or bindings do.
const GLYPH_EVERY: u32 = 30;

thread_local! {
    static FRAME: Cell<u32> = const { Cell::new(0) };
}

/// The public build's backend: it does nothing, except send play stats when the build names a metrics Worker
/// (`sink.rs`) and the player shares them, and stand in for ads while `LAST_HARVEST_ADS` is set.
pub fn backend() -> Box<dyn Platform> {
    let sink = crate::sink::WorkerMetrics::from_build();
    let ads = StandIn::from_env();
    if sink.is_none() && ads.is_none() {
        return Box::new(NoOp);
    }
    Box::new(Public { sink, ads })
}

struct Public {
    sink: Option<crate::sink::WorkerMetrics>,
    ads: Option<StandIn>,
}

/// Plays the part of an ad network, to try the game's ads without one: an ad is the game standing still a moment.
struct StandIn {
    removed: bool,
    since: Option<std::time::Instant>,
}

impl StandIn {
    const LASTS: std::time::Duration = std::time::Duration::from_secs(2);

    fn from_env() -> Option<Self> {
        let removed = match std::env::var("LAST_HARVEST_ADS").ok()?.as_str() {
            "free" => false,
            "bought" => true,
            _ => return None,
        };
        Some(Self {
            removed,
            since: None,
        })
    }
}

impl Achievements for Public {}
impl CloudSaves for Public {}
impl StoreOverlay for Public {}
impl InputGlyphs for Public {}
impl Leaderboards for Public {}
impl PlayerMade for Public {}
impl Platform for Public {}

impl Ads for Public {
    fn ads(&self) -> Option<AdState> {
        self.ads.as_ref().map(|a| AdState {
            removed: a.removed,
            reward: true,
            between: true,
        })
    }
    fn show_ad(&mut self, ad: Ad) {
        crate::log!("ads: standing in for one, {ad:?}");
        if let Some(a) = &mut self.ads {
            a.since = Some(std::time::Instant::now());
        }
    }
    fn poll_ad(&mut self) -> Option<bool> {
        let since = &mut self.ads.as_mut()?.since;
        since
            .take_if(|t| t.elapsed() >= StandIn::LASTS)
            .map(|_| true)
    }
}

impl Metrics for Public {
    fn collects(&self) -> bool {
        self.sink.as_ref().is_some_and(|s| s.collects())
    }
    /// PRIVACY.md promises that store builds ask first.
    fn on_by_default(&self) -> bool {
        !cfg!(feature = "store")
    }
    fn send(&mut self, batch: u64, events: &[Event]) {
        if let Some(s) = &mut self.sink {
            s.send(batch, events);
        }
    }
    fn send_crash(&mut self, batch: u64, report: &str) {
        if let Some(s) = &mut self.sink {
            s.send_crash(batch, report);
        }
    }
    fn poll_sent(&mut self) -> Option<u64> {
        self.sink.as_mut()?.poll_sent()
    }
}

/// The backend, and the outbox that holds play stats for it.
pub struct Hooks {
    pub backend: Box<dyn Platform>,
    pub metrics: Telemetry,
}

impl Hooks {
    /// `store` is the folder the metrics outbox and crash reports live in; none keeps them in memory.
    pub fn new(backend: Box<dyn Platform>, store: Option<PathBuf>) -> Self {
        Self {
            backend,
            metrics: Telemetry::new(store),
        }
    }

    /// Notes the exit and keeps what hasn't been sent, giving the backend a moment to take it first; every shell calls
    /// it as it exits.
    pub fn exiting(&mut self) {
        self.metrics.exiting();
        #[cfg(not(target_arch = "wasm32"))]
        self.metrics
            .send_before_exit(self.backend.as_mut(), crate::metrics::EXIT_WAIT);
    }

    /// Notes the exit and sends it without waiting, as a web page is hidden or closed.
    #[cfg(target_arch = "wasm32")]
    pub fn leaving(&mut self) {
        self.metrics.leaving(self.backend.as_mut());
    }
}

/// Hands this frame's asks to the backend and the outbox; every shell calls it once a frame, `dt` seconds long.
pub fn serve(game: &mut Game, hooks: &mut Hooks, dt: f32) {
    let platform = hooks.backend.as_mut();
    platform.tick();
    game.set_clock(unix_secs());
    game.set_device(crate::metrics::random_id);
    while let Some(board) = platform.poll_board() {
        game.set_daily_board(&board.day, board.entries);
    }
    game.set_ads(platform.ads().map(|a| last_harvest_game::Ads {
        removed: a.removed,
        reward: a.reward,
        between: a.between,
    }));
    if let Some(earned) = platform.poll_ad() {
        game.offer_done(earned);
    }
    game.set_overlay(platform.overlay_open());
    let frame = FRAME.get();
    FRAME.set(frame.wrapping_add(1));
    if frame.is_multiple_of(GLYPH_EVERY) {
        glyphs(game, platform);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if frame.is_multiple_of(ITEMS_EVERY) {
        game.set_items_offered(platform.offers_items());
        game.set_items_changed(
            crate::pak::items_changed(&platform.items()) || crate::pak::mods_changed(),
        );
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        game.set_edits_packs(crate::editor::found() && crate::trial::folder().is_none());
    }
    game.set_opens_links(crate::links::can_open());
    game.set_metrics_offered(platform.collects());
    game.set_metrics_on_by_default(platform.on_by_default());
    let asks = game.take_asks();
    hooks
        .metrics
        .frame(game.save().metrics, &asks, platform, dt);
    hand(asks, platform);
}

/// Seconds from the Unix epoch by the device's clock; `SystemTime` panics on wasm32-unknown-unknown.
fn unix_secs() -> u64 {
    #[cfg(target_arch = "wasm32")]
    return (js_sys::Date::now() / 1000.0) as u64;
    #[cfg(not(target_arch = "wasm32"))]
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Hands the game the platform's label for each of its buttons.
pub fn glyphs(game: &mut Game, platform: &dyn Platform) {
    const BUTTONS: [(Button, Buttons); 10] = [
        (Button::A, Buttons::A),
        (Button::B, Buttons::B),
        (Button::X, Buttons::X),
        (Button::Y, Buttons::Y),
        (Button::L1, Buttons::L1),
        (Button::R1, Buttons::R1),
        (Button::L2, Buttons::L2),
        (Button::R2, Buttons::R2),
        (Button::Select, Buttons::SELECT),
        (Button::Start, Buttons::START),
    ];
    let labels: Vec<(Buttons, String)> = BUTTONS
        .iter()
        .filter_map(|&(b, game)| platform.glyph(b).map(|l| (game, l)))
        .collect();
    game.set_button_labels(labels.iter().map(|(b, l)| (*b, l.as_str())));
}

#[cfg(test)]
#[test]
fn only_a_store_build_asks_before_it_sends_play_stats() {
    let sink = crate::sink::WorkerMetrics::new("http://127.0.0.1:9", "test".into(), None);
    let platform = Public {
        sink: Some(sink),
        ads: None,
    };
    assert_eq!(platform.on_by_default(), !cfg!(feature = "store"));
}

pub fn hand(asks: impl IntoIterator<Item = Ask>, platform: &mut dyn Platform) {
    for ask in asks {
        match ask {
            Ask::Unlock(id) => platform.unlock(id),
            Ask::RunEnded(..) | Ask::Note(_) => {}
            Ask::DailyScore(day, score) => platform.submit_daily(&day.key(), score.packed()),
            Ask::DailyBoard(day) => platform.fetch_daily(&day.key()),
            Ask::BrowseItems => platform.browse_items(),
            Ask::EditPacks => {
                #[cfg(not(any(
                    target_arch = "wasm32",
                    target_os = "android",
                    target_os = "ios"
                )))]
                crate::editor::open();
            }
            Ask::Offer(offer) => platform.show_ad(match offer {
                Offer::Break => Ad::Between,
                Offer::Uses | Offer::Raise => Ad::Reward,
            }),
            Ask::StorePage(app) => crate::links::open_steam_page(app),
        }
    }
}
