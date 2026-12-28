//! The sound pages: the recorder, a take as recorded, and a sound a recipe of edits makes from a take.
//! Sounds list as `SOUND_<NAME>`, takes as `TAKE_<ID>`, and the recorder as `SOUNDS`, under Sounds.

use std::collections::HashMap;

use last_harvest_sound::{self as snd, KINDS, Op, Pcm, Recipe, Region, TakeMeta};

use super::*;

/// What the platform plays for the editor.
#[derive(Clone, Debug, PartialEq)]
pub enum Playback {
    Play(Pcm),
    Stop,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Page {
    Recorder,
    Take(String),
    Sound(String),
}

/// A waveform the page draws, which a playhead runs along.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Wave {
    Take,
    Out,
}

/// What the page says of a sound that `Store::plays_only` keeps from being edited.
const OWN_SOUND: &str = "The game's own sound: make one of this name from a take to replace it";

const TAKE_WAVE: Rect = Rect {
    x: CANVAS.x,
    y: CANVAS.y + 24.0,
    w: CANVAS.w,
    h: 96.0,
};
const OUT_WAVE: Rect = Rect {
    x: CANVAS.x,
    y: CANVAS.y + 148.0,
    w: CANVAS.w,
    h: 120.0,
};
const BIG_WAVE: Rect = Rect {
    x: CANVAS.x,
    y: CANVAS.y + 24.0,
    w: CANVAS.w,
    h: 250.0,
};
const OPS_TOP: f32 = CANVAS.y + 300.0;
const OP_ROW: f32 = 32.0;
const OP_ROWS: usize = 6;
const LINE_TOP: f32 = CANVAS.y + 316.0;
const LINE_ROW: f32 = 36.0;
const LINES: [(&str, Line); 4] = [
    ("Tags", Line::Tags),
    ("Credit", Line::Credit),
    ("License", Line::License),
    ("Note", Line::Note),
];
/// Seconds of quiet a render waits for before it runs, so a run of presses renders once.
const SETTLE: f32 = 0.12;
/// The longest a recording runs.
const MAX_RECORD: f32 = 600.0;
/// How the page's buttons are added.
type Push<'a> = dyn FnMut(f32, f32, f32, f32, Action, &str, bool) + 'a;
/// How far, in pane pixels, a press on a waveform may move and still be a click that plays from there.
const CLICK_SLOP: f32 = 4.0;
/// Samples to a kept peak of a recording's waveform.
const PEAK_BLOCK: usize = 256;
const WAVE_COLOR: Color = [0.55, 0.62, 0.45, 1.0];
const SELECT_COLOR: Color = [0.95, 0.75, 0.3, 0.22];
const REGION_COLOR: Color = [0.4, 0.55, 0.8, 0.25];

pub(super) struct SoundEdit {
    pub page: Page,
    /// The take on a take page, or the one a sound's recipe starts from.
    take: Option<Pcm>,
    /// The id of the take shown for a recipe.
    take_id: String,
    take_cols: Vec<(f32, f32)>,
    meta: TakeMeta,
    recipe: Option<Recipe>,
    /// The recipe or the take's words as last saved, to tell what changed.
    saved: String,
    /// The sound's file as saved.
    file: Option<Pcm>,
    out: Option<Result<Pcm, String>>,
    out_cols: Vec<(f32, f32)>,
    /// When the recipe last changed, until it renders.
    stale: Option<f32>,
    /// Takes decoded for layers, by id.
    takes: HashMap<String, Pcm>,
    /// The span picked on the take's waveform, in seconds, and whether a drag is picking it.
    sel: Option<(f32, f32)>,
    dragging: bool,
    /// Where a press on a waveform landed: which one, how far in, and the pointer's x, to tell a click from a drag.
    press: Option<(Wave, f32, f32)>,
    undo: Vec<String>,
    redo: Vec<String>,
    pub dirty: bool,
    first: usize,
    /// The edit whose line is being typed, by its place.
    typing: Option<usize>,
    rec: Vec<f32>,
    rec_rate: u32,
    /// The recording's lowest and highest sample every `PEAK_BLOCK` samples, kept as it grows, for its waveform.
    rec_peaks: Vec<(f32, f32)>,
    recording: bool,
    /// The sounds found in the take or recording, split at its quiet.
    regions: Vec<Region>,
    /// Spans, in seconds, whose found sounds are left out of the split.
    dropped: Vec<(f32, f32)>,
    /// Recorder steps Cmd+Z takes back, latest last.
    rec_undo: Vec<RecUndo>,
    threshold: f32,
    gap: f32,
    /// The name new takes number from, and the tags they get.
    base: String,
    tags: String,
    plays: usize,
    beat: f32,
    placed: bool,
    bed: bool,
    /// What is playing: from when, for how long, on which waveform, from how far into it.
    playing: Option<(f32, f32, Wave, f32)>,
}

impl SoundEdit {
    pub(super) fn unkept(&mut self) {
        self.saved.clear();
        self.dirty = true;
    }

    fn new(page: Page) -> Self {
        Self {
            page,
            take: None,
            take_id: String::new(),
            take_cols: Vec::new(),
            meta: TakeMeta::default(),
            recipe: None,
            saved: String::new(),
            file: None,
            out: None,
            out_cols: Vec::new(),
            stale: None,
            takes: HashMap::new(),
            sel: None,
            dragging: false,
            press: None,
            undo: Vec::new(),
            redo: Vec::new(),
            dirty: false,
            first: 0,
            typing: None,
            rec: Vec::new(),
            rec_rate: 48_000,
            rec_peaks: Vec::new(),
            recording: false,
            regions: Vec::new(),
            dropped: Vec::new(),
            rec_undo: Vec::new(),
            threshold: -40.0,
            gap: 0.3,
            base: "take".into(),
            tags: String::new(),
            plays: 6,
            beat: 0.7,
            placed: false,
            bed: true,
            playing: None,
        }
    }

    fn text(&self) -> String {
        match &self.recipe {
            Some(r) => r.to_text(),
            None => self.meta.to_text(),
        }
    }

    /// Makes one change to the recipe or the take's words as a step to undo.
    fn change(&mut self, now: f32, f: impl FnOnce(&mut Self)) {
        let before = self.text();
        f(self);
        if self.text() == before {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.touched(now);
    }

    fn touched(&mut self, now: f32) {
        self.dirty = self.text() != self.saved;
        if let Some(r) = &self.recipe {
            self.stale = Some(now);
            self.first = self.first.min(r.ops.len().saturating_sub(1));
        }
    }

    fn set_text(&mut self, text: &str) {
        match &mut self.recipe {
            Some(r) => {
                if let Ok(back) = Recipe::parse(text) {
                    *r = back;
                }
            }
            None => self.meta = TakeMeta::parse(text),
        }
    }

    fn rendered(&self) -> Option<&Pcm> {
        self.out.as_ref().and_then(|o| o.as_ref().ok())
    }

    /// The recording as a sound.
    fn recording(&self) -> Pcm {
        Pcm::mono(self.rec_rate, self.rec.clone())
    }

    fn has_source(&self) -> bool {
        match self.page {
            Page::Recorder => !self.rec.is_empty(),
            _ => self.take.is_some(),
        }
    }

    /// The length of what the take page or recorder splits, in seconds.
    fn source_secs(&self) -> f32 {
        match self.page {
            Page::Recorder => self.rec.len() as f32 / self.rec_rate.max(1) as f32,
            _ => self.take.as_ref().map_or(0.0, Pcm::secs),
        }
    }

    /// The recording's waveform in `n` columns, from its kept peaks.
    fn rec_columns(&self, n: usize) -> Vec<(f32, f32)> {
        let p = &self.rec_peaks;
        if p.is_empty() {
            return vec![(0.0, 0.0); n];
        }
        (0..n)
            .map(|c| {
                let a = c * p.len() / n;
                let b = ((c + 1) * p.len() / n).max(a + 1).min(p.len());
                p[a..b]
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(lo, hi), (l, h)| {
                        (lo.min(*l), hi.max(*h))
                    })
            })
            .collect()
    }

    fn clear_recording(&mut self) {
        self.rec.clear();
        self.rec_peaks.clear();
        self.regions.clear();
        self.dropped.clear();
    }

    /// What the take page or recorder splits: the take, or the recording.
    fn source(&self) -> Option<Pcm> {
        match self.page {
            Page::Recorder => (!self.rec.is_empty()).then(|| self.recording()),
            _ => self.take.clone(),
        }
    }

    fn find_regions(&mut self) {
        let Some(p) = self.source() else {
            self.regions.clear();
            return;
        };
        let rate = p.rate as f32;
        let dropped = &self.dropped;
        self.regions = snd::regions(&p, self.threshold, self.gap, 0.05, 0.03)
            .into_iter()
            .filter(|&(a, b)| {
                let (a, b) = (a as f32 / rate, b as f32 / rate);
                !dropped.iter().any(|&(x, y)| a < y && x < b)
            })
            .collect();
    }

    /// Sets the recording aside so Cmd+Z can bring it back.
    fn set_recording_aside(&mut self) {
        if self.rec.is_empty() {
            return;
        }
        self.rec_undo.push(RecUndo::Recording {
            rec: std::mem::take(&mut self.rec),
            peaks: std::mem::take(&mut self.rec_peaks),
            rate: self.rec_rate,
            dropped: std::mem::take(&mut self.dropped),
        });
        self.regions.clear();
    }
}

/// A recorder step to take back.
enum RecUndo {
    /// A span left out of the found sounds.
    Drop,
    /// A recording discarded or recorded over.
    Recording {
        rec: Vec<f32>,
        peaks: Vec<(f32, f32)>,
        rate: u32,
        dropped: Vec<(f32, f32)>,
    },
}

/// The list name of a sound, a take, and back.
pub(super) fn sound_name(name: &str) -> String {
    format!("{}{}", sprite::SOUND_PREFIX, name.to_ascii_uppercase())
}

pub(super) fn take_name(id: &str) -> String {
    format!("{}{}", sprite::TAKE_PREFIX, id.to_ascii_uppercase())
}

fn page_of(name: &str) -> Option<Page> {
    if name == sprite::RECORDER {
        return Some(Page::Recorder);
    }
    let id = |rest: &str| {
        let id = rest.to_ascii_lowercase();
        snd::valid_id(&id).then_some(id)
    };
    if let Some(rest) = name.strip_prefix(sprite::SOUND_PREFIX) {
        return id(rest).map(Page::Sound);
    }
    name.strip_prefix(sprite::TAKE_PREFIX)
        .and_then(id)
        .map(Page::Take)
}

/// A sound file's name without its extension.
fn stem(file: &str) -> &str {
    file.strip_suffix(".ogg")
        .or_else(|| file.strip_suffix(".wav"))
        .unwrap_or(file)
}

/// The first `<base>-2`, `<base>-3` and so on not among `taken`, where base is `name` without its number.
fn next_variant(name: &str, taken: &[String]) -> String {
    let base = match name.rsplit_once('-') {
        Some((b, n)) if !b.is_empty() && n.parse::<u32>().is_ok() => b,
        _ => name,
    };
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|v| !taken.contains(v))
        .expect("some number is free")
}

fn takes_label(verb: &str, n: usize) -> String {
    format!("{verb} {n} take{}", if n == 1 { "" } else { "s" })
}

fn secs(v: f32) -> String {
    format!("{v:.2}s")
}

impl Editor {
    /// Every sound, then every take, then the recorder, for the list.
    pub(super) fn sound_names(&self) -> Vec<(String, bool)> {
        self.take_words.borrow_mut().clear();
        let recipes = self.store.recipe_names();
        let mut sounds: Vec<String> = self
            .store
            .sound_files()
            .iter()
            .map(|f| stem(f).to_string())
            .chain(recipes.iter().cloned())
            .collect();
        sounds.sort();
        sounds.dedup();
        let mut out = vec![(sprite::RECORDER.to_string(), false)];
        let own = |s: &String| recipes.contains(s) || (self.modding && !self.store.plays_only(s));
        out.extend(sounds.iter().map(|s| (sound_name(s), own(s))));
        out.extend(self.store.take_ids().iter().map(|id| (take_name(id), true)));
        out
    }

    fn sound_taken(&self) -> Vec<String> {
        let mut taken: Vec<String> = self
            .store
            .sound_files()
            .iter()
            .map(|f| stem(f).to_string())
            .collect();
        taken.extend(self.store.recipe_names());
        taken
    }

    fn load_take(&self, id: &str) -> Option<Pcm> {
        snd::decode(&self.store.read_take(id)?).ok()
    }

    /// The saved file of the sound `name`, decoded.
    fn load_sound_file(&self, name: &str) -> Option<Pcm> {
        let files = self.store.sound_files();
        let file = files.iter().find(|f| stem(f) == name)?;
        snd::decode(&self.store.read_sound(file)?).ok()
    }

    /// Opens a sound page from the list; true if `name` is one.
    pub(super) fn open_sound(&mut self, name: &str) -> bool {
        let Some(page) = page_of(name) else {
            return false;
        };
        let mut s = SoundEdit::new(page.clone());
        match &page {
            Page::Recorder => {
                self.leave_sound();
                if let Some(kept) = self.recorder.take() {
                    s = kept;
                }
            }
            Page::Take(id) => {
                let Some(take) = self.load_take(id) else {
                    self.say(format!("The take {id} won't read"));
                    return true;
                };
                s.take_cols = snd::columns(&take, BIG_WAVE.w as usize);
                s.take = Some(take);
                s.meta = TakeMeta::parse(&self.store.take_meta(id).unwrap_or_default());
                s.saved = s.meta.to_text();
                s.base = id
                    .rsplit_once('-')
                    .map_or(id.as_str(), |(b, _)| b)
                    .to_string();
                s.find_regions();
            }
            Page::Sound(n) => {
                s.file = self.load_sound_file(n);
                if let Some(text) = self.store.recipe(n) {
                    match Recipe::parse(&text) {
                        Ok(r) => {
                            s.saved = r.to_text();
                            s.recipe = Some(r);
                        }
                        Err(e) => self.say(format!("{n}'s recipe won't read: {e}")),
                    }
                }
                if s.recipe.is_none() && s.file.is_none() {
                    self.say(format!("{n} won't read"));
                }
            }
        }
        self.start_sound(name, s);
        true
    }

    fn start_sound(&mut self, name: &str, mut s: SoundEdit) {
        if let Some(r) = &s.recipe {
            s.take = self.load_take(&r.take);
            s.take_id = r.take.clone();
            s.take_cols = s
                .take
                .as_ref()
                .map(|t| snd::columns(t, TAKE_WAVE.w as usize))
                .unwrap_or_default();
            s.stale = Some(f32::MIN);
        } else if let Some(f) = &s.file {
            s.out_cols = snd::columns(f, OUT_WAVE.w as usize);
            s.out = Some(Ok(f.clone()));
        }
        self.leave_sound();
        (self.map, self.data, self.data_link) = (None, None, None);
        self.sprite = Sprite {
            detail: Detail::PLAIN,
            alpha: Vec::new(),
            worn: Vec::new(),
            name: name.into(),
            frames: vec![Frame::blank(32, 32)],
            views: None,
            footprint: None,
            roof: None,
            north: None,
            west: None,
            top: None,
            backs: Vec::new(),
            card: None,
            clear_in_3d: Vec::new(),
            paint: Default::default(),
            style: Default::default(),
        };
        (
            self.frame,
            self.view,
            self.stats,
            self.selection,
            self.naming,
        ) = (0, None, false, None, None);
        self.undo.clear();
        self.redo.clear();
        (self.dirty, self.stand_touched, self.changed) = (false, false, true);
        self.sound = Some(s);
        self.render_sound(true);
    }

    /// Closes the open sound page, setting the recorder aside with its recording for when it opens again.
    pub(super) fn leave_sound(&mut self) {
        if let Some(mut s) = self
            .sound
            .take()
            .filter(|s| matches!(s.page, Page::Recorder))
        {
            if std::mem::take(&mut s.recording) {
                s.find_regions();
            }
            self.recorder = Some(s);
        }
    }

    /// Renders the open recipe once it has settled, or at once with `now`.
    pub(super) fn render_sound(&mut self, now: bool) {
        let clock = self.clock;
        let Some(s) = &mut self.sound else { return };
        let Some(r) = s.recipe.clone() else { return };
        match s.stale {
            Some(t) if now || clock - t >= SETTLE => {}
            _ => return,
        }
        s.stale = None;
        let mut wanted: Vec<String> = vec![r.take.clone()];
        wanted.extend(r.ops.iter().filter_map(|o| o.take.clone()));
        for id in wanted {
            if !s.takes.contains_key(&id)
                && let Some(p) = self.store.read_take(&id).and_then(|b| snd::decode(&b).ok())
            {
                s.takes.insert(id, p);
            }
        }
        let takes = &s.takes;
        let out = r.render(&|id| takes.get(id).cloned());
        s.out_cols = match &out {
            Ok(p) => snd::columns(p, OUT_WAVE.w as usize),
            Err(_) => Vec::new(),
        };
        if s.take.is_none() || s.take_id != r.take {
            if s.take_id != r.take {
                s.sel = None;
            }
            s.take_id = r.take.clone();
            s.take = s.takes.get(&r.take).cloned();
            s.take_cols = s
                .take
                .as_ref()
                .map(|t| snd::columns(t, TAKE_WAVE.w as usize))
                .unwrap_or_default();
        }
        s.out = Some(out);
    }

    pub(super) fn sound_tick(&mut self) {
        self.render_sound(false);
        let clock = self.clock;
        if let Some(s) = &mut self.sound
            && let Some((start, len, _, _)) = s.playing
            && clock - start > len
        {
            s.playing = None;
        }
    }

    /// Asks the platform to play `pcm`, shown with a playhead on `wave` from `from` seconds in.
    fn play_sound(&mut self, pcm: Pcm, wave: Wave, from: f32) {
        let clock = self.clock;
        if let Some(s) = &mut self.sound {
            s.playing = Some((clock, pcm.secs(), wave, from));
        }
        self.playback = Some(Playback::Play(pcm));
    }

    fn stop_sound(&mut self) {
        if let Some(s) = &mut self.sound {
            s.playing = None;
        }
        self.playback = Some(Playback::Stop);
    }

    /// What the platform should play or stop, once.
    pub fn take_playback(&mut self) -> Option<Playback> {
        self.playback.take()
    }

    /// Whether the recorder wants the microphone.
    pub fn wants_mic(&self) -> bool {
        self.sound.as_ref().is_some_and(|s| s.recording)
    }

    /// Takes samples from the microphone, mono at `rate`.
    pub fn feed_mic(&mut self, samples: &[f32], rate: u32) {
        let Some(s) = self.sound.as_mut().filter(|s| s.recording) else {
            return;
        };
        if s.rec.is_empty() {
            s.rec_rate = rate.max(1);
        }
        let room = (MAX_RECORD * s.rec_rate as f32) as usize;
        let take = samples.len().min(room.saturating_sub(s.rec.len()));
        let whole = s.rec.len() / PEAK_BLOCK;
        s.rec.extend_from_slice(&samples[..take]);
        s.rec_peaks.truncate(whole);
        for block in s.rec[whole * PEAK_BLOCK..].chunks(PEAK_BLOCK) {
            s.rec_peaks.push(
                block
                    .iter()
                    .fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(*v), hi.max(*v))),
            );
        }
        if s.rec.len() >= room {
            self.stop_recording();
        }
    }

    /// The microphone couldn't open, or stopped.
    pub fn mic_failed(&mut self, why: &str) {
        if let Some(s) = &mut self.sound {
            s.recording = false;
        }
        self.say(format!("The microphone isn't recording: {why}"));
    }

    fn stop_recording(&mut self) {
        let Some(s) = &mut self.sound else { return };
        s.recording = false;
        s.find_regions();
        let (n, len) = (s.regions.len(), s.recording().secs());
        self.say(format!(
            "Recorded {}: {n} sound{} found between quiet",
            secs(len),
            if n == 1 { "" } else { "s" }
        ));
    }

    /// Swaps a saved sound for the Ogg the page made of it, as `Store::swap_ogg`.
    pub fn swap_ogg(&mut self, name: &str, save: u32, ogg: &[u8]) -> bool {
        self.store.swap_ogg(name, save, ogg)
    }

    /// Keeps a sound file from elsewhere as a new take, named after it, and opens it unless the open page has
    /// work in hand.
    pub fn import_sound(&mut self, file: &str, bytes: &[u8]) {
        let pcm = match snd::decode(bytes) {
            Ok(p) => p,
            Err(e) => return self.say(format!("{file}: {e}")),
        };
        let stem = file
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(file)
            .rsplit_once('.')
            .map_or(file, |(s, _)| s);
        let meta = TakeMeta {
            note: format!("imported from {stem}"),
            ..Default::default()
        };
        match self.keep_take(stem, &pcm, &meta) {
            Ok(id) => {
                self.names = self.all_names();
                if self.unsaved() || self.wants_mic() {
                    return self.say(format!("Kept {file} as the take {id}, in the list"));
                }
                self.open(&take_name(&id));
                self.reveal();
                self.say(format!("Kept {file} as the take {id}"));
            }
            Err(e) => self.say(format!("Couldn't keep {file}: {e}")),
        }
    }

    /// Saves `pcm` as a new take numbered from `base`; returns its id.
    fn keep_take(&mut self, base: &str, pcm: &Pcm, meta: &TakeMeta) -> Result<String, String> {
        let id = snd::next_id(base, &self.store.take_ids());
        let flac = snd::flac(pcm)?;
        self.store.save_take(&id, Some(&flac), &meta.to_text())?;
        Ok(id)
    }

    /// Keeps the found regions, or all of the recording with `whole`, as new takes.
    fn keep_takes(&mut self, whole: bool) {
        let Some(s) = &self.sound else { return };
        let Some(source) = s.source() else {
            return self.say("Record something first");
        };
        let pieces = if whole {
            vec![source]
        } else if s.regions.is_empty() {
            return self
                .say("No sounds stand out from the quiet: lower the threshold, or keep it whole");
        } else {
            snd::slice_takes(&source, &s.regions)
        };
        let meta = TakeMeta {
            tags: TakeMeta::words(&s.tags),
            credit: if matches!(s.page, Page::Recorder) {
                "recorded in the editor".into()
            } else {
                s.meta.credit.clone()
            },
            license: s.meta.license.clone(),
            note: String::new(),
        };
        let mut meta = meta;
        if let Page::Take(id) = &s.page {
            if s.tags.is_empty() {
                meta.tags = s.meta.tags.clone();
            }
            meta.note = format!("cut from {id}");
        }
        let base = s.base.clone();
        let mut kept = Vec::new();
        for p in &pieces {
            match self.keep_take(&base, p, &meta) {
                Ok(id) => kept.push(id),
                Err(e) => return self.say(format!("Couldn't keep a take: {e}")),
            }
        }
        if let Some(s) = self
            .sound
            .as_mut()
            .filter(|s| matches!(s.page, Page::Recorder))
        {
            s.clear_recording();
        }
        self.names = self.all_names();
        let note = match kept.as_slice() {
            [one] => format!("Kept the take {one}"),
            [first, .., last] => format!("Kept {} takes, {first} to {last}", kept.len()),
            [] => String::new(),
        };
        self.say(note);
    }

    /// Keeps the span picked on the take as a new take.
    fn keep_selection(&mut self) {
        let Some(s) = &self.sound else { return };
        let (Some(take), Some((a, b))) = (s.source(), s.sel) else {
            return self.say("Drag across the waveform to pick a span first");
        };
        let piece = snd::slice_takes(&take, &[(take.frame_at(a), take.frame_at(b))]);
        let mut meta = s.meta.clone();
        if matches!(s.page, Page::Recorder) {
            meta.tags = TakeMeta::words(&s.tags);
            meta.credit = "recorded in the editor".into();
        }
        if let Page::Take(id) = &s.page {
            meta.note = format!("cut from {id} at {}", secs(a));
        }
        let base = s.base.clone();
        let Some(p) = piece.first() else { return };
        match self.keep_take(&base, p, &meta) {
            Ok(id) => {
                self.names = self.all_names();
                self.say(format!("Kept the span as the take {id}"));
            }
            Err(e) => self.say(format!("Couldn't keep it: {e}")),
        }
    }

    /// Starts a sound from the open take: trimmed to where it's loud, centered, at a -1 dB peak, faded out.
    fn make_sound(&mut self, name: &str) {
        let name = name.trim().to_ascii_lowercase();
        if !snd::valid_id(&name) {
            return self
                .say("A sound's name is lowercase letters, digits, - and _, such as groan-5");
        }
        if self.sound_taken().contains(&name) && !self.store.plays_only(&name) {
            return self.say(format!(
                "{name} already exists: open it, or pick another name"
            ));
        }
        let Some(s) = &self.sound else { return };
        let Page::Take(id) = &s.page else { return };
        let Some(take) = &s.take else { return };
        let mut ops = Vec::new();
        let (a, b) = match s.sel {
            Some((a, b)) => (take.frame_at(a), take.frame_at(b)),
            None => snd::trim_bounds(take, -45.0, 0.02).unwrap_or((0, take.len())),
        };
        if a > 0 || b < take.len() {
            let mut trim = Op::new("trim").expect("trim is an edit");
            trim.args = vec![a as f32 / take.rate as f32, b as f32 / take.rate as f32];
            ops.push(trim);
        }
        for key in ["dc", "normalize", "fade_out"] {
            ops.extend(Op::new(key));
        }
        if let Some(f) = ops.last_mut().filter(|o| o.key == "fade_out") {
            f.args[0] = 0.02;
        }
        let recipe = Recipe {
            take: id.clone(),
            ops,
        };
        self.new_sound(&name, recipe);
    }

    /// Opens `recipe` as the unsaved sound `name`.
    fn new_sound(&mut self, name: &str, recipe: Recipe) {
        let mut s = SoundEdit::new(Page::Sound(name.into()));
        s.recipe = Some(recipe);
        s.dirty = true;
        let list = sound_name(name);
        if !self.names.iter().any(|(n, _)| *n == list) {
            self.names.push((list.clone(), false));
        }
        self.start_sound(&list, s);
        self.reveal();
        self.say(format!("{name} is new: Save renders it to {name}.ogg"));
    }

    /// Keeps the open sound's file, which has no recipe, as a take, and starts a recipe from it.
    fn sound_as_take(&mut self) {
        let Some(s) = &self.sound else { return };
        let Page::Sound(name) = s.page.clone() else {
            return;
        };
        if self.store.plays_only(&name) {
            return self.say(OWN_SOUND);
        }
        let Some(file) = s.file.clone() else {
            return self.say("This sound has no file to start from");
        };
        let meta = TakeMeta {
            note: format!("the game's {name} before it had a recipe"),
            ..Default::default()
        };
        match self.keep_take(&name, &file, &meta) {
            Ok(id) => {
                self.names = self.all_names();
                let recipe = Recipe {
                    take: id.clone(),
                    ops: Vec::new(),
                };
                let mut s = SoundEdit::new(Page::Sound(name.clone()));
                s.recipe = Some(recipe);
                s.file = Some(file);
                s.dirty = true;
                let list = sound_name(&name);
                self.start_sound(&list, s);
                self.say(format!(
                    "{name} now starts from the take {id}: Save keeps its recipe"
                ));
            }
            Err(e) => self.say(format!("Couldn't keep it as a take: {e}")),
        }
    }

    fn save_sound(&mut self) {
        self.render_sound(true);
        let note = self.save_sound_page();
        self.names = self.all_names();
        self.say(note);
    }

    /// The key of what the open page saves.
    pub(super) fn sound_kept_as(&self) -> Option<String> {
        match &self.sound.as_ref()?.page {
            Page::Recorder => None,
            Page::Take(id) => Some(format!("take/{id}.txt")),
            Page::Sound(name) => Some(format!("recipe/{name}")),
        }
    }

    /// Saves the open take's words or sound; says how it went.
    fn save_sound_page(&mut self) -> String {
        let Some(s) = &mut self.sound else {
            return String::new();
        };
        match s.page.clone() {
            Page::Recorder => String::new(),
            Page::Take(id) => {
                let text = s.meta.to_text();
                match self.store.save_take(&id, None, &text) {
                    Ok(()) => {
                        (s.saved, s.dirty) = (text, false);
                        self.take_words.borrow_mut().remove(&id);
                        format!("Saved the take {id}")
                    }
                    Err(e) => format!("Not saved: {e}"),
                }
            }
            Page::Sound(name) => {
                let Some(r) = &s.recipe else {
                    if self.store.plays_only(&name) {
                        return OWN_SOUND.into();
                    }
                    return "Start a recipe with Edit as a take first".into();
                };
                let text = r.to_text();
                let pcm = match &s.out {
                    Some(Ok(p)) => p.clone(),
                    Some(Err(e)) => return format!("Not saved: {e}"),
                    None => return String::new(),
                };
                if pcm.secs() > last_harvest_game::MAX_SOUND_SECONDS
                    && !last_harvest_game::sound_loops(&name)
                {
                    return format!(
                        "Not saved: the game plays at most {} seconds of a sound",
                        last_harvest_game::MAX_SOUND_SECONDS
                    );
                }
                match self.store.save_sound(&name, &text, &pcm) {
                    Ok(file) => {
                        (s.saved, s.dirty) = (text, false);
                        s.file = Some(pcm);
                        format!("Saved {file}")
                    }
                    Err(e) => format!("Not saved: {e}"),
                }
            }
        }
    }

    /// The sounds whose recipes start from the take `id` or layer it in.
    fn made_from(&self, id: &str) -> Vec<String> {
        let mut names = self.store.recipe_names();
        names.retain(|n| {
            self.store
                .recipe(n)
                .and_then(|t| Recipe::parse(&t).ok())
                .is_some_and(|r| {
                    r.take == id || r.ops.iter().any(|o| o.take.as_deref() == Some(id))
                })
        });
        names
    }

    fn delete_sound(&mut self) {
        let Some(s) = &self.sound else { return };
        let what = match &s.page {
            Page::Recorder => return,
            Page::Take(id) => format!("the take {id}"),
            Page::Sound(n) => format!("{n} and its recipe"),
        };
        if self.delete_armed <= 0.0 {
            self.delete_armed = DELETE_CONFIRM;
            let used = match &s.page {
                Page::Take(id) => self.made_from(id),
                _ => Vec::new(),
            };
            let warn = match used.as_slice() {
                [] => String::new(),
                [one] => format!("; {one} is made from it"),
                [one, rest @ ..] => format!("; {one} and {} more are made from it", rest.len()),
            };
            return self.say(format!(
                "Press Delete again to remove {what} for good{warn}"
            ));
        }
        self.delete_armed = 0.0;
        let done = match s.page.clone() {
            Page::Take(id) => self.store.delete_take(&id),
            Page::Sound(n) => self.store.delete_sound(&n),
            Page::Recorder => Ok(()),
        };
        if let Err(e) = done {
            return self.say(format!("Couldn't delete {what}: {e}"));
        }
        self.sound = None;
        self.sprite.name.clear();
        self.names = self.all_names();
        self.changed = true;
        self.say(format!("Deleted {what}"));
    }

    pub(super) fn sound_buttons(
        &self,
        s: &SoundEdit,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        let side = |col: usize, row: f32| (SIDE_X + col as f32 * 120.0, CANVAS.y + row * 30.0);
        let wide = |push: &mut Push, row: f32, a: Action, label: &str, on: bool| {
            push(SIDE_X, CANVAS.y + row * 30.0, SIDE_W, 26.0, a, label, on);
        };
        match &s.page {
            Page::Recorder => {
                wide(
                    push,
                    0.0,
                    Action::SoundRecord,
                    if s.recording { "Stop  R" } else { "Record  R" },
                    s.recording,
                );
                wide(
                    push,
                    4.0,
                    Action::SoundKeep(false),
                    &takes_label("Keep", s.regions.len()),
                    false,
                );
                wide(push, 5.0, Action::SoundKeep(true), "Keep it whole", false);
                wide(
                    push,
                    6.0,
                    Action::SoundKeepSel,
                    "Keep the span as a take",
                    false,
                );
                wide(push, 7.0, Action::SoundDropSel, "Drop the span", false);
                wide(
                    push,
                    8.0,
                    Action::SoundDiscard,
                    "Discard all",
                    self.delete_armed > 0.0,
                );
                wide(
                    push,
                    10.0,
                    Action::SoundLine(4),
                    "Name new takes",
                    s.typing.is_none()
                        && self
                            .naming
                            .as_ref()
                            .is_some_and(|(l, _)| *l == Line::TakeBase),
                );
                wide(
                    push,
                    11.0,
                    Action::SoundLine(0),
                    "Tag new takes",
                    self.naming.as_ref().is_some_and(|(l, _)| *l == Line::Tags),
                );
                wide(
                    push,
                    13.0,
                    Action::SoundImport,
                    "Import a sound file",
                    false,
                );
            }
            Page::Take(_) => {
                wide(push, 2.0, Action::SoundPlaySel, "Play the span", false);
                wide(
                    push,
                    3.0,
                    Action::SoundKeepSel,
                    "Keep the span as a take",
                    false,
                );
                wide(
                    push,
                    4.0,
                    Action::SoundKeep(false),
                    &takes_label("Split into", s.regions.len()),
                    false,
                );
                wide(
                    push,
                    7.0,
                    Action::SoundMake,
                    "Make a sound",
                    self.naming
                        .as_ref()
                        .is_some_and(|(l, _)| *l == Line::SoundName),
                );
                for (i, (_, line)) in LINES.iter().enumerate() {
                    let on = self.naming.as_ref().is_some_and(|(l, _)| l == line);
                    push(
                        CANVAS.x + CANVAS.w - 64.0,
                        LINE_TOP + i as f32 * LINE_ROW,
                        56.0,
                        28.0,
                        Action::SoundLine(i),
                        "Edit",
                        on,
                    );
                }
                for (i, a) in [Action::Delete, Action::Revert, Action::Save]
                    .into_iter()
                    .enumerate()
                {
                    let label = ["Delete", "Revert", "Save"][i];
                    let on = match a {
                        Action::Save => s.dirty,
                        Action::Delete => self.delete_armed > 0.0,
                        _ => false,
                    };
                    push(614.0 + i as f32 * 102.0, 8.0, 94.0, 34.0, a, label, on);
                }
            }
            Page::Sound(name) => {
                for (i, a) in [Action::Delete, Action::Revert, Action::Save]
                    .into_iter()
                    .enumerate()
                {
                    let label = ["Delete", "Revert", "Save"][i];
                    let on = match a {
                        Action::Save => s.dirty,
                        Action::Delete => self.delete_armed > 0.0,
                        _ => false,
                    };
                    push(614.0 + i as f32 * 102.0, 8.0, 94.0, 34.0, a, label, on);
                }
                if s.recipe.is_none() {
                    if !self.store.plays_only(name) {
                        wide(push, 7.0, Action::SoundAsTake, "Edit as a take", false);
                    }
                } else {
                    let (x, y) = side(0, 1.0);
                    push(x, y, 112.0, 26.0, Action::SoundPlayTake, "Play take", false);
                    let (x, y) = side(1, 1.0);
                    push(x, y, 112.0, 26.0, Action::SoundCompare, "Compare", false);
                    wide(push, 6.0, Action::SoundTrimSel, "Trim to the span", false);
                    let (x, y) = side(0, 7.0);
                    push(
                        x,
                        y,
                        112.0,
                        26.0,
                        Action::SoundVariant,
                        "New variant",
                        false,
                    );
                    let (x, y) = side(1, 7.0);
                    push(x, y, 112.0, 26.0, Action::SoundRefresh, "Render", false);
                    for (i, k) in KINDS.iter().enumerate() {
                        let (x, y) = (
                            SIDE_X + (i % 2) as f32 * 120.0,
                            CANVAS.y + 9.0 * 30.0 + (i / 2) as f32 * 27.0,
                        );
                        push(x, y, 112.0, 24.0, Action::SoundAdd(i), k.label, false);
                    }
                    self.op_buttons(s, push);
                }
                wide(push, 2.0, Action::SoundAudition, "Audition  A", false);
                let (x, y) = side(0, 5.0);
                push(x, y, 112.0, 26.0, Action::SoundPlaced, "Placed", s.placed);
                let (x, y) = side(1, 5.0);
                push(x, y, 112.0, 26.0, Action::SoundBed, "Ambience", s.bed);
            }
        }
        if !matches!(s.page, Page::Recorder) || !s.rec.is_empty() {
            let (x, y) = side(0, 1.0 - matches!(s.page, Page::Sound(_)) as u8 as f32);
            push(x, y, 112.0, 26.0, Action::SoundPlay, "Play  Space", false);
            let (x, y) = side(1, 1.0 - matches!(s.page, Page::Sound(_)) as u8 as f32);
            push(x, y, 112.0, 26.0, Action::SoundStop, "Stop  Esc", false);
        }
        let rows: &[f32] = match (&s.page, s.has_source()) {
            (Page::Sound(_), _) => &[3.0, 4.0],
            (Page::Recorder, true) => &[2.0, 3.0],
            (Page::Take(_), true) => &[5.0, 6.0],
            _ => &[],
        };
        let actions = match s.page {
            Page::Sound(_) => [
                Action::SoundPlays(-1),
                Action::SoundPlays(1),
                Action::SoundBeat(-1),
                Action::SoundBeat(1),
            ],
            _ => [
                Action::SoundThreshold(-1),
                Action::SoundThreshold(1),
                Action::SoundGap(-1),
                Action::SoundGap(1),
            ],
        };
        for (i, &row) in rows.iter().enumerate() {
            let y = CANVAS.y + row * 30.0;
            push(SIDE_X + 150.0, y, 38.0, 26.0, actions[i * 2], "-", false);
            push(
                SIDE_X + 194.0,
                y,
                38.0,
                26.0,
                actions[i * 2 + 1],
                "+",
                false,
            );
        }
    }

    fn op_buttons(
        &self,
        s: &SoundEdit,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        let Some(r) = &s.recipe else { return };
        let right = CANVAS.x + CANVAS.w;
        for (row, op) in r.ops.iter().enumerate().skip(s.first).take(OP_ROWS) {
            let y = OPS_TOP + (row - s.first) as f32 * OP_ROW + 12.0;
            push(
                right - 30.0,
                y,
                26.0,
                18.0,
                Action::SoundRemove(row),
                "x",
                false,
            );
            push(
                right - 60.0,
                y,
                26.0,
                18.0,
                Action::SoundMove(row, 1),
                "v",
                false,
            );
            push(
                right - 90.0,
                y,
                26.0,
                18.0,
                Action::SoundMove(row, -1),
                "^",
                false,
            );
            let typed = s.typing == Some(row) && self.naming.is_some();
            push(
                right - 138.0,
                y,
                44.0,
                18.0,
                Action::SoundEditOp(row),
                "Edit",
                typed,
            );
            let n = op.kind().params.len();
            for p in 0..n {
                let x = right - 146.0 - (n - p) as f32 * 58.0;
                push(x, y, 26.0, 18.0, Action::SoundStep(row, p, -1), "-", false);
                push(
                    x + 28.0,
                    y,
                    26.0,
                    18.0,
                    Action::SoundStep(row, p, 1),
                    "+",
                    false,
                );
            }
        }
        if r.ops.len() > OP_ROWS {
            let y = OPS_TOP + OP_ROWS as f32 * OP_ROW + 4.0;
            push(
                right - 120.0,
                y,
                56.0,
                24.0,
                Action::SoundOpPage(-1),
                "Up",
                false,
            );
            push(
                right - 60.0,
                y,
                56.0,
                24.0,
                Action::SoundOpPage(1),
                "Down",
                false,
            );
        }
    }

    pub(super) fn sound_act(&mut self, a: Action, shift: bool) -> bool {
        let clock = self.clock;
        let Some(s) = &mut self.sound else {
            return false;
        };
        match a {
            Action::SoundPlay => {
                let (pcm, wave) = match s.page {
                    Page::Recorder => (Some(s.recording()), Wave::Take),
                    Page::Take(_) => (s.take.clone(), Wave::Take),
                    Page::Sound(_) => (s.rendered().cloned(), Wave::Out),
                };
                match pcm {
                    Some(p) => self.play_sound(p, wave, 0.0),
                    None => self.say("Nothing to play yet"),
                }
            }
            Action::SoundPlaySel => {
                let (Some(take), Some((a, b))) = (s.source(), s.sel) else {
                    return self.say_true("Drag across the waveform to pick a span first");
                };
                let p = take.slice(take.frame_at(a), take.frame_at(b));
                self.play_sound(p, Wave::Take, a);
            }
            Action::SoundPlayTake => match s.take.clone() {
                Some(t) => self.play_sound(t, Wave::Take, 0.0),
                None => self.say("Its take won't read"),
            },
            Action::SoundStop => self.stop_sound(),
            Action::SoundCompare => {
                let (Some(file), Some(out)) = (s.file.clone(), s.rendered().cloned()) else {
                    return self.say_true("Save it once to compare against the saved file");
                };
                let rate = out.rate;
                let file = file.resampled(rate);
                let gap = vec![0.0; rate as usize / 2];
                let chans = (0..file.chans.len().max(out.chans.len()))
                    .map(|c| {
                        let f = &file.chans[c.min(file.chans.len() - 1)];
                        let o = &out.chans[c.min(out.chans.len() - 1)];
                        [f.as_slice(), &gap, o].concat()
                    })
                    .collect();
                self.play_sound(Pcm { rate, chans }, Wave::Out, -file.secs() - 0.5);
                self.say("The saved file, then the edit");
            }
            Action::SoundAudition => self.audition(),
            Action::SoundPlays(by) => s.plays = (s.plays as i32 + by).clamp(1, 32) as usize,
            Action::SoundBeat(by) => {
                s.beat = ((s.beat + by as f32 * if shift { 0.01 } else { 0.05 }) * 100.0)
                    .round()
                    .clamp(2.0, 300.0)
                    / 100.0
            }
            Action::SoundPlaced => s.placed = !s.placed,
            Action::SoundBed => s.bed = !s.bed,
            Action::SoundAdd(i) => {
                let Some(mut op) = KINDS.get(i).and_then(|k| Op::new(k.key)) else {
                    return true;
                };
                if op.take.is_some() {
                    op.take = self
                        .store
                        .take_ids()
                        .into_iter()
                        .find(|t| s.recipe.as_ref().is_some_and(|r| r.take != *t));
                    if op.take.is_none() {
                        return self.say_true("Record or import another take to layer in");
                    }
                }
                if op.key == "trim"
                    && let Some(t) = &s.take
                {
                    op.args = vec![0.0, t.secs()];
                }
                s.change(clock, |s| {
                    if let Some(r) = &mut s.recipe {
                        r.ops.push(op);
                    }
                });
                let n = s.recipe.as_ref().map_or(0, |r| r.ops.len());
                s.first = n.saturating_sub(OP_ROWS);
            }
            Action::SoundStep(row, p, by) => {
                s.change(clock, |s| {
                    if let Some(op) = s.recipe.as_mut().and_then(|r| r.ops.get_mut(row)) {
                        op.step(p, by, shift);
                    }
                });
            }
            Action::SoundMove(row, by) => s.change(clock, |s| {
                if let Some(r) = &mut s.recipe {
                    let to = row as i32 + by;
                    if to >= 0 && (to as usize) < r.ops.len() {
                        r.ops.swap(row, to as usize);
                    }
                }
            }),
            Action::SoundRemove(row) => s.change(clock, |s| {
                if let Some(r) = s.recipe.as_mut().filter(|r| row < r.ops.len()) {
                    r.ops.remove(row);
                }
            }),
            Action::SoundEditOp(row) => {
                let Some(line) = s.recipe.as_ref().and_then(|r| r.ops.get(row)).map(Op::line)
                else {
                    return true;
                };
                s.typing = Some(row);
                (self.naming, self.cursor) = (Some((Line::OpText, line)), CURSOR_END);
            }
            Action::SoundOpPage(by) => {
                let n = s.recipe.as_ref().map_or(0, |r| r.ops.len());
                s.first = (s.first as i32 + by * OP_ROWS as i32)
                    .clamp(0, n.saturating_sub(OP_ROWS) as i32) as usize;
            }
            Action::SoundTrimSel => {
                let Some((a, b)) = s.sel else {
                    return self
                        .say_true("Drag across the take's waveform to pick the span to keep");
                };
                s.change(clock, |s| {
                    let Some(r) = &mut s.recipe else { return };
                    match r.ops.first_mut().filter(|o| o.key == "trim") {
                        Some(t) => t.args = vec![a, b],
                        None => {
                            let mut t = Op::new("trim").expect("trim is an edit");
                            t.args = vec![a, b];
                            r.ops.insert(0, t);
                        }
                    }
                });
                s.sel = None;
            }
            Action::SoundRefresh => {
                s.takes.clear();
                s.take = None;
                s.stale = Some(f32::MIN);
                self.render_sound(true);
            }
            Action::SoundVariant => {
                let Page::Sound(name) = s.page.clone() else {
                    return true;
                };
                let Some(r) = s.recipe.clone() else {
                    return true;
                };
                let v = next_variant(&name, &self.sound_taken());
                self.new_sound(&v, r);
            }
            Action::SoundAsTake => self.sound_as_take(),
            Action::SoundMake => {
                let suggest = match &s.page {
                    Page::Take(id) => id
                        .rsplit_once('-')
                        .map_or(id.as_str(), |(b, _)| b)
                        .to_string(),
                    _ => String::new(),
                };
                (self.naming, self.cursor) = (
                    Some((Line::SoundName, next_variant(&suggest, &self.sound_taken()))),
                    CURSOR_END,
                );
            }
            Action::SoundKeepSel => self.keep_selection(),
            Action::SoundKeep(whole) => self.keep_takes(whole),
            Action::SoundDiscard => {
                if s.rec.is_empty() {
                    return self.say_true("There's no recording to discard");
                }
                if self.delete_armed <= 0.0 {
                    self.delete_armed = DELETE_CONFIRM;
                    return self.say_true(
                        "Press Discard all again to drop the whole recording; Cmd+Z brings it back",
                    );
                }
                self.delete_armed = 0.0;
                s.set_recording_aside();
                s.recording = false;
                self.say("Discarded the recording: Cmd+Z brings it back");
            }
            Action::SoundDropSel => {
                let Some((a, b)) = s.sel else {
                    return self.say_true("Drag across the sounds you don't want first");
                };
                let before = s.regions.len();
                s.dropped.push((a, b));
                s.find_regions();
                let gone = before - s.regions.len();
                if gone == 0 {
                    s.dropped.pop();
                    return self.say_true("No found sound is in that span");
                }
                s.rec_undo.push(RecUndo::Drop);
                s.sel = None;
                self.say(format!(
                    "Dropped {gone} sound{}: Cmd+Z brings {} back",
                    if gone == 1 { "" } else { "s" },
                    if gone == 1 { "it" } else { "them" }
                ));
            }
            Action::SoundRecord => {
                if s.recording {
                    self.stop_recording();
                } else {
                    s.set_recording_aside();
                    s.clear_recording();
                    s.recording = true;
                    self.stop_sound();
                    self.say("Recording: make each sound with a breath of quiet between");
                }
            }
            Action::SoundThreshold(by) => {
                s.threshold = (s.threshold + by as f32 * 2.0).clamp(-80.0, -6.0);
                s.find_regions();
            }
            Action::SoundGap(by) => {
                s.gap = ((s.gap + by as f32 * 0.05) * 100.0)
                    .round()
                    .clamp(5.0, 300.0)
                    / 100.0;
                s.find_regions();
            }
            Action::SoundLine(i) => {
                let line = match (&s.page, i) {
                    (_, 4) => Line::TakeBase,
                    (_, i) => LINES.get(i).map_or(Line::Tags, |l| l.1),
                };
                let text = match (line, &s.page) {
                    (Line::TakeBase, _) => s.base.clone(),
                    (Line::Tags, Page::Recorder) => s.tags.clone(),
                    (Line::Tags, _) => s.meta.tags.join(" "),
                    (Line::Credit, _) => s.meta.credit.clone(),
                    (Line::License, _) => s.meta.license.clone(),
                    (Line::Note, _) => s.meta.note.clone(),
                    _ => String::new(),
                };
                s.typing = None;
                (self.naming, self.cursor) = (Some((line, text)), CURSOR_END);
            }
            Action::SoundImport => {
                if self.modding || cfg!(target_arch = "wasm32") {
                    self.import_asked = true;
                } else {
                    self.say("Drop a WAV, Ogg or FLAC file on the window to keep it as a take");
                }
            }
            Action::Save => self.save_sound(),
            Action::Delete => self.delete_sound(),
            Action::Revert => {
                let name = self.sprite.name.clone();
                self.open_sound(&name);
                self.say("Reverted to the last save");
            }
            _ => return false,
        }
        true
    }

    fn say_true(&mut self, text: &str) -> bool {
        self.say(text);
        true
    }

    /// Plays the sound over and over the way the game would, its variations picked at random.
    fn audition(&mut self) {
        let Some(s) = &self.sound else { return };
        let Page::Sound(name) = &s.page else { return };
        let Some(out) = s.rendered().cloned() else {
            return self.say("Nothing to audition yet");
        };
        let base = match name.rsplit_once('-') {
            Some((b, n)) if n.parse::<u32>().is_ok() => b.to_string(),
            _ => name.clone(),
        };
        let mut variants = vec![out];
        let mut others = 0;
        for f in self.store.sound_files() {
            let st = stem(&f);
            let is_variant = st == base
                || st
                    .strip_prefix(&format!("{base}-"))
                    .is_some_and(|n| n.parse::<u32>().is_ok());
            if st != name
                && is_variant
                && let Some(p) = self.store.read_sound(&f).and_then(|b| snd::decode(&b).ok())
            {
                variants.push(p);
                others += 1;
            }
        }
        let bed = s
            .bed
            .then(|| {
                last_harvest_game::BEDS.iter().find_map(|(n, level)| {
                    let file = self
                        .store
                        .sound_files()
                        .into_iter()
                        .find(|f| stem(f) == *n)?;
                    let p = snd::decode(&self.store.read_sound(&file)?).ok()?;
                    Some((p.slice(0, p.rate as usize * 30), *level))
                })
            })
            .flatten();
        let had_bed = bed.is_some();
        let a = snd::Audition {
            plays: s.plays,
            gap: s.beat,
            jitter: last_harvest_game::SOUND_JITTER,
            placed: s.placed,
            bed,
            mix: last_harvest_game::SOUND_MIX * 2.0,
            rate: 44_100,
            seed: (self.clock * 1000.0) as u32 | 1,
        };
        let pcm = snd::audition(&variants, &a);
        self.play_sound(pcm, Wave::Out, f32::NAN);
        self.say(format!(
            "{} plays{}{}",
            a.plays,
            if others > 0 {
                format!(", picked from {} variations", others + 1)
            } else {
                String::new()
            },
            if had_bed { ", over the ambience" } else { "" }
        ));
    }

    /// Writes what was typed on a sound page.
    pub(super) fn commit_sound_line(&mut self, line: Line, text: &str) {
        let clock = self.clock;
        let Some(s) = &mut self.sound else { return };
        match line {
            Line::SoundName => self.make_sound(text),
            Line::TakeBase => {
                let t = text.to_ascii_lowercase();
                if snd::valid_id(&t) {
                    s.base = t;
                } else {
                    self.say("A take's name is lowercase letters, digits, - and _")
                }
            }
            Line::Tags if matches!(s.page, Page::Recorder) => {
                s.tags = TakeMeta::words(text).join(" ")
            }
            Line::Tags => s.change(clock, |s| s.meta.tags = TakeMeta::words(text)),
            Line::Credit => s.change(clock, |s| s.meta.credit = text.into()),
            Line::License => s.change(clock, |s| s.meta.license = text.into()),
            Line::Note => s.change(clock, |s| s.meta.note = text.into()),
            Line::OpText => {
                let Some(row) = s.typing.take() else { return };
                let parsed = Recipe::parse(&format!("take x\n{text}")).map(|r| r.ops);
                match parsed {
                    Ok(ops) if ops.len() == 1 => s.change(clock, |s| {
                        if let Some(op) = s.recipe.as_mut().and_then(|r| r.ops.get_mut(row)) {
                            *op = ops[0].clone();
                        }
                    }),
                    Ok(_) => self.say("One edit to a line"),
                    Err(e) => self.say(e.trim_start_matches("line 2: ").to_string()),
                }
            }
            _ => {}
        }
    }

    pub(super) fn sound_key(&mut self, key: Key) -> bool {
        let Some(s) = &mut self.sound else {
            return false;
        };
        match key {
            Key::Save => self.save_sound(),
            Key::Undo if matches!(s.page, Page::Recorder) && !s.recording => {
                match s.rec_undo.pop() {
                    Some(RecUndo::Drop) => {
                        s.dropped.pop();
                        s.find_regions();
                        self.say("Brought the dropped sounds back");
                    }
                    Some(RecUndo::Recording {
                        rec,
                        peaks,
                        rate,
                        dropped,
                    }) => {
                        (s.rec, s.rec_peaks, s.rec_rate, s.dropped) = (rec, peaks, rate, dropped);
                        s.find_regions();
                        self.say("Brought the recording back");
                    }
                    None => self.say("Nothing to bring back"),
                }
            }
            Key::Undo | Key::Redo => {
                let clock = self.clock;
                let now = s.text();
                let (from, to) = if key == Key::Undo {
                    (&mut s.undo, &mut s.redo)
                } else {
                    (&mut s.redo, &mut s.undo)
                };
                if let Some(text) = from.pop() {
                    to.push(now);
                    s.set_text(&text);
                    s.touched(clock);
                    self.status = None;
                }
            }
            Key::Char(' ') => {
                self.sound_act(Action::SoundPlay, false);
            }
            Key::Char('a') => {
                self.sound_act(Action::SoundAudition, false);
            }
            Key::Char('r') if matches!(s.page, Page::Recorder) => {
                self.sound_act(Action::SoundRecord, false);
            }
            Key::Escape => self.stop_sound(),
            Key::Up => {
                self.sound_act(Action::SoundOpPage(-1), false);
            }
            Key::Down => {
                self.sound_act(Action::SoundOpPage(1), false);
            }
            Key::Copy | Key::Cut | Key::Paste => {}
            _ => return false,
        }
        true
    }

    /// The waveform a point is on, and how far into it in seconds.
    fn wave_at(&self, p: [f32; 2]) -> Option<f32> {
        let s = self.sound.as_ref()?;
        let rect = match s.page {
            Page::Sound(_) => TAKE_WAVE,
            _ => BIG_WAVE,
        };
        let len = s.source_secs();
        (s.has_source() && rect.contains(p))
            .then(|| ((p[0] - rect.x) / rect.w).clamp(0.0, 1.0) * len)
    }

    pub(super) fn sound_down(&mut self, p: [f32; 2]) {
        let at = self.wave_at(p);
        let Some(s) = &mut self.sound else { return };
        self.naming = None;
        s.press = None;
        if matches!(s.page, Page::Sound(_)) && OUT_WAVE.contains(p) {
            if let Some(out) = s.rendered() {
                let t = ((p[0] - OUT_WAVE.x) / OUT_WAVE.w).clamp(0.0, 1.0) * out.secs();
                s.press = Some((Wave::Out, t, p[0]));
            }
            return;
        }
        match at {
            Some(t) => {
                s.sel = Some((t, t));
                s.dragging = true;
                s.press = Some((Wave::Take, t, p[0]));
            }
            None => s.sel = None,
        }
    }

    pub(super) fn sound_drag(&mut self, p: [f32; 2]) {
        let Some(s) = &self.sound else { return };
        if !s.dragging {
            return;
        }
        let rect = match s.page {
            Page::Sound(_) => TAKE_WAVE,
            _ => BIG_WAVE,
        };
        let len = s.source_secs();
        let t = ((p[0] - rect.x) / rect.w).clamp(0.0, 1.0) * len;
        if let Some(s) = &mut self.sound
            && let Some((a, _)) = s.sel
        {
            s.sel = Some((a, t));
            if s.press
                .is_some_and(|(_, _, x)| (p[0] - x).abs() >= CLICK_SLOP)
            {
                s.press = None;
            }
        }
    }

    pub(super) fn sound_up(&mut self) {
        let Some(s) = &mut self.sound else { return };
        s.dragging = false;
        let click = s.press.take();
        if click.is_some() {
            s.sel = None;
        } else if let Some((a, b)) = s.sel {
            let (a, b) = (a.min(b), a.max(b));
            s.sel = (b - a > 0.005).then_some((a, b));
        }
        let Some((wave, t, _)) = click.filter(|_| !s.recording) else {
            return;
        };
        let whole = match wave {
            Wave::Out => s.rendered().cloned(),
            Wave::Take => s.source(),
        };
        let Some(p) = whole else { return };
        let at = p.frame_at(t);
        let band = (wave == Wave::Take && !matches!(s.page, Page::Sound(_)))
            .then(|| {
                s.regions
                    .iter()
                    .find(|(a, b)| (*a..*b).contains(&at))
                    .copied()
            })
            .flatten();
        let (from, to) = (at, band.map_or(p.len(), |(_, end)| end));
        let piece = p.slice(from, to);
        if !piece.is_empty() {
            self.play_sound(piece, wave, from as f32 / p.rate as f32);
        }
    }

    pub(super) fn draw_sound(&self, c: &mut Canvas, s: &SoundEdit) {
        c.rect(LIST.x, LIST.y, LIST.w, LIST.h, PANEL);
        self.draw_list(c);
        let title = match &s.page {
            Page::Recorder => "Record and import".to_string(),
            Page::Take(id) => format!("Take {id}"),
            Page::Sound(n) => format!("{n}.ogg"),
        };
        c.label(
            format!("{title}{}", if s.dirty { "  (unsaved)" } else { "" }),
            12.0,
            12.0,
            26.0,
            TEXT,
            Align::Left,
        );
        c.rect(CANVAS.x, CANVAS.y, CANVAS.w, CANVAS.h, PANEL);
        let head = |c: &mut Canvas, text: String, y: f32| {
            c.label(text, CANVAS.x + 8.0, y, 15.0, DIM, Align::Left)
        };
        match &s.page {
            Page::Recorder => {
                let cols = s.rec_columns(BIG_WAVE.w as usize);
                draw_wave(
                    c,
                    BIG_WAVE,
                    &cols,
                    s.sel,
                    &s.regions,
                    s.rec.len(),
                    s.rec_rate,
                );
                let level = s
                    .rec
                    .iter()
                    .rev()
                    .take(2400)
                    .fold(0.0f32, |m, v| m.max(v.abs()));
                if s.recording {
                    c.rect(CANVAS.x + 8.0, CANVAS.y + 4.0, 14.0, 14.0, DANGER);
                    c.rect(CANVAS.x + 30.0, CANVAS.y + 6.0, 200.0 * level, 10.0, HOT);
                }
                head(
                    c,
                    format!("{}  {} found", secs(s.source_secs()), s.regions.len()),
                    BIG_WAVE.y + BIG_WAVE.h + 8.0,
                );
                let tips = [
                    "Record, then make each sound with a breath of quiet between.",
                    "Each sound found between the quiet becomes its own take.",
                    "Threshold and gap set what counts as quiet; Keep it whole skips the split.",
                    &format!(
                        "New takes: {}-001 on, tagged {}",
                        s.base,
                        if s.tags.is_empty() { "(none)" } else { &s.tags }
                    ),
                ];
                for (i, t) in tips.iter().enumerate() {
                    c.label(
                        t.to_string(),
                        CANVAS.x + 8.0,
                        LINE_TOP + i as f32 * 26.0,
                        16.0,
                        if i == 3 { TEXT } else { DIM },
                        Align::Left,
                    );
                }
                let typed = self.naming.as_ref().and_then(|(l, _)| match l {
                    Line::TakeBase => Some("Name new takes"),
                    Line::Tags => Some("Tag new takes"),
                    _ => None,
                });
                if let Some(what) = typed {
                    let y = LINE_TOP + 4.0 * 26.0 + 10.0;
                    c.rect(CANVAS.x + 4.0, y - 4.0, CANVAS.w - 8.0, 30.0, BUTTON);
                    c.label(
                        format!("{what}: {}", self.typed(40)),
                        CANVAS.x + 12.0,
                        y,
                        18.0,
                        HOT,
                        Align::Left,
                    );
                    c.label(
                        "type, then Enter to keep it or Esc to leave it".to_string(),
                        CANVAS.x + 12.0,
                        y + 32.0,
                        14.0,
                        DIM,
                        Align::Left,
                    );
                }
            }
            Page::Take(_) => {
                let len = s.take.as_ref().map_or(0, Pcm::len);
                let rate = s.take.as_ref().map_or(1, |t| t.rate);
                draw_wave(c, BIG_WAVE, &s.take_cols, s.sel, &s.regions, len, rate);
                if let Some(t) = &s.take {
                    head(c, stats(t), BIG_WAVE.y + BIG_WAVE.h + 8.0);
                }
                for (i, (label, line)) in LINES.iter().enumerate() {
                    let y = LINE_TOP + i as f32 * LINE_ROW;
                    c.label(
                        label.to_string(),
                        CANVAS.x + 8.0,
                        y + 4.0,
                        17.0,
                        DIM,
                        Align::Left,
                    );
                    let typed = self.naming.as_ref().filter(|(l, _)| l == line);
                    let value = match (typed, line) {
                        (Some(_), _) => self.typed(46),
                        (None, Line::Tags) => s.meta.tags.join(" "),
                        (None, Line::Credit) => s.meta.credit.clone(),
                        (None, Line::License) => s.meta.license.clone(),
                        (None, _) => s.meta.note.clone(),
                    };
                    let value: String = value.chars().take(46).collect();
                    c.label(
                        value,
                        CANVAS.x + 90.0,
                        y + 4.0,
                        17.0,
                        if typed.is_some() { HOT } else { TEXT },
                        Align::Left,
                    );
                }
            }
            Page::Sound(name) => {
                head(
                    c,
                    match &s.recipe {
                        Some(r) => format!("take {}", r.take),
                        None if self.store.plays_only(name) => OWN_SOUND.into(),
                        None => "no recipe: the file as the game has it".into(),
                    },
                    CANVAS.y + 4.0,
                );
                if s.recipe.is_some() {
                    let len = s.take.as_ref().map_or(0, Pcm::len);
                    let rate = s.take.as_ref().map_or(1, |t| t.rate);
                    let trim = s
                        .recipe
                        .as_ref()
                        .and_then(|r| r.ops.first())
                        .filter(|o| o.key == "trim")
                        .map(|o| (o.args[0], o.args[1]));
                    draw_wave(c, TAKE_WAVE, &s.take_cols, s.sel.or(trim), &[], len, rate);
                }
                head(c, "result".into(), OUT_WAVE.y - 20.0);
                match &s.out {
                    Some(Ok(p)) => {
                        draw_wave(c, OUT_WAVE, &s.out_cols, None, &[], p.len(), p.rate);
                        head(c, stats(p), OUT_WAVE.y + OUT_WAVE.h + 6.0);
                    }
                    Some(Err(e)) => c.label(
                        e.clone(),
                        OUT_WAVE.x + 8.0,
                        OUT_WAVE.y + 50.0,
                        17.0,
                        DANGER,
                        Align::Left,
                    ),
                    None => {}
                }
                if let Some(r) = &s.recipe {
                    for (row, op) in r.ops.iter().enumerate().skip(s.first).take(OP_ROWS) {
                        let y = OPS_TOP + (row - s.first) as f32 * OP_ROW;
                        if row % 2 == 0 {
                            c.rect(CANVAS.x, y, CANVAS.w, OP_ROW, [0.19, 0.19, 0.22, 1.0]);
                        }
                        let typed = self
                            .naming
                            .as_ref()
                            .filter(|(l, _)| *l == Line::OpText && s.typing == Some(row));
                        let text = match typed {
                            Some(_) => self.typed(26),
                            None => op.summary(),
                        };
                        let text: String = text.chars().take(26).collect();
                        c.label(
                            text,
                            CANVAS.x + 8.0,
                            y + 8.0,
                            16.0,
                            if typed.is_some() { HOT } else { TEXT },
                            Align::Left,
                        );
                        let n = op.kind().params.len();
                        for (p, param) in op.kind().params.iter().enumerate() {
                            let x = CANVAS.x + CANVAS.w - 146.0 - (n - p) as f32 * 58.0;
                            c.label(
                                param.name.to_string(),
                                x + 27.0,
                                y + 1.0,
                                10.0,
                                DIM,
                                Align::Center,
                            );
                        }
                    }
                    if r.ops.is_empty() {
                        c.label(
                            "Add edits from the list on the right; they run top to bottom."
                                .to_string(),
                            CANVAS.x + 8.0,
                            OPS_TOP + 8.0,
                            16.0,
                            DIM,
                            Align::Left,
                        );
                    }
                }
            }
        }
        if let Some((start, len, wave, from)) = s.playing.filter(|p| !p.3.is_nan()) {
            let t = self.clock - start + from;
            let (rect, total) = match (wave, &s.page) {
                (Wave::Out, _) => (OUT_WAVE, s.rendered().map_or(0.0, Pcm::secs)),
                (Wave::Take, Page::Sound(_)) => (TAKE_WAVE, s.take.as_ref().map_or(0.0, Pcm::secs)),
                (Wave::Take, Page::Recorder) => (BIG_WAVE, s.source_secs()),
                (Wave::Take, _) => (BIG_WAVE, s.take.as_ref().map_or(0.0, Pcm::secs)),
            };
            if total > 0.0 && t >= 0.0 && t <= total && len > 0.0 {
                c.rect(rect.x + rect.w * t / total, rect.y, 2.0, rect.h, HOT);
            }
        }
        let side = |row: f32| CANVAS.y + row * 30.0 + 5.0;
        let label = |c: &mut Canvas, text: String, row: f32| {
            c.label(text, SIDE_X, side(row), 15.0, TEXT, Align::Left)
        };
        match s.page {
            Page::Sound(_) => {
                label(c, format!("Plays {}", s.plays), 3.0);
                label(c, format!("Every {}", secs(s.beat)), 4.0);
                if s.recipe.is_some() {
                    c.label(
                        "Add an edit".to_string(),
                        SIDE_X,
                        side(8.0),
                        15.0,
                        DIM,
                        Align::Left,
                    );
                }
            }
            _ if s.has_source() => {
                let base = if matches!(s.page, Page::Recorder) {
                    2.0
                } else {
                    5.0
                };
                label(c, format!("Quiet {} dB", s.threshold), base);
                label(c, format!("Gap {}", secs(s.gap)), base + 1.0);
            }
            _ => {}
        }
        for b in self.buttons() {
            let r = b.rect;
            c.rect(r.x, r.y, r.w, r.h, if b.on { HOT } else { BUTTON });
            let size = if r.h < 24.0 { 14.0 } else { 16.0 };
            b.write_label(c, size);
        }
        let help = match s.page {
            Page::Recorder => {
                "R: record or stop   Space: play   Esc: stop playing   Cmd+Z: bring back"
            }
            Page::Take(_) => {
                "Drag across the waveform to pick a span   Space: play   Cmd+S: save the words"
            }
            Page::Sound(_) => {
                "Space: play   A: audition as the game plays it   -/+: step, Shift finer   Cmd+S: save"
            }
        };
        c.label(
            help,
            CANVAS.x,
            CANVAS.y + CANVAS.h + 12.0,
            15.0,
            DIM,
            Align::Left,
        );
        self.draw_overlays(c);
    }
}

/// A sound's length, levels, pitch, rate and channels on one line.
fn stats(p: &Pcm) -> String {
    format!(
        "{}   peak {:.1} dB   avg {:.1} dB   {:.0} Hz   {:.1} kHz {}",
        secs(p.secs()),
        snd::peak_db(p),
        snd::rms_db(p),
        snd::dominant_hz(p),
        p.rate as f32 / 1000.0,
        if p.chans.len() == 1 { "mono" } else { "stereo" }
    )
}

fn draw_wave(
    c: &mut Canvas,
    r: Rect,
    cols: &[(f32, f32)],
    sel: Option<(f32, f32)>,
    regions: &[Region],
    len: usize,
    rate: u32,
) {
    c.rect(r.x, r.y, r.w, r.h, [0.11, 0.11, 0.13, 1.0]);
    let mid = r.y + r.h / 2.0;
    c.rect(r.x, mid, r.w, 1.0, [0.3, 0.3, 0.34, 1.0]);
    let span = |c: &mut Canvas, a: f32, b: f32, color: Color| {
        let (a, b) = (a.min(b).clamp(0.0, 1.0), a.max(b).clamp(0.0, 1.0));
        c.rect(r.x + a * r.w, r.y, ((b - a) * r.w).max(1.0), r.h, color);
    };
    if len > 0 {
        for &(a, b) in regions {
            span(
                c,
                a as f32 / len as f32,
                b as f32 / len as f32,
                REGION_COLOR,
            );
        }
        if let Some((a, b)) = sel {
            let total = len as f32 / rate.max(1) as f32;
            span(c, a / total, b / total, SELECT_COLOR);
        }
    }
    let w = cols.len().max(1) as f32;
    for (i, (lo, hi)) in cols.iter().enumerate() {
        let top = mid - hi.clamp(-1.0, 1.0) * r.h / 2.0;
        let bottom = mid - lo.clamp(-1.0, 1.0) * r.h / 2.0;
        c.rect(
            r.x + i as f32 * r.w / w,
            top,
            (r.w / w).max(1.0),
            (bottom - top).max(1.0),
            WAVE_COLOR,
        );
    }
}

/// A query's value, with %XX and + decoded.
pub(super) fn query(path: &str, key: &str) -> Option<String> {
    let q = path.split_once('?')?.1;
    let raw = q
        .split('&')
        .find_map(|p| p.strip_prefix(key)?.strip_prefix('='))?;
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(
                    std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""),
                    16,
                ) {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn reply(status: u16, body: impl Into<String>) -> (u16, &'static str, Vec<u8>) {
    (
        status,
        "text/plain; charset=utf-8",
        body.into().into_bytes(),
    )
}

/// A waveform as a PNG, `sel` shaded.
fn wave_png(p: &Pcm, w: usize, h: usize, sel: Option<(f32, f32)>) -> Vec<u8> {
    let cols = snd::columns(p, w);
    let mut px = vec![[28u8, 28, 33, 255]; w * h];
    let secs = p.secs().max(1e-6);
    if let Some((a, b)) = sel {
        let (a, b) = (
            (a / secs * w as f32) as usize,
            (b / secs * w as f32) as usize,
        );
        for y in 0..h {
            for x in a.min(w)..b.min(w) {
                px[y * w + x] = [70, 62, 40, 255];
            }
        }
    }
    let mid = h / 2;
    for x in 0..w {
        px[mid * w + x] = [76, 76, 86, 255];
    }
    for (x, (lo, hi)) in cols.iter().enumerate() {
        let to_y = |v: f32| ((0.5 - v.clamp(-1.0, 1.0) / 2.0) * (h - 1) as f32).round() as usize;
        for y in to_y(*hi)..=to_y(*lo) {
            px[y * w + x] = [140, 158, 115, 255];
        }
    }
    png(w, h, &px)
}

/// Loudness over time and pitch as a PNG: dark is quiet, yellow loud, low pitches at the bottom.
fn spectrogram_png(p: &Pcm, w: usize, h: usize) -> Vec<u8> {
    let s = snd::spectrogram(p, w, h);
    let mut px = vec![[0u8, 0, 0, 255]; w * h];
    for (x, col) in s.iter().enumerate() {
        for (y, db) in col.iter().enumerate() {
            let t = ((db + 90.0) / 90.0).clamp(0.0, 1.0);
            let c = [
                (255.0 * (t * 1.6).min(1.0)) as u8,
                (255.0 * (t * t)) as u8,
                (255.0 * (0.5 * t * (1.0 - t) * 4.0).min(1.0) * 0.6) as u8,
                255,
            ];
            px[y * w + x] = c;
        }
    }
    png(w, h, &px)
}

fn png(w: usize, h: usize, px: &[[u8; 4]]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = ::png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_color(::png::ColorType::Rgba);
    enc.set_depth(::png::BitDepth::Eight);
    if let Ok(mut wr) = enc.write_header() {
        let _ = wr.write_image_data(&px.concat());
    }
    out
}

impl Editor {
    /// The sound pages' calls on the remote door, under `/sound/`: lists, state, the recipe, pictures and
    /// renders of the sound, playing, variations, recording and import. Edits are undo steps; nothing here saves
    /// a sound, though recording, keeping and importing keep takes as the buttons do.
    pub(super) fn sound_remote(
        &mut self,
        method: &str,
        parts: &[&str],
        path: &str,
        body: &[u8],
    ) -> (u16, &'static str, Vec<u8>) {
        let which = query(path, "which").unwrap_or_else(|| "result".into());
        let size = |k: &str, d: usize, max: usize| {
            query(path, k)
                .and_then(|v| v.parse().ok())
                .unwrap_or(d)
                .clamp(16, max)
        };
        match (method, parts) {
            ("GET", ["list"]) => reply(
                200,
                self.sound_listing(query(path, "q").as_deref().unwrap_or("")),
            ),
            ("GET", ["kinds"]) => reply(200, kinds_listing()),
            ("GET", ["state"]) => reply(200, self.sound_state()),
            ("POST", ["open", name]) => {
                let name = name.to_string();
                if page_of(&name).is_none() {
                    return reply(
                        404,
                        "open SOUNDS, SOUND_<NAME> or TAKE_<ID>, as the list names them",
                    );
                }
                if self.unsaved() {
                    return reply(
                        409,
                        "the open page has unsaved changes; the artist saves or drops them first",
                    );
                }
                self.switch_to(name.clone());
                if self.sprite.name == name && self.sound.is_some() {
                    reply(200, self.sound_state())
                } else {
                    reply(404, "no such sound or take")
                }
            }
            (_, _) if self.sound.is_none() => {
                reply(409, "no sound page is open; POST /sound/open/<name> first")
            }
            ("PUT", ["recipe"]) => {
                let Ok(text) = std::str::from_utf8(body) else {
                    return reply(400, "not text");
                };
                let parsed = match Recipe::parse(text) {
                    Ok(r) => r,
                    Err(e) => return reply(400, e),
                };
                let clock = self.clock;
                let Some(s) = self.sound.as_mut().filter(|s| s.recipe.is_some()) else {
                    return reply(409, "the open page has no recipe");
                };
                s.change(clock, |s| s.recipe = Some(parsed));
                self.render_sound(true);
                reply(200, self.sound_state())
            }
            ("POST", ["edit"]) => {
                let Ok(line) = std::str::from_utf8(body) else {
                    return reply(400, "not text");
                };
                let ops = match Recipe::parse(&format!("take x\n{line}")) {
                    Ok(r) => r.ops,
                    Err(e) => return reply(400, e.trim_start_matches("line 2: ").to_string()),
                };
                let clock = self.clock;
                let Some(s) = self.sound.as_mut().filter(|s| s.recipe.is_some()) else {
                    return reply(409, "the open page has no recipe");
                };
                s.change(clock, |s| {
                    if let Some(r) = &mut s.recipe {
                        r.ops.extend(ops);
                    }
                });
                self.render_sound(true);
                reply(200, self.sound_state())
            }
            ("POST", ["select"]) => {
                let num = |k: &str| query(path, k).and_then(|v| v.parse::<f32>().ok());
                let Some(s) = &mut self.sound else {
                    unreachable!()
                };
                s.sel = match (num("from"), num("to")) {
                    (Some(a), Some(b)) if b > a => Some((a.max(0.0), b)),
                    _ => None,
                };
                reply(200, self.sound_state())
            }
            ("GET", ["wave.png"]) | ("GET", ["spectrogram.png"]) | ("GET", ["sound.wav"]) => {
                self.render_sound(true);
                let Some(s) = &self.sound else { unreachable!() };
                let pcm = match which.as_str() {
                    "take" => s.source(),
                    _ => s.rendered().cloned(),
                };
                let Some(pcm) = pcm else {
                    return reply(404, format!("there's no {which} to show"));
                };
                match parts[0] {
                    "wave.png" => {
                        let sel = if which == "take" { s.sel } else { None };
                        (
                            200,
                            "image/png",
                            wave_png(&pcm, size("w", 800, 2000), size("h", 200, 1000), sel),
                        )
                    }
                    "spectrogram.png" => (
                        200,
                        "image/png",
                        spectrogram_png(&pcm, size("w", 600, 1200), size("h", 256, 512)),
                    ),
                    _ => (200, "audio/wav", snd::wav(&pcm)),
                }
            }
            ("POST", ["play"]) => {
                self.render_sound(true);
                let a = match which.as_str() {
                    "take" => Action::SoundPlayTake,
                    "audition" => Action::SoundAudition,
                    "compare" => Action::SoundCompare,
                    _ => Action::SoundPlay,
                };
                let a = match (&self.sound.as_ref().map(|s| s.page.clone()), a) {
                    (Some(Page::Take(_) | Page::Recorder), Action::SoundPlayTake) => {
                        Action::SoundPlay
                    }
                    (_, a) => a,
                };
                self.act(a, false);
                reply(200, self.sound_state())
            }
            ("POST", ["stop"]) => {
                self.stop_sound();
                reply(200, "stopped")
            }
            ("POST", ["variants"]) => {
                let n = query(path, "n")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(4)
                    .clamp(1, 12);
                let spread = query(path, "spread")
                    .and_then(|v| v.parse::<f32>().ok())
                    .unwrap_or(2.0)
                    .clamp(0.0, 12.0);
                self.sound_variants(n, spread)
            }
            ("POST", ["record"]) | ("POST", ["record", "stop"]) => {
                let stop = parts.len() == 2;
                let Some(s) = &self.sound else { unreachable!() };
                if !matches!(s.page, Page::Recorder) {
                    return reply(409, "open SOUNDS, the recorder, first");
                }
                if s.recording != stop {
                    return reply(
                        409,
                        if stop {
                            "it isn't recording"
                        } else {
                            "it's recording already"
                        },
                    );
                }
                self.act(Action::SoundRecord, false);
                reply(200, self.sound_state())
            }
            ("POST", ["keep"]) => {
                let Some(s) = &mut self.sound else {
                    unreachable!()
                };
                if let Some(base) = query(path, "base").map(|b| b.to_ascii_lowercase()) {
                    if !snd::valid_id(&base) {
                        return reply(400, "a take's name is lowercase letters, digits, - and _");
                    }
                    s.base = base;
                }
                if let Some(tags) = query(path, "tags") {
                    s.tags = TakeMeta::words(&tags).join(" ");
                }
                let before = self.store.take_ids();
                self.act(Action::SoundKeep(path_has(path, "whole")), false);
                let kept: Vec<String> = self
                    .store
                    .take_ids()
                    .into_iter()
                    .filter(|t| !before.contains(t))
                    .collect();
                reply(
                    if kept.is_empty() { 409 } else { 200 },
                    format!(
                        "kept {}\nstatus {}\n",
                        kept.join(" "),
                        self.status.as_ref().map_or("", |s| s.0.as_str())
                    ),
                )
            }
            ("POST", ["import"]) => {
                let Some(file) = query(path, "path") else {
                    return reply(400, "name the file with ?path=");
                };
                match std::fs::read(&file) {
                    Ok(bytes) => {
                        self.import_sound(&file, &bytes);
                        reply(200, self.sound_state())
                    }
                    Err(e) => reply(404, format!("{file}: {e}")),
                }
            }
            _ => reply(404, "no such sound call"),
        }
    }

    fn sound_listing(&self, q: &str) -> String {
        let recipes = self.store.recipe_names();
        let mut out = String::new();
        for (name, _) in self.sound_names() {
            if let Some(id) = name.strip_prefix(sprite::SOUND_PREFIX) {
                let id = id.to_ascii_lowercase();
                if q.split_whitespace().all(|w| id.contains(&w.to_lowercase())) {
                    let kind = if recipes.contains(&id) {
                        "recipe"
                    } else {
                        "file"
                    };
                    out += &format!("sound {id} {kind} {name}\n");
                }
            } else if let Some(id) = name.strip_prefix(sprite::TAKE_PREFIX) {
                let id = id.to_ascii_lowercase();
                let meta = TakeMeta::parse(&self.store.take_meta(&id).unwrap_or_default());
                if meta.matches(&id, q) {
                    out += &format!(
                        "take {id} {name} tags: {} | credit: {} | license: {} | note: {}\n",
                        meta.tags.join(" "),
                        meta.credit,
                        meta.license,
                        meta.note
                    );
                }
            }
        }
        out
    }

    fn sound_state(&self) -> String {
        let Some(s) = &self.sound else {
            return "page none\n".into();
        };
        let mut out = format!(
            "page {}\nname {}\nunsaved {}\nrecording {}\n",
            match &s.page {
                Page::Recorder => "recorder".to_string(),
                Page::Take(id) => format!("take {id}"),
                Page::Sound(n) => format!("sound {n}"),
            },
            self.sprite.name,
            s.dirty,
            s.recording
        );
        let describe = |p: &Pcm| {
            format!(
                "{:.3}s peak {:.1}dB rms {:.1}dB pitch {:.0}Hz rate {} channels {}",
                p.secs(),
                snd::peak_db(p),
                snd::rms_db(p),
                snd::dominant_hz(p),
                p.rate,
                p.chans.len()
            )
        };
        if let Some(src) = s.source() {
            out += &format!("take {}\n", describe(&src));
        }
        if !s.regions.is_empty() {
            let rate = s.source().map_or(1, |p| p.rate) as f32;
            let spans: Vec<String> = s
                .regions
                .iter()
                .map(|(a, b)| format!("{:.2}-{:.2}", *a as f32 / rate, *b as f32 / rate))
                .collect();
            out += &format!(
                "found {} quiet {}dB gap {}s: {}\n",
                s.regions.len(),
                s.threshold,
                s.gap,
                spans.join(" ")
            );
        }
        if let Some((a, b)) = s.sel {
            out += &format!("span {a:.3}-{b:.3}\n");
        }
        match &s.out {
            Some(Ok(p)) => out += &format!("result {}\n", describe(p)),
            Some(Err(e)) => out += &format!("result error: {e}\n"),
            None => {}
        }
        if let Page::Take(_) = s.page {
            out += &s.meta.to_text();
        }
        if let Some(r) = &s.recipe {
            out += "recipe:\n";
            out += &r.to_text();
        }
        if let Some((text, _)) = &self.status {
            out += &format!("status {text}\n");
        }
        out
    }

    /// Plays `n` versions of the open sound spread `spread` semitones either side, one after another, and
    /// describes each; none is kept.
    fn sound_variants(&mut self, n: usize, spread: f32) -> (u16, &'static str, Vec<u8>) {
        self.render_sound(true);
        let Some(s) = &self.sound else { unreachable!() };
        let Some(r) = s.recipe.clone() else {
            return reply(409, "the open page has no recipe");
        };
        let takes = s.takes.clone();
        let mut lines = String::new();
        let mut all: Vec<Pcm> = Vec::new();
        for i in 0..n {
            let shift = if n == 1 {
                0.0
            } else {
                -spread + 2.0 * spread * i as f32 / (n - 1) as f32
            };
            let mut v = r.clone();
            let mut op = Op::new("pitch").expect("pitch is an edit");
            op.set(0, (shift * 10.0).round() / 10.0);
            v.ops.push(op.clone());
            match v.render(&|id| takes.get(id).cloned()) {
                Ok(p) => {
                    lines += &format!(
                        "{} {:.3}s peak {:.1}dB pitch {:.0}Hz\n",
                        op.line(),
                        p.secs(),
                        snd::peak_db(&p),
                        snd::dominant_hz(&p)
                    );
                    all.push(p);
                }
                Err(e) => lines += &format!("{}: {e}\n", op.line()),
            }
        }
        if let Some(first) = all.first() {
            let rate = first.rate;
            let gap = vec![0.0; rate as usize * 4 / 10];
            let mut joined: Vec<f32> = Vec::new();
            for p in &all {
                joined.extend(p.resampled(rate).mixed());
                joined.extend(&gap);
            }
            self.play_sound(Pcm::mono(rate, joined), Wave::Out, f32::NAN);
        }
        reply(
            200,
            format!("played in turn; add the pitch line you like with POST /sound/edit\n{lines}"),
        )
    }
}

fn path_has(path: &str, flag: &str) -> bool {
    path.split_once('?').is_some_and(|(_, q)| {
        q.split('&')
            .any(|p| p == flag || p.starts_with(&format!("{flag}=")))
    })
}

fn kinds_listing() -> String {
    let mut out = String::new();
    for k in KINDS {
        let params: Vec<String> = k
            .params
            .iter()
            .map(|p| {
                format!(
                    "{} {}..{}{} step {} default {}",
                    p.name, p.min, p.max, p.unit, p.step, p.default
                )
            })
            .collect();
        out += &format!(
            "{}{}  {}: {}\n",
            k.key,
            if k.takes { " TAKE" } else { "" },
            k.about,
            if params.is_empty() {
                "no numbers".into()
            } else {
                params.join(", ")
            }
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::store::FsStore;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lh-sounds-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sprites")).unwrap();
        d
    }

    fn editor(d: &std::path::Path, open: &str) -> Editor {
        Editor::new(
            Box::new(FsStore {
                dir: d.join("sprites"),
                catalog: d.join("art.txt"),
                cards: d.join("enemies"),
            }),
            open,
        )
    }

    /// `n` buzzy bursts of 0.3 s with 0.6 s of quiet before each.
    fn bursts(rate: u32, n: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for _ in 0..n {
            out.extend(std::iter::repeat_n(0.0, rate as usize * 6 / 10));
            out.extend((0..rate as usize * 3 / 10).map(|i| {
                let t = i as f32 / rate as f32;
                0.4 * (std::f32::consts::TAU * 150.0 * t).sin()
            }));
        }
        out.extend(std::iter::repeat_n(0.0, rate as usize / 2));
        out
    }

    fn page(e: &Editor) -> Page {
        e.sound.as_ref().expect("a sound page is open").page.clone()
    }

    fn recipe(e: &Editor) -> Recipe {
        e.sound.as_ref().unwrap().recipe.clone().expect("a recipe")
    }

    #[test]
    fn a_recording_splits_into_tagged_takes_at_its_quiet() {
        let d = dir("record");
        let mut e = editor(&d, sprite::RECORDER);
        assert_eq!(page(&e), Page::Recorder);
        assert!(!e.wants_mic());
        e.act(Action::SoundRecord, false);
        assert!(e.wants_mic());
        for chunk in bursts(48_000, 3).chunks(4800) {
            e.feed_mic(chunk, 48_000);
        }
        e.act(Action::SoundRecord, false);
        assert!(!e.wants_mic());
        assert_eq!(e.sound.as_ref().unwrap().regions.len(), 3);
        e.commit_sound_line(Line::TakeBase, "Moan");
        e.commit_sound_line(Line::Tags, "zombie, low");
        e.act(Action::SoundKeep(false), false);
        assert_eq!(e.store.take_ids(), vec!["moan-001", "moan-002", "moan-003"]);
        let meta = TakeMeta::parse(&e.store.take_meta("moan-002").unwrap());
        assert_eq!(meta.tags, vec!["zombie", "low"]);
        let take = snd::decode(&e.store.read_take("moan-001").unwrap()).unwrap();
        assert!((take.secs() - 0.36).abs() < 0.03, "{}", take.secs());
        assert!(e.names.iter().any(|(n, _)| n == "TAKE_MOAN-003"));
        assert!(
            e.sound.as_ref().unwrap().rec.is_empty(),
            "the recording is spent"
        );
    }

    #[test]
    fn undo_back_to_the_save_clears_the_mark_on_a_sound_and_a_take() {
        let d = dir("undo-saved");
        let mut e = editor(&d, sprite::RECORDER);
        e.import_sound("moan.wav", &snd::wav(&Pcm::mono(44_100, bursts(44_100, 1))));
        super::super::tests::undo_follows_the_save(&mut e, |e, n| {
            e.commit_sound_line(Line::Tags, &format!("tag{n}"));
        });
        e.act(Action::SoundMake, false);
        e.commit_sound_line(Line::SoundName, "groan");
        assert!(e.unsaved());
        let pitch = KINDS.iter().position(|k| k.key == "pitch").unwrap();
        e.act(Action::SoundAdd(pitch), false);
        e.key(Key::Undo);
        assert!(e.unsaved(), "a new sound has no save to go back to");
        e.act(Action::SoundAdd(pitch), false);
        e.key(Key::Save);
        e.open("SOUND_GROAN");
        super::super::tests::undo_follows_the_save(&mut e, |e, n| {
            let text = format!("pitch {}", n as f32 / 10.0 - 6.0);
            let last = recipe(e).ops.len() - 1;
            e.act(Action::SoundEditOp(last), false);
            e.set_text(&text);
            e.key(Key::Enter);
        });
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_sound_made_from_a_take_edits_undoes_and_saves_as_ogg() {
        let d = dir("make");
        let mut e = editor(&d, sprite::RECORDER);
        let mut wav = bursts(44_100, 1);
        wav.iter_mut().for_each(|s| *s *= 0.5);
        e.import_sound("Garage Moan.wav", &snd::wav(&Pcm::mono(44_100, wav)));
        assert_eq!(page(&e), Page::Take("garage-moan-001".into()));
        e.act(Action::SoundMake, false);
        e.commit_sound_line(Line::SoundName, "groan-9");
        assert_eq!(page(&e), Page::Sound("groan-9".into()));
        let r = recipe(&e);
        assert_eq!(r.take, "garage-moan-001");
        let keys: Vec<&str> = r.ops.iter().map(|o| o.key).collect();
        assert_eq!(keys, vec!["trim", "dc", "normalize", "fade_out"]);
        assert!(e.unsaved());
        let pitch = KINDS.iter().position(|k| k.key == "pitch").unwrap();
        e.act(Action::SoundAdd(pitch), false);
        e.act(Action::SoundStep(4, 0, -1), false);
        e.act(Action::SoundStep(4, 0, -1), false);
        assert_eq!(recipe(&e).ops[4].args, vec![-2.0]);
        e.key(Key::Undo);
        assert_eq!(recipe(&e).ops[4].args, vec![-1.0]);
        e.key(Key::Redo);
        assert_eq!(recipe(&e).ops[4].args, vec![-2.0]);
        e.act(Action::SoundMove(4, -1), false);
        assert_eq!(recipe(&e).ops[3].key, "pitch");
        e.act(Action::SoundEditOp(3), false);
        e.set_text("pitch -5");
        e.key(Key::Enter);
        assert_eq!(recipe(&e).ops[3].args, vec![-5.0]);
        e.render_sound(true);
        let out = e.sound.as_ref().unwrap().rendered().cloned().unwrap();
        assert!((snd::peak_db(&out) + 1.0).abs() < 0.2);
        e.key(Key::Save);
        assert!(!e.unsaved(), "{:?}", e.status);
        let ogg = std::fs::read(d.join("sounds/groan-9.ogg")).unwrap();
        let back = snd::decode(&ogg).unwrap();
        assert!((back.secs() - out.secs()).abs() < 0.01);
        let text = std::fs::read_to_string(d.join("sounds-src/groan-9.txt")).unwrap();
        assert_eq!(Recipe::parse(&text).unwrap(), recipe(&e));
        assert!(
            e.names
                .iter()
                .any(|(n, saved)| n == "SOUND_GROAN-9" && *saved)
        );
        e.act(Action::SoundVariant, false);
        assert_eq!(
            page(&e),
            Page::Sound("groan-2".into()),
            "the first free variation"
        );
        assert_eq!(recipe(&e).ops.len(), 5);
    }

    /// A mod editor's store: `caw` is the game's own sound until the player keeps one of that name.
    struct Modding(FsStore);

    impl Store for Modding {
        fn names(&self) -> Vec<(String, bool)> {
            self.0.names()
        }
        fn read(&self, name: &str, file: &str) -> Option<Vec<u8>> {
            self.0.read(name, file)
        }
        fn save(&self, sprite: &Sprite) -> Result<(), String> {
            self.0.save(sprite)
        }
        fn stand(&self, name: &str) -> Option<String> {
            self.0.stand(name)
        }
        fn save_stand(&self, name: &str, how: &str) -> Result<(), String> {
            self.0.save_stand(name, how)
        }
        fn history(&self, name: &str) -> Option<(Vec<crate::history::Commit>, bool)> {
            self.0.history(name)
        }
        fn version(&self, id: &str, name: &str, file: &str) -> Option<Vec<u8>> {
            self.0.version(id, name, file)
        }
        fn sound_files(&self) -> Vec<String> {
            self.0.sound_files()
        }
        fn read_sound(&self, file: &str) -> Option<Vec<u8>> {
            self.0.read_sound(file)
        }
        fn plays_only(&self, name: &str) -> bool {
            name == "caw" && self.0.recipe(name).is_none()
        }
        fn save_sound(&self, name: &str, recipe: &str, pcm: &Pcm) -> Result<String, String> {
            self.0.save_sound(name, recipe, pcm)
        }
        fn recipe_names(&self) -> Vec<String> {
            self.0.recipe_names()
        }
        fn recipe(&self, name: &str) -> Option<String> {
            self.0.recipe(name)
        }
        fn take_ids(&self) -> Vec<String> {
            self.0.take_ids()
        }
        fn read_take(&self, id: &str) -> Option<Vec<u8>> {
            self.0.read_take(id)
        }
        fn take_meta(&self, id: &str) -> Option<String> {
            self.0.take_meta(id)
        }
        fn save_take(&self, id: &str, flac: Option<&[u8]>, meta: &str) -> Result<(), String> {
            self.0.save_take(id, flac, meta)
        }
    }

    #[test]
    fn a_mod_plays_the_games_own_sound_and_replaces_it_but_never_edits_it() {
        let d = dir("own");
        std::fs::create_dir_all(d.join("sounds")).unwrap();
        let wav = snd::wav(&Pcm::mono(44_100, bursts(44_100, 1)));
        std::fs::write(d.join("sounds/caw.wav"), &wav).unwrap();
        let store = Modding(FsStore {
            dir: d.join("sprites"),
            catalog: d.join("art.txt"),
            cards: d.join("enemies"),
        });
        let mut e = Editor::new(Box::new(store), "SOUND_CAW");
        let offers = |e: &Editor| e.buttons().iter().any(|b| b.action == Action::SoundAsTake);
        assert!(!offers(&e));
        e.act(Action::SoundPlay, false);
        assert!(matches!(e.take_playback(), Some(Playback::Play(_))));
        e.act(Action::SoundAsTake, false);
        e.key(Key::Save);
        assert!(e.store.take_ids().is_empty() && e.store.recipe("caw").is_none());
        assert_eq!(e.status.as_ref().unwrap().0, OWN_SOUND);

        e.import_sound("mine.wav", &wav);
        e.act(Action::SoundMake, false);
        e.commit_sound_line(Line::SoundName, "caw");
        assert_eq!(recipe(&e).take, "mine-001");
        e.key(Key::Save);
        assert!(!e.unsaved(), "{:?}", e.status);
        assert!(e.store.recipe("caw").is_some(), "the player's own is kept");

        std::fs::write(d.join("sounds/hoot.wav"), &wav).unwrap();
        e.switch_to("SOUND_HOOT".into());
        assert!(offers(&e), "a sound of the player's own can be edited");
    }

    #[test]
    fn a_shipped_sound_without_a_recipe_plays_then_starts_one_from_itself() {
        let d = dir("shipped");
        std::fs::create_dir_all(d.join("sounds")).unwrap();
        let tone: Vec<f32> = (0..22_050).map(|i| 0.3 * (i as f32 * 0.05).sin()).collect();
        std::fs::write(d.join("sounds/caw.wav"), snd::wav(&Pcm::mono(44_100, tone))).unwrap();
        let mut e = editor(&d, "SOUND_CAW");
        assert_eq!(page(&e), Page::Sound("caw".into()));
        assert!(e.sound.as_ref().unwrap().recipe.is_none());
        e.act(Action::SoundPlay, false);
        assert!(matches!(e.take_playback(), Some(Playback::Play(p)) if p.len() == 22_050));
        assert_eq!(e.take_playback(), None, "handed over once");
        e.act(Action::SoundAudition, false);
        assert!(matches!(e.take_playback(), Some(Playback::Play(p)) if p.chans.len() == 2));
        e.act(Action::SoundAsTake, false);
        assert_eq!(recipe(&e).take, "caw-001");
        e.key(Key::Save);
        assert!(d.join("sounds/caw.ogg").exists() && !d.join("sounds/caw.wav").exists());
        e.act(Action::SoundStop, false);
        assert_eq!(e.take_playback(), Some(Playback::Stop));
    }

    #[test]
    fn music_saves_past_the_longest_an_effect_plays() {
        let d = dir("long");
        std::fs::create_dir_all(d.join("sounds")).unwrap();
        let wav = snd::wav(&Pcm::mono(8000, vec![0.1; 8000 * 31]));
        for (name, saves) in [("music", true), ("shot", false)] {
            std::fs::write(d.join(format!("sounds/{name}.wav")), &wav).unwrap();
            let mut e = editor(&d, &format!("SOUND_{}", name.to_ascii_uppercase()));
            assert!(e.style_switches().is_empty(), "a sound has no depth");
            e.act(Action::SoundAsTake, false);
            e.key(Key::Save);
            assert_eq!(!e.unsaved(), saves, "{name}: {:?}", e.said());
        }
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_takes_words_save_and_a_span_becomes_its_own_take() {
        let d = dir("take");
        let mut e = editor(&d, sprite::RECORDER);
        e.import_sound("long.wav", &snd::wav(&Pcm::mono(8000, bursts(8000, 2))));
        e.act(Action::SoundLine(1), false);
        e.set_text("Kyle");
        e.key(Key::Enter);
        e.act(Action::SoundLine(2), false);
        e.set_text("own recording");
        e.key(Key::Enter);
        assert!(e.unsaved());
        e.key(Key::Save);
        let meta = TakeMeta::parse(&e.store.take_meta("long-001").unwrap());
        assert_eq!(
            (meta.credit.as_str(), meta.license.as_str()),
            ("Kyle", "own recording")
        );
        e.sound.as_mut().unwrap().sel = Some((0.6, 0.9));
        e.act(Action::SoundKeepSel, false);
        let cut = snd::decode(&e.store.read_take("long-002").unwrap()).unwrap();
        assert!((cut.secs() - 0.3).abs() < 0.01);
        e.act(Action::SoundKeep(false), false);
        assert_eq!(
            e.store.take_ids().len(),
            4,
            "split into its two sounds: {:?} {:?}",
            e.status,
            e.sound.as_ref().map(|s| s.regions.clone())
        );
        e.act(Action::Delete, false);
        assert!(
            e.store.take_ids().contains(&"long-001".to_string()),
            "one press only arms it"
        );
        e.act(Action::Delete, false);
        assert!(!e.store.take_ids().contains(&"long-001".to_string()));
        assert!(e.sound.is_none());
    }

    #[test]
    fn a_layer_needs_another_take_and_a_bad_name_is_refused() {
        let d = dir("layer");
        let mut e = editor(&d, sprite::RECORDER);
        e.import_sound("a.wav", &snd::wav(&Pcm::mono(8000, bursts(8000, 1))));
        e.act(Action::SoundMake, false);
        e.commit_sound_line(Line::SoundName, "Bad Name!");
        assert!(matches!(page(&e), Page::Take(_)));
        e.commit_sound_line(Line::SoundName, "thud-7");
        let layer = KINDS.iter().position(|k| k.key == "layer").unwrap();
        let n = recipe(&e).ops.len();
        e.act(Action::SoundAdd(layer), false);
        assert_eq!(recipe(&e).ops.len(), n, "no other take to layer");
        e.import_sound("b.wav", &snd::wav(&Pcm::mono(8000, bursts(8000, 1))));
        e.open("SOUND_THUD-7");
        assert!(
            e.sound.as_ref().unwrap().recipe.is_none(),
            "unsaved, so it isn't kept"
        );
    }

    #[test]
    fn an_agent_lists_opens_edits_and_hears_a_sound_through_the_door() {
        let d = dir("door");
        let mut e = editor(&d, sprite::RECORDER);
        let body =
            |r: super::super::remote::Reply| (r.0, String::from_utf8_lossy(&r.2).into_owned());
        let wav = d.join("growl.wav");
        std::fs::write(&wav, snd::wav(&Pcm::mono(8000, bursts(8000, 2)))).unwrap();
        let (status, state) = body(e.remote(
            "POST",
            &format!("/sound/import?path={}", wav.display()),
            b"",
        ));
        assert_eq!(status, 200, "{state}");
        assert!(state.contains("page take growl-001"), "{state}");
        assert!(state.contains("found 2"), "{state}");
        let (_, kept) = body(e.remote("POST", "/sound/keep?tags=zombie+growl", b""));
        assert!(kept.starts_with("kept growl-002 growl-003"), "{kept}");
        e.key(Key::Char('/'));
        e.set_text("zombie");
        let found: Vec<String> = e
            .listed()
            .iter()
            .map(|(n, _)| n.clone())
            .filter(|n| n.starts_with(sprite::TAKE_PREFIX))
            .collect();
        assert_eq!(
            found,
            vec!["TAKE_GROWL-002", "TAKE_GROWL-003"],
            "the list's search finds takes by tag"
        );
        e.key(Key::Escape);
        let (_, list) = body(e.remote("GET", "/sound/list?q=zombie", b""));
        assert_eq!(
            list.lines().count(),
            2,
            "only the new takes carry the tags: {list}"
        );
        e.act(Action::SoundMake, false);
        e.commit_sound_line(Line::SoundName, "growl");
        e.key(Key::Save);
        assert_eq!(
            body(e.remote(
                "PUT",
                "/sound/recipe",
                b"take growl-001
wobble 1"
            ))
            .0,
            400
        );
        let (status, state) = body(e.remote(
            "PUT",
            "/sound/recipe",
            b"take growl-002
normalize -3
",
        ));
        assert_eq!(status, 200);
        assert!(
            state.contains("unsaved true") && state.contains("peak -3.0dB"),
            "{state}"
        );
        let (_, state) = body(e.remote("POST", "/sound/edit", b"speed 12"));
        assert!(state.contains("speed 12"), "{state}");
        e.key(Key::Undo);
        assert!(
            !body(e.remote("GET", "/sound/state", b""))
                .1
                .contains("speed 12"),
            "a door edit is one undo step"
        );
        let png = e.remote("GET", "/sound/wave.png?which=take&w=300&h=80", b"");
        assert_eq!((png.0, png.1), (200, "image/png"));
        let spec = e.remote("GET", "/sound/spectrogram.png", b"");
        assert_eq!((spec.0, spec.1), (200, "image/png"));
        let (_, v) = body(e.remote("POST", "/sound/variants?n=3&spread=2", b""));
        assert!(v.contains("pitch -2") && v.contains("pitch 2"), "{v}");
        assert!(matches!(e.take_playback(), Some(Playback::Play(_))));
        assert_eq!(
            body(e.remote("POST", "/sound/open/SOUND_GROWL", b"")).0,
            409,
            "unsaved work is the artist's"
        );
        assert!(
            !d.join("sounds-src/growl.txt").exists()
                || std::fs::read_to_string(d.join("sounds-src/growl.txt"))
                    .unwrap()
                    .contains("growl-001"),
            "nothing the door did saved"
        );
        assert_eq!(
            body(e.remote("POST", "/sound/record", b"")).0,
            409,
            "only the recorder records"
        );
    }

    #[test]
    fn a_click_on_a_waveform_plays_from_there_and_a_drag_picks_a_span() {
        let d = dir("seek");
        let mut e = editor(&d, sprite::RECORDER);
        e.import_sound("long.wav", &snd::wav(&Pcm::mono(8000, vec![0.25; 80_000])));
        let at = |frac: f32| [BIG_WAVE.x + BIG_WAVE.w * frac, BIG_WAVE.y + 10.0];
        e.mouse_down(at(0.75), false, false);
        e.drag([at(0.75)[0] + 2.0, at(0.75)[1]]);
        e.mouse_up();
        match e.take_playback() {
            Some(Playback::Play(p)) => assert!((p.secs() - 2.5).abs() < 0.05, "{}", p.secs()),
            other => panic!("{other:?}"),
        }
        assert_eq!(e.sound.as_ref().unwrap().sel, None);
        e.mouse_down(at(0.2), false, false);
        e.drag(at(0.5));
        e.mouse_up();
        assert_eq!(e.take_playback(), None, "a drag only picks");
        let (a, b) = e.sound.as_ref().unwrap().sel.unwrap();
        assert!((a - 2.0).abs() < 0.05 && (b - 5.0).abs() < 0.05);
        e.act(Action::SoundMake, false);
        e.commit_sound_line(Line::SoundName, "long");
        e.render_sound(true);
        let out = e.sound.as_ref().unwrap().rendered().unwrap().secs();
        e.mouse_down(
            [OUT_WAVE.x + OUT_WAVE.w / 2.0, OUT_WAVE.y + 10.0],
            false,
            false,
        );
        e.mouse_up();
        match e.take_playback() {
            Some(Playback::Play(p)) => assert!((p.secs() - out / 2.0).abs() < 0.05),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_recorder_drops_a_span_discards_on_a_second_press_and_undoes_both() {
        let d = dir("drop");
        let mut e = editor(&d, sprite::RECORDER);
        e.act(Action::SoundRecord, false);
        e.feed_mic(&bursts(8000, 4), 8000);
        e.act(Action::SoundRecord, false);
        let regions = |e: &Editor| e.sound.as_ref().unwrap().regions.len();
        assert_eq!(regions(&e), 4);
        let band = e.sound.as_ref().unwrap().regions[1];
        let mid = (band.0 + band.1) as f32 / 2.0 / 8000.0;
        let x = BIG_WAVE.x + BIG_WAVE.w * mid / e.sound.as_ref().unwrap().source_secs();
        e.mouse_down([x, BIG_WAVE.y + 5.0], false, false);
        e.mouse_up();
        match e.take_playback() {
            Some(Playback::Play(p)) => {
                let at = (mid * 8000.0).round() as usize;
                let rest = (band.1 - at) as i64;
                assert!(
                    (p.len() as i64 - rest).abs() < 20,
                    "a click plays to the end of its sound"
                );
            }
            other => panic!("{other:?}"),
        }
        e.sound.as_mut().unwrap().sel = Some((0.8, 2.0));
        e.act(Action::SoundDropSel, false);
        assert_eq!(regions(&e), 2, "the two sounds in the span are left out");
        e.act(Action::SoundGap(1), false);
        assert_eq!(regions(&e), 2, "and stay out when the split changes");
        e.key(Key::Undo);
        assert_eq!(regions(&e), 4);
        e.act(Action::SoundDiscard, false);
        assert_eq!(regions(&e), 4, "one press only arms it");
        e.act(Action::SoundDiscard, false);
        assert!(e.sound.as_ref().unwrap().rec.is_empty());
        e.key(Key::Undo);
        assert_eq!(regions(&e), 4, "Cmd+Z brings the recording back");
        e.act(Action::SoundRecord, false);
        e.act(Action::SoundRecord, false);
        e.key(Key::Undo);
        assert_eq!(regions(&e), 4, "and one recorded over");
        e.sound.as_mut().unwrap().sel = Some((0.5, 1.0));
        e.act(Action::SoundKeepSel, false);
        assert_eq!(e.store.take_ids(), vec!["take-001"]);
    }

    #[test]
    fn a_microphone_of_small_chunks_keeps_every_peak() {
        let d = dir("chunks");
        let mut e = editor(&d, sprite::RECORDER);
        e.act(Action::SoundRecord, false);
        for (i, chunk) in [0.1f32; 1000].chunks(100).enumerate() {
            let mut chunk = chunk.to_vec();
            chunk[0] = if i == 3 { 0.9 } else { 0.1 };
            e.feed_mic(&chunk, 48_000);
        }
        let s = e.sound.as_ref().unwrap();
        assert_eq!(s.rec_peaks.len(), 4);
        assert_eq!(s.rec_peaks[1], (0.1, 0.9));
    }

    #[test]
    fn a_recording_waits_while_another_page_is_open() {
        let d = dir("leave");
        let mut e = editor(&d, sprite::RECORDER);
        let wav = snd::wav(&Pcm::mono(48_000, bursts(48_000, 1)));
        e.act(Action::SoundRecord, false);
        e.feed_mic(&bursts(48_000, 2), 48_000);
        e.import_sound("a.wav", &wav);
        assert_eq!(
            page(&e),
            Page::Recorder,
            "an import doesn't end a recording"
        );
        e.switch_to("TAKE_A-001".into());
        assert!(!e.wants_mic());
        assert_eq!(page(&e), Page::Take("a-001".into()));
        e.switch_to(sprite::RECORDER.into());
        let s = e.sound.as_ref().unwrap();
        assert_eq!(s.regions.len(), 2);
        assert!(!s.rec.is_empty() && !s.rec_peaks.is_empty());
    }

    #[test]
    fn an_import_leaves_unsaved_work_open() {
        let d = dir("import");
        let mut e = editor(&d, sprite::RECORDER);
        let wav = snd::wav(&Pcm::mono(48_000, bursts(48_000, 1)));
        e.import_sound("a.wav", &wav);
        e.commit_sound_line(Line::SoundName, "groan-9");
        assert!(e.unsaved());
        e.import_sound("b.wav", &wav);
        assert_eq!(page(&e), Page::Sound("groan-9".into()));
        assert_eq!(e.store.take_ids(), vec!["a-001", "b-001"]);
        let swapped = Recipe::parse("take b-001").unwrap();
        e.sound
            .as_mut()
            .unwrap()
            .change(0.0, |s| s.recipe = Some(swapped));
        e.render_sound(true);
        assert_eq!(e.sound.as_ref().unwrap().take_id, "b-001");
        e.key(Key::Save);
        assert_eq!(e.made_from("b-001"), vec!["groan-9"]);
        assert!(e.made_from("a-001").is_empty());
    }

    #[test]
    fn a_long_recording_draws_from_its_kept_peaks() {
        let d = dir("long");
        let mut e = editor(&d, sprite::RECORDER);
        e.act(Action::SoundRecord, false);
        let chunk: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.01).sin() * 0.5).collect();
        for _ in 0..1800 {
            e.feed_mic(&chunk, 48_000);
        }
        let s = e.sound.as_ref().unwrap();
        assert_eq!(s.rec_peaks.len(), s.rec.len().div_ceil(PEAK_BLOCK));
        let cols = s.rec_columns(560);
        let whole = snd::columns(&s.recording(), 560);
        assert!(
            cols.iter()
                .zip(&whole)
                .all(|(a, b)| (a.0 - b.0).abs() < 0.02 && (a.1 - b.1).abs() < 0.02)
        );
        let mut c = Canvas::default();
        e.draw(&mut c);
    }

    #[test]
    fn every_sound_pages_buttons_fit_and_none_overlap() {
        let d = dir("fit");
        let mut e = editor(&d, sprite::RECORDER);
        e.act(Action::SoundRecord, false);
        e.feed_mic(&bursts(8000, 2), 8000);
        e.act(Action::SoundRecord, false);
        let check = |e: &Editor| {
            let b = e.buttons();
            for (i, x) in b.iter().enumerate() {
                let r = x.rect;
                assert!(
                    r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1024.0 && r.y + r.h <= 768.0,
                    "{} off the pane",
                    x.label
                );
                for y in &b[i + 1..] {
                    let s = y.rect;
                    let apart = r.x + r.w <= s.x
                        || s.x + s.w <= r.x
                        || r.y + r.h <= s.y
                        || s.y + s.h <= r.y;
                    assert!(apart, "{} overlaps {}", x.label, y.label);
                }
            }
        };
        check(&e);
        e.import_sound("a.wav", &snd::wav(&Pcm::mono(8000, bursts(8000, 1))));
        check(&e);
        e.act(Action::SoundMake, false);
        e.commit_sound_line(Line::SoundName, "x");
        for i in 0..KINDS.len() {
            e.act(Action::SoundAdd(i), false);
        }
        check(&e);
        let mut c = Canvas::default();
        e.draw(&mut c);
    }
}
