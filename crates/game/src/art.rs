//! The sprites `art.txt` lists, packed at build time.

use std::sync::RwLock;

use crate::detail::Detail;
use crate::sets::{Held, PerSet};
use crate::style::Style;
use crate::worn::Worn;

/// Sprites the editor adds while it runs, numbered after the packed ones: rects in the scratch area,
/// and a copy of the texture with the editor's pixels drawn in.
struct Live {
    rects: Vec<[u16; 4]>,
    pixels: Vec<u8>,
    /// Each live sprite with the copy the 3D view stands up in its place, as `Art::solid` says.
    solids: Vec<(Art, Art)>,
    /// Where live frames wear a ready grenade, as `Art::worn` says.
    worn: Vec<(Art, Worn)>,
    /// Each live sprite's detail, by place, as `Art::detail` says.
    detail: Vec<Detail>,
    /// Each live sprite's alpha, by place, as `Art::alpha` says.
    alpha: Vec<f32>,
    /// Each live sprite's style, by place, as `Art::style` says.
    style: Vec<Style>,
    /// Each live frame's Top strip, by place, as `Art::top` says.
    tops: Vec<Option<Art>>,
    /// Each live frame's back, by place, as `Art::back` says.
    backs: Vec<Option<Art>>,
}

static LIVE: RwLock<Live> = RwLock::new(Live {
    rects: Vec::new(),
    pixels: Vec::new(),
    solids: Vec::new(),
    worn: Vec::new(),
    detail: Vec::new(),
    alpha: Vec::new(),
    style: Vec::new(),
    tops: Vec::new(),
    backs: Vec::new(),
});

/// Counts `set_live` calls, so work done from the live sprites can be kept until they change.
static LIVE_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn live_generation() -> u64 {
    LIVE_GENERATION.load(std::sync::atomic::Ordering::Acquire)
}

/// Sprites from enemy cards, drawn into the texture's free rows at startup and numbered after the packed ones.
static ADDED: PerSet<Vec<[u16; 4]>> = PerSet::new();

fn added() -> &'static [[u16; 4]] {
    ADDED.get().map_or(&[], Vec::as_slice)
}

/// Added sprites paired with the copies the 3D view stands up in their place, as `Art::solid` says.
static ADDED_SOLIDS: PerSet<Vec<(Art, Art)>> = PerSet::new();

pub(crate) fn set_added_solids(solids: Vec<(Art, Art)>) {
    ADDED_SOLIDS.set(solids);
}

/// Each added frame's Top strip, by place, as `Art::top` says.
static ADDED_TOPS: PerSet<Vec<Option<Art>>> = PerSet::new();

/// Sets the added frames' Top strips, given as each frame with its own.
pub(crate) fn set_added_tops(pairs: &[(Art, Art)]) {
    ADDED_TOPS.set(by_place(pairs));
}

/// Each added frame's back, by place, as `Art::back` says.
static ADDED_BACKS: PerSet<Vec<Option<Art>>> = PerSet::new();

/// Sets the added frames' backs, given as each frame with its own.
pub(crate) fn set_added_backs(pairs: &[(Art, Art)]) {
    ADDED_BACKS.set(by_place(pairs));
}

/// Added sprites' pictures by the place of the sprite each goes with.
fn by_place(pairs: &[(Art, Art)]) -> Vec<Option<Art>> {
    let mut all = Vec::new();
    for &(a, picture) in pairs {
        let i = a.0 as usize - RECTS.len();
        all.resize(all.len().max(i + 1), None);
        all[i] = Some(picture);
    }
    all
}

/// Where added sprites wear a ready grenade, as `Art::worn` says.
static ADDED_WORN: PerSet<Vec<(Art, Worn)>> = PerSet::new();

pub(crate) fn set_added_worn(worn: Vec<(Art, Worn)>) {
    ADDED_WORN.set(worn);
}

/// Each added sprite's detail, by place, as `Art::detail` says.
static ADDED_DETAIL: PerSet<Vec<Detail>> = PerSet::new();

/// A pack's change to one packed sprite, by place: its frame drawn elsewhere, its stand, and its copy for the 3D view.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Over {
    pub rect: Option<[u16; 4]>,
    /// Its frame's detail, when it draws one.
    pub detail: Option<Detail>,
    pub stand: Option<Stand>,
    /// Itself when the 3D view clears no color.
    pub solid: Option<Art>,
    pub style: Style,
    pub top: Option<Art>,
    pub back: Option<Art>,
}

static OVER: PerSet<Vec<Over>> = PerSet::new();

/// Sets the packs' changes to packed sprites, by place; the texture must already hold their pixels.
pub(crate) fn set_over(over: Vec<Over>) {
    OVER.set(over);
}

fn over(i: usize) -> Option<&'static Over> {
    OVER.get()?.get(i)
}

/// Whether the set in use draws this sprite as the game's own does, so what was worked out for that one still holds.
pub(crate) fn as_own(art: Art) -> bool {
    let i = art.0 as usize;
    let changed = |over: Option<&'static Vec<Over>>| {
        over.and_then(|v| v.get(i))
            .is_some_and(|o| *o != Over::default())
    };
    crate::sets::is_own() || i < RECTS.len() && !changed(OVER.get()) && !changed(OVER.own().get())
}

/// Sets the added sprites' rects and details; the texture the game reads must already hold their pixels.
pub(crate) fn set_added(rects: Vec<[u16; 4]>, detail: Vec<Detail>) {
    ADDED.set(rects);
    ADDED_DETAIL.set(detail);
}

/// Packed and added sprites, every one but the editor's live ones.
pub fn count() -> usize {
    RECTS.len() + added().len()
}

/// The first texture row below every packed sprite.
pub(crate) fn free_top() -> u16 {
    RECTS.iter().map(|r| r[1] + r[3]).max().unwrap_or(0)
}

/// How many coats a packed sprite comes in, each with a run of its frames; 1 without any.
pub(crate) fn coats(name: &str) -> usize {
    COATS.iter().find(|c| c.0 == name).map_or(1, |c| c.1)
}

/// The first texture row below every sprite, packed and added.
pub fn unused_top() -> u16 {
    let added = added().iter().map(|r| r[1] + r[3]).max();
    free_top().max(added.unwrap_or(0))
}

/// Replaces the live sprites with `rects` into `pixels`, whole sheets with no fewer than the packed texture, and
/// returns them.
pub fn set_live(rects: Vec<[u16; 4]>, pixels: Vec<u8>) -> Vec<Art> {
    assert!(
        pixels.len() >= self::pixels().len() && pixels.len().is_multiple_of(SHEET),
        "a live texture is whole sheets, with room for the packed one"
    );
    let arts = (0..rects.len())
        .map(|i| Art((count() + i) as u16))
        .collect();
    *LIVE.write().unwrap() = Live {
        rects,
        pixels,
        solids: Vec::new(),
        worn: Vec::new(),
        detail: Vec::new(),
        alpha: Vec::new(),
        style: Vec::new(),
        tops: Vec::new(),
        backs: Vec::new(),
    };
    LIVE_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Release);
    arts
}

/// Pairs live sprites with the copies the 3D view stands up in their place.
pub fn set_live_solids(solids: Vec<(Art, Art)>) {
    LIVE.write().unwrap().solids = solids;
}

/// Says where live frames wear a ready grenade.
pub fn set_live_worn(worn: Vec<(Art, Worn)>) {
    LIVE.write().unwrap().worn = worn;
}

/// Sets the live sprites' details, by place; those left out are plain.
pub fn set_live_detail(detail: Vec<Detail>) {
    LIVE.write().unwrap().detail = detail;
}

/// Sets the live sprites' alphas, by place; those left out are opaque.
pub fn set_live_alpha(alpha: Vec<f32>) {
    LIVE.write().unwrap().alpha = alpha;
}

/// Sets the live sprites' styles, by place; those left out have none.
pub fn set_live_style(style: Vec<Style>) {
    LIVE.write().unwrap().style = style;
}

/// Sets the live frames' Top strips, by place; those left out have none.
pub fn set_live_tops(tops: Vec<Option<Art>>) {
    LIVE.write().unwrap().tops = tops;
}

/// Sets the live frames' backs, by place; those left out have none.
pub fn set_live_backs(backs: Vec<Option<Art>>) {
    LIVE.write().unwrap().backs = backs;
}

/// Runs `f` on the texture a sprite's pixels live in.
pub(crate) fn with_pixels<T>(art: Art, f: impl FnOnce(&[u8]) -> T) -> T {
    if art.is_live() {
        f(&LIVE.read().unwrap().pixels)
    } else {
        f(&self::pixels())
    }
}

/// Runs `f` on a sprite's outline in pixels of its own grid, solid where any of a pixel's texture pixels is, and its
/// size.
pub(crate) fn with_outline<T>(
    art: Art,
    f: impl FnOnce(&dyn Fn(usize, usize) -> bool, [usize; 2]) -> T,
) -> T {
    let [rx, ry, w, h] = art.rect().map(usize::from);
    let d = usize::from(art.detail().block());
    with_pixels(art, |px| {
        let solid = |x: usize, y: usize| {
            x < w && y < h && px[((ry + y) * ATLAS_W as usize + rx + x) * 4 + 3] > 0
        };
        f(
            &|x, y| (0..d).any(|j| (0..d).any(|i| solid(x * d + i, y * d + j))),
            [w.div_ceil(d), h.div_ceil(d)],
        )
    })
}

/// The name of the packed sprite a frame is of.
#[cfg(test)]
pub(crate) fn name(art: Art) -> &'static str {
    ALL.iter().find(|(_, f)| f.contains(&art)).unwrap().0
}

/// Held by tests that set the live sprites or the players' props, which every test in the run shares.
#[cfg(test)]
pub(crate) fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Live copies of packed sprites drawn `d` times finer, each pixel a `d` by `d` block, on `grid` or their own.
#[cfg(test)]
pub(crate) fn live_detailed(arts: &[Art], d: u16, grid: Option<u8>) -> Vec<Art> {
    let detail = |a: &Art| Detail {
        texels: a.detail().texels * d as u8,
        grid: grid.unwrap_or(a.detail().grid),
    };
    let rects = arts.iter().map(|a| (a.rect(), d, detail(a)));
    live_copies(pixels().to_vec(), rects.collect())
}

/// Live copies of parts of `px`, each drawn so many times finer at a detail.
#[cfg(test)]
pub(crate) fn live_copies(mut px: Vec<u8>, parts: Vec<([u16; 4], u16, Detail)>) -> Vec<Art> {
    let (mut x, mut y, mut shelf, mut rects) = (0u16, free_top() + 1, 0u16, Vec::new());
    for &([ax, ay, w, h], d, _) in &parts {
        if x + w * d > ATLAS_W as u16 {
            (x, y, shelf) = (0, y + shelf + 1, 0);
        }
        for j in 0..h * d {
            for i in 0..w * d {
                let from = ((ay + j / d) as usize * ATLAS_W as usize + (ax + i / d) as usize) * 4;
                let to = ((y + j) as usize * ATLAS_W as usize + (x + i) as usize) * 4;
                px.copy_within(from..from + 4, to);
            }
        }
        rects.push([x, y, w * d, h * d]);
        (x, shelf) = (x + w * d + 1, shelf.max(h * d));
    }
    let live = set_live(rects, px);
    set_live_detail(parts.iter().map(|p| p.2).collect());
    live
}

/// The most sheets of `ATLAS_W` by `ATLAS_H` the sprites take: the packed one, and one more for what players add that
/// doesn't fit below it. A sprite on the second has rows from `ATLAS_H` on, so its v runs from 1 to 2.
pub const SHEETS: usize = 2;
/// A sheet's bytes.
pub const SHEET: usize = (ATLAS_W * ATLAS_H * 4) as usize;

/// The sprites' RGBA, sheet after sheet.
pub fn pixels() -> Held<u8> {
    crate::data::atlas()
}

/// How a sprite stands in the 3D view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stand {
    /// Upright and fixed to the map like a wall, extruded `depth` pixels back.
    Prop { depth: f32 },
    /// Lying flat as a roof `height` pixels up, its edges drawn down to the ground: for sprites drawn from above, like
    /// cars. Floated `lift` pixels off the ground, it is a plate `height` thick there, as an effect seen from above is.
    Slab { height: f32, lift: f32 },
    /// Turning to face the camera like a character, floated `lift` pixels off the ground.
    Figure { lift: f32 },
    /// Flat on the ground like a tile or a stain.
    Ground,
    /// A solid carved where the view from above agrees with drawings of it seen from the south and the east.
    /// The outline from above is `footprint` when given, else the sprite's own; `roof` colors the top when given,
    /// else the sprite does. `north` and `west` color those sides when given, else the south and east views do.
    Carve {
        footprint: Option<Art>,
        roof: Option<Art>,
        south: Art,
        east: Art,
        north: Option<Art>,
        west: Option<Art>,
    },
    /// Upright like a prop below row `rows`, with the rows above it laid flat over it as its roof, as deep as they are
    /// tall: for buildings drawn with their roof seen from above and their front seen from the south.
    Fold { rows: f32 },
    /// Upright like a prop but running north to south, as `east` draws it seen from the east, centered where the
    /// sprite's outline from above puts it and `depth` pixels thick, or as thick as that outline: for pieces drawn
    /// from above, like a fence's sides.
    Turned { east: Art, depth: Option<f32> },
}

/// One sprite in the packed texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Art(pub u16);

impl Art {
    /// Pixel rect in the texture: x, y, w, h.
    pub fn rect(self) -> [u16; 4] {
        let i = self.0 as usize;
        if let Some(r) = over(i).and_then(|o| o.rect) {
            return r;
        }
        match RECTS.get(i).or_else(|| added().get(i - RECTS.len())) {
            Some(&r) => r,
            None => LIVE.read().unwrap().rects[i - count()],
        }
    }

    /// How the catalog says this sprite stands, if it says.
    pub fn stand(self) -> Option<Stand> {
        if let Some(s) = over(self.0 as usize).and_then(|o| o.stand) {
            return Some(s);
        }
        match STANDS.get(self.0 as usize) {
            Some(s) => *s,
            None => crate::harvest::stand_of(self),
        }
    }

    /// Whether a pack draws this packed sprite's frame itself.
    pub(crate) fn is_redrawn(self) -> bool {
        over(self.0 as usize).is_some_and(|o| o.rect.is_some())
    }

    /// Its Top strip: as wide as it is, its rows color the depth over each column from front to back.
    pub fn top(self) -> Option<Art> {
        let i = self.0 as usize;
        if let Some(o) = over(i).filter(|o| o.rect.is_some() || o.top.is_some()) {
            return o.top;
        }
        if let Some(&top) = TOPS.get(i) {
            return top;
        }
        if self.is_live() {
            return LIVE.read().unwrap().tops.get(i - count()).copied()?;
        }
        ADDED_TOPS.get()?.get(i - RECTS.len()).copied()?
    }

    /// What it shows from behind standing upright, drawn as seen from there; None shows the frame mirrored.
    pub fn back(self) -> Option<Art> {
        let i = self.0 as usize;
        if let Some(o) = over(i).filter(|o| o.rect.is_some() || o.back.is_some()) {
            return o.back;
        }
        if let Some(&back) = BACKS.get(i) {
            return back;
        }
        if self.is_live() {
            return LIVE.read().unwrap().backs.get(i - count()).copied()?;
        }
        ADDED_BACKS.get()?.get(i - RECTS.len()).copied()?
    }

    /// What the 3D view stands up for this sprite: a copy without the colors the editor clears in 3D, else itself.
    pub fn solid(self) -> Art {
        if self.is_live() {
            return LIVE
                .read()
                .unwrap()
                .solids
                .iter()
                .find(|(a, _)| *a == self)
                .map_or(self, |&(_, s)| s);
        }
        if let Some(s) = over(self.0 as usize).and_then(|o| o.solid) {
            return s;
        }
        match SOLIDS.get(self.0 as usize) {
            Some(s) => s.unwrap_or(self),
            None => ADDED_SOLIDS
                .get()
                .and_then(|v| v.iter().find(|(a, _)| *a == self))
                .map_or(self, |&(_, s)| s),
        }
    }

    /// Where this frame wears a ready grenade, when its sprite or card says.
    pub fn worn(self) -> Option<Worn> {
        if self.is_live() {
            return LIVE
                .read()
                .unwrap()
                .worn
                .iter()
                .find(|(a, _)| *a == self)
                .map(|&(_, w)| w);
        }
        match WORN.get(self.0 as usize) {
            Some(spec) => {
                let worn = spec.and_then(|s| crate::worn::parse(s).ok()?.first().copied());
                worn.map(|w| w.at_detail(DETAIL[self.0 as usize], self.detail()))
            }
            None => ADDED_WORN
                .get()
                .and_then(|v| v.iter().find(|(a, _)| *a == self))
                .map(|&(_, w)| w),
        }
    }

    /// Where this frame wears a ready grenade, in its texture pixels: where it says, else on its right hip; None when it hides it.
    pub fn worn_at(self) -> Option<[u8; 2]> {
        match self.worn() {
            Some(Worn::At(p)) => Some(p),
            Some(Worn::Hidden) => None,
            None => {
                let [x, y, w, h] = self.rect().map(usize::from);
                let stride = (ATLAS_W as usize) * 4;
                Some(with_pixels(self, |px| {
                    let alpha = |i, j| px[(y + j) * stride + (x + i) * 4 + 3] > 0;
                    crate::worn::default_at(w, h, self.detail(), alpha)
                }))
            }
        }
    }

    /// Whether the editor added this sprite while running.
    pub fn is_live(self) -> bool {
        self.0 as usize >= count()
    }

    /// How finely it is drawn: its folder's `detail.txt`, its card's or prop's chunks, or the editor's.
    pub fn detail(self) -> Detail {
        let i = self.0 as usize;
        if let Some(&d) = DETAIL.get(i) {
            return over(i).and_then(|o| o.detail).unwrap_or(d);
        }
        let d = if i < count() {
            ADDED_DETAIL
                .get()
                .and_then(|v| v.get(i - RECTS.len()))
                .copied()
        } else {
            LIVE.read().unwrap().detail.get(i - count()).copied()
        };
        d.unwrap_or_default()
    }

    /// Texture pixels to a game pixel across and down.
    pub fn texels(self) -> u8 {
        self.detail().texels
    }

    /// How opaque it draws, from `alpha::MIN` to 1: its folder's `alpha.txt`, its prop's `alpha` line, or the
    /// editor's.
    pub fn alpha(self) -> f32 {
        let i = self.0 as usize;
        if let Some(&a) = ALPHA.get(i) {
            return a as f32 / 255.0;
        }
        if i < count() {
            return crate::harvest::alpha_of(self).unwrap_or(1.0);
        }
        LIVE.read()
            .unwrap()
            .alpha
            .get(i - count())
            .copied()
            .unwrap_or(1.0)
    }

    /// Its own style in the 3D view: its folder's `depth.txt` and `outline.txt`, its prop's lines, or the editor's.
    pub fn style(self) -> Style {
        let i = self.0 as usize;
        if let Some(&s) = STYLES.get(i) {
            return over(i).map_or(s, |o| o.style.or(s));
        }
        if i < count() {
            return crate::harvest::style_of(self).unwrap_or_default();
        }
        let live = LIVE.read().unwrap();
        live.style.get(i - count()).copied().unwrap_or_default()
    }

    /// Width in game pixels.
    pub fn w(self) -> f32 {
        self.rect()[2] as f32 / self.texels() as f32
    }

    /// Height in game pixels.
    pub fn h(self) -> f32 {
        self.rect()[3] as f32 / self.texels() as f32
    }

    /// The average color of its opaque pixels, red, green and blue from 0 to 1; None for an editor's live sprite.
    pub fn mean(self) -> Option<[f32; 3]> {
        if self.is_live() {
            return None;
        }
        let [x, y, w, h] = self.rect().map(usize::from);
        let px = pixels();
        let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
        for j in y..y + h {
            for i in x..x + w {
                let Some(p) =
                    px.get((j * ATLAS_W as usize + i) * 4..(j * ATLAS_W as usize + i) * 4 + 4)
                else {
                    continue;
                };
                if p[3] >= 128 {
                    (0..3).for_each(|k| sum[k] += p[k] as f32 / 255.0);
                    n += 1.0;
                }
            }
        }
        (n > 0.0).then(|| sum.map(|v| v / n))
    }
}

include!(concat!(env!("OUT_DIR"), "/art_gen.rs"));
