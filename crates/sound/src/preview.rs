//! A sound played over and over the way the game would: a variation picked at random each time, a few percent
//! sharp or flat, placed in the world when asked, over the ambience, at the game's mix level.

use crate::{Pcm, dsp};

pub struct Audition {
    /// How many times it plays.
    pub plays: usize,
    /// Seconds from one start to the next: under a sound's length, the plays overlap like rapid fire.
    pub gap: f32,
    /// The fraction each play goes sharp or flat at most.
    pub jitter: f32,
    /// Each play pans and fades as if from somewhere around the player.
    pub placed: bool,
    /// The ambience under it, and its level.
    pub bed: Option<(Pcm, f32)>,
    /// The game's level for everything at full volume.
    pub mix: f32,
    pub rate: u32,
    pub seed: u32,
}

impl Default for Audition {
    fn default() -> Self {
        Self {
            plays: 6,
            gap: 0.7,
            jitter: 0.05,
            placed: false,
            bed: None,
            mix: 1.0,
            rate: 44_100,
            seed: 0x9e37_79b9,
        }
    }
}

/// The audition as one stereo sound.
pub fn audition(variants: &[Pcm], a: &Audition) -> Pcm {
    let mut seed = a.seed.max(1);
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    };
    let longest = variants.iter().map(|v| v.secs()).fold(0.0f32, f32::max);
    let secs = a.gap * a.plays.saturating_sub(1) as f32 + longest * (1.0 + a.jitter) + 0.25;
    let n = (secs * a.rate as f32) as usize;
    let mut out = [vec![0.0f32; n], vec![0.0f32; n]];
    if !variants.is_empty() {
        for play in 0..a.plays {
            let pick = ((random() * 0.5 + 0.5) * variants.len() as f32) as usize;
            let v = &variants[pick.min(variants.len() - 1)];
            let k = 1.0 + random() * a.jitter;
            let (pan, gain) = if a.placed {
                (random(), 0.35 + 0.65 * random().abs())
            } else {
                (0.0, 1.0)
            };
            let step = v.rate as f64 / a.rate as f64 * k as f64;
            let chans: Vec<Vec<f32>> = v.chans.iter().map(|c| dsp::resample(c, step)).collect();
            let at = (play as f32 * a.gap * a.rate as f32) as usize;
            for (side, o) in out.iter_mut().enumerate() {
                let c = &chans[side.min(chans.len() - 1)];
                let law = if side == 0 {
                    (1.0 - pan).min(1.0)
                } else {
                    (1.0 + pan).min(1.0)
                };
                for (i, s) in c.iter().enumerate() {
                    if let Some(o) = o.get_mut(at + i) {
                        *o += s * gain * law;
                    }
                }
            }
        }
    }
    if let Some((bed, level)) = &a.bed {
        let bed = bed.resampled(a.rate);
        if !bed.is_empty() {
            for (side, o) in out.iter_mut().enumerate() {
                let c = &bed.chans[side.min(bed.chans.len() - 1)];
                for (i, s) in o.iter_mut().enumerate() {
                    *s += c[i % c.len()] * level;
                }
            }
        }
    }
    for o in out.iter_mut() {
        o.iter_mut()
            .for_each(|s| *s = (*s * a.mix).clamp(-1.0, 1.0));
    }
    Pcm {
        rate: a.rate,
        chans: out.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_play_lands_on_its_beat_and_varies_a_little() {
        let click = Pcm::mono(44_100, vec![1.0; 441]);
        let out = audition(
            &[click],
            &Audition {
                plays: 3,
                gap: 0.5,
                ..Default::default()
            },
        );
        assert_eq!(out.chans.len(), 2);
        for beat in [0usize, 22_050, 44_100] {
            assert!(out.chans[0][beat + 10] > 0.5, "a play at {beat}");
        }
        assert!(out.chans[0][11_000].abs() < 1e-3, "quiet between plays");
    }

    #[test]
    fn placed_plays_pan_and_the_bed_runs_under_everything() {
        let tone = Pcm::mono(8000, vec![0.5; 800]);
        let bed = Pcm::mono(8000, vec![0.1; 100]);
        let out = audition(
            &[tone],
            &Audition {
                plays: 8,
                gap: 0.2,
                placed: true,
                bed: Some((bed, 0.5)),
                rate: 8000,
                ..Default::default()
            },
        );
        let differs = (0..8).any(|p| {
            let i = p * 1600 + 50;
            (out.chans[0][i] - out.chans[1][i]).abs() > 0.05
        });
        assert!(differs, "some play is off center");
        let tail = out.len() - 10;
        assert!(
            (out.chans[0][tail] - 0.05).abs() < 1e-3,
            "the bed alone at the end"
        );
    }
}
