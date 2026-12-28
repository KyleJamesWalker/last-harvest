//! The ground a map paints, one code a cell, read from `ground.txt`.

use crate::fmath as fm;
use std::sync::RwLock;

use crate::sets::PerSet;

use super::Cell;
use crate::art::{self, Art};

/// A line a ground code can have, as an editor offers it.
pub struct LineKind {
    pub key: &'static str,
    /// What it sets, in a few words.
    pub about: &'static str,
    /// A value the game reads, to start from.
    pub start: &'static str,
    /// Every value it takes, for a line that is one of a few.
    pub choices: &'static [&'static str],
    /// How many sprites its value opens with.
    pub sprites: usize,
}

const fn line(
    key: &'static str,
    about: &'static str,
    start: &'static str,
    choices: &'static [&'static str],
    sprites: usize,
) -> LineKind {
    LineKind {
        key,
        about,
        start,
        choices,
        sprites,
    }
}

/// Every line `ground.txt` reads.
pub const LINES: [LineKind; 13] = [
    line("name", "the paint button's label", "Ground", &[], 0),
    line("art", "the tile", "DIRT", &[], 1),
    line(
        "cell",
        "what the cell is",
        "open",
        &["open", "road", "path", "field"],
        0,
    ),
    line("blocks", "nobody walks onto it", "yes", &["yes", "no"], 0),
    line("slow", "speed lost on foot", "0.4", &[], 0),
    line("fps", "plays the tile's frames", "3", &[], 0),
    line("edge", "a shoreline over the tile", "PATH", &[], 1),
    line("corner", "the edge's inner corners", "PATH", &[], 1),
    line(
        "joins",
        "frames along a run",
        "across",
        &["across", "down"],
        0,
    ),
    line(
        "crop",
        "stands on it: 3 pieces",
        "CORN_TOP CORN CORN_BOTTOM",
        &[],
        3,
    ),
    line(
        "crop_3d",
        "the pieces shown in 3D",
        "CORN_TOP CORN_BOTTOM CORN_BOTTOM",
        &[],
        3,
    ),
    line("sway", "the crop's lean, and pace", "5 3.5", &[], 0),
    line("tall", "cards the crop stands", "2", &[], 0),
];

/// How a run of the same ground lays its art's first, middle and last frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joins {
    Across,
    Down,
}

/// How a crop leans in the wind in 3D: at most `degrees` either way, once each `seconds`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sway {
    pub degrees: f32,
    pub seconds: f32,
}

/// The most a crop may lean, in degrees, and the quickest and slowest sway, in seconds.
const SWAY_MAX: f32 = 30.0;
const SWAY_SECONDS: [f32; 2] = [0.2, 60.0];

impl Sway {
    /// How far a crop on cell (x, y) leans at `t` seconds, in radians, east positive. A wave runs across the field
    /// so neighbours lean at different moments, and a slower gust swells and eases it; never past `degrees`.
    pub fn lean(self, t: f32, x: usize, y: usize) -> f32 {
        if self.degrees == 0.0 || self.seconds <= 0.0 {
            return 0.0;
        }
        let tau = std::f32::consts::TAU;
        let (x, y) = (x as f32, y as f32);
        let wave = fm::sin(tau * t / self.seconds - x * 0.7 - y * 0.35);
        let gust = 0.65 + 0.35 * fm::sin(tau * t / (self.seconds * 5.3) - (x + y) * 0.12);
        self.degrees.to_radians() * gust * wave
    }
}

/// The frames of a crop's pieces: its north end, its middle, and its south end.
pub type Pieces = (&'static [Art], &'static [Art], &'static [Art]);

/// The most cards a crop stands one above another in 3D.
pub const TALL_MAX: u8 = 6;

/// The most of a walker's speed a ground can take.
pub const SLOW_MAX: f32 = 0.9;

/// The fastest a ground's art can play, in frames a second.
const FPS_MAX: f32 = 60.0;

/// A crop standing on one cell in 3D: a column of `tall` cards, the `lower` two by turns under a `top`, swaying as one
/// stalk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stalk {
    pub lower: [Art; 2],
    pub top: Art,
    pub tall: u8,
    pub sway: Sway,
}

impl Stalk {
    /// The column for the cell at `at` of a run: with `tall` 1, its `crop_piece`; taller, one of the top's frames caps
    /// cards of the cell's piece, or of the middle at the run's north end, which the cap already ends.
    pub fn of(
        pieces: (&[Art], &[Art], &[Art]),
        at: [usize; 2],
        up: bool,
        down: bool,
        tall: u8,
        sway: Sway,
    ) -> Self {
        let tall = tall.max(1);
        Self {
            lower: [0, 8].map(|bits| piece_of(pieces, at, bits, up || tall > 1, down || !up)),
            top: piece_of(pieces, at, 0, up && tall == 1, down),
            tall,
            sway,
        }
    }

    /// The cards from the ground up.
    pub fn cards(self) -> impl Iterator<Item = Art> {
        (0..self.tall).map(move |k| {
            if k + 1 == self.tall {
                self.top
            } else {
                self.lower[k as usize % 2]
            }
        })
    }

    /// Each card's bottom edge as how high it is and how far east it leans, and how far east its top leans past
    /// that, in game pixels, at `t` seconds on cell (x, y). `ends` gives a card's clear rows under and over its
    /// picture: cards stack picture on picture, the first planted at the ground. The column bends as one stalk,
    /// leaning more the higher it goes, each picture's top where the next picture's bottom is.
    pub fn bend(
        self,
        t: f32,
        x: usize,
        y: usize,
        ends: impl Fn(Art) -> [f32; 2] + Copy,
    ) -> impl Iterator<Item = (Art, f32, f32, f32)> {
        let tan = fm::tan(self.sway.lean(t, x, y));
        let seen = move |a: Art| {
            let [under, over] = ends(a);
            (under, (a.h() - under - over).max(0.0))
        };
        let total: f32 = self.cards().map(|a| seen(a).1).sum::<f32>().max(1.0);
        let off = move |h: f32| tan * h * h / total;
        let mut base = 0.0;
        self.cards().map(move |a| {
            let (under, tall) = seen(a);
            let slope = if tall > 0.0 {
                (off(base + tall) - off(base)) / tall
            } else {
                0.0
            };
            let card = (a, base - under, off(base) - slope * under, slope * a.h());
            base += tall;
            card
        })
    }
}

/// One kind of ground: its code, its paint button's label, its tile frames, and what the cell is.
#[derive(Clone, Debug)]
pub struct Ground {
    pub code: u8,
    pub name: String,
    pub art: &'static [Art],
    pub joins: Option<Joins>,
    pub(super) cell: Cell,
    /// A crop standing on it: its north end's frames, its middle, and its south end, as the map draws them.
    pub crop: Option<Pieces>,
    /// The crop's pieces in 3D, where they differ from the map's.
    pub crop_3d: Option<Pieces>,
    pub sway: Sway,
    /// Cards the crop stands one above another in 3D.
    pub tall: u8,
    /// The share of its speed anyone walking on it loses, players and zombies alike.
    pub slow: f32,
    /// Nobody walks onto it, though shots and whatever flies cross it.
    pub blocks: bool,
    /// Frames a second its art plays, every cell in step; 0 for cells that pick between its frames.
    pub fps: f32,
    /// Laid over the tile where other ground lies beside it: a frame for each way the same ground joins on its sides,
    /// as a path's art has.
    pub edge: Option<&'static [Art]>,
    /// Laid over the tile with the edge where the ground joins on both sides of a corner but not across it: a frame for
    /// each corner, clockwise from the north-east.
    pub corner: Option<&'static [Art]>,
    /// Other codes its edge joins as it does its own.
    pub joined: Vec<u8>,
}

impl Ground {
    /// The tile at (x, y), picked between the art's frames by where it is, as every run picks the same.
    pub(super) fn tile(&self, x: usize, y: usize, before: bool, after: bool) -> Art {
        match self.joins {
            Some(_) => {
                self.art[if !before {
                    0
                } else if !after {
                    2
                } else {
                    1
                }
                .min(self.art.len() - 1)]
            }
            None => self.still()[(x * 7 + y * 13) % self.still().len()],
        }
    }

    /// The frames cells pick between: all of them, or the first when they play in turn.
    pub(super) fn still(&self) -> &'static [Art] {
        if self.fps > 0.0 {
            &self.art[..1]
        } else {
            self.art
        }
    }

    /// The edge over a cell the same ground joins to the north, east, south and west as `joins` says; none within it.
    pub(super) fn edge_at(&self, joins: [bool; 4]) -> Option<Art> {
        let mask = (0..4).fold(0, |m, k| m | usize::from(joins[k]) << k);
        self.edge.filter(|_| mask != 15).map(|e| e[mask])
    }

    /// The corner pieces over a cell, given how it joins as `edge_at` takes it and whether it `joins_across` each corner,
    /// clockwise from the north-east.
    pub(super) fn corners_at(
        &self,
        joins: [bool; 4],
        joins_across: impl Fn(usize) -> bool,
    ) -> [Option<Art>; 4] {
        let pieces = self.edge.and(self.corner);
        std::array::from_fn(|k| {
            pieces
                .filter(|_| joins[k] && joins[(k + 1) % 4] && !joins_across(k))
                .map(|p| p[k])
        })
    }

    /// The crop's pieces as they stand in 3D: its `crop_3d`, else its `crop`; none without a crop.
    pub fn standing(&self) -> Option<Pieces> {
        self.crop.and(self.crop_3d.or(self.crop))
    }

    /// The crop's column on cell (x, y) in 3D, where `up` and `down` say whether the same ground lies north and south.
    pub fn stalk(&self, x: usize, y: usize, up: bool, down: bool) -> Option<Stalk> {
        self.standing()
            .map(|p| Stalk::of(p, [x, y], up, down, self.tall, self.sway))
    }
}

fn frames(name: &str) -> Option<&'static [Art]> {
    art::ALL
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, f)| *f)
        .or_else(|| crate::harvest::props::prop(name).map(|p| p.frames))
}

/// A number for a cell with no pattern across a field, the same in every run.
pub(super) fn scramble([x, y]: [usize; 2]) -> usize {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    (h ^ (h >> 12)) as usize
}

/// The piece of a crop on a cell: TOP at a run's north end, BOTTOM at its south end, MIDDLE between, each picking
/// between its frames by where the cell is; `up` and `down` say whether the same ground lies north and south.
pub fn crop_piece(pieces: (&[Art], &[Art], &[Art]), at: [usize; 2], up: bool, down: bool) -> Art {
    piece_of(pieces, at, 0, up, down)
}

/// A crop's piece on a cell, its frame picked by the scramble from `bits` up, a top's by other bits than the rest's.
fn piece_of(
    (top, middle, bottom): (&[Art], &[Art], &[Art]),
    at: [usize; 2],
    bits: u32,
    up: bool,
    down: bool,
) -> Art {
    let (frames, bits) = match (up, down) {
        (false, _) => (top, bits),
        (_, false) => (bottom, bits + 8),
        _ => (middle, bits + 8),
    };
    frames[pick(at, bits, frames.len())]
}

/// Which of `n` frames a cell shows: every other cell picks freely, and those between avoid their neighbours' picks
/// while there are frames enough.
pub(super) fn pick(at: [usize; 2], bits: u32, n: usize) -> usize {
    let free = |at| (scramble(at) >> bits) % n;
    let ([x, y], k) = (at, free(at));
    if (x + y).is_multiple_of(2) {
        return k;
    }
    let (left, above) = (x.wrapping_sub(1), y.wrapping_sub(1));
    let taken = [[left, y], [x + 1, y], [x, above], [x, y + 1]].map(free);
    (0..n)
        .map(|i| (k + i) % n)
        .find(|k| !taken.contains(k))
        .unwrap_or(k)
}

/// Reads `ground.txt`; errors name the line.
pub fn parse(text: &str) -> Result<Vec<Ground>, String> {
    parse_noting(text).map(|(g, _)| g)
}

/// The players' props `text`, a `ground.txt`, asks for that aren't loaded.
pub fn unloaded(text: &str) -> Vec<String> {
    parse_noting(text)
        .map(|(_, missing)| missing)
        .unwrap_or_default()
}

/// Reads `ground.txt`, and names each player's prop a tile or crop asks for that isn't loaded; the tile
/// is then dirt, or the game's own path for a path, and the crop is left off.
pub(super) fn parse_noting(text: &str) -> Result<(Vec<Ground>, Vec<String>), String> {
    let (mut out, mut missing): (Vec<Ground>, Vec<String>) = (Vec::new(), Vec::new());
    let (mut corners, mut edged): (Vec<(usize, u8)>, Vec<u8>) = (Vec::new(), Vec::new());
    // For each code, the line of a crop_3d it says and whether it says a crop.
    let mut said: Vec<(Option<usize>, bool)> = Vec::new();
    let mut waiting: Vec<u8> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(code) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let &[c] = code.as_bytes() else {
                return Err(format!(
                    "{n}: a ground's code is one character, not [{code}]"
                ));
            };
            if !c.is_ascii_graphic() || c == b'#' || c == b'[' {
                return Err(format!("{n}: [{code}] can't be a ground's code"));
            }
            if out.iter().any(|g| g.code == c) {
                return Err(format!("{n}: [{code}] appears twice"));
            }
            out.push(Ground {
                code: c,
                name: code.to_string(),
                art: &art::DIRT,
                joins: None,
                cell: Cell::Open,
                crop: None,
                crop_3d: None,
                sway: Sway::default(),
                tall: 1,
                slow: 0.0,
                blocks: false,
                fps: 0.0,
                edge: None,
                corner: None,
                joined: Vec::new(),
            });
            said.push((None, false));
            continue;
        }
        let line = line.split(" #").next().unwrap_or(line).trim();
        let Some(g) = out.last_mut() else {
            return Err(format!("{n}: a line before any [code]"));
        };
        let (key, value) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(k, v)| (k, v.trim()));
        if !LINES.iter().any(|l| l.key == key) {
            return Err(format!("{n}: {key} isn't something ground says"));
        }
        let art_of =
            |name: &str| frames(name).ok_or_else(|| format!("{n}: no sprite called {name}"));
        let mut pieces = |what: &str| -> Result<Option<Pieces>, String> {
            let words: Vec<&str> = value.split_whitespace().collect();
            let &[top, middle, bottom] = &words[..] else {
                return Err(format!("{n}: {what} is TOP MIDDLE BOTTOM, three sprites"));
            };
            let unloaded: Vec<String> = words
                .iter()
                .filter(|w| w.starts_with(crate::harvest::props::PREFIX) && frames(w).is_none())
                .map(|w| w.to_string())
                .collect();
            let got = if unloaded.is_empty() {
                Some((art_of(top)?, art_of(middle)?, art_of(bottom)?))
            } else {
                None
            };
            missing.extend(unloaded);
            Ok(got)
        };
        let at = said.len() - 1;
        match key {
            "name" => g.name = value.to_string(),
            "art"
                if value.starts_with(crate::harvest::props::PREFIX) && frames(value).is_none() =>
            {
                missing.push(value.to_string());
                waiting.push(g.code);
            }
            "art" => g.art = art_of(value)?,
            "edge" => {
                let (name, codes) = value
                    .split_once(char::is_whitespace)
                    .map_or((value, ""), |(a, c)| (a, c.trim()));
                if !codes.bytes().all(|c| c.is_ascii_graphic()) {
                    return Err(format!(
                        "{n}: edge is a sprite, then the codes it joins with no spaces between"
                    ));
                }
                g.joined = codes.bytes().collect();
                edged.push(g.code);
                if name.starts_with(crate::harvest::props::PREFIX) && frames(name).is_none() {
                    missing.push(name.to_string());
                    continue;
                }
                let e = art_of(name)?;
                if e.len() < 16 {
                    return Err(format!(
                        "{n}: an edge has 16 frames, one for each way its neighbours join"
                    ));
                }
                g.edge = Some(e);
            }
            "corner" => {
                if value.contains(char::is_whitespace) {
                    return Err(format!(
                        "{n}: corner is one sprite; it joins the codes its edge does"
                    ));
                }
                corners.push((n, g.code));
                if value.starts_with(crate::harvest::props::PREFIX) && frames(value).is_none() {
                    missing.push(value.to_string());
                    continue;
                }
                let c = art_of(value)?;
                if c.len() < 4 {
                    return Err(format!(
                        "{n}: a corner has 4 frames: north-east, south-east, south-west and north-west"
                    ));
                }
                g.corner = Some(c);
            }
            "blocks" => {
                g.blocks = match value {
                    "yes" => true,
                    "no" => false,
                    _ => return Err(format!("{n}: blocks is yes or no")),
                }
            }
            "fps" => {
                g.fps = value
                    .parse()
                    .ok()
                    .filter(|f| (0.0..=FPS_MAX).contains(f))
                    .ok_or_else(|| format!("{n}: fps is 0 to {FPS_MAX} frames a second"))?;
            }
            "joins" => {
                g.joins = Some(match value {
                    "across" => Joins::Across,
                    "down" => Joins::Down,
                    _ => return Err(format!("{n}: joins is across or down")),
                })
            }
            "cell" => {
                g.cell = match value {
                    "open" => Cell::Open,
                    "road" => Cell::Road,
                    "path" => Cell::Path,
                    "field" => Cell::Taken,
                    _ => return Err(format!("{n}: cell is open, road, path or field")),
                }
            }
            "crop" => {
                g.crop = pieces("crop")?;
                said[at].1 = true;
            }
            "crop_3d" => {
                g.crop_3d = pieces("crop_3d")?;
                said[at].0 = Some(n);
            }
            "tall" => {
                g.tall = value
                    .parse()
                    .ok()
                    .filter(|t| (1..=TALL_MAX).contains(t))
                    .ok_or_else(|| format!("{n}: tall is 1 to {TALL_MAX} cards"))?;
            }
            "slow" => {
                g.slow = value
                    .parse()
                    .ok()
                    .filter(|s| (0.0..=SLOW_MAX).contains(s))
                    .ok_or_else(|| format!("{n}: slow is 0 to {SLOW_MAX} of a walker's speed"))?;
            }
            "sway" => {
                let words: Vec<f32> = value
                    .split_whitespace()
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|_| format!("{n}: sway is DEGREES SECONDS"))?;
                let &[degrees, seconds] = &words[..] else {
                    return Err(format!("{n}: sway is DEGREES SECONDS"));
                };
                if !(0.0..=SWAY_MAX).contains(&degrees)
                    || !(SWAY_SECONDS[0]..=SWAY_SECONDS[1]).contains(&seconds)
                {
                    return Err(format!(
                        "{n}: sway leans 0 to {SWAY_MAX} degrees, once each {} to {} seconds",
                        SWAY_SECONDS[0], SWAY_SECONDS[1]
                    ));
                }
                g.sway = Sway { degrees, seconds };
            }
            _ => return Err(format!("{n}: nothing reads {key}")),
        }
    }
    if out.is_empty() {
        return Err("no ground".into());
    }
    if let Some((n, _)) = corners.iter().find(|(_, code)| !edged.contains(code)) {
        return Err(format!("{n}: corner needs an edge line beside it"));
    }
    if let Some(n) = said
        .iter()
        .find_map(|&(three, crop)| three.filter(|_| !crop))
    {
        return Err(format!("{n}: crop_3d needs a crop line beside it"));
    }
    for g in &mut out {
        let laid = matches!(g.cell, Cell::Road | Cell::Path);
        let code = g.code as char;
        if g.cell == Cell::Path && g.art.len() < 16 {
            if !waiting.contains(&g.code) {
                return Err(format!(
                    "[{code}] is a path, so its art has 16 frames, one for each way its neighbours join"
                ));
            }
            g.art = &art::PATH;
        }
        if g.blocks && laid {
            return Err(format!("[{code}] blocks, so it can't be a road or a path"));
        }
        if g.fps > 0.0 && (g.joins.is_some() || laid) {
            return Err(format!(
                "[{code}] has fps, so it can't be a road or a path or have a joins line"
            ));
        }
    }
    Ok((out, missing))
}

static GROUND: PerSet<RwLock<Option<&'static [Ground]>>> = PerSet::new();

/// The ground a map can paint: the farm in use's, else as an editor last set it, else `ground.txt`, read the first
/// time it's asked for.
pub fn ground() -> &'static [Ground] {
    if let Some(g) = super::farms::active_ground() {
        return g;
    }
    if let Some(g) = *GROUND
        .get_or_default()
        .read()
        .unwrap_or_else(|e| e.into_inner())
    {
        return g;
    }
    let (g, missing) = parse_noting(&crate::data::ground()).unwrap_or_else(|e| {
        crate::data::note(format!("ground.txt:{e}; using the game's own ground.txt"));
        let own = crate::harvest::built_in_table("ground.txt").unwrap_or_default();
        parse_noting(own).unwrap_or_else(|e| panic!("ground.txt:{e}"))
    });
    for name in missing {
        crate::data::note(format!(
            "ground.txt: no prop called {name}, so it is left off"
        ));
    }
    GROUND
        .get_or_default()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert(g.leak())
}

/// Replaces the ground maps paint with `text`, as an editor does once a mod's `ground.txt` changes or the props it
/// names load.
pub fn set(text: &str) -> Result<(), String> {
    let g = parse(text)?;
    *GROUND
        .get_or_default()
        .write()
        .unwrap_or_else(|e| e.into_inner()) = Some(g.leak());
    Ok(())
}

/// The ground a code paints, else the first kind.
pub fn of(code: u8) -> &'static Ground {
    let g = ground();
    g.iter().find(|k| k.code == code).unwrap_or(&g[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_reads_and_mistakes_name_their_line() {
        let g = ground();
        assert_eq!(
            g.iter().map(|k| k.code as char).collect::<String>(),
            ".,gspcvh="
        );
        assert_eq!(
            (of(b'v').joins, of(b'c').crop.map(|c| c.1)),
            (Some(Joins::Across), frames("CORN"))
        );
        assert_eq!(of(b'?').code, b'.', "an unknown code lays the first ground");
        assert!(
            parse("[ab]\n")
                .unwrap_err()
                .starts_with("1: a ground's code")
        );
        assert!(
            parse("[x]\nart NOPE")
                .unwrap_err()
                .starts_with("2: no sprite")
        );
        assert!(
            parse("[x]\ncell lava")
                .unwrap_err()
                .starts_with("2: cell is")
        );
        assert!(
            parse("[x]\nart DIRT\ncell path")
                .unwrap_err()
                .contains("16 frames")
        );
    }

    #[test]
    fn every_line_reads_as_offered() {
        for l in &LINES {
            let beside = match l.key {
                "crop_3d" => "crop CORN CORN CORN\n",
                "corner" => "edge PATH\n",
                _ => "",
            };
            for value in l.choices.iter().chain([&l.start]) {
                let art = if *value == "path" { "PATH" } else { "DIRT" };
                let text = format!("[x]\nart {art}\n{beside}{} {value}\n", l.key);
                assert!(parse(&text).is_ok(), "{text}{:?}", parse(&text).err());
            }
            let header = format!("\n#   {} ", l.key);
            assert!(
                crate::harvest::built_in_table("ground.txt")
                    .unwrap()
                    .contains(&header),
                "ground.txt's header leaves out {}",
                l.key
            );
        }
    }

    #[test]
    fn crop_3d_picks_the_pieces_that_stand_and_falls_back_to_crop() {
        let corn = of(b'c');
        assert_eq!(
            corn.crop.map(|c| c.1),
            frames("CORN"),
            "the map keeps the canopy"
        );
        assert_eq!(
            corn.standing().map(|c| (c.1, c.2)),
            frames("CORN_BOTTOM").map(|f| (f, f)),
            "3D stands whole stalks"
        );
        let plain = &parse("[x]\ncrop CORN_TOP CORN CORN_BOTTOM\n").unwrap()[0];
        assert_eq!(
            plain.standing(),
            plain.crop,
            "without crop_3d, 3D stands the crop"
        );
        assert_eq!(plain.sway, Sway::default());
        assert!(
            parse("[x]\ncrop_3d CORN_TOP CORN CORN_BOTTOM\n")
                .unwrap_err()
                .starts_with("2: crop_3d needs a crop")
        );
        assert!(
            parse("[x]\ncrop CORN_TOP CORN CORN_BOTTOM\ncrop_3d CORN NOPE CORN\n")
                .unwrap_err()
                .starts_with("3: no sprite called NOPE")
        );
        assert!(
            parse("[x]\ncrop_3d CORN CORN\n")
                .unwrap_err()
                .contains("crop_3d is TOP MIDDLE BOTTOM")
        );
        let wheat = "[w]\ncrop PROP_WHEAT_TOP PROP_WHEAT PROP_WHEAT_BOTTOM\ncrop_3d PROP_WHEAT_TOP PROP_STALK PROP_STALK\n";
        assert_eq!(
            parse_noting(wheat).unwrap().1.len(),
            6,
            "props not loaded yet read"
        );
        assert!(crate::harvest::check_table("ground.txt", wheat).is_ok());
        assert!(
            crate::harvest::check_own_table(
                "ground.txt",
                "[x]\ncrop CORN_TOP CORN CORN_BOTTOM\ncrop_3d CORN PROP_STALK CORN\n"
            )
            .unwrap_err()
            .contains("PROP_STALK")
        );
    }

    #[test]
    fn sway_reads_its_bounds_and_leans_no_further_by_time_and_place() {
        assert_eq!(
            parse("[x]\nsway 4 3.5\n").unwrap()[0].sway,
            Sway {
                degrees: 4.0,
                seconds: 3.5
            }
        );
        for bad in ["sway 4", "sway 31 2", "sway 4 0", "sway a b"] {
            assert!(
                parse(&format!("[x]\n{bad}\n"))
                    .unwrap_err()
                    .contains("sway"),
                "{bad}"
            );
        }
        assert_eq!(Sway::default().lean(12.3, 4, 5), 0.0, "no line, no sway");
        let s = Sway {
            degrees: 4.0,
            seconds: 3.5,
        };
        let most = (0..2000)
            .flat_map(|k| (0..8).map(move |x| s.lean(k as f32 * 0.037, x, 3).abs()))
            .fold(0.0, f32::max);
        assert!(
            most <= 4f32.to_radians() + 1e-6 && most > 2f32.to_radians(),
            "{most}"
        );
        assert_eq!(
            s.lean(7.25, 10, 4),
            s.lean(7.25, 10, 4),
            "the same time and cell lean alike"
        );
        assert!(
            (s.lean(7.25, 10, 4) - s.lean(7.25, 11, 4)).abs() > 1e-3,
            "neighbours lean at different moments"
        );
        assert!((s.lean(7.25, 10, 4) - s.lean(7.25, 10, 5)).abs() > 1e-3);
    }

    #[test]
    fn blocking_moving_and_edged_ground_reads_and_refuses_what_cannot_work() {
        let plain = &parse("[x]\n").unwrap()[0];
        assert_eq!((plain.blocks, plain.fps, plain.edge), (false, 0.0, None));
        let g = &parse("[x]\nart DIRT\nblocks yes\nfps 4\nedge PATH\n").unwrap()[0];
        assert!(g.blocks && g.fps == 4.0);
        assert_eq!(
            g.still(),
            &art::DIRT[..1],
            "its frames play, so cells don't pick"
        );
        assert_eq!(g.edge_at([true; 4]), None, "nothing within it");
        assert!(g.joined.is_empty());
        let g = &parse("[x]\nedge PATH ~w\n").unwrap()[0];
        assert!(g.edge.is_some() && g.joined == b"~w");
        assert_eq!(g.edge_at([true, false, false, true]), Some(art::PATH[9]));
        for (bad, says) in [
            ("blocks maybe", "2: blocks is yes or no"),
            ("fps -1", "2: fps is 0 to 60"),
            ("fps NaN", "2: fps is 0 to 60"),
            ("edge PATH ~ w", "2: edge is a sprite, then the codes"),
            ("edge DIRT", "2: an edge has 16 frames"),
            ("cell road\nblocks yes", "[x] blocks, so"),
            ("joins across\nfps 2", "[x] has fps, so"),
        ] {
            let e = parse(&format!("[x]\n{bad}\n")).unwrap_err();
            assert!(e.contains(says), "{bad}: {e}");
        }
    }

    #[test]
    fn corners_show_where_both_sides_join_but_not_the_ground_across() {
        let g = &parse("[x]\ncorner PATH\nedge PATH ~\n").unwrap()[0];
        let at = |joins, across: [bool; 4]| g.corners_at(joins, |k| across[k]);
        let all = [0, 1, 2, 3].map(|k| Some(art::PATH[k]));
        assert_eq!(at([true; 4], [false; 4]), all);
        assert_eq!(at([true; 4], [true; 4]), [None; 4], "the middle of a sea");
        for (k, piece) in all.into_iter().enumerate() {
            let mut only = [None; 4];
            only[k] = piece;
            assert_eq!(at([true; 4], std::array::from_fn(|c| c != k)), only);
            let mut sides = [false; 4];
            (sides[k], sides[(k + 1) % 4]) = (true, true);
            assert_eq!(at(sides, [false; 4]), only, "beside an edge");
            sides[k] = false;
            assert_eq!(at(sides, [false; 4]), [None; 4], "the edge closes it");
        }
        let plain = &parse("[x]\nedge PATH\n").unwrap()[0];
        assert_eq!(plain.corners_at([true; 4], |_| false), [None; 4]);

        for (bad, says) in [
            ("edge PATH\ncorner DIRT", "3: a corner has 4 frames"),
            ("edge PATH\ncorner NOPE", "3: no sprite called NOPE"),
            ("edge PATH ~\ncorner PATH ~", "3: corner is one sprite"),
            ("corner PATH", "2: corner needs an edge"),
            ("corner PATH\n[y]\nedge PATH", "2: corner needs an edge"),
        ] {
            let e = parse(&format!("[x]\n{bad}\n")).unwrap_err();
            assert!(e.contains(says), "{bad}: {e}");
        }
        for (lines, gone) in [
            ("edge PATH\ncorner PROP_GONE", "PROP_GONE"),
            ("edge PROP_GONE\ncorner PATH", "PROP_GONE"),
        ] {
            let (g, missing) = parse_noting(&format!("[x]\n{lines}\n")).unwrap();
            assert_eq!(missing, [gone]);
            assert_eq!(
                g[0].corners_at([true; 4], |_| false),
                [None; 4],
                "left off until its prop loads: {lines}"
            );
        }
    }

    #[test]
    fn slow_reads_its_bounds() {
        assert_eq!(parse("[x]\n").unwrap()[0].slow, 0.0);
        assert_eq!(parse("[x]\nslow 0.4\n").unwrap()[0].slow, 0.4);
        for bad in ["slow -0.1", "slow 1", "slow", "slow NaN"] {
            assert!(
                parse(&format!("[x]\n{bad}\n"))
                    .unwrap_err()
                    .contains("slow is 0 to 0.9"),
                "{bad}"
            );
        }
    }

    #[test]
    fn tall_reads_its_bounds_and_stacks_stalks_under_the_tops_frame() {
        assert_eq!(
            parse("[x]\n").unwrap()[0].tall,
            1,
            "without the line, one card"
        );
        assert_eq!(parse("[x]\ntall 6\n").unwrap()[0].tall, 6);
        for bad in ["tall 0", "tall 7", "tall", "tall 2.5"] {
            assert!(
                parse(&format!("[x]\n{bad}\n"))
                    .unwrap_err()
                    .contains("tall is 1 to 6"),
                "{bad}"
            );
        }
        let corn = of(b'c');
        assert_eq!(corn.tall, 3);
        let cap = crop_piece(corn.standing().unwrap(), [4, 9], false, true);
        for (up, down) in [(true, true), (false, true), (true, false), (false, false)] {
            let cards: Vec<_> = corn.stalk(4, 9, up, down).unwrap().cards().collect();
            assert_eq!(
                [cards[0], cards[1]].map(art::name),
                ["CORN_BOTTOM"; 2],
                "stalks, not tops, at the north end too"
            );
            assert_eq!(cards[2..], [cap], "under the cell's cap");
            let flat = corn.crop.unwrap();
            assert_eq!(
                Stalk::of(flat, [4, 9], up, down, 1, Sway::default())
                    .cards()
                    .collect::<Vec<_>>(),
                [crop_piece(flat, [4, 9], up, down)],
                "one card is the piece its place picks"
            );
        }
    }

    #[test]
    fn each_piece_mixes_its_frames_by_place_and_one_of_one_frame_never_changes() {
        let (many, one) = (&art::DEAD_TREE[..], &[art::BARRIER][..]);
        let laid = |up, down| {
            (0..12)
                .flat_map(|y| (0..12).map(move |x| [x, y]))
                .map(|at| crop_piece((many, many, one), at, up, down))
                .collect::<Vec<_>>()
        };
        for (up, down) in [(false, true), (true, true)] {
            let field = laid(up, down);
            assert_eq!(field, laid(up, down), "the same field each time");
            for f in many {
                let n = field.iter().filter(|a| *a == f).count();
                assert!((24..72).contains(&n), "{n} of 144 cells");
            }
            for step in [1, 12] {
                let same = field
                    .iter()
                    .zip(&field[step..])
                    .filter(|(a, b)| a == b)
                    .count();
                assert!(same < 80, "no pattern {step} on: {same}");
            }
        }
        assert!(laid(true, false).iter().all(|a| *a == one[0]));
    }

    #[test]
    fn neighbours_never_share_a_frame_where_there_are_enough() {
        for (bits, y) in [0, 8, 16]
            .into_iter()
            .flat_map(|b| (0..40).map(move |y| (b, y)))
        {
            for x in 0..40 {
                let k = pick([x, y], bits, 6);
                assert_ne!(k, pick([x + 1, y], bits, 6), "{x} {y}");
                assert_ne!(k, pick([x, y + 1], bits, 6), "{x} {y}");
                assert!(pick([x, y], bits, 2) < 2 && pick([x, y], bits, 1) == 0);
            }
        }
    }

    #[test]
    fn a_tall_stalk_bends_as_one_without_seams_and_alike_each_time() {
        let corn = of(b'c');
        let stalk = Stalk {
            sway: Sway {
                degrees: 30.0,
                seconds: 2.0,
            },
            ..corn.stalk(7, 3, true, true).unwrap()
        };
        // Stalks with 7 clear rows under their picture, as CORN_BOTTOM has, and a cap with 1 over.
        let ends = |a: Art| {
            if art::name(a) == "CORN_BOTTOM" {
                [7.0, 0.0]
            } else {
                [0.0, 1.0]
            }
        };
        for k in 0..200 {
            let t = k as f32 * 0.073;
            let cards: Vec<_> = stalk.bend(t, 7, 3, ends).collect();
            assert_eq!(cards.len(), 3);
            // Where a card's picture starts and ends: height, and how far east, at its clear rows under and over.
            let at = |&(a, base, east, lean): &(Art, f32, f32, f32), row: f32| {
                (base + row, east + lean * row / a.h())
            };
            let [under, _] = ends(cards[0].0);
            assert!(
                at(&cards[0], under).0.abs() < 1e-5 && at(&cards[0], under).1.abs() < 1e-5,
                "its picture planted at the ground"
            );
            for w in cards.windows(2) {
                let [_, over] = ends(w[0].0);
                let (top, next) = (at(&w[0], w[0].0.h() - over), at(&w[1], ends(w[1].0)[0]));
                assert!(
                    (top.0 - next.0).abs() < 1e-4 && (top.1 - next.1).abs() < 1e-4,
                    "a picture's top meets the next one's bottom at {t}: {top:?} {next:?}"
                );
            }
            let leans: Vec<f32> = cards.iter().map(|c| (c.3 / c.0.h()).abs()).collect();
            assert!(
                leans[0] <= leans[1] + 1e-6 && leans[1] <= leans[2] + 1e-6,
                "higher cards lean more: {leans:?}"
            );
            let tip = at(&cards[2], cards[2].0.h() - 1.0);
            assert!(
                (tip.1 - fm::tan(stalk.sway.lean(t, 7, 3)) * tip.0).abs() < 1e-3,
                "the tip leans by the sway's angle"
            );
            assert_eq!(
                cards,
                stalk.bend(t, 7, 3, ends).collect::<Vec<_>>(),
                "the same time and cell bend alike"
            );
        }
        let still = Stalk {
            sway: Sway::default(),
            ..stalk
        };
        assert!(
            still
                .bend(3.0, 7, 3, ends)
                .all(|c| c.2 == 0.0 && c.3 == 0.0),
            "no sway, upright"
        );
    }

    #[test]
    fn a_crop_of_props_reads_before_they_load_and_only_a_mod_names_them() {
        let wheat = "[w]\nname Wheat\nart SOIL\ncell field\ncrop PROP_WHEAT_TOP PROP_WHEAT PROP_WHEAT_BOTTOM\n";
        let (g, missing) = parse_noting(wheat).unwrap();
        assert!(g[0].crop.is_none(), "left off until its props load");
        let (tile, gone) = parse_noting("[w]\nart PROP_NOT_LOADED\n").unwrap();
        assert_eq!(gone, ["PROP_NOT_LOADED"]);
        assert_eq!(tile[0].art, &art::DIRT, "dirt until its prop loads");
        let (path, gone) = parse_noting("[w]\nart PROP_NOT_LOADED\ncell path\n").unwrap();
        assert_eq!(gone, ["PROP_NOT_LOADED"]);
        assert_eq!(
            path[0].art,
            &art::PATH,
            "the game's path until its prop loads"
        );
        assert_eq!(
            missing,
            ["PROP_WHEAT_TOP", "PROP_WHEAT", "PROP_WHEAT_BOTTOM"]
        );
        assert!(crate::harvest::check_table("ground.txt", wheat).is_ok());
        assert!(
            crate::harvest::check_own_table("ground.txt", wheat)
                .unwrap_err()
                .contains("no sprite called PROP_WHEAT_TOP in art.txt")
        );
        assert!(
            parse("[w]\ncrop WHEAT CORN CORN_BOTTOM")
                .unwrap_err()
                .starts_with("2: no sprite called WHEAT")
        );
    }
}
