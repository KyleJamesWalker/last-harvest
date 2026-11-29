//! The edits, one channel at a time.

use std::f32::consts::{PI, TAU};

/// Taps either side of a resampled sample.
const SINC_HALF: i64 = 16;
/// Points of the resampling kernel's table between two taps.
const KERNEL_STEPS: usize = 256;

/// `x` read every `step` samples: above 1 plays it faster and higher, below 1 slower and lower. A windowed sinc,
/// narrowed when speeding up so nothing folds back down as noise.
pub fn resample(x: &[f32], step: f64) -> Vec<f32> {
    if x.is_empty() || step <= 0.0 {
        return Vec::new();
    }
    if (step - 1.0).abs() < 1e-9 {
        return x.to_vec();
    }
    let n = (x.len() as f64 / step).round().max(1.0) as usize;
    let cut = (1.0 / step).min(1.0);
    let half = (SINC_HALF as f64 / cut).ceil() as i64;
    let span = half as f64 + 1.0;
    let kernel = |t: f64| {
        if t >= span {
            return 0.0;
        }
        let w = t / span;
        let blackman = 0.42
            + 0.5 * (std::f64::consts::PI * w).cos()
            + 0.08 * (2.0 * std::f64::consts::PI * w).cos();
        let a = std::f64::consts::PI * t * cut;
        let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
        (cut * sinc * blackman) as f32
    };
    let table: Vec<f32> = (0..=(span as usize + 1) * KERNEL_STEPS)
        .map(|j| kernel(j as f64 / KERNEL_STEPS as f64))
        .collect();
    (0..n)
        .map(|i| {
            let pos = i as f64 * step;
            let mid = pos.floor() as i64;
            let mut sum = 0.0f32;
            for k in (mid - half + 1).max(0)..=(mid + half).min(x.len() as i64 - 1) {
                let f = (pos - k as f64).abs() * KERNEL_STEPS as f64;
                let j = f as usize;
                let frac = (f - j as f64) as f32;
                let h = table[j] + (table[j + 1] - table[j]) * frac;
                sum += x[k as usize] * h;
            }
            sum
        })
        .collect()
}

pub fn gain(x: &mut [f32], db: f32) {
    let g = from_db(db);
    x.iter_mut().for_each(|s| *s *= g);
}

pub fn from_db(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Removes the offset that sits the waveform off center.
pub fn dc(x: &mut [f32]) {
    if x.is_empty() {
        return;
    }
    let mean = x.iter().sum::<f32>() / x.len() as f32;
    x.iter_mut().for_each(|s| *s -= mean);
}

#[derive(Clone, Copy)]
pub enum Pass {
    Low,
    High,
}

/// A 12 dB an octave filter at `hz`.
pub fn filter(x: &mut [f32], rate: u32, hz: f32, pass: Pass) {
    let hz = hz.clamp(1.0, rate as f32 * 0.49);
    let w0 = TAU * hz / rate as f32;
    let (sin, cos) = w0.sin_cos();
    let alpha = sin / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
    let (b0, b1, b2) = match pass {
        Pass::Low => ((1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0),
        Pass::High => ((1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0),
    };
    let (a0, a1, a2) = (1.0 + alpha, -2.0 * cos, 1.0 - alpha);
    let (b0, b1, b2, a1, a2) = (b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0);
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for s in x.iter_mut() {
        let y = b0 * *s + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        (x2, x1, y2, y1) = (x1, *s, y1, y);
        *s = y;
    }
}

/// Fades in over the first `n` samples, or out over the last, on a quarter sine.
pub fn fade(x: &mut [f32], n: usize, out: bool) {
    let n = n.min(x.len());
    let len = x.len();
    for i in 0..n {
        let g = (PI / 2.0 * i as f32 / n as f32).sin();
        let at = if out { len - 1 - i } else { i };
        x[at] *= g;
    }
}

/// Soft clipping: 0 leaves the sound alone, 1 drives it hard into a fuzz.
pub fn distort(x: &mut [f32], drive: f32) {
    if drive <= 0.0 {
        return;
    }
    let k = 1.0 + drive * 30.0;
    let norm = k.tanh();
    x.iter_mut().for_each(|s| *s = (k * *s).tanh() / norm);
}

/// Fewer levels and a held sample: the grit of old hardware.
pub fn crush(x: &mut [f32], bits: f32, hold: usize) {
    let q = 2f32.powf(bits.clamp(1.0, 24.0) - 1.0);
    let hold = hold.max(1);
    let mut held = 0.0;
    for (i, s) in x.iter_mut().enumerate() {
        if i % hold == 0 {
            held = (*s * q).round() / q;
        }
        *s = held;
    }
}

/// Silences what stays under `db`, opening in a few milliseconds and closing over a tenth of a second.
pub fn gate(x: &mut [f32], rate: u32, db: f32) {
    let open = from_db(db);
    let (env_fall, att, rel) = (
        (-1.0 / (0.01 * rate as f32)).exp(),
        1.0 - (-1.0 / (0.003 * rate as f32)).exp(),
        1.0 - (-1.0 / (0.1 * rate as f32)).exp(),
    );
    let (mut env, mut g) = (0.0f32, 0.0f32);
    for s in x.iter_mut() {
        env = s.abs().max(env * env_fall);
        let want = if env > open { 1.0 } else { 0.0 };
        g += (want - g) * if want > g { att } else { rel };
        *s *= g;
    }
}

/// Repeats that die away, appended past the end until they fall under -60 dB or four seconds.
pub fn echo(x: &[f32], rate: u32, delay: f32, feedback: f32, mix: f32) -> Vec<f32> {
    let d = ((delay * rate as f32) as usize).max(1);
    let fb = feedback.clamp(0.0, 0.95);
    let repeats = if fb > 0.0 {
        ((0.001f32).ln() / fb.ln()).ceil() as usize
    } else {
        1
    };
    let tail = (d * repeats).min(4 * rate as usize);
    let mut wet = vec![0.0; x.len() + tail];
    for i in 0..wet.len() {
        let back = i
            .checked_sub(d)
            .map_or(0.0, |j| x.get(j).copied().unwrap_or(0.0) + fb * wet[j]);
        wet[i] = back;
    }
    (0..wet.len())
        .map(|i| x.get(i).copied().unwrap_or(0.0) + mix * wet[i])
        .collect()
}

/// A small room to a long hall, by `size` from 0 to 1, with its tail appended: four combs into two all-passes.
pub fn reverb(x: &[f32], rate: u32, size: f32, mix: f32) -> Vec<f32> {
    let scale = rate as f32 / 44_100.0;
    let feedback = 0.7 + 0.28 * size.clamp(0.0, 1.0);
    let tail = ((0.3 + 2.0 * size) * rate as f32) as usize;
    let n = x.len() + tail;
    let input = |i: usize| x.get(i).copied().unwrap_or(0.0);
    let mut wet = vec![0.0f32; n];
    for len in [1116, 1188, 1277, 1356] {
        let len = ((len as f32 * scale) as usize).max(1);
        let (mut buf, mut low) = (vec![0.0f32; len], 0.0f32);
        for (i, w) in wet.iter_mut().enumerate() {
            let out = buf[i % len];
            low = out * 0.7 + low * 0.3;
            buf[i % len] = input(i) + low * feedback;
            *w += out * 0.25;
        }
    }
    for len in [556, 441] {
        let len = ((len as f32 * scale) as usize).max(1);
        let mut buf = vec![0.0f32; len];
        for (i, w) in wet.iter_mut().enumerate() {
            let held = buf[i % len];
            let out = held - *w;
            buf[i % len] = *w + held * 0.5;
            *w = out;
        }
    }
    (0..n)
        .map(|i| input(i) * (1.0 - mix * 0.5) + wet[i] * mix)
        .collect()
}

/// Adds `other` into `x` from `at` samples in (before the start when negative), growing `x` to hold it.
pub fn mix_in(x: &mut Vec<f32>, other: &[f32], at: i64, gain: f32) {
    let skip = (-at).max(0) as usize;
    let start = at.max(0) as usize;
    let other = other.get(skip..).unwrap_or(&[]);
    if x.len() < start + other.len() {
        x.resize(start + other.len(), 0.0);
    }
    for (i, s) in other.iter().enumerate() {
        x[start + i] += s * gain;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn resampling_keeps_a_tone_and_scales_its_length() {
        let x = sine(44_100, 1000.0, 44_100);
        let y = resample(&x, 0.5);
        assert_eq!(y.len(), 88_200);
        let pcm = crate::Pcm::mono(44_100, y);
        assert!((crate::dominant_hz(&pcm) - 500.0).abs() < 2.0);
    }

    #[test]
    fn speeding_up_drops_what_would_fold_back() {
        // 15 kHz at double speed would alias to 14.1 kHz at 44.1; the narrowed sinc removes it instead.
        let x = sine(44_100, 15_000.0, 44_100);
        let y = resample(&x, 2.0);
        assert!(rms(&y[200..y.len() - 200]) < 0.05, "{}", rms(&y));
    }

    #[test]
    fn a_lowpass_keeps_the_low_tone_and_cuts_the_high() {
        let mut low = sine(44_100, 200.0, 44_100);
        let mut high = sine(44_100, 8000.0, 44_100);
        filter(&mut low, 44_100, 1000.0, Pass::Low);
        filter(&mut high, 44_100, 1000.0, Pass::Low);
        assert!(rms(&low[1000..]) > 0.65);
        assert!(rms(&high[1000..]) < 0.05);
        let mut hum = sine(44_100, 50.0, 44_100);
        filter(&mut hum, 44_100, 400.0, Pass::High);
        assert!(rms(&hum[4000..]) < 0.05);
    }

    #[test]
    fn dc_centers_and_gain_scales() {
        let mut x: Vec<f32> = sine(8000, 100.0, 8000)
            .iter()
            .map(|s| s * 0.5 + 0.3)
            .collect();
        dc(&mut x);
        assert!((x.iter().sum::<f32>() / x.len() as f32).abs() < 1e-4);
        gain(&mut x, -6.0206);
        assert!((x.iter().fold(0f32, |m, s| m.max(s.abs())) - 0.25).abs() < 0.01);
    }

    #[test]
    fn fades_reach_silence_at_their_ends() {
        let mut x = vec![1.0; 100];
        fade(&mut x, 10, false);
        fade(&mut x, 10, true);
        assert_eq!((x[0], x[99]), (0.0, 0.0));
        assert!(x[10..90].iter().all(|s| *s == 1.0));
    }

    #[test]
    fn a_gate_silences_the_hiss_between_sounds() {
        let rate = 8000;
        let mut x: Vec<f32> = (0..rate as usize)
            .map(|i| if i % 2 == 0 { 0.002 } else { -0.002 })
            .collect();
        x.extend(sine(rate, 200.0, 4000).iter().map(|s| s * 0.5));
        gate(&mut x, rate, -30.0);
        assert!(rms(&x[2000..7000]) < 0.0005);
        assert!(rms(&x[9000..11_000]) > 0.3);
    }

    #[test]
    fn echo_and_reverb_ring_on_past_the_end() {
        let mut click = vec![0.0; 100];
        click[0] = 1.0;
        let e = echo(&click, 1000, 0.1, 0.5, 1.0);
        assert!(e.len() > 1000);
        assert!((e[100] - 1.0).abs() < 1e-6 && (e[200] - 0.5).abs() < 1e-6);
        let r = reverb(&click, 44_100, 0.5, 0.5);
        assert!(r.len() > 44_100);
        assert!(r[5000..].iter().any(|s| s.abs() > 1e-4));
    }

    #[test]
    fn crush_and_distort_change_a_sound_only_when_asked() {
        let x = sine(8000, 100.0, 800);
        let mut d = x.clone();
        distort(&mut d, 0.0);
        assert_eq!(d, x);
        distort(&mut d, 1.0);
        assert!(d.iter().all(|s| s.abs() <= 1.0) && rms(&d) > rms(&x));
        let mut c = x.clone();
        crush(&mut c, 2.0, 4);
        assert!(c.chunks(4).all(|w| w.iter().all(|s| *s == w[0])));
    }

    #[test]
    fn a_layer_before_the_start_is_cut_and_one_after_the_end_extends() {
        let mut x = vec![1.0; 4];
        mix_in(&mut x, &[1.0, 1.0, 1.0], -1, 0.5);
        assert_eq!(x, vec![1.5, 1.5, 1.0, 1.0]);
        mix_in(&mut x, &[2.0], 6, 1.0);
        assert_eq!(x, vec![1.5, 1.5, 1.0, 1.0, 0.0, 0.0, 2.0]);
    }
}
