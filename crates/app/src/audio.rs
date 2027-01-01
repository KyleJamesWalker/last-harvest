use std::cell::{Cell, RefCell};
use std::error::Error;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, SizedSample};
use last_harvest_game::{
    BEDS, DAWN_MUSIC, NIGHT_MUSIC, SOUND_JITTER as JITTER, SOUND_MIX as MIX, Sfx,
};

use crate::log;
use crate::loops::Loop;
use crate::pak;
use crate::samples::{self, Bank, Clip, Files};
use crate::score::{Mood, Score};

const ATTACK: f32 = 0.005;
/// Oldest voices give way past this, so a swarm can't pile up hundreds.
const MAX_VOICES: usize = 32;
const DRONE_GAIN: f32 = 0.5;
/// Cues waiting for the audio callback; a frame queues a handful.
const QUEUED_CUES: usize = 64;
const QUEUED_SWAPS: usize = 2;
/// How fast a map's song and the game's own music change over, in shares a second.
const CHANGE_OVER: f32 = 1.5;
/// How many times a second PulseAudio asks for sound; it holds two of them.
const PULSE_PERIODS: u32 = 50;
/// A level under this is silence: the music, beds and drone stop, and their decoders wait.
const SILENT: f32 = 0.001;

#[derive(Clone, Copy)]
enum Wave {
    Square,
    Triangle,
    Sine,
    /// Random steps at the note's frequency: hiss when high, rumble and grit when low.
    Noise,
}

/// One synth voice: a pitch sweep from `f0` to `f1` over `dur` seconds, starting after `delay`.
/// `pan` runs from -1 (left speaker only) to 1 (right speaker only); `curve` above 1 makes the fade percussive.
#[derive(Clone, Copy)]
struct Note {
    delay: f32,
    dur: f32,
    f0: f32,
    f1: f32,
    wave: Wave,
    gain: f32,
    pan: f32,
    curve: i32,
}

const fn note(delay: f32, dur: f32, f0: f32, f1: f32, wave: Wave, gain: f32) -> Note {
    Note {
        delay,
        dur,
        f0,
        f1,
        wave,
        gain,
        pan: 0.0,
        curve: 1,
    }
}

/// A note that hits hard and falls away fast.
const fn hit(delay: f32, dur: f32, f0: f32, f1: f32, wave: Wave, gain: f32) -> Note {
    Note {
        curve: 3,
        ..note(delay, dur, f0, f1, wave, gain)
    }
}

fn arpeggio(out: &mut Vec<Note>, freqs: &[f32], step: f32, wave: Wave) {
    out.extend(
        freqs
            .iter()
            .enumerate()
            .map(|(i, &f)| note(i as f32 * step, step * 1.4, f, f, wave, 0.8)),
    );
}

fn pan_all(notes: &mut [Note], pan: f32) {
    notes.iter_mut().for_each(|n| n.pan = pan);
}

/// Places a cue in the world: `pan` from -100 to 100 and `gain` from 0 to 255.
fn place(notes: &mut [Note], pan: i8, gain: u8) {
    let g = gain as f32 / 255.0;
    notes.iter_mut().for_each(|n| {
        *n = Note {
            pan: pan as f32 / 100.0,
            gain: n.gain * g,
            ..*n
        }
    });
}

/// Steps up a pentatonic scale from A5.
fn step(n: u8) -> f32 {
    const SCALE: [f32; 5] = [0.0, 2.0, 4.0, 7.0, 9.0];
    let n = n as usize;
    880.0 * 2f32.powf((SCALE[n % 5] + 12.0 * (n / 5) as f32) / 12.0)
}

/// The most notes a cue plays.
const MAX_NOTES: usize = 8;

/// Puts `sfx`'s notes in `out`, in place of what it held.
fn notes(sfx: Sfx, out: &mut Vec<Note>) {
    use Wave::*;
    out.clear();
    match sfx {
        Sfx::Tick(n) => {
            let f = 440.0 * 2f32.powf(n as f32 / 12.0);
            out.push(note(0.0, 0.06, f, f, Square, 0.6));
        }
        Sfx::MenuMove => out.extend_from_slice(&[
            hit(0.0, 0.05, 210.0, 120.0, Triangle, 0.5),
            hit(0.0, 0.03, 1800.0, 900.0, Noise, 0.2),
        ]),
        // A crank thrown over, then the reels whirring up.
        Sfx::ReelStart => out.extend_from_slice(&[
            hit(0.0, 0.09, 150.0, 60.0, Triangle, 0.9),
            hit(0.0, 0.05, 2600.0, 700.0, Noise, 0.5),
            hit(0.07, 0.08, 240.0, 120.0, Triangle, 0.7),
            hit(0.07, 0.04, 3400.0, 1200.0, Noise, 0.4),
            note(0.1, 0.5, 900.0, 4200.0, Noise, 0.16),
            note(0.1, 0.45, 70.0, 190.0, Triangle, 0.35),
        ]),
        Sfx::ReelTick => out.extend_from_slice(&[
            hit(0.0, 0.03, 620.0, 380.0, Triangle, 0.4),
            hit(0.0, 0.018, 4200.0, 2000.0, Noise, 0.22),
        ]),
        Sfx::ReelStop => out.extend_from_slice(&[
            hit(0.0, 0.14, 170.0, 65.0, Triangle, 0.95),
            hit(0.0, 0.05, 1900.0, 500.0, Noise, 0.5),
            hit(0.0, 0.22, 392.0, 392.0, Triangle, 0.3),
        ]),
        Sfx::ReelRare => out.extend_from_slice(&[
            hit(0.0, 0.3, 120.0, 38.0, Triangle, 1.0),
            hit(0.0, 0.12, 5200.0, 900.0, Noise, 0.45),
            hit(0.0, 0.5, 523.0, 523.0, Triangle, 0.4),
            hit(0.07, 0.5, 659.0, 659.0, Triangle, 0.4),
            hit(0.14, 0.6, 784.0, 784.0, Triangle, 0.4),
            hit(0.21, 1.2, 1047.0, 1047.0, Triangle, 0.5),
            hit(0.21, 1.4, 2093.0, 2093.0, Sine, 0.2),
        ]),
        Sfx::MenuOpen => notes(Sfx::Groan { pan: 0, gain: 160 }, out),
        Sfx::MenuBack => out.extend_from_slice(&[
            hit(0.0, 0.09, 130.0, 70.0, Triangle, 0.5),
            hit(0.0, 0.06, 900.0, 400.0, Noise, 0.2),
        ]),
        Sfx::Moan { pan, gain } => notes(Sfx::Groan { pan, gain }, out),
        Sfx::Left => {
            arpeggio(out, &[523.0, 659.0, 523.0], 0.09, Square);
            pan_all(out, -1.0);
        }
        Sfx::Right => {
            arpeggio(out, &[784.0, 988.0, 784.0], 0.09, Square);
            pan_all(out, 1.0);
        }
        Sfx::Start => arpeggio(out, &[523.0, 659.0, 784.0, 1047.0], 0.07, Square),
        Sfx::Miss => out.push(note(0.0, 0.35, 392.0, 147.0, Square, 0.8)),
        Sfx::GameOver => {
            arpeggio(out, &[523.0, 392.0, 330.0, 262.0], 0.16, Triangle);
            out.push(hit(0.0, 1.2, 90.0, 30.0, Triangle, 1.0));
        }
        Sfx::Turn => out.extend_from_slice(&[
            hit(0.0, 0.6, 420.0, 140.0, Square, 0.45),
            note(0.0, 0.7, 2500.0, 600.0, Noise, 0.3),
            note(0.1, 0.9, 110.0, 70.0, Triangle, 0.6),
        ]),
        Sfx::Shot => out.extend_from_slice(&[
            hit(0.0, 0.07, 9000.0, 1500.0, Noise, 0.8),
            hit(0.0, 0.06, 180.0, 60.0, Square, 0.45),
            hit(0.0, 0.03, 1400.0, 400.0, Triangle, 0.35),
        ]),
        Sfx::Blast => out.extend_from_slice(&[
            hit(0.0, 0.22, 6000.0, 800.0, Noise, 1.0),
            hit(0.0, 0.18, 120.0, 40.0, Square, 0.7),
            hit(0.02, 0.3, 2000.0, 300.0, Noise, 0.4),
        ]),
        Sfx::Slash => out.push(note(0.0, 0.12, 2000.0, 7000.0, Noise, 0.45)),
        Sfx::Thud(crit) => {
            out.extend_from_slice(&[
                hit(0.0, 0.06, 1200.0, 300.0, Noise, 0.45),
                hit(0.0, 0.07, 220.0, 110.0, Triangle, 0.55),
            ]);
            if crit {
                out.push(hit(0.0, 0.12, 1320.0, 1320.0, Square, 0.3));
                out.push(hit(0.03, 0.12, 1760.0, 1760.0, Square, 0.25));
            }
        }
        Sfx::Kill(kind) => {
            // Small ones pop high; big ones go down with a heavy, wet thump. A card's own sound, when it has no
            // recording, takes the voice nearest its weight.
            let voice = match last_harvest_game::kill_sound(kind) {
                "kill-kid" => KillVoice::Small,
                "kill-big" => KillVoice::Big,
                "kill-skinny" => KillVoice::Plain,
                _ => match last_harvest_game::kill_weight(kind) {
                    w if w < 0.8 => KillVoice::Small,
                    w if w >= 2.0 => KillVoice::Big,
                    _ => KillVoice::Plain,
                },
            };
            let f = match voice {
                KillVoice::Small => 520.0,
                KillVoice::Big => 160.0,
                KillVoice::Plain => 300.0,
            };
            out.extend_from_slice(&[
                hit(0.0, 0.16, 3000.0, 400.0, Noise, 0.65),
                hit(0.0, 0.14, f, f / 3.0, Triangle, 0.7),
            ]);
            match voice {
                KillVoice::Small => out.push(hit(0.0, 0.03, 900.0, 900.0, Square, 0.3)),
                KillVoice::Big => out.push(hit(0.02, 0.4, 90.0, 35.0, Square, 0.5)),
                KillVoice::Plain => {}
            }
        }
        Sfx::Boom { pan, gain } => {
            out.extend_from_slice(&[
                hit(0.0, 0.8, 3000.0, 100.0, Noise, 1.0),
                Note {
                    curve: 2,
                    ..note(0.0, 0.7, 90.0, 30.0, Triangle, 1.0)
                },
                hit(0.05, 1.2, 800.0, 60.0, Noise, 0.5),
            ]);
            place(out, pan, gain);
        }
        Sfx::Throw => out.extend_from_slice(&[
            note(0.0, 0.15, 800.0, 3000.0, Noise, 0.3),
            note(0.0, 0.05, 600.0, 900.0, Triangle, 0.2),
        ]),
        Sfx::Pickup(n) => {
            let f = step(n);
            out.extend_from_slice(&[
                hit(0.0, 0.07, f, f, Square, 0.3),
                hit(0.02, 0.06, f * 2.0, f * 2.0, Triangle, 0.25),
            ]);
        }
        Sfx::Heal => arpeggio(out, &[523.0, 659.0, 784.0, 1047.0], 0.05, Triangle),
        Sfx::Hurt => out.extend_from_slice(&[
            hit(0.0, 0.25, 300.0, 80.0, Square, 0.6),
            hit(0.0, 0.2, 1.0, 1.0, Noise, 0.5),
        ]),
        Sfx::Heartbeat => out.extend_from_slice(&[
            hit(0.0, 0.12, 60.0, 40.0, Sine, 1.0),
            hit(0.16, 0.1, 55.0, 38.0, Sine, 0.7),
        ]),
        Sfx::LevelUp => {
            arpeggio(
                out,
                &[523.0, 659.0, 784.0, 1047.0, 1319.0, 1568.0],
                0.05,
                Square,
            );
            out.push(note(0.0, 0.4, 400.0, 1600.0, Triangle, 0.4));
            out.push(hit(0.0, 0.5, 8000.0, 4000.0, Noise, 0.15));
        }
        Sfx::Pick(rare) => {
            arpeggio(out, &[659.0, 784.0, 1047.0], 0.06, Square);
            if rare {
                arpeggio(out, &[1319.0, 1568.0, 2093.0], 0.06, Triangle);
                out[3..].iter_mut().for_each(|n| n.delay += 0.18);
            }
        }
        Sfx::Rise { pan, gain } => {
            out.extend_from_slice(&[
                note(0.0, 0.35, 400.0, 150.0, Noise, 0.45),
                hit(0.0, 0.2, 80.0, 50.0, Triangle, 0.4),
            ]);
            place(out, pan, gain);
        }
        Sfx::Groan { pan, gain } => {
            out.extend_from_slice(&[
                note(0.0, 0.6, 95.0, 70.0, Triangle, 0.5),
                note(0.0, 0.6, 98.0, 72.0, Square, 0.15),
                note(0.05, 0.5, 300.0, 200.0, Noise, 0.12),
            ]);
            place(out, pan, gain);
        }
        Sfx::Caw { pan, gain } => {
            out.extend_from_slice(&[
                hit(0.0, 0.12, 900.0, 600.0, Square, 0.35),
                hit(0.0, 0.12, 2000.0, 1500.0, Noise, 0.15),
                hit(0.18, 0.12, 850.0, 560.0, Square, 0.3),
                hit(0.18, 0.12, 2000.0, 1500.0, Noise, 0.12),
            ]);
            place(out, pan, gain);
        }
        Sfx::Spit { pan, gain } => {
            out.extend_from_slice(&[
                note(0.0, 0.16, 700.0, 2600.0, Noise, 0.35),
                hit(0.0, 0.1, 260.0, 140.0, Triangle, 0.3),
            ]);
            place(out, pan, gain);
        }
        Sfx::Splat { pan, gain } => {
            out.extend_from_slice(&[
                hit(0.0, 0.18, 1800.0, 250.0, Noise, 0.45),
                hit(0.0, 0.12, 180.0, 70.0, Triangle, 0.4),
            ]);
            place(out, pan, gain);
        }
        Sfx::Zap => out.extend_from_slice(&[
            note(0.0, 0.14, 3200.0, 900.0, Square, 0.25),
            note(0.0, 0.1, 4000.0, 6000.0, Noise, 0.3),
        ]),
        Sfx::Bark => out.extend_from_slice(&[
            hit(0.0, 0.09, 520.0, 300.0, Square, 0.4),
            hit(0.12, 0.08, 480.0, 280.0, Square, 0.35),
        ]),
        Sfx::Bell => out.extend_from_slice(&[
            hit(0.0, 1.4, 660.0, 660.0, Triangle, 0.6),
            hit(0.0, 1.0, 1320.0, 1320.0, Sine, 0.3),
            hit(0.0, 0.8, 1650.0, 1650.0, Sine, 0.2),
        ]),
        Sfx::Horde => out.extend_from_slice(&[
            note(0.0, 1.3, 55.0, 50.0, Square, 0.45),
            note(0.0, 1.3, 82.0, 75.0, Square, 0.3),
            note(0.0, 1.1, 200.0, 100.0, Noise, 0.25),
        ]),
        Sfx::Dawn => {
            arpeggio(out, &[392.0, 523.0, 659.0, 784.0, 1047.0], 0.15, Triangle);
            out.push(note(0.75, 1.5, 1047.0, 1047.0, Triangle, 0.5));
            out.push(note(0.75, 1.5, 523.0, 523.0, Sine, 0.4));
        }
        Sfx::Group { .. } => {
            if let Some(voice) = sfx.voice() {
                notes(voice, out);
            }
        }
    }
}

struct Voice {
    note: Note,
    t: f32,
    phase: f32,
    /// The current step of a noise voice.
    held: f32,
    /// Current pitch, and what it is multiplied by each sample to sweep from `f0` to `f1`.
    freq: f32,
    sweep: f32,
}

impl Voice {
    fn new(note: Note, dt: f32) -> Self {
        let sweep = (note.f1 / note.f0).powf(dt / note.dur);
        Voice {
            note,
            t: -note.delay,
            phase: 0.0,
            held: 0.0,
            freq: note.f0,
            sweep,
        }
    }
}

/// A low, slow chord under the game that grows louder and harsher with the dread.
struct Drone {
    level: f32,
    phases: [f32; 3],
    t: f32,
}

/// A recorded clip playing back, `rate` times as fast as it was recorded.
struct Play {
    clip: Arc<Clip>,
    pos: f32,
    rate: f32,
    gain: f32,
    pan: f32,
}

/// Stereo pan (-1 to 1) and loudness (0 to 1) for a cue the game placed in the world.
fn placement(sfx: Sfx) -> (f32, f32) {
    match sfx {
        Sfx::Boom { pan, gain }
        | Sfx::Rise { pan, gain }
        | Sfx::Groan { pan, gain }
        | Sfx::Moan { pan, gain }
        | Sfx::Caw { pan, gain }
        | Sfx::Spit { pan, gain }
        | Sfx::Splat { pan, gain } => (pan as f32 / 100.0, gain as f32 / 255.0),
        _ => (0.0, 1.0),
    }
}

/// The loops `BEDS` names that a pack has.
type Beds = [Option<Loop>; BEDS.len()];

/// A host's sounds, in place of the game's own while its data is in use.
struct Shared {
    bank: Bank,
    music: Option<Score>,
    beds: Beds,
}

/// The file a loop named `name` plays.
fn track_file<'a>(sounds: &'a Files, name: &str) -> Option<&'a (String, Vec<u8>)> {
    sounds
        .iter()
        .find(|(file, _)| file.strip_suffix(".ogg") == Some(name))
}

/// A map's song, opened for the night numbered `night`.
struct MapSong {
    night: u32,
    music: Score,
    level: f32,
}

/// The song packs bring for `map`, with the run home's music from `dawn`.
fn open_song(map: &str, dawn: Option<Arc<[u8]>>, rate: f32, wait: bool) -> Option<Score> {
    let song = pak::songs()?.read(map)?;
    let score = Score::open(|name| {
        let bytes = match NIGHT_MUSIC.iter().position(|n| *n == name) {
            Some(layer) => song[layer].clone()?,
            None => dawn.clone()?,
        };
        let track = Loop::open(bytes, rate);
        if track.is_none() {
            log!("audio: {name} of {map} won't play");
        }
        track.map(|t| if wait { t.waiting() } else { t })
    });
    if score.is_none() {
        last_harvest_game::data::note(format!("the music for {map} won't play"));
    }
    score
}

/// The music of the run home that goes with `sounds`, to play after a map's song, if there are any.
fn dawn_file(sounds: &Files) -> Option<Arc<[u8]>> {
    pak::songs().filter(|songs| !songs.is_empty())?;
    track_file(sounds, DAWN_MUSIC).map(|(_, bytes)| bytes.as_slice().into())
}

struct Synth {
    rx: Receiver<Sfx>,
    /// Word of a host's sounds to play, or none to go back to the game's own.
    swaps: Option<Receiver<Option<Box<Shared>>>>,
    shared: Option<Box<Shared>>,
    /// Songs opened for the nights on maps that have their own, the one playing, and the one to follow it.
    songs: Option<Receiver<Box<MapSong>>>,
    song: Option<Box<MapSong>>,
    next_song: Option<Box<MapSong>>,
    /// Counts up each time the game goes to another map or off one, so a song of an earlier night fades out.
    night: Arc<AtomicU32>,
    /// How far the game's own music is in, which a map's song takes out.
    own_level: f32,
    voices: Vec<Voice>,
    bank: Bank,
    plays: Vec<Play>,
    /// Levels from 0 to 1: the music side takes the music, the drone and the beds.
    music_volume: Arc<AtomicU32>,
    effects_volume: Arc<AtomicU32>,
    dread: Arc<AtomicU32>,
    dawn: Arc<AtomicBool>,
    drone: Drone,
    /// Recorded music, which takes the drone's place.
    music: Option<Score>,
    beds: Beds,
    /// 0 or 1 for whether the beds should play, and their level easing toward it.
    beds_on: Arc<AtomicU32>,
    beds_level: f32,
    dt: f32,
    noise: u32,
    /// The notes of the cue being started, kept so the audio callback doesn't allocate.
    cue: Vec<Note>,
}

impl Synth {
    fn new(rx: Receiver<Sfx>, bank: Bank, rate: f32) -> Self {
        Synth {
            rx,
            swaps: None,
            shared: None,
            songs: None,
            song: None,
            next_song: None,
            night: Arc::new(AtomicU32::new(0)),
            own_level: 1.0,
            voices: Vec::with_capacity(MAX_VOICES + MAX_NOTES),
            bank,
            plays: Vec::with_capacity(MAX_VOICES + 1),
            music_volume: Arc::new(AtomicU32::new(0f32.to_bits())),
            effects_volume: Arc::new(AtomicU32::new(0f32.to_bits())),
            dread: Arc::new(AtomicU32::new(0f32.to_bits())),
            dawn: Arc::new(AtomicBool::new(false)),
            drone: Drone {
                level: 0.0,
                phases: [0.0; 3],
                t: 0.0,
            },
            music: None,
            beds: Beds::default(),
            beds_on: Arc::new(AtomicU32::new(1f32.to_bits())),
            beds_level: 0.0,
            dt: 1.0 / rate,
            noise: 0x9E37_79B9,
            cue: Vec::with_capacity(MAX_NOTES),
        }
    }

    /// A synth with the pack's music and ambience beds; `wait`ing ones never skip ahead of their decoders.
    fn with_tracks(rx: Receiver<Sfx>, sounds: &Files, rate: f32, wait: bool) -> Self {
        let mut synth = Synth::new(rx, Bank::load(sounds, rate), rate);
        let track = |name: &str| {
            let (file, bytes) = track_file(sounds, name)?;
            let track = Loop::open(bytes.clone(), rate);
            if track.is_none() {
                log!("audio: {file} won't play");
                last_harvest_game::data::note(format!("{file} won't play"));
            }
            track.map(|t| if wait { t.waiting() } else { t })
        };
        synth.music = Score::open(track);
        synth.beds = BEDS.map(|(name, _)| track(name));
        log!(
            "audio: music {}, {} ambience beds",
            if synth.music.is_some() {
                "recorded"
            } else {
                "synth"
            },
            synth.beds.iter().flatten().count()
        );
        synth
    }

    fn random(&mut self) -> f32 {
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 17;
        self.noise ^= self.noise << 5;
        self.noise as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    fn sample(&mut self) -> [f32; 2] {
        let mut sum = [0.0; 2];
        for i in 0..self.voices.len() {
            let v = &mut self.voices[i];
            v.t += self.dt;
            if v.t < 0.0 {
                continue;
            }
            let n = v.note;
            let freq = v.freq;
            v.freq *= v.sweep;
            let before = v.phase;
            v.phase = (v.phase + freq * self.dt).fract();
            let wrapped = v.phase < before || n.f0 <= 1.0;
            let wave = match n.wave {
                Wave::Square => {
                    if v.phase < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                Wave::Triangle => 4.0 * (v.phase - 0.5).abs() - 1.0,
                Wave::Sine => (v.phase * std::f32::consts::TAU).sin(),
                Wave::Noise => {
                    if wrapped {
                        let r = self.random();
                        self.voices[i].held = r;
                    }
                    self.voices[i].held
                }
            };
            let v = &self.voices[i];
            let fade = (1.0 - v.t / n.dur).max(0.0).powi(n.curve);
            let env = (v.t / ATTACK).min(1.0) * fade;
            let s = wave * env * n.gain;
            sum[0] += s * (1.0 - n.pan).min(1.0);
            sum[1] += s * (1.0 + n.pan).min(1.0);
        }
        self.voices.retain(|v| v.t < v.note.dur);
        for p in &mut self.plays {
            let f = &p.clip.frames;
            let (i, t) = (p.pos as usize, p.pos.fract());
            let (a, b) = (f[i], f[(i + 1).min(f.len() - 1)]);
            let s = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            sum[0] += s[0] * p.gain * (1.0 - p.pan).min(1.0);
            sum[1] += s[1] * p.gain * (1.0 + p.pan).min(1.0);
            p.pos += p.rate;
        }
        self.plays
            .retain(|p| (p.pos as usize) < p.clip.frames.len());
        let under = self.under();
        let effects = f32::from_bits(self.effects_volume.load(Ordering::Relaxed));
        let music = f32::from_bits(self.music_volume.load(Ordering::Relaxed));
        [0, 1].map(|i| ((sum[i] * effects + under[i] * music) * MIX).clamp(-1.0, 1.0))
    }

    /// Everything under the effects: the music (or the synth drone without it) and the ambience beds.
    fn under(&mut self) -> [f32; 2] {
        let ease = (self.dt * 0.5).min(1.0);
        let on = f32::from_bits(self.beds_on.load(Ordering::Relaxed));
        let mood = Mood {
            dread: f32::from_bits(self.dread.load(Ordering::Relaxed)),
            dawn: self.dawn.load(Ordering::Relaxed),
            on,
        };
        let mut out = self.map_song(mood);
        let night = self.night.load(Ordering::Relaxed);
        let songs = [&self.song, &self.next_song];
        let has_song = songs.into_iter().flatten().any(|s| s.night == night);
        let own = if has_song { 0.0 } else { 1.0 };
        self.own_level += (own - self.own_level) * (self.dt * CHANGE_OVER).min(1.0);
        if self.own_level >= SILENT {
            let shared = self.shared.as_mut().and_then(|s| s.music.as_mut());
            let f = match shared.or(self.music.as_mut()) {
                Some(music) => music.next(mood, self.dt),
                None => [self.drone_sample(); 2],
            };
            out[0] += f[0] * self.own_level;
            out[1] += f[1] * self.own_level;
        }
        self.beds_level += (on - self.beds_level) * ease;
        if self.beds_level < SILENT {
            return out;
        }
        for (i, (_, level)) in BEDS.into_iter().enumerate() {
            let shared = self.shared.as_mut().and_then(|s| s.beds[i].as_mut());
            let Some(bed) = shared.or(self.beds[i].as_mut()) else {
                continue;
            };
            let f = bed.next();
            out[0] += f[0] * level * self.beds_level;
            out[1] += f[1] * level * self.beds_level;
        }
        out
    }

    /// The next frame of the song of the map the night is on, or of one fading out after its night.
    fn map_song(&mut self, mood: Mood) -> [f32; 2] {
        let night = self.night.load(Ordering::Relaxed);
        if self.next_song.as_ref().is_some_and(|s| s.night != night) {
            self.next_song = None;
        }
        let Some(song) = &mut self.song else {
            self.song = self.next_song.take();
            return [0.0; 2];
        };
        if song.night != night {
            song.level -= song.level * (self.dt * CHANGE_OVER).min(1.0);
            if song.level < SILENT {
                self.song = self.next_song.take();
                return [0.0; 2];
            }
        }
        song.music.next(mood, self.dt).map(|s| s * song.level)
    }

    fn drone_sample(&mut self) -> f32 {
        let target = f32::from_bits(self.dread.load(Ordering::Relaxed));
        let d = &mut self.drone;
        d.level += (target - d.level) * (self.dt * 0.5).min(1.0);
        if d.level < SILENT {
            return 0.0;
        }
        d.t += self.dt;
        // A fifth, then a minor second rubbing against the root as the dread climbs.
        let freqs = [55.0, 82.4, 58.3];
        let mut s = 0.0;
        for (i, f) in freqs.iter().enumerate() {
            d.phases[i] = (d.phases[i] + f * self.dt).fract();
            let tri = 4.0 * (d.phases[i] - 0.5).abs() - 1.0;
            let g = if i == 2 {
                ((d.level - 0.5) * 2.0).max(0.0)
            } else {
                1.0
            };
            s += tri * g;
        }
        let swell = 0.7 + 0.3 * (d.t * 0.4).sin();
        s * d.level * swell * DRONE_GAIN * 0.33
    }

    fn fill<T: SizedSample + cpal::FromSample<f32>>(&mut self, data: &mut [T], channels: usize) {
        while let Some(swap) = self.swaps.as_ref().and_then(|s| s.try_recv().ok()) {
            self.shared = swap;
        }
        while let Some(song) = self.songs.as_ref().and_then(|s| s.try_recv().ok()) {
            self.next_song = Some(song);
        }
        while let Ok(sfx) = self.rx.try_recv() {
            let k = 1.0 + self.random() * JITTER;
            let (name, rate) = samples::cue(sfx);
            let pick = self.random() * 0.5 + 0.5;
            let bank = self.shared.as_ref().map_or(&self.bank, |s| &s.bank);
            if let Some(clip) = bank.get(name, pick) {
                let (pan, gain) = placement(sfx);
                self.plays.push(Play {
                    clip,
                    pos: 0.0,
                    rate: rate * k,
                    gain,
                    pan,
                });
                if self.plays.len() > MAX_VOICES {
                    self.plays.remove(0);
                }
                continue;
            }
            notes(sfx, &mut self.cue);
            for &note in &self.cue {
                let note = if note.f0 > 1.0 {
                    Note {
                        f0: note.f0 * k,
                        f1: note.f1 * k,
                        ..note
                    }
                } else {
                    note
                };
                self.voices.push(Voice::new(note, self.dt));
            }
            if self.voices.len() > MAX_VOICES {
                let extra = self.voices.len() - MAX_VOICES;
                self.voices.drain(..extra);
            }
        }
        for frame in data.chunks_mut(channels) {
            let [l, r] = self.sample();
            match frame {
                [left, right, rest @ ..] => {
                    *left = T::from_sample(l);
                    *right = T::from_sample(r);
                    rest.fill(T::from_sample((l + r) / 2.0));
                }
                _ => frame.fill(T::from_sample((l + r) / 2.0)),
            }
        }
    }
}

/// The synth's three death sounds, small to big.
#[derive(Clone, Copy)]
enum KillVoice {
    Small,
    Plain,
    Big,
}

pub struct Audio {
    _stream: cpal::Stream,
    tx: SyncSender<Sfx>,
    music_volume: Arc<AtomicU32>,
    effects_volume: Arc<AtomicU32>,
    dread: Arc<AtomicU32>,
    dawn: Arc<AtomicBool>,
    beds_on: Arc<AtomicU32>,
    failed: Arc<AtomicBool>,
    swaps: SyncSender<Option<Box<Shared>>>,
    songs: SyncSender<Box<MapSong>>,
    night: Arc<AtomicU32>,
    /// The map whose song is wanted, and the run home's music to open it with.
    map: RefCell<String>,
    dawn_file: Option<Arc<[u8]>>,
    /// The game's own cues, and the output's rate, to lay a host's sounds over.
    bank: Bank,
    rate: f32,
    /// The data set whose sounds are playing.
    set: Cell<u32>,
}

impl Audio {
    pub fn open(sounds: &Files) -> Result<Self, Box<dyn Error>> {
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            let host = |id| cpal::host_from_id(id).map_err(Box::<dyn Error>::from);
            let pulse = host(cpal::HostId::PulseAudio).and_then(|h| Self::open_on(&h, sounds));
            let why = match pulse {
                Ok(audio) => return Ok(audio),
                Err(e) => e,
            };
            let audio = host(cpal::HostId::Alsa)
                .and_then(|h| Self::open_on(&h, sounds))
                .map_err(|e| format!("PulseAudio: {why}; ALSA: {e}"))?;
            log!("audio: playing through ALSA; PulseAudio: {why}");
            Ok(audio)
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        Self::open_on(&cpal::default_host(), sounds)
    }

    fn open_on(host: &cpal::Host, sounds: &Files) -> Result<Self, Box<dyn Error>> {
        let device = host.default_output_device().ok_or("no output device")?;
        let supported = device.default_output_config()?;
        log!(
            "audio: {} {:?} {:?}",
            host.id(),
            device.description().map(|d| d.name().to_string()),
            supported
        );
        let mut config = supported.config();
        // PulseAudio's own default holds two seconds, which every cue would lag by.
        if host.id().name() == "PulseAudio" {
            config.buffer_size = cpal::BufferSize::Fixed(config.sample_rate / PULSE_PERIODS);
        }
        let channels = config.channels as usize;
        let (tx, rx) = sync_channel(QUEUED_CUES);
        let rate = config.sample_rate as f32;
        let mut synth = Synth::with_tracks(rx, sounds, rate, false);
        let (swaps, swapped) = sync_channel(QUEUED_SWAPS);
        synth.swaps = Some(swapped);
        let (songs, opened) = sync_channel(QUEUED_SWAPS);
        synth.songs = Some(opened);
        let night = synth.night.clone();
        let bank = synth.bank.clone();
        let (music_volume, effects_volume, dread, dawn, beds_on) = (
            synth.music_volume.clone(),
            synth.effects_volume.clone(),
            synth.dread.clone(),
            synth.dawn.clone(),
            synth.beds_on.clone(),
        );
        let failed = Arc::new(AtomicBool::new(false));
        let on_error = {
            let failed = failed.clone();
            let mut said = String::new();
            move |e: cpal::Error| {
                let why = e.to_string();
                if why != said {
                    log!("audio: {why}");
                    said = why;
                }
                if matches!(
                    e.kind(),
                    cpal::ErrorKind::DeviceNotAvailable
                        | cpal::ErrorKind::HostUnavailable
                        | cpal::ErrorKind::StreamInvalidated
                ) {
                    failed.store(true, Ordering::Relaxed);
                }
            }
        };
        let stream = match supported.sample_format() {
            SampleFormat::I16 => device.build_output_stream(
                config,
                move |d: &mut [i16], _: &_| synth.fill(d, channels),
                on_error,
                None,
            )?,
            // The rest don't have to match the device's own: PulseAudio takes floats for any of them.
            _ => device.build_output_stream(
                config,
                move |d: &mut [f32], _: &_| synth.fill(d, channels),
                on_error,
                None,
            )?,
        };
        stream.play()?;
        Ok(Self {
            _stream: stream,
            tx,
            music_volume,
            effects_volume,
            dread,
            dawn,
            beds_on,
            failed,
            swaps,
            songs,
            night,
            map: RefCell::default(),
            dawn_file: dawn_file(sounds),
            bank,
            rate,
            set: Cell::new(0),
        })
    }

    /// Whether the output went away, so this has stopped playing and should be opened again.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    /// Plays the sounds of the data set in use: a host's while the game has its content, else the game's own.
    pub fn follow_data(&self) {
        let now = last_harvest_game::data::set_number();
        if now == self.set.get() {
            return;
        }
        let shared = last_harvest_game::data::shared_sounds().map(|files| {
            let track = |name: &str| {
                let (_, bytes) = track_file(&files, name)?;
                Loop::open(bytes.clone(), self.rate)
            };
            Box::new(Shared {
                bank: self.bank.over(&files, self.rate),
                music: Score::open(track),
                beds: BEDS.map(|(name, _)| track(name)),
            })
        });
        if self.swaps.try_send(shared).is_ok() {
            self.set.set(now);
        }
    }

    /// Plays `map`'s own song through its night, if a pack brings one; it is let go once the night is left.
    pub fn set_map(&self, map: &str) {
        if *self.map.borrow() == map {
            return;
        }
        self.map.replace(map.into());
        let night = self.night.fetch_add(1, Ordering::Relaxed) + 1;
        if !pak::songs().is_some_and(|s| s.has(map)) {
            return;
        }
        let (map, songs, rate) = (map.to_string(), self.songs.clone(), self.rate);
        let dawn = self.dawn_file.clone();
        let open = move || {
            if let Some(music) = open_song(&map, dawn, rate, false) {
                let song = MapSong {
                    night,
                    music,
                    level: 1.0,
                };
                #[cfg(not(target_arch = "wasm32"))]
                songs.send(Box::new(song)).ok();
                #[cfg(target_arch = "wasm32")]
                songs.try_send(Box::new(song)).ok();
            }
        };
        #[cfg(target_arch = "wasm32")]
        open();
        // Reading the song from a slow card would hold a frame.
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::Builder::new()
            .name("audio-song".into())
            .spawn(open)
            .ok();
    }

    /// Queues a cue, or drops it when the callback is that far behind.
    pub fn play(&self, sfx: Sfx) {
        self.tx.try_send(sfx).ok();
    }

    /// Music and effects levels, 0 to 1.
    pub fn set_volumes(&self, music: f32, effects: f32) {
        self.music_volume.store(music.to_bits(), Ordering::Relaxed);
        self.effects_volume
            .store(effects.to_bits(), Ordering::Relaxed);
    }

    /// Whether the ambience beds and the calm music play; they fade out while the game is paused.
    pub fn set_beds(&self, on: bool) {
        self.beds_on
            .store(if on { 1f32 } else { 0f32 }.to_bits(), Ordering::Relaxed);
    }

    /// How loud and harsh the drone under the game is, 0 to 1.
    pub fn set_dread(&self, d: f32) {
        self.dread.store(d.to_bits(), Ordering::Relaxed);
    }

    /// Whether dawn has come and the players are running home.
    pub fn set_dawn(&self, dawn: bool) {
        self.dawn.store(dawn, Ordering::Relaxed);
    }
}

/// The game's sound rendered faster than real time, a stretch at a time, the same every run for the same cues.
pub struct Offline {
    synth: Synth,
    tx: SyncSender<Sfx>,
    rate: f32,
    map: String,
    dawn_file: Option<Arc<[u8]>>,
}

impl Offline {
    pub fn new(sounds: &Files, rate: f32, music: f32, effects: f32) -> Self {
        let (tx, rx) = sync_channel(QUEUED_CUES);
        let synth = Synth::with_tracks(rx, sounds, rate, true);
        synth.music_volume.store(music.to_bits(), Ordering::Relaxed);
        synth
            .effects_volume
            .store(effects.to_bits(), Ordering::Relaxed);
        Self {
            synth,
            tx,
            rate,
            map: String::new(),
            dawn_file: dawn_file(sounds),
        }
    }

    /// `Audio::set_map`, with the song ready at once.
    pub fn set_map(&mut self, map: &str) {
        if self.map == map {
            return;
        }
        self.map = map.into();
        let night = self.synth.night.fetch_add(1, Ordering::Relaxed) + 1;
        let music = open_song(map, self.dawn_file.clone(), self.rate, true);
        self.synth.next_song = music.map(|music| {
            Box::new(MapSong {
                night,
                music,
                level: 1.0,
            })
        });
    }

    /// Starts `cues` at `dread`, and at dawn or not, then appends `frames` stereo frames to `out`.
    pub fn render(
        &mut self,
        cues: &[Sfx],
        dread: f32,
        dawn: bool,
        frames: usize,
        out: &mut Vec<f32>,
    ) {
        for &sfx in cues {
            self.tx.try_send(sfx).ok();
        }
        self.synth.dread.store(dread.to_bits(), Ordering::Relaxed);
        self.synth.dawn.store(dawn, Ordering::Relaxed);
        let at = out.len();
        out.resize(at + frames * 2, 0.0);
        self.synth.fill(&mut out[at..], 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn synth() -> (Synth, SyncSender<Sfx>) {
        let (tx, rx) = sync_channel(QUEUED_CUES);
        let s = Synth {
            noise: 1,
            ..Synth::new(rx, Bank::default(), RATE)
        };
        s.music_volume.store(1f32.to_bits(), Ordering::Relaxed);
        s.effects_volume.store(1f32.to_bits(), Ordering::Relaxed);
        s.beds_on.store(0f32.to_bits(), Ordering::Relaxed);
        (s, tx)
    }

    #[test]
    fn no_cue_outgrows_the_notes_kept_for_it() {
        let mut out = Vec::new();
        for cue in [
            Sfx::LevelUp,
            Sfx::Pick(true),
            Sfx::Dawn,
            Sfx::Caw { pan: 0, gain: 255 },
            Sfx::Thud(true),
            Sfx::GameOver,
            Sfx::Start,
        ] {
            notes(cue, &mut out);
            assert!(out.len() <= MAX_NOTES, "{cue:?} plays {} notes", out.len());
        }
    }

    /// Plays `secs` of audio and returns the loudest sample.
    fn render(s: &mut Synth, secs: f32) -> f32 {
        let mut buf = vec![0.0f32; (RATE * secs) as usize * 2];
        s.fill(&mut buf, 2);
        buf.iter().fold(0.0, |m, v| m.max(v.abs()))
    }

    #[test]
    fn every_cue_sounds_ends_and_stays_under_full_scale() {
        let cues = [
            Sfx::Shot,
            Sfx::Blast,
            Sfx::Slash,
            Sfx::Thud(true),
            Sfx::Kill(0),
            Sfx::Kill(1),
            Sfx::Kill(2),
            Sfx::Boom { pan: 0, gain: 255 },
            Sfx::Throw,
            Sfx::Pickup(20),
            Sfx::Heal,
            Sfx::Hurt,
            Sfx::Heartbeat,
            Sfx::LevelUp,
            Sfx::Pick(true),
            Sfx::Rise {
                pan: -100,
                gain: 255,
            },
            Sfx::Groan {
                pan: 100,
                gain: 255,
            },
            Sfx::Caw { pan: 0, gain: 255 },
            Sfx::Bell,
            Sfx::Horde,
            Sfx::Dawn,
            Sfx::GameOver,
            Sfx::Spit { pan: 0, gain: 255 },
            Sfx::Splat { pan: 0, gain: 255 },
            Sfx::MenuMove,
            Sfx::MenuOpen,
            Sfx::MenuBack,
            Sfx::ReelStart,
            Sfx::ReelTick,
            Sfx::ReelStop,
            Sfx::ReelRare,
            Sfx::Moan { pan: 0, gain: 255 },
        ];
        for cue in cues {
            let (mut s, tx) = synth();
            tx.send(cue).unwrap();
            let peak = render(&mut s, 3.0);
            assert!(peak > 0.02 && peak < 0.99, "{cue:?} peaks at {peak}");
            assert!(s.voices.is_empty(), "{cue:?} still playing");
        }
    }

    #[test]
    fn the_drone_follows_the_dread() {
        let (mut s, _tx) = synth();
        assert_eq!(render(&mut s, 0.5), 0.0);
        s.dread.store(1f32.to_bits(), Ordering::Relaxed);
        assert!(render(&mut s, 4.0) > 0.02);
    }

    #[test]
    fn the_music_and_effects_volumes_each_scale_only_their_own_side() {
        let level = |music: f32, effects: f32, cue: bool| {
            let (mut s, tx) = synth();
            s.music_volume.store(music.to_bits(), Ordering::Relaxed);
            s.effects_volume.store(effects.to_bits(), Ordering::Relaxed);
            s.dread.store(1f32.to_bits(), Ordering::Relaxed);
            render(&mut s, 4.0);
            if cue {
                tx.send(Sfx::Bell).unwrap();
            }
            render(&mut s, 0.5)
        };
        let (drone, both) = (level(1.0, 1.0, false), level(1.0, 1.0, true));
        assert!(drone > 0.02 && both > drone, "{drone} {both}");
        assert_eq!(level(0.0, 1.0, false), 0.0, "no music, no drone");
        assert!(level(0.0, 1.0, true) > 0.02, "the effects still play");
        assert_eq!(
            level(1.0, 0.0, true),
            drone,
            "no effects leaves the drone alone"
        );
        assert!(level(0.5, 0.5, false) < drone);
    }

    #[test]
    fn recorded_music_plays_quietly_with_no_danger_until_the_beds_stop() {
        let dir = std::env::temp_dir().join(format!("lh-music-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = std::process::Command::new("sox")
            .args(["-n", "-r", "48000", "-c", "2"])
            .arg(dir.join("music.ogg"))
            .args(["synth", "1", "sine", "220"])
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            std::fs::remove_dir_all(&dir).ok();
            eprintln!("sox isn't installed; skipping");
            return;
        }
        let files = samples::read_files(&dir, &["ogg"]);
        std::fs::remove_dir_all(&dir).unwrap();
        let (tx, rx) = sync_channel(QUEUED_CUES);
        let mut s = Synth::with_tracks(rx, &files, RATE, true);
        drop(tx);
        assert!(s.music.is_some());
        s.music_volume.store(1f32.to_bits(), Ordering::Relaxed);
        let calm = render(&mut s, 4.0);
        assert!(calm > 0.01, "the menus have music: {calm}");
        s.dread.store(1f32.to_bits(), Ordering::Relaxed);
        assert!(render(&mut s, 4.0) > calm * 2.0, "and it swells in a night");
        s.dread.store(0f32.to_bits(), Ordering::Relaxed);
        s.beds_on.store(0f32.to_bits(), Ordering::Relaxed);
        render(&mut s, 8.0);
        assert!(render(&mut s, 0.5) < calm * 0.1, "a pause quiets it");
        s.beds_on.store(1f32.to_bits(), Ordering::Relaxed);
        s.music_volume.store(0f32.to_bits(), Ordering::Relaxed);
        assert_eq!(render(&mut s, 1.0), 0.0, "and the music volume silences it");
    }

    #[test]
    fn a_recorded_clip_replaces_its_synth_cue() {
        let dir = std::env::temp_dir().join(format!("lh-cue-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut wav = Vec::new();
        let samples = vec![8000i16; 4800];
        let data = (samples.len() * 2) as u32;
        wav.extend(b"RIFF");
        wav.extend((36 + data).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        for v in [
            16u32.to_le_bytes().to_vec(),
            1u16.to_le_bytes().to_vec(),
            1u16.to_le_bytes().to_vec(),
            48000u32.to_le_bytes().to_vec(),
            96000u32.to_le_bytes().to_vec(),
            2u16.to_le_bytes().to_vec(),
            16u16.to_le_bytes().to_vec(),
        ] {
            wav.extend(v);
        }
        wav.extend(b"data");
        wav.extend(data.to_le_bytes());
        samples.iter().for_each(|v| wav.extend(v.to_le_bytes()));
        std::fs::write(dir.join("shot.wav"), wav).unwrap();
        let (mut s, tx) = synth();
        s.bank = Bank::load(&samples::read_folder(&dir), RATE);
        std::fs::remove_dir_all(&dir).unwrap();
        tx.send(Sfx::Shot).unwrap();
        tx.send(Sfx::Blast).unwrap();
        render(&mut s, 0.01);
        assert_eq!(s.plays.len(), 1, "the shot plays its clip");
        assert!(!s.voices.is_empty(), "the blast keeps its synth voice");
        s.voices.clear();
        tx.send(Sfx::group(200, Sfx::Blast)).unwrap();
        render(&mut s, 0.01);
        assert_eq!(s.plays.len(), 1, "a group with no clips plays none");
        assert!(!s.voices.is_empty(), "but its weapon's own voice");
        render(&mut s, 0.2);
        assert!(s.plays.is_empty());
    }

    #[test]
    fn offline_sound_is_the_same_every_run() {
        let run = || {
            let mut a = Offline::new(&Vec::new(), RATE, 1.0, 1.0);
            let mut out = Vec::new();
            for tick in 0..60 {
                let cues = if tick % 20 == 0 {
                    vec![Sfx::Shot, Sfx::Start]
                } else {
                    vec![]
                };
                a.render(&cues, 0.8, false, 800, &mut out);
            }
            out
        };
        let first = run();
        assert_eq!(first.len(), 60 * 800 * 2);
        assert!(first.iter().any(|s| s.abs() > 0.01), "it makes a sound");
        assert_eq!(first, run());
    }

    #[test]
    fn a_hosts_sounds_play_in_place_of_the_games_until_word_to_go_back() {
        let wav = |level: i16| {
            let data: Vec<u8> = [level; 480].iter().flat_map(|s| s.to_le_bytes()).collect();
            let mut out = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
            out.extend(48_000u32.to_le_bytes());
            out.extend(96_000u32.to_le_bytes());
            out.extend(b"\x02\0\x10\0data");
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(data);
            out
        };
        let (mut s, tx) = synth();
        s.bank = Bank::load(&[("shot.wav".into(), wav(8_000))], RATE);
        let (swaps, swapped) = sync_channel(QUEUED_SWAPS);
        s.swaps = Some(swapped);
        let shot = |s: &mut Synth| {
            tx.send(Sfx::Shot).unwrap();
            render(s, 0.1)
        };
        let own = shot(&mut s);
        let files = [
            ("shot.wav".into(), wav(32_000)),
            ("miss.wav".into(), vec![0; 9]),
        ];
        let shared = Shared {
            bank: s.bank.over(&files, RATE),
            music: None,
            beds: Beds::default(),
        };
        swaps.send(Some(Box::new(shared))).unwrap();
        assert!(shot(&mut s) > own * 3.0);
        swaps.send(None).unwrap();
        assert_eq!(shot(&mut s), own);
    }
}
