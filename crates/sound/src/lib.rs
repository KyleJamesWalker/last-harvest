//! Sound takes and the recipes that turn them into the game's sound files, for the editors: decoding and encoding,
//! the edits a recipe lists, the numbers that describe a sound, and a preview mixed the way the game plays it.
//! Bytes and samples in, bytes and samples out; nothing here touches a file or a device.

mod analyze;
mod codec;
mod denoise;
mod dsp;
mod preview;
mod recipe;
mod stretch;
mod take;

pub use analyze::{
    Region, columns, db, dominant_hz, peak_db, regions, rms_db, spectrogram, trim_bounds,
};
#[cfg(not(target_arch = "wasm32"))]
pub use codec::ogg;
pub use codec::{decode, flac, wav};
pub use preview::{Audition, audition};
pub use recipe::{KINDS, Kind, Op, Param, Recipe, kind};
pub use take::{TakeMeta, next_id, slice_takes, valid_id};

/// Samples as floats from -1 to 1, one list per channel, all the same length.
#[derive(Clone, Debug, PartialEq)]
pub struct Pcm {
    pub rate: u32,
    pub chans: Vec<Vec<f32>>,
}

impl Pcm {
    pub fn mono(rate: u32, samples: Vec<f32>) -> Self {
        Self {
            rate,
            chans: vec![samples],
        }
    }

    /// Frames: samples per channel.
    pub fn len(&self) -> usize {
        self.chans.first().map_or(0, Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn secs(&self) -> f32 {
        self.len() as f32 / self.rate.max(1) as f32
    }

    /// The channels averaged into one.
    pub fn mixed(&self) -> Vec<f32> {
        let n = self.chans.len().max(1) as f32;
        (0..self.len())
            .map(|i| self.chans.iter().map(|c| c[i]).sum::<f32>() / n)
            .collect()
    }

    /// The frames from `start` up to `end`, kept inside the sound.
    pub fn slice(&self, start: usize, end: usize) -> Self {
        let end = end.min(self.len());
        let start = start.min(end);
        Self {
            rate: self.rate,
            chans: self.chans.iter().map(|c| c[start..end].to_vec()).collect(),
        }
    }

    /// The frame at `secs` seconds in, kept inside the sound.
    pub fn frame_at(&self, secs: f32) -> usize {
        ((secs.max(0.0) * self.rate as f32).round() as usize).min(self.len())
    }

    /// The same sound at another sample rate.
    pub fn resampled(&self, rate: u32) -> Self {
        if rate == self.rate || self.is_empty() {
            return Self {
                rate,
                chans: self.chans.clone(),
            };
        }
        let step = self.rate as f64 / rate as f64;
        Self {
            rate,
            chans: self.chans.iter().map(|c| dsp::resample(c, step)).collect(),
        }
    }
}
