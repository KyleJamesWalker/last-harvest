//! Long tracks that repeat under the effects, like music and the night's ambience. Each decodes on its own
//! thread a little ahead of playback, or in a web page as playback reaches it, so only a fraction of a second is
//! ever held in memory.

use std::io::Cursor;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicU32, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};

use lewton::inside_ogg::OggStreamReader;

/// Output frames per chunk the decoder hands over; a few are queued ahead.
const CHUNK: usize = 4096;
#[cfg(not(target_arch = "wasm32"))]
const QUEUED: usize = 4;
/// Output frames held back from the end of each pass, since Vorbis pads the end with silence to trim.
const HOLD: usize = 2048;

/// Whether a track has its next frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Ready,
    /// The decoder hasn't kept up.
    Waiting,
    /// The decoder has stopped for good.
    Ended,
}

pub struct Loop {
    /// Chunks, each with the take it is from.
    #[cfg(not(target_arch = "wasm32"))]
    rx: Receiver<(u32, Vec<[f32; 2]>)>,
    /// How often the track has been rewound; chunks of an earlier take are passed over.
    #[cfg(not(target_arch = "wasm32"))]
    take: Arc<AtomicU32>,
    /// Whether anything has played since the top.
    begun: bool,
    #[cfg(target_arch = "wasm32")]
    decoder: Decoder,
    buf: Vec<[f32; 2]>,
    at: usize,
    /// Waits on the decoder rather than playing silence, for audio rendered faster than real time.
    #[cfg(not(target_arch = "wasm32"))]
    wait: bool,
}

impl Loop {
    /// Starts decoding an Ogg Vorbis file over and over at `rate`, or None if it can't be read.
    pub fn open(bytes: impl Into<Arc<[u8]>>, rate: f32) -> Option<Self> {
        let bytes = bytes.into();
        let hdr = OggStreamReader::new(Cursor::new(&bytes)).ok()?.ident_hdr;
        // A track may come from anyone's mod: no channels, or no rate, would stall or spin the decoder.
        if hdr.audio_channels == 0 || !(1000..=384_000).contains(&hdr.audio_sample_rate) {
            return None;
        }
        let decoder = Decoder::new(bytes, rate);
        #[cfg(not(target_arch = "wasm32"))]
        let (tx, rx) = sync_channel(QUEUED);
        #[cfg(not(target_arch = "wasm32"))]
        let take = Arc::new(AtomicU32::new(0));
        #[cfg(not(target_arch = "wasm32"))]
        let wanted = take.clone();
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::Builder::new()
            .name("audio-loop".into())
            .spawn(move || {
                let (mut decoder, mut take) = (decoder, 0);
                loop {
                    let now = wanted.load(Ordering::Relaxed);
                    if now != take {
                        (decoder.pass, take) = (None, now);
                    }
                    let Some(chunk) = decoder.chunk() else {
                        return;
                    };
                    if tx.send((take, chunk)).is_err() {
                        return;
                    }
                }
            })
            .ok()?;
        Some(Self {
            #[cfg(not(target_arch = "wasm32"))]
            rx,
            #[cfg(not(target_arch = "wasm32"))]
            take,
            begun: false,
            #[cfg(target_arch = "wasm32")]
            decoder,
            buf: Vec::new(),
            at: 0,
            #[cfg(not(target_arch = "wasm32"))]
            wait: false,
        })
    }

    /// This track, its `next` waiting on the decoder, so every frame is the file's.
    pub fn waiting(self) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        return Self { wait: true, ..self };
        #[cfg(target_arch = "wasm32")]
        self
    }

    /// Whether `next` has a frame to give, fetching the next chunk if it needs one.
    pub fn ready(&mut self) -> Next {
        while self.at >= self.buf.len() {
            match self.fetch() {
                Ok(chunk) => (self.buf, self.at) = (chunk, 0),
                Err(why) => return why,
            }
        }
        Next::Ready
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn fetch(&mut self) -> Result<Vec<[f32; 2]>, Next> {
        loop {
            let (take, chunk) = if self.wait {
                self.rx.recv().map_err(|_| Next::Ended)?
            } else {
                self.rx.try_recv().map_err(|e| match e {
                    TryRecvError::Empty => Next::Waiting,
                    TryRecvError::Disconnected => Next::Ended,
                })?
            };
            if take == self.take.load(Ordering::Relaxed) {
                return Ok(chunk);
            }
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn fetch(&mut self) -> Result<Vec<[f32; 2]>, Next> {
        self.decoder.chunk().ok_or(Next::Ended)
    }

    /// The next frame, or silence if the decoder hasn't kept up.
    pub fn next(&mut self) -> [f32; 2] {
        if self.ready() != Next::Ready {
            return [0.0; 2];
        }
        self.begun = true;
        self.at += 1;
        self.buf[self.at - 1]
    }

    /// Goes back to the top, and keeps its first chunk at hand. Cheap to call again and again.
    pub fn rewind(&mut self) {
        if self.begun {
            (self.begun, self.at) = (false, self.buf.len());
            #[cfg(not(target_arch = "wasm32"))]
            self.take.fetch_add(1, Ordering::Relaxed);
            #[cfg(target_arch = "wasm32")]
            {
                self.decoder.pass = None;
            }
        }
        if self.at >= self.buf.len() {
            self.ready();
        }
    }
}

/// Decodes the file from the top, again and again, a chunk at a time.
struct Decoder {
    bytes: Arc<[u8]>,
    rate: f32,
    pass: Option<Pass>,
    /// A pass yielded nothing, so every pass would: a track trimmed to nothing plays as silence.
    silent: bool,
}

/// One pass through the file.
struct Pass {
    reader: OggStreamReader<Cursor<Arc<[u8]>>>,
    channels: usize,
    resample: Resample,
    out: Vec<[f32; 2]>,
    decoded: u64,
    sent: bool,
}

impl Decoder {
    fn new(bytes: Arc<[u8]>, rate: f32) -> Self {
        Self {
            bytes,
            rate,
            pass: None,
            silent: false,
        }
    }

    /// The next chunk of frames, or None once the file has stopped reading.
    fn chunk(&mut self) -> Option<Vec<[f32; 2]>> {
        while !self.silent {
            if self.pass.is_none() {
                let Ok(reader) = OggStreamReader::new(Cursor::new(self.bytes.clone())) else {
                    self.silent = true;
                    break;
                };
                let channels = reader.ident_hdr.audio_channels as usize;
                let step = reader.ident_hdr.audio_sample_rate as f32 / self.rate;
                let resample = Resample {
                    step,
                    at: 0.0,
                    prev: None,
                };
                self.pass = Some(Pass {
                    reader,
                    channels,
                    resample,
                    out: Vec::with_capacity(CHUNK + HOLD),
                    decoded: 0,
                    sent: false,
                });
            }
            let p = self.pass.as_mut()?;
            if p.out.len() >= CHUNK + HOLD {
                p.sent = true;
                return Some(p.out.drain(..CHUNK).collect());
            }
            if let Ok(Some(packet)) = p.reader.read_dec_packet_itl() {
                for f in packet.chunks_exact(p.channels) {
                    let s = |v: i16| v as f32 / 32768.0;
                    p.resample
                        .push([s(f[0]), s(f[(p.channels > 1) as usize])], &mut p.out);
                }
                p.decoded += (packet.len() / p.channels) as u64;
                continue;
            }
            let Pass {
                reader,
                resample,
                mut out,
                decoded,
                sent,
                ..
            } = self.pass.take()?;
            // The last page's granule position is the true length: drop the padding past it.
            if let Some(length) = reader.get_last_absgp() {
                let extra = (decoded.saturating_sub(length) as f32 / resample.step) as usize;
                out.truncate(out.len().saturating_sub(extra));
            }
            if !out.is_empty() {
                return Some(out);
            }
            self.silent = !sent;
        }
        None
    }
}

/// Linear resampling across a stream of frames, carrying its place from one frame to the next.
struct Resample {
    step: f32,
    at: f32,
    prev: Option<[f32; 2]>,
}

impl Resample {
    fn push(&mut self, cur: [f32; 2], out: &mut Vec<[f32; 2]>) {
        let Some(prev) = self.prev.replace(cur) else {
            return;
        };
        while self.at < 1.0 {
            let t = self.at;
            out.push([
                prev[0] + (cur[0] - prev[0]) * t,
                prev[1] + (cur[1] - prev[1]) * t,
            ]);
            self.at += self.step;
        }
        self.at -= 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_keeps_the_rate_across_frames() {
        let mut r = Resample {
            step: 0.5,
            at: 0.0,
            prev: None,
        };
        let mut out = Vec::new();
        for i in 0..5 {
            r.push([i as f32; 2], &mut out);
        }
        assert_eq!(
            out.iter().map(|f| f[0]).collect::<Vec<_>>(),
            [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5]
        );
    }

    #[test]
    fn a_loop_plays_its_file_again_and_again() {
        let dir = std::env::temp_dir().join(format!("lh-loop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (wav, ogg) = (dir.join("tone.wav"), dir.join("tone.ogg"));
        let made = std::process::Command::new("sox")
            .args(["-n", "-r", "22050", "-c", "1"])
            .arg(&wav)
            .args(["synth", "0.2", "sine", "440"])
            .status()
            .is_ok_and(|s| s.success())
            && std::process::Command::new("sox")
                .arg(&wav)
                .arg(&ogg)
                .status()
                .is_ok_and(|s| s.success());
        if !made {
            eprintln!("sox isn't installed; skipping");
            return;
        }
        let mut lp = Loop::open(std::fs::read(&ogg).unwrap(), 44_100.0).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        // Three passes' worth, giving the decoder thread a moment whenever it falls behind.
        let (mut loud, mut taken) = (0, 0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while taken < 3 * 8820 && std::time::Instant::now() < deadline {
            let f = lp.next();
            if f == [0.0; 2] && lp.at >= lp.buf.len() {
                std::thread::sleep(std::time::Duration::from_millis(1));
                continue;
            }
            taken += 1;
            loud += (f[0].abs() > 0.3) as usize;
        }
        assert_eq!(taken, 3 * 8820, "it keeps coming");
        assert!(loud > taken / 3, "{loud} of {taken}");
    }
}
