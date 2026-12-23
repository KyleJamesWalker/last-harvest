//! Sound opened on a thread of its own, so a slow or stuck sound server never holds a frame, and opened again after it
//! fails.

use std::mem;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::audio::Audio;
use crate::log;
use crate::samples::Files;

/// The first wait before trying again; it doubles after each failure.
const RETRY: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(60);
/// Sound that played this long starts over from the first wait when it goes.
const SETTLED: Duration = Duration::from_secs(30);

type Opener<A> = Arc<dyn Fn() -> Result<A, String> + Send + Sync>;

enum State<A> {
    Opening(Receiver<Result<A, String>>),
    Playing(A, Instant),
    Waiting(Instant),
}

/// Something that plays until its output goes away.
pub trait Plays: Send + 'static {
    fn failed(&self) -> bool;
}

impl Plays for Audio {
    fn failed(&self) -> bool {
        Audio::failed(self)
    }
}

pub struct Output<A = Audio> {
    open: Opener<A>,
    state: State<A>,
    wait: Duration,
    /// Why it last failed, so the same reason is logged once.
    why: String,
}

impl Output {
    pub fn new(sounds: Files) -> Self {
        Self::with(move || open(&sounds), Instant::now())
    }
}

#[cfg(not(target_os = "linux"))]
fn open(sounds: &Files) -> Result<Audio, String> {
    Audio::open(sounds).map_err(|e| e.to_string())
}

/// `Audio::open` with what ALSA would print on every try kept for the reason instead.
#[cfg(target_os = "linux")]
fn open(sounds: &Files) -> Result<Audio, String> {
    let printed = alsa::Output::local_error_handler();
    Audio::open(sounds).map_err(|e| {
        let said = printed.map(|p| p.borrow().to_string()).unwrap_or_default();
        match said.lines().next() {
            Some(first) => format!("{e} ({first})"),
            None => e.to_string(),
        }
    })
}

impl<A: Plays> Output<A> {
    fn with(open: impl Fn() -> Result<A, String> + Send + Sync + 'static, now: Instant) -> Self {
        let mut out = Self {
            open: Arc::new(open),
            state: State::Waiting(now),
            wait: RETRY,
            why: String::new(),
        };
        out.start(now);
        out
    }

    fn start(&mut self, now: Instant) {
        let (tx, rx) = channel();
        let open = self.open.clone();
        let opening = thread::Builder::new()
            .name("audio-open".into())
            .spawn(move || tx.send(open()).ok());
        match opening {
            Ok(_) => self.state = State::Opening(rx),
            Err(e) => self.retry(now, e.to_string()),
        }
    }

    fn retry(&mut self, now: Instant, why: String) {
        if self.why != why {
            log!("audio: no sound, will keep trying: {why}");
            self.why = why;
        }
        self.state = State::Waiting(now + self.wait);
        self.wait = (self.wait * 2).min(RETRY_MAX);
    }

    /// The sound, if it's playing; called each frame, it notices when it fails and when to open it again.
    pub fn playing(&mut self, now: Instant) -> Option<&A> {
        match &self.state {
            State::Opening(rx) => match rx.try_recv() {
                Ok(Ok(audio)) => {
                    self.why.clear();
                    self.state = State::Playing(audio, now);
                }
                Ok(Err(why)) => self.retry(now, why),
                Err(TryRecvError::Disconnected) => self.retry(now, "opening it failed".into()),
                Err(TryRecvError::Empty) => {}
            },
            State::Playing(audio, since) if audio.failed() => {
                if now.duration_since(*since) >= SETTLED {
                    self.wait = RETRY;
                }
                let was = mem::replace(&mut self.state, State::Waiting(now));
                // Closing a stream waits on its server too.
                thread::Builder::new().spawn(move || drop(was)).ok();
                self.retry(now, "the output went away".into());
            }
            State::Waiting(until) if now >= *until => self.start(now),
            State::Playing(..) | State::Waiting(_) => {}
        }
        match &self.state {
            State::Playing(audio, _) => Some(audio),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use super::*;

    struct Fake(Arc<AtomicBool>);

    impl Plays for Fake {
        fn failed(&self) -> bool {
            self.0.load(Ordering::Relaxed)
        }
    }

    /// A sound device that is there or not, and how often it was tried.
    #[derive(Clone, Default)]
    struct Device {
        there: Arc<AtomicBool>,
        gone: Arc<AtomicBool>,
        tries: Arc<AtomicUsize>,
    }

    impl Device {
        fn output(&self, now: Instant) -> Output<Fake> {
            let d = self.clone();
            Output::with(
                move || {
                    d.tries.fetch_add(1, Ordering::Relaxed);
                    d.gone.store(false, Ordering::Relaxed);
                    if d.there.load(Ordering::Relaxed) {
                        Ok(Fake(d.gone.clone()))
                    } else {
                        Err("no output device".into())
                    }
                },
                now,
            )
        }

        fn tries(&self) -> usize {
            self.tries.load(Ordering::Relaxed)
        }
    }

    /// Waits for the opening thread's answer, with the game's clock stopped at `now`.
    fn settle(out: &mut Output<Fake>, now: Instant) -> bool {
        while matches!(out.state, State::Opening(_)) {
            out.playing(now);
            thread::sleep(Duration::from_millis(1));
        }
        out.playing(now).is_some()
    }

    #[test]
    fn a_device_missing_at_launch_is_tried_until_it_turns_up() {
        let device = Device::default();
        let mut now = Instant::now();
        let mut out = device.output(now);
        assert!(!settle(&mut out, now));
        let mut waits = VecDeque::new();
        for secs in 1..=300 {
            now += Duration::from_secs(1);
            let before = device.tries();
            out.playing(now);
            assert!(!settle(&mut out, now));
            if device.tries() > before {
                waits.push_back(secs);
            }
        }
        assert_eq!(waits, [1, 3, 7, 15, 31, 63, 123, 183, 243]);
        assert_eq!(out.why, "no output device");
        device.there.store(true, Ordering::Relaxed);
        now += RETRY_MAX;
        out.playing(now);
        assert!(settle(&mut out, now), "it plays once the device is there");
        assert_eq!(out.why, "");
    }

    #[test]
    fn a_device_that_goes_away_comes_back_and_a_flapping_one_is_tried_less_and_less() {
        let device = Device::default();
        device.there.store(true, Ordering::Relaxed);
        let mut now = Instant::now();
        let mut out = device.output(now);
        assert!(settle(&mut out, now));
        for secs in [1, 2, 4, 8] {
            device.gone.store(true, Ordering::Relaxed);
            assert!(out.playing(now).is_none());
            now += Duration::from_secs(secs) - Duration::from_millis(1);
            out.playing(now);
            assert!(!settle(&mut out, now), "it waits {secs} seconds");
            now += Duration::from_millis(1);
            out.playing(now);
            assert!(settle(&mut out, now));
        }
        now += SETTLED;
        device.gone.store(true, Ordering::Relaxed);
        out.playing(now);
        now += RETRY;
        out.playing(now);
        assert!(settle(&mut out, now), "one that had settled is quick again");
    }

    #[test]
    fn a_stuck_sound_server_never_holds_a_frame() {
        let gate = Arc::new(Mutex::new(()));
        let held = gate.lock().unwrap();
        let started = Instant::now();
        let mut out = Output::with(
            {
                let gate = gate.clone();
                move || {
                    drop(gate.lock());
                    Ok(Fake(Arc::default()))
                }
            },
            started,
        );
        for _ in 0..1000 {
            assert!(out.playing(started).is_none());
        }
        drop(held);
        assert!(settle(&mut out, started));
    }
}
