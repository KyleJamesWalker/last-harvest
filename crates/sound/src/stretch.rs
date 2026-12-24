//! Changing a sound's length without its pitch, and its pitch without its length, by overlapping slices of it
//! where they line up best (WSOLA).

use crate::dsp::resample;

/// `x` made `ratio` times as long at the same pitch.
pub fn stretch(x: &[f32], rate: u32, ratio: f32) -> Vec<f32> {
    let ratio = ratio.clamp(0.1, 10.0);
    // A slice of 30 ms holds a few cycles of a low voice; a clip shorter than two of them only resamples.
    let win = ((rate as f32 * 0.03) as usize).min(x.len() / 2) & !1;
    if win < 32 || (ratio - 1.0).abs() < 1e-4 {
        return if (ratio - 1.0).abs() < 1e-4 {
            x.to_vec()
        } else {
            resample(x, 1.0 / ratio as f64)
        };
    }
    let hop_out = win / 2;
    let hop_in = hop_out as f32 / ratio;
    let seek = win / 4;
    let out_len = (x.len() as f32 * ratio).round() as usize;
    let mut out = vec![0.0f32; out_len + win];
    let mut weight = vec![0.0f32; out_len + win];
    let hann: Vec<f32> = (0..win)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / win as f32).cos())
        .collect();
    let at = |i: i64| {
        usize::try_from(i)
            .ok()
            .and_then(|i| x.get(i))
            .copied()
            .unwrap_or(0.0)
    };
    let mut prev: i64 = 0;
    let frames = out_len / hop_out + 1;
    for k in 0..frames {
        let target = (k as f32 * hop_in) as i64;
        let best = if k == 0 {
            0
        } else {
            // The slice that best continues what the last one would have played next.
            let natural = prev + hop_out as i64;
            let score = |d: i64| -> f32 {
                let start = target + d;
                if start < 0 {
                    return f32::MIN;
                }
                (0..hop_out as i64)
                    .step_by(4)
                    .map(|i| at(start + i) * at(natural + i))
                    .sum()
            };
            let seek = seek as i64;
            let mut best = (-seek..=seek)
                .step_by(3)
                .map(|d| (d, score(d)))
                .fold((0i64, f32::MIN), |b, c| if c.1 > b.1 { c } else { b });
            for d in [best.0 - 2, best.0 - 1, best.0 + 1, best.0 + 2] {
                let s = score(d);
                if d.abs() <= seek && s > best.1 {
                    best = (d, s);
                }
            }
            best.0
        };
        let start = target + best;
        let o = k * hop_out;
        for i in 0..win {
            if o + i >= out.len() {
                break;
            }
            out[o + i] += at(start + i as i64) * hann[i];
            weight[o + i] += hann[i];
        }
        prev = start;
    }
    out.truncate(out_len);
    for (s, w) in out.iter_mut().zip(&weight) {
        if *w > 1e-3 {
            *s /= w;
        }
    }
    out
}

/// `x` moved `semitones` up or down at the same length.
pub fn pitch(x: &[f32], rate: u32, semitones: f32) -> Vec<f32> {
    if semitones.abs() < 1e-4 {
        return x.to_vec();
    }
    let ratio = 2f32.powf(semitones / 12.0);
    let mut y = resample(&stretch(x, rate, ratio), ratio as f64);
    y.resize(x.len(), 0.0);
    y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pcm, dominant_hz};

    fn sine(rate: u32, hz: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| 0.5 * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn stretching_keeps_the_pitch_and_changes_the_length() {
        let x = sine(44_100, 440.0, 44_100);
        for ratio in [0.5, 1.5, 2.0] {
            let y = stretch(&x, 44_100, ratio);
            assert_eq!(y.len(), (44_100.0 * ratio) as usize);
            let hz = dominant_hz(&Pcm::mono(44_100, y));
            assert!((hz - 440.0).abs() < 4.0, "{ratio}: {hz}");
        }
    }

    #[test]
    fn pitch_moves_the_tone_and_keeps_the_length() {
        let x = sine(44_100, 440.0, 44_100);
        let up = pitch(&x, 44_100, 12.0);
        let down = pitch(&x, 44_100, -5.0);
        assert_eq!((up.len(), down.len()), (x.len(), x.len()));
        let hz_up = dominant_hz(&Pcm::mono(44_100, up));
        let hz_down = dominant_hz(&Pcm::mono(44_100, down));
        assert!((hz_up - 880.0).abs() < 8.0, "{hz_up}");
        assert!(
            (hz_down - 440.0 * 2f32.powf(-5.0 / 12.0)).abs() < 4.0,
            "{hz_down}"
        );
    }

    #[test]
    fn a_clip_too_short_for_a_slice_still_shifts() {
        let x = sine(44_100, 2000.0, 1000);
        let y = pitch(&x, 44_100, 12.0);
        assert_eq!(y.len(), x.len());
        assert!(stretch(&x, 44_100, 2.0).len() >= 1990);
    }
}
