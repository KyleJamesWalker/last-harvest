//! A figure's dark sides in the 3D view.

use super::view3d::{Face, side_run};
use crate::art::ATLAS_W;

/// Dark sides along the outline of the sprite at `rect`, `d` texture pixels to a game pixel.
pub(super) fn sides(pixels: &[u8], rect: [u16; 4], d: u8) -> Vec<Face> {
    let [rx, ry, w, h] = rect.map(i32::from);
    let solid = |x: i32, y: i32| {
        (0..w).contains(&x)
            && (0..h).contains(&y)
            && pixels[(((ry + y) * ATLAS_W as i32 + rx + x) * 4 + 3) as usize] > 0
    };
    let dark = |corners, normal| Face {
        corners,
        uv: [0.0; 4],
        normal,
        dark: true,
        line: 0.0,
    };
    let mut out = Vec::new();
    // Runs of bare edge become one face each.
    let runs = |n: i32, own: &dyn Fn(i32) -> bool, beside: &dyn Fn(i32) -> bool| {
        let mut runs = Vec::new();
        let mut i = 0;
        while i < n {
            let run = if own(i) && !beside(i) {
                side_run(i, n, |k| match own(k) && !beside(k) {
                    true => Some(true),
                    false => (d > 1 && own(k)).then_some(false),
                })
            } else {
                0
            };
            if run > 0 {
                runs.push((i as f32, (i + run) as f32));
            }
            i += run.max(1);
        }
        runs
    };
    for x in 0..w {
        for (side, edge, n) in [(-1, x, -1.0), (1, x + 1, 1.0)] {
            let xf = edge as f32;
            for (y0, y1) in runs(h, &|y| solid(x, y), &|y| solid(x + side, y)) {
                out.push(dark(
                    [[xf, y0, 0.0], [xf, y0, 1.0], [xf, y1, 1.0], [xf, y1, 0.0]],
                    [n, 0.0, 0.0],
                ));
            }
        }
    }
    for y in 0..h {
        for (side, edge, n) in [(-1, y, 1.0), (1, y + 1, -1.0)] {
            let yf = edge as f32;
            for (x0, x1) in runs(w, &|x| solid(x, y), &|x| solid(x, y + side)) {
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
