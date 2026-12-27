//! Mod packs' changes to the game's own sprites: new frames, a stand, a style, and the colors the 3D view
//! leaves out.

use crate::art::{self, ATLAS_W, Art, Over, Stand};
use crate::data::SpriteFiles;
use crate::detail::Detail;
use crate::room::Room;
use crate::style::Style;

/// The biggest frame a change can draw, in texture pixels; `Detail::frame_most` says what each detail allows.
pub const MAX_FRAME: u32 = crate::detail::FRAME_MOST;

/// The detail of a change that doesn't say: the older grid, at what the game drew the sprite at on it.
pub fn untagged(name: &str) -> Detail {
    let texels = if name == "ZOMBIE_HEART" { 2 } else { 1 };
    Detail { texels, grid: 1 }
}

/// What the changes add to the texture: a line for each change left out, the rects drawn with their details, and
/// the changes by place.
pub(super) type Packed = (Vec<String>, Vec<[u16; 4]>, Vec<Detail>, Vec<Over>);

/// Draws each change's frames, and their copies for the 3D view, into the free rows from `cursor` on, numbered from
/// `first`. A later change to the same sprite replaces an earlier one.
pub(super) fn pack(
    sprites: &[SpriteFiles],
    atlas: &mut [u8],
    cursor: &mut Room,
    first: usize,
) -> Packed {
    let mut over = vec![Over::default(); art::RECTS.len()];
    let (mut notes, mut rects, mut details) = (Vec::new(), Vec::new(), Vec::new());
    for s in sprites {
        let mut drawn = Drawn {
            cursor: cursor.clone(),
            first: first + rects.len(),
            rects: Vec::new(),
            details: Vec::new(),
            pixels: Vec::new(),
        };
        match change(s, atlas, &mut drawn) {
            Ok(changes) => {
                for ([x, y, w, _], px) in drawn.rects.iter().zip(&drawn.pixels) {
                    for (row, line) in px.chunks_exact(*w as usize * 4).enumerate() {
                        let d = ((*y as usize + row) * ATLAS_W as usize + *x as usize) * 4;
                        atlas[d..d + line.len()].copy_from_slice(line);
                    }
                }
                *cursor = drawn.cursor;
                rects.extend(drawn.rects);
                details.extend(drawn.details);
                for (i, o) in changes {
                    over[i] = o;
                }
            }
            Err(e) => notes.push(format!("sprites/{}: {e}", s.name)),
        }
    }
    (notes, rects, details, over)
}

/// Pictures a change draws, not yet in the texture.
struct Drawn {
    cursor: Room,
    first: usize,
    rects: Vec<[u16; 4]>,
    details: Vec<Detail>,
    pixels: Vec<Vec<u8>>,
}

impl Drawn {
    fn add(&mut self, [w, h]: [u32; 2], pixels: Vec<u8>, detail: Detail) -> Result<Art, String> {
        let [x, y] = self
            .cursor
            .place([w as u16, h as u16])
            .ok_or("no room left in the sprite texture")?;
        let art = Art((self.first + self.rects.len()) as u16);
        self.rects.push([x, y, w as u16, h as u16]);
        self.details.push(detail);
        self.pixels.push(pixels);
        Ok(art)
    }
}

/// A packed sprite's pixels as drawn in the texture.
fn packed(atlas: &[u8], a: Art) -> ([u32; 2], Vec<u8>) {
    let [x, y, w, h] = art::RECTS[a.0 as usize].map(usize::from);
    let px = (y..y + h)
        .flat_map(|row| {
            let s = (row * ATLAS_W as usize + x) * 4;
            atlas[s..s + w * 4].iter().copied()
        })
        .collect();
    ([w as u32, h as u32], px)
}

/// The colors a packed sprite's copy for the 3D view leaves out: those of pixels opaque in it but clear in the copy.
fn cleared(atlas: &[u8], a: Art) -> Vec<[u8; 3]> {
    let Some(Some(copy)) = art::SOLIDS.get(a.0 as usize) else {
        return Vec::new();
    };
    let ((_, frame), (_, solid)) = (packed(atlas, a), packed(atlas, *copy));
    let mut colors: Vec<[u8; 3]> = Vec::new();
    for (p, q) in frame
        .as_chunks::<4>()
        .0
        .iter()
        .zip(solid.as_chunks::<4>().0.iter())
    {
        let c = [p[0], p[1], p[2]];
        if p[3] > 0 && q[3] == 0 && !colors.contains(&c) {
            colors.push(c);
        }
    }
    colors
}

fn parse_clear(text: &str) -> Result<Vec<[u8; 3]>, String> {
    text.lines()
        .map(|l| l.trim().trim_start_matches('#'))
        .filter(|l| !l.is_empty())
        .map(|l| {
            crate::paint::hex(l).ok_or_else(|| format!("clear.txt: {l} isn't a color like 5A6E3C"))
        })
        .collect()
}

/// Pixels as the game draws them, each opaque or clear.
fn hard(px: &[u8]) -> Vec<u8> {
    px.as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| {
            if p[3] >= 128 {
                [p[0], p[1], p[2], 255]
            } else {
                [0; 4]
            }
        })
        .collect()
}

/// A Top strip redrawn from detail `from` to `to`, so it has a column for each of a frame's.
fn fitted(([w, h], px): &([u32; 2], Vec<u8>), from: Detail, to: Detail) -> ([u32; 2], Vec<u8>) {
    let (from, to) = (u32::from(from.texels), u32::from(to.texels));
    let wide = w * to / from;
    let at = |x: u32, y: u32| ((y * w + (x * from + from.min(to) / 2) / to) * 4) as usize;
    let cells = (0..*h).flat_map(|y| (0..wide).map(move |x| (x, y)));
    let px = cells.flat_map(|(x, y)| px[at(x, y)..][..4].iter().copied());
    ([wide, *h], px.collect())
}

/// A picture `[w, h]` pixels in size drawn at the size `to`, each pixel from the one it falls on.
fn resized(px: &[u8], [w, h]: [u32; 2], to: [u32; 2]) -> Vec<u8> {
    let from = |v: u32, was: u32, now: u32| (2 * v + 1) * was / (2 * now);
    let cells = (0..to[1]).flat_map(|y| (0..to[0]).map(move |x| (x, y)));
    let at = |(x, y)| ((from(y, h, to[1]) * w + from(x, w, to[0])) * 4) as usize;
    cells
        .flat_map(|c| px[at(c)..][..4].iter().copied())
        .collect()
}

/// One change's pictures drawn into `drawn`, and the places it changes.
fn change(s: &SpriteFiles, atlas: &[u8], drawn: &mut Drawn) -> Result<Vec<(usize, Over)>, String> {
    let (_, arts) = art::ALL
        .iter()
        .find(|(n, _)| *n == s.name)
        .ok_or("the game has no sprite by that name")?;
    let stand = s
        .stand
        .as_deref()
        .map(|t| {
            super::props::parse_stand(t).ok_or(
                "stand.txt is prop N, fold N, slab N, slab N float N, figure, figure float N or ground",
            )
        })
        .transpose()?;
    let clear = s.clear.as_deref().map(parse_clear).transpose()?;
    let mut style = Style::default();
    for (key, text) in [("depth", &s.depth), ("outline", &s.outline)] {
        if let Some(t) = text {
            let read = style.read(key, t).unwrap_or(Ok(()));
            read.map_err(|e| format!("{key}.txt: {e}"))?;
        }
    }
    let own = s.detail.as_deref().map(Detail::parse).transpose();
    let own = own
        .map_err(|e| format!("detail.txt: {e}"))?
        .unwrap_or_else(|| untagged(&s.name));
    let most = own.frame_most();
    let n = s.frames.len();
    if n > 0 && !arts.len().is_multiple_of(n) {
        return Err(format!(
            "the game's has {} frames: give that many, or a number that goes into it",
            arts.len()
        ));
    }
    for (k, ([w, h], px)) in s.frames.iter().enumerate() {
        if !(1..=most).contains(w) || !(1..=most).contains(h) || px.len() != (w * h * 4) as usize {
            return Err(format!("{k}.png is 1 to {most} pixels a side"));
        }
    }
    // The frames its backs go with: its own, or the game's when it has none.
    let count = if n > 0 { n } else { arts.len() };
    if s.backs.len() > count {
        return Err(format!("back{}.png has no frame", s.backs.len() - 1));
    }
    let views = matches!(
        arts[0].stand(),
        Some(Stand::Carve { .. } | Stand::Turned { .. })
    );
    // Compared as the game draws them, since the change may be on another grid.
    let same_size = |size: [u32; 2], detail: Detail| {
        let theirs = packed(atlas, arts[0]).0;
        let k = u32::from(art::DETAIL[arts[0].0 as usize].texels);
        size.map(|v| v * k) == theirs.map(|v| v * u32::from(detail.texels))
    };
    if views && stand.is_none() && s.frames.iter().any(|(size, _)| !same_size(*size, own)) {
        return Err(
            "the game's carves or turns by views its own size: keep its size, or give a stand.txt"
                .into(),
        );
    }
    let mut changes: Vec<(usize, Over)> = Vec::new();
    for (k, &a) in arts.iter().enumerate() {
        if changes.iter().any(|(i, _)| *i == a.0 as usize) {
            continue;
        }
        let detail = if n > 0 {
            own
        } else {
            art::DETAIL[a.0 as usize]
        };
        let mut o = Over {
            stand,
            style,
            ..Over::default()
        };
        let (size, frame) = match s.frames.get(k % n.max(1)) {
            Some((size, px)) => {
                let px = hard(px);
                drawn.add(*size, px.clone(), detail)?;
                o.rect = drawn.rects.last().copied();
                o.detail = Some(detail);
                (*size, px)
            }
            None => packed(atlas, a),
        };
        let back = match s.backs.get(k % count) {
            Some(Some((at, px))) => {
                let times = |size: [u32; 2], d: Detail| size.map(|v| v * u32::from(d.texels));
                if px.len() != (at[0] * at[1] * 4) as usize
                    || times(*at, detail) != times(size, own)
                {
                    return Err(format!("back{}.png is the size of its frame", k % count));
                }
                Some(resized(px, *at, size))
            }
            // A new outline cuts the game's own back anew.
            _ if n == 0 && clear.is_some() => art::BACKS[a.0 as usize].map(|b| packed(atlas, b).1),
            _ => None,
        };
        let colors = clear.clone().unwrap_or_else(|| cleared(atlas, a));
        let upright: Vec<u8> = frame
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                if colors.contains(&[p[0], p[1], p[2]]) {
                    [0; 4]
                } else {
                    *p
                }
            })
            .collect();
        if let Some(back) = back {
            let seen = crate::back::seen(&upright, &back, size[0] as usize);
            o.back = Some(drawn.add(size, seen, detail)?);
        }
        if n > 0 || clear.is_some() {
            o.solid = Some(if colors.is_empty() {
                a
            } else {
                drawn.add(size, upright, detail)?
            });
        }
        if let Some(top) = &s.top {
            if top.1.len() != (top.0[0] * top.0[1] * 4) as usize {
                return Err("top.png doesn't read".into());
            }
            if top.0[0] * u32::from(detail.texels) != size[0] * u32::from(own.texels) {
                return Err("a top strip is as wide as its frame".into());
            }
            let (at, px) = fitted(top, own, detail);
            o.top = Some(drawn.add(at, hard(&px), detail)?);
        }
        changes.push((a.0 as usize, o));
    }
    Ok(changes)
}
