//! The player's comfort settings that change only how the game looks: screen shake, flashes, shapes for colors and
//! text size. The game sets them each frame, so every scene draws with them and nothing a run or a replay records
//! depends on them.

use std::cell::Cell;

use crate::save::{Save, TextSize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Comfort {
    pub shake: bool,
    pub flashes: bool,
    pub shapes: bool,
    pub text: TextSize,
}

impl Default for Comfort {
    fn default() -> Self {
        Self {
            shake: true,
            flashes: true,
            shapes: false,
            text: TextSize::Normal,
        }
    }
}

impl Comfort {
    pub fn of(save: &Save) -> Self {
        Self {
            shake: save.shake,
            flashes: save.flashes,
            shapes: save.shapes,
            text: save.text,
        }
    }
}

/// Large text grows by this much, up to `LARGE_UP_TO`; text already that large keeps its size.
const LARGE: f32 = 1.3;
const LARGE_UP_TO: f32 = 40.0;

thread_local! {
    static NOW: Cell<Comfort> = Cell::new(Comfort::default());
    static FLOOR: Cell<f32> = const { Cell::new(0.0) };
}

pub(crate) fn set(c: Comfort) {
    NOW.set(c);
}

pub(crate) fn get() -> Comfort {
    NOW.get()
}

/// The shortest capital letter a split view draws, in window pixels.
const LEAST_CAP: f32 = 9.0;
/// A capital letter's height per pixel of size, in the game's font.
pub(crate) const CAP: f32 = 0.668;
/// Views drawn smaller than this, as on a handheld's own screen, have no room for larger text.
const LEAST_SCALE: f32 = 0.45;

/// Keeps labels legible in a split view that draws `scale` window pixels to each of the canvas's; `None` ends it.
pub(crate) fn set_view_scale(scale: Option<f32>) {
    FLOOR.set(
        scale
            .filter(|&k| k >= LEAST_SCALE)
            .map_or(0.0, |k| LEAST_CAP / CAP / k),
    );
}

/// Runs `draw` for a canvas placed at `k` times its size, so its labels are legible once placed.
pub(crate) fn placed_at(k: f32, draw: impl FnOnce()) {
    let floor = FLOOR.get();
    FLOOR.set(floor / k);
    draw();
    FLOOR.set(floor);
}

/// `size`, or the least a split view of the canvas keeps readable.
pub(crate) fn readable(size: f32) -> f32 {
    size.max(FLOOR.get())
}

/// The size a label asked for at `size` draws at.
pub(crate) fn text(size: f32) -> f32 {
    let size = size.max(FLOOR.get());
    match get().text {
        TextSize::Normal => size,
        TextSize::Large => size.max((size * LARGE).min(LARGE_UP_TO)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_text_grows_the_small_text_most_and_keeps_the_order_of_sizes() {
        assert_eq!(text(18.0), 18.0, "normal by default");
        set(Comfort {
            text: TextSize::Large,
            ..Comfort::default()
        });
        assert!((text(18.0) - 23.4).abs() < 1e-4);
        assert_eq!(text(38.0), 40.0);
        assert_eq!(text(64.0), 64.0, "titles keep their size");
        let sizes: Vec<f32> = (10..80).map(|s| text(s as f32)).collect();
        assert!(sizes.windows(2).all(|w| w[0] <= w[1]), "{sizes:?}");
        set(Comfort::default());
    }
}
