//! Noise reduction with the RNNoise network: steady hiss, hum and room noise drop away, voices stay.

use nnnoiseless::DenoiseState;

use crate::dsp::resample;

const RATE: u32 = 48_000;
const FRAME: usize = DenoiseState::FRAME_SIZE;

/// `x` at `rate` with its noise reduced; `amount` from 0 (as it was) to 1 (fully cleaned).
pub fn denoise(x: &[f32], rate: u32, amount: f32) -> Vec<f32> {
    let amount = amount.clamp(0.0, 1.0);
    if x.is_empty() || amount == 0.0 {
        return x.to_vec();
    }
    let up = resample(x, rate as f64 / RATE as f64);
    // The network warms up over its first frames and answers a frame late, so it hears a frame of silence first
    // and the end is padded to let the last samples out.
    let mut input = vec![0.0f32; FRAME];
    input.extend(up.iter().map(|s| s * 32767.0));
    input.resize(input.len().div_ceil(FRAME) * FRAME + FRAME, 0.0);
    let mut state = DenoiseState::new();
    let mut wet = vec![0.0f32; input.len()];
    for (inp, out) in input.chunks(FRAME).zip(wet.chunks_mut(FRAME)) {
        state.process_frame(out, inp);
    }
    let wet: Vec<f32> = wet[2 * FRAME..2 * FRAME + up.len()]
        .iter()
        .map(|s| s / 32767.0)
        .collect();
    let mut back = resample(&wet, RATE as f64 / rate as f64);
    back.resize(x.len(), 0.0);
    x.iter()
        .zip(back)
        .map(|(dry, wet)| dry * (1.0 - amount) + wet * amount)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    /// Hiss from a fixed seed.
    fn hiss(n: usize, level: f32) -> Vec<f32> {
        let mut s = 0x2545_f491u32;
        (0..n)
            .map(|_| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                (s as f32 / u32::MAX as f32 * 2.0 - 1.0) * level
            })
            .collect()
    }

    #[test]
    fn the_cleaned_sound_lines_up_with_the_original() {
        let rate = 48_000u32;
        let mut x = vec![0.0f32; rate as usize];
        for (i, s) in x.iter_mut().enumerate().take(30_000).skip(20_000) {
            let t = i as f32 / rate as f32;
            *s = 0.4
                * ((std::f32::consts::TAU * 180.0 * t).sin()
                    + 0.5 * (std::f32::consts::TAU * 410.0 * t).sin());
        }
        let y = denoise(&x, rate, 1.0);
        let mut best = (0i64, f32::MIN);
        for lag in -1500i64..1500 {
            let s: f32 = (20_000..30_000)
                .map(|i| x[i] * y.get((i as i64 + lag) as usize).copied().unwrap_or(0.0))
                .sum();
            if s > best.1 {
                best = (lag, s);
            }
        }
        assert!(best.0.abs() < 48, "{best:?}");
    }

    #[test]
    fn hiss_on_its_own_drops_well_away() {
        let x = hiss(48_000, 0.05);
        let y = denoise(&x, 48_000, 1.0);
        assert_eq!(y.len(), x.len());
        assert!(
            rms(&y[9600..]) < rms(&x) * 0.5,
            "{} vs {}",
            rms(&y[9600..]),
            rms(&x)
        );
    }

    #[test]
    fn a_sound_stays_where_it_was_and_amount_zero_changes_nothing() {
        let rate = 44_100;
        let mut x = vec![0.0f32; rate as usize];
        // A buzzy voice-like burst from 0.4 s to 0.7 s.
        let r = rate as usize;
        for (i, s) in x.iter_mut().enumerate().take(r * 7 / 10).skip(r * 4 / 10) {
            let t = i as f32 / rate as f32;
            *s = 0.4
                * ((std::f32::consts::TAU * 180.0 * t).sin()
                    + 0.5 * (std::f32::consts::TAU * 360.0 * t).sin());
        }
        assert_eq!(denoise(&x, rate, 0.0), x);
        let y = denoise(&x, rate, 1.0);
        let energy = |v: &[f32], a: usize, b: usize| rms(&v[a..b]);
        assert!(
            energy(&y, r * 45 / 100, r * 65 / 100) > 0.05,
            "the burst survives"
        );
        assert!(
            energy(&y, r * 45 / 100, r * 65 / 100) > 10.0 * energy(&y, 0, r * 3 / 10),
            "and stays in place"
        );
    }
}
