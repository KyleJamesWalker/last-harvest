//! A sprite being edited: its frames as plain RGBA pixels, loaded from the packed texture or a saved folder.

#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

use last_harvest_game::art::{self, ATLAS_W, Art};
use last_harvest_game::detail::Detail;
use last_harvest_game::paint::{self, Paint};
use last_harvest_game::worn::{self, Worn};
use last_harvest_game::{Depth, Outline, Stand, Style, alpha};

pub type Rgba = [u8; 4];
pub const CLEAR: Rgba = [0, 0, 0, 0];

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
    pub px: Vec<Rgba>,
}

impl Frame {
    pub fn blank(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            px: vec![CLEAR; w * h],
        }
    }

    pub fn from_art(a: Art) -> Self {
        let [x, y, w, h] = a.rect().map(|v| v as usize);
        let px = (0..h)
            .flat_map(|row| (0..w).map(move |col| ((y + row) * ATLAS_W as usize + x + col) * 4))
            .map(|i| {
                let p = art::pixels();
                [p[i], p[i + 1], p[i + 2], p[i + 3]]
            })
            .collect();
        Self { w, h, px }
    }

    pub fn get(&self, x: i32, y: i32) -> Option<Rgba> {
        self.inside(x, y)
            .then(|| self.px[y as usize * self.w + x as usize])
    }

    pub fn set(&mut self, x: i32, y: i32, c: Rgba) {
        if self.inside(x, y) {
            self.px[y as usize * self.w + x as usize] = c;
        }
    }

    fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h
    }

    /// Paints every pixel joined to (x, y) through pixels of its color.
    pub fn fill(&mut self, x: i32, y: i32, c: Rgba) {
        let Some(target) = self.get(x, y) else { return };
        if target == c {
            return;
        }
        let mut stack = vec![(x, y)];
        while let Some((x, y)) = stack.pop() {
            if self.get(x, y) == Some(target) {
                self.set(x, y, c);
                stack.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
            }
        }
    }

    /// This frame repainted in coat `k` of `paint`.
    pub fn in_coat(&self, paint: &Paint, k: usize) -> Self {
        let mut bytes = self.px.concat();
        paint.repaint(k, &mut bytes);
        Self {
            px: bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| [p[0], p[1], p[2], p[3]])
                .collect(),
            ..self.clone()
        }
    }

    /// The same with `h` rows: its last row repeated, or those past it dropped.
    pub fn with_rows(&self, h: usize) -> Self {
        let mut px = self.px.clone();
        px.resize_with(self.w * h, || CLEAR);
        for i in self.px.len()..px.len() {
            px[i] = px[i - self.w];
        }
        Self { h, px, w: self.w }
    }

    /// Left to right reversed, as a view from the opposite side sees it.
    pub fn mirrored(&self) -> Self {
        Self {
            px: self
                .px
                .chunks(self.w)
                .flat_map(|row| row.iter().rev().copied())
                .collect(),
            ..self.clone()
        }
    }

    /// What frame `front` shows from behind with this for its back, as the game draws it.
    pub fn seen_behind(&self, front: &Frame) -> Self {
        let px =
            last_harvest_game::back::seen(front.px.as_flattened(), self.px.as_flattened(), front.w);
        Self {
            px: px.as_chunks::<4>().0.to_vec(),
            ..front.clone()
        }
    }

    /// The frame drawn at detail `to` instead of `from`: each pixel copied into a block going up, and each block read as
    /// its most common opaque pixel going down, clear where it has none.
    pub fn redetailed(&self, from: Detail, to: Detail) -> Self {
        let (from, to) = (usize::from(from.texels), usize::from(to.texels));
        if to >= from {
            let k = to / from;
            let px = (0..self.h * k)
                .flat_map(|y| (0..self.w * k).map(move |x| (x / k, y / k)))
                .map(|(x, y)| self.px[y * self.w + x])
                .collect();
            return Self {
                w: self.w * k,
                h: self.h * k,
                px,
            };
        }
        let k = from / to;
        let (w, h) = (self.w.div_ceil(k), self.h.div_ceil(k));
        let block = |bx: usize, by: usize| {
            let opaque: Vec<Rgba> = (0..k * k)
                .map(|i| (bx * k + i % k, by * k + i / k))
                .filter(|&(x, y)| x < self.w && y < self.h)
                .map(|(x, y)| self.px[y * self.w + x])
                .filter(|p| p[3] > 0)
                .collect();
            opaque
                .iter()
                .max_by_key(|p| opaque.iter().filter(|q| q == p).count())
                .copied()
                .unwrap_or(CLEAR)
        };
        Self {
            w,
            h,
            px: (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .map(|(x, y)| block(x, y))
                .collect(),
        }
    }

    /// The `d`-pixel blocks, by column and row, that are only partly filled: a carving fills the
    /// whole block.
    pub fn partial_blocks(&self, d: usize) -> Vec<(usize, usize)> {
        let d = d.max(1);
        let (bw, bh) = (self.w.div_ceil(d), self.h.div_ceil(d));
        (0..bh)
            .flat_map(|by| (0..bw).map(move |bx| (bx, by)))
            .filter(|&(bx, by)| {
                let px = (0..d * d)
                    .map(|i| (bx * d + i % d, by * d + i / d))
                    .filter(|&(x, y)| x < self.w && y < self.h);
                let (filled, all) = px.fold((0, 0), |(f, a), (x, y)| {
                    (f + (self.px[y * self.w + x][3] > 0) as usize, a + 1)
                });
                filled > 0 && filled < all
            })
            .collect()
    }

    /// How many `d`-pixel blocks it is across and down, and which hold any pixel, row by row.
    fn filled_blocks(&self, d: usize) -> (usize, usize, Vec<bool>) {
        let d = d.max(1);
        let (bw, bh) = (self.w.div_ceil(d), self.h.div_ceil(d));
        let mut on = vec![false; bw * bh];
        for (i, _) in self.px.iter().enumerate().filter(|(_, p)| p[3] > 0) {
            on[i / self.w / d * bw + i % self.w / d] = true;
        }
        (bw, bh, on)
    }

    /// A new size, keeping the pixels anchored at the bottom center, where a sprite meets the ground.
    pub fn resized(&self, w: usize, h: usize) -> Self {
        let mut out = Self::blank(w, h);
        let dx = (w as i32 - self.w as i32) / 2;
        let dy = h as i32 - self.h as i32;
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                out.set(x + dx, y + dy, self.px[y as usize * self.w + x as usize]);
            }
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sprite {
    pub name: String,
    pub frames: Vec<Frame>,
    /// Drawings of it from the south and from the east, for carving it into a solid.
    pub views: Option<[Frame; 2]>,
    /// Its outline from above, for carving, when the sprite's own outline isn't it.
    pub footprint: Option<Frame>,
    /// The colors a carving's top takes in place of the sprite's, as big as the sprite; clear leaves the sprite's.
    pub roof: Option<Frame>,
    /// Drawings from the north and the west that color those sides in place of the south and east views; clear
    /// leaves theirs.
    pub north: Option<Frame>,
    pub west: Option<Frame>,
    /// Its Top strip, which colors a figure's or prop's depth in the 3D view, its front row first; a clear pixel leaves
    /// that column's own.
    pub top: Option<Frame>,
    /// What each frame shows from behind standing as a prop, drawn as seen from there; a clear pixel shows the frame's
    /// own, mirrored, and so does a frame past the last.
    pub backs: Vec<Option<Frame>>,
    /// An enemy card's `enemies.txt` section, when this is one of a card's parts.
    pub card: Option<String>,
    /// Colors the 3D view leaves out, where the 2D view keeps them.
    pub clear_in_3d: Vec<Rgba>,
    /// Its colors that are paint, and the coats each frame comes in.
    pub paint: Paint,
    /// Where each frame wears a ready grenade, the last carrying on; empty where the game picks.
    pub worn: Vec<Worn>,
    /// How finely its pictures are drawn.
    pub detail: Detail,
    /// How opaque each frame draws, the last carrying on, as `alpha::parse` reads it; empty for opaque.
    pub alpha: Vec<f32>,
    /// How its depth and outline draw in the 3D view; a card or prop keeps its own in its text.
    pub style: Style,
}

impl Sprite {
    /// A sprite of `frames` with nothing else set.
    pub fn of_frames(name: &str, frames: Vec<Frame>) -> Self {
        Self {
            name: name.into(),
            frames,
            views: None,
            footprint: None,
            roof: None,
            north: None,
            west: None,
            top: None,
            backs: Vec::new(),
            card: None,
            clear_in_3d: Vec::new(),
            paint: Paint::default(),
            worn: Vec::new(),
            detail: Detail::PLAIN,
            alpha: Vec::new(),
            style: Style::default(),
        }
    }

    /// The blocks of a carving's south view, east view and outline from above that the other two cut away.
    pub fn cut_blocks(&self) -> [Vec<(usize, usize)>; 3] {
        let Some([south, east]) = &self.views else {
            return Default::default();
        };
        let block = usize::from(self.detail.block());
        let Some(outline) = self.footprint.as_ref().or(self.frames.first()) else {
            return Default::default();
        };
        let (w, h, front) = south.filled_blocks(block);
        let (d, eh, side) = east.filled_blocks(block);
        let (ow, od, floor) = outline.filled_blocks(block);
        if (ow, od, eh) != (w, d, h) {
            return Default::default();
        }
        // Seen from the east, south is on the left.
        let on_floor = |x: usize, z: usize| floor[z * w + x];
        let in_side = |z: usize, r: usize| side[r * d + d - 1 - z];
        let in_front = |x: usize, r: usize| front[r * w + x];
        let cut = |across: usize, down: usize, lost: &dyn Fn(usize, usize) -> bool| {
            (0..across * down)
                .map(|i| (i % across, i / across))
                .filter(|&(x, y)| lost(x, y))
                .collect::<Vec<_>>()
        };
        [
            cut(w, h, &|x, r| {
                in_front(x, r) && !(0..d).any(|z| on_floor(x, z) && in_side(z, r))
            }),
            cut(d, h, &|c, r| {
                in_side(d - 1 - c, r) && !(0..w).any(|x| on_floor(x, d - 1 - c) && in_front(x, r))
            }),
            cut(w, d, &|x, z| {
                on_floor(x, z) && !(0..h).any(|r| in_front(x, r) && in_side(z, r))
            }),
        ]
    }
}

pub const FOOTPRINT_FILE: &str = "footprint.png";
pub const ROOF_FILE: &str = "roof.png";
pub const NORTH_FILE: &str = "north.png";
pub const WEST_FILE: &str = "west.png";
pub const CARD_FILE: &str = "enemy.txt";
/// The colors a sprite clears in 3D, one hex color a line.
pub const CLEAR_FILE: &str = "clear.txt";
/// Where a figure's frames wear a ready grenade, as `worn::parse` reads it.
pub const WORN_FILE: &str = "grenade.txt";
/// How opaque a sprite's frames draw, as `alpha::parse` reads it.
pub const ALPHA_FILE: &str = "alpha.txt";
pub use last_harvest_pack::card::Kind as CardKind;
pub use last_harvest_pack::{DEPTH_FILE, DETAIL_FILE, OUTLINE_FILE, TOP_FILE};
pub use last_harvest_pack::{back_file, back_of};

/// A card lists as nine sprites, a player's last three shooting where an enemy's attack: `CARD_<ID>_FRONT` and so on, or
/// `PLAYER_CARD_<ID>_FRONT`, each a row of the card's sheet.
pub const CARD_PREFIX: &str = "CARD_";
pub const PLAYER_CARD_PREFIX: &str = "PLAYER_CARD_";
pub const PLAYER_SECTION: &str = "Players";
pub const CARD_PARTS: [&str; 9] = [
    "FRONT", "SIDE", "BACK", "FLASH", "HURT", "DEAD", "ATKFRONT", "ATKSIDE", "ATKBACK",
];
pub const PLAYER_CARD_PARTS: [&str; 9] = [
    "FRONT",
    "SIDE",
    "BACK",
    "FLASH",
    "HURT",
    "DEAD",
    "SHOOTFRONT",
    "SHOOTSIDE",
    "SHOOTBACK",
];
/// The first attack or shooting row, and how many rows a card without them has.
pub const CARD_ATTACK: usize = 6;
pub const CARD_PART_FRAMES: usize = 3;
pub const CARD_SECTION: &str = "Zombies";

fn prefix(kind: CardKind) -> &'static str {
    match kind {
        CardKind::Enemy => CARD_PREFIX,
        CardKind::Player => PLAYER_CARD_PREFIX,
    }
}

/// The kind of card a name's prefix says, and the rest of the name after it.
fn split_kind(name: &str) -> Option<(CardKind, &str)> {
    let rest = |kind| name.strip_prefix(prefix(kind)).map(|r| (kind, r));
    rest(CardKind::Player).or_else(|| rest(CardKind::Enemy))
}

/// The parts a card of `kind` has, a row of its sheet each.
pub fn card_parts(kind: CardKind) -> &'static [&'static str] {
    match kind {
        CardKind::Enemy => &CARD_PARTS,
        CardKind::Player => &PLAYER_CARD_PARTS,
    }
}

/// The most frames a walking, attack or shooting part of a card of `kind` can have.
pub fn card_walk_most(kind: CardKind) -> usize {
    match kind {
        CardKind::Enemy => last_harvest_game::MAX_WALK,
        CardKind::Player => last_harvest_game::MAX_PLAYER_WALK,
    }
}

/// The card a sprite name is a part of and the part's row, such as `ghoul` and 1 for `CARD_GHOUL_SIDE`.
pub fn card_part(name: &str) -> Option<(String, usize)> {
    let (kind, rest) = split_kind(name)?;
    let (id, part) = rest.rsplit_once('_')?;
    let row = card_parts(kind).iter().position(|p| *p == part)?;
    (!id.is_empty()).then(|| (id.to_ascii_lowercase(), row))
}

/// Which kind of card a sprite name is a part of.
pub fn card_kind(name: &str) -> Option<CardKind> {
    card_part(name).and(split_kind(name)).map(|(kind, _)| kind)
}

pub fn card_id(name: &str) -> Option<String> {
    card_part(name).map(|(id, _)| id)
}

/// The card a name typed for New or Copy asks for: `CARD_GHOUL` or `PLAYER_CARD_JO`, or one of their parts.
pub fn card_wanted(name: &str) -> Option<(CardKind, String)> {
    if let (Some(kind), Some(id)) = (card_kind(name), card_id(name)) {
        return Some((kind, id));
    }
    split_kind(name)
        .filter(|(_, id)| !id.is_empty())
        .map(|(kind, id)| (kind, id.to_ascii_lowercase()))
}

/// The part names an enemy card id lists under, when the id is one a sprite name can carry.
pub fn card_names(id: &str) -> Option<Vec<String>> {
    card_names_of(CardKind::Enemy, id)
}

/// The part names a card of `kind` lists under, when the id is one a sprite name can carry.
pub fn card_names_of(kind: CardKind, id: &str) -> Option<Vec<String>> {
    let names: Vec<String> = card_parts(kind)
        .iter()
        .map(|p| format!("{}{}_{p}", prefix(kind), id.to_ascii_uppercase()))
        .collect();
    (!id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && names.iter().all(|n| valid_name(n)))
    .then_some(names)
}

/// A new card's 18 frames: a plain 16x16 figure to paint over, walking front, side and back with its legs taking
/// turns, then blank flash, hurt and dead frames, which the game draws from the walk.
pub fn card_template() -> Vec<Frame> {
    const OUTLINE: Rgba = [28, 28, 34, 255];
    const HEAD: Rgba = [168, 168, 160, 255];
    const BODY: Rgba = [120, 120, 128, 255];
    const LEGS: Rgba = [84, 84, 96, 255];
    const EYE: Rgba = [40, 40, 48, 255];
    let figure = |facing: usize, step: usize| {
        let mut f = Frame::blank(16, 16);
        let mut fill = |x0: i32, y0: i32, x1: i32, y1: i32, c: Rgba| {
            (y0..=y1).for_each(|y| (x0..=x1).for_each(|x| f.set(x, y, c)))
        };
        let side = facing == 1;
        let (hx0, hx1) = if side { (6, 10) } else { (5, 10) };
        fill(hx0 - 1, 0, hx1 + 1, 6, OUTLINE);
        fill(hx0, 1, hx1, 5, HEAD);
        let (bx0, bx1) = if side { (5, 10) } else { (3, 12) };
        fill(bx0 - 1, 6, bx1 + 1, 11, OUTLINE);
        fill(bx0, 7, bx1, 10, BODY);
        let legs = if side {
            [(6, 7), (8, 9)]
        } else {
            [(5, 7), (8, 10)]
        };
        for (i, (l0, l1)) in legs.into_iter().enumerate() {
            let bottom = if step == i + 1 { 14 } else { 15 };
            fill(l0 - 1, 11, l1 + 1, bottom, OUTLINE);
            fill(l0, 11, l1, bottom - 1, LEGS);
        }
        match facing {
            0 => [6, 9].into_iter().for_each(|x| f.set(x, 3, EYE)),
            1 => f.set(9, 3, EYE),
            _ => {}
        }
        f
    };
    let walk = (0..9).map(|k| figure(k / 3, k % 3));
    walk.chain((0..9).map(|_| Frame::blank(16, 16))).collect()
}

/// What frame `i` of a part in `row` of a card of `kind` shows.
pub fn card_frame_name(kind: CardKind, row: usize, i: usize) -> String {
    let facing = ["Facing front", "Facing side", "Facing back"];
    if row < 3 {
        format!("Walking, step {}", i + 1)
    } else if row >= CARD_ATTACK && kind == CardKind::Player {
        format!("Shooting, step {}", i + 1)
    } else if row >= CARD_ATTACK {
        format!("Attacking, frame {}", i + 1)
    } else {
        facing.get(i).unwrap_or(&"").to_string()
    }
}

/// One row of a Top strip as the 3D view colors a sprite's top without one: each column's first solid pixel, or the
/// nearest below it that isn't outline-dark. `d` is its detail. A `deep` sprite, a prop, looks farther down.
pub fn top_strip(f: &Frame, d: Detail, deep: bool) -> Frame {
    let mut strip = Frame::blank(f.w, 1);
    let far = i32::from(d.texels) * if deep { 4 } else { 2 };
    let dark = |p: &Rgba| p[0] as u32 + p[1] as u32 + p[2] as u32 <= 40;
    for x in 0..f.w as i32 {
        let solid = |y: i32| f.get(x, y).filter(|p| p[3] > 0);
        let Some(y) = (0..f.h as i32).find(|&y| solid(y).is_some()) else {
            continue;
        };
        let lit = (y..y + far).filter_map(solid).find(|p| !dark(p));
        strip.set(x, 0, lit.or(solid(y)).unwrap_or(CLEAR));
    }
    strip
}

pub const VIEW_FILES: [&str; 2] = ["south.png", "east.png"];

impl Frame {
    /// The color seen walking in from (x, y) by (dx, dy): the first opaque pixel past the dark outline,
    /// or the outline itself when nothing else is there.
    fn first(&self, (mut x, mut y): (i32, i32), (dx, dy): (i32, i32)) -> Option<Rgba> {
        let dark = |c: Rgba| c[0] as u32 + c[1] as u32 + c[2] as u32 <= 60;
        let mut outline = None;
        while let Some(c) = self.get(x, y) {
            if c[3] > 0 {
                if !dark(c) {
                    return Some(c);
                }
                outline = outline.or(Some(c));
            }
            (x, y) = (x + dx, y + dy);
        }
        outline
    }
}

/// Plain views of a block as tall as `height`, colored by the top view's edges, to carve a shape out of.
pub fn block_views(top: &Frame, height: usize) -> [Frame; 2] {
    let (w, d) = (top.w as i32, top.h as i32);
    let mut south = Frame::blank(top.w, height);
    for x in 0..w {
        if let Some(c) = top.first((x, d - 1), (0, -1)) {
            (0..height as i32).for_each(|y| south.set(x, y, c));
        }
    }
    // Seen from the east, south is on the left.
    let mut east = Frame::blank(top.h, height);
    for c in 0..d {
        if let Some(col) = top.first((w - 1, d - 1 - c), (-1, 0)) {
            (0..height as i32).for_each(|y| east.set(c, y, col));
        }
    }
    [south, east]
}

#[cfg(not(target_arch = "wasm32"))]
/// Where saved sprites live; the game's build packs them in place of, or beside, art.txt's placeholders.
pub fn folder() -> PathBuf {
    std::env::var_os("LAST_HARVEST_SPRITES")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/private/sprites")
        })
}

/// A name the build can turn into a constant: a capital letter, then capitals, digits and underscores.
/// The list heading for a sprite: the comment line that opens its group in the catalog, up to its first
/// `,` `:` or `;`. A sprite the catalog doesn't name is a new one.
pub fn section(name: &str) -> &'static str {
    if name.starts_with(MAP_PREFIX) {
        return MAP_SECTION;
    }
    if name == RECORDER || name.starts_with(SOUND_PREFIX) {
        return SOUND_SECTION;
    }
    if name.starts_with(TAKE_PREFIX) {
        return TAKE_SECTION;
    }
    if let Some(rest) = name.strip_prefix(DATA_PREFIX) {
        return match rest.split('_').next() {
            Some("TUNING") if is_difficulty(rest) => DIFFICULTY_SECTION,
            Some("TUNING") => "Data/tuning",
            Some("PROPS") => "Data/props",
            Some("EFFECTS") => "Data/effects",
            Some("GROUND") => "Data/ground",
            Some("FARM") => "Data/random farm",
            Some("FARMS") => "Data/farms",
            Some("POWERUPS") => "Data/powerups",
            Some("ENEMIES") => "Data/enemies",
            Some("STRINGS") => "Data/strings",
            _ => "Data",
        };
    }
    if name.starts_with(last_harvest_game::map_sky::OWN) {
        return section("SKY_SUN");
    }
    if name.starts_with(last_harvest_game::PROP_PREFIX) {
        return PROP_SECTION;
    }
    match card_kind(name) {
        Some(CardKind::Enemy) => return CARD_SECTION,
        Some(CardKind::Player) => return PLAYER_SECTION,
        None => {}
    }
    static SECTIONS: std::sync::OnceLock<Vec<(String, String)>> = std::sync::OnceLock::new();
    let sections = SECTIONS.get_or_init(|| sections_of(include_str!("../../game/art.txt")));
    sections
        .iter()
        .find(|(n, _)| n == name)
        .map_or(NEW_SECTION, |(_, s)| s.as_str())
}

/// The headings a section lists under, outermost first: `Data/tuning` is under `Data`, then `Data/tuning`.
pub fn section_path(section: &'static str) -> impl Iterator<Item = &'static str> {
    section
        .match_indices('/')
        .map(move |(i, _)| &section[..i])
        .chain(std::iter::once(section))
}

/// Whether `section` lists under the heading `path`.
pub fn within(section: &str, path: &str) -> bool {
    section
        .strip_prefix(path)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub const NEW_SECTION: &str = "New sprites";
/// `tuning.txt`'s difficulties list on their own page, apart from its base numbers.
pub const DIFFICULTY_SECTION: &str = "Data/difficulty";

/// Whether a `DATA_` name past its prefix, such as `TUNING_BRUTAL`, is one of `tuning.txt`'s difficulties.
fn is_difficulty(rest: &str) -> bool {
    let section = rest.strip_prefix("TUNING_").unwrap_or("");
    !section.is_empty()
        && !last_harvest_game::tuning::KEYS
            .iter()
            .any(|(s, _)| s.eq_ignore_ascii_case(section))
}
/// A hand-made map lists as `MAP_<ID>` under Maps.
pub const MAP_PREFIX: &str = "MAP_";
pub const MAP_SECTION: &str = "Maps";
/// A section of one of the game's data files lists as `DATA_<FILE>_<SECTION>`, under a heading for its file.
pub const DATA_PREFIX: &str = "DATA_";
/// Where a prop lists, unless a data file draws it as something else.
pub const PROP_SECTION: &str = "Buildings and props";
/// The data files that name sprites, with where a prop one names lists.
pub const PROP_USES: [(&str, &str); 3] = [
    ("ground.txt", "Ground"),
    ("powerups.txt", "Icons"),
    ("effects.txt", "Weapons and shots"),
];
/// A sound lists as `SOUND_<NAME>` under Sounds, after the recorder, and a take as `TAKE_<ID>` under Sounds/takes.
pub const SOUND_PREFIX: &str = "SOUND_";
pub const TAKE_PREFIX: &str = "TAKE_";
pub const RECORDER: &str = "SOUNDS";
pub const SOUND_SECTION: &str = "Sounds";
pub const TAKE_SECTION: &str = "Sounds/takes";

/// Each sprite's heading in catalog text: a comment opens a group when a blank line comes before it and a
/// sprite right after it.
fn sections_of(text: &str) -> Vec<(String, String)> {
    let (mut out, mut heading, mut gap, mut pending) =
        (Vec::new(), String::new(), true, None::<String>);
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            (gap, pending) = (true, None);
        } else if let Some(c) = line.strip_prefix('#') {
            if gap {
                pending = Some(
                    c.split([',', ':', ';'])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_string(),
                );
            }
            gap = false;
        } else {
            if let Some(h) = pending.take() {
                heading = h;
            }
            gap = false;
            if let Some(name) = line.split_whitespace().next() {
                out.push((name.to_string(), heading.clone()));
            }
        }
    }
    out
}

/// A color as `#5A6E3C`.
pub fn hex(c: Rgba) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// An opaque color from `#5A6E3C`, the `#` optional.
pub fn parse_hex(text: &str) -> Option<Rgba> {
    let t = text.trim().trim_start_matches('#');
    let byte = |i: usize| t.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    (t.len() == 6).then_some(())?;
    Some([byte(0)?, byte(2)?, byte(4)?, 255])
}

pub fn valid_name(n: &str) -> bool {
    n.starts_with(|c: char| c.is_ascii_uppercase())
        && n.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

#[cfg(not(target_arch = "wasm32"))]
/// Every sprite to choose from: the packed catalog, then new ones saved on disk, with whether each has a saved copy.
pub fn catalog(dir: &Path) -> Vec<(String, bool)> {
    let saved = |n: &str| dir.join(n).join("0.png").exists();
    let mut names: Vec<(String, bool)> = art::ALL
        .iter()
        .filter(|(n, _)| *n != "SCRATCH")
        .map(|(n, _)| (n.to_string(), saved(n)))
        .collect();
    let mut extra: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| valid_name(n) && saved(n) && !names.iter().any(|(m, _)| m == n))
        .collect();
    extra.sort();
    names.extend(extra.into_iter().map(|n| (n, true)));
    names
}

impl Sprite {
    /// The saved copy if there is one, else the packed frames.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn load(dir: &Path, name: &str) -> Option<Self> {
        Self::load_from(name, |file| std::fs::read(dir.join(name).join(file)).ok())
    }

    /// Loads from whatever `read` returns for each file in the sprite's folder, such as an earlier commit; None when a
    /// file is there but doesn't decode.
    pub fn load_from(name: &str, read: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Self> {
        let broken = std::cell::Cell::new(false);
        let png = |file: &str| {
            read(file).and_then(|bytes| decode_png(&bytes).inspect_err(|_| broken.set(true)).ok())
        };
        let mut frames = Vec::new();
        while let Some(f) = png(&format!("{}.png", frames.len())) {
            frames.push(f);
        }
        if broken.get() {
            return None;
        }
        let mut detail = Detail::PLAIN;
        if frames.is_empty() {
            let (_, arts) = art::ALL.iter().find(|(n, _)| *n == name)?;
            frames = arts.iter().map(|&a| Frame::from_art(a)).collect();
            detail = arts.first()?.detail();
        }
        // A sprite the catalog turns shows the east view it packs until one is saved.
        let packed_east = || match art::ALL
            .iter()
            .find(|(n, _)| *n == name)?
            .1
            .first()?
            .stand()?
        {
            Stand::Turned { east, .. } => Some(Frame::from_art(east)),
            _ => None,
        };
        let views = png(VIEW_FILES[0])
            .zip(png(VIEW_FILES[1]))
            .map(|(s, e)| [s, e])
            .or_else(|| {
                let east = packed_east()?;
                Some([block_views(&frames[0], east.h)[0].clone(), east])
            });
        let card = read(CARD_FILE).and_then(|b| String::from_utf8(b).ok());
        let clear = read(CLEAR_FILE)
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        let clear_in_3d = clear.lines().filter_map(parse_hex).collect();
        let paint = read(paint::FILE)
            .and_then(|b| paint::parse(&String::from_utf8(b).ok()?).ok())
            .unwrap_or_default();
        let worn = read(WORN_FILE)
            .and_then(|b| worn::parse(&String::from_utf8(b).ok()?).ok())
            .unwrap_or_default();
        let detail = read(DETAIL_FILE)
            .and_then(|b| Detail::parse(&String::from_utf8(b).ok()?).ok())
            .unwrap_or(detail);
        let alpha = read(ALPHA_FILE)
            .and_then(|b| alpha::parse(&String::from_utf8(b).ok()?).ok())
            .unwrap_or_default();
        let text = |file| read(file).and_then(|b| String::from_utf8(b).ok());
        let style = Style {
            depth: text(DEPTH_FILE).and_then(|t| Depth::parse(&t).ok()),
            outline: text(OUTLINE_FILE).and_then(|t| Outline::parse(&t).ok()),
        };
        let mut backs: Vec<_> = (0..frames.len())
            .map(|k| Some(png(&back_file(k))?.resized(frames[k].w, frames[k].h)))
            .collect();
        backs.truncate(backs.iter().rposition(Option::is_some).map_or(0, |k| k + 1));
        let sprite = Self {
            name: name.to_string(),
            frames,
            views,
            footprint: png(FOOTPRINT_FILE),
            roof: png(ROOF_FILE),
            north: png(NORTH_FILE),
            west: png(WEST_FILE),
            top: png(TOP_FILE),
            backs,
            card,
            clear_in_3d,
            paint,
            worn,
            detail,
            alpha,
            style,
        };
        (!broken.get()).then_some(sprite)
    }

    /// The files a save writes: the frames, then the views, footprint, roof, north and west views, top and backs when
    /// it has them.
    pub fn files(&self) -> Vec<(String, Vec<u8>)> {
        let frames = self
            .frames
            .iter()
            .enumerate()
            .map(|(i, f)| (format!("{i}.png"), f));
        let views = self
            .views
            .iter()
            .flat_map(|v| VIEW_FILES.iter().zip(v).map(|(n, f)| (n.to_string(), f)));
        let optional = self
            .optional()
            .into_iter()
            .filter_map(|(n, f)| Some((n.to_string(), f.as_ref()?)));
        let pngs = frames
            .chain(views)
            .chain(optional)
            .chain(self.backs())
            .map(|(n, f)| (n, encode_png(f)));
        let clear = self
            .clear_text()
            .map(|t| (CLEAR_FILE.to_string(), t.into_bytes()));
        let paint = Some(self.paint.text())
            .filter(|t| !t.is_empty())
            .map(|t| (paint::FILE.to_string(), t.into_bytes()));
        let worn = self
            .worn_text()
            .map(|t| (WORN_FILE.to_string(), t.into_bytes()));
        let detail = [(DETAIL_FILE.to_string(), self.detail_text().into_bytes())];
        let alpha = self
            .alpha_text()
            .map(|t| (ALPHA_FILE.to_string(), t.into_bytes()));
        let style = self
            .style_texts()
            .into_iter()
            .filter_map(|(n, t)| Some((n.to_string(), t?.into_bytes())));
        pngs.chain(
            self.card
                .iter()
                .map(|t| (CARD_FILE.to_string(), t.clone().into_bytes())),
        )
        .chain(clear)
        .chain(paint)
        .chain(worn)
        .chain(detail)
        .chain(alpha)
        .chain(style)
        .collect()
    }

    /// The back of frame `k`, if it has one.
    pub fn back(&self, k: usize) -> Option<&Frame> {
        self.backs.get(k)?.as_ref()
    }

    /// Sets the back of frame `k`, or takes it away.
    pub fn set_back(&mut self, k: usize, back: Option<Frame>) {
        self.backs.resize(self.backs.len().max(k + 1), None);
        self.backs[k] = back;
    }

    /// Its frames' backs, by the file each saves as.
    fn backs(&self) -> impl Iterator<Item = (String, &Frame)> {
        (0..self.frames.len()).filter_map(|k| Some((back_file(k), self.back(k)?)))
    }

    /// The pictures a sprite may have or not, by the file each saves as.
    fn optional(&self) -> [(&'static str, &Option<Frame>); 5] {
        [
            (FOOTPRINT_FILE, &self.footprint),
            (ROOF_FILE, &self.roof),
            (NORTH_FILE, &self.north),
            (WEST_FILE, &self.west),
            (TOP_FILE, &self.top),
        ]
    }

    /// `detail.txt` as written.
    pub fn detail_text(&self) -> String {
        format!("{}\n", self.detail.name())
    }

    /// `alpha.txt` as written, or None when every frame is opaque.
    pub fn alpha_text(&self) -> Option<String> {
        alpha::text(&self.alpha).map(|t| format!("{t}\n"))
    }

    /// `depth.txt` and `outline.txt` as written, each None when it leaves that to its figure's front walk.
    pub fn style_texts(&self) -> [(&'static str, Option<String>); 2] {
        [
            (DEPTH_FILE, self.style.depth.map(|d| d.name())),
            (OUTLINE_FILE, self.style.outline.map(|o| o.name())),
        ]
        .map(|(file, name)| (file, name.map(|n| format!("{n}\n"))))
    }

    /// `grenade.txt` as written, or None when the game picks where its frames wear one.
    pub fn worn_text(&self) -> Option<String> {
        (!self.worn.is_empty()).then(|| format!("{}\n", worn::spec(&self.worn)))
    }

    /// `clear.txt` as written, or None when no color is cleared in 3D.
    fn clear_text(&self) -> Option<String> {
        (!self.clear_in_3d.is_empty()).then(|| {
            self.clear_in_3d
                .iter()
                .map(|&c| format!("{}\n", hex(c)))
                .collect()
        })
    }

    /// A sprite from the files `files` lists, which must hold at least one frame.
    pub fn from_files(name: &str, files: &[(String, Vec<u8>)]) -> Option<Self> {
        files.iter().any(|(n, _)| n == "0.png").then_some(())?;
        Self::load_from(name, |file| {
            files
                .iter()
                .find(|(n, _)| n == file)
                .map(|(_, b)| b.clone())
        })
    }

    /// Writes `0.png`, `1.png` and so on, removing frames left over from a longer save.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join(&self.name);
        std::fs::create_dir_all(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        for (i, f) in self.frames.iter().enumerate() {
            write_png(&path.join(format!("{i}.png")), f)?;
        }
        let mut i = self.frames.len();
        while std::fs::remove_file(path.join(format!("{i}.png"))).is_ok() {
            i += 1;
        }
        for (file, frame) in self.optional() {
            match frame {
                Some(f) => write_png(&path.join(file), f)?,
                None => {
                    let _ = std::fs::remove_file(path.join(file));
                }
            }
        }
        for (file, back) in self.backs() {
            write_png(&path.join(file), back)?;
        }
        for file in std::fs::read_dir(&path).into_iter().flatten().flatten() {
            let k = file.file_name().to_str().and_then(back_of);
            if k.is_some_and(|k| k >= self.frames.len() || self.back(k).is_none()) {
                let _ = std::fs::remove_file(file.path());
            }
        }
        for (file, text) in [
            (CLEAR_FILE, self.clear_text().unwrap_or_default()),
            (paint::FILE, self.paint.text()),
            (WORN_FILE, self.worn_text().unwrap_or_default()),
            (DETAIL_FILE, self.detail_text()),
            (ALPHA_FILE, self.alpha_text().unwrap_or_default()),
        ]
        .into_iter()
        .chain(self.style_texts().map(|(f, t)| (f, t.unwrap_or_default())))
        {
            if text.is_empty() {
                let _ = std::fs::remove_file(path.join(file));
            } else {
                std::fs::write(path.join(file), text).map_err(|e| e.to_string())?;
            }
        }
        for (k, file) in VIEW_FILES.iter().enumerate() {
            match &self.views {
                Some(v) => write_png(&path.join(file), &v[k])?,
                None => {
                    let _ = std::fs::remove_file(path.join(file));
                }
            }
        }
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
/// The game's sprite catalog, where a packed sprite's stand is written.
pub fn catalog_file() -> PathBuf {
    std::env::var_os("LAST_HARVEST_CATALOG")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../game/art.txt"))
}

/// How a stand is written in the catalog and in `stand.txt`.
pub fn stand_text(s: Stand) -> String {
    match s {
        Stand::Prop { depth } => format!("prop {depth}"),
        Stand::Fold { rows } => format!("fold {rows}"),
        Stand::Slab { height, lift: 0.0 } => format!("slab {height}"),
        Stand::Slab { height, lift } => format!("slab {height} float {lift}"),
        Stand::Figure { lift: 0.0 } => "figure".into(),
        Stand::Figure { lift } => format!("figure float {lift}"),
        Stand::Ground => "ground".into(),
        Stand::Carve { .. } => "carve".into(),
        Stand::Turned { depth: None, .. } => "turned".into(),
        Stand::Turned { depth: Some(d), .. } => format!("turned {d}"),
    }
}

pub fn parse_stand(text: &str) -> Option<Stand> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let size = || words.get(1)?.parse::<f32>().ok();
    Some(match *words.first()? {
        "prop" => Stand::Prop { depth: size()? },
        "fold" => Stand::Fold { rows: size()? },
        "slab" => {
            let lift = match words.get(2..4) {
                Some(["float", n]) => n.parse::<f32>().ok()?,
                None if words.len() == 2 => 0.0,
                _ => return None,
            };
            Stand::Slab {
                height: size()?,
                lift,
            }
        }
        "figure" => Stand::Figure {
            lift: match words.get(1..3) {
                Some(["float", n]) => n.parse::<f32>().ok()?,
                None if words.len() == 1 => 0.0,
                _ => return None,
            },
        },
        "ground" => Stand::Ground,
        _ => return None,
    })
}

/// The line for `name` in the catalog, as (index, the line).
#[cfg(not(target_arch = "wasm32"))]
fn catalog_line(text: &str, name: &str) -> Option<(usize, String)> {
    text.lines()
        .enumerate()
        .find(|(_, l)| l.split_whitespace().next() == Some(name) && !l.starts_with('#'))
        .map(|(i, l)| (i, l.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
/// How a sprite stands, as last saved: its folder's `stand.txt`, else its catalog line, else nothing said.
/// `carve` comes back as itself, since its views are pixels rather than words.
pub fn read_stand(dir: &Path, catalog: &Path, name: &str) -> Option<String> {
    if let Ok(t) = std::fs::read_to_string(dir.join(name).join("stand.txt")) {
        return Some(t.trim().to_string());
    }
    let text = std::fs::read_to_string(catalog).ok()?;
    let (_, line) = catalog_line(&text, name)?;
    let code = line.split('#').next()?;
    Some(code.split_once('@')?.1.trim().to_string())
}

#[cfg(not(target_arch = "wasm32"))]
/// Writes how a sprite stands: on its catalog line when it has one, which git keeps, else in its folder.
/// A carved sprite's stand always goes in its folder, beside the views it needs.
pub fn save_stand(dir: &Path, catalog: &Path, name: &str, how: &str) -> Result<(), String> {
    let text =
        std::fs::read_to_string(catalog).map_err(|e| format!("{}: {e}", catalog.display()))?;
    let line = catalog_line(&text, name).filter(|_| how != "carve");
    let Some((i, line)) = line else {
        let path = dir.join(name);
        std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        return std::fs::write(path.join("stand.txt"), format!("{how}\n"))
            .map_err(|e| e.to_string());
    };
    let (code, comment) = line
        .split_once('#')
        .map_or((line.as_str(), None), |(c, m)| (c, Some(m)));
    let code = code.split('@').next().unwrap_or(code).trim_end();
    let new = match comment {
        Some(m) => format!("{code}  @{how}  #{m}"),
        None => format!("{code}  @{how}"),
    };
    let mut lines: Vec<&str> = text.lines().collect();
    lines[i] = &new;
    std::fs::write(catalog, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(dir.join(name).join("stand.txt"));
    Ok(())
}

pub fn decode_png(bytes: &[u8]) -> Result<Frame, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("the image is too big to decode")?
    ];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let buf = &buf[..info.buffer_size()];
    let px = match info.color_type {
        png::ColorType::Rgba => buf
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| [p[0], p[1], p[2], p[3]])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        other => return Err(format!("unsupported {other:?}")),
    };
    Ok(Frame {
        w: info.width as usize,
        h: info.height as usize,
        px,
    })
}

pub fn encode_png(f: &Frame) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, f.w as u32, f.h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = f.px.iter().flatten().copied().collect();
    enc.write_header()
        .and_then(|mut w| w.write_image_data(&data))
        .expect("encoding into memory");
    out
}

#[cfg(not(target_arch = "wasm32"))]
fn write_png(path: &Path, f: &Frame) -> Result<(), String> {
    std::fs::write(path, encode_png(f)).map_err(|e| format!("{}: {e}", path.display()))
}

/// Files bundled into one body: each a name line, a length line, then its bytes.
pub fn bundle(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    for (name, bytes) in files {
        out.extend(format!("{name}\n{}\n", bytes.len()).into_bytes());
        out.extend(bytes);
    }
    out
}

pub fn unbundle(mut body: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let line = |body: &mut &[u8]| {
        let end = body.iter().position(|&b| b == b'\n')?;
        let text = String::from_utf8(body[..end].to_vec()).ok();
        *body = &body[end + 1..];
        text
    };
    let mut files = Vec::new();
    while !body.is_empty() {
        let name = line(&mut body)?;
        let len: usize = line(&mut body)?.parse().ok()?;
        files.push((name, body.get(..len)?.to_vec()));
        body = &body[len..];
    }
    Some(files)
}

/// The colors the game's own art keeps to, from `palette.txt`, for the palette the editors start with.
pub fn palette() -> Vec<Rgba> {
    paint::palette()
        .into_iter()
        .map(|[r, g, b]| [r, g, b, 255])
        .collect()
}

/// The color of `palette` that looks closest to `c`, weighing red, green and blue as the eye does.
pub fn nearest(c: Rgba, palette: &[Rgba]) -> Rgba {
    let d = |p: &Rgba| {
        let r = (c[0] as i32 + p[0] as i32) / 2;
        let [dr, dg, db] = [0, 1, 2].map(|i| c[i] as i32 - p[i] as i32);
        (512 + r) * dr * dr / 256 + 4 * dg * dg + (767 - r) * db * db / 256
    };
    palette.iter().copied().min_by_key(d).unwrap_or(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_only_one_view_of_a_carving_draws_is_cut() {
        let full = |w, h| {
            let mut f = Frame::blank(w, h);
            f.px.fill([9, 9, 9, 255]);
            f
        };
        let mut s = Sprite {
            name: "A".into(),
            frames: vec![full(3, 2)],
            views: Some([full(3, 4), full(2, 4)]),
            footprint: None,
            roof: None,
            north: None,
            west: None,
            top: None,
            backs: Vec::new(),
            card: None,
            clear_in_3d: Vec::new(),
            paint: Paint::default(),
            worn: Vec::new(),
            detail: Detail::HALF,
            alpha: Vec::new(),
            style: Default::default(),
        };
        assert_eq!(s.cut_blocks(), [vec![], vec![], vec![]], "all agree");
        // The east view loses its top row, and the outline its west column.
        let views = s.views.as_mut().unwrap();
        (0..2).for_each(|x| views[1].set(x, 0, CLEAR));
        (0..2).for_each(|y| s.frames[0].set(0, y, CLEAR));
        let [south, east, above] = s.cut_blocks();
        assert_eq!(south, [(0, 0), (1, 0), (2, 0), (0, 1), (0, 2), (0, 3)]);
        assert!(east.is_empty() && above.is_empty());
    }

    #[test]
    fn only_blocks_part_filled_and_part_clear_are_partial() {
        let mut f = Frame::blank(4, 2);
        f.set(0, 0, [1, 1, 1, 255]);
        for (x, y) in [(2, 0), (3, 0), (2, 1), (3, 1)] {
            f.set(x, y, [x as u8, y as u8, 9, 255]);
        }
        assert_eq!(
            f.partial_blocks(2),
            [(0, 0)],
            "a full block of mixed colors is fine"
        );
        assert!(
            f.partial_blocks(1).is_empty(),
            "every pixel is its own block at detail 1"
        );
    }

    #[test]
    fn a_frame_redrawn_finer_then_back_is_the_same_and_coarser_keeps_each_blocks_main_color() {
        let mut f = Frame::blank(3, 2);
        f.set(0, 0, [1, 2, 3, 255]);
        f.set(2, 1, [9, 9, 9, 255]);
        let two = Detail::parse("2").unwrap();
        let fine = f.redetailed(Detail::HALF, two);
        assert_eq!(
            (fine.w, fine.h, fine.get(11, 7)),
            (12, 8, Some([9, 9, 9, 255]))
        );
        assert_eq!(fine.redetailed(two, Detail::HALF), f);
        let mut block = Frame::blank(2, 2);
        for (x, y, c) in [(0, 0, 5), (1, 0, 7), (0, 1, 7)] {
            block.set(x, y, [c, c, c, 255]);
        }
        assert_eq!(
            block.redetailed(Detail::PLAIN, Detail::HALF).px,
            [[7, 7, 7, 255]]
        );
    }

    /// Every color the game's own drawings and coats use that `palette.txt` doesn't list, with where.
    fn off_palette(dirs: &[PathBuf]) -> Vec<String> {
        let palette = paint::palette();
        let mut off = Vec::new();
        let files = dirs.iter().flat_map(|d| {
            std::fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
        });
        for path in files {
            if path.is_dir() {
                off.extend(off_palette(&[path]));
                continue;
            }
            let colors: Vec<paint::Rgb> = match path.extension().and_then(|e| e.to_str()) {
                Some("png") => decode_png(&std::fs::read(&path).unwrap())
                    .unwrap()
                    .px
                    .iter()
                    .filter(|p| p[3] > 0)
                    .map(|p| [p[0], p[1], p[2]])
                    .collect(),
                _ if path.file_name().is_some_and(|n| n == paint::FILE) => {
                    let p = paint::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
                    (0..p.coats.len()).flat_map(|k| p.shades(k)).collect()
                }
                _ => continue,
            };
            let mut seen = Vec::new();
            for c in colors.into_iter().filter(|c| !palette.contains(c)) {
                if !seen.contains(&c) {
                    seen.push(c);
                    off.push(format!(
                        "{}: {}",
                        path.display(),
                        hex([c[0], c[1], c[2], 255])
                    ));
                }
            }
        }
        off
    }

    #[test]
    fn the_games_art_keeps_to_its_palette() {
        let mut dirs = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../game/placeholder")];
        // A clone without the private assets checks only the placeholders.
        dirs.extend(Some(folder()).filter(|f| f.is_dir()));
        let off = off_palette(&dirs);
        assert!(
            off.is_empty(),
            "colors that crates/game/palette.txt doesn't list; add each there with what it's for, or redraw with the palette's:\n{}",
            off.join("\n")
        );
    }

    #[test]
    fn a_family_of_sprites_lists_under_one_heading() {
        let sections = sections_of(include_str!("../../game/art.txt"));
        for (family, heading) in [
            ("TOUCH_", "Touch controls"),
            ("ICON_", "Icons"),
            ("PLAYER_", PLAYER_SECTION),
            ("SKINNY_", CARD_SECTION),
            ("BIG_", "Zombies"),
            ("KID_", "Zombies"),
            ("SHOT_", "Weapons and shots"),
            ("SIGN", PROP_SECTION),
        ] {
            let under: Vec<_> = sections
                .iter()
                .filter(|(n, _)| n.starts_with(family))
                .map(|(_, h)| h.as_str())
                .collect();
            assert!(
                !under.is_empty() && under.iter().all(|h| *h == heading),
                "{family}: {under:?}"
            );
        }
    }

    #[test]
    fn headings_come_from_the_comment_that_opens_each_group() {
        let text = "# The file\n# says what it is\n\n# Ground\nDIRT tile 594540 16 16\n# Indexed by connections: N=1\nPATH tile A58B6A 16 16\n\n# Fences: top row,\n# then the posts\nRAIL block 836A56 16 16\n";
        let got: Vec<(String, String)> = sections_of(text);
        let want = [("DIRT", "Ground"), ("PATH", "Ground"), ("RAIL", "Fences")]
            .map(|(a, b)| (a.to_string(), b.to_string()));
        assert_eq!(got, want);
        assert_eq!(section("PLAYER_FRONT"), PLAYER_SECTION);
        assert_eq!(section("ICON_AMMO_CRATE"), "Icons");
        assert_eq!(section("ICON_KNIFE"), "Icons");
        assert_eq!(section("ICON_DEEP_POCKETS"), "Icons");
        assert_eq!(section("ICON_PISTOL"), "Icons");
        assert_eq!(section("TOUCH_RING"), "Touch controls");
        assert_eq!(section("NOT_IN_THE_CATALOG"), NEW_SECTION);
    }

    #[test]
    fn fill_stops_at_other_colors() {
        let mut f = Frame::blank(4, 3);
        for y in 0..3 {
            f.set(2, y, [9, 9, 9, 255]);
        }
        f.fill(0, 0, [1, 2, 3, 255]);
        assert_eq!(f.get(1, 2), Some([1, 2, 3, 255]));
        assert_eq!(f.get(3, 0), Some(CLEAR));
    }

    #[test]
    fn resizing_keeps_the_feet_on_the_ground() {
        let mut f = Frame::blank(2, 2);
        f.set(0, 1, [5, 5, 5, 255]);
        let g = f.resized(4, 5);
        assert_eq!(g.get(1, 4), Some([5, 5, 5, 255]));
        assert_eq!(g.resized(2, 2), f);
    }

    #[test]
    fn saves_and_loads_every_frame_and_drops_leftovers() {
        let dir = std::env::temp_dir().join(format!("lh-sprites-{}", std::process::id()));
        let mut s = Sprite {
            detail: Detail::HALF,
            alpha: Vec::new(),
            style: Default::default(),
            worn: Vec::new(),
            name: "TEST_THING".into(),
            frames: vec![Frame::blank(3, 2), Frame::blank(3, 2), Frame::blank(3, 2)],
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
        };
        s.frames[1].set(2, 1, [200, 10, 10, 255]);
        s.save(&dir).unwrap();
        s.frames.truncate(2);
        s.save(&dir).unwrap();
        let back = Sprite::load(&dir, "TEST_THING").unwrap();
        assert!(
            catalog(&dir)
                .iter()
                .any(|(n, saved)| n == "TEST_THING" && *saved)
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(back.frames, s.frames);
    }

    #[test]
    fn a_sprites_files_bundle_and_come_back_whole() {
        let mut s = Sprite {
            detail: Detail::HALF,
            alpha: Vec::new(),
            style: Default::default(),
            worn: Vec::new(),
            name: "THING".into(),
            frames: vec![Frame::blank(3, 2); 2],
            views: Some([Frame::blank(3, 4), Frame::blank(2, 4)]),
            footprint: None,
            roof: None,
            north: None,
            west: None,
            top: Some(Frame::blank(3, 1)),
            backs: Vec::new(),
            card: None,
            clear_in_3d: Vec::new(),
            paint: Default::default(),
        };
        s.frames[1].set(1, 1, [1, 2, 3, 255]);
        let files = unbundle(&bundle(&s.files())).unwrap();
        assert_eq!(
            files.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            [
                "0.png",
                "1.png",
                "south.png",
                "east.png",
                "top.png",
                "detail.txt"
            ]
        );
        let back = Sprite::from_files("THING", &files).unwrap();
        assert_eq!(back.detail, Detail::HALF);
        assert_eq!(
            (back.frames, back.views, back.footprint, back.top),
            (s.frames, s.views, s.footprint, s.top)
        );
        assert!(
            Sprite::from_files("THING", &files[1..]).is_none(),
            "a frame at least"
        );
        assert!(unbundle(b"0.png\n9\nshort").is_none());
    }

    fn png_of(w: u32, h: u32, color: png::ColorType, depth: png::BitDepth, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(color);
        enc.set_depth(depth);
        enc.write_header()
            .and_then(|mut w| w.write_image_data(data))
            .unwrap();
        out
    }

    #[test]
    fn grayscale_and_16_bit_pngs_decode_to_their_colors() {
        let gray = png_of(
            2,
            1,
            png::ColorType::Grayscale,
            png::BitDepth::Eight,
            &[10, 200],
        );
        assert_eq!(
            decode_png(&gray).unwrap().px,
            [[10, 10, 10, 255], [200, 200, 200, 255]]
        );
        let gray_alpha = png_of(
            1,
            1,
            png::ColorType::GrayscaleAlpha,
            png::BitDepth::Eight,
            &[7, 0],
        );
        assert_eq!(decode_png(&gray_alpha).unwrap().px, [[7, 7, 7, 0]]);
        let deep = png_of(
            1,
            1,
            png::ColorType::Rgba,
            png::BitDepth::Sixteen,
            &[0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xff, 0xff],
        );
        assert_eq!(decode_png(&deep).unwrap().px, [[0x12, 0x56, 0x9a, 0xff]]);
        let rgb = png_of(1, 1, png::ColorType::Rgb, png::BitDepth::Eight, &[1, 2, 3]);
        assert_eq!(decode_png(&rgb).unwrap().px, [[1, 2, 3, 255]]);
    }

    #[test]
    fn a_saved_picture_that_wont_decode_never_falls_back_to_the_packed_frames() {
        let good = encode_png(&Frame::blank(3, 2));
        let files = |zero: &[u8], extra: Option<(&str, &[u8])>| -> Vec<(String, Vec<u8>)> {
            std::iter::once(("0.png".to_string(), zero.to_vec()))
                .chain(extra.map(|(n, b)| (n.to_string(), b.to_vec())))
                .collect()
        };
        assert!(
            Sprite::from_files("BARREL", &files(b"not a png", None)).is_none(),
            "a broken 0.png isn't swapped for the atlas"
        );
        assert!(
            Sprite::from_files("BARREL", &files(&good, Some(("1.png", b"junk")))).is_none(),
            "nor a broken later frame dropped"
        );
        assert!(
            Sprite::from_files("BARREL", &files(&good, Some(("south.png", b"junk")))).is_none(),
            "nor a broken view"
        );
        assert_eq!(
            Sprite::from_files("BARREL", &files(&good, None))
                .unwrap()
                .frames,
            [Frame::blank(3, 2)]
        );
    }

    #[test]
    fn packed_sprites_load_from_the_texture() {
        let s = Sprite::load(Path::new("/nonexistent"), "BARREL").unwrap();
        let tile = 16 * usize::from(s.detail.texels);
        assert_eq!(s.frames[0].h, tile);
        assert!((1..=tile).contains(&s.frames[0].w));
        assert!(s.frames[0].px.iter().any(|p| p[3] > 0));
    }

    #[test]
    fn names_must_work_as_constants() {
        assert!(valid_name("SCARECROW_2"));
        assert!(!valid_name("scarecrow") && !valid_name("2X") && !valid_name(""));
    }

    #[test]
    fn stands_round_trip_through_the_catalog_or_the_folder() {
        let tmp = std::env::temp_dir().join(format!("lh-stand-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let catalog = tmp.join("art.txt");
        std::fs::write(
            &catalog,
            "# a comment about CAR_V\nCAR_V  block 83A3B9 18 33\nCAR_H  block 83A3B9 33 18  @prop 4\n",
        )
        .unwrap();
        let dir = tmp.join("sprites");
        save_stand(
            &dir,
            &catalog,
            "CAR_V",
            &stand_text(Stand::Slab {
                height: 12.0,
                lift: 0.0,
            }),
        )
        .unwrap();
        save_stand(&dir, &catalog, "CAR_H", "slab 10").unwrap();
        save_stand(&dir, &catalog, "NEW_ONE", "figure").unwrap();
        let text = std::fs::read_to_string(&catalog).unwrap();
        assert_eq!(
            text,
            "# a comment about CAR_V\nCAR_V  block 83A3B9 18 33  @slab 12\nCAR_H  block 83A3B9 33 18  @slab 10\n"
        );
        assert_eq!(
            read_stand(&dir, &catalog, "CAR_V").as_deref(),
            Some("slab 12")
        );
        assert_eq!(
            read_stand(&dir, &catalog, "NEW_ONE").as_deref(),
            Some("figure")
        );
        assert_eq!(read_stand(&dir, &catalog, "MISSING"), None);
        save_stand(&dir, &catalog, "CAR_H", "carve").unwrap();
        assert_eq!(
            read_stand(&dir, &catalog, "CAR_H").as_deref(),
            Some("carve"),
            "the folder's stand.txt wins"
        );
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn block_views_take_the_top_views_edge_colors() {
        let mut top = Frame::blank(3, 4);
        top.set(1, 2, [10, 0, 0, 255]);
        top.set(2, 0, [0, 20, 0, 255]);
        let [south, east] = block_views(&top, 5);
        assert_eq!((south.w, south.h, east.w, east.h), (3, 5, 4, 5));
        assert_eq!(south.get(1, 4), Some([10, 0, 0, 255]));
        assert_eq!(south.get(0, 0), Some(CLEAR));
        // Row 0 is the north row, so it is the east view's last column.
        assert_eq!(east.get(3, 0), Some([0, 20, 0, 255]));
        assert_eq!(east.get(1, 0), Some([10, 0, 0, 255]));
    }
}
