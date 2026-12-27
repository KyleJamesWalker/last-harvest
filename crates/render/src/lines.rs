//! Pictures with their dark line drawn in, worked out once each and kept in the right half of each of the art texture's sheets, so an
//! outlined figure draws like any other.

use std::collections::HashMap;

use last_harvest_game::art::{ATLAS_H, ATLAS_W, SHEET};
use last_harvest_game::scene3d::LINE_COLOR;

/// A picture's part of the art texture, and its line's width in thousandths of a texture pixel.
type Key = ([u16; 4], u32);

/// A picture to load into the right half of a sheet, whose rows follow those of the sheet before.
pub struct Baked {
    pub at: [usize; 2],
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

#[derive(Default)]
pub struct Lines {
    /// Where each picture is, line included; None when it was too big.
    kept: HashMap<Key, Option<[usize; 4]>>,
    /// Where the next picture goes, and how tall the row it goes in is.
    next: [usize; 2],
    row: usize,
    /// Those the texture doesn't hold yet.
    pub new: Vec<Baked>,
}

impl Lines {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The part of the right half that shows the picture at `rect` in `pixels` with a line `width` texture pixels
    /// wide on its left, right and top; None once there is no room.
    pub fn place(&mut self, pixels: &[u8], rect: [u16; 4], width: f32) -> Option<[usize; 4]> {
        let key = (rect, (width * 1000.0) as u32);
        if let Some(&at) = self.kept.get(&key) {
            return at;
        }
        let (size, rgba) = bake(pixels, rect, width);
        let at = self.room(size, pixels.len() / SHEET);
        self.kept.insert(key, at);
        if let Some([x, y, ..]) = at {
            self.new.push(Baked {
                at: [x, y],
                size,
                rgba,
            });
        }
        at
    }

    /// Room for a picture of `size` on one of `sheets`, a clear pixel from every other.
    fn room(&mut self, [w, h]: [usize; 2], sheets: usize) -> Option<[usize; 4]> {
        let (most_x, most_y) = (ATLAS_W as usize, ATLAS_H as usize);
        if w + 2 > most_x || h + 2 > most_y {
            return None;
        }
        let ([mut x, mut y], mut row) = (self.next, self.row);
        if x + w + 2 > most_x {
            (x, y, row) = (0, y + row, 0);
        }
        if y % most_y + h + 2 > most_y {
            (x, y, row) = (0, (y / most_y + 1) * most_y, 0);
        }
        if y >= sheets * most_y {
            return None;
        }
        self.next = [x + w + 1, y];
        self.row = row.max(h + 1);
        Some([x + 1, y + 1, w, h])
    }
}

/// The picture at `rect` with its line drawn in, at twice the size when the line is half a pixel.
fn bake(pixels: &[u8], rect: [u16; 4], width: f32) -> ([usize; 2], Vec<u8>) {
    let [rx, ry, w, h] = rect.map(usize::from);
    let m = if width.fract() == 0.0 { 1 } else { 2 };
    let line = (width * m as f32).ceil() as usize;
    let size = [w * m + 2 * line, h * m + line];
    let own = |x: usize, y: usize| {
        let (x, y) = (x.checked_sub(line)? / m, y.checked_sub(line)? / m);
        let i = ((ry + y) * ATLAS_W as usize + rx + x) * 4;
        (x < w && y < h && pixels[i + 3] >= 128).then(|| &pixels[i..i + 4])
    };
    let mut rgba = vec![0; size[0] * size[1] * 4];
    let [r, g, b] = LINE_COLOR.map(|v| (v * 255.0).round() as u8);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let Some(color) = own(x, y) else { continue };
            for ny in y - line..=(y + line).min(size[1] - 1) {
                for nx in x - line..=x + line {
                    if own(nx, ny).is_none() {
                        let i = (ny * size[0] + nx) * 4;
                        rgba[i..i + 4].copy_from_slice(&[r, g, b, 255]);
                    }
                }
            }
            let i = (y * size[0] + x) * 4;
            rgba[i..i + 4].copy_from_slice(color);
        }
    }
    (size, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A texture with `rows` at `at`, `#` solid.
    fn texture(at: [usize; 2], rows: &[&str]) -> Vec<u8> {
        let mut px = vec![0; (ATLAS_W * ATLAS_H * 4) as usize];
        for (y, r) in rows.iter().enumerate() {
            for (x, _) in r.bytes().enumerate().filter(|&(_, c)| c == b'#') {
                let i = ((at[1] + y) * ATLAS_W as usize + at[0] + x) * 4;
                px[i..i + 4].copy_from_slice(&[90, 80, 70, 255]);
            }
        }
        px
    }

    /// A baked picture as rows: `#` its own, `o` the line.
    fn rows(px: &[u8], rect: [u16; 4], width: f32) -> Vec<String> {
        let (size, rgba) = bake(px, rect, width);
        let of = |p: &[u8; 4]| match p {
            [90, 80, 70, 255] => '#',
            [13, 10, 16, 255] => 'o',
            [0, 0, 0, 0] => '.',
            p => panic!("{p:?}"),
        };
        rgba.as_chunks::<4>()
            .0
            .chunks(size[0])
            .map(|r| r.iter().map(of).collect())
            .collect()
    }

    #[test]
    fn a_line_goes_around_a_picture_corners_too_and_stops_at_its_feet() {
        // The neighbor right beside it in the texture is not part of it.
        let px = texture([8, 8], &["#..##", "###.#"]);
        let rect = [8, 8, 3, 2];
        assert_eq!(rows(&px, rect, 1.0), ["ooo..", "o#ooo", "o###o"]);
        assert_eq!(
            rows(&px, rect, 0.5),
            ["oooo....", "o##o....", "o##ooooo", "o######o", "o######o"]
        );
        assert_eq!(
            rows(&px, rect, 2.0),
            ["ooooo..", "ooooooo", "oo#oooo", "oo###oo"]
        );
    }

    #[test]
    fn a_picture_is_worked_out_once_for_each_width_and_none_overlap() {
        let px = texture([0, 0], &["##"]);
        let mut lines = Lines::default();
        let mut at = Vec::new();
        for w in 20..60 {
            for width in [0.5, 1.0] {
                let rect = [0, 0, w, 80 - w];
                let first = lines.place(&px, rect, width).unwrap();
                assert_eq!(lines.place(&px, rect, width), Some(first));
                at.push(first);
            }
        }
        assert_eq!(lines.new.len(), at.len());
        for (i, &[x, y, w, h]) in at.iter().enumerate() {
            assert!(x + w < ATLAS_W as usize && y + h < ATLAS_H as usize);
            for &[ox, oy, ow, oh] in &at[..i] {
                assert!(x > ox + ow || ox > x + w || y > oy + oh || oy > y + h);
            }
        }
    }

    #[test]
    fn a_full_texture_has_no_room_until_it_is_cleared() {
        let px = texture([0, 0], &["##"]);
        let mut lines = Lines::default();
        let rect = |i: u16| [0, 0, 400, 300 + i];
        let fit = (0..40).take_while(|&i| lines.place(&px, rect(i), 1.0).is_some());
        let fit = fit.count() as u16;
        assert_eq!(u32::from(fit), ATLAS_W / 403 * (ATLAS_H / 310));
        assert!(lines.place(&px, rect(fit), 1.0).is_none());
        lines.clear();
        assert!(lines.place(&px, rect(fit), 1.0).is_some());
    }

    #[test]
    fn a_second_sheet_holds_as_many_again_and_none_cross_onto_it() {
        let mut px = texture([0, 0], &["##"]);
        px.resize(2 * SHEET, 0);
        let mut lines = Lines::default();
        let at: Vec<_> = (0..80)
            .map_while(|i| lines.place(&px, [0, 0, 400, 300 + i], 1.0))
            .collect();
        let tall = ATLAS_H as usize;
        let [first, second] = [0, 1].map(|s| at.iter().filter(|p| p[1] / tall == s).count());
        assert!(first > 0 && second > 0 && first + second == at.len());
        assert!(at.iter().all(|&[_, y, _, h]| y / tall == (y + h) / tall));
    }
}
