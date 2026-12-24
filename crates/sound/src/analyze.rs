//! Numbers that describe a sound, for the editor to draw and an agent to read.

use rustfft::FftPlanner;
use rustfft::num_complex::Complex;

use crate::Pcm;

/// Decibels for an amplitude, floored at -120.
pub fn db(a: f32) -> f32 {
    if a <= 1e-6 { -120.0 } else { 20.0 * a.log10() }
}

pub fn peak_db(pcm: &Pcm) -> f32 {
    db(pcm
        .chans
        .iter()
        .flatten()
        .fold(0.0f32, |m, s| m.max(s.abs())))
}

pub fn rms_db(pcm: &Pcm) -> f32 {
    let n = pcm.chans.iter().map(Vec::len).sum::<usize>().max(1);
    db((pcm.chans.iter().flatten().map(|s| s * s).sum::<f32>() / n as f32).sqrt())
}

/// The lowest and highest sample in each of `n` even slices of the sound, channels mixed, for a waveform.
pub fn columns(pcm: &Pcm, n: usize) -> Vec<(f32, f32)> {
    let x = pcm.mixed();
    if x.is_empty() || n == 0 {
        return vec![(0.0, 0.0); n];
    }
    (0..n)
        .map(|c| {
            let a = c * x.len() / n;
            let b = ((c + 1) * x.len() / n).max(a + 1).min(x.len());
            x[a..b]
                .iter()
                .fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(*s), hi.max(*s)))
        })
        .collect()
}

/// A stretch of a recording that holds a sound, by frame.
pub type Region = (usize, usize);

/// Loudness every 10 ms, in dB.
fn envelope(x: &[f32], rate: u32) -> (usize, Vec<f32>) {
    let w = (rate as usize / 100).max(1);
    let env = x
        .chunks(w)
        .map(|c| db((c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt()))
        .collect();
    (w, env)
}

/// The sounds in a recording with quiet between them: each stretch louder than `threshold` dB, joined across
/// gaps shorter than `gap` seconds, at least `min` seconds long, widened by `pad` seconds either side.
pub fn regions(pcm: &Pcm, threshold: f32, gap: f32, min: f32, pad: f32) -> Vec<Region> {
    let x = pcm.mixed();
    let (w, env) = envelope(&x, pcm.rate);
    let secs = |s: f32| (s * pcm.rate as f32) as usize;
    let mut found: Vec<Region> = Vec::new();
    let mut start = None;
    for (i, e) in env.iter().chain(std::iter::once(&-120.0)).enumerate() {
        match (start, *e > threshold) {
            (None, true) => start = Some(i * w),
            (Some(s), false) => {
                let end = (i * w).min(x.len());
                match found.last_mut() {
                    Some(last) if s - last.1 < secs(gap) => last.1 = end,
                    _ => found.push((s, end)),
                }
                start = None;
            }
            _ => {}
        }
    }
    found
        .into_iter()
        .filter(|(a, b)| b - a >= secs(min))
        .map(|(a, b)| (a.saturating_sub(secs(pad)), (b + secs(pad)).min(x.len())))
        .collect()
}

/// Where the sound starts and ends once the quiet before and after it, under `threshold` dB, is cut, keeping
/// `pad` seconds of it.
pub fn trim_bounds(pcm: &Pcm, threshold: f32, pad: f32) -> Option<Region> {
    let r = regions(pcm, threshold, f32::MAX, 0.0, pad);
    Some((r.first()?.0, r.last()?.1))
}

fn spectrum(x: &[f32]) -> Vec<f32> {
    let n = x.len();
    let mut buf: Vec<Complex<f32>> = x
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let w = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos();
            Complex::new(s * w, 0.0)
        })
        .collect();
    FftPlanner::new().plan_fft_forward(n).process(&mut buf);
    buf[..n / 2].iter().map(|c| c.norm()).collect()
}

/// The strongest frequency in the sound, in Hz.
pub fn dominant_hz(pcm: &Pcm) -> f32 {
    let x = pcm.mixed();
    let n = x
        .len()
        .min(1 << 16)
        .next_power_of_two()
        .min(x.len().next_power_of_two());
    if n < 64 {
        return 0.0;
    }
    let mut seg = x[..x.len().min(n)].to_vec();
    seg.resize(n, 0.0);
    let mag = spectrum(&seg);
    let (k, _) = mag
        .iter()
        .enumerate()
        .skip(1)
        .fold((1, 0.0f32), |b, (i, m)| if *m > b.1 { (i, *m) } else { b });
    let (a, b, c) = (mag[k - 1], mag[k], mag.get(k + 1).copied().unwrap_or(0.0));
    let shift = if a - 2.0 * b + c != 0.0 {
        0.5 * (a - c) / (a - 2.0 * b + c)
    } else {
        0.0
    };
    (k as f32 + shift) * pcm.rate as f32 / n as f32
}

/// Loudness in dB over time and frequency: `width` columns of `height` rows, low frequencies last, rows spread
/// evenly in pitch from 40 Hz to the top.
pub fn spectrogram(pcm: &Pcm, width: usize, height: usize) -> Vec<Vec<f32>> {
    const N: usize = 1024;
    let x = pcm.mixed();
    let nyquist = pcm.rate as f32 / 2.0;
    let bin_of = |row: usize| {
        let t = 1.0 - row as f32 / height.max(1) as f32;
        let hz = 40.0 * (nyquist / 40.0).powf(t);
        ((hz / nyquist * (N / 2) as f32) as usize).min(N / 2 - 1)
    };
    (0..width)
        .map(|c| {
            let mid = c * x.len() / width.max(1);
            let start = mid.saturating_sub(N / 2);
            let mut seg: Vec<f32> = x
                .get(start..(start + N).min(x.len()))
                .unwrap_or(&[])
                .to_vec();
            seg.resize(N, 0.0);
            let mag = spectrum(&seg);
            (0..height)
                .map(|r| db(mag[bin_of(r)] / (N as f32 / 4.0)))
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn burst(rate: u32, at: f32, len: f32, total: f32) -> Pcm {
        let n = (rate as f32 * total) as usize;
        Pcm::mono(
            rate,
            (0..n)
                .map(|i| {
                    let t = i as f32 / rate as f32;
                    if t >= at && t < at + len {
                        0.5 * (std::f32::consts::TAU * 300.0 * t).sin()
                    } else {
                        0.0
                    }
                })
                .collect(),
        )
    }

    #[test]
    fn regions_find_each_sound_in_a_recording() {
        let mut p = burst(44_100, 0.2, 0.3, 3.0);
        let second = burst(44_100, 1.4, 0.5, 3.0);
        let third = burst(44_100, 2.5, 0.01, 3.0);
        for (a, (b, c)) in p.chans[0]
            .iter_mut()
            .zip(second.chans[0].iter().zip(&third.chans[0]))
        {
            *a += b + c;
        }
        let r = regions(&p, -40.0, 0.25, 0.05, 0.0);
        assert_eq!(r.len(), 2, "{r:?}");
        let secs = |f: usize| f as f32 / 44_100.0;
        assert!((secs(r[0].0) - 0.2).abs() < 0.02 && (secs(r[0].1) - 0.5).abs() < 0.02);
        assert!((secs(r[1].0) - 1.4).abs() < 0.02 && (secs(r[1].1) - 1.9).abs() < 0.02);
        let t = trim_bounds(&p, -40.0, 0.05).unwrap();
        assert!(
            (secs(t.0) - 0.15).abs() < 0.02 && (secs(t.1) - 2.56).abs() < 0.03,
            "{t:?}"
        );
    }

    #[test]
    fn levels_and_columns_describe_the_waveform() {
        let p = burst(8000, 0.0, 1.0, 1.0);
        assert!((peak_db(&p) - db(0.5)).abs() < 0.1);
        assert!((rms_db(&p) - db(0.5 / 2f32.sqrt())).abs() < 0.2);
        let c = columns(&p, 10);
        assert_eq!(c.len(), 10);
        assert!(c.iter().all(|(lo, hi)| *lo < -0.45 && *hi > 0.45));
        assert_eq!(peak_db(&Pcm::mono(8000, vec![0.0; 10])), -120.0);
    }

    #[test]
    fn a_spectrogram_lights_the_row_of_its_tone() {
        let p = burst(44_100, 0.0, 1.0, 1.0);
        let s = spectrogram(&p, 4, 64);
        let loudest = s[1]
            .iter()
            .enumerate()
            .fold(
                (0, f32::MIN),
                |b, (i, v)| if *v > b.1 { (i, *v) } else { b },
            )
            .0;
        let hz = 40.0 * (22_050f32 / 40.0).powf(1.0 - loudest as f32 / 64.0);
        assert!((hz / 300.0).log2().abs() < 0.15, "{hz}");
    }
}
