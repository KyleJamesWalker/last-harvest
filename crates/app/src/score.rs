//! The music under a night: layers of one song that come in as the danger grows, and another for dawn's run home.

use last_harvest_game::{DAWN_MUSIC, NIGHT_MUSIC};

use crate::loops::{Loop, Next};

/// Music at full dread; it eases between a third of this and all of it as the danger grows.
const GAIN: f32 = 0.86;
/// Music with no danger, such as in the menus, while it is on.
const CALM: f32 = GAIN * 0.33;
/// The dread each layer over the first starts to come in at, and has come in by.
const COMES_IN: [(f32, f32); NIGHT_MUSIC.len() - 1] = [(0.45, 0.65), (0.7, 0.9)];
/// How fast layers come in and go out, and the night and dawn songs change over, in shares a second.
const RISE: f32 = 0.7;
const FALL: f32 = 0.2;
const DAWN_IN: f32 = 6.0;
const DAWN_OUT: f32 = 0.8;
/// A level under this is silence, and a song's decoders wait.
const SILENT: f32 = 0.001;

/// What the game wants of the music now.
#[derive(Clone, Copy)]
pub struct Mood {
    /// 0 (no danger) to 1.
    pub dread: f32,
    /// Whether dawn has come and the players are running home.
    pub dawn: bool,
    /// 0 or 1: whether the calm music plays.
    pub on: f32,
}

pub struct Score {
    night: [Option<Loop>; NIGHT_MUSIC.len()],
    dawn: Option<Loop>,
    level: f32,
    /// How far each layer over the first is in, and how far dawn's song has taken over.
    layers: [f32; NIGHT_MUSIC.len() - 1],
    dawned: f32,
}

impl Score {
    /// The music `track` finds by name, or None without the night's first layer.
    pub fn open(track: impl Fn(&str) -> Option<Loop>) -> Option<Self> {
        let first = track(NIGHT_MUSIC[0])?;
        let mut night = NIGHT_MUSIC.map(|_| None);
        for (slot, name) in night.iter_mut().zip(NIGHT_MUSIC).skip(1) {
            *slot = track(name);
        }
        night[0] = Some(first);
        Some(Self {
            night,
            dawn: track(DAWN_MUSIC),
            level: 0.0,
            layers: [0.0; NIGHT_MUSIC.len() - 1],
            dawned: 0.0,
        })
    }

    /// The next frame, `dt` seconds after the last.
    pub fn next(&mut self, mood: Mood, dt: f32) -> [f32; 2] {
        let toward = |level: &mut f32, to: f32, rate: f32| {
            *level += (to - *level) * (dt * rate).min(1.0);
        };
        let level = if mood.dread > 0.0 {
            GAIN * (0.33 + 0.67 * mood.dread)
        } else {
            CALM * mood.on
        };
        toward(&mut self.level, level, 0.5);
        for (layer, (from, by)) in self.layers.iter_mut().zip(COMES_IN) {
            let to = ((mood.dread - from) / (by - from)).clamp(0.0, 1.0);
            toward(layer, to, if to > *layer { RISE } else { FALL });
        }
        let mut out = [0.0; 2];
        if let Some(dawn) = &mut self.dawn {
            let (to, rate) = if mood.dawn {
                (1.0, DAWN_IN)
            } else {
                (0.0, DAWN_OUT)
            };
            toward(&mut self.dawned, to, rate);
            if !mood.dawn && self.dawned < SILENT {
                self.dawned = 0.0;
                dawn.rewind();
            } else if self.level >= SILENT {
                add(&mut out, dawn.next(), self.level * self.dawned);
            }
        }
        let night = self.level * (1.0 - self.dawned);
        if night < SILENT {
            return out;
        }
        // The layers move on together or not at all, so one slow decoder can't put them out of step.
        if self
            .night
            .iter_mut()
            .flatten()
            .any(|l| l.ready() == Next::Waiting)
        {
            return out;
        }
        let shares = std::iter::once(1.0).chain(self.layers);
        for (layer, share) in self.night.iter_mut().zip(shares) {
            if let Some(layer) = layer {
                add(&mut out, layer.next(), night * share);
            }
        }
        out
    }
}

fn add(out: &mut [f32; 2], f: [f32; 2], gain: f32) {
    out[0] += f[0] * gain;
    out[1] += f[1] * gain;
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// A tone of `secs`, then as long again of silence, as an Ogg Vorbis track, or None without sox.
    fn tone(name: &str, hz: u32, secs: f32) -> Option<Vec<u8>> {
        let file = std::env::temp_dir().join(format!("lh-{name}-{}.ogg", std::process::id()));
        let made = std::process::Command::new("sox")
            .args(["-n", "-r", "48000", "-c", "2"])
            .arg(&file)
            .args(["synth", &secs.to_string(), "sine", &hz.to_string()])
            .args(["pad", "0", &secs.to_string()])
            .status()
            .is_ok_and(|s| s.success());
        let bytes = made.then(|| std::fs::read(&file).unwrap());
        std::fs::remove_file(&file).ok();
        if bytes.is_none() {
            eprintln!("sox isn't installed; skipping");
        }
        bytes
    }

    fn score(files: &[(&str, &Vec<u8>)]) -> Score {
        Score::open(|name| {
            let (_, bytes) = files.iter().find(|(n, _)| *n == name)?;
            Some(Loop::open(bytes.to_vec(), RATE)?.waiting())
        })
        .unwrap()
    }

    /// The loudest of `secs` more of `s`.
    fn peak(s: &mut Score, dread: f32, dawn: bool, secs: f32) -> f32 {
        let mood = Mood {
            dread,
            dawn,
            on: 1.0,
        };
        (0..(secs * RATE) as usize)
            .map(|_| s.next(mood, 1.0 / RATE)[0].abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn layers_come_in_with_the_danger_in_step_and_go_out_after_it() {
        let Some(t) = tone("layer", 440, 0.25) else {
            return;
        };
        let all = NIGHT_MUSIC.map(|n| (n, &t));
        let (mut layered, mut alone) = (score(&all), score(&all[..1]));
        for (dread, layers) in [(0.3, 1.0), (0.68, 2.0), (1.0, 3.0), (0.3, 1.0)] {
            peak(&mut layered, dread, false, 30.0);
            peak(&mut alone, dread, false, 30.0);
            let share = peak(&mut layered, dread, false, 0.5) / peak(&mut alone, dread, false, 0.5);
            assert!((share - layers).abs() < 0.05, "{share} layers at {dread}");
        }
    }

    #[test]
    fn dawn_takes_over_from_its_start_every_time() {
        let (Some(night), Some(dawn)) = (tone("night", 440, 0.25), tone("dawn", 660, 2.0)) else {
            return;
        };
        let mut s = score(&[(NIGHT_MUSIC[0], &night), (DAWN_MUSIC, &dawn)]);
        for _ in 0..2 {
            peak(&mut s, 0.9, false, 20.0);
            peak(&mut s, 0.9, true, 1.0);
            assert!(peak(&mut s, 0.9, true, 0.9) > 0.3, "its tone comes first");
            peak(&mut s, 0.9, true, 0.2);
            let gap = peak(&mut s, 0.9, true, 1.8);
            assert!(gap < 0.01, "then its silence, and no night: {gap}");
        }
    }

    #[test]
    fn a_layer_that_wont_play_leaves_the_rest_playing() {
        let Some(t) = tone("broken", 440, 0.25) else {
            return;
        };
        let mut s = score(&[(NIGHT_MUSIC[0], &t), (NIGHT_MUSIC[1], &t[..60].to_vec())]);
        assert!(peak(&mut s, 1.0, false, 5.0) > 0.3);
    }
}
