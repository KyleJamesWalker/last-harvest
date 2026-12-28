//! The speakers and microphone of the sound pages, on this machine.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, SizedSample};

use sprite_editor::editor::{Editor, Playback};

/// Stereo frames playing, and how far in.
type Playing = Arc<Mutex<Option<(Vec<[f32; 2]>, usize)>>>;

/// The default output, opened at the first sound played.
pub struct Speaker {
    _stream: cpal::Stream,
    rate: u32,
    playing: Playing,
}

fn fill<T: SizedSample + cpal::FromSample<f32>>(playing: &Playing, out: &mut [T], channels: usize) {
    let mut guard = playing.lock().unwrap_or_else(|e| e.into_inner());
    for frame in out.chunks_mut(channels) {
        let s = match guard.as_mut() {
            Some((frames, at)) if *at < frames.len() => {
                *at += 1;
                frames[*at - 1]
            }
            _ => [0.0; 2],
        };
        for (c, o) in frame.iter_mut().enumerate() {
            *o = T::from_sample(s[c.min(1)]);
        }
    }
}

impl Speaker {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no output device")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let channels = config.channels as usize;
        let rate = config.sample_rate;
        let playing: Playing = Arc::new(Mutex::new(None));
        let p = playing.clone();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => device.build_output_stream(
                config,
                move |d: &mut [f32], _: &_| fill(&p, d, channels),
                |e| eprintln!("speaker: {e}"),
                None,
            ),
            SampleFormat::I16 => device.build_output_stream(
                config,
                move |d: &mut [i16], _: &_| fill(&p, d, channels),
                |e| eprintln!("speaker: {e}"),
                None,
            ),
            f => return Err(format!("unsupported output format {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            _stream: stream,
            rate,
            playing,
        })
    }

    pub fn handle(&self, p: Playback) {
        let next = match p {
            Playback::Play(pcm) => {
                let pcm = pcm.resampled(self.rate);
                let side = |c: usize| &pcm.chans[c.min(pcm.chans.len() - 1)];
                let frames = (0..pcm.len()).map(|i| [side(0)[i], side(1)[i]]).collect();
                Some((frames, 0))
            }
            Playback::Stop => None,
        };
        *self.playing.lock().unwrap_or_else(|e| e.into_inner()) = next;
    }
}

/// The default input, open while the recorder records.
pub struct Mic {
    _stream: cpal::Stream,
    pub rate: u32,
    pub chunks: Receiver<Vec<f32>>,
}

impl Mic {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("no microphone")?;
        let supported = device.default_input_config().map_err(|e| e.to_string())?;
        let config = supported.config();
        let channels = config.channels as usize;
        let rate = config.sample_rate;
        let (tx, chunks) = channel::<Vec<f32>>();
        let mono = move |d: &[f32]| {
            let chunk = d
                .chunks(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32)
                .collect();
            tx.send(chunk).ok();
        };
        let stream = match supported.sample_format() {
            SampleFormat::F32 => device.build_input_stream(
                config,
                move |d: &[f32], _: &_| mono(d),
                |e| eprintln!("mic: {e}"),
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                config,
                move |d: &[i16], _: &_| {
                    let f: Vec<f32> = d.iter().map(|s| *s as f32 / 32768.0).collect();
                    mono(&f)
                },
                |e| eprintln!("mic: {e}"),
                None,
            ),
            f => return Err(format!("unsupported input format {f:?}")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self {
            _stream: stream,
            rate,
            chunks,
        })
    }
}

/// Plays what the editor asks, opening the speaker the first time, and keeps the microphone open while it records.
pub struct SoundIo {
    /// Opens neither the speaker nor the microphone.
    silent: bool,
    speaker: Option<Speaker>,
    mic: Option<Mic>,
}

impl SoundIo {
    pub fn new(silent: bool) -> Self {
        Self {
            silent,
            speaker: None,
            mic: None,
        }
    }

    pub fn frame(&mut self, editor: &mut Editor) {
        if self.silent {
            editor.take_playback();
            if editor.wants_mic() {
                editor.mic_failed("a hidden editor opens no microphone");
            }
            return;
        }
        if let Some(p) = editor.take_playback() {
            if self.speaker.is_none() {
                match Speaker::open() {
                    Ok(s) => self.speaker = Some(s),
                    Err(e) => editor.say(format!("No sound out: {e}")),
                }
            }
            if let Some(s) = &self.speaker {
                s.handle(p);
            }
        }
        match (editor.wants_mic(), self.mic.is_some()) {
            (true, false) => match Mic::open() {
                Ok(m) => self.mic = Some(m),
                Err(e) => editor.mic_failed(&e),
            },
            (false, true) => self.mic = None,
            _ => {}
        }
        if let Some(m) = &self.mic {
            for chunk in m.chunks.try_iter() {
                editor.feed_mic(&chunk, m.rate);
            }
        }
    }
}
