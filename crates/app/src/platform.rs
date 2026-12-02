//! The platform backend this build plugs in, and the one place the game's asks reach it.

use std::cell::Cell;
use std::path::PathBuf;

use crate::metrics::Telemetry;
use last_harvest_game::{Ask, Buttons, Game};
pub use last_harvest_platform::*;

/// Frames between asks for the button labels, which change only when the player's pad or bindings do.
const GLYPH_EVERY: u32 = 30;

thread_local! {
    static FRAME: Cell<u32> = const { Cell::new(0) };
}

/// The public build's backend, which does nothing.
pub fn backend() -> Box<dyn Platform> {
    Box::new(NoOp)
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

    /// Keeps what hasn't been sent; every shell calls it as it exits.
    pub fn exiting(&mut self) {
        self.metrics.exiting();
    }
}

/// Hands this frame's asks to the backend and the outbox; every shell calls it once a frame, `dt` seconds long.
pub fn serve(game: &mut Game, hooks: &mut Hooks, dt: f32) {
    let platform = hooks.backend.as_mut();
    platform.tick();
    game.set_clock(unix_secs());
    while let Some(board) = platform.poll_board() {
        game.set_daily_board(&board.day, board.entries);
    }
    game.set_overlay(platform.overlay_open());
    let frame = FRAME.get();
    FRAME.set(frame.wrapping_add(1));
    if frame.is_multiple_of(GLYPH_EVERY) {
        glyphs(game, platform);
    }
    game.set_metrics_offered(platform.collects());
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

pub fn hand(asks: impl IntoIterator<Item = Ask>, platform: &mut dyn Platform) {
    for ask in asks {
        match ask {
            Ask::Unlock(id) => platform.unlock(id),
            Ask::RunEnded(_) => {}
            Ask::DailyScore(day, score) => platform.submit_daily(&day.key(), score.packed()),
            Ask::DailyBoard(day) => platform.fetch_daily(&day.key()),
        }
    }
}
