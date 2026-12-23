//! A figure's dark sides in the 3D view, and the dark line around it.

use super::view3d::Face;
use crate::art::ATLAS_W;
use crate::style::Outline;

/// `palette.txt`'s 0D0A10.
pub(super) const COLOR: [f32; 3] = [13.0 / 255.0, 10.0 / 255.0, 16.0 / 255.0];
/// How deep behind the picture the line lies, of the figure's depth: its rectangles run on under the picture.
const BEHIND: f32 = 0.1;

/// Which cells of a picture are solid, on a grid with room for a line on the left, right and top.
struct Grid {
    w: usize,
    h: usize,
    solid: Vec<bool>,
}

impl Grid {
    fn at(&self, x: isize, y: isize) -> bool {
        x >= 0
            && y >= 0
            && x < self.w as isize
            && y < self.h as isize
            && self.solid[y as usize * self.w + x as usize]
    }

    /// The same grid with every cell beside a solid one filled in, corners too. Nothing goes under the bottom row, so
    /// a figure keeps its feet on the ground.
    fn grown(&self) -> Self {
        let near = |i: usize| {
            let (x, y) = ((i % self.w) as isize, (i / self.w) as isize);
            (-1..=1).any(|j| (-1..=1).any(|k| self.at(x + k, y + j)))
        };
        Self {
            solid: (0..self.solid.len()).map(near).collect(),
            ..*self
        }
    }

    /// Whether every cell from (x0, y0) up to (x1, y1) is solid.
    fn all(&self, [x0, y0, x1, y1]: [usize; 4]) -> bool {
        (y0..y1).all(|y| {
            self.solid[y * self.w + x0..y * self.w + x1]
                .iter()
                .all(|s| *s)
        })
    }

    /// The biggest rectangles of solid cells around (x, y), one as wide and one as tall as it goes first.
    fn around(&self, x: usize, y: usize) -> [[usize; 4]; 2] {
        let mut out = [[x, y, x + 1, y + 1]; 2];
        for (r, order) in out.iter_mut().zip([[0, 2, 1, 3], [1, 3, 0, 2]]) {
            for side in order {
                loop {
                    let mut wider = *r;
                    match side {
                        0 | 1 if r[side] == 0 => break,
                        0 | 1 => wider[side] -= 1,
                        _ if r[side] == [self.w, self.h][side - 2] => break,
                        _ => wider[side] += 1,
                    }
                    if !self.all(wider) {
                        break;
                    }
                    *r = wider;
                }
            }
        }
        out
    }
}

/// Dark faces for the sprite at `rect`, `d` texture pixels to a game pixel: the line's, front and back, then the
/// sides along it. With `solid` they are a dark figure's own sides. Without, they are the far sides of a shell around
/// one that keeps its colors, so the line shows only past the figure's edge and never between its front and sides.
/// `around` is for a sprite that can also be seen from behind.
pub(super) fn faces(
    pixels: &[u8],
    rect: [u16; 4],
    d: u8,
    outline: Outline,
    solid: bool,
    around: bool,
) -> Vec<Face> {
    let [rx, ry, w, h] = rect.map(usize::from);
    let d = d.max(1) as usize;
    // Cells across a game pixel.
    let m = if outline == Outline::Thin { 2 } else { 1 };
    let (cw, ch) = ((w * m).div_ceil(d), (h * m).div_ceil(d));
    let opaque = |x: usize, y: usize| pixels[((ry + y) * ATLAS_W as usize + rx + x) * 4 + 3] > 0;
    // The texture pixels cell `i` covers, along a side `most` long.
    let covers = |i: usize, most: usize| i * d / m..((i + 1) * d).div_ceil(m).min(most);
    let (gw, gh) = (cw + 2, ch + 1);
    let cell = |i: usize| (i % gw, i / gw);
    let inside = |x: usize, y: usize| (1..=cw).contains(&x) && y >= 1;
    let own = Grid {
        w: gw,
        h: gh,
        solid: (0..gw * gh)
            .map(cell)
            .map(|(x, y)| {
                inside(x, y) && covers(y - 1, h).any(|j| covers(x - 1, w).any(|i| opaque(i, j)))
            })
            .collect(),
    };
    let lined = outline != Outline::None;
    if !lined && !solid {
        return Vec::new();
    }
    let (front, away) = if solid { (BEHIND, 1.0) } else { (1.0, -1.0) };
    let shape = if lined { own.grown() } else { own };
    let unit = d as f32 / m as f32;
    let at = |x: usize, y: usize| [(x as f32 - 1.0) * unit, (y as f32 - 1.0) * unit];
    let dark = |corners, normal| Face {
        corners,
        uv: [0.0; 4],
        normal,
        dark: true,
    };
    let mut out = Vec::new();
    if lined {
        // Every cell the picture doesn't fill, which a detailed one's edge cells may not.
        let mut left: Vec<usize> = (0..gw * gh)
            .filter(|&i| shape.solid[i])
            .filter(|&i| {
                let (x, y) = cell(i);
                !inside(x, y) || covers(y - 1, h).any(|j| covers(x - 1, w).any(|i| !opaque(i, j)))
            })
            .collect();
        let mut rects: Vec<[usize; 4]> = left
            .iter()
            .flat_map(|&i| shape.around(i % gw, i / gw))
            .collect();
        rects.sort_unstable();
        rects.dedup();
        let holds = |[x0, y0, x1, y1]: [usize; 4], i: usize| {
            let (x, y) = cell(i);
            (x0..x1).contains(&x) && (y0..y1).contains(&y)
        };
        while !left.is_empty() {
            let most = |r: &&[usize; 4]| left.iter().filter(|&&i| holds(**r, i)).count();
            let Some(&r) = rects.iter().max_by_key(most) else {
                break;
            };
            // No bigger than what it covers, so the least of it lies hidden under the picture.
            let mut fit = [gw, gh, 0, 0];
            left.retain(|&i| {
                let (x, y) = cell(i);
                let held = holds(r, i);
                if held {
                    fit = [
                        fit[0].min(x),
                        fit[1].min(y),
                        fit[2].max(x + 1),
                        fit[3].max(y + 1),
                    ];
                }
                !held
            });
            let ([x0, y0], [x1, y1]) = (at(fit[0], fit[1]), at(fit[2], fit[3]));
            for (z, n) in [(front, -1.0), (1.0 - front, 1.0)] {
                out.push(dark(
                    [[x0, y0, z], [x1, y0, z], [x1, y1, z], [x0, y1, z]],
                    [0.0, 0.0, n],
                ));
            }
        }
    }
    // Runs of bare edge become one face each.
    let runs = |n: usize, bare: &dyn Fn(usize) -> bool| {
        let mut runs = Vec::new();
        let mut i = 0;
        while i < n {
            let run = (i..n).take_while(|&k| bare(k)).count();
            if run > 0 {
                runs.push((i, i + run));
            }
            i += run.max(1);
        }
        runs
    };
    for x in 0..gw {
        for (side, edge, n) in [(-1, x, -1.0), (1, x + 1, 1.0)] {
            let bare = |y: usize| {
                shape.at(x as isize, y as isize) && !shape.at(x as isize + side, y as isize)
            };
            for (from, to) in runs(gh, &bare) {
                let ([xf, y0], [_, y1]) = (at(edge, from), at(edge, to));
                out.push(dark(
                    [[xf, y0, 0.0], [xf, y0, 1.0], [xf, y1, 1.0], [xf, y1, 0.0]],
                    [n * away, 0.0, 0.0],
                ));
                if !solid && to == gh {
                    // Seen from above, a shell's far side ends in a spike by the foot. This squares it off, and shows
                    // only when that side does.
                    let xi = xf - n * unit;
                    for z in [0.0, 1.0].into_iter().take(1 + around as usize) {
                        out.push(dark(
                            [[xi, y0, z], [xf, y0, z], [xf, y1, z], [xi, y1, z]],
                            [-n, 0.0, 0.0],
                        ));
                    }
                }
            }
        }
    }
    for y in 0..gh {
        for (side, edge, n) in [(-1, y, 1.0), (1, y + 1, -1.0)] {
            // The shell stays open on the ground, where its floor would show around the feet.
            if !solid && edge == gh {
                continue;
            }
            let bare = |x: usize| {
                shape.at(x as isize, y as isize) && !shape.at(x as isize, y as isize + side)
            };
            for (from, to) in runs(gw, &bare) {
                let ([x0, yf], [x1, _]) = (at(from, edge), at(to, edge));
                out.push(dark(
                    [[x0, yf, 1.0], [x1, yf, 1.0], [x1, yf, 0.0], [x0, yf, 0.0]],
                    [0.0, n * away, 0.0],
                ));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::ATLAS_H;

    /// A texture with `rows` at `at`, `#` solid.
    fn texture(at: [usize; 2], rows: &[&str]) -> Vec<u8> {
        let mut px = vec![0; (ATLAS_W * ATLAS_H * 4) as usize];
        for (y, r) in rows.iter().enumerate() {
            for (x, _) in r.bytes().enumerate().filter(|&(_, c)| c == b'#') {
                let i = ((at[1] + y) * ATLAS_W as usize + at[0] + x) * 4;
                px[i..i + 4].copy_from_slice(&[90, 90, 90, 255]);
            }
        }
        px
    }

    /// Whether the line shows at a point, in texture pixels, from the front.
    fn line_at(all: &[Face], [x, y]: [f32; 2]) -> bool {
        all.iter().filter(|f| f.normal[2] < 0.0).any(|f| {
            let ([x0, y0, _], [x1, y1, _]) = (f.corners[0], f.corners[2]);
            (x0..x1).contains(&x) && (y0..y1).contains(&y)
        })
    }

    /// The box around all faces.
    fn bounds(all: &[Face]) -> [f32; 4] {
        let of = |k: usize| all.iter().flat_map(|f| f.corners).map(move |c| c[k]);
        let (lo, hi) = (f32::INFINITY, f32::NEG_INFINITY);
        [
            of(0).fold(lo, f32::min),
            of(1).fold(lo, f32::min),
            of(0).fold(hi, f32::max),
            of(1).fold(hi, f32::max),
        ]
    }

    #[test]
    fn a_line_goes_around_a_sprite_that_fills_its_box_and_stops_at_its_feet() {
        // The neighbor right beside it in the texture is not part of it.
        let px = texture([8, 8], &["##.###", "##.###"]);
        let all = |o| faces(&px, [8, 8, 2, 2], 1, o, true, false);
        assert_eq!(bounds(&all(Outline::None)), [0.0, 0.0, 2.0, 2.0]);
        assert_eq!(bounds(&all(Outline::Thin)), [-0.5, -0.5, 2.5, 2.0]);
        assert_eq!(bounds(&all(Outline::Full)), [-1.0, -1.0, 3.0, 2.0]);
        assert!(all(Outline::None).iter().all(|f| f.normal[2] == 0.0));
    }

    #[test]
    fn a_shell_around_a_colored_figure_shows_only_its_far_sides_and_no_floor() {
        let px = texture([0, 0], &["##", "##"]);
        assert!(faces(&px, [0, 0, 2, 2], 1, Outline::None, false, false).is_empty());
        for o in [Outline::Thin, Outline::Full] {
            let all = faces(&px, [0, 0, 2, 2], 1, o, false, false);
            let line = faces(&px, [0, 0, 2, 2], 1, o, true, false);
            assert_eq!(bounds(&all), bounds(&line));
            let feet = |f: &&Face| f.normal[0] != 0.0 && f.corners.iter().all(|c| c[2] == 0.0);
            assert_eq!(all.iter().filter(feet).count(), 2, "one beside each foot");
            for f in &all {
                let [x, y, z] = f.corners[0];
                match f.normal {
                    [0.0, 0.0, n] => assert_eq!(z, if n < 0.0 { 1.0 } else { 0.0 }),
                    [n, 0.0, 0.0] => assert_eq!(n > 0.0, x < 1.0, "it faces in"),
                    [_, n, _] => assert!(n < 0.0 && y < 0.0, "only the lid, facing down"),
                }
            }
        }
    }

    #[test]
    fn a_line_covers_every_cell_beside_the_picture_and_no_other() {
        let rows = ["..##..", "#.##.#", "######", "..##..", ".#..#.", ".#..#."];
        let px = texture([0, 0], &rows);
        let solid = |x: i32, y: i32| {
            let row = usize::try_from(y).ok().and_then(|y| rows.get(y));
            let at = usize::try_from(x).ok();
            row.zip(at)
                .is_some_and(|(r, x)| r.as_bytes().get(x) == Some(&b'#'))
        };
        for (o, step) in [(Outline::Thin, 0.5), (Outline::Full, 1.0)] {
            let all = faces(&px, [0, 0, 6, 6], 1, o, true, false);
            let m = (1.0 / step) as i32;
            for y in -2 * m..8 * m {
                for x in -2 * m..8 * m {
                    let own = |x: i32, y: i32| solid(x.div_euclid(m), y.div_euclid(m));
                    let beside = (-1..=1).any(|j| (-1..=1).any(|i| own(x + i, y + j)));
                    let p = [(x as f32 + 0.5) * step, (y as f32 + 0.5) * step];
                    if !own(x, y) {
                        assert_eq!(line_at(&all, p), beside && y < 6 * m, "{o:?} {p:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_line_around_a_detailed_sprite_is_as_wide_as_around_a_plain_one() {
        let plain = texture([0, 0], &["##", "##"]);
        for (d, row) in [(2u8, "####"), (4, "########")] {
            let fine = texture([0, 0], &vec![row; 2 * d as usize]);
            for o in [Outline::None, Outline::Thin, Outline::Full] {
                let size = 2 * d as u16;
                let (a, b) = (
                    faces(&plain, [0, 0, 2, 2], 1, o, true, false),
                    faces(&fine, [0, 0, size, size], d, o, true, false),
                );
                assert_eq!(bounds(&a).map(|v| v * d as f32), bounds(&b));
                assert_eq!(a.len(), b.len());
            }
        }
    }

    #[test]
    fn a_detailed_sprites_line_leaves_no_gap_beside_a_part_filled_cell() {
        let px = texture([0, 0], &["#...", "####", "####", "####"]);
        for o in [Outline::Thin, Outline::Full] {
            assert!(
                line_at(&faces(&px, [0, 0, 4, 4], 2, o, true, false), [1.5, 0.5]),
                "{o:?}"
            );
        }
    }
}
