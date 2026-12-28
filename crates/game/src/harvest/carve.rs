//! A solid carved from three views of a sprite: seen from above, from the south and from the east. A voxel is
//! solid where all three views are, and each face takes its color from the view that looks at it. The view
//! from above is the sprite itself, unless a separate footprint gives the outline and the sprite only the colors.
//! Drawings from the north and the west, when given, only color the faces they look at; where they are clear, the
//! south and east views color those faces as they do without them.

use crate::detail::Detail;

/// One face of the solid. Corners are in game pixels with x east, y up and z south from the north-west corner
/// on the ground; `uv` is in texture pixels, (u0, v0) at the first corner and (u1, v1) at the third.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub corners: [[f32; 3]; 4],
    pub uv: [f32; 4],
    pub normal: [f32; 3],
}

/// A view's pixel rect in the texture, and its detail.
pub type View = ([u16; 4], Detail);

/// The views in a texture `stride` pixels wide. The south view is as wide as the sprite; the east view is as wide as the
/// sprite is tall, with south on its left; both are as tall as the solid.
pub struct Views {
    pub top: View,
    /// The outline seen from above, as tall and wide as `top`, when the sprite's own outline isn't it.
    pub footprint: Option<View>,
    pub south: View,
    pub east: View,
    /// Seen from the north, east on the left, and from the west, north on the left; as big as the south and east views.
    pub north: Option<View>,
    pub west: Option<View>,
}

/// The view a level face takes its color from.
#[derive(Clone, Copy, PartialEq)]
enum Painter {
    Sprite,
    Footprint,
    South,
    East,
    North,
    West,
}

impl Painter {
    const ALL: [Painter; 6] = [
        Painter::Sprite,
        Painter::Footprint,
        Painter::South,
        Painter::East,
        Painter::North,
        Painter::West,
    ];
}

/// Carves the solid on the finest of its views' grids: a view's own pixel is solid where any of its texture pixels is,
/// and one of a coarser grid covers several of the solid's. Its faces are textured at full detail.
pub fn carve(pixels: &[u8], stride: usize, v: &Views) -> Vec<Quad> {
    let grid = [v.top, v.south, v.east]
        .into_iter()
        .chain(v.footprint)
        .chain(v.north)
        .chain(v.west)
        .map(|(_, d)| usize::from(d.grid))
        .max()
        .unwrap_or(1);
    let alpha = |(r, d): View, x: usize, y: usize| {
        #[cfg(test)]
        tests::READS.set(tests::READS.get() + 1);
        let [rx, ry, rw, rh] = r.map(usize::from);
        let k = usize::from(d.block());
        let [x, y] = [x, y].map(|c| c * usize::from(d.grid) / grid);
        (0..k).any(|j| {
            (0..k).any(|i| {
                let (tx, ty) = (x * k + i, y * k + j);
                tx < rw && ty < rh && pixels[((ry + ty) * stride + rx + tx) * 4 + 3] > 0
            })
        })
    };
    let size =
        |n: u16, d: Detail| usize::from(n).div_ceil(d.block().into()) * grid / usize::from(d.grid);
    let (w, d) = (size(v.top.0[2], v.top.1), size(v.top.0[3], v.top.1));
    let h = size(v.south.0[3], v.south.1).min(size(v.east.0[3], v.east.1));
    // Texture coordinates of `view`, `c` of the solid's pixels in from its left edge, and from its top.
    let l = |(r, d): View, c: f32| r[0] as f32 + c * d.texels as f32 / grid as f32;
    let t = |(r, d): View, c: f32| r[1] as f32 + c * d.texels as f32 / grid as f32;
    // `up` counts from the ground; the views' rows count down from the top.
    let footprint = v.footprint.unwrap_or(v.top);
    let mask = |view: View, across: usize, down: usize| -> Vec<bool> {
        (0..across * down)
            .map(|i| alpha(view, i % across, i / across))
            .collect()
    };
    let (sprite, floor) = (mask(v.top, w, d), mask(footprint, w, d));
    let (front, side) = (mask(v.south, w, h), mask(v.east, d, h));
    let back = v.north.map(|n| mask(n, w, h));
    let far_side = v.west.map(|n| mask(n, d, h));
    let on_floor = |x: usize, z: usize| floor[z * w + x];
    let in_front = |x: usize, up: usize| front[(h - 1 - up) * w + x];
    let in_side = |z: usize, up: usize| side[(h - 1 - up) * d + d - 1 - z];
    let solid = |x: usize, z: usize, up: usize| on_floor(x, z) && in_front(x, up) && in_side(z, up);
    // Whether the solid's layer `b` hides all of layer `a`, which then has no faces that way: most of a building's do.
    let hides_up = |a: usize, b: usize| {
        (0..w).all(|x| !in_front(x, a) || in_front(x, b))
            && (0..d).all(|z| !in_side(z, a) || in_side(z, b))
    };
    let hides_z = |a: usize, b: usize| {
        (0..w).all(|x| !on_floor(x, a) || on_floor(x, b))
            && (0..h).all(|up| !in_side(a, up) || in_side(b, up))
    };
    let hides_x = |a: usize, b: usize| {
        (0..d).all(|z| !on_floor(a, z) || on_floor(b, z))
            && (0..h).all(|up| !in_front(a, up) || in_front(b, up))
    };
    let mut out = Vec::new();
    let (wf, hf, df) = (w as f32, h as f32, d as f32);

    // Each column's highest layer, and the lowest of the unbroken run under it: all the view from above can see.
    let seen: Vec<Option<(usize, usize)>> = (0..w * d)
        .map(|i| {
            let (x, z) = (i % w, i / w);
            let top = (0..h).rev().find(|&up| solid(x, z, up))?;
            let foot = (0..top).rev().take_while(|&up| solid(x, z, up)).last();
            Some((top, foot.unwrap_or(top)))
        })
        .collect();
    // What colors a level face: the view from above where that sees it, else the side view that sees its voxel.
    let painter = |x: usize, z: usize, up: usize, top: bool| {
        let (highest, foot) = seen[z * w + x].unwrap_or((up, up));
        if up == if top { highest } else { foot } {
            return if sprite[z * w + x] {
                Painter::Sprite
            } else {
                Painter::Footprint
            };
        }
        let r = h - 1 - up;
        if (z + 1..d).all(|z| !solid(x, z, up)) {
            Painter::South
        } else if (x + 1..w).all(|x| !solid(x, z, up)) {
            Painter::East
        } else if back.as_ref().is_some_and(|b| b[r * w + w - 1 - x])
            && (0..z).all(|z| !solid(x, z, up))
        {
            Painter::North
        } else if far_side.as_ref().is_some_and(|f| f[r * d + z])
            && (0..x).all(|x| !solid(x, z, up))
        {
            Painter::West
        } else {
            Painter::South
        }
    };
    // Undersides, as of a roof overhanging its walls, are colored the way tops are.
    for (up, top) in (0..h).flat_map(|up| [(up, true), (up, false)]) {
        let next = if top { up + 1 } else { up.wrapping_sub(1) };
        if (!top && up == 0) || (next < h && hides_up(up, next)) {
            continue;
        }
        let by: Vec<Option<Painter>> = (0..w * d)
            .map(|i| {
                let (x, z) = (i % w, i / w);
                let open = solid(x, z, up) && (next >= h || !solid(x, z, next));
                open.then(|| painter(x, z, up, top))
            })
            .collect();
        for from in Painter::ALL {
            if !by.contains(&Some(from)) {
                continue;
            }
            for [x0, z0, x1, z1] in rects(w, d, |x, z| by[z * w + x] == Some(from)) {
                let y = if top { up + 1 } else { up } as f32;
                let row = (h - 1 - up) as f32 + 0.5;
                // A side view gives the whole face its voxels' one row, running along the axis that view shows.
                let along = |view: View, a: f32, b: f32| {
                    let v = t(view, row);
                    [l(view, a), v, l(view, b), v]
                };
                let (nw, ne, se, sw) = ([x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]);
                let by_x = if top {
                    [nw, ne, se, sw]
                } else {
                    [sw, se, ne, nw]
                };
                let by_z = if top {
                    [sw, nw, ne, se]
                } else {
                    [se, ne, nw, sw]
                };
                let above = |view: View| {
                    let (a, b) = if top { (z0, z1) } else { (z1, z0) };
                    [l(view, x0), t(view, a), l(view, x1), t(view, b)]
                };
                let (corners, uv) = match from {
                    Painter::Sprite => (by_x, above(v.top)),
                    Painter::Footprint => (by_x, above(footprint)),
                    Painter::South => (by_x, along(v.south, x0, x1)),
                    Painter::North => (by_x, along(v.north.unwrap_or(v.south), wf - x0, wf - x1)),
                    Painter::East => (by_z, along(v.east, df - z1, df - z0)),
                    Painter::West => (by_z, along(v.west.unwrap_or(v.east), z1, z0)),
                };
                out.push(Quad {
                    corners,
                    uv,
                    normal: [0.0, if top { 1.0 } else { -1.0 }, 0.0],
                });
            }
        }
    }
    for z in 0..d {
        for (dz, face) in [(1, 1.0f32), (-1, -1.0)] {
            let next = z.wrapping_add_signed(dz);
            if next < d && hides_z(z, next) {
                continue;
            }
            let open = |x: usize, up: usize| next >= d || !solid(x, next, up);
            let north = v.north.filter(|_| face < 0.0);
            let from_north = |x: usize, r: usize| {
                north.is_some() && back.as_ref().is_some_and(|b| b[r * w + w - 1 - x])
            };
            for own in [false, true]
                .into_iter()
                .filter(|&own| !own || north.is_some())
            {
                for [x0, r0, x1, r1] in rects(w, h, |x, r| {
                    solid(x, z, h - 1 - r) && open(x, h - 1 - r) && from_north(x, r) == own
                }) {
                    let zf = if face > 0.0 { z as f32 + 1.0 } else { z as f32 };
                    // Seen from the north, column c is x = w - 1 - c.
                    let uv = match north.filter(|_| own) {
                        Some(n) => [l(n, wf - x0), t(n, r0), l(n, wf - x1), t(n, r1)],
                        None => [
                            l(v.south, x0),
                            t(v.south, r0),
                            l(v.south, x1),
                            t(v.south, r1),
                        ],
                    };
                    out.push(Quad {
                        corners: [
                            [x0, hf - r0, zf],
                            [x1, hf - r0, zf],
                            [x1, hf - r1, zf],
                            [x0, hf - r1, zf],
                        ],
                        uv,
                        normal: [0.0, 0.0, face],
                    });
                }
            }
        }
    }
    for x in 0..w {
        for (dx, face) in [(1, 1.0f32), (-1, -1.0)] {
            let next = x.wrapping_add_signed(dx);
            if next < w && hides_x(x, next) {
                continue;
            }
            let open = |z: usize, up: usize| next >= w || !solid(next, z, up);
            let west = v.west.filter(|_| face < 0.0);
            // Seen from the east, south is on the left: column c is z = d - 1 - c. Seen from the west, column c is z.
            let from_west = |c: usize, r: usize| {
                west.is_some() && far_side.as_ref().is_some_and(|f| f[r * d + d - 1 - c])
            };
            for own in [false, true]
                .into_iter()
                .filter(|&own| !own || west.is_some())
            {
                for [c0, r0, c1, r1] in rects(d, h, |c, r| {
                    solid(x, d - 1 - c, h - 1 - r)
                        && open(d - 1 - c, h - 1 - r)
                        && from_west(c, r) == own
                }) {
                    let xf = if face > 0.0 { x as f32 + 1.0 } else { x as f32 };
                    let (south, north) = (df - c0, df - c1);
                    let uv = match west.filter(|_| own) {
                        Some(wv) => [l(wv, south), t(wv, r0), l(wv, north), t(wv, r1)],
                        None => [l(v.east, c0), t(v.east, r0), l(v.east, c1), t(v.east, r1)],
                    };
                    out.push(Quad {
                        corners: [
                            [xf, hf - r0, south],
                            [xf, hf - r0, north],
                            [xf, hf - r1, north],
                            [xf, hf - r1, south],
                        ],
                        uv,
                        normal: [face, 0.0, 0.0],
                    });
                }
            }
        }
    }
    let corners = out.iter_mut().flat_map(|q| q.corners.iter_mut().flatten());
    corners.for_each(|c| *c /= grid as f32);
    out
}

/// Covers the set cells of a `w` by `h` grid with rectangles, greedily: [x0, y0, x1, y1] with exclusive ends.
fn rects(w: usize, h: usize, set: impl Fn(usize, usize) -> bool) -> Vec<[f32; 4]> {
    #[cfg(test)]
    tests::SWEEPS.set(tests::SWEEPS.get() + 1);
    let mut taken = vec![false; w * h];
    let mut out = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if taken[y * w + x] || !set(x, y) {
                continue;
            }
            let free = |x: usize, y: usize, taken: &[bool]| !taken[y * w + x] && set(x, y);
            let mut x1 = x + 1;
            while x1 < w && free(x1, y, &taken) {
                x1 += 1;
            }
            let mut y1 = y + 1;
            while y1 < h && (x..x1).all(|cx| free(cx, y1, &taken)) {
                y1 += 1;
            }
            for cy in y..y1 {
                for cx in x..x1 {
                    taken[cy * w + cx] = true;
                }
            }
            out.push([x as f32, y as f32, x1 as f32, y1 as f32]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    thread_local! {
        /// View pixels looked up in the texture, and layers searched for faces.
        pub static READS: Cell<usize> = const { Cell::new(0) };
        pub static SWEEPS: Cell<usize> = const { Cell::new(0) };
    }

    /// A texture with three rects side by side: top `w`x`d`, south `w`x`h`, east `d`x`h`, all opaque unless `hole` says.
    fn texture(
        w: usize,
        d: usize,
        h: usize,
        hole: impl Fn(usize, usize, usize) -> bool,
    ) -> (Vec<u8>, usize, Views) {
        let stride = w + w + d;
        let rows = d.max(h);
        let mut px = vec![0u8; stride * rows * 4];
        let rects = [(0, w, d), (w, w, h), (2 * w, d, h)];
        for (k, &(x0, rw, rh)) in rects.iter().enumerate() {
            for y in 0..rh {
                for x in 0..rw {
                    if !hole(k, x, y) {
                        px[(y * stride + x0 + x) * 4 + 3] = 255;
                    }
                }
            }
        }
        let r = |(x0, rw, rh): (usize, usize, usize)| {
            ([x0 as u16, 0, rw as u16, rh as u16], Detail::HALF)
        };
        (
            px,
            stride,
            Views {
                top: r(rects[0]),
                footprint: None,
                south: r(rects[1]),
                east: r(rects[2]),
                north: None,
                west: None,
            },
        )
    }

    #[test]
    fn a_full_block_is_five_faces() {
        let (px, stride, v) = texture(6, 4, 3, |_, _, _| false);
        let q = carve(&px, stride, &v);
        assert_eq!(q.len(), 5, "top and four sides; the bottom is never seen");
        let top = q.iter().find(|q| q.normal == [0.0, 1.0, 0.0]).unwrap();
        assert_eq!(top.corners[2], [6.0, 3.0, 4.0]);
    }

    #[test]
    fn a_bigger_solid_reads_each_view_once_and_searches_no_more_layers() {
        for n in [4, 32] {
            let (px, stride, v) = texture(n, n, n, |_, _, _| false);
            READS.set(0);
            SWEEPS.set(0);
            carve(&px, stride, &v);
            assert_eq!(
                READS.get(),
                4 * n * n,
                "the top twice, as its own footprint"
            );
            assert_eq!(SWEEPS.get(), 5, "the top and four sides");
        }
    }

    #[test]
    fn a_notch_in_the_south_view_lowers_the_roof_there() {
        // The south view's top row is clear over its left half: a hood lower than the cabin.
        let (px, stride, v) = texture(4, 2, 3, |k, x, y| k == 1 && y == 0 && x < 2);
        let q = carve(&px, stride, &v);
        let tops: Vec<f32> = q
            .iter()
            .filter(|q| q.normal == [0.0, 1.0, 0.0])
            .map(|q| q.corners[0][1])
            .collect();
        assert!(tops.contains(&2.0) && tops.contains(&3.0), "{tops:?}");
    }

    #[test]
    fn the_east_view_is_read_with_south_on_its_left() {
        // Clear the east view's left column: the southern row of the solid disappears.
        let (px, stride, v) = texture(2, 3, 2, |k, x, _| k == 2 && x == 0);
        let q = carve(&px, stride, &v);
        let south = q
            .iter()
            .filter(|q| q.normal == [0.0, 0.0, 1.0])
            .map(|q| q.corners[0][2])
            .fold(0.0, f32::max);
        assert_eq!(south, 2.0);
    }

    #[test]
    fn rects_cover_exactly_the_set_cells() {
        let set = |x: usize, y: usize| !(x + y).is_multiple_of(3);
        let mut covered = [false; 7 * 5];
        for [x0, y0, x1, y1] in rects(7, 5, set) {
            for (x, y) in (y0 as usize..y1 as usize)
                .flat_map(|y| (x0 as usize..x1 as usize).map(move |x| (x, y)))
            {
                assert!(!covered[y * 7 + x] && set(x, y));
                covered[y * 7 + x] = true;
            }
        }
        assert!((0..5).all(|y| (0..7).all(|x| covered[y * 7 + x] == set(x, y))));
    }

    #[test]
    fn a_footprint_sets_the_outline_while_the_sprite_keeps_the_colors() {
        // The top view is fully opaque, but the footprint (the east view's rect reused) clears column 0.
        let (px, stride, mut v) = texture(3, 3, 3, |k, x, _| k == 2 && x == 0);
        v.footprint = Some(v.east);
        let q = carve(&px, stride, &v);
        let west = q
            .iter()
            .filter(|q| q.normal == [0.0, 1.0, 0.0])
            .map(|q| q.corners[0][0])
            .fold(f32::MAX, f32::min);
        assert_eq!(west, 1.0, "the footprint's clear column is gone");
        let top = q.iter().find(|q| q.normal == [0.0, 1.0, 0.0]).unwrap();
        assert_eq!(
            top.uv[0],
            v.top.0[0] as f32 + 1.0,
            "colors still come from the sprite"
        );
    }

    #[test]
    fn where_the_footprint_reaches_past_the_sprite_its_color_tops_the_solid() {
        // The sprite (top) is clear in column 0; the footprint (east rect, all opaque) still makes it solid.
        let (px, stride, mut v) = texture(3, 3, 3, |k, x, _| k == 0 && x == 0);
        v.footprint = Some(v.east);
        let q = carve(&px, stride, &v);
        let tops: Vec<&Quad> = q.iter().filter(|q| q.normal == [0.0, 1.0, 0.0]).collect();
        let edge = tops.iter().find(|q| q.corners[0][0] == 0.0).unwrap();
        assert_eq!(
            edge.uv[0], v.east.0[0] as f32,
            "the clear column is colored from the footprint"
        );
        assert!(
            tops.iter().any(|q| q.uv[0] == v.top.0[0] as f32 + 1.0),
            "the rest from the sprite"
        );
    }

    #[test]
    fn a_north_view_colors_the_north_faces_mirrored_and_the_south_view_fills_where_it_is_clear() {
        // The footprint (the south rect) keeps the solid whole; the sprite (top), clear in column 0, is the north view.
        let (px, stride, mut v) = texture(3, 3, 3, |k, x, _| k == 0 && x == 0);
        (v.footprint, v.north) = (Some(v.south), Some(v.top));
        let q = carve(&px, stride, &v);
        let uvs = |normal: [f32; 3]| {
            q.iter()
                .filter(|q| q.normal == normal)
                .map(|q| [q.uv[0], q.uv[2]])
                .collect::<Vec<_>>()
        };
        let (t, s) = (v.top.0[0] as f32, v.south.0[0] as f32);
        assert!(
            uvs([0.0, 0.0, -1.0]).contains(&[t + 3.0, t + 1.0]),
            "x 0 and 1 from north columns 2 and 1"
        );
        assert!(
            uvs([0.0, 0.0, -1.0]).contains(&[s + 2.0, s + 3.0]),
            "x 2 from the south view, the north view clear there"
        );
        assert!(
            uvs([0.0, 0.0, 1.0])
                .iter()
                .all(|&[u0, _]| u0 >= s && u0 < s + 3.0),
            "the south faces keep the south view"
        );
        let mut no_north = v;
        no_north.north = None;
        assert_eq!(
            carve(&px, stride, &no_north).len() + 1,
            q.len(),
            "the north faces split where their colors come from"
        );
    }

    /// The picture and its views twice as fine, at `detail`.
    fn doubled(px: &[u8], stride: usize, v: &Views, detail: Detail) -> (Vec<u8>, Views) {
        let rows = px.len() / 4 / stride;
        let fine = (0..rows * 2)
            .flat_map(|y| (0..stride * 2).map(move |x| (y / 2 * stride + x / 2) * 4))
            .flat_map(|i| px[i..i + 4].to_vec())
            .collect();
        let up = |(r, _): View| (r.map(|n| n * 2), detail);
        let views = Views {
            top: up(v.top),
            footprint: v.footprint.map(up),
            south: up(v.south),
            east: up(v.east),
            north: v.north.map(up),
            west: v.west.map(up),
        };
        (fine, views)
    }

    #[test]
    fn a_finer_copy_carves_the_same_solid_with_its_faces_at_full_detail() {
        let (px, stride, v) = texture(4, 3, 3, |k, x, y| k == 1 && y == 0 && x < 2);
        for detail in [Detail::of(2, 1).unwrap(), Detail::PLAIN] {
            let (fine, v2) = doubled(&px, stride, &v, detail);
            let (plain, detailed) = (carve(&px, stride, &v), carve(&fine, stride * 2, &v2));
            assert_eq!(plain.len(), detailed.len());
            for (a, b) in plain.iter().zip(&detailed) {
                assert_eq!((a.corners, a.uv.map(|u| u * 2.0)), (b.corners, b.uv));
            }
        }
    }

    #[test]
    fn a_pixel_of_the_finer_grid_cuts_half_a_game_pixel_and_a_block_of_extra_detail_none() {
        let (px, stride, v) = texture(4, 3, 3, |_, _, _| false);
        let lowest = |detail| {
            let (mut fine, v2) = doubled(&px, stride, &v, detail);
            let [x, y, ..] = v2.south.0.map(usize::from);
            fine[(y * stride * 2 + x) * 4 + 3] = 0;
            carve(&fine, stride * 2, &v2)
                .iter()
                .filter(|q| q.normal == [0.0, 1.0, 0.0])
                .map(|q| (q.corners[0][1], q.corners[1][0] - q.corners[0][0]))
                .fold((9.0, 0.0), |a, b| if b.0 < a.0 { b } else { a })
        };
        assert_eq!(lowest(Detail::PLAIN), (2.5, 0.5));
        assert_eq!(lowest(Detail::of(2, 1).unwrap()), (3.0, 4.0));
    }

    #[test]
    fn views_of_both_grids_carve_one_solid_the_size_each_says() {
        let (px, stride, v) = texture(4, 3, 3, |k, x, y| k == 1 && y == 0 && x < 2);
        let (fine, up) = doubled(&px, stride, &v, Detail::PLAIN);
        let plain = carve(&fine, stride * 2, &up);
        // The same picture's older rects, read from the finer texture's own corner.
        let mut both = fine.clone();
        for y in 0..3 {
            for x in 0..4 {
                let from = (y * stride + usize::from(v.south.0[0]) + x) * 4;
                let to = (y * stride * 2 + x) * 4;
                both[to..to + 4].copy_from_slice(&px[from..from + 4]);
            }
        }
        let mixed = Views {
            top: up.footprint.unwrap_or(up.east),
            footprint: Some(up.east),
            south: ([0, 0, 4, 3], Detail::HALF),
            ..up
        };
        let bounds = |q: &[Quad]| {
            let at = q.iter().flat_map(|q| q.corners);
            at.fold([0.0f32; 3], |m, c| std::array::from_fn(|i| m[i].max(c[i])))
        };
        let same_south = Views {
            top: up.east,
            footprint: Some(up.east),
            ..up
        };
        assert_eq!(bounds(&plain), [4.0, 3.0, 3.0]);
        let (a, b) = (
            carve(&fine, stride * 2, &same_south),
            carve(&both, stride * 2, &mixed),
        );
        assert_eq!(bounds(&a), bounds(&b));
        assert_eq!(a.len(), b.len());
        assert!(a.iter().zip(&b).all(|(a, b)| a.corners == b.corners));
    }

    #[test]
    fn an_overhang_closes_its_underside() {
        // A south view whose bottom row is clear only at x 0: that column overhangs from one up.
        let (px, stride, v) = texture(3, 3, 3, |k, x, y| k == 1 && x == 0 && y == 2);
        let q = carve(&px, stride, &v);
        let under: Vec<&Quad> = q.iter().filter(|q| q.normal == [0.0, -1.0, 0.0]).collect();
        assert_eq!(
            under.len(),
            1,
            "one face under the overhang, none on the ground"
        );
        assert!(
            under[0].corners.iter().all(|c| c[1] == 1.0 && c[0] <= 1.0),
            "{:?}",
            under[0].corners
        );
    }

    #[test]
    fn a_ledge_under_a_canopy_takes_the_side_view_that_sees_it_not_the_canopys_color() {
        // A canopy over the whole of the top layer; below it the south view keeps x 1, and the lowest layer x 1 and 2.
        let hole = |k, x, y| k == 1 && ((y == 1 && x != 1) || (y == 2 && !(x == 1 || x == 2)));
        let (px, stride, v) = texture(4, 3, 3, hole);
        let q = carve(&px, stride, &v);
        let tops = |y: f32| {
            q.iter()
                .filter(move |q| q.normal == [0.0, 1.0, 0.0] && q.corners[0][1] == y)
                .collect::<Vec<_>>()
        };
        let within = |uv: [f32; 4], ([x, y, w, h], _): View| {
            let on =
                |a: f32, from: u16, n: u16| (f32::from(from)..=f32::from(from + n)).contains(&a);
            on(uv[0], x, w) && on(uv[2], x, w) && on(uv[1], y, h) && on(uv[3], y, h)
        };
        assert!(tops(3.0).iter().all(|q| within(q.uv, v.top)), "the canopy");
        let ledge = tops(1.0);
        assert!(!ledge.is_empty());
        for q in ledge {
            assert!(
                within(q.uv, v.south) || within(q.uv, v.east),
                "the ledge at x 2: {q:?}"
            );
            assert_eq!(q.uv[1], q.uv[3], "one row of the view, the ledge's own");
            assert_eq!(q.uv[1], 2.5);
        }
        for q in &q {
            let [a, b, c] = [q.corners[0], q.corners[1], q.corners[2]];
            let (e, f) = (
                [0, 1, 2].map(|i| b[i] - a[i]),
                [0, 1, 2].map(|i| c[i] - b[i]),
            );
            let up = e[2] * f[0] - e[0] * f[2];
            assert!(
                q.normal[1] == 0.0 || up * q.normal[1] < 0.0,
                "turned the way it faces: {q:?}"
            );
        }
    }
}
