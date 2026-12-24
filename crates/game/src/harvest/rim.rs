//! A figure's dark sides in the 3D view.

use super::view3d::Face;
use crate::art::ATLAS_W;

/// Dark sides for the sprite at `rect`, `d` texture pixels to a game pixel, each game pixel solid where any of its
/// texture pixels is.
pub(super) fn sides(pixels: &[u8], rect: [u16; 4], d: u8) -> Vec<Face> {
    let [rx, ry, w, h] = rect.map(usize::from);
    let d = d.max(1) as usize;
    let (cw, ch) = (w.div_ceil(d), h.div_ceil(d));
    let opaque = |x: usize, y: usize| pixels[((ry + y) * ATLAS_W as usize + rx + x) * 4 + 3] > 0;
    // The texture pixels cell `i` covers, along a side `most` long.
    let covers = |i: usize, most: usize| i * d..((i + 1) * d).min(most);
    let own: Vec<bool> = (0..cw * ch)
        .map(|i| covers(i / cw, h).any(|y| covers(i % cw, w).any(|x| opaque(x, y))))
        .collect();
    let solid = |x: isize, y: isize| {
        (0..cw as isize).contains(&x)
            && (0..ch as isize).contains(&y)
            && own[y as usize * cw + x as usize]
    };
    let at = |x: usize, y: usize| [(x * d) as f32, (y * d) as f32];
    let dark = |corners, normal| Face {
        corners,
        uv: [0.0; 4],
        normal,
        dark: true,
        line: 0.0,
    };
    let mut out = Vec::new();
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
    for x in 0..cw {
        for (side, edge, n) in [(-1, x, -1.0), (1, x + 1, 1.0)] {
            let bare =
                |y: usize| solid(x as isize, y as isize) && !solid(x as isize + side, y as isize);
            for (from, to) in runs(ch, &bare) {
                let ([xf, y0], [_, y1]) = (at(edge, from), at(edge, to));
                out.push(dark(
                    [[xf, y0, 0.0], [xf, y0, 1.0], [xf, y1, 1.0], [xf, y1, 0.0]],
                    [n, 0.0, 0.0],
                ));
            }
        }
    }
    for y in 0..ch {
        for (side, edge, n) in [(-1, y, 1.0), (1, y + 1, -1.0)] {
            let bare =
                |x: usize| solid(x as isize, y as isize) && !solid(x as isize, y as isize + side);
            for (from, to) in runs(cw, &bare) {
                let ([x0, yf], [x1, _]) = (at(from, edge), at(to, edge));
                out.push(dark(
                    [[x0, yf, 1.0], [x1, yf, 1.0], [x1, yf, 0.0], [x0, yf, 0.0]],
                    [0.0, n, 0.0],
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
    fn dark_sides_keep_to_the_sprites_box_and_cost_a_detailed_one_no_more() {
        // The neighbor right beside it in the texture is not part of it.
        let px = texture([8, 8], &["##.###", "##.###"]);
        let plain = sides(&px, [8, 8, 2, 2], 1);
        assert_eq!(bounds(&plain), [0.0, 0.0, 2.0, 2.0]);
        assert!(plain.iter().all(|f| f.normal[2] == 0.0));
        for (d, row) in [(2u8, "####"), (4, "########")] {
            let fine = texture([0, 0], &vec![row; 2 * d as usize]);
            let fine = sides(&fine, [0, 0, 2 * d as u16, 2 * d as u16], d);
            assert_eq!(bounds(&plain).map(|v| v * d as f32), bounds(&fine));
            assert_eq!(plain.len(), fine.len());
        }
    }
}
