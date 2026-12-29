//! The page that plain PNGs wait on to become props: each cut as it will be, with its name, frames and detail to correct
//! before any of it is kept.

use std::collections::{HashMap, HashSet};

use super::pace::STILL_FPS;
use super::*;
use crate::store::props;
use last_harvest_game::{PLAYER_ID_MAX, PROP_MAX_FRAMES};

/// The most pictures the page holds, and the most pixels one may have.
const MOST: usize = 500;
const MOST_PIXELS: usize = 1 << 24;
/// A map tile's side in game pixels.
const TILE: f32 = 16.0;
/// Pixels across the thumbnails keep, for a few frames and for many.
const THUMB_SIDES: [usize; 2] = [200, 120];
/// The most pixels of the picked picture the previews take whole.
const SHOWN_PIXELS: usize = 1 << 20;

const ACROSS: usize = 2;
const DOWN: usize = 5;
const CARD_W: f32 = 500.0;
const CARD_H: f32 = 118.0;
const GAP: f32 = 6.0;
const GRID: Rect = Rect {
    x: 8.0,
    y: 112.0,
    w: ACROSS as f32 * (CARD_W + GAP),
    h: DOWN as f32 * (CARD_H + GAP),
};
/// How long after the page closes, in seconds, a press on the row its buttons were in is one too many.
pub(super) const EXTRA_TAP: f32 = 0.6;
/// Where a card's words and buttons start, beside its picture.
const SIDE: f32 = 116.0;
const WORDS_W: f32 = CARD_W - SIDE - 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PictureAct {
    /// Shows it in the previews.
    Pick(usize),
    Name(usize),
    Frames(usize, i32),
    Detail(usize, i32),
    /// Leaves it out, or takes it back in.
    Out(usize),
    /// Lets it replace the prop kept under its name, or not.
    Replace(usize),
    DetailAll(usize),
    ReplaceAll,
    Page(i32),
    Keep,
    Cancel,
}

pub(super) struct Pictures {
    all: Vec<Picture>,
    /// The one the previews show.
    at: usize,
    /// Rows of cards scrolled past.
    scroll: f32,
    /// Files that can't be pictures here, and why.
    unread: Vec<(String, String)>,
    /// The picture whose name is being typed.
    naming: usize,
    /// Something was corrected, so Cancel asks twice.
    touched: bool,
    sure: bool,
    /// Where each picture on show and its frames are among the live sprites, and where the picked one's are.
    thumbs: Vec<(usize, usize, usize)>,
    shown: (usize, usize),
}

struct Picture {
    file: String,
    bytes: Vec<u8>,
    facts: Facts,
    /// The frames its name gives, and the names it takes with and without them.
    read: Reading,
    frames: usize,
    detail: Detail,
    /// The name typed for it, in place of its file's.
    typed: Option<String>,
    frames_set: bool,
    detail_set: bool,
    out: bool,
    replace: bool,
    /// Why the store wouldn't keep it.
    refused: Option<String>,
    check: Check,
}

/// What a picture's pixels say, so the page needn't hold them.
struct Facts {
    w: usize,
    h: usize,
    /// Columns with anything drawn, and columns whose drawing carries on from the one before.
    drawn: Vec<bool>,
    joined: Vec<bool>,
    /// Blocks only part filled, by how many pixels a side a block has.
    partial: [(usize, usize); 2],
    /// Pixels a side of the squares it was enlarged by, or 1.
    scale: usize,
    colors: Vec<Rgba>,
}

#[derive(Clone, Debug, PartialEq)]
struct Reading {
    frames: usize,
    /// The number its file's name ends in, and the name without it.
    number: Option<(usize, String)>,
    whole: String,
    /// What to say of the guess, and whether it is worth a look.
    note: Option<String>,
    unsure: bool,
}

/// What stands in the way of a picture, as last looked at.
#[derive(Default)]
struct Check {
    problem: Option<String>,
    notes: Vec<String>,
    /// A prop is kept under its name.
    kept: bool,
}

/// A name a prop can have, from any words.
fn prop_id(words: &str) -> String {
    let mut id = String::new();
    for c in words.to_ascii_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('_') {
            id.push('_');
        }
    }
    let id = id.strip_prefix("prop_").unwrap_or(&id);
    let id = &id[..id.len().min(PLAYER_ID_MAX)];
    match id.trim_end_matches('_') {
        "" => "picture".into(),
        id => id.into(),
    }
}

/// The words of a file's name before a number set off at its end, and that number; `tree_02` counts trees, not frames.
fn numbered(stem: &str) -> Option<(&str, usize)> {
    let base = stem.trim_end_matches(|c: char| c.is_ascii_digit());
    let digits = &stem[base.len()..];
    let words = base.strip_suffix(['_', '-', ' '])?;
    let number = digits.parse().ok().filter(|_| !digits.starts_with('0'))?;
    let named = words.chars().any(|c| c.is_ascii_alphanumeric());
    named.then_some((words, number))
}

fn stem(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |(s, _)| s)
}

impl Facts {
    fn of(f: &Frame) -> Self {
        let solid = |x: usize, y: usize| f.px[y * f.w + x][3] > 0;
        let any = |at: &dyn Fn(usize) -> bool| (0..f.h).any(at);
        let mut colors: Vec<Rgba> = f.px.iter().filter(|p| p[3] > 0).copied().collect();
        colors.iter_mut().for_each(|c| c[3] = 255);
        colors.sort_unstable();
        colors.dedup();
        Self {
            w: f.w,
            h: f.h,
            drawn: (0..f.w).map(|x| any(&|y| solid(x, y))).collect(),
            joined: (0..f.w)
                .map(|x| x > 0 && any(&|y| solid(x, y) && solid(x - 1, y)))
                .collect(),
            partial: [2, 4].map(|d| (d, f.partial_blocks(d).len())),
            scale: [4, 2].into_iter().find(|&d| enlarged(f, d)).unwrap_or(1),
            colors,
        }
    }

    fn splits(&self, n: usize) -> bool {
        self.w.is_multiple_of(n) && self.w >= n
    }

    fn blank(&self, n: usize, k: usize) -> bool {
        let w = self.w / n;
        !self.drawn[k * w..(k + 1) * w].contains(&true)
    }

    /// Whether `n` frames each hold something, with nothing drawn across the lines between them.
    fn clean(&self, n: usize) -> bool {
        self.splits(n)
            && (1..n).all(|k| !self.joined[k * self.w / n])
            && (0..n).all(|k| !self.blank(n, k))
    }

    /// The square frames it looks like a row of.
    fn row_of_squares(&self) -> Option<usize> {
        let n = self.w / self.h;
        ((2..=PROP_MAX_FRAMES as usize).contains(&n) && self.w == n * self.h && self.clean(n))
            .then_some(n)
    }

    /// Reads how many frames `stem` gives it. `others` are the numbers other pictures have after the same words, each
    /// with whether that many frames fit it.
    fn read(&self, stem: &str, others: &[(usize, bool)]) -> Reading {
        let one = |note: Option<String>, unsure| Reading {
            frames: 1,
            number: numbered(stem).map(|(words, n)| (n, prop_id(words))),
            whole: prop_id(stem),
            note,
            unsure,
        };
        let Some((_, n)) = numbered(stem) else {
            let squares = self.row_of_squares();
            let note = squares.map(|n| format!("Looks like {n} frames side by side: + cuts it"));
            return one(note, squares.is_some());
        };
        if !(2..=PROP_MAX_FRAMES as usize).contains(&n) {
            return one(None, false);
        }
        let in_a_set = others.iter().any(|(o, _)| o.abs_diff(n) == 1);
        let set_cuts = others.iter().all(|(o, clean)| *o < 2 || *clean);
        let counts = |note: String, unsure| Reading {
            frames: n,
            note: Some(note),
            ..one(None, unsure)
        };
        let part_of_name = || format!("The {n} is read as part of its name, not {n} frames");
        let as_frames = || format!("The {n} is read as {n} frames");
        if self.clean(n) && (!in_a_set || set_cuts) {
            counts(as_frames(), false)
        } else if in_a_set {
            one(Some(part_of_name()), self.clean(n))
        } else if self.splits(n) && self.w / n == self.h {
            counts(as_frames(), true)
        } else if !self.splits(n) && 2 * self.w >= n * self.h {
            // Too wide for one picture, so the count is likelier right than the width.
            counts(as_frames(), true)
        } else {
            one(Some(part_of_name()), self.splits(n))
        }
    }
}

/// Whether every `d` by `d` square is one color, in a picture with more than one.
fn enlarged(f: &Frame, d: usize) -> bool {
    let whole = f.w.is_multiple_of(d) && f.h.is_multiple_of(d);
    whole
        && f.px.iter().any(|p| *p != f.px[0])
        && (0..f.px.len()).all(|i| {
            let (x, y) = (i % f.w, i / f.w);
            f.px[i] == f.px[(y - y % d) * f.w + x - x % d]
        })
}

/// The detail for pictures whose longest sides are `sides`, which share one since a batch mostly does: finer the larger
/// they are, so that the middle one is no more than four tiles long.
fn shared_detail(mut sides: Vec<usize>) -> Detail {
    sides.sort_unstable();
    let middle = sides.get(sides.len() / 2).copied().unwrap_or(0);
    let at = [16, 128, 256].iter().position(|&most| middle <= most);
    Detail::ALL[at.unwrap_or(3)]
}

/// The `n` frames of a sheet, left to right.
fn cut(sheet: &Frame, n: usize) -> Vec<Frame> {
    let w = sheet.w / n;
    let row = |k: usize, y: usize| sheet.px[y * sheet.w + k * w..][..w].iter().copied();
    (0..n)
        .map(|k| Frame {
            w,
            h: sheet.h,
            px: (0..sheet.h).flat_map(|y| row(k, y)).collect(),
        })
        .collect()
}

/// Every `k`th pixel, so it is no more than `side` a side.
fn small(f: &Frame, side: usize) -> Frame {
    let k = f.w.max(f.h).div_ceil(side).max(1);
    let (w, h) = (f.w.div_ceil(k), f.h.div_ceil(k));
    let px = (0..w * h).map(|i| f.px[i / w * k * f.w + i % w * k]);
    Frame {
        w,
        h,
        px: px.collect(),
    }
}

/// A PNG's size, without unpacking it.
fn size_of(bytes: &[u8]) -> Option<[usize; 2]> {
    let head = bytes
        .strip_prefix(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")?
        .first_chunk::<8>()?;
    let side = |i: usize| u32::from_be_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
    Some([side(0) as usize, side(4) as usize])
}

/// A measure without needless zeros.
fn short(v: f32) -> String {
    let v = (v * 100.0).round() / 100.0;
    v.to_string()
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Picture {
    fn read_in(file: String, bytes: Vec<u8>) -> Result<Self, String> {
        let [w, h] = size_of(&bytes).ok_or("not a PNG")?;
        if w.saturating_mul(h) > MOST_PIXELS {
            return Err(format!("{w}x{h} is too large to open here"));
        }
        let facts = Facts::of(&sprite::decode_png(&bytes)?);
        Ok(Self {
            read: facts.read(stem(&file), &[]),
            file,
            bytes,
            facts,
            frames: 1,
            detail: Detail::PLAIN,
            typed: None,
            frames_set: false,
            detail_set: false,
            out: false,
            replace: false,
            refused: None,
            check: Check::default(),
        })
    }

    fn id(&self) -> &str {
        match (&self.typed, &self.read.number) {
            (Some(name), _) => name,
            (None, Some((n, words))) if *n == self.frames && *n > 1 => words,
            _ => &self.read.whole,
        }
    }

    fn cuts(&self) -> bool {
        self.facts.splits(self.frames)
    }

    fn frame_w(&self) -> usize {
        self.facts.w / self.frames
    }

    fn size_said(&self) -> String {
        let (w, h) = (self.facts.w, self.facts.h);
        if !self.cuts() {
            return format!("{w}x{h} pixels");
        }
        let texels = f32::from(self.detail.texels);
        let [w, h] = [self.frame_w(), h].map(|v| v as f32 / texels);
        format!(
            "In the game: {} by {} tiles ({}x{})",
            short(w / TILE),
            short(h / TILE),
            short(w),
            short(h)
        )
    }

    /// What its size and pixels alone stand in the way of.
    fn fault(&self) -> Option<String> {
        let (f, n) = (&self.facts, self.frames);
        if !f.drawn.contains(&true) {
            return Some("Nothing is drawn in it".into());
        }
        if !f.splits(n) {
            return Some(format!("{} wide doesn't split into {n} frames", f.w));
        }
        let most = self.detail.frame_most() as usize;
        let (w, h) = (self.frame_w(), f.h);
        let at = self.detail.name();
        (w > most || h > most)
            .then(|| format!("Its frame is {w}x{h}: the most at detail {at} is {most}x{most}"))
    }

    fn notes(&self, palette: &[Rgba]) -> Vec<String> {
        let mut notes = Vec::new();
        if !self.cuts() || !self.facts.drawn.contains(&true) {
            return notes;
        }
        if !self.frames_set {
            notes.extend(self.read.note.clone());
        }
        let blank = (0..self.frames).filter(|&k| self.facts.blank(self.frames, k));
        let blank: Vec<String> = blank.map(|k| (k + 1).to_string()).collect();
        if !blank.is_empty() {
            notes.push(format!("Nothing is drawn in frame {}", blank.join(", ")));
        }
        let d = usize::from(self.detail.block());
        if let Some((_, n)) = self.facts.partial.iter().find(|(b, n)| *b == d && *n > 0) {
            let blocks = count(*n, "block is", "blocks are");
            notes.push(format!("{blocks} only part filled on the {d}x{d} grid"));
        }
        let off = (self.facts.colors.iter())
            .filter(|c| !palette.contains(c))
            .count();
        if off > 0 {
            let colors = count(off, "color isn't", "colors aren't");
            notes.push(format!("{colors} in the palette"));
        }
        notes
    }
}

impl Pictures {
    fn top(&self) -> usize {
        self.scroll.round() as usize
    }

    fn last_top(&self) -> usize {
        self.all.len().div_ceil(ACROSS).saturating_sub(DOWN)
    }

    /// The cards on show, with where each is.
    fn on_show(&self) -> impl Iterator<Item = (usize, Rect)> {
        let first = self.top() * ACROSS;
        (first..self.all.len().min(first + ACROSS * DOWN)).map(move |i| {
            let k = i - first;
            let rect = Rect {
                x: GRID.x + (k % ACROSS) as f32 * (CARD_W + GAP),
                y: GRID.y + (k / ACROSS) as f32 * (CARD_H + GAP),
                w: CARD_W,
                h: CARD_H,
            };
            (i, rect)
        })
    }

    fn tally(&self) -> [usize; 3] {
        let of = |f: &dyn Fn(&Picture) -> bool| self.all.iter().filter(|p| f(p)).count();
        [
            of(&|p| !p.out && p.check.problem.is_none()),
            of(&|p| !p.out && p.check.problem.is_some()),
            of(&|p| p.out),
        ]
    }

    /// Reads each name again beside the others, and guesses what nobody has set.
    fn guess(&mut self, kept: impl Fn(&str) -> Option<Detail>) {
        let mut sets = HashMap::<String, Vec<(usize, bool)>>::new();
        for p in &self.all {
            if let Some((words, n)) = numbered(stem(&p.file)) {
                let clean = p.facts.clean(n.max(1));
                sets.entry(prop_id(words)).or_default().push((n, clean));
            }
        }
        for p in &mut self.all {
            let words = numbered(stem(&p.file)).map(|(words, _)| prop_id(words));
            let set = words.and_then(|w| sets.get(&w));
            p.read = p
                .facts
                .read(stem(&p.file), set.map_or(&[], |s| s.as_slice()));
            if !p.frames_set {
                p.frames = p.read.frames;
            }
        }
        let sides = self.all.iter().filter(|p| p.facts.scale == 1);
        let shared = shared_detail(sides.map(|p| p.frame_w().max(p.facts.h)).collect());
        for p in self.all.iter_mut().filter(|p| !p.detail_set) {
            p.detail = kept(p.id()).unwrap_or(match p.facts.scale {
                1 => shared,
                2 => Detail::ALL[2],
                _ => Detail::ALL[3],
            });
        }
    }

    fn check(&mut self, names: &HashSet<&str>, palette: &[Rgba]) {
        let mut ids = HashMap::<String, usize>::new();
        for p in self.all.iter().filter(|p| !p.out) {
            *ids.entry(p.id().to_string()).or_default() += 1;
        }
        for p in &mut self.all {
            let name = props::name(p.id());
            let kept = names.contains(&name[..]);
            let problem = p.refused.clone().or_else(|| p.fault()).or_else(|| {
                if ids.get(p.id()).is_some_and(|n| *n > 1) {
                    Some(format!("Another picture here is named {} too", p.id()))
                } else if kept && !p.replace {
                    Some(format!("You have a {name}: rename this, or Replace"))
                } else {
                    None
                }
            });
            let mut notes = p.notes(palette);
            if kept && p.replace {
                notes.insert(0, format!("Replaces {name}, keeping its settings"));
            }
            p.check = Check {
                problem,
                notes,
                kept,
            };
        }
    }
}

impl Editor {
    /// Whether the page of pictures covers the editor.
    pub fn picturing(&self) -> bool {
        self.pictures.is_some()
    }

    /// Puts plain PNGs on the page that makes props of them, opening it if need be; returns the files that can't be.
    pub fn add_pictures(&mut self, files: Files) -> Vec<(String, String)> {
        let mut page = self.pictures.take().unwrap_or(Pictures {
            all: Vec::new(),
            at: 0,
            scroll: 0.0,
            unread: Vec::new(),
            naming: 0,
            touched: false,
            sure: false,
            thumbs: Vec::new(),
            shown: (0, 0),
        });
        page.sure = false;
        let (before, mut unread) = (page.all.len(), Vec::new());
        for (file, bytes) in files {
            let read = if page.all.len() < MOST {
                Picture::read_in(file.clone(), bytes)
            } else {
                Err(format!("the page is full at {MOST} pictures"))
            };
            match read {
                Ok(p) => page.all.push(p),
                Err(why) => unread.push((file, why)),
            }
        }
        if page.all.is_empty() {
            return unread;
        }
        let added = page.all.len() - before;
        page.unread.extend(unread.iter().cloned());
        page.guess(|id| {
            let said = self.store.read(&props::name(id), sprite::DETAIL_FILE)?;
            Detail::parse(&String::from_utf8(said).ok()?).ok()
        });
        self.naming = None;
        self.ask = None;
        self.typing = false;
        self.pictures = Some(page);
        self.check_pictures();
        if let Some(page) = &mut self.pictures {
            page.all[before..]
                .sort_by_key(|p| (p.check.problem.is_none() && !p.read.unsure, p.file.clone()));
        }
        self.changed = true;
        let added = count(added, "picture", "pictures");
        self.say(format!(
            "{added} to look over: Keep all makes props of them"
        ));
        unread
    }

    fn check_pictures(&mut self) {
        let Some(mut page) = self.pictures.take() else {
            return;
        };
        let names = self.names.iter().map(|(n, _)| &n[..]).collect();
        page.check(&names, &self.palette);
        page.at = page.at.min(page.all.len().saturating_sub(1));
        page.scroll = page.scroll.clamp(0.0, page.last_top() as f32);
        self.pictures = Some(page);
    }

    fn close_pictures(&mut self) {
        self.pictures = None;
        self.pictures_shut = Some(self.clock);
        self.changed = true;
        self.redraw_map();
    }

    /// The page's pictures packed for the previews: the thumbnails, then the picked picture whole.
    pub(super) fn picture_surfaces(&mut self) -> Vec<Frame> {
        let mut out = Vec::new();
        let Some(page) = &mut self.pictures else {
            return out;
        };
        let frames = |p: &Picture| {
            let sheet = sprite::decode_png(&p.bytes).unwrap_or_else(|_| Frame::blank(1, 1));
            cut(&sheet, if p.cuts() { p.frames } else { 1 })
        };
        let on_show: Vec<usize> = page.on_show().map(|(i, _)| i).collect();
        page.thumbs.clear();
        for i in on_show {
            let all = frames(&page.all[i]);
            let side = THUMB_SIDES[usize::from(all.len() > 4)];
            page.thumbs.push((i, out.len(), all.len()));
            out.extend(all.iter().map(|f| small(f, side)));
        }
        page.shown = (out.len(), 0);
        if let Some(p) = page.all.get(page.at) {
            let mut all = frames(p);
            let most = p.detail.frame_most() as usize;
            if all[0].w.max(all[0].h) <= most {
                all.truncate((SHOWN_PIXELS / (all[0].w * all[0].h)).max(1));
                page.shown.1 = all.len();
                out.extend(all);
            }
        }
        out
    }

    /// The picked picture's live frames, for the previews.
    pub(super) fn picture_shown(&self) -> Vec<Art> {
        let (at, n) = self.pictures.as_ref().map_or((0, 0), |p| p.shown);
        self.live
            .get(at..at + n)
            .map_or(Vec::new(), <[Art]>::to_vec)
    }

    /// How the picked picture stands in the previews: as a new prop does.
    pub(super) fn picture_stand(&self) -> Stand {
        let size = self.pictures.as_ref().and_then(|p| p.all.get(p.at));
        let [w, h] = size.map_or([TILE; 2], |p| {
            [p.frame_w(), p.facts.h].map(|v| v as f32 / f32::from(p.detail.texels))
        });
        let depth = last_harvest_game::default_prop_depth(w, h, None, 0);
        Stand::Prop { depth }
    }

    pub(super) fn picture_details(&self) -> Vec<Detail> {
        let mut out = vec![Detail::PLAIN; self.live.len()];
        if let Some(page) = &self.pictures
            && let Some(p) = page.all.get(page.at)
        {
            out.iter_mut()
                .skip(page.shown.0)
                .for_each(|d| *d = p.detail);
        }
        out
    }

    pub(super) fn picture_buttons(
        &self,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        let Some(page) = &self.pictures else { return };
        let mut put = |x: f32, y: f32, w: f32, h: f32, a: PictureAct, label: &str, on: bool| {
            push(x, y, w, h, Action::Picture(a), label, on)
        };
        let [ready, ..] = page.tally();
        put(
            780.0,
            8.0,
            110.0,
            36.0,
            PictureAct::Cancel,
            "Cancel",
            page.sure,
        );
        put(
            898.0,
            8.0,
            118.0,
            36.0,
            PictureAct::Keep,
            "Keep all",
            ready > 0,
        );
        for (k, d) in Detail::ALL.into_iter().enumerate() {
            let used = page.all.iter().all(|p| p.detail == d);
            put(
                136.0 + 54.0 * k as f32,
                54.0,
                50.0,
                32.0,
                PictureAct::DetailAll(k),
                d.name(),
                used,
            );
        }
        let kept = |p: &&Picture| p.check.kept && !p.out;
        let clashes = page.all.iter().filter(kept).count();
        if clashes > 1 {
            let all = page.all.iter().filter(kept).all(|p| p.replace);
            let label = format!("Replace all {clashes} you have");
            put(
                372.0,
                54.0,
                230.0,
                32.0,
                PictureAct::ReplaceAll,
                &label,
                all,
            );
        }
        if page.last_top() > 0 {
            put(898.0, 54.0, 56.0, 32.0, PictureAct::Page(-1), "Back", false);
            put(960.0, 54.0, 56.0, 32.0, PictureAct::Page(1), "Next", false);
        }
        for (i, r) in page.on_show() {
            let p = &page.all[i];
            put(
                r.x + 6.0,
                r.y + 7.0,
                104.0,
                104.0,
                PictureAct::Pick(i),
                "",
                i == page.at,
            );
            let naming = matches!(self.naming, Some((Line::Picture, _))) && page.naming == i;
            let name = match &self.naming {
                Some(_) if naming => self.typed(40),
                _ => p.id().to_string(),
            };
            let x = r.x + SIDE;
            put(
                x,
                r.y + 7.0,
                254.0,
                28.0,
                PictureAct::Name(i),
                &name,
                naming,
            );
            let out = if p.out { "Left out" } else { "Leave out" };
            put(
                x + 260.0,
                r.y + 7.0,
                118.0,
                28.0,
                PictureAct::Out(i),
                out,
                p.out,
            );
            if p.out {
                continue;
            }
            type Step = fn(usize, i32) -> PictureAct;
            let steps: [(f32, Step); 2] = [(0.0, PictureAct::Frames), (132.0, PictureAct::Detail)];
            for (dx, act) in steps {
                put(x + dx, r.y + 40.0, 28.0, 26.0, act(i, -1), "-", false);
                put(x + dx + 94.0, r.y + 40.0, 28.0, 26.0, act(i, 1), "+", false);
            }
            if p.check.kept {
                put(
                    x + 260.0,
                    r.y + 40.0,
                    118.0,
                    26.0,
                    PictureAct::Replace(i),
                    "Replace",
                    p.replace,
                );
            }
        }
    }

    pub(super) fn picture_act(&mut self, a: PictureAct) {
        if !matches!(a, PictureAct::Cancel) {
            self.settle_name();
        }
        let Some(page) = &mut self.pictures else {
            return;
        };
        let was_sure = std::mem::take(&mut page.sure);
        let corrects = !matches!(
            a,
            PictureAct::Pick(_) | PictureAct::Page(_) | PictureAct::Keep | PictureAct::Cancel
        );
        page.touched |= corrects;
        match a {
            PictureAct::Pick(i)
            | PictureAct::Name(i)
            | PictureAct::Frames(i, _)
            | PictureAct::Detail(i, _)
            | PictureAct::Out(i)
            | PictureAct::Replace(i) => {
                let Some(p) = page.all.get_mut(i) else { return };
                page.at = i;
                if corrects {
                    p.refused = None;
                }
                let mut said = None;
                match a {
                    PictureAct::Name(_) => {
                        page.naming = i;
                        (self.naming, self.cursor) =
                            (Some((Line::Picture, p.id().to_string())), CURSOR_END);
                    }
                    PictureAct::Frames(_, by) => {
                        let to = |n: &usize| p.facts.splits(*n);
                        let next = if by < 0 {
                            (1..p.frames).rev().find(to)
                        } else {
                            (p.frames + 1..=PROP_MAX_FRAMES as usize).find(to)
                        };
                        match next {
                            Some(n) => (p.frames, p.frames_set) = (n, true),
                            None if by > 0 => {
                                said = Some(format!(
                                    "{} wide doesn't split into more frames, up to {PROP_MAX_FRAMES}",
                                    p.facts.w
                                ));
                            }
                            None => {}
                        }
                    }
                    PictureAct::Detail(_, by) => {
                        let at = Detail::ALL.iter().position(|d| *d == p.detail).unwrap_or(1);
                        p.detail = Detail::ALL[(at as i32 + by).clamp(0, 3) as usize];
                        p.detail_set = true;
                    }
                    PictureAct::Out(_) => p.out = !p.out,
                    PictureAct::Replace(_) => p.replace = !p.replace,
                    _ => {}
                }
                if let Some(said) = said {
                    self.say(said);
                }
            }
            PictureAct::DetailAll(k) => {
                for p in &mut page.all {
                    (p.detail, p.detail_set, p.refused) = (Detail::ALL[k], true, None);
                }
            }
            PictureAct::ReplaceAll => {
                let kept = |p: &Picture| p.check.kept && !p.out;
                let on = !page.all.iter().filter(|p| kept(p)).all(|p| p.replace);
                for p in page.all.iter_mut().filter(|p| kept(p)) {
                    (p.replace, p.refused) = (on, None);
                }
            }
            PictureAct::Page(by) => self.scroll_pictures((by * DOWN as i32) as f32),
            PictureAct::Keep => return self.keep_pictures(),
            PictureAct::Cancel => {
                let n = count(page.all.len(), "picture", "pictures");
                if page.touched && !was_sure {
                    page.sure = true;
                    self.naming = None;
                    return self.say(format!("Cancel again drops {n} and your corrections"));
                }
                self.naming = None;
                self.close_pictures();
                return self.say(format!("Dropped {n} without keeping any"));
            }
        }
        self.check_pictures();
        self.changed = true;
    }

    /// Ends the typing of a picture's name, taking what was typed.
    pub(super) fn settle_name(&mut self) {
        if let Some((Line::Picture, text)) = self.naming.take_if(|(l, _)| *l == Line::Picture) {
            self.name_picture(&text);
        }
    }

    pub(super) fn name_picture(&mut self, text: &str) {
        if let Some(page) = &mut self.pictures
            && let Some(p) = page.all.get_mut(page.naming)
            && !text.is_empty()
            && text != p.id()
        {
            (p.typed, p.refused, page.touched) = (Some(prop_id(text)), None, true);
        }
        self.check_pictures();
    }

    /// Scrolls by `rows` of cards, a part of one adding up.
    pub(super) fn scroll_pictures(&mut self, rows: f32) {
        let Some(page) = &mut self.pictures else {
            return;
        };
        let was = page.top();
        page.scroll = (page.scroll + rows).clamp(0.0, page.last_top() as f32);
        self.changed |= page.top() != was;
    }

    /// A finger's or a wheel's scroll of the page, `dy` pane units.
    pub(super) fn drag_pictures(&mut self, dy: f32) {
        self.scroll_pictures(-dy / (CARD_H + GAP));
    }

    /// Whether `p` is on the page's cards with nothing in front of them.
    pub(super) fn on_pictures(&self, p: [f32; 2]) -> bool {
        let covered = self.pending.is_some() || self.clearing || self.warning.is_some();
        self.picturing() && GRID.contains(p) && !covered
    }

    pub(super) fn picture_key(&mut self, key: Key) {
        match key {
            Key::Escape => self.picture_act(PictureAct::Cancel),
            Key::Save => self.picture_act(PictureAct::Keep),
            Key::Up => self.scroll_pictures(-1.0),
            Key::Down => self.scroll_pictures(1.0),
            Key::Left => self.picture_act(PictureAct::Page(-1)),
            Key::Right => self.picture_act(PictureAct::Page(1)),
            _ => self.say("Keep the pictures or cancel them first"),
        }
    }

    /// Makes props of every picture with nothing in its way, and leaves the rest on the page.
    pub(super) fn keep_pictures(&mut self) {
        self.names = self.all_names();
        self.check_pictures();
        let Some(page) = &self.pictures else { return };
        let ready: Vec<usize> = (0..page.all.len())
            .filter(|&i| !page.all[i].out && page.all[i].check.problem.is_none())
            .collect();
        if ready.is_empty() {
            return self.say("Nothing to keep yet: each picture says what to fix");
        }
        if self.unsaved() {
            self.pending = Some(self.sprite.name.clone());
            self.held_import = Some(HeldImport {
                source: count(ready.len(), "picture", "pictures"),
                what: None,
                then: Files::new(),
            });
            return;
        }
        let (mut made, mut refused) = (Files::new(), HashMap::new());
        for &i in &ready {
            let p = &page.all[i];
            let file = format!("{}{}", p.id(), last_harvest_pack::prop::EXTENSION);
            match self.prop_of(p) {
                Ok(bytes) => made.push((file, bytes)),
                Err(why) => _ = refused.insert(file, why),
            }
        }
        let what = Incoming {
            props: made,
            ..Default::default()
        };
        if let Went::Part(left) | Went::Refused(left) = self.import_all("the pictures", what) {
            refused.extend(left);
        }
        let Some(page) = &mut self.pictures else {
            return;
        };
        let mut at = 0;
        page.all.retain_mut(|p| {
            at += 1;
            if !ready.contains(&(at - 1)) {
                return true;
            }
            p.refused =
                refused.remove(&format!("{}{}", p.id(), last_harvest_pack::prop::EXTENSION));
            p.refused.is_some()
        });
        let left = page.all.iter().filter(|p| !p.out).count();
        if left == 0 {
            return self.close_pictures();
        }
        page.unread.clear();
        self.check_pictures();
        self.changed = true;
        let said = self.said().unwrap_or_default().to_string();
        let left = count(left, "stays here to fix", "stay here to fix");
        self.say(format!("{said}; {left}"));
    }

    /// The prop a picture makes: its frames in place of those of the prop kept under its name, else a plain one.
    fn prop_of(&self, p: &Picture) -> Result<Vec<u8>, String> {
        let name = props::name(p.id());
        let frames = cut(&sprite::decode_png(&p.bytes)?, p.frames);
        let kept = self.store.load(&name).filter(|_| p.check.kept);
        let mut fields = kept
            .as_ref()
            .and_then(|s| last_harvest_game::prop_fields(s.card.as_deref()?).ok())
            .unwrap_or_else(|| props::blank(p.id()));
        if frames.len() > 1 && fields.frames < 2 && fields.fps == 0.0 {
            fields.fps = STILL_FPS;
        }
        let mut s = kept.unwrap_or_else(|| Sprite::of_frames(&name, Vec::new()));
        let size = |f: Option<&Frame>| f.map(|f| (f.w, f.h));
        if size(s.frames.first()) != size(frames.first()) || s.detail != p.detail {
            // Its other pictures were drawn to the old size.
            (s.views, s.top, s.backs) = (None, None, Vec::new());
        }
        s.card = Some(last_harvest_game::prop_text(&fields));
        (s.frames, s.detail) = (frames, p.detail);
        props::from_sprite(&s)
    }

    pub(super) fn draw_pictures(&self, c: &mut Canvas, page: &Pictures) {
        let [ready, faulty, out] = page.tally();
        c.label(
            "Make props of pictures",
            12.0,
            10.0,
            26.0,
            TEXT,
            Align::Left,
        );
        let tally = format!("{ready} ready, {faulty} to fix, {out} left out");
        c.label(tally, 360.0, 17.0, 18.0, HOT, Align::Left);
        c.label("Detail for all", 12.0, 61.0, 18.0, TEXT, Align::Left);
        if page.last_top() > 0 {
            let first = page.top() * ACROSS;
            let last = page.all.len().min(first + ACROSS * DOWN);
            let where_ = format!("{} to {last} of {}", first + 1, page.all.len());
            c.label(where_, 886.0, 61.0, 17.0, DIM, Align::Right);
        }
        let (line, color) = match &page.unread[..] {
            [] => (
                "Click a picture to see it beside the player. Detail sets how large it is: finer is smaller.".into(),
                DIM,
            ),
            [(file, why), more @ ..] => {
                let more = match more.len() {
                    0 => String::new(),
                    n => format!("; and {n} more"),
                };
                (format!("Can't open {file}: {why}{more}"), WARN)
            }
        };
        let size = label_size(&line, 1008.0, 15.0);
        c.label(line, 12.0, 91.0, size, color, Align::Left);
        for (i, r) in page.on_show() {
            let p = &page.all[i];
            c.rect(r.x, r.y, r.w, r.h, PANEL);
            let x = r.x + SIDE;
            let mut say = |text: &str, y: f32, color| {
                let size = label_size(text, WORDS_W + 6.0, 15.0);
                c.label(text, x, r.y + y, size, color, Align::Left);
            };
            if p.out {
                say(&p.file, 44.0, DIM);
                continue;
            }
            say(&p.size_said(), 68.0, TEXT);
            let lines: Vec<(&String, Color)> = (p.check.problem.iter().map(|w| (w, WARN)))
                .chain(p.check.notes.iter().map(|w| (w, DIM)))
                .collect();
            match &lines[..] {
                [] => say(&format!("From {}", p.file), 83.0, DIM),
                [one] => say(one.0, 83.0, one.1),
                [one, two, rest @ ..] => {
                    // As many as can still be read on one line.
                    let line = rest.iter().fold(two.0.clone(), |line, (more, _)| {
                        let longer = format!("{line}; {more}");
                        if longer.len() > 64 { line } else { longer }
                    });
                    say(one.0, 83.0, one.1);
                    say(&line, 98.0, DIM);
                }
            }
            for (dx, words) in [
                (61.0, count(p.frames, "frame", "frames")),
                (193.0, format!("Detail {}", p.detail.name())),
            ] {
                let size = label_size(&words, 66.0, 15.0);
                c.label(words, x + dx, r.y + 46.0, size, TEXT, Align::Center);
            }
        }
        for b in self.buttons() {
            let r = b.rect;
            c.rect(r.x, r.y, r.w, r.h, if b.on { HOT } else { BUTTON });
            let Action::Picture(PictureAct::Pick(i)) = b.action else {
                b.write_label(c, 17.0);
                continue;
            };
            let at = page.thumbs.iter().find(|(p, ..)| *p == i);
            let art = at.and_then(|&(_, at, n)| {
                let k = (self.clock * STILL_FPS) as usize % n.max(1);
                self.live.get(at + k).copied()
            });
            if let Some(a) = art {
                let alpha = if page.all[i].out { 0.35 } else { 1.0 };
                super::maps::thumbnail(c, r, a, alpha, 6.0);
            }
        }
        self.draw_overlays(c);
    }

    /// The page's pictures for an agent, one a line: place, file, name, frames, detail, size, whether it is kept, and what
    /// it says.
    pub(super) fn pictures_listed(&self) -> Option<String> {
        let page = self.pictures.as_ref()?;
        let line = |(i, p): (usize, &Picture)| {
            let state = match (&p.check.problem, p.out) {
                (_, true) => "out",
                (Some(_), _) => "fix",
                (None, _) if p.check.kept => "replaces",
                _ => "ready",
            };
            let words: Vec<&str> = (p.check.problem.iter().chain(&p.check.notes))
                .map(String::as_str)
                .collect();
            format!(
                "{i}\t{}\t{}\t{}\t{}\t{}x{}\t{state}\t{}\n",
                p.file,
                p.id(),
                p.frames,
                p.detail.name(),
                p.facts.w,
                p.facts.h,
                words.join("; ")
            )
        };
        Some(page.all.iter().enumerate().map(line).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::buttons_fit;
    use super::*;
    use crate::modpack;

    const RED: Rgba = [200, 30, 30, 255];

    fn editor(tag: &str) -> (Editor, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("lh-pictures-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(Box::new(crate::disk::open(&dir, Vec::new()).unwrap()), "");
        e.set_modding();
        (e, dir)
    }

    /// `n` frames `w` by `h`, each a block with a clear pixel around it.
    fn row(n: usize, w: usize, h: usize) -> Frame {
        let mut f = Frame::blank(n * w, h);
        for (x, y) in (0..n * w).flat_map(|x| (1..h - 1).map(move |y| (x, y))) {
            if (1..w - 1).contains(&(x % w)) {
                f.set(x as i32, y as i32, [200 - (x / w) as u8, 30, 30, 255]);
            }
        }
        f
    }

    fn full(w: usize, h: usize) -> Frame {
        let mut f = Frame::blank(w, h);
        f.px.fill(RED);
        f
    }

    fn png(name: &str, f: &Frame) -> (String, Vec<u8>) {
        (name.to_string(), sprite::encode_png(f))
    }

    fn read(name: &str, f: &Frame) -> (usize, String, bool) {
        let mut p = Picture::read_in(name.into(), sprite::encode_png(f)).unwrap();
        p.frames = p.read.frames;
        (p.frames, p.id().to_string(), p.read.unsure)
    }

    fn at<'a>(e: &'a Editor, file: &str) -> (usize, &'a Picture) {
        let page = e.pictures.as_ref().expect("the page is open");
        let i = page.all.iter().position(|p| p.file == file).unwrap();
        (i, &page.all[i])
    }

    fn problem(e: &Editor, file: &str) -> String {
        at(e, file).1.check.problem.clone().unwrap_or_default()
    }

    fn press(e: &mut Editor, a: PictureAct) {
        let a = Action::Picture(a);
        let shown = e.buttons().iter().any(|b| b.action == a);
        assert!(shown, "{a:?} is a button on show");
        e.act(a, false);
    }

    fn press_on(e: &mut Editor, file: &str, a: impl Fn(usize) -> PictureAct) {
        let i = at(e, file).0;
        press(e, a(i));
    }

    fn rename(e: &mut Editor, file: &str, name: &str) {
        press_on(e, file, PictureAct::Name);
        e.set_text(name);
        e.key(Key::Enter);
    }

    #[test]
    fn a_file_name_gives_a_name_and_the_picture_says_if_its_number_is_frames() {
        let name = |s: &str| read(s, &full(16, 16)).1;
        assert_eq!(name("Palm Tree (final).PNG"), "palm_tree_final");
        assert_eq!(name("PROP_CRATE.png"), "crate");
        assert_eq!(name("éé.png"), "picture");
        assert_eq!(
            name("a_very_long_name_for_a_little_prop.png"),
            "a_very_long_name_for_a_l"
        );
        let crab = |s: &str, f: &Frame| read(s, f);
        assert_eq!(crab("crab.png", &row(1, 16, 16)), (1, "crab".into(), false));
        assert_eq!(
            crab("crab_4.png", &row(4, 16, 16)),
            (4, "crab".into(), false)
        );
        assert_eq!(
            crab("crab-4.png", &row(4, 16, 24)),
            (4, "crab".into(), false)
        );
        assert_eq!(
            crab("crab.png", &row(4, 16, 16)),
            (1, "crab".into(), true),
            "a row of squares with no number is one frame, and says so"
        );
        assert_eq!(
            crab("tree_2.png", &row(1, 32, 48)),
            (1, "tree_2".into(), true),
            "drawn across the middle: the second tree"
        );
        assert_eq!(
            crab("water_2.png", &full(64, 32)),
            (2, "water".into(), true),
            "a full tile is drawn across the cut, but the halves are square"
        );
        assert_eq!(crab("tree_3.png", &row(1, 40, 64)).0, 1);
        assert_eq!(
            crab("crab_4.png", &full(66, 16)),
            (4, "crab".into(), true),
            "too wide for one"
        );
        assert_eq!(crab("tree_02.png", &row(2, 16, 16)).1, "tree_02");
        assert_eq!(crab("tree2.png", &row(2, 16, 16)).1, "tree2");
        assert_eq!(crab("tree_40.png", &full(40, 1)).0, 1);
        assert_eq!(crab("4.png", &row(4, 16, 16)), (1, "4".into(), true));
    }

    #[test]
    fn a_numbered_set_is_read_together() {
        let (mut e, dir) = editor("set");
        let one = full(64, 32);
        e.add_pictures(
            (1..4)
                .map(|k| png(&format!("wall_{k}.png"), &one))
                .collect(),
        );
        let two = at(&e, "wall_2.png").1;
        assert_eq!((two.frames, two.id()), (1, "wall_2"));
        e.add_pictures(vec![
            png("crab_3.png", &row(3, 16, 16)),
            png("crab_4.png", &row(4, 16, 16)),
        ]);
        let four = at(&e, "crab_4.png").1;
        assert_eq!((four.frames, four.id()), (4, "crab"));
        assert!(problem(&e, "crab_4.png").contains("named crab too"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_batch_shares_a_detail_but_for_enlarged_art() {
        let details = |files: Vec<(String, Vec<u8>)>| {
            let (mut e, dir) = editor("detail");
            e.add_pictures(files);
            std::fs::remove_dir_all(dir).unwrap();
            let all = e.pictures.unwrap().all;
            all.iter().map(|p| p.detail.name()).collect::<Vec<_>>()
        };
        let of = |sides: &[usize]| {
            details(
                (sides.iter())
                    .map(|&s| png(&format!("a{s}.png"), &row(1, s, s)))
                    .collect(),
            )
        };
        assert_eq!(of(&[33, 47, 201]), ["1"; 3]);
        assert_eq!(of(&[15, 16, 47]), ["0.5"; 3]);
        assert_eq!(of(&[201, 211, 47]), ["2"; 3]);
        assert_eq!(of(&[401]), ["4"]);
        let twice = row(1, 24, 24).redetailed(Detail::ALL[1], Detail::ALL[2]);
        let big = png("big.png", &twice);
        assert_eq!(
            details(vec![big, png("small.png", &row(1, 33, 33))]),
            ["2", "1"]
        );
    }

    #[test]
    fn a_folder_of_pictures_becomes_props_in_one_go() {
        let (mut e, dir) = editor("keep");
        e.add_pictures(vec![
            png("palm.png", &row(1, 32, 48)),
            png("crab_4.png", &row(4, 16, 16)),
            png("skip.png", &row(1, 16, 16)),
        ]);
        assert_eq!(e.pictures.as_ref().unwrap().tally(), [3, 0, 0]);
        buttons_fit(&e);
        assert_eq!(
            at(&e, "palm.png").1.size_said(),
            "In the game: 2 by 3 tiles (32x48)"
        );
        press_on(&mut e, "skip.png", PictureAct::Out);
        press_on(&mut e, "palm.png", |i| PictureAct::Detail(i, 1));
        rename(&mut e, "palm.png", "Tall Palm");
        press(&mut e, PictureAct::Keep);
        assert!(!e.picturing(), "{:?}", e.status);
        assert_eq!(e.said().unwrap(), "Imported 2 props");
        let pack = modpack::export_all(&mut e).unwrap();
        let mut pack = last_harvest_pack::Pak::read(std::io::Cursor::new(&pack.bytes)).unwrap();
        pack.check_mod().unwrap();
        let mut prop = |id: &str| {
            let bytes = pack.take(&format!("props/{id}.prop.png"))?;
            Some(last_harvest_pack::prop::read(id, &bytes).unwrap())
        };
        let crab = prop("crab").unwrap();
        assert_eq!((crab.frame, crab.detail), ([16, 16], Detail::HALF));
        assert_eq!(
            crab.sheet,
            row(4, 16, 16).px.concat(),
            "every pixel as drawn"
        );
        let fields = last_harvest_game::prop_fields(&crab.text).unwrap();
        assert_eq!(
            (fields.frames, fields.fps),
            (4, STILL_FPS),
            "it moves as the page showed"
        );
        let palm = prop("tall_palm").unwrap();
        assert_eq!((palm.frame, palm.detail), ([32, 48], Detail::PLAIN));
        assert!(prop("skip").is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_cant_be_kept_stays_with_its_reason_and_the_rest_goes() {
        let (mut e, dir) = editor("faults");
        e.add_pictures(vec![
            png("good.png", &row(1, 16, 16)),
            png("cut_4.png", &full(66, 16)),
            png("wide.png", &full(600, 20)),
            png("clear.png", &Frame::blank(16, 16)),
            png("twin.png", &row(1, 16, 16)),
            png("TWIN.png", &row(1, 16, 16)),
            ("torn.png".into(), b"\x89PNG torn".to_vec()),
        ]);
        assert_eq!(
            problem(&e, "cut_4.png"),
            "66 wide doesn't split into 4 frames"
        );
        assert!(problem(&e, "wide.png").contains("the most at detail"));
        assert_eq!(problem(&e, "clear.png"), "Nothing is drawn in it");
        assert_eq!(
            problem(&e, "twin.png"),
            "Another picture here is named twin too"
        );
        assert_eq!(e.pictures.as_ref().unwrap().unread[0].0, "torn.png");
        assert_eq!(at(&e, "good.png").0, 5, "what needs a look comes first");
        press(&mut e, PictureAct::Keep);
        assert!(
            e.said()
                .unwrap()
                .starts_with("Imported PROP_GOOD; 5 stay here"),
            "{:?}",
            e.status
        );
        press_on(&mut e, "cut_4.png", |i| PictureAct::Frames(i, -1));
        assert_eq!(
            (at(&e, "cut_4.png").1.frames, at(&e, "cut_4.png").1.id()),
            (3, "cut_4")
        );
        press_on(&mut e, "wide.png", |i| PictureAct::Frames(i, 1));
        assert!(problem(&e, "wide.png").contains("300x20"));
        press_on(&mut e, "wide.png", |i| PictureAct::Detail(i, 1));
        rename(&mut e, "TWIN.png", "other");
        press_on(&mut e, "clear.png", PictureAct::Out);
        press(&mut e, PictureAct::Keep);
        assert!(!e.picturing(), "{:?}", e.status);
        let have = |id: &str| e.store.prop_bytes(id).is_some();
        assert!(
            ["good", "cut_4", "wide", "twin", "other"]
                .into_iter()
                .all(have)
        );
        assert!(!have("clear"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_half_detail_frame_over_its_limit_is_a_problem_until_it_is_finer() {
        let (mut e, dir) = editor("large");
        e.add_pictures(vec![png("a.png", &full(300, 40))]);
        press(&mut e, PictureAct::DetailAll(0));
        assert!(problem(&e, "a.png").contains("at detail 0.5 is 256x256"));
        press(&mut e, PictureAct::Detail(0, 1));
        assert_eq!(problem(&e, "a.png"), "");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_kept_prop_is_replaced_only_when_told_to_and_keeps_its_settings() {
        let (mut e, dir) = editor("replace");
        let old = "[crab]\nframes 1\nhp 40\nblocks 6 4\nstand figure";
        let bytes = last_harvest_pack::prop::write_at(old, Detail::ALL[2], 16, 16, &[9; 1024]);
        let bytes = bytes.unwrap();
        e.store.put_prop("crab", &bytes).unwrap();
        e.names = e.all_names();
        e.add_pictures(vec![png("crab_2.png", &row(2, 32, 32))]);
        let p = at(&e, "crab_2.png").1;
        assert_eq!(p.detail, Detail::ALL[2], "as fine as the one kept");
        assert!(problem(&e, "crab_2.png").starts_with("You have a PROP_CRAB"));
        press(&mut e, PictureAct::Keep);
        assert_eq!(
            e.store.prop_bytes("crab"),
            Some(bytes),
            "never without being told"
        );
        press(&mut e, PictureAct::Replace(0));
        press(&mut e, PictureAct::Keep);
        assert_eq!(
            e.said().unwrap(),
            "Imported PROP_CRAB, replacing your PROP_CRAB"
        );
        let now = e.store.prop_bytes("crab").unwrap();
        let now = last_harvest_pack::prop::read("crab", &now).unwrap();
        let f = last_harvest_game::prop_fields(&now.text).unwrap();
        assert_eq!((now.frame, f.frames, f.hp), ([32, 32], 2, 40.0));
        assert!(f.blocks.is_some() && f.stand.is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn many_kept_props_are_replaced_by_one_button() {
        let (mut e, dir) = editor("replace-all");
        let files = || vec![png("a.png", &row(1, 16, 16)), png("b.png", &row(1, 16, 16))];
        e.add_pictures(files());
        press(&mut e, PictureAct::Keep);
        e.add_pictures(files());
        press(&mut e, PictureAct::ReplaceAll);
        assert_eq!(e.pictures.as_ref().unwrap().tally(), [2, 0, 0]);
        press(&mut e, PictureAct::Keep);
        assert!(!e.picturing());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cancel_keeps_nothing_and_asks_twice_over_corrections() {
        let (mut e, dir) = editor("cancel");
        e.add_pictures(vec![png("a.png", &row(1, 16, 16))]);
        e.key(Key::Escape);
        assert!(!e.picturing());
        e.add_pictures(vec![png("a.png", &row(1, 16, 16))]);
        press(&mut e, PictureAct::Detail(0, 1));
        press(&mut e, PictureAct::Cancel);
        assert!(e.picturing(), "corrections aren't lost to one press");
        e.add_pictures(vec![png("b.png", &row(1, 16, 16))]);
        press(&mut e, PictureAct::Cancel);
        assert!(e.picturing(), "it asks again once more pictures come");
        press(&mut e, PictureAct::Cancel);
        assert!(!e.picturing() && modpack::export_all(&mut e).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_tap_too_many_on_cancel_presses_nothing_under_it() {
        let (mut e, dir) = editor("extra-tap");
        e.key(Key::Char('n'));
        e.set_text("PROP_POST");
        e.key(Key::Enter);
        let row = |e: &Editor, a: Action| {
            let r = e.buttons().into_iter().find(|b| b.action == a);
            r.map(|b| [b.rect.x + b.rect.w / 2.0, b.rect.y + b.rect.h / 2.0])
        };
        let save = row(&e, Action::Save).unwrap();
        let tap = |e: &mut Editor| {
            e.add_pictures(vec![png("a.png", &super::tests::row(1, 16, 16))]);
            let p = row(e, Action::Picture(PictureAct::Cancel)).unwrap();
            e.mouse_down(p, false, false);
            e.mouse_up();
            assert!(!e.picturing());
        };
        tap(&mut e);
        e.mouse_down(save, false, false);
        assert!(e.unsaved(), "a second tap at once");
        tap(&mut e);
        e.tick(1.0);
        e.mouse_down(save, false, false);
        assert!(!e.unsaved(), "{:?}", e.said());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn unsaved_work_is_asked_about_before_anything_is_kept() {
        let (mut e, dir) = editor("unsaved");
        e.key(Key::Char('n'));
        e.set_text("PROP_POST");
        e.key(Key::Enter);
        e.remember();
        e.add_pictures(vec![png("a.png", &row(1, 16, 16))]);
        assert!(e.unsaved() && e.pending.is_none());
        e.delete_card();
        press(&mut e, PictureAct::Keep);
        assert!(e.pending.is_some() && e.store.prop_bytes("a").is_none());
        e.key(Key::Escape);
        assert!(e.picturing() && e.unsaved(), "Stay goes back to the page");
        press(&mut e, PictureAct::Keep);
        e.key(Key::Char('s'));
        assert!(!e.picturing() && e.store.prop_bytes("a").is_some());
        assert!(e.store.prop_bytes("post").is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_mixed_drop_takes_finished_files_in_and_pages_only_the_plain() {
        let (mut e, dir) = editor("mixed");
        let made = |id: &str| {
            let text = format!("[{id}]\nframes 1");
            last_harvest_pack::prop::write(&text, 16, 16, &[255; 1024]).unwrap()
        };
        let pack = |id: &str| {
            let files = vec![(format!("props/{id}.prop.png"), made(id))];
            modpack::pack_of(&format!("{id}.pak"), files).unwrap()
        };
        let drop = || {
            vec![
                png("plain.png", &row(1, 16, 16)),
                ("one.pak".into(), pack("one")),
                ("sign.prop.png".into(), made("sign")),
                ("two.pak".into(), pack("two")),
                ("renamed.png".into(), made("lamp")),
            ]
        };
        modpack::import_files(&mut e, drop());
        assert_eq!(e.pictures.as_ref().unwrap().all.len(), 1);
        let have = |e: &Editor, id: &str| e.store.prop_bytes(id).is_some();
        assert!(
            ["one", "two", "sign", "lamp"]
                .into_iter()
                .all(|id| have(&e, id))
        );
        assert!(e.said().unwrap().contains("Keep all"), "{:?}", e.status);
        e.key(Key::Escape);
        for id in ["one", "two", "sign", "lamp"] {
            e.store.delete_prop(id).unwrap();
        }
        e.remember();
        modpack::import_files(&mut e, drop());
        assert!(e.pending.is_some() && e.picturing() && !have(&e, "sign"));
        e.key(Key::Char('d'));
        assert!(
            ["one", "two", "sign", "lamp"]
                .into_iter()
                .all(|id| have(&e, id))
        );
        assert!(e.picturing(), "the plain one still waits");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hundreds_of_pictures_scroll_and_pack_only_what_shows() {
        let (mut e, dir) = editor("many");
        let f = row(2, 32, 32);
        e.add_pictures((0..230).map(|k| png(&format!("p{k:03}.png"), &f)).collect());
        assert!(e.surfaces().len() <= ACROSS * DOWN * 2 + 2);
        buttons_fit(&e);
        assert!(e.on_list([GRID.x + 5.0, GRID.y + 5.0]));
        e.drag_list(-3.0 * (CARD_H + GAP));
        assert_eq!(e.pictures.as_ref().unwrap().top(), 3);
        for _ in 0..300 {
            e.wheel([500.0, 300.0], -1.0);
        }
        press(&mut e, PictureAct::Name(229));
        e.key(Key::Escape);
        assert!(e.picturing(), "Escape only ends the typing");
        buttons_fit(&e);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_page_covers_an_open_map_or_table_and_gives_it_back() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for name in ["MAP_OLD_FARM", "DATA_GROUND__2E"] {
            let (mut e, dir) = editor(&format!("over-{name}"));
            e.add_pictures(vec![png("a.png", &row(2, 16, 16))]);
            press(&mut e, PictureAct::Keep);
            if name.starts_with("MAP_") {
                e.key(Key::Char('n'));
                e.set_text(name);
                e.key(Key::Enter);
            } else {
                e.open(name);
            }
            assert_eq!(e.sprite.name, name);
            let under = (e.surfaces().len(), e.live_detail().len(), e.buttons().len());
            assert!(under.0 > 0, "{name} shows the prop");
            e.add_pictures(vec![png("b.png", &row(1, 16, 16))]);
            assert_eq!(e.surfaces().len(), 2, "its thumbnail and the picked one");
            assert!(!e.shows_props() && e.live_alpha().is_empty());
            buttons_fit(&e);
            e.key(Key::Escape);
            let now = (e.surfaces().len(), e.live_detail().len(), e.buttons().len());
            assert_eq!(now, under, "{name}");
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn an_agent_adds_corrects_and_keeps_pictures_through_the_door() {
        let (mut e, dir) = editor("door");
        let said = |r: super::super::remote::Reply| (r.0, String::from_utf8(r.2).unwrap());
        assert_eq!(e.remote("GET", "/pictures", &[]).0, 404);
        let crab = sprite::encode_png(&row(4, 16, 16));
        let (status, words) = said(e.remote("POST", "/import?name=crab_4.png", &crab));
        assert!(
            status == 202 && words.starts_with("result page\n"),
            "{words}"
        );
        assert_eq!(e.remote("POST", "/import?name=torn.png", b"nope").0, 422);
        let (_, list) = said(e.remote("GET", "/pictures", &[]));
        assert!(
            list.starts_with("0\tcrab_4.png\tcrab\t4\t0.5\t64x16\tready\t"),
            "{list}"
        );
        assert_eq!(e.remote("POST", "/click?x=1&y=1", &[]).0, 409);
        assert_eq!(e.remote("POST", "/press", b"Picture(Name(0))").0, 200);
        assert_eq!(e.remote("POST", "/text", b"sand crab").0, 200);
        assert_eq!(e.remote("POST", "/press", b"Keep all").0, 200);
        assert!(e.store.prop_bytes("sand_crab").is_some(), "{:?}", e.status);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn art_off_the_grid_or_the_palette_is_said_but_kept() {
        let (mut e, dir) = editor("notes");
        let mut f = row(1, 16, 16);
        f.px[17] = [1, 2, 3, 255];
        e.add_pictures(vec![png("a.png", &f)]);
        press(&mut e, PictureAct::DetailAll(2));
        let notes = at(&e, "a.png").1.check.notes.join("; ");
        assert!(notes.contains("part filled on the 2x2 grid"), "{notes}");
        assert!(notes.contains("2 colors aren't in the palette"), "{notes}");
        assert_eq!(problem(&e, "a.png"), "");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
