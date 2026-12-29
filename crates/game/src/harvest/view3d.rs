//! The 2.5D view: the same farm, with every sprite's silhouette extruded into a lantern-lit, fogged 3D scene.

// Drawing only: nothing here may feed Harvest::update, so std's float functions are fine.
#![allow(clippy::disallowed_methods)]

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::{Arc, Mutex, OnceLock};

use glam::{Mat4, Vec3};

use super::carve;
use super::map::TILE;
use super::rim;
use super::veil::{EYE_HEIGHT, Who};
use super::weapons::{BOLT_LIFE, Hazard};
use super::{
    DropKind, Facing, Harvest, Phase, TELL_TIME, TURN_RISE, TURNED, Thrown, Zombie, len,
    player_pose, player_style, player_worn, sub, worn_corner,
};
use crate::art::Stand;
use crate::art::{self, ATLAS_H, ATLAS_W, Art};
use crate::scene3d::{Card, CardScene, Flash, LINE_COLOR};
use crate::sets::{ForSet, Held};
use crate::style::{Depth, FIGURE_DEPTH, Outline, Style};
use crate::{SCREEN_H, SCREEN_W};

/// World units are tiles; sprite pixels are this big.
const PX: f32 = 1.0 / TILE;
/// Frames a second a tracer's sprite plays at.
const TRACER_FPS: f32 = 12.0;
const LEADER_TINT: [f32; 3] = [1.6, 1.3, 0.6];
const HARVESTER_TINT: [f32; 3] = [1.4, 0.5, 0.45];
pub(super) const VIEW_RADIUS: f32 = 16.0;
/// How far behind the player the camera sits, in tiles.
pub(super) const CAMERA_BACK: f32 = 2.4;
/// Frames a second the quick-throw marker pulses at.
const QUICK_PULSE: f32 = 4.0;
/// How far either side of the line from the camera to the player something is left out, in tiles, once its front is
/// `BEHIND` tiles behind the player.
const SIGHTLINE: f32 = 0.5;
const BEHIND: f32 = 0.3;
const CHARACTER_DEPTH: f32 = FIGURE_DEPTH as f32 * PX;
/// How far back from straight up a smash starts, in radians, and how high the hands hold it, in pixels.
const SMASH_RAISED: f32 = 0.25;
const SMASH_HAND: f32 = 8.0;
const WORN_DEPTH: f32 = PX;
const DECAL_LIFT: f32 = 0.03;
const MAX_ZOMBIES_3D: usize = 160;

/// One face of an extruded sprite in sprite space: x right and y down in pixels, z from front (0) to back (1).
/// The normal is in (right, up, back).
#[derive(Clone, Copy)]
pub(super) struct Face {
    pub corners: [[f32; 3]; 4],
    pub uv: [f32; 4],
    pub normal: [f32; 3],
    /// Drawn near black instead of from the texture.
    pub dark: bool,
    /// As `Card::line`.
    pub line: f32,
}

impl Face {
    /// The part of it inside these columns and rows of its sprite, if any.
    fn within(&self, cols: [f32; 2], rows: [f32; 2]) -> Option<Face> {
        let mut out = *self;
        for (axis, [from, to]) in [cols, rows].into_iter().enumerate() {
            let at = self.corners.map(|c| c[axis]);
            let lo = at.into_iter().fold(f32::INFINITY, f32::min);
            let hi = at.into_iter().fold(f32::NEG_INFINITY, f32::max);
            // An outline runs past its picture, so the outermost cuts take it in.
            let from = if from <= 0.0 { lo } else { from };
            if hi < from || lo > to || (lo < hi && (hi == from || lo == to)) {
                return None;
            }
            for c in &mut out.corners {
                c[axis] = c[axis].clamp(from, to);
            }
            // Only a picture's own faces run across the texture; a side takes one column or row of it.
            if self.normal[2] != 0.0 {
                let (a, b) = (self.uv[axis], self.uv[axis + 2]);
                let uv = |v: f32| a + (b - a) * ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
                (out.uv[axis], out.uv[axis + 2]) = (uv(from), uv(to));
            }
        }
        Some(out)
    }

    /// Makes room for a line `by` texture pixels wide around a front or back face. None goes under the feet.
    fn widen(&mut self, by: f32) {
        self.line = by;
        for (c, [dx, dy]) in
            self.corners
                .iter_mut()
                .zip([[-by, -by], [by, -by], [by, 0.0], [-by, 0.0]])
        {
            c[0] += dx;
            c[1] += dy;
        }
        let (u, v) = (by / ATLAS_W as f32, by / ATLAS_H as f32);
        self.uv[0] -= u;
        self.uv[1] -= v;
        self.uv[2] += u;
    }
}

/// Front and back faces, then the side faces along every edge of the silhouette.
/// `top` is a strip whose colors cap the sprite's columns; packed sprites carry their own, the editor's are passed in.
fn faces(art: Art, reach: Reach, top: Option<Art>) -> Held<Face> {
    static OWN: [OnceLock<Vec<Vec<Face>>>; 2] = [OnceLock::new(), OnceLock::new()];
    if !art.is_live() && top != art.top() && !top.is_some_and(Art::is_live) {
        return STYLED.of((art, reach, top, Depth::Edge, Outline::None), || {
            let (rect, strip) = (art.rect(), top.map(Art::rect));
            extrude(&art::pixels(), rect, reach, strip, false, art.texels())
        });
    }
    if art.is_live() || top != art.top() {
        return art::with_pixels(art, |pixels| {
            extrude(
                pixels,
                art.rect(),
                reach,
                top.map(Art::rect),
                false,
                art.texels(),
            )
        })
        .into();
    }
    let work_out = |a: Art, pixels: &[u8]| {
        extrude(
            pixels,
            a.rect(),
            reach,
            a.top().map(Art::rect),
            false,
            a.texels(),
        )
    };
    let own = &OWN[reach as usize];
    let all = if crate::data::is_shared() {
        own.get().filter(|_| art::as_own(art))
    } else {
        Some(own.get_or_init(|| {
            let pixels = art::pixels();
            (0..art::count() as u16)
                .map(|i| work_out(Art(i), &pixels))
                .collect()
        }))
    };
    match all {
        Some(all) => Held::Own(&all[art.0 as usize]),
        None => SHAPES[reach as usize].of(art, || work_out(art, &art::pixels())),
    }
}

/// `faces` of a sprite drawn in `style`.
fn figure_faces(art: Art, reach: Reach, top: Option<Art>, style: Style) -> Held<Face> {
    let (mut depth, outline) = (style.depth(), style.outline());
    if depth == Depth::Tops || depth.painted() && top.is_none() {
        depth = Depth::Edge;
    }
    if depth == Depth::Edge && outline == Outline::None {
        return faces(art, reach, top);
    }
    let make = |pixels: &[u8]| {
        let (rect, d) = (art.rect(), art.texels());
        let (strip, on_sides) = (top.map(Art::rect), depth == Depth::TopsSides);
        let mut all = extrude(pixels, rect, reach, strip, on_sides, d);
        if depth == Depth::Black {
            all.truncate(2);
            all.extend(rim::sides(pixels, rect, d));
        }
        all[..2]
            .iter_mut()
            .for_each(|f| f.widen(outline.width() * d as f32));
        all
    };
    if art.is_live() {
        return art::with_pixels(art, make).into();
    }
    STYLED.of((art, reach, top, depth, outline), || make(&art::pixels()))
}

/// A shape worked out once for each key, for the data set in use.
struct Shapes<K, T: 'static>(ForSet<Mutex<HashMap<K, Arc<[T]>>>>);

impl<K: Eq + Hash, T> Shapes<K, T> {
    const fn new() -> Self {
        Shapes(ForSet::new())
    }

    fn of(&self, key: K, make: impl FnOnce() -> Vec<T>) -> Held<T> {
        let all = self.0.get_or_init(Default::default);
        let mut all = all.lock().unwrap_or_else(|e| e.into_inner());
        Held::Shared(all.entry(key).or_insert_with(|| make().into()).clone())
    }
}

/// Whole sprites' faces by `Reach`, for a host's data.
static SHAPES: [Shapes<Art, Face>; 2] = [Shapes::new(), Shapes::new()];
/// Whole sprites' faces by style, with their strips.
static STYLED: Shapes<(Art, Reach, Option<Art>, Depth, Outline), Face> = Shapes::new();
static PARTS: Shapes<(Art, [u16; 2]), Face> = Shapes::new();
static CARVED: Shapes<Carving, carve::Quad> = Shapes::new();
static ENDS: Shapes<Art, f32> = Shapes::new();

pub(crate) fn drop_shared_shapes() {
    SHAPES.iter().for_each(|s| s.0.clear());
    STYLED.0.clear();
    PARTS.0.clear();
    CARVED.0.clear();
    ENDS.0.clear();
}

/// The crop cells the 3D view stands from where the player looks, and the cards their columns take.
pub(super) fn crops_in_view(h: &Harvest) -> (usize, usize) {
    let forward = Vec3::new(h.eye().view_yaw.cos(), 0.0, h.eye().view_yaw.sin());
    let p = world(h.eye().pos);
    let r = VIEW_RADIUS as i32;
    let (cx, cz) = (p.x as i32, p.z as i32);
    let (mut cells, mut cards) = (0, 0);
    for ty in (cz - r).max(0)..(cz + r).min(h.map.h as i32) {
        for tx in (cx - r).max(0)..(cx + r).min(h.map.w as i32) {
            let d = Vec3::new(tx as f32 + 0.5, 0.0, ty as f32 + 0.5) - p;
            if let Some(stalk) = h
                .map
                .standing(tx as usize, ty as usize)
                .filter(|_| d.length() < VIEW_RADIUS && d.dot(forward) > -4.0)
            {
                cells += 1;
                cards += stalk.tall as usize;
            }
        }
    }
    (cells, cards)
}

/// A sprite's clear rows under and over its picture, in game pixels, so a crop's stacked cards meet picture on
/// picture.
fn clear_ends(a: Art) -> [f32; 2] {
    static ALL: OnceLock<Vec<[f32; 2]>> = OnceLock::new();
    let scan = |pixels: &[u8], a: Art| {
        let [x, y, w, h] = a.rect().map(usize::from);
        let clear = |row: usize| {
            (x..x + w).all(|c| pixels[((y + row) * art::ATLAS_W as usize + c) * 4 + 3] == 0)
        };
        let under = (0..h).rev().take_while(|&r| clear(r)).count();
        let over = if under == h {
            0
        } else {
            (0..h).take_while(|&r| clear(r)).count()
        };
        let d = a.texels() as f32;
        [under as f32 / d, over as f32 / d]
    };
    if a.is_live() {
        return art::with_pixels(a, |p| scan(p, a));
    }
    if crate::data::is_shared() {
        let ends = ENDS.of(a, || scan(&art::pixels(), a).to_vec());
        return [ends[0], ends[1]];
    }
    let all = ALL.get_or_init(|| {
        let pixels = art::pixels();
        (0..art::count() as u16)
            .map(|i| scan(&pixels, Art(i)))
            .collect()
    });
    all.get(a.0 as usize)
        .copied()
        .unwrap_or_else(|| scan(&art::pixels(), a))
}

/// How far inside the outline an extrusion's sides look for their color.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Reach {
    /// One pixel on top, so a character's top stays its hair rather than reaching the shirt or face below, and
    /// none on its sides, which take the outline rather than the shirt just inside a thin one.
    Thin = 0,
    /// Three pixels: a building's side skips a thick dark border to show its planks.
    Deep = 1,
}

/// Runs of a strip column's rows, from one up to another, each painted or clear.
type Bands = Vec<(i32, i32, bool)>;

/// How far a side's face can run from `from`, below `to`. `at` is whether a pixel is on the side's edge, false for one
/// inside the sprite, where the face is hidden, and None for one that ends the run.
pub(super) fn side_run(from: i32, to: i32, at: impl Fn(i32) -> Option<bool>) -> i32 {
    let run = (from..to).map_while(|k| at(k).map(|edge| (k, edge)));
    run.filter(|r| r.1).last().map_or(0, |(k, _)| k + 1 - from)
}

/// The faces of the sprite at `rect` in `pixels`, `d` texture pixels to a game pixel: the front and back at full
/// detail, and the sides along its outline. A detailed sprite's sides share faces wherever that draws the same, as its
/// outline has more steps. `top` colors the depth over each column, front row first, and with `painted` the sides too.
fn extrude(
    pixels: &[u8],
    rect: [u16; 4],
    reach: Reach,
    top: Option<[u16; 4]>,
    painted: bool,
    d: u8,
) -> Vec<Face> {
    let [rx, ry, w, h] = rect.map(|v| v as i32);
    let d = d.max(1) as i32;
    let solid = |x: i32, y: i32| {
        x >= 0
            && y >= 0
            && x < w
            && y < h
            && pixels[(((ry + y) * ATLAS_W as i32 + rx + x) * 4 + 3) as usize] > 0
    };
    let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
    let u = |x: i32| (rx + x) as f32 / aw;
    let v = |y: i32| (ry + y) as f32 / ah;
    let (wf, hf) = (w as f32, h as f32);
    let full = [u(0), v(0), u(w), v(h)];
    let mut out = vec![
        Face {
            corners: [
                [0.0, 0.0, 0.0],
                [wf, 0.0, 0.0],
                [wf, hf, 0.0],
                [0.0, hf, 0.0],
            ],
            uv: full,
            normal: [0.0, 0.0, -1.0],
            dark: false,
            line: 0.0,
        },
        Face {
            corners: [
                [0.0, 0.0, 1.0],
                [wf, 0.0, 1.0],
                [wf, hf, 1.0],
                [0.0, hf, 1.0],
            ],
            uv: full,
            normal: [0.0, 0.0, 1.0],
            dark: false,
            line: 0.0,
        },
    ];
    // Runs of edge pixels become one face each, textured with the pixels just inside the outline
    // stretched along the depth, so a wall's side shows its planks rather than its black border.
    let dark = |x: i32, y: i32| {
        let i = (((ry + y) * ATLAS_W as i32 + rx + x) * 4) as usize;
        pixels[i] as u32 + pixels[i + 1] as u32 + pixels[i + 2] as u32 <= 40
    };
    let inside = |x: i32, y: i32, dx: i32, dy: i32| {
        let steps = d * match reach {
            Reach::Thin if dx != 0 => 1,
            Reach::Thin => 2,
            Reach::Deep => 4,
        };
        (0..steps)
            .map(|k| (x + dx * k, y + dy * k))
            .find(|&(ix, iy)| solid(ix, iy) && !dark(ix, iy))
            .unwrap_or((x, y))
    };
    // How many of a side's first `n` pixels one face can color, and the column or row it takes them from: `own` gives
    // each pixel's, None when hidden. A detailed sprite may use any column or row that draws the same.
    let shared = |n: i32,
                  lines: i32,
                  own: &dyn Fn(i32) -> Option<i32>,
                  at: &dyn Fn(i32, i32) -> (i32, i32)| {
        let first = own(0).unwrap_or(0);
        if d == 1 {
            let same = (0..n).take_while(|&k| own(k) == Some(first));
            return (same.count() as i32, first);
        }
        let color = |k: i32, line: i32| {
            let (x, y) = at(k, line);
            let i = (((ry + y) * ATLAS_W as i32 + rx + x) * 4) as usize;
            &pixels[i..i + 4]
        };
        let wanted: Vec<_> = (0..n).map(|k| own(k).map(|line| color(k, line))).collect();
        let mut best = (0, first);
        for line in std::iter::once(first).chain(0..lines) {
            let same =
                (0..n).take_while(|&k| wanted[k as usize].is_none_or(|c| c == color(k, line)));
            let to = same.filter(|&k| wanted[k as usize].is_some()).last();
            if let Some(k) = to.filter(|&k| k >= best.0) {
                best = (k + 1, line);
            }
        }
        best
    };
    // Whether strip pixel (c, r) is painted.
    let strip = top.map(|s| s.map(|v| v as i32));
    let inked = |c: i32, r: i32| {
        strip.is_some_and(|[tx, ty, tw, _]| {
            c < tw && pixels[(((ty + r) * ATLAS_W as i32 + tx + c) * 4 + 3) as usize] > 0
        })
    };
    let rows = strip.map_or(0, |s| s[3]);
    // A strip column's runs of rows, each painted or clear, where any is painted.
    let bands = |c: i32| {
        let mut runs = Bands::new();
        for r in 0..rows {
            let on = inked(c, r);
            match runs.last_mut() {
                Some(run) if run.2 == on => run.1 = r + 1,
                _ => runs.push((r, r + 1, on)),
            }
        }
        runs.iter().any(|r| r.2).then_some(runs)
    };
    let deep = |r: i32| r as f32 / rows as f32;
    // The strip's texture rows from front to back, a single one by its middle.
    let along = |a: i32, b: i32| {
        let ty = strip.map_or(0, |s| s[1]) as f32;
        let inset = if b == a + 1 { 0.5 } else { 0.0 };
        [(ty + a as f32 + inset) / ah, (ty + b as f32 - inset) / ah]
    };
    let across = |c: i32| (strip.map_or(0, |s| s[0]) as f32 + c as f32 + 0.5) / aw;
    for x in 0..w {
        for (side, at, nx) in [(-1, x, -1.0), (1, x + 1, 1.0)] {
            let edge = |y: i32| solid(x, y) && !solid(x + side, y);
            let runs = painted.then(|| bands(x)).flatten();
            let mut y = 0;
            while y < h {
                if !edge(y) {
                    y += 1;
                    continue;
                }
                let y0 = y;
                let most = side_run(y0, h, |y| match edge(y) {
                    true => Some(true),
                    false => (d > 1 && solid(x, y)).then_some(false),
                });
                let (n, col) = if runs.as_ref().is_some_and(|r| r.iter().all(|r| r.2)) {
                    (most, x)
                } else {
                    shared(
                        most,
                        w,
                        &|k| edge(y0 + k).then(|| inside(x, y0 + k, -side, 0).0),
                        &|k, c| (c, y0 + k),
                    )
                };
                y += n;
                let xf = at as f32;
                let uc = (rx as f32 + col as f32 + 0.5) / aw;
                let whole = [(0, 1, false)];
                for &(r0, r1, on) in runs.as_deref().unwrap_or(&whole) {
                    let (za, zb) = if runs.is_none() {
                        (0.0, 1.0)
                    } else {
                        (deep(r0), deep(r1))
                    };
                    let (fa, fb) = (y0 as f32, y as f32);
                    let (corners, uv) = if on {
                        let (us, [va, vb]) = (across(x), along(r0, r1));
                        (
                            [[xf, fa, zb], [xf, fb, zb], [xf, fb, za], [xf, fa, za]],
                            [us, vb, us, va],
                        )
                    } else {
                        (
                            [[xf, fa, za], [xf, fa, zb], [xf, fb, zb], [xf, fb, za]],
                            [uc, v(y0), uc, v(y)],
                        )
                    };
                    out.push(Face {
                        corners,
                        uv,
                        normal: [nx, 0.0, 0.0],
                        dark: false,
                        line: 0.0,
                    });
                }
            }
        }
    }
    let strip_x = strip.map_or(0, |s| s[0]) as f32;
    for y in 0..h {
        for (side, at, ny) in [(-1, y, 1.0), (1, y + 1, -1.0)] {
            let edge = |x: i32| solid(x, y) && !solid(x, y + side);
            let cap = |x: i32| (side == -1).then(|| bands(x)).flatten();
            let mut x = 0;
            while x < w {
                if !edge(x) {
                    x += 1;
                    continue;
                }
                let (x0, runs) = (x, cap(x));
                let most = side_run(x0, w, |x| match edge(x) {
                    true => (cap(x) == runs).then_some(true),
                    false => (d > 1 && solid(x, y)).then_some(false),
                });
                // A plain sprite's strip colors each column in a face of its own.
                let most = if d == 1 && runs.is_some() { 1 } else { most };
                let (n, row) = if runs.as_ref().is_some_and(|r| r.iter().all(|r| r.2)) {
                    (most, y)
                } else {
                    shared(
                        most,
                        h,
                        &|k| edge(x0 + k).then(|| inside(x0 + k, y, 0, -side).1),
                        &|k, r| (x0 + k, r),
                    )
                };
                x += n;
                let (yf, xa, xb) = (at as f32, x0 as f32, x as f32);
                let own = (ry as f32 + row as f32 + 0.5) / ah;
                let whole = [(0, 1, false)];
                for &(r0, r1, on) in runs.as_deref().unwrap_or(&whole) {
                    let (za, zb) = if runs.is_none() {
                        (0.0, 1.0)
                    } else {
                        (deep(r0), deep(r1))
                    };
                    let uv = if on {
                        let [va, vb] = along(r0, r1);
                        if rows < 2 && n == 1 {
                            [across(x0), vb, across(x0), va]
                        } else {
                            [(strip_x + xa) / aw, vb, (strip_x + xb) / aw, va]
                        }
                    } else {
                        [u(x0), own, u(x), own]
                    };
                    out.push(Face {
                        corners: [[xa, yf, zb], [xb, yf, zb], [xb, yf, za], [xa, yf, za]],
                        uv,
                        normal: [0.0, ny, 0.0],
                        dark: false,
                        line: 0.0,
                    });
                }
            }
        }
    }
    out
}

/// Where a standing sprite goes: `origin` is its front bottom-left corner, `right` runs along its width,
/// `up` along its height and `back` into its depth, `depth` world units deep. Scaling `right` or `up` stretches it.
struct Pose {
    origin: Vec3,
    right: Vec3,
    up: Vec3,
    back: Vec3,
    depth: f32,
    tint: [f32; 3],
    reach: Reach,
    top: Option<Art>,
    style: Style,
    /// How far the picture its back shows is in the texture from the one its front does; None mirrors the front's.
    behind: Option<[f32; 2]>,
}

impl Pose {
    fn upright(origin: Vec3, right: Vec3, back: Vec3, depth: f32) -> Self {
        Self {
            origin,
            right,
            up: Vec3::Y,
            back,
            depth,
            tint: [1.0; 3],
            reach: Reach::Deep,
            top: None,
            style: Style::default(),
            behind: None,
        }
    }
}

/// How far a sprite's back is from what it stands up in the texture, for `Pose::behind`.
fn behind(a: Art) -> Option<[f32; 2]> {
    let ([x, y, ..], [bx, by, ..]) = (a.solid().rect(), a.back()?.rect());
    let by_side = |to: u16, from: u16, size: u32| (f32::from(to) - f32::from(from)) / size as f32;
    Some([by_side(bx, x, ATLAS_W), by_side(by, y, ATLAS_H)])
}

/// Places a sprite standing on the ground; without its sides when `solid` is false.
/// Faces turned away from `eye` are left out: every extrusion is closed, so they would be hidden anyway,
/// and alpha-tested fragments cost full price on the device's GPU.
fn stand(out: &mut Vec<Card>, eye: Vec3, art: Art, flip: bool, pose: Pose, solid: bool) {
    let all = figure_faces(art, pose.reach, pose.top, pose.style);
    let sides = all.partition_point(|f| f.normal[2] != 0.0);
    let [_, _, w, h] = art.rect().map(f32::from);
    place(
        out,
        eye,
        if solid { &all[..] } else { &all[..sides] },
        [w, h],
        1.0 / art.texels() as f32,
        flip,
        pose,
    );
}

/// Places extruded faces of a picture `w` by `h` texture pixels, `k` game pixels each, as `stand` does.
#[allow(clippy::too_many_arguments)]
fn place(
    out: &mut Vec<Card>,
    eye: Vec3,
    used: &[Face],
    [w, h]: [f32; 2],
    k: f32,
    flip: bool,
    pose: Pose,
) {
    let Pose {
        origin,
        right,
        up,
        back,
        depth,
        tint,
        behind,
        ..
    } = pose;
    let (rn, un) = (right.normalize_or_zero(), up.normalize_or_zero());
    for f in used {
        let place = |[x, y, z]: [f32; 3]| {
            let x = if flip { w - x } else { x };
            origin + right * (x * k * PX) + up * ((h - y) * k * PX) + back * (z * depth)
        };
        let n = f.normal;
        let normal = rn * if flip { -n[0] } else { n[0] } + un * n[1] + back * n[2];
        let mut corners = f.corners.map(place);
        if normal.dot(eye - corners[0]) > 0.0 {
            let (tint, mut uv) = if f.dark {
                (LINE_COLOR, white())
            } else {
                (tint, f.uv)
            };
            if let Some([u, v]) = behind.filter(|_| n[2] > 0.0 && !f.dark) {
                uv = [uv[0] + u, uv[1] + v, uv[2] + u, uv[3] + v];
                // Turned about in place of its texture: a line's picture is looked up left to right.
                corners = [corners[1], corners[0], corners[3], corners[2]];
            }
            out.push(Card {
                tint,
                line: f.line,
                ..Card::new(corners, uv, normal)
            });
        }
    }
}

/// Puts a sprite fixed to the map, with its left edge at `left` and its bottom row meeting the ground at `base`,
/// both in map pixels, tinted by `tint`. Figures turn to face the camera, so the caller draws those.
fn fixed(out: &mut Vec<Card>, eye: Vec3, a: Art, how: Stand, left: f32, base: f32, tint: [f32; 3]) {
    match how {
        Stand::Prop { depth } => stand(
            out,
            eye,
            a.solid(),
            false,
            Pose {
                tint,
                style: a.style(),
                top: a.top(),
                behind: behind(a),
                ..Pose::upright(
                    Vec3::new(left * PX, 0.0, base * PX),
                    Vec3::X,
                    -Vec3::Z,
                    depth * PX,
                )
            },
            true,
        ),
        // The sprite is the roof, its top row to the north, and its edges run down to the ground.
        // Colors cleared in 3D stay on the ground beneath it.
        Stand::Slab { height, lift } => {
            if a.solid() != a && lift == 0.0 {
                flat(
                    out,
                    a,
                    left * PX,
                    (base - a.h()) * PX,
                    DECAL_LIFT + 0.006,
                    tint,
                );
            }
            let center = Vec3::new((left + a.w() / 2.0) * PX, 0.0, (base - a.h() / 2.0) * PX);
            lying(out, eye, a, center, 0.0, height, lift, tint);
        }
        Stand::Ground => flat(
            out,
            a,
            left * PX,
            (base - a.h()) * PX,
            DECAL_LIFT + 0.006,
            tint,
        ),
        Stand::Turned { east, depth } => {
            turned(out, eye, a, east, depth, left, base - a.h(), tint, 0.0)
        }
        Stand::Carve { .. } => carved(
            out,
            eye,
            Carving::of(a, how).unwrap(),
            Vec3::new(left * PX, 0.0, (base - a.h()) * PX),
        ),
        Stand::Fold { rows } => folded(out, eye, a, rows, left, base, tint),
        Stand::Figure { .. } => {}
    }
}

/// Where a placed prop stands in 3D: its frame now and how that stands, and the middle of its box on the ground and
/// the box's size across and down, in world units.
fn placed(prop: &super::map::Prop, t: f32) -> (Art, Stand, Vec3, [f32; 2]) {
    let a = prop.frame(t);
    let how = a.stand().unwrap_or(Stand::Prop { depth: prop.depth });
    let bottom = prop.y + a.h();
    let (middle, deep) = match how {
        Stand::Prop { depth } => (
            Vec3::new(
                (prop.x + a.w() * 0.5) * PX,
                0.0,
                (prop.base - depth * 0.5) * PX,
            ),
            depth,
        ),
        Stand::Fold { rows } => {
            let roof = roof_depth(a, rows);
            (
                Vec3::new(
                    (prop.x + a.w() * 0.5) * PX,
                    0.0,
                    (prop.base - roof * 0.5) * PX,
                ),
                roof,
            )
        }
        _ => (
            Vec3::new(
                (prop.x + a.w() * 0.5) * PX,
                0.0,
                (bottom - a.h() * 0.5) * PX,
            ),
            a.h(),
        ),
    };
    (a, how, middle, [a.w() * PX, deep * PX])
}

/// How sprite `a` stands once photo mode drops it in: as it says, else upright as deep as the map would make it.
pub(super) fn drop_stand(a: Art) -> Stand {
    match a.stand() {
        None | Some(Stand::Figure { .. }) => Stand::Prop {
            depth: super::map::depth_of(a),
        },
        Some(how) => how,
    }
}

/// Stands sprite `a` as `how` says, the middle of its box on the ground at `at` in map pixels, turned `angle` radians
/// round it: a prop photo mode drops in.
pub(super) fn dropped(
    out: &mut Vec<Card>,
    eye: Vec3,
    a: Art,
    how: Stand,
    at: [f32; 2],
    angle: f32,
) {
    let deep = match how {
        Stand::Prop { depth } => depth,
        Stand::Fold { rows } => roof_depth(a, rows),
        _ => a.h(),
    };
    let (center, (s, c)) = (world(at), angle.sin_cos());
    let turn = |v: Vec3| Vec3::new(v.x * c - v.z * s, v.y, v.x * s + v.z * c);
    let d = eye - center;
    let mut own = Vec::new();
    fixed(
        &mut own,
        Vec3::new(d.x * c + d.z * s, d.y, d.z * c - d.x * s),
        a,
        how,
        -a.w() / 2.0,
        deep / 2.0,
        [1.0; 3],
    );
    out.extend(own.into_iter().map(|k| Card {
        corners: k.corners.map(|v| center + turn(v)),
        normal: turn(k.normal),
        ..k
    }));
}

/// The faces of part of a sprite, the rows `rows` of its own grid, extruded as `stand` extrudes a whole one; worked out
/// once for packed sprites and every time for live ones.
fn part_faces(a: Art, rows: [u16; 2]) -> Held<Face> {
    let ([rx, ry, w, h], d) = (a.rect(), a.texels());
    let [top, bottom] = rows.map(|r| (r * u16::from(a.detail().block())).min(h));
    let rect = [rx, ry + top, w, bottom - top];
    if a.is_live() {
        return art::with_pixels(a, |px| extrude(px, rect, Reach::Deep, None, false, d)).into();
    }
    PARTS.of((a, rows), || {
        extrude(&art::pixels(), rect, Reach::Deep, None, false, d)
    })
}

/// How many whole rows of its own grid a sprite has.
fn own_rows(a: Art) -> u16 {
    (a.h() * f32::from(a.detail().grid)) as u16
}

/// The top row, on its own grid, of a sprite folded at game row `rows`: the rows above it its roof, the rest its front.
fn fold_row(a: Art, rows: f32) -> u16 {
    let row = (rows * f32::from(a.detail().grid)) as u16;
    row.clamp(1, own_rows(a).saturating_sub(1).max(1))
}

/// How deep the roof of a sprite folded at game row `rows` reaches, in game pixels.
fn roof_depth(a: Art, rows: f32) -> f32 {
    f32::from(fold_row(a, rows)) / f32::from(a.detail().grid)
}

/// Stands a sprite folded at row `rows`: below it upright as the front, extruded back as deep as the rows above it, and
/// those laid flat over it as the roof, with its left edge at `left` and its bottom row meeting the ground at `base`.
fn folded(out: &mut Vec<Card>, eye: Vec3, a: Art, rows: f32, left: f32, base: f32, tint: [f32; 3]) {
    let (fold, h) = (fold_row(a, rows), own_rows(a));
    let grid = f32::from(a.detail().grid);
    let (roof, wall) = (f32::from(fold) / grid, f32::from(h - fold) / grid);
    let (d, front) = (f32::from(a.texels()), Vec3::new(left * PX, 0.0, base * PX));
    let w = a.rect()[2] as f32;
    place(
        out,
        eye,
        &part_faces(a, [fold, h]),
        [w, wall * d],
        1.0 / d,
        false,
        Pose {
            tint,
            behind: behind(a).filter(|_| a.solid() == a),
            ..Pose::upright(front, Vec3::X, -Vec3::Z, roof * PX)
        },
    );
    let pose = Pose {
        origin: front + Vec3::Y * ((wall + 1.0) * PX),
        right: Vec3::X,
        up: -Vec3::Z,
        back: -Vec3::Y,
        depth: PX,
        tint,
        reach: Reach::Deep,
        top: None,
        style: Style::default(),
        behind: None,
    };
    place(
        out,
        eye,
        &part_faces(a, [0, fold]),
        [w, roof * d],
        1.0 / d,
        false,
        pose,
    );
}

/// Lays a sprite's 3D copy flat around `center` on the ground, its top row to the north turned `angle` as the 2D
/// view turns it, as a plate `height` map pixels thick whose underside floats `lift` up.
#[allow(clippy::too_many_arguments)]
fn lying(
    out: &mut Vec<Card>,
    eye: Vec3,
    a: Art,
    center: Vec3,
    angle: f32,
    height: f32,
    lift: f32,
    tint: [f32; 3],
) {
    let (right, down) = (
        Vec3::new(angle.cos(), 0.0, angle.sin()),
        Vec3::new(-angle.sin(), 0.0, angle.cos()),
    );
    let corner = center - right * (a.w() / 2.0 * PX) + down * (a.h() / 2.0 * PX);
    let origin = Vec3::new(corner.x, (lift + height) * PX, corner.z);
    let pose = Pose {
        origin,
        right,
        up: -down,
        back: -Vec3::Y,
        depth: height * PX,
        tint,
        reach: Reach::Deep,
        top: None,
        style: Style::default(),
        behind: None,
    };
    stand(out, eye, a.solid(), false, pose, true);
}

/// Stands `east` upright running north from the bottom of `a`, a sprite drawn from above with its top-left at
/// `left`, `top` in map pixels, centered on `a`'s outline from above and `depth` thick, or as thick as the outline,
/// and stretched `reach` pixels further south.
#[allow(clippy::too_many_arguments)]
fn turned(
    out: &mut Vec<Card>,
    eye: Vec3,
    a: Art,
    east: Art,
    depth: Option<f32>,
    left: f32,
    top: f32,
    tint: [f32; 3],
    reach: f32,
) {
    let (x0, x1) = art::with_outline(a, |solid, [w, h]| {
        let filled = |x: usize| (0..h).any(|y| solid(x, y));
        let grid = f32::from(a.detail().grid);
        (
            (0..w).find(|&x| filled(x)).unwrap_or(0) as f32 / grid,
            (0..w).rev().find(|&x| filled(x)).map_or(w, |x| x + 1) as f32 / grid,
        )
    });
    let depth = depth.unwrap_or(x1 - x0);
    let origin = Vec3::new(
        (left + (x0 + x1 - depth) / 2.0) * PX,
        0.0,
        (top + a.h() + reach) * PX,
    );
    let stretch = (a.h() + reach) / a.h();
    stand(
        out,
        eye,
        east.solid(),
        false,
        Pose {
            tint,
            ..Pose::upright(origin, -Vec3::Z * stretch, Vec3::X, depth * PX)
        },
        true,
    );
}

/// The pictures a solid is carved from, as `carve::Views` takes them: `top` colors it from above.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Carving {
    top: Art,
    footprint: Option<Art>,
    south: Art,
    east: Art,
    north: Option<Art>,
    west: Option<Art>,
}

impl Carving {
    fn of(a: Art, how: Stand) -> Option<Self> {
        let Stand::Carve {
            footprint,
            roof,
            south,
            east,
            north,
            west,
        } = how
        else {
            return None;
        };
        // A roof colors the top in the sprite's place, which then only shapes it, unless a footprint does.
        Some(Self {
            top: roof.unwrap_or(a),
            footprint: footprint.or(roof.map(|_| a)),
            south,
            east,
            north,
            west,
        })
    }
}

/// How many faces a sprite standing as `how` is drawn with, before those turned from the camera are left out.
pub(super) fn quads(a: Art, how: Stand) -> usize {
    match how {
        Stand::Prop { .. } => figure_faces(a.solid(), Reach::Deep, a.top(), a.style()).len(),
        Stand::Slab { lift, .. } => {
            faces(a.solid(), Reach::Deep, None).len() + (a.solid() != a && lift == 0.0) as usize
        }
        Stand::Ground => 1,
        Stand::Turned { east, .. } => faces(east.solid(), Reach::Deep, None).len(),
        Stand::Carve { .. } => carving(Carving::of(a, how).unwrap()).len(),
        Stand::Figure { .. } => figure_faces(a, Reach::Thin, a.top(), a.style()).len(),
        Stand::Fold { rows } => {
            let fold = fold_row(a, rows);
            part_faces(a, [0, fold]).len() + part_faces(a, [fold, own_rows(a)]).len()
        }
    }
}

/// The most live carvings kept at once.
const LIVE_CARVINGS: usize = 256;

/// A live sprite's rect and detail, with its pixels.
type LiveFace = (([u16; 4], crate::detail::Detail), Vec<u8>);

/// A carving of live sprites, kept while they are drawn the same.
struct LiveCarving {
    /// The `art::live_generation` it was last found the same in.
    generation: u64,
    from: Vec<Option<LiveFace>>,
    quads: Vec<carve::Quad>,
}

/// The pixels of `rect` in the texture `px`.
fn cut_out(px: &[u8], rect: [u16; 4]) -> Vec<u8> {
    let [x, y, w, h] = rect.map(usize::from);
    let rows: Vec<&[u8]> = (y..y + h)
        .map(|row| &px[(row * ATLAS_W as usize + x) * 4..][..w * 4])
        .collect();
    rows.concat()
}

/// The carved solid for a sprite and its views, worked out once for packed sprites, and for live ones once each
/// time the editor repacks them.
fn carving(c: Carving) -> Held<carve::Quad> {
    let view = |a: Art| (a.rect(), a.detail());
    let views = carve::Views {
        top: view(c.top),
        footprint: c.footprint.map(view),
        south: view(c.south),
        east: view(c.east),
        north: c.north.map(view),
        west: c.west.map(view),
    };
    if c.top.is_live() {
        static LIVE_CACHE: OnceLock<Mutex<HashMap<Carving, LiveCarving>>> = OnceLock::new();
        let generation = art::live_generation();
        let mut live = LIVE_CACHE.get_or_init(Default::default).lock().unwrap();
        if let Some(kept) = live.get(&c).filter(|k| k.generation == generation) {
            return kept.quads.clone().into();
        }
        let faces = [
            Some(c.top),
            c.footprint,
            Some(c.south),
            Some(c.east),
            c.north,
            c.west,
        ];
        let from: Vec<_> = faces
            .map(|a| a.map(|a| (view(a), art::with_pixels(a, |px| cut_out(px, a.rect())))))
            .into();
        let quads = match live.remove(&c).filter(|k| k.from == from) {
            Some(kept) => kept.quads,
            None => art::with_pixels(c.top, |px| carve::carve(px, ATLAS_W as usize, &views)),
        };
        if live.len() >= LIVE_CARVINGS {
            live.clear();
        }
        let kept = LiveCarving {
            generation,
            from,
            quads: quads.clone(),
        };
        live.insert(c, kept);
        return quads.into();
    }
    CARVED.of(c, || carve::carve(&art::pixels(), ATLAS_W as usize, &views))
}

/// Places a carved solid with its north-west ground corner at `origin`.
fn carved(out: &mut Vec<Card>, eye: Vec3, c: Carving, origin: Vec3) {
    let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
    for q in carving(c).iter() {
        let corners = q.corners.map(|[x, y, z]| origin + Vec3::new(x, y, z) * PX);
        let normal = Vec3::from(q.normal);
        if normal.dot(eye - corners[0]) > 0.0 {
            let [u0, v0, u1, v1] = q.uv;
            out.push(Card::new(
                corners,
                [u0 / aw, v0 / ah, u1 / aw, v1 / ah],
                normal,
            ));
        }
    }
}

/// Lays a sprite flat on the ground with its top-left at (x, z), lifted by `lift`.
fn flat(out: &mut Vec<Card>, art: Art, x: f32, z: f32, lift: f32, tint: [f32; 3]) {
    let [rx, ry, w, h] = art.rect().map(f32::from);
    let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
    let (x1, z1) = (x + art.w() * PX, z + art.h() * PX);
    let corners = [
        Vec3::new(x, lift, z),
        Vec3::new(x1, lift, z),
        Vec3::new(x1, lift, z1),
        Vec3::new(x, lift, z1),
    ];
    out.push(Card {
        tint,
        ..Card::new(
            corners,
            [rx / aw, ry / ah, (rx + w) / aw, (ry + h) / ah],
            Vec3::Y,
        )
    });
}

/// The middle of the white square, so filtering never reaches its edge.
fn white() -> [f32; 4] {
    let [rx, ry, w, h] = art::WHITE.rect().map(f32::from);
    let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
    [
        (rx + w * 0.25) / aw,
        (ry + h * 0.25) / ah,
        (rx + w * 0.75) / aw,
        (ry + h * 0.75) / ah,
    ]
}

/// A solid square of color facing the camera, `size` world units across, centered on `at`.
fn speck(out: &mut Vec<Card>, at: Vec3, size: f32, right: Vec3, color: [f32; 3], glow: f32) {
    let (r, u) = (right * (size / 2.0), Vec3::Y * (size / 2.0));
    let uv = white();
    let corners = [at - r + u, at + r + u, at + r - u, at - r - u];
    out.push(Card {
        tint: color,
        glow,
        ..Card::new(corners, uv, right.cross(Vec3::Y))
    });
}

/// A bullet's tracer from `head` back to `tail`: one unbroken ribbon facing `eye` that thins and dims toward the
/// tail, with a white-hot core along its front.
fn tracer(out: &mut Vec<Card>, eye: Vec3, head: Vec3, tail: Vec3, width: f32, color: [f32; 3]) {
    const SEGMENTS: usize = 3;
    let along = head - tail;
    let side = along.cross(head - eye).normalize_or_zero();
    if side == Vec3::ZERO {
        return;
    }
    let normal = (eye - head).normalize_or_zero();
    let uv = white();
    let point = |k: f32| {
        (
            head - along * k,
            side * (width * super::effects::Shot::taper(k).0 / 2.0),
        )
    };
    for i in 0..SEGMENTS {
        let (k0, k1) = (i as f32 / SEGMENTS as f32, (i + 1) as f32 / SEGMENTS as f32);
        let ((a, sa), (b, sb)) = (point(k0), point(k1));
        let bright = super::effects::Shot::taper((k0 + k1) / 2.0).1;
        out.push(Card {
            tint: color.map(|c| c * bright),
            glow: 1.0,
            ..Card::new([a + sa, b + sb, b - sb, a - sa], uv, normal)
        });
    }
    // Nudged toward the eye so it never fights the ribbon under it for depth.
    let (front, end) = (head + normal * 0.004, head - along * 0.45 + normal * 0.004);
    let (s0, s1) = (side * (width * 0.2), side * (width * 0.06));
    out.push(Card {
        tint: [1.0; 3],
        glow: 1.0,
        ..Card::new([front + s0, end + s1, end - s1, front - s0], uv, normal)
    });
}

/// A sprite facing `eye`, stretched from `from` (its left edge) to `to` (its right), `width` across; its clear pixels
/// cut it out.
fn stretched(out: &mut Vec<Card>, eye: Vec3, from: Vec3, to: Vec3, width: f32, art: Art) {
    let side = (to - from).cross(to - eye).normalize_or_zero() * (width / 2.0);
    if side == Vec3::ZERO {
        return;
    }
    let [rx, ry, w, h] = art.rect().map(f32::from);
    let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
    let uv = [rx / aw, ry / ah, (rx + w) / aw, (ry + h) / ah];
    out.push(Card {
        glow: 1.0,
        ..Card::new(
            [from + side, to + side, to - side, from - side],
            uv,
            (eye - to).normalize_or_zero(),
        )
    });
}

/// The least of its length a pointed sprite shows, flying straight at the eye or away.
const POINTED_LEAST: f32 = 0.5;

/// A sprite centered on `at` and facing `eye`, its right edge pointing the way it flies as the eye sees it.
fn pointed(out: &mut Vec<Card>, eye: Vec3, at: Vec3, way: Vec3, art: Art, tint: [f32; 3]) {
    let normal = (eye - at).normalize_or_zero();
    let seen = |v: Vec3| v - normal * v.dot(normal);
    let flat = seen(way);
    let along = if flat.length() > 1e-3 {
        flat.normalize()
    } else {
        seen(Vec3::NEG_Y).normalize_or(Vec3::X)
    };
    let half = along * (art.w() / 2.0 * PX * flat.length().max(POINTED_LEAST));
    let up = normal.cross(along) * (art.h() / 2.0 * PX);
    let [rx, ry, w, h] = art.rect().map(f32::from);
    let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
    let uv = [rx / aw, ry / ah, (rx + w) / aw, (ry + h) / ah];
    out.push(Card {
        tint,
        ..Card::new(
            [
                at - half + up,
                at + half + up,
                at + half - up,
                at - half - up,
            ],
            uv,
            normal,
        )
    });
}

/// A sprite standing up and facing the camera, `size` across, centered on `at`.
fn sprite_speck(out: &mut Vec<Card>, at: Vec3, size: f32, right: Vec3, art: Art, glow: f32) {
    let (r, u) = (
        right * (size / 2.0),
        Vec3::Y * (size * art.h() / art.w() / 2.0),
    );
    let [rx, ry, w, h] = art.rect().map(f32::from);
    let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
    let uv = [rx / aw, ry / ah, (rx + w) / aw, (ry + h) / ah];
    out.push(Card {
        glow,
        ..Card::new(
            [at - r + u, at + r + u, at + r - u, at - r - u],
            uv,
            right.cross(Vec3::Y),
        )
    });
}

/// A flat square of color on the ground.
fn patch(out: &mut Vec<Card>, at: Vec3, size: f32, color: [f32; 3]) {
    let uv = white();
    let s = size / 2.0;
    let corners = [
        at + Vec3::new(-s, 0.0, -s),
        at + Vec3::new(s, 0.0, -s),
        at + Vec3::new(s, 0.0, s),
        at + Vec3::new(-s, 0.0, s),
    ];
    out.push(Card {
        tint: color,
        ..Card::new(corners, uv, Vec3::Y)
    });
}

/// Runs `draw`, then draws what it added `alpha` as opaque as it was.
fn faded(out: &mut Vec<Card>, alpha: f32, draw: impl FnOnce(&mut Vec<Card>)) {
    let from = out.len();
    draw(out);
    if alpha < 1.0 {
        out[from..].iter_mut().for_each(|c| c.alpha *= alpha);
    }
}

/// Runs `draw`, then turns what it added see-through to `alpha`, as one figure whose far faces don't show through it.
fn veiled(out: &mut Vec<Card>, alpha: f32, draw: impl FnOnce(&mut Vec<Card>)) {
    let from = out.len();
    faded(out, alpha, draw);
    if alpha < 1.0 {
        out[from..].iter_mut().for_each(|c| c.veil = true);
    }
}

/// `veiled` or `faded`, as `veil` says.
fn veiled_if(out: &mut Vec<Card>, alpha: f32, veil: bool, draw: impl FnOnce(&mut Vec<Card>)) {
    if veil {
        veiled(out, alpha, draw);
    } else {
        faded(out, alpha, draw);
    }
}

fn world(p: [f32; 2]) -> Vec3 {
    Vec3::new(p[0] * PX, 0.0, p[1] * PX)
}

/// Which frames show a character moving along `dir` (map space), seen by a camera looking along `forward`.
fn facing_from(dir: [f32; 2], forward: Vec3, right: Vec3) -> (Facing, bool) {
    let (a, b) = (
        dir[0] * forward.x + dir[1] * forward.z,
        dir[0] * right.x + dir[1] * right.z,
    );
    if a.abs() >= b.abs() {
        (if a > 0.0 { Facing::Back } else { Facing::Front }, false)
    } else {
        (Facing::Side, b < 0.0)
    }
}

/// The colors of the farm's `[light]`, turning to its dawn's over the last three minutes, or at the time photo mode sets.
pub struct Sky {
    pub fog: [f32; 3],
    pub ambient: [f32; 3],
    pub lantern: [f32; 3],
    /// Laid over the bottom screen's map.
    pub wash: [f32; 4],
    /// Tiles from the eye to where the fog starts.
    pub fog_from: f32,
    /// How much of the night is left in it, 1 until dawn nears and 0 once it breaks.
    pub night: f32,
}

pub fn sky(h: &Harvest) -> Sky {
    let won = matches!(h.phase, Phase::Over { won: true, .. });
    let lit = h.shown.as_ref().and_then(|s| s.night).unwrap_or(h.t);
    let k = match h.photo.as_ref().and_then(|p| p.night()) {
        Some(k) => k,
        None if won => 1.0,
        None => ((lit - (super::dawn() - 180.0)) / 180.0).clamp(0.0, 1.0),
    };
    let k = k * k * (3.0 - 2.0 * k);
    fn mix<const N: usize>([a, b]: [[f32; N]; 2], k: f32) -> [f32; N] {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
    }
    let own = h.shown.as_ref().and_then(|s| s.light.as_ref());
    let light = own.unwrap_or_else(|| super::map::light());
    Sky {
        fog: mix(light.fog, k),
        ambient: mix(light.ambient, k),
        lantern: mix(light.lantern, k),
        wash: mix(light.wash, k),
        fog_from: light.fog_from,
        night: 1.0 - k,
    }
}

/// How far off the sky stands, past everything the fog hides and short of the camera's far plane.
const SKY_AWAY: f32 = VIEW_RADIUS + 5.0;
/// Flat cards each of a sky's frames bends around in.
const SKY_BENDS: usize = 8;
/// The glow a sky keeps at dawn, a trace of its clouds in the fog.
const SKY_DAY: f32 = 0.12;
/// Bands the dawn's fog bank thins out in, and flat cards around it.
const BANK_BANDS: usize = 10;
const BANK_BENDS: usize = 16;
/// How wide the rising sun's picture is and how high its middle stands once up, in radians.
const SUN_WIDE: f32 = 0.8;
const SUN_BENDS: usize = 4;
const SUN_ROWS: usize = 16;
const SUN_UP: f32 = 0.2;
/// Seconds between one chance of lightning and the next, and how long a strike lasts.
const STRIKE_EVERY: f32 = 9.0;
const STRIKE_LASTS: f32 = 0.42;

/// Lightning lighting up part of a stormy sky.
struct Strike {
    /// The frame it lights.
    at: usize,
    seed: usize,
    bolt: bool,
}

/// The lightning at `clock`: two flashes, the second with a bolt every other time.
fn strike(clock: f32) -> Option<Strike> {
    let turn = (clock / STRIKE_EVERY).floor();
    let seed = super::map::sky::roll(turn as usize);
    let start = (seed % 100) as f32 / 100.0 * (STRIKE_EVERY - STRIKE_LASTS);
    let t = clock - turn * STRIKE_EVERY - start;
    let lit = (0.0..0.08).contains(&t) || (0.2..STRIKE_LASTS).contains(&t);
    (lit && !(seed / 100).is_multiple_of(4)).then_some(Strike {
        at: seed / 400 % super::map::sky::AROUND,
        seed,
        bolt: t > 0.1 && (seed / 1600).is_multiple_of(2),
    })
}

/// Stands `frames` around `eye`, their foot at its height, where the fogged ground ends.
fn horizon(
    out: &mut Vec<Card>,
    eye: Vec3,
    forward: Vec3,
    frames: &[Art],
    strike: Option<&Strike>,
    glow: f32,
) {
    use std::f32::consts::TAU;
    let around = super::map::sky::AROUND;
    let Some(first) = frames.first().filter(|_| frames.len() >= around) else {
        return;
    };
    let turn = TAU / around as f32;
    let texel = SKY_AWAY * turn / f32::from(first.rect()[2]);
    let at = |yaw: f32, y: f32| eye + Vec3::new(yaw.cos() * SKY_AWAY, y, yaw.sin() * SKY_AWAY);
    for (i, &frame) in frames[..around].iter().enumerate() {
        let art = strike
            .filter(|s| s.at == i)
            .and_then(|_| frames.get(around + i))
            .copied()
            .unwrap_or(frame);
        let [x, y, w, h] = art.rect().map(f32::from);
        let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
        let [u0, v0, u1, v1] = [x / aw, y / ah, (x + w) / aw, (y + h) / ah];
        let top = h * texel;
        // Its top row runs on up, for a camera that looks higher.
        let row = v0 + 0.5 / ah;
        for k in 0..SKY_BENDS {
            let share = |k: usize| k as f32 / SKY_BENDS as f32;
            let (a, b) = (share(k), share(k + 1));
            let (left, right) = ((i as f32 + a) * turn, (i as f32 + b) * turn);
            let middle = at((left + right) / 2.0, 0.0) - eye;
            if middle.dot(forward) < 0.0 {
                continue;
            }
            let (from, to) = (u0 + (u1 - u0) * a, u0 + (u1 - u0) * b);
            for (low, high, uv) in [
                (0.0, top, [from, v0, to, v1]),
                (top, top * 4.0, [from, row, to, row]),
            ] {
                out.push(Card {
                    glow,
                    ..Card::new(
                        [
                            at(left, high),
                            at(right, high),
                            at(right, low),
                            at(left, low),
                        ],
                        uv,
                        -middle.normalize(),
                    )
                });
            }
        }
    }
    let Some(s) = strike.filter(|s| s.bolt && frames.len() > around) else {
        return;
    };
    let width = turn / f32::from(first.rect()[2]);
    let tall = f32::from(first.rect()[3]) as usize;
    let mut yaw = (s.at as f32 + 0.5) * turn;
    let mut seed = s.seed;
    // Down in short straight runs, each a pixel or two aside from the last.
    let mut row = tall * 7 / 8;
    while row > tall / 8 {
        seed = super::map::sky::roll(seed);
        let run = (2 + seed % 4).min(row);
        let (high, low) = (row as f32 * texel, (row - run) as f32 * texel);
        out.push(Card {
            tint: BOLT,
            glow,
            ..Card::new(
                [
                    at(yaw, high),
                    at(yaw + width, high),
                    at(yaw + width, low),
                    at(yaw, low),
                ]
                .map(|q| eye + (q - eye) * 0.995),
                white(),
                -forward,
            )
        });
        yaw += [-1.0, 1.0, 1.0, -1.0, 0.0][seed / 7 % 5] * width;
        row -= run;
    }
}

/// Dawn, `k` from 0 to 1 of the way: a sun coming up in the east, behind a fog bank that climbs off the ground, over the
/// tree line and up the sky.
fn sunrise(out: &mut Vec<Card>, eye: Vec3, forward: Vec3, k: f32, sun: Art) {
    use std::f32::consts::TAU;
    if k <= 0.0 {
        return;
    }
    let ease = |from: f32, to: f32| {
        let t = ((k - from) / (to - from)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let at = |away: f32, yaw: f32, up: f32| {
        eye + Vec3::new(yaw.cos(), up.tan(), yaw.sin()) * (SKY_AWAY * away)
    };
    let up = SUN_UP * (1.6 * ease(0.3, 1.0) - 0.6);
    let shine = ease(0.3, 0.8);
    if shine > 0.0 && forward.x > -0.5 {
        let [x, y, w, h] = sun.rect().map(f32::from);
        let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
        // The horizon cuts its foot off.
        let shown = (0.5 + up / SUN_WIDE).min(1.0);
        let (top, foot) = (up + SUN_WIDE / 2.0, up + SUN_WIDE * (0.5 - shown));
        // In rows, so each sorts in front of the fog bank behind it.
        for (k, row) in (0..SUN_BENDS).flat_map(|k| (0..SUN_ROWS).map(move |r| (k, r))) {
            let share = |k: usize| k as f32 / SUN_BENDS as f32;
            let (a, b) = (share(k), share(k + 1));
            let (c, d) = (
                row as f32 / SUN_ROWS as f32,
                (row + 1) as f32 / SUN_ROWS as f32,
            );
            let (left, right) = ((a - 0.5) * SUN_WIDE, (b - 0.5) * SUN_WIDE);
            let (high, low) = (top + (foot - top) * c, top + (foot - top) * d);
            out.push(Card {
                glow: crate::scene3d::NO_FOG,
                alpha: 0.75 * shine * ((high + low) / 2.0 / 0.22).clamp(0.02, 1.0),
                ..Card::new(
                    [
                        at(0.89, left, high),
                        at(0.89, right, high),
                        at(0.89, right, low),
                        at(0.89, left, low),
                    ],
                    [
                        (x + w * a) / aw,
                        (y + h * shown * c) / ah,
                        (x + w * b) / aw,
                        (y + h * shown * d) / ah,
                    ],
                    -Vec3::X,
                )
            });
        }
    }
    // Solid up to `foot`, thinning to nothing at `head`.
    let foot = 0.16 * ease(0.0, 0.35) + 0.12 * ease(0.5, 1.0);
    let head = foot + 0.1 + 0.5 * ease(0.1, 0.9);
    let thick = ease(0.0, 0.3);
    let bend = TAU / BANK_BENDS as f32;
    for i in 0..BANK_BENDS {
        let (left, right) = (i as f32 * bend, (i + 1) as f32 * bend);
        let middle = Vec3::new((left + bend / 2.0).cos(), 0.0, (left + bend / 2.0).sin());
        if middle.dot(forward) < -0.1 {
            continue;
        }
        for band in 0..=BANK_BANDS {
            let share = |b: usize| b as f32 / BANK_BANDS as f32;
            let (low, high, solid) = if band == 0 {
                (0.0, foot, 1.0)
            } else {
                let span = |b: usize| foot + (head - foot) * share(b);
                let thin = 1.0 - share(band) + 0.5 / BANK_BANDS as f32;
                (span(band - 1), span(band), thin * thin * (3.0 - 2.0 * thin))
            };
            out.push(Card {
                alpha: (solid * thick).min(0.99),
                ..Card::new(
                    [
                        at(0.95, left, high),
                        at(0.95, right, high),
                        at(0.95, right, low),
                        at(0.95, left, low),
                    ],
                    white(),
                    -middle,
                )
            });
        }
    }
}

/// How solid a tall thing `away` from the player is: it comes out of the fog against the sky, not all at once.
fn out_of_fog(away: f32, height: f32) -> f32 {
    if height < 1.5 {
        1.0
    } else {
        ((VIEW_RADIUS - away) / 2.5).clamp(0.05, 1.0)
    }
}

/// `palette.txt`'s EBE0C6.
const BOLT: [f32; 3] = [235.0 / 255.0, 224.0 / 255.0, 198.0 / 255.0];

/// A ring of glowing specks on the ground.
fn patch_ring(
    out: &mut Vec<Card>,
    center: Vec3,
    radius: f32,
    color: [f32; 3],
    right: Vec3,
    near: impl Fn(Vec3) -> bool,
) {
    for i in 0..16 {
        let a = i as f32 / 16.0 * std::f32::consts::TAU;
        let q = center + Vec3::new(a.cos() * radius, 0.05, a.sin() * radius);
        if near(q) {
            speck(out, q, 0.06, right, color, 1.0);
        }
    }
}

/// Where a point in the world lands on the top screen, in screen pixels, and how far away it is; None behind the camera.
pub fn to_screen(view_proj: Mat4, at: [f32; 2], height: f32) -> Option<([f32; 2], f32)> {
    let q = world(at) + Vec3::Y * (height * PX);
    let c = view_proj * q.extend(1.0);
    if c.w < 0.3 {
        return None;
    }
    let (x, y) = (c.x / c.w, c.y / c.w);
    Some((
        [(x + 1.0) * 0.5 * SCREEN_W, (1.0 - y) * 0.5 * SCREEN_H],
        c.w,
    ))
}

/// A camera-facing sprite: a character, pickup or effect.
struct Board {
    art: Art,
    flip: bool,
    at: [f32; 2],
    lift: f32,
    depth: f32,
    /// Width and height multipliers.
    scale: [f32; 2],
    /// Tips the top of the sprite this way, in world units per unit of height.
    lean: Vec3,
    tint: [f32; 3],
    /// The strip capping its columns' tops, if it has one.
    top: Option<Art>,
    /// Sprite pixels right of center, and world units toward the camera.
    shift: [f32; 2],
    /// How opaque it draws, over its sprite's own alpha.
    alpha: f32,
    style: Style,
}

impl Board {
    fn new(art: Art, flip: bool, at: [f32; 2], lift: f32, depth: f32) -> Self {
        Self {
            art,
            flip,
            at,
            lift,
            depth,
            scale: [1.0; 2],
            lean: Vec3::ZERO,
            tint: [1.0; 3],
            top: art.top(),
            shift: [0.0; 2],
            alpha: 1.0,
            style: Style::default(),
        }
    }

    /// A sprite that stands as a figure, with its own style.
    fn figure(art: Art, flip: bool, at: [f32; 2], lift: f32) -> Self {
        Self {
            style: art.style(),
            ..Self::new(art, flip, at, lift, CHARACTER_DEPTH)
        }
    }
}

/// The grenade worn by a figure standing at `pos` showing `a`, its middle on pixel `at`, just in front of the figure so
/// the two never fight over the same depth.
fn worn_board(a: Art, at: [u8; 2], flip: bool, pos: [f32; 2], bright: f32) -> Board {
    let g = art::GRENADE_WORN;
    let [gx, gy] = worn_corner(at, a, flip);
    let mut b = Board::new(g, flip, pos, (a.h() - gy - g.h()) * PX, WORN_DEPTH);
    b.shift = [
        gx + g.w() / 2.0 - a.w() / 2.0,
        (CHARACTER_DEPTH + WORN_DEPTH) / 2.0 + 0.1 * PX,
    ];
    b.tint = [bright; 3];
    b
}

pub fn scene(h: &Harvest) -> CardScene {
    let j = &h.juice;
    // After a death the camera swings around in front of the player and pulls back, to watch them turn.
    let swing = match h.phase {
        Phase::Over { t, won: false } => {
            let k = (t / 1.2).clamp(0.0, 1.0);
            k * k * (3.0 - 2.0 * k)
        }
        _ => 0.0,
    };
    let [turn, back] = h.orbit.unwrap_or_default();
    let yaw = h.eye().view_yaw + turn + std::f32::consts::PI * swing;
    let forward = Vec3::new(yaw.cos(), 0.0, yaw.sin());
    let right = forward.cross(Vec3::Y);
    let focus = h.range_focus();
    // A walked photo camera stands at `p`, not behind it.
    let walk = h.photo_walk();
    let walked = if walk.is_some() { CAMERA_BACK } else { 0.0 };
    let around = focus.or(walk).unwrap_or(h.eye().pos);
    let p = world(around);
    let comfort = crate::comfort::get();
    let (kick, punch) = if comfort.shake {
        (j.kick, j.punch)
    } else {
        (0.0, 0.0)
    };
    let [sx, sy, roll] = if comfort.shake {
        j.shake_offset()
    } else {
        [0.0; 3]
    };
    let roll = roll + h.lean * 0.035;
    let bob = if h.eye().walk > 0.0 {
        // A quarter step late, so the camera dips as the walk's drawn body does.
        let step = h.eye().walk * crate::tuning::tuning().walk_fps - 0.25;
        0.015 * (0.5 - 0.5 * (step * std::f32::consts::TAU).cos())
    } else {
        0.0
    };
    let shake = right * sx + Vec3::Y * (sy + bob);
    let eye = p - forward * (CAMERA_BACK + back + 0.2 * swing - walked)
        + Vec3::Y * (EYE_HEIGHT + h.lift + back * 0.4 + 0.4 * swing)
        + shake;
    // Zoomed in for the icon scene, the camera looks at the figure on show instead of down the road.
    let shown = h
        .shown
        .as_ref()
        .filter(|_| h.zoom > 1.0)
        .map(|s| world(s.pos) + Vec3::Y * 0.5);
    let orbiting = focus.is_some() || h.orbit.is_some_and(|o| o != [0.0; 2]);
    let looking = shown
        .or(orbiting.then_some(p + Vec3::Y * 0.6))
        .unwrap_or(p + forward * (4.0 + walked) + Vec3::Y * (0.7 + kick * 6.0));
    let target = looking.lerp(p + Vec3::Y * 0.5, swing) + shake;
    let view = glam::camera::rh::view::look_at_mat4(
        eye,
        target,
        Vec3::Y * roll.cos() + right * roll.sin(),
    );
    let proj = glam::camera::rh::proj::opengl::perspective(
        ((66.0 + punch) / h.zoom).to_radians(),
        SCREEN_W / SCREEN_H,
        0.3,
        VIEW_RADIUS + 6.0,
    );
    let near = |q: Vec3| {
        let d = q - p;
        d.length() < VIEW_RADIUS && d.dot(forward) > -4.0
    };
    let mut cards = crate::scene3d::spare_cards();
    let sky = sky(h);
    let shown = h.shown.as_ref();
    let skyline = shown
        .and_then(|s| s.sky.as_deref())
        .unwrap_or_else(|| h.map.skyline());
    let strike = (comfort.flashes && skyline.len() > super::map::sky::AROUND)
        .then(|| strike(h.juice.clock))
        .flatten();
    horizon(
        &mut cards,
        eye,
        forward,
        skyline,
        strike.as_ref(),
        SKY_DAY + (crate::scene3d::NO_FOG - SKY_DAY) * sky.night,
    );
    if !skyline.is_empty() {
        let sun = shown.and_then(|s| s.sun).unwrap_or(art::SKY_SUN);
        sunrise(&mut cards, eye, forward, 1.0 - sky.night, sun);
    }

    let (cx, cz) = (p.x as i32, p.z as i32);
    let r = VIEW_RADIUS as i32;
    let last = [h.map.w as i32 - 1, h.map.h as i32 - 1];
    for ty in cz - r..cz + r {
        for tx in cx - r..cx + r {
            let corner = Vec3::new(tx as f32, 0.0, ty as f32);
            if !near(corner + Vec3::new(0.5, 0.0, 0.5)) {
                continue;
            }
            // Ground that blocks at the map's edge runs on past it, as a sea does.
            let [mx, my] = [tx.clamp(0, last[0]), ty.clamp(0, last[1])].map(|v| v as usize);
            let beyond = (mx as i32, my as i32) != (tx, ty);
            if beyond && !h.map.barred_at([mx, my].map(|v| (v as f32 + 0.5) * TILE)) {
                continue;
            }
            let (ground, edges) = h.map.ground_at(mx, my, h.t);
            faded(&mut cards, ground.alpha(), |cards| {
                flat(cards, ground, corner.x, corner.z, 0.0, [1.0; 3]);
                if let Some(Stand::Slab { height, lift }) = ground.stand() {
                    lying(
                        cards,
                        eye,
                        ground,
                        corner + Vec3::new(0.5, 0.0, 0.5),
                        0.0,
                        height,
                        lift,
                        [1.0; 3],
                    );
                }
            });
            for e in edges.filter(|_| !beyond) {
                // On the tile's own corners each wins the depth test by coming after it; any lift shows the tile under it.
                faded(&mut cards, e.alpha(), |cards| {
                    flat(cards, e, corner.x, corner.z, 0.0, [1.0; 3])
                });
            }
            if let Some(stalk) = h.map.standing(mx, my).filter(|_| !beyond) {
                // Shearing `up` east leans each card's top while its height holds, so stacked cards meet edge to edge.
                for (crop, base, east, lean) in
                    stalk.bend(h.t, tx as usize, ty as usize, clear_ends)
                {
                    let origin = corner + Vec3::Z + Vec3::new(east, base, 0.0) * PX;
                    let pose = Pose {
                        up: Vec3::new(lean / crop.h(), 1.0, 0.0),
                        ..Pose::upright(origin, Vec3::X, -Vec3::Z, 2.0 * PX)
                    };
                    faded(&mut cards, crop.alpha(), |cards| {
                        stand(cards, eye, crop, false, pose, false)
                    });
                }
            }
        }
    }
    for &(a, x, y) in &h.map.decals {
        let q = world([x, y]);
        if near(q) {
            faded(&mut cards, a.alpha(), |cards| {
                flat(cards, a, q.x, q.z, DECAL_LIFT, [1.0; 3])
            });
        }
    }
    for (i, &(a, x, y, tint)) in h.stains.iter().enumerate() {
        let q = world([x, y]);
        if near(q) {
            // Newer stains sit a hair higher, so overlapping ones don't flicker.
            faded(&mut cards, a.alpha(), |cards| {
                flat(
                    cards,
                    a,
                    q.x,
                    q.z,
                    DECAL_LIFT + 0.002 + i as f32 * 0.00005,
                    tint,
                )
            });
        }
    }
    // What stands between the camera and the player would hide them, so it isn't drawn; what stands beside or
    // ahead of them is, even level with them and even with the camera inside it, since they can walk into it. `q` is
    // the middle of a box `size` map tiles across on the ground.
    let ahead = |q: Vec3, size: [f32; 2]| {
        let reach = |dir: Vec3| (dir.x.abs() * size[0] + dir.z.abs() * size[1]) / 2.0;
        let d = q - p;
        let (front, aside) = (
            d.dot(forward) + reach(forward),
            d.dot(right).abs() - reach(right),
        );
        near(q) && front > -CAMERA_BACK && (front > -BEHIND || aside > SIGHTLINE)
    };
    let mut figures = Vec::new();
    for prop in &h.map.props {
        let (a, how, middle, size) = placed(prop, h.t);
        let bottom = prop.y + a.h();
        if !ahead(middle, size) {
            continue;
        }
        if let Stand::Figure { lift } = how {
            figures.push((a, [prop.x + a.w() / 2.0, bottom], lift));
        } else {
            let tint = [if prop.flash > 0.0 {
                super::PROP_FLASH
            } else {
                1.0
            }; 3];
            // A prop drawn above its base line, as the windmill's fan is, stands that far up.
            let far = out_of_fog((middle - p).length(), a.h() * PX);
            veiled_if(&mut cards, a.alpha() * far, far < 1.0, |cards| match how {
                // A fence side that runs on into its corner reaches that corner's board.
                Stand::Turned { east, depth } if prop.reach > 0.0 => {
                    turned(cards, eye, a, east, depth, prop.x, prop.y, tint, prop.reach)
                }
                Stand::Prop { depth } if prop.base > bottom + 1.0 => {
                    let origin = Vec3::new(prop.x * PX, (prop.base - bottom) * PX, prop.base * PX);
                    stand(
                        cards,
                        eye,
                        a.solid(),
                        false,
                        Pose {
                            tint,
                            behind: behind(a),
                            ..Pose::upright(origin, Vec3::X, -Vec3::Z, depth * PX)
                        },
                        true,
                    );
                }
                _ => fixed(
                    cards,
                    eye,
                    a,
                    how,
                    prop.x,
                    if matches!(how, Stand::Prop { .. } | Stand::Fold { .. }) {
                        prop.base
                    } else {
                        bottom
                    },
                    tint,
                ),
            });
        }
    }
    if let Some(s) = h
        .shown
        .as_ref()
        .filter(|s| !s.frames.is_empty() && !matches!(s.stand, Stand::Figure { .. }))
    {
        let a = s.frame(h.t);
        faded(&mut cards, a.alpha(), |cards| {
            fixed(
                cards,
                eye,
                a,
                s.stand,
                s.pos[0] - a.w() / 2.0,
                s.pos[1],
                [1.0; 3],
            )
        });
    }
    let mut turning = Vec::new();
    for b in &h.barrels {
        let a = if b.flash > 0.0 {
            art::BARREL_FLASH
        } else {
            art::BARREL
        };
        // A mod's own drawing of a barrel can turn to face the camera; it goes with the figures below.
        if a.is_redrawn()
            && let Some(Stand::Figure { lift }) = a.stand()
        {
            let [x, y] = b.center();
            turning.push(Board::figure(a, false, [x, y + a.w() / 4.0], lift * PX));
            continue;
        }
        let base = Vec3::new(b.pos[0] * PX, 0.0, (b.pos[1] + a.h()) * PX);
        if ahead(
            base + Vec3::new(a.w() / 2.0, 0.0, -6.0) * PX,
            [a.w() * PX, 12.0 * PX],
        ) {
            faded(&mut cards, a.alpha(), |cards| {
                stand(
                    cards,
                    eye,
                    a,
                    false,
                    Pose::upright(base, Vec3::X, -Vec3::Z, 12.0 * PX),
                    true,
                )
            });
        }
    }

    let board = |cards: &mut Vec<Card>, b: Board| {
        let q = world(b.at);
        // Close to the lens a character fills the screen without showing anything useful.
        if near(q) && (q - p).dot(forward) > -0.8 && (q - eye).length() > 1.4 {
            let r = right * b.scale[0];
            let origin = q + r * ((b.shift[0] - b.art.w() / 2.0) * PX)
                - forward * (b.depth / 2.0 + b.shift[1])
                + Vec3::Y * b.lift;
            let up = (Vec3::Y + b.lean) * b.scale[1];
            faded(cards, b.alpha * b.art.alpha(), |cards| {
                stand(
                    cards,
                    eye,
                    b.art,
                    b.flip,
                    Pose {
                        origin,
                        right: r,
                        up,
                        back: forward,
                        depth: b.depth,
                        tint: b.tint,
                        reach: Reach::Thin,
                        top: b.top,
                        style: b.style,
                        behind: None,
                    },
                    b.depth > 0.0,
                )
            });
        }
    };
    for b in turning {
        board(&mut cards, b);
    }
    // Only the game's own camera stands where the veils were worked out for.
    let own_camera = focus.is_none() && !orbiting && shown.is_none() && h.photo.is_none();
    let veil = |who| {
        if own_camera {
            let alpha = h.veiled(who);
            alpha + (1.0 - alpha) * swing
        } else {
            1.0
        }
    };
    // A full horde swarming the player would bury the GPU; the farthest are lost in the fog anyway.
    let climbing = h.burrowed.iter().filter(|z| z.rise > 0.0);
    let mut nearest: Vec<&Zombie> = h
        .zombies
        .iter()
        .enumerate()
        .filter(|&(i, _)| !h.lies_dead(i))
        .map(|(_, z)| z)
        .chain(climbing)
        .collect();
    if nearest.len() > MAX_ZOMBIES_3D {
        nearest.select_nth_unstable_by(MAX_ZOMBIES_3D, |a, b| {
            len(sub(a.pos, around)).total_cmp(&len(sub(b.pos, around)))
        });
        nearest.truncate(MAX_ZOMBIES_3D);
    }
    for z in nearest {
        let (facing, flip) = facing_from(z.dir, forward, right);
        let a = h.zombie_art(z, facing);
        let s = z.squash;
        // A rising zombie starts below the ground plane, which hides the part still buried.
        let mut b = Board::new(
            a,
            flip,
            z.pos,
            -(1.0 - z.rise) * a.h() * PX,
            CHARACTER_DEPTH,
        );
        b.style = z.kind.stats().look.style_of(a);
        if z.leader {
            b.tint = LEADER_TINT;
        }
        let size = if z.boss { 2.0 } else { 1.0 };
        if z.boss {
            b.tint = HARVESTER_TINT;
        }
        if z.soak > 0.0 {
            let k = super::juice::soak();
            b.tint = [b.tint[0] * k[0], b.tint[1] * k[1], b.tint[2] * k[2]];
        }
        b.scale = [size * (1.0 + 0.3 * s), size * (1.0 - 0.2 * s)];
        b.lean = Vec3::new(z.knock[0], 0.0, z.knock[1]) * (0.35 * s);
        veiled(&mut cards, veil(Who::Zombie(z.id)), |cards| board(cards, b));
    }
    for (pn, pl) in h.players.iter().enumerate() {
        if pl.lead.is_some()
            || pl.sunk_away()
            || (pn == h.viewer && h.shown.as_ref().is_some_and(|s| !s.player))
        {
            continue;
        }
        let (facing, flip) = facing_from(h.showing_of(pn), forward, right);
        let (a, rise) = player_pose(h, pn, facing);
        veiled(&mut cards, veil(Who::Player(pn)), |cards| {
            board(
                cards,
                Board {
                    style: player_style(h, pn, a),
                    ..Board::new(a, flip, pl.pos, -(1.0 - rise) * a.h() * PX, CHARACTER_DEPTH)
                },
            );
            if let Some((at, bright)) = player_worn(h, pn, facing) {
                board(cards, worn_board(a, at, flip, pl.pos, bright));
            }
        });
    }
    if let Some(s) = h
        .shown
        .as_ref()
        .filter(|s| matches!(s.stand, Stand::Figure { .. }) && !s.frames.is_empty())
    {
        let a = s.frame(h.t);
        let lift = if let Stand::Figure { lift } = s.stand {
            lift * PX
        } else {
            0.0
        };
        board(
            &mut cards,
            Board {
                ..Board::figure(a, false, s.pos, lift)
            },
        );
        if let Some(at) = a.worn_at().filter(|_| s.worn) {
            board(&mut cards, worn_board(a, at, false, s.pos, 1.0));
        }
        for (i, (frames, at)) in s.crowd.iter().enumerate() {
            // Each a step out of time with the others, so they don't march in lockstep.
            let a = frames[((h.t * s.fps) as usize + i) % frames.len()];
            board(&mut cards, Board::figure(a, false, *at, 0.0));
        }
    }
    for (a, at, lift) in figures {
        board(&mut cards, Board::figure(a, false, at, lift * PX));
    }
    if h.t >= super::dawn() {
        // A shaft of light over the farmhouse step, to run toward.
        let mut b = Board::new(art::WHITE, false, h.map.home, 0.0, 0.0);
        b.scale = [1.5, 40.0];
        b.tint = [1.6, 1.3, 0.5];
        board(&mut cards, b);
    }
    for d in &h.decoys {
        // It shudders harder as it gets ready to burst.
        let mut b = Board::figure(art::SCARECROW, false, d.pos, 0.0);
        let k = d.age / d.life;
        b.lean = right * ((d.age * (10.0 + 30.0 * k)).sin() * 0.08 * k);
        board(&mut cards, b);
    }
    for s in &h.stakes {
        board(
            &mut cards,
            Board::new(
                super::effects::effects().stake.looping(s.age),
                false,
                s.pos,
                0.0,
                CHARACTER_DEPTH,
            ),
        );
    }
    for m in &h.mines {
        let (a, q) = (m.art(), world(m.pos));
        match a.stand() {
            Some(Stand::Slab { height, lift }) => {
                lying(&mut cards, eye, a, q, 0.0, height, lift, [1.0; 3])
            }
            Some(Stand::Ground) => flat(
                &mut cards,
                a,
                q.x - a.w() * PX / 2.0,
                q.z - a.h() * PX / 2.0,
                DECAL_LIFT + 0.008,
                [1.0; 3],
            ),
            _ => board(
                &mut cards,
                Board::new(a, false, m.pos, 0.0, CHARACTER_DEPTH),
            ),
        }
    }
    for d in h
        .players
        .iter()
        .flat_map(|p| &p.dogs)
        .filter(|d| (world(d.pos) - p).dot(forward) >= 0.0)
    {
        let flip = d.heading[0] * right.x + d.heading[1] * right.z < 0.0;
        board(
            &mut cards,
            Board::new(d.art(), flip, d.pos, d.lift() * PX, CHARACTER_DEPTH),
        );
    }
    for d in h
        .players
        .iter()
        .flat_map(|p| &p.drones)
        .filter(|d| (world(d.pos) - p).dot(forward) >= 0.0)
    {
        let flip = d.heading[0] * right.x + d.heading[1] * right.z < 0.0;
        board(
            &mut cards,
            Board::figure(d.art(), flip, d.pos, d.lift() * PX),
        );
    }
    for (i, (p, flip)) in h.crows().into_iter().enumerate() {
        let crow = super::effects::effects().crow;
        let a = crow.looping(h.t + i as f32 / crow.fps);
        board(&mut cards, Board::new(a, flip, p, 12.0 * PX, 0.0));
    }
    for (owner, s) in h
        .players
        .iter()
        .flat_map(|pl| pl.swings.iter().map(move |s| (pl.pos, s)))
        .filter(|(_, s)| s.smash)
    {
        let (angle, _) = s.now();
        let k = (s.age / s.life).min(1.0);
        let tip = SMASH_RAISED + (std::f32::consts::FRAC_PI_2 - SMASH_RAISED) * k * k;
        let ahead = Vec3::new(angle.cos(), 0.0, angle.sin());
        let side = ahead.cross(Vec3::Y);
        let up = Vec3::Y * tip.cos() + ahead * tip.sin();
        let origin = world(owner) + ahead * (4.0 * PX) - side * (s.art.w() * PX / 2.0)
            + Vec3::Y * (SMASH_HAND * PX * (1.0 - k) + 0.04);
        let pose = Pose {
            origin,
            right: side,
            up,
            back: up.cross(side),
            depth: PX,
            tint: [1.0; 3],
            reach: Reach::Thin,
            top: None,
            style: Style::default(),
            behind: None,
        };
        faded(&mut cards, s.alpha() * s.art.alpha(), |cards| {
            stand(cards, eye, s.art, false, pose, false)
        });
    }
    for (owner, s) in h
        .players
        .iter()
        .flat_map(|pl| pl.swings.iter().map(move |s| (pl.pos, s)))
        .filter(|(_, s)| !s.smash)
    {
        let (angle, r) = s.now();
        let at = [owner[0] + angle.cos() * r, owner[1] + angle.sin() * r];
        match s.stand.or_else(|| s.art.stand()) {
            Some(Stand::Slab { height, lift }) => {
                faded(&mut cards, s.alpha() * s.art.alpha(), |cards| {
                    lying(
                        cards,
                        eye,
                        s.art,
                        world(at),
                        angle + super::weapons::SWING_TURN,
                        height,
                        lift,
                        [1.0; 3],
                    )
                })
            }
            _ => board(
                &mut cards,
                Board {
                    alpha: s.alpha(),
                    ..Board::new(
                        s.art,
                        angle.cos() * right.x + angle.sin() * right.z < 0.0,
                        at,
                        4.0 * PX,
                        0.0,
                    )
                },
            ),
        }
    }
    for patch in &h.patches {
        let q = world(patch.pos);
        if !near(q) {
            continue;
        }
        match patch.hazard {
            // Underfoot behind the player they'd fill the bottom of the screen.
            Hazard::Tacks if (q - p).dot(forward) < 0.0 => {}
            Hazard::Tacks => {
                let a = patch.look().looping(h.t);
                for s in super::weapons::tack_spots(patch.pos, patch.radius) {
                    let q = world(s);
                    faded(&mut cards, a.alpha(), |cards| {
                        flat(
                            cards,
                            a,
                            q.x - a.w() * PX / 2.0,
                            q.z - a.h() * PX / 2.0,
                            DECAL_LIFT + 0.008,
                            [1.0; 3],
                        )
                    });
                }
            }
            Hazard::Fire => {
                let fire = super::effects::effects().fire;
                let a = fire.looping(h.t + patch.pos[0] / fire.fps);
                let mut b = Board::new(a, false, patch.pos, 0.0, 0.0);
                b.tint = [1.6, 1.3, 1.0];
                board(&mut cards, b);
            }
            Hazard::Flare => {
                board(
                    &mut cards,
                    Board::new(
                        super::effects::effects().flare.looping(h.t),
                        false,
                        patch.pos,
                        0.0,
                        0.0,
                    ),
                );
                patch_ring(
                    &mut cards,
                    q,
                    patch.radius * PX,
                    [1.0, 0.3, 0.2],
                    right,
                    near,
                );
            }
        }
    }
    if let Some(at) = h.quick_mark() {
        let (q, a) = (
            world(at),
            art::QUICK_MARK[(h.t * QUICK_PULSE) as usize % art::QUICK_MARK.len()],
        );
        flat(
            &mut cards,
            a,
            q.x - a.w() * PX / 2.0,
            q.z - a.h() * PX / 2.0,
            DECAL_LIFT + 0.01,
            [1.0; 3],
        );
        if let Some(card) = cards.last_mut() {
            card.glow = 1.0;
        }
    }
    for b in &h.bolts {
        let fade = 1.0 - b.age / BOLT_LIFE;
        for w in b.points.windows(2) {
            for k in 0..10 {
                let t = k as f32 / 10.0;
                let jitter = (k as f32 * 7.3 + b.age * 90.0).sin() * 2.0;
                let at = [
                    w[0][0] + (w[1][0] - w[0][0]) * t + jitter,
                    w[0][1] + (w[1][1] - w[0][1]) * t + 6.0,
                ];
                let q = world(at) + Vec3::Y * (0.5 + jitter * PX);
                if near(q) && (q - p).dot(forward) > 0.0 {
                    speck(&mut cards, q, 0.07 * fade, right, [0.7, 0.85, 1.0], 1.0);
                }
            }
        }
    }
    for d in &h.drops {
        let a = match d.kind {
            DropKind::Money(_) => super::effects::effects().money.once(d.age),
            DropKind::Health => super::effects::effects().health.looping(d.age),
            DropKind::Chest => super::effects::effects().chest.looping(d.age),
        };
        let mut b = Board::new(
            a,
            false,
            d.pos,
            0.1 + d.z * PX + (h.t * 4.0 + d.pos[0]).sin().abs() * 0.1,
            0.0,
        );
        // Coins spin; never quite edge-on, or they vanish.
        if d.kind != DropKind::Chest {
            b.scale[0] = (h.t * 5.0 + d.pos[1]).cos().abs().max(0.2);
        }
        b.scale = b.scale.map(|s| s * d.size());
        board(&mut cards, b);
    }
    for c in &h.juice.corpses {
        let q = world(c.pos);
        if !near(q) || (q - p).dot(forward) < 0.0 {
            continue;
        }
        let (art, flip) = match c.dead {
            Some((dead, dir)) => {
                let (facing, flip) = facing_from(dir, forward, right);
                (dead[facing.index()], flip)
            }
            None => (c.art, c.flip),
        };
        let fall = Vec3::new(c.fall[0], 0.0, c.fall[1]).normalize_or(forward);
        let side = fall.cross(Vec3::Y);
        let style = Style {
            depth: Some(Depth::Black),
            ..c.style
        };
        let faces = figure_faces(art, Reach::Thin, None, style);
        let faces = &faces[..faces.partition_point(|f| f.normal[2] != 0.0)];
        for part in super::death::parts(c, art.h()) {
            let up = Vec3::Y * part.tip.cos() + fall * part.tip.sin();
            let back = up.cross(side);
            let origin = q - side * (art.w() * PX / 2.0)
                + fall * (part.at[0] * PX)
                + Vec3::Y * (part.at[1] * PX + 0.04)
                - up * (part.pivot * art.h() * PX);
            let [_, _, w, h] = art.rect().map(f32::from);
            let pose = Pose {
                origin,
                right: side,
                up,
                back,
                depth: PX,
                tint: [part.shade; 3],
                reach: Reach::Thin,
                top: None,
                style,
                behind: None,
            };
            let k = 1.0 / art.texels() as f32;
            faded(&mut cards, art.alpha(), |cards| {
                if (part.rows, part.cols) == ([0.0, 1.0], [0.0, 1.0]) {
                    return place(cards, eye, faces, [w, h], k, flip, pose);
                }
                let cut: Vec<Face> = faces
                    .iter()
                    .filter_map(|f| f.within(part.cols.map(|v| v * w), part.rows.map(|v| v * h)))
                    .collect();
                place(cards, eye, &cut, [w, h], k, flip, pose)
            });
        }
    }
    for b in &h.birds {
        let mut board_b = Board::new(b.art(), b.flip, b.pos, b.z * PX, 0.0);
        board_b.tint = [0.7; 3];
        board(&mut cards, board_b);
    }
    let blast = super::effects::effects().explosion.frames;
    for f in &h.fx {
        let a = f.frame();
        let from = cards.len();
        match a.stand() {
            Some(Stand::Slab { height, lift }) => {
                faded(&mut cards, f.alpha() * a.alpha(), |cards| {
                    lying(cards, eye, a, world(f.pos), f.angle, height, lift, f.tint)
                })
            }
            _ => board(
                &mut cards,
                Board {
                    tint: f.tint,
                    alpha: f.alpha(),
                    shift: [
                        0.0,
                        if f.ground {
                            CHARACTER_DEPTH / 2.0 + PX
                        } else {
                            0.0
                        },
                    ],
                    ..Board::new(
                        a,
                        false,
                        [f.pos[0], f.pos[1] + 6.0],
                        if f.ground { 0.0 } else { 0.25 },
                        0.0,
                    )
                },
            ),
        }
        // Its own flash would light a blast up to plain yellow.
        if f.frames == blast {
            cards[from..].iter_mut().for_each(|c| c.glow = 1.0);
        }
    }
    for g in &h.thrown {
        let (at, lift) = g.at();
        board(&mut cards, Board::new(g.art(), false, at, lift * PX, 0.0));
        if g.kind != Thrown::Grenade {
            continue;
        }
        // A shadow that grows as the grenade comes down, and a ring of red marks where it will land.
        let k = (g.t / crate::tuning::tuning().grenade_flight).min(1.0);
        patch(
            &mut cards,
            world(at) + Vec3::Y * (DECAL_LIFT + 0.01),
            0.15 + 0.15 * k,
            [0.02; 3],
        );
        let spin = g.t * 3.0;
        for i in 0..10 {
            let a = spin + i as f32 / 10.0 * std::f32::consts::TAU;
            let rr = crate::tuning::tuning().grenade_radius * PX * (1.15 - 0.15 * k);
            let q = world(g.to) + Vec3::new(a.cos() * rr, 0.06, a.sin() * rr);
            if near(q) {
                speck(&mut cards, q, 0.08, right, [1.0, 0.25, 0.15], 1.0);
            }
        }
    }
    let own_shot = super::effects::effects().bullet.shot;
    for b in &h.bullets {
        let Some(shot) = b.look.map_or(own_shot, |e| e.shot) else {
            let a = b
                .look
                .unwrap_or(super::effects::effects().bullet)
                .looping(b.age);
            board(
                &mut cards,
                Board::new(a, false, [b.pos[0], b.pos[1] + 6.0], 0.35, 0.0),
            );
            continue;
        };
        let at = [b.pos[0], b.pos[1] + 6.0];
        let head = world(at) + Vec3::Y * (0.42 + b.up(b.age) * PX);
        if near(head) && (head - p).dot(forward) > 0.0 {
            let back = shot.tail(at, b.vel, b.age);
            let behind = len(sub(at, back)) / len(b.vel).max(1.0);
            let tail = world(back) + Vec3::Y * (0.42 + b.up(b.age - behind) * PX);
            match shot.sprites[super::effects::TRACER] {
                Some(frames) => stretched(
                    &mut cards,
                    eye,
                    tail,
                    head,
                    shot.size * 1.5 * PX,
                    frames[(b.age * TRACER_FPS) as usize % frames.len()],
                ),
                None => tracer(&mut cards, eye, head, tail, shot.size * PX, shot.color),
            }
        }
    }
    for s in &h.spits {
        let a = s.art();
        let ground = [s.pos[0], s.pos[1] + 6.0];
        if a.w() > a.h() {
            let q = world(ground) + Vec3::Y * (0.35 + a.h() / 2.0 * PX);
            if near(q) && (q - p).dot(forward) > -0.8 && (q - eye).length() > 1.4 {
                let way = Vec3::new(s.vel[0], 0.0, s.vel[1]).normalize_or_zero();
                faded(&mut cards, a.alpha(), |cards| {
                    pointed(cards, eye, q, way, a, s.tint())
                });
            }
            continue;
        }
        board(
            &mut cards,
            Board {
                tint: s.tint(),
                ..Board::new(a, false, ground, 0.35, 0.0)
            },
        );
    }
    let dug = |z: &&super::Zombie| !h.map.barred_at(z.pos);
    for z in h.burrowed.iter().filter(|z| z.rise == 0.0).filter(dug) {
        let a = super::effects::effects()
            .mound
            .looping(h.t + z.id as f32 * 0.37);
        board(&mut cards, Board::new(a, z.dir[0] < 0.0, z.pos, 0.0, 0.0));
    }
    // Churned earth, darkening as a zombie nears the surface; a burrower's trail is fully dark.
    let mounds = h
        .tells
        .iter()
        .map(|t| (t.pos, (t.t / TELL_TIME).min(1.0), t.pos[0] as usize))
        .chain(
            h.burrowed
                .iter()
                .filter(dug)
                .map(|z| (z.pos, 1.0, z.id as usize)),
        );
    for (pos, k, pick) in mounds {
        let mark = art::BLOOD_STAIN[pick % art::BLOOD_STAIN.len()];
        let q = world([pos[0] - mark.w() / 2.0, pos[1] - mark.h() / 2.0]);
        if near(q) {
            faded(&mut cards, mark.alpha(), |cards| {
                flat(
                    cards,
                    mark,
                    q.x,
                    q.z,
                    DECAL_LIFT + 0.004,
                    [0.45 - 0.2 * k, 0.32 - 0.15 * k, 0.2 - 0.1 * k],
                )
            });
        }
    }
    for pt in h.juice.particles.iter().chain(&h.juice.flung) {
        let q = world(pt.pos) + Vec3::Y * (pt.z * PX);
        if near(q) && (q - p).dot(forward) > 0.0 {
            match pt.frame() {
                Some(a) => faded(&mut cards, pt.alpha() * a.alpha(), |cards| {
                    sprite_speck(cards, q, pt.size_now() * PX, right, a, pt.glow)
                }),
                None => faded(&mut cards, pt.alpha(), |cards| {
                    speck(cards, q, pt.size_now() * PX, right, pt.color, pt.glow)
                }),
            }
        }
    }
    for f in h.juice.flares.iter().filter(|_| comfort.flashes) {
        let at = world(f.pos) + Vec3::Y * (f.z * PX);
        if !near(at) {
            continue;
        }
        if let Some(art) = f.frame() {
            let reach = f.size * 2.4;
            let tip = world([f.pos[0] + f.dir[0] * reach, f.pos[1] + f.dir[1] * reach])
                + Vec3::Y * (f.z * PX);
            stretched(
                &mut cards,
                eye,
                at,
                tip,
                reach * art.h() / art.w() * PX,
                art,
            );
            continue;
        }
        let a = f.dir[1].atan2(f.dir[0]);
        // Rays fanning forward out of the muzzle, the middle one longest.
        for (turn, reach) in [
            (0.0, 2.4),
            (-0.55, 1.3),
            (0.55, 1.3),
            (-1.4, 0.6),
            (1.4, 0.6),
        ] {
            let tip = world([
                f.pos[0] + (a + turn).cos() * f.size * reach * f.reach(),
                f.pos[1] + (a + turn).sin() * f.size * reach * f.reach(),
            ]) + Vec3::Y * (f.z * PX);
            tracer(&mut cards, eye, at, tip, f.size * 0.7 * PX, f.color);
        }
    }
    for ring in &h.juice.rings {
        let rr = ring.now() * PX;
        let size = 0.18 * (1.0 - ring.age / ring.life);
        let n = 36;
        for i in 0..n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let q = world(ring.center) + Vec3::new(a.cos() * rr, 0.08, a.sin() * rr);
            if near(q) {
                speck(&mut cards, q, size, right, ring.color, 1.0);
            }
        }
    }

    let flashes = h
        .juice
        .flashes
        .iter()
        .filter(|_| comfort.flashes)
        .map(|f| Flash {
            pos: world(f.pos) + Vec3::Y * (f.z * PX),
            color: f.color.map(|c| c * f.strength()),
            range: f.range * (0.5 + 0.5 * f.strength()),
        })
        .collect();
    let health = h.eye().hp / h.eye().kit.max_hp();
    let dying = matches!(h.phase, Phase::Over { won: false, .. });
    // Once the player has climbed back out, a sickly light comes up on what they've become.
    let turned = match h.phase {
        Phase::Over { t, won: false } => ((t - TURN_RISE) / (TURNED - TURN_RISE)).clamp(0.0, 1.0),
        _ => 0.0,
    };
    // The lantern gutters when you're nearly done for.
    let gutter = if health < 0.3 && comfort.flashes {
        0.15 * (h.juice.clock * 23.0).sin().abs() * (h.juice.clock * 7.0).sin().abs()
    } else {
        0.0
    };
    let lantern =
        if dying {
            3.0 + 4.0 * turned
        } else {
            9.0 * h.eye().kit.mods.view + 6.0 * h.eye().beam
        } * (1.0 - 0.04 * (h.t * 13.0).sin().abs() * comfort.flashes as u8 as f32 - gutter);
    let hurt = if comfort.flashes {
        h.juice.hurt / 0.35
    } else {
        0.0
    };
    let light_color = [
        sky.lantern[0],
        sky.lantern[1] * (1.0 - 0.4 * hurt),
        sky.lantern[2] * (1.0 - 0.5 * hurt),
    ];
    let sickly = [0.55, 1.0, 0.45];
    let light_color = [0, 1, 2].map(|i| light_color[i] + (sickly[i] - light_color[i]) * turned);
    CardScene {
        view_proj: proj * view,
        eye,
        light: p + Vec3::Y * 1.4 + forward * (0.3 + walked),
        light_color,
        light_range: lantern,
        flashes,
        ambient: match strike {
            Some(_) => [0, 1, 2].map(|i| sky.ambient[i] + [0.08, 0.1, 0.14][i]),
            None => sky.ambient,
        },
        // Color drains away as the player nears death, and is gone once they fall.
        saturation: if dying {
            0.15 + 0.45 * turned
        } else {
            0.35 + 0.65 * (health / 0.3).min(1.0)
        },
        fog: sky.fog,
        fog_range: [sky.fog_from, VIEW_RADIUS],
        cards,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detail::Detail;

    #[test]
    fn lightning_comes_now_and_then_and_flashes_twice_at_most_a_second() {
        let lit: Vec<bool> = (0..36_000)
            .map(|i| strike(i as f32 / 60.0).is_some())
            .collect();
        let starts: Vec<usize> = (1..lit.len()).filter(|&i| lit[i] && !lit[i - 1]).collect();
        assert!(
            (60..=134).contains(&starts.len()),
            "{} in ten minutes",
            starts.len()
        );
        assert!(starts.windows(3).all(|w| w[2] - w[0] > 60));
        let bolts = (0..36_000).filter_map(|i| strike(i as f32 / 60.0));
        let at: std::collections::HashSet<usize> = bolts.filter(|s| s.bolt).map(|s| s.at).collect();
        assert_eq!(at.len(), 4, "every way around");
    }

    #[test]
    fn a_tall_thing_comes_out_of_the_fog_bit_by_bit() {
        assert_eq!(out_of_fog(VIEW_RADIUS, 1.0), 1.0, "a low one stays in it");
        assert_eq!(out_of_fog(VIEW_RADIUS - 3.0, 5.0), 1.0);
        let steps: Vec<f32> = (0..=10)
            .map(|k| out_of_fog(VIEW_RADIUS - k as f32 * 0.25, 5.0))
            .collect();
        assert!(steps[0] < 0.1 && steps.is_sorted() && steps[10] == 1.0);
    }

    #[test]
    fn dawn_brings_a_fog_bank_all_round_and_a_sun_in_the_east() {
        let cards = |forward: Vec3, k: f32| {
            let mut out = Vec::new();
            sunrise(&mut out, Vec3::ZERO, forward, k, art::SKY_SUN);
            out
        };
        let sun = |cards: &[Card]| cards.iter().filter(|c| c.glow > 0.0).count();
        assert!(cards(Vec3::X, 0.0).is_empty(), "none by night");
        let [east, west] = [Vec3::X, -Vec3::X].map(|f| cards(f, 1.0));
        assert!(sun(&east) > 0 && sun(&west) == 0);
        assert!(
            west.len() > BANK_BANDS && east.len() < 220,
            "{}",
            east.len()
        );
        let early = cards(Vec3::X, 0.1);
        assert_eq!(sun(&early), 0, "the fog comes first");
        assert!(
            east.iter()
                .all(|c| c.alpha < 1.0 && c.corners.iter().all(|q| q.y > -0.01))
        );
    }

    #[test]
    fn a_sky_stands_past_everything_and_only_ahead() {
        let eye = Vec3::new(3.0, 1.0, 4.0);
        let cards = |strike: Option<&Strike>| {
            let mut out = Vec::new();
            horizon(&mut out, eye, Vec3::X, &art::SKY_STORM, strike, 1.0);
            out
        };
        let calm = cards(None);
        assert!(calm.len() <= 40, "{}", calm.len());
        for c in &calm {
            for q in c.corners {
                assert!(
                    (Vec3::new(q.x - eye.x, 0.0, q.z - eye.z).length() - SKY_AWAY).abs() < 0.01
                );
            }
        }
        let s = Strike {
            at: 0,
            seed: 5,
            bolt: true,
        };
        assert!(cards(Some(&s)).len() > calm.len(), "a bolt comes down");
        let mut none = Vec::new();
        horizon(&mut none, eye, Vec3::X, &[], None, 1.0);
        assert!(none.is_empty(), "bare fog");
    }

    #[test]
    fn a_sprites_clear_ends_are_the_rows_its_picture_leaves_empty() {
        let _lock = art::test_lock();
        let [x, y, ..] = art::SCRATCH.rect().map(usize::from);
        let mut px = art::pixels().to_vec();
        for row in 2..5 {
            for col in 0..4 {
                px[((y + row) * ATLAS_W as usize + x + col) * 4 + 3] = 255;
            }
        }
        let stalks = art::set_live(vec![[x as u16, y as u16, 4, 8]], px)[0];
        art::set_live_detail(vec![Detail::HALF]);
        assert_eq!(
            clear_ends(stalks),
            [3.0, 2.0],
            "three clear rows under the picture, two over it"
        );
        assert_eq!(
            clear_ends(art::SOIL[0]),
            [0.0, 0.0],
            "a tile fills its cell"
        );
    }

    #[test]
    fn a_pointed_sprite_leads_with_its_right_edge_from_any_side() {
        let at = Vec3::new(4.0, 0.5, 4.0);
        let art = art::BULLET;
        assert!(art.w() > art.h());
        for turn in 0..16 {
            let a = turn as f32 / 16.0 * std::f32::consts::TAU;
            let eye = at + Vec3::new(a.cos() * 5.0, 2.0, a.sin() * 5.0);
            let forward = (at - eye).normalize();
            let right = forward.cross(Vec3::Y).normalize();
            let up = right.cross(forward);
            let flat = |v: Vec3| glam::Vec2::new(v.dot(right), v.dot(up));
            for fly in 0..16 {
                let b = fly as f32 / 16.0 * std::f32::consts::TAU;
                let way = Vec3::new(b.cos(), 0.0, b.sin());
                let mut out = Vec::new();
                pointed(&mut out, eye, at, way, art, [1.0; 3]);
                let [tl, tr, br, bl] = out[0].corners.map(|c| flat(c - at));
                let seen = flat(way);
                let along = (tr + br) / 2.0 - (tl + bl) / 2.0;
                assert!(
                    along.normalize().dot(seen.normalize()) > 0.999,
                    "eye {turn}, flight {fly}"
                );
                assert!(along.length() >= art.w() * PX * POINTED_LEAST - 1e-4);
                assert!((tl - bl).length() >= art.h() * PX - 1e-4, "never edge-on");
            }
        }
        let mut out = Vec::new();
        pointed(&mut out, at + Vec3::X * 5.0, at, Vec3::X, art, [1.0; 3]);
        assert!(out[0].corners.iter().all(|c| c.is_finite()), "dead ahead");
    }

    #[test]
    fn only_a_shot_wider_than_tall_points_along_its_flight() {
        use crate::harvest::{Kind, Spit};
        let drawn = |shot: &str, vel: [f32; 2]| {
            let mut h = Harvest::calm(1);
            let kind = crate::harvest::tests::skinny_but(|e| e.shot = shot.into());
            let yaw = h.eye().view_yaw;
            let me = h.me().pos;
            let spit = |kind: Kind| Spit {
                kind,
                pos: [me[0] + yaw.cos() * 40.0, me[1] + yaw.sin() * 40.0 - 6.0],
                vel,
                damage: 1.0,
                life: 1.0,
                age: 0.0,
            };
            h.spits = vec![spit(kind)];
            let art = h.spits[0].art();
            let [x, y, ..] = art.rect().map(f32::from);
            let corner = [x / ATLAS_W as f32, y / ATLAS_H as f32];
            let scene = scene(&h);
            let of = |c: &&Card| [c.uv[0], c.uv[1]] == corner;
            let all: Vec<_> = scene.cards.iter().filter(of).map(|c| c.corners).collect();
            assert!(!all.is_empty(), "{shot} draws");
            all
        };
        let ways = [[30.0, 0.0], [0.0, 30.0], [-30.0, 10.0]];
        let [a, b, c] = ways.map(|v| drawn("spit", v));
        assert!(a == b && b == c, "a blob faces the camera however it flies");
        let [a, b, c] = ways.map(|v| drawn("bullet", v));
        assert!(a != b && b != c && a != c);
    }

    #[test]
    fn with_shake_off_the_camera_holds_still_and_with_flashes_off_nothing_lights_up() {
        use crate::comfort::{self, Comfort};
        let still = scene(&Harvest::calm(1));
        let mut h = Harvest::calm(1);
        h.juice.clock = 0.37;
        h.juice.shake(1.0);
        (h.juice.kick, h.juice.punch, h.juice.hurt) = (0.2, 8.0, 0.35);
        h.juice.flash(h.me().pos, 20.0, [1.8, 1.4, 0.6], 9.0, 0.8);
        h.juice.flares.push(crate::harvest::juice::Flare {
            pos: [h.me().pos[0] + 20.0, h.me().pos[1]],
            z: 8.0,
            dir: [1.0, 0.0],
            size: 12.0,
            color: [1.0, 1.0, 0.8],
            age: 0.0,
            life: 0.1,
            art: None,
        });
        comfort::set(Comfort::default());
        let felt = scene(&h);
        assert_ne!(felt.view_proj, still.view_proj, "on by default");
        assert!(!felt.flashes.is_empty() && felt.light_color != still.light_color);
        comfort::set(Comfort {
            shake: false,
            flashes: false,
            ..Comfort::default()
        });
        let calm = scene(&h);
        comfort::set(Comfort::default());
        assert_eq!(calm.view_proj, still.view_proj);
        assert!(calm.flashes.is_empty());
        assert!(
            calm.cards.len() == still.cards.len() && felt.cards.len() > still.cards.len(),
            "no muzzle flare"
        );
        assert_eq!(calm.light_color, still.light_color, "no red pulse on a hit");
        assert!(h.juice.trauma > 0.0, "the run's own state is left alone");
    }

    #[test]
    fn each_frame_builds_its_cards_in_the_last_frames_room() {
        let h = Harvest::calm(1);
        let first = scene(&h);
        let room = first.cards.as_ptr();
        drop(first);
        assert_eq!(scene(&h).cards.as_ptr(), room);
    }

    #[test]
    fn a_floating_slab_lies_off_the_ground_and_turns_with_its_angle() {
        let a = art::HAY;
        let eye = Vec3::new(0.0, 3.0, 0.5);
        let corners = |angle: f32| {
            let mut out = Vec::new();
            lying(&mut out, eye, a, Vec3::ZERO, angle, 1.0, 6.0, [1.0; 3]);
            out.iter().flat_map(|c| c.corners).collect::<Vec<_>>()
        };
        let flat = corners(0.0);
        assert!(
            flat.iter()
                .all(|c| (6.0 * PX - 1e-5..=7.0 * PX + 1e-5).contains(&c.y)),
            "a plate 1 thick, 6 up"
        );
        let reach =
            |cs: &[Vec3], f: fn(&Vec3) -> f32| cs.iter().map(f).fold(0.0f32, |m, v| m.max(v.abs()));
        let turned = corners(std::f32::consts::FRAC_PI_2);
        assert!(
            (reach(&flat, |c| c.x) - reach(&turned, |c| c.z)).abs() < 1e-4,
            "a quarter turn swaps its width onto z"
        );
    }

    #[test]
    fn a_fence_side_turns_to_run_north_along_its_strip() {
        let side = art::RAIL_SIDE[0];
        let Some(Stand::Turned { east, depth: None }) = side.stand() else {
            panic!("the catalog turns the rail's sides")
        };
        assert_eq!(east.rect()[2..], art::RAIL_TOP[1].rect()[2..]);
        let thin = |depth| {
            let mut cards = Vec::new();
            fixed(
                &mut cards,
                Vec3::new(-3.0, 2.0, 3.0),
                side,
                Stand::Turned { east, depth },
                0.0,
                16.0,
                [1.0; 3],
            );
            let xs: Vec<f32> = cards
                .iter()
                .flat_map(|c| c.corners)
                .map(|c| c.x / PX)
                .collect();
            (
                xs.iter().copied().fold(f32::MAX, f32::min),
                xs.iter().copied().fold(f32::MIN, f32::max),
            )
        };
        assert_eq!(
            thin(Some(1.0)),
            (2.0, 3.0),
            "a set depth stays centered on the strip"
        );
        let mut cards = Vec::new();
        fixed(
            &mut cards,
            Vec3::new(-3.0, 2.0, 3.0),
            side,
            Stand::Turned { east, depth: None },
            0.0,
            16.0,
            [1.0; 3],
        );
        let corners = || cards.iter().flat_map(|c| c.corners);
        let (xs, zs): (Vec<f32>, Vec<f32>) = corners().map(|c| (c.x / PX, c.z / PX)).unzip();
        let span = |v: &[f32]| {
            (
                v.iter().copied().fold(f32::MAX, f32::min),
                v.iter().copied().fold(f32::MIN, f32::max),
            )
        };
        assert_eq!(
            span(&xs),
            (1.0, 4.0),
            "as thick as the strip drawn from above"
        );
        assert_eq!(span(&zs), (0.0, 16.0), "the length of the tile");
    }

    #[test]
    fn each_frames_back_shows_its_own_picture_from_behind_and_not_mirrored() {
        let _held = art::test_lock();
        const FRONT: [u8; 4] = [10, 200, 10, 255];
        let rects: Vec<[u16; 4]> = (0..5).map(|k| [k * 5, art::free_top() + 1, 4, 3]).collect();
        let mut px = art::pixels().to_vec();
        let mut paint = |k: usize, x: u16, y: u16, c: [u8; 4]| {
            let i =
                ((rects[k][1] + y) as usize * ATLAS_W as usize + (rects[k][0] + x) as usize) * 4;
            px[i..i + 4].copy_from_slice(&c);
        };
        // Two frames, a back for each with its left column marked, and a frame without one.
        for (k, left) in [FRONT, FRONT, [200, 0, 0, 255], [0, 0, 200, 255], FRONT]
            .into_iter()
            .enumerate()
        {
            for (x, y) in (0..3).flat_map(|y| (0..4).map(move |x| (x, y))) {
                paint(k, x, y, if x == 0 { left } else { [90, 90, 90, 255] });
            }
        }
        let shows = |px: &[u8], c: &Card, x: f32| {
            let [a, b, ..] = c.corners.map(|v| v.x / PX);
            let k = (x - a) / (b - a);
            let u = ((c.uv[0] + (c.uv[2] - c.uv[0]) * k) * ATLAS_W as f32) as usize;
            let v = ((c.uv[1] + c.uv[3]) / 2.0 * ATLAS_H as f32) as usize;
            px[(v * ATLAS_W as usize + u) * 4..][..3].to_vec()
        };
        let live = art::set_live(rects.clone(), px.clone());
        art::set_live_detail(vec![Detail::HALF; 5]);
        art::set_live_backs(vec![Some(live[2]), Some(live[3])]);
        for outline in [Outline::None, Outline::Full] {
            art::set_live_style(vec![
                Style {
                    outline: Some(outline),
                    ..Style::default()
                };
                5
            ]);
            for how in [Stand::Prop { depth: 2.0 }, Stand::Fold { rows: 1.0 }] {
                let face = |a: Art, z: f32| {
                    let mut out = Vec::new();
                    let eye = Vec3::new(2.0 * PX, PX, z);
                    fixed(&mut out, eye, a, how, 0.0, 0.0, [1.0; 3]);
                    out.into_iter()
                        .find(|c| c.normal.z.abs() > 0.5 && c.normal.y.abs() < 0.1)
                        .unwrap()
                };
                // From the north the west is on the right, so a back's left column is over the east edge.
                let behind = |a, x| shows(&px, &face(a, -9.0), x);
                assert_eq!(behind(live[0], 3.5), [200, 0, 0], "{how:?}");
                assert_eq!(behind(live[0], 0.5), [90, 90, 90]);
                assert_eq!(behind(live[1], 3.5), [0, 0, 200], "each its own");
                assert_eq!(behind(live[4], 0.5), FRONT[..3], "none, so its front's");
                assert_eq!(shows(&px, &face(live[0], 9.0), 0.5), FRONT[..3]);
                assert!(
                    face(live[0], -9.0).uv[0] < face(live[0], -9.0).uv[2],
                    "a line's picture is looked up left to right"
                );
            }
        }
    }

    #[test]
    fn the_quads_counted_are_all_a_stand_draws_from_any_side() {
        let a = art::HAY_STACK;
        let carve = Stand::Carve {
            footprint: None,
            roof: None,
            south: art::CAR_H[0],
            east: art::CAR_V[0],
            north: None,
            west: None,
        };
        for how in [
            Stand::Prop { depth: 6.0 },
            Stand::Slab {
                height: 8.0,
                lift: 0.0,
            },
            Stand::Ground,
            carve,
        ] {
            let n = quads(a, how);
            for eye in [
                Vec3::new(0.0, 9.0, 0.0),
                Vec3::new(-9.0, 1.0, 9.0),
                Vec3::new(9.0, 1.0, -9.0),
            ] {
                let mut out = Vec::new();
                fixed(&mut out, eye, a, how, 0.0, 16.0, [1.0; 3]);
                assert!(
                    !out.is_empty() && out.len() <= n,
                    "{how:?}: drew {} of {n}",
                    out.len()
                );
            }
        }
        assert_eq!(quads(a, Stand::Ground), 1);
    }

    #[test]
    fn a_folded_sprite_stands_its_front_up_and_lays_its_roof_over_it() {
        let a = art::GAS_STATION;
        let (rows, h) = (20.0, a.h());
        let mut out = Vec::new();
        folded(
            &mut out,
            Vec3::new(3.0, 6.0, 9.0),
            a,
            rows,
            0.0,
            100.0,
            [1.0; 3],
        );
        let ys: Vec<f32> = out
            .iter()
            .flat_map(|c| c.corners)
            .map(|c| c.y / PX)
            .collect();
        let zs: Vec<f32> = out
            .iter()
            .flat_map(|c| c.corners)
            .map(|c| c.z / PX)
            .collect();
        let span = |v: &[f32]| {
            (
                v.iter().copied().fold(f32::MAX, f32::min),
                v.iter().copied().fold(f32::MIN, f32::max),
            )
        };
        assert_eq!(
            span(&ys),
            (0.0, h - rows + 1.0),
            "the front as tall as the rows below the fold, the roof a pixel over it"
        );
        assert_eq!(
            span(&zs),
            (100.0 - rows, 100.0),
            "as deep as the roof's rows"
        );
        assert!(
            out.iter().any(|c| c.normal == Vec3::Y
                && c.corners
                    .iter()
                    .all(|p| (p.y / PX - (h - rows + 1.0)).abs() < 1e-3)),
            "the roof faces up"
        );
        assert_eq!(
            quads(a, Stand::Fold { rows }),
            part_faces(a, [0, 20]).len() + part_faces(a, [20, h as u16]).len()
        );
    }

    #[test]
    fn a_carving_takes_its_top_from_its_roof_when_it_has_one() {
        let (a, roof) = (art::CAR_H[0], art::WRECK_H[0]);
        let from_roof = |r: Option<Art>| {
            let mut out = Vec::new();
            fixed(
                &mut out,
                Vec3::new(0.2, 9.0, 0.1),
                a,
                Stand::Carve {
                    footprint: None,
                    roof: r,
                    south: art::CAR_H[0],
                    east: art::CAR_V[0],
                    north: None,
                    west: None,
                },
                0.0,
                16.0,
                [1.0; 3],
            );
            let [rx, ry, rw, rh] = roof.rect().map(f32::from);
            let inside = |c: &Card| {
                (rx..=rx + rw).contains(&(c.uv[0] * ATLAS_W as f32))
                    && (ry..=ry + rh).contains(&(c.uv[1] * ATLAS_H as f32))
            };
            out.iter()
                .filter(|c| c.normal == Vec3::Y && inside(c))
                .count()
        };
        assert_eq!(from_roof(None), 0);
        assert!(from_roof(Some(roof)) > 0);
    }

    #[test]
    fn a_slab_with_colors_cleared_in_3d_lays_the_whole_sprite_under_its_copy() {
        let eye = Vec3::new(0.5, 3.0, 4.0);
        let cards = |a: Art| {
            let mut out = Vec::new();
            fixed(
                &mut out,
                eye,
                a,
                Stand::Slab {
                    height: 4.0,
                    lift: 0.0,
                },
                0.0,
                16.0,
                [1.0; 3],
            );
            out
        };
        let on_ground = |cards: &[Card]| {
            cards
                .iter()
                .filter(|c| (c.corners[0].y - DECAL_LIFT - 0.006).abs() < 1e-4)
                .count()
        };
        assert_eq!(
            on_ground(&cards(art::HAY)),
            0,
            "nothing lies on the ground without cleared colors"
        );
        let _lock = art::test_lock();
        let live = art::set_live(vec![art::HAY.rect()], art::pixels().to_vec())[0];
        art::set_live_solids(vec![(live, art::BUSH[0])]);
        let cleared = cards(live);
        assert_eq!(
            on_ground(&cleared),
            1,
            "the whole sprite lies on the ground"
        );
        assert_eq!(
            cleared.len() - 1,
            cards(art::BUSH[0]).len(),
            "the raised part is the 3D copy's"
        );
        art::set_live_solids(Vec::new());
    }

    #[test]
    fn a_live_carving_is_kept_until_its_own_pictures_change() {
        let _lock = art::test_lock();
        let [x, y, ..] = art::SCRATCH.rect();
        let rects = vec![[x, y, 16, 16], [x + 17, y, 16, 16]];
        let mut px = art::pixels().to_vec();
        let mut paint = |k: u16, w: u16, h: u16| {
            for (i, j) in (0..16).flat_map(|j| (0..16).map(move |i| (i, j))) {
                let at = (y + j) as usize * ATLAS_W as usize + (x + k * 17 + i) as usize;
                let solid = i < w && j >= 16 - h;
                px[at * 4..][..4].copy_from_slice(&[[0; 4], [90, 60, 30, 255]][usize::from(solid)]);
            }
            let arts = art::set_live(rects.clone(), px.clone());
            let c = Carving {
                top: arts[0],
                footprint: None,
                south: arts[0],
                east: arts[0],
                north: None,
                west: None,
            };
            carving(c).iter().map(|q| q.corners).collect::<Vec<_>>()
        };
        let whole = paint(0, 16, 16);
        assert_eq!(paint(1, 16, 16), whole, "another picture");
        assert_ne!(paint(0, 8, 8), whole, "its own");
        assert_eq!(paint(0, 16, 16), whole);
    }

    #[test]
    fn a_finer_prop_stands_folds_carves_and_turns_as_its_plain_sprite_does() {
        let _lock = art::test_lock();
        // Rounded shapes with a dark hole: a house, a stack, a car from above and its end, a fence side and its board.
        let sizes = [[80, 66], [32, 27], [33, 18], [18, 17], [4, 16], [16, 14]];
        let [x, y, ..] = art::SCRATCH.rect();
        let (mut px, mut left, mut rects) = (art::pixels().to_vec(), x, Vec::new());
        for [w, h] in sizes {
            for (i, j) in (0..h).flat_map(|j| (0..w).map(move |i| (i, j))) {
                let edge = i.min(w - 1 - i) + j.min(h - 1 - j);
                let color = match (edge, i % 5 + j % 3) {
                    (0, _) => [0; 4],
                    (1, _) => [10, 10, 10, 255],
                    (_, 0) => [200, 90, 40, 255],
                    _ => [90, 120, 60, 255],
                };
                let at = (y + j) as usize * ATLAS_W as usize + (left + i) as usize;
                px[at * 4..][..4].copy_from_slice(&color);
            }
            rects.push([left, y, w, h]);
            left += w + 1;
        }
        for grid in [1, 2] {
            let parts = |d, detail| rects.iter().map(move |&r| (r, d, detail));
            let finer = Detail { texels: 2, grid };
            let all = parts(1, Detail::HALF).chain(parts(2, finer)).collect();
            let live = art::live_copies(px.clone(), all);
            let (plain, fine) = live.split_at(sizes.len());
            let stands = |a: &[Art]| {
                let carve = Stand::Carve {
                    footprint: Some(a[2]),
                    roof: None,
                    south: a[2],
                    east: a[3],
                    north: None,
                    west: None,
                };
                [
                    (a[0], Stand::Fold { rows: 27.0 }),
                    (a[1], Stand::Prop { depth: 6.0 }),
                    (
                        a[1],
                        Stand::Slab {
                            height: 8.0,
                            lift: 2.0,
                        },
                    ),
                    (a[1], Stand::Ground),
                    (a[2], carve),
                    (
                        a[4],
                        Stand::Turned {
                            east: a[5],
                            depth: None,
                        },
                    ),
                ]
            };
            let eye = Vec3::new(-4.0, 5.0, 9.0);
            for ((a, how), (b, fine_how)) in stands(plain).into_iter().zip(stands(fine)) {
                assert_eq!((b.w(), b.h()), (a.w(), a.h()));
                let (most, fine) = (quads(a, how), quads(b, fine_how));
                assert!(fine <= most, "{how:?}: {fine} faces, not {most}");
                let bounds = |a: Art, how: Stand| {
                    let mut out = Vec::new();
                    fixed(&mut out, eye, a, how, 3.0, 60.0, [1.0; 3]);
                    let at = out.iter().flat_map(|c| c.corners);
                    let (lo, hi) =
                        at.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
                    [lo, hi].map(|v| (v / PX * 100.0).round())
                };
                assert_eq!(
                    bounds(a, how),
                    bounds(b, fine_how),
                    "{how:?}: the same size"
                );
            }
            assert_eq!(
                roof_depth(fine[0], 27.0),
                roof_depth(plain[0], 27.0),
                "folds at the same game row"
            );
        }
        art::set_live_detail(Vec::new());
    }

    /// A picture at the texture's top-left, a letter a color and `.` clear, over a strip of three rows at row 40 that
    /// paints some of its columns.
    fn drawn(rows: &[&str]) -> (Vec<u8>, [u16; 4], [u16; 4]) {
        let mut px = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let mut dot = |x: usize, y: usize, rgb: [u8; 3]| {
            let i = (y * ATLAS_W as usize + x) * 4;
            px[i..i + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        };
        for (y, row) in rows.iter().enumerate() {
            for (x, c) in row.bytes().enumerate().filter(|&(_, c)| c != b'.') {
                dot(x, y, if c == b'k' { [5; 3] } else { [c; 3] });
            }
        }
        let w = rows[0].len();
        for x in 0..w {
            for y in 0..[0, 1, 3, 3][x / 2 % 4] {
                dot(x, 40 + y, [200, y as u8, 0]);
            }
        }
        let rect = |y, h| [0, y, w as u16, h];
        (px, rect(0, rows.len() as u16), rect(40, 3))
    }

    /// A figure with slopes, a hole, an arm apart from its body and a dark edge in places.
    const FIGURE: [&str; 12] = [
        "......kk........",
        ".....kaak.......",
        "....kaaabk......",
        "...aaa.bbbk.....",
        "..aaaa.bbbbb..k.",
        ".aaakaabbbbbb.kk",
        "aaa.kaabbb.bbbcc",
        "aa..aaabbb..bccc",
        ".a..aaabbbb.....",
        "....aa..bbb.....",
        "...kaa...bbk....",
        "..kkkk...kkkk...",
    ];

    #[test]
    fn a_detailed_sprites_sides_follow_its_outline_with_no_gap_and_keep_its_colors() {
        let (px, rect, strip) = drawn(&FIGURE);
        let [w, h] = [rect[2], rect[3]].map(i32::from);
        let color = |x: i32, y: i32| px[((y * ATLAS_W as i32 + x) * 4) as usize];
        let solid = |x: i32, y: i32| {
            (0..w).contains(&x)
                && (0..h).contains(&y)
                && FIGURE[y as usize].as_bytes()[x as usize] != b'.'
        };
        for (d, reach, top, dark) in [
            (2, Reach::Thin, None, false),
            (4, Reach::Deep, None, false),
            (2, Reach::Thin, Some(strip), false),
            (2, Reach::Thin, None, true),
        ] {
            let sides = if dark {
                rim::sides(&px, rect, d)
            } else {
                extrude(&px, rect, reach, top, false, d).split_off(2)
            };
            for y in 0..h {
                for x in 0..w {
                    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                        // The faces over this side of the pixel, and how much of its depth they cover.
                        let (mut deep, mut shown) = (0.0, Vec::new());
                        for f in &sides {
                            let of = |k: usize| f.corners.map(|c| c[k]);
                            let span = |v: [f32; 4]| {
                                (
                                    v.into_iter().fold(9e9, f32::min),
                                    v.into_iter().fold(-9e9, f32::max),
                                )
                            };
                            let ([x0, x1], [y0, y1]) =
                                (<[f32; 2]>::from(span(of(0))), <[f32; 2]>::from(span(of(1))));
                            let (mx, my) = (x as f32 + 0.5, y as f32 + 0.5);
                            let here = if dx != 0 {
                                x0 == mx + 0.5 * dx as f32 && y0 < my && my < y1
                            } else {
                                y0 == my + 0.5 * dy as f32 && x0 < mx && mx < x1
                            };
                            if !here || [f.normal[0], -f.normal[1]] != [dx as f32, dy as f32] {
                                continue;
                            }
                            let (z0, z1) = span(of(2));
                            deep += z1 - z0;
                            let at = |a: f32, b: f32, k: f32, side: u32| {
                                ((a + (b - a) * k) * side as f32) as i32
                            };
                            let (ku, kv) = (
                                (mx - x0) / (x1 - x0).max(1.0),
                                (my - y0) / (y1 - y0).max(1.0),
                            );
                            let [u0, v0, u1, v1] = f.uv;
                            shown.push((
                                at(u0, u1, if dx == 0 { ku } else { 0.0 }, ATLAS_W),
                                at(v0, v1, if dy == 0 { kv } else { 0.0 }, ATLAS_H),
                            ));
                        }
                        let at = format!("detail {d}, {x} {y} toward {dx} {dy}");
                        if !solid(x, y) {
                            assert_eq!(deep, 0.0, "{at}: a side off the figure");
                        } else if !solid(x + dx, y + dy) {
                            assert!(
                                (deep - 1.0).abs() < 1e-5,
                                "{at}: covered {deep} of its depth"
                            );
                            if top.is_none() && !dark {
                                let steps = match reach {
                                    Reach::Thin if dx != 0 => 1,
                                    Reach::Thin => 2,
                                    Reach::Deep => 4,
                                };
                                let from = (0..steps * d as i32)
                                    .map(|k| (x - dx * k, y - dy * k))
                                    .find(|&(x, y)| solid(x, y) && color(x, y) > 40)
                                    .unwrap_or((x, y));
                                let (u, v) = shown[0];
                                assert_eq!(color(u, v), color(from.0, from.1), "{at}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_detailed_sprite_shares_faces_that_draw_the_same() {
        let sides = |rows: &[&str], d| {
            let (px, rect, _) = drawn(rows);
            let n = extrude(&px, rect, Reach::Deep, None, false, d).len() - 2;
            (n, rim::sides(&px, rect, d).len())
        };
        assert_eq!(
            sides(&["a...", "aa..", "aaa.", "aaaa"], 2),
            (10, 10),
            "one across and one down each step, the back and the foot"
        );
        let bump = [".aa", ".aa", "aaa", ".aa", ".aa"];
        assert_eq!(
            [1, 2].map(|d| sides(&bump, d)),
            [(8, 8), (7, 7)],
            "the side runs on behind the bump"
        );
        let dark = ["aaa", "kaa", "aaa"];
        assert_eq!(
            [1, 2].map(|d| sides(&dark, d)),
            [(6, 4), (4, 4)],
            "the side takes a column with every row's color"
        );
    }

    #[test]
    fn a_plain_sprites_faces_stay_as_they_are() {
        let (px, rect, strip) = drawn(&FIGURE);
        let (mut n, mut hash) = (0, 0xcbf2_9ce4_8422_2325u64);
        let mut put = |all: Vec<Face>| {
            n += all.len();
            for f in all {
                let [u0, v0, u1, v1] = f.uv;
                let (aw, ah) = (ATLAS_W as f32, ATLAS_H as f32);
                let uv = [u0 * aw, v0 * ah, u1 * aw, v1 * ah];
                for v in f.corners.as_flattened().iter().chain(&uv).chain(&f.normal) {
                    hash = (hash ^ (v * 12.0).round() as i64 as u64).wrapping_mul(0x100_0000_01b3);
                }
            }
        };
        for reach in [Reach::Thin, Reach::Deep] {
            for (top, painted) in [(None, false), (Some(strip), false), (Some(strip), true)] {
                put(extrude(&px, rect, reach, top, painted, 1));
            }
        }
        put(rim::sides(&px, rect, 1));
        assert_eq!((n, hash), (546, 10_213_515_688_554_508_565));
    }

    #[test]
    fn a_thin_top_keeps_thick_dark_hair_where_a_deep_one_reaches_the_shirt() {
        // A column of three dark pixels over a white one, at the atlas's top-left.
        let mut pixels = vec![0u8; ATLAS_W as usize * 4 * 4];
        for (y, rgb) in [(0, 10), (1, 10), (2, 10), (3, 250)] {
            pixels[y * ATLAS_W as usize * 4..][..4].copy_from_slice(&[rgb, rgb, rgb, 255]);
        }
        let top_row = |reach| {
            let top = extrude(&pixels, [0, 0, 1, 4], reach, None, false, 1)
                .into_iter()
                .find(|f| f.normal == [0.0, 1.0, 0.0])
                .unwrap();
            (top.uv[1] * ATLAS_H as f32) as usize
        };
        assert_eq!(top_row(Reach::Thin), 0, "the hair itself");
        assert_eq!(top_row(Reach::Deep), 3, "past the hair to the shirt");
    }

    #[test]
    fn a_thin_side_takes_the_outline_not_the_shirt_inside_it() {
        // A row of a dark outline pixel then a white one, at the atlas's top-left.
        let mut pixels = vec![0u8; ATLAS_W as usize * 4];
        pixels[..8].copy_from_slice(&[10, 10, 10, 255, 250, 250, 250, 255]);
        let left_col = |reach| {
            let side = extrude(&pixels, [0, 0, 2, 1], reach, None, false, 1)
                .into_iter()
                .find(|f| f.normal == [-1.0, 0.0, 0.0])
                .unwrap();
            (side.uv[0] * ATLAS_W as f32) as usize
        };
        assert_eq!(left_col(Reach::Thin), 0, "the outline");
        assert_eq!(left_col(Reach::Deep), 1, "past it to the white");
    }

    #[test]
    fn a_top_strip_colors_its_columns_and_a_clear_pixel_leaves_the_rest() {
        // Two dark columns at the atlas's top-left, and a strip below them: red over the first, clear over the second.
        let row = ATLAS_W as usize * 4;
        let mut pixels = vec![0u8; row * 4];
        for x in 0..2 {
            pixels[x * 4..x * 4 + 4].copy_from_slice(&[10, 10, 10, 255]);
        }
        pixels[row * 3..row * 3 + 4].copy_from_slice(&[200, 0, 0, 255]);
        let tops: Vec<Face> = extrude(
            &pixels,
            [0, 0, 2, 1],
            Reach::Thin,
            Some([0, 3, 2, 1]),
            false,
            1,
        )
        .into_iter()
        .filter(|f| f.normal == [0.0, 1.0, 0.0])
        .collect();
        let at = |f: &Face| {
            (
                (f.uv[0] * ATLAS_W as f32) as usize,
                (f.uv[1] * ATLAS_H as f32) as usize,
            )
        };
        assert_eq!(tops.len(), 2);
        assert_eq!(
            at(&tops[0]),
            (0, 3),
            "the strip's red caps the first column"
        );
        assert_eq!(at(&tops[1]).1, 0, "the second keeps its own color");
    }

    #[test]
    fn every_sprite_extrudes_to_a_closed_front_and_back() {
        for (name, frames) in art::ALL {
            for &a in *frames {
                let f = faces(a, Reach::Deep, a.top());
                assert!(f.len() >= 2, "{name}");
                assert!(
                    f.iter()
                        .all(|f| f.uv.iter().all(|v| (0.0..=1.0).contains(v))),
                    "{name}: uv out of range"
                );
            }
        }
    }

    #[test]
    fn what_stands_beside_the_player_shows_and_only_what_blocks_the_camera_hides() {
        let mut h = Harvest::calm(7);
        h.me_mut().view_yaw = 0.0;
        h.barrels.clear();
        let without = scene(&h).cards.len();
        let drawn = |h: &mut Harvest, tiles: [f32; 2]| {
            h.barrels = vec![super::super::Barrel {
                pos: [
                    h.me().pos[0] + tiles[0] * TILE,
                    h.me().pos[1] + tiles[1] * TILE,
                ],
                hp: 1.0,
                flash: 0.0,
                by: super::super::ME,
            }];
            scene(h).cards.len() > without
        };
        assert!(
            drawn(&mut h, [0.0, 2.0]),
            "level with the player, off to the side"
        );
        assert!(
            drawn(&mut h, [-0.5, 0.4]),
            "right against the player's side"
        );
        assert!(drawn(&mut h, [-0.5, -1.4]), "right against the other side");
        assert!(
            drawn(&mut h, [-1.0, 2.0]),
            "a little behind, still on screen"
        );
        assert!(drawn(&mut h, [3.0, 0.0]), "ahead");
        assert!(
            !drawn(&mut h, [-1.5, -0.5]),
            "between the camera and the player"
        );
        assert!(!drawn(&mut h, [-4.0, 1.0]), "behind the camera");
    }

    #[test]
    fn a_zombie_and_its_corpse_draw_in_their_style_and_the_default_changes_nothing() {
        use crate::harvest::{Zombie, tests::skinny_but};
        use crate::harvest::{death::Death, juice::Corpse};
        let mut h = Harvest::calm(7);
        h.me_mut().view_yaw = 0.0;
        let at = [h.me().pos[0] + 3.0 * TILE, h.me().pos[1] + 4.0];
        let mut draw = |style: Style, how: fn(&mut Zombie), corpse: bool| {
            let bare = scene(&h).cards.len();
            let kind = skinny_but(|e| e.look.style = style);
            if corpse {
                h.juice.corpses.push(Corpse {
                    art: art::SKINNY_HURT[0],
                    dead: None,
                    style,
                    flip: false,
                    pos: at,
                    z: 0.0,
                    vel: [0.0; 2],
                    vz: 0.0,
                    fall: [1.0, 0.0],
                    age: 1.0,
                    spin: 0.0,
                    death: Death::Topple,
                    air: 0.0,
                });
            } else {
                h.zombies.push(Zombie::new(kind, at, 10.0, 1.0, 0.0));
                how(&mut h.zombies[0]);
            }
            let all = scene(&h).cards.clone();
            h.zombies.clear();
            h.juice.corpses.clear();
            let dark = |c: &&Card| c.tint == LINE_COLOR;
            let looks = |c: &Card| (c.corners, c.uv, c.tint, c.line);
            // A line's width in game pixels, by the detail of the frame the card shows.
            let wide = |c: &Card| {
                let [u, v] = [0, 1].map(|i| (c.uv[i] + c.uv[i + 2]) / 2.0);
                let (u, v) = (u * ATLAS_W as f32, v * ATLAS_H as f32);
                let shows = |a: &Art| {
                    let [x, y, w, h] = a.rect().map(f32::from);
                    (x..x + w).contains(&u) && (y..y + h).contains(&v)
                };
                let all = (0..art::count() as u16).map(Art);
                let a = all.into_iter().find(shows).unwrap();
                c.line / f32::from(a.texels())
            };
            (
                all.len() - bare,
                all.iter().filter(dark).count(),
                all.iter()
                    .filter(|c| !dark(c))
                    .map(looks)
                    .collect::<Vec<_>>(),
                all.iter()
                    .filter(|c| c.line > 0.0)
                    .map(|c| (wide(c), c.normal.x < -0.9))
                    .collect::<Vec<_>>(),
            )
        };
        let hows: [fn(&mut Zombie); 6] = [
            |_| {},
            |z| z.rise = 0.4,
            |z| z.flash = 1.0,
            |z| z.hurt = 1.0,
            |z| z.leader = true,
            |z| z.boss = true,
        ];
        let of = |depth, outline| Style {
            depth: Some(depth),
            outline: Some(outline),
        };
        let lined = of(Depth::Edge, Outline::Thin);
        let black = [
            of(Depth::Edge, Outline::None),
            of(Depth::Black, Outline::None),
            of(Depth::Black, Outline::Thin),
            of(Depth::Black, Outline::Full),
        ];
        for (i, how) in hows.into_iter().enumerate() {
            let own = draw(Style::default(), how, false);
            let [none, sides, half, full] = black.map(|s| draw(s, how, false));
            let shell = draw(lined, how, false);
            let of_game = draw(art::SKINNY_FRONT[0].style().whole(), how, false);
            assert!(own == of_game, "{i}: left out, its sprites' own");
            assert!(none.1 == 0 && none.3.is_empty(), "{i}: none draws neither");
            assert!(sides.0 <= none.0, "{i}: dark sides cost no more");
            for (all, dark, ..) in [&sides, &half, &full] {
                assert_eq!(dark + 1, *all, "{i}: only the picture keeps its colors");
            }
            assert!(none.2.contains(&sides.2[0]) && sides.3.is_empty());
            assert_eq!(
                [&shell, &half, &full].map(|s| s.3.clone()),
                [0.5, 0.5, 1.0].map(|w| vec![(w, true)]),
                "{i}: a line around the picture facing the camera"
            );
            assert_eq!(
                [shell.0, half.0, full.0],
                [none.0, sides.0, sides.0],
                "{i}: a line costs no faces"
            );
            assert_eq!(shell.1, 0, "{i}: nor darkens the sides");
            assert!(
                none.2.iter().filter(|c| !shell.2.contains(c)).count() == 1,
                "{i}: only the picture's own face changes"
            );
        }
        let [none, sides, half, _] = black.map(|s| draw(s, |_| {}, true));
        assert_eq!((none.1, sides.1), (0, 0), "a corpse is flat");
        assert!(half.3.len() == 1 && half == draw(lined, |_| {}, true));
    }

    #[test]
    fn a_line_widens_a_face_and_its_texture_alike_but_not_under_its_feet() {
        let mut f = Face {
            corners: [[0.0; 3], [8.0, 0.0, 0.0], [8.0, 6.0, 0.0], [0.0, 6.0, 0.0]],
            uv: [0.25, 0.25, 0.5, 0.5],
            normal: [0.0, 0.0, -1.0],
            dark: false,
            line: 0.0,
        };
        f.widen(2.0);
        assert_eq!(
            f.corners.map(|c| [c[0], c[1]]),
            [[-2.0, -2.0], [10.0, -2.0], [10.0, 6.0], [-2.0, 6.0]]
        );
        let (u, v) = (2.0 / ATLAS_W as f32, 2.0 / ATLAS_H as f32);
        assert_eq!((f.uv, f.line), ([0.25 - u, 0.25 - v, 0.5 + u, 0.5], 2.0));
    }

    #[test]
    fn a_strip_of_rows_runs_back_over_the_depth_and_on_the_sides_too_when_asked() {
        // Three columns by two at the texture's top-left. The strip's first column is painted, its second only in
        // front and its third not at all.
        let mut px = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let mut dot = |x: usize, y: usize| {
            let i = (y * ATLAS_W as usize + x) * 4;
            px[i..i + 4].copy_from_slice(&[200, 200, 200, 255]);
        };
        for i in 0..6 {
            dot(i % 3, i / 3);
        }
        for (x, y) in [(8, 4), (8, 5), (8, 6), (9, 4)] {
            dot(x, y);
        }
        let at = |strip, sides| extrude(&px, [0, 0, 3, 2], Reach::Thin, strip, sides, 1);
        let strip = Some([8, 4, 3, 3]);
        let (plain, tops, both) = (at(None, false), at(strip, false), at(strip, true));
        // Each face's color as a texel, and how far back it runs.
        let facing = |all: &[Face], n: [f32; 3]| -> Vec<([usize; 2], [i32; 2])> {
            let of = |f: &Face| {
                let mid = |a: usize, side: u32| (f.uv[a] + f.uv[a + 2]) / 2.0 * side as f32;
                let z = f.corners.map(|c| (c[2] * 3.0).round() as i32);
                (
                    [mid(0, ATLAS_W) as usize, mid(1, ATLAS_H) as usize],
                    [*z.iter().min().unwrap(), *z.iter().max().unwrap()],
                )
            };
            all.iter().filter(|f| f.normal == n).map(of).collect()
        };
        let (up, down) = ([0.0, 1.0, 0.0], [0.0, -1.0, 0.0]);
        let (left, right) = ([-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        for painted in [&tops, &both] {
            assert_eq!(
                facing(painted, up),
                [
                    ([8, 5], [0, 3]),
                    ([9, 4], [0, 1]),
                    ([1, 0], [1, 3]),
                    ([2, 0], [0, 3]),
                ]
            );
            assert_eq!(facing(painted, down), facing(&plain, down));
            assert_eq!(facing(painted, right), facing(&plain, right), "a clear one");
        }
        assert_eq!(facing(&tops, left), facing(&plain, left));
        assert_eq!(facing(&both, left), [([8, 5], [0, 3])]);
    }

    #[test]
    fn a_rising_zombie_stays_solid_while_the_eruption_around_it_fades() {
        use crate::harvest::{Fx, Kind, Zombie, effects::effects};
        let mut h = Harvest::calm(7);
        h.map.props.clear();
        h.me_mut().view_yaw = 0.0;
        let at = [h.me().pos[0] + 3.0 * TILE, h.me().pos[1]];
        let kind = Kind::named("skinny");
        h.zombies.push(Zombie::new(kind, at, 10.0, 0.0, 0.0));
        let eruption = effects().zombie_rises;
        h.fx.push(Fx::play(eruption, [at[0], at[1] - 6.0], 0.0));
        let life = eruption.frames.len() as f32 / eruption.fps;
        let shows = |c: &Card, arts: &[Art]| {
            let (u, v) = (
                (c.uv[0] + c.uv[2]) / 2.0 * ATLAS_W as f32,
                (c.uv[1] + c.uv[3]) / 2.0 * ATLAS_H as f32,
            );
            arts.iter().any(|a| {
                let [x, y, w, hh] = a.rect().map(f32::from);
                (x..x + w).contains(&u) && (y..y + hh).contains(&v)
            })
        };
        let walk: Vec<Art> = kind.stats().look.walk.iter().flatten().copied().collect();
        let mut last = f32::MAX;
        for k in [0.2, 0.8, 0.9, 0.97] {
            h.fx[0].t = k * life;
            h.zombies[0].rise = k;
            let s = scene(&h);
            let zombie: Vec<&Card> = s.cards.iter().filter(|c| shows(c, &walk)).collect();
            assert!(
                !zombie.is_empty() && zombie.iter().all(|c| c.alpha == 1.0),
                "the zombie is solid at {k}"
            );
            let mut clear = s.cards.iter().filter(|c| c.alpha < 1.0);
            assert!(
                clear.all(|c| shows(c, eruption.frames)),
                "only the eruption is see-through at {k}"
            );
            let soil = s.cards.iter().filter(|c| shows(c, eruption.frames));
            let alpha = soil.map(|c| c.alpha).fold(0.0, f32::max);
            assert!(
                0.0 < alpha && alpha < last,
                "the eruption fades as it plays: {alpha} at {k}, {last} before"
            );
            last = alpha;
        }
    }

    #[test]
    fn soil_stands_on_the_ground_between_a_climbing_zombie_and_each_viewer() {
        use crate::harvest::{Fx, Kind, Zombie, effects::effects};
        let mut h = Harvest::calm(7).with_players(2).with_views(2);
        h.map.props.clear();
        let kind = Kind::named("skinny");
        let soil = effects().mound_breaks;
        let walk: Vec<Art> = kind.stats().look.walk.iter().flatten().copied().collect();
        let shows = |c: &Card, arts: &[Art]| {
            let (u, v) = (
                (c.uv[0] + c.uv[2]) / 2.0 * ATLAS_W as f32,
                (c.uv[1] + c.uv[3]) / 2.0 * ATLAS_H as f32,
            );
            arts.iter().any(|a| {
                let [x, y, w, hh] = a.rect().map(f32::from);
                (x..x + w).contains(&u) && (y..y + hh).contains(&v)
            })
        };
        for v in 0..2 {
            for turn in 0..8 {
                let yaw = turn as f32 * std::f32::consts::FRAC_PI_4 + 0.2;
                h.players[v].view_yaw = yaw;
                let (at, toward) = (h.players[v].pos, [yaw.cos(), yaw.sin()]);
                let at = [at[0] + toward[0] * 40.0, at[1] + toward[1] * 40.0];
                h.zombies = vec![Zombie::new(kind, at, 10.0, 0.5, 0.0)];
                h.fx = vec![Fx::play(soil, [at[0], at[1] - 6.0], 0.0)];
                let s = h.as_view(v, |h| scene(h));
                let away = |c: &Card| {
                    let far = c
                        .corners
                        .map(|q| (q.x - at[0] * PX) * toward[0] + (q.z - at[1] * PX) * toward[1]);
                    far.into_iter().fold(f32::MAX, f32::min)
                };
                let nearest = |arts: &[Art]| {
                    let own = s.cards.iter().filter(|c| shows(c, arts));
                    own.map(away).fold(f32::MAX, f32::min)
                };
                let (pile, body) = (nearest(soil.frames), nearest(&walk));
                assert!(
                    pile < body && body - pile < 3.0 * PX,
                    "view {v} at {yaw}: soil {pile}, body {body}"
                );
                let foot = s.cards.iter().filter(|c| shows(c, soil.frames));
                let foot = foot
                    .flat_map(|c| c.corners.map(|q| q.y))
                    .fold(f32::MAX, f32::min);
                assert!(
                    foot.abs() < 0.01,
                    "view {v} at {yaw}: its foot is at {foot}"
                );
            }
        }
    }

    #[test]
    fn a_view_stays_within_a_device_budget() {
        let mut worst = 0;
        for seed in 1..20 {
            let mut h = Harvest::new(seed);
            for yaw in 0..8 {
                h.me_mut().view_yaw = yaw as f32 * std::f32::consts::FRAC_PI_4;
                worst = worst.max(scene(&h).cards.len());
            }
        }
        eprintln!("most cards in one view: {worst}");
        assert!(worst < 12_000, "{worst} cards");
    }

    #[test]
    fn a_swarm_with_every_effect_going_stays_within_budget() {
        use crate::harvest::{Kind, Zombie};
        use crate::harvest::{
            death::Death,
            juice::{Corpse, blood},
        };
        let mut h = Harvest::calm(7);
        for i in 0..300 {
            let a = i as f32 * 0.37;
            let r = 12.0 + (i % 40) as f32 * 3.0;
            h.zombies.push(Zombie::new(
                Kind::named("skinny"),
                [h.me().pos[0] + a.cos() * r, h.me().pos[1] + a.sin() * r],
                10.0,
                1.0,
                0.0,
            ));
        }
        for i in 0..60 {
            let a = i as f32 * 0.5;
            let at = [
                h.me().pos[0] + a.cos() * 40.0,
                h.me().pos[1] + a.sin() * 40.0,
            ];
            h.juice.corpse(Corpse {
                art: art::SKINNY_HURT[0],
                dead: None,
                style: Style::default(),
                flip: false,
                pos: at,
                z: 0.0,
                vel: [0.0; 2],
                vz: 0.0,
                fall: [1.0, 0.0],
                age: 0.3,
                spin: 0.0,
                death: Death::ALL[i % Death::ALL.len()],
                air: 0.0,
            });
            h.juice.burst(
                at,
                8.0,
                12,
                [0.0; 2],
                0.0,
                [10.0, 40.0],
                blood(),
                1.5,
                1.0,
                0.0,
            );
        }
        h.juice.ring(h.me().pos, 80.0, 1.0, blood());
        h.juice.ring(h.me().pos, 40.0, 1.0, blood());
        let mut worst = 0;
        for yaw in 0..8 {
            h.me_mut().view_yaw = yaw as f32 * std::f32::consts::FRAC_PI_4;
            worst = worst.max(scene(&h).cards.len());
        }
        eprintln!("most cards with everything going: {worst}");
        assert!(worst < 12_000, "{worst} cards");
    }
}
