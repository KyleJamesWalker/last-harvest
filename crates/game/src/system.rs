//! What the backend reports about the device each frame, and what the game asks of it.

use crate::strings::trf;
use crate::{Align, Canvas, SCREEN_W};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct System {
    pub fps: f32,
    pub frame_ms: f32,
    /// Longest frame in the last second.
    pub worst_ms: f32,
    pub soc_c: Option<f32>,
    pub gpu_c: Option<f32>,
    pub battery: Option<Battery>,
    pub headphones: bool,
}

/// Device state the game controls. Brightness runs 0..=1 per screen, top first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outputs {
    pub rumble: bool,
    /// Music and effects levels, 0..=1.
    pub music: f32,
    pub effects: f32,
    /// How tense the music should be, 0 (silent) to 1.
    pub dread: f32,
    /// Whether dawn has come and the players are running home.
    pub dawn: bool,
    pub brightness: [f32; 2],
    /// Top, then bottom.
    pub screens_on: [bool; 2],
    pub work_led: bool,
    pub low_led: bool,
}

/// What a free copy shows an ad for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Between two runs, for nothing.
    Break,
    /// More banishes, rerolls and favors in this run.
    Uses,
    /// To rise from the dead, once.
    Raise,
}

/// A platform's ads and the purchase that removes them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ads {
    /// The player bought the game free of ads.
    pub removed: bool,
    /// An ad for a reward is loaded, and one between runs.
    pub reward: bool,
    pub between: bool,
}

/// What the game asks of the platform's store or console hooks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Unlock an achievement by its `achievements.txt` id.
    Unlock(&'static str),
    /// A run ended: how it went, for the play stats the app sends only if the player shares them.
    RunEnded(crate::Run, Box<crate::Told>),
    /// A player wrote a note about the night, for the play stats too.
    Note(Box<crate::Note>),
    /// A daily run ended: post its score to its day's board.
    DailyScore(crate::Day, crate::DailyScore),
    /// Fetch the day's board, for `Game::set_daily_board`.
    DailyBoard(crate::Day),
    /// Show the store's page of what players made.
    BrowseItems,
    /// Open the mod editor that came with the game.
    EditPacks,
    /// Show the offer's ad, for `Game::offer_done`.
    Offer(Offer),
    /// Open the store page of the app with this number on Steam.
    StorePage(u32),
}

const PANEL: [f32; 4] = [0.0, 0.0, 0.0, 0.6];
const TEXT: [f32; 4] = [1.0, 1.0, 1.0, 0.95];
const WARN: [f32; 4] = [1.0, 0.45, 0.35, 1.0];
const SIZE: f32 = 22.0;

/// FPS, frame times and temperatures in the top-right corner, warning below `target` frames a second.
pub fn draw_perf(c: &mut Canvas, s: &System, top: f32, target: u32) {
    let temp = |t: Option<f32>| t.map_or("--".to_string(), |t| format!("{t:.0} C"));
    let slow = is_slow(s, target);
    let lines = [
        (
            trf(
                "system.fps",
                &[
                    &format_args!("{:.0}", s.fps),
                    &format_args!("{:.1}", s.frame_ms),
                    &format_args!("{:.1}", s.worst_ms),
                ],
            ),
            if slow { WARN } else { TEXT },
        ),
        (
            format!("SoC {}  GPU {}", temp(s.soc_c), temp(s.gpu_c)),
            TEXT,
        ),
    ];
    let (w, x) = (340.0, SCREEN_W - 12.0);
    c.rect(
        x - w - 8.0,
        top,
        w + 16.0,
        lines.len() as f32 * (SIZE + 4.0) + 12.0,
        PANEL,
    );
    for (i, (line, color)) in lines.into_iter().enumerate() {
        c.label(
            line,
            x,
            top + 6.0 + i as f32 * (SIZE + 4.0),
            SIZE,
            color,
            Align::Right,
        );
    }
}

fn is_slow(s: &System, target: u32) -> bool {
    let target = target.max(1) as f32;
    s.fps < target - 5.0 || s.worst_ms > 1000.0 / target + 3.4
}

/// Battery level in the top-right corner of a screen.
pub fn draw_battery(c: &mut Canvas, s: &System, y: f32) {
    let Some(b) = s.battery else { return };
    let color = if b.percent <= 15 && !b.charging {
        WARN
    } else {
        TEXT
    };
    let text = if b.charging {
        trf("system.charging", &[&b.percent])
    } else {
        format!("{}%", b.percent)
    };
    c.label(text, SCREEN_W - 16.0, y, SIZE, color, Align::Right);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_steady_frame_rate_at_its_cap_is_not_slow() {
        let at = |fps: f32, worst_ms: f32| System {
            fps,
            worst_ms,
            ..System::default()
        };
        assert!(!is_slow(&at(60.0, 17.0), 60));
        assert!(is_slow(&at(30.0, 34.0), 60));
        assert!(!is_slow(&at(30.0, 34.0), 30));
        assert!(is_slow(&at(30.0, 45.0), 30));
    }
}
