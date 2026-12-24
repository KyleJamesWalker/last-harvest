//! Mod packs' changes to the game's own sprites: new frames, a stand, a style, and the colors the 3D view
//! leaves out.

use crate::art::{self, ATLAS_W, Art, Over, Stand};
use crate::data::SpriteFiles;
use crate::style::Style;

/// The biggest frame a change can draw, in texture pixels.
pub const MAX_FRAME: u32 = 256;

/// What the changes add to the texture: a line for each change left out, the rects drawn with their details, and
/// the changes by place.
pub(super) type Packed = (Vec<String>, Vec<[u16; 4]>, Vec<u8>, Vec<Over>);

/// Draws each change's frames, and their copies for the 3D view, into the free rows from `cursor` on, numbered from
/// `first`. A later change to the same sprite replaces an earlier one.
pub(super) fn pack(
    sprites: &[SpriteFiles],
    atlas: &mut [u8],
    cursor: &mut [u16; 3],
    first: usize,
) -> Packed {
    let mut over = vec![Over::default(); art::RECTS.len()];
    let (mut notes, mut rects, mut details) = (Vec::new(), Vec::new(), Vec::new());
    for s in sprites {
        let mut drawn = Drawn {
            cursor: *cursor,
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
    cursor: [u16; 3],
    first: usize,
    rects: Vec<[u16; 4]>,
    details: Vec<u8>,
    pixels: Vec<Vec<u8>>,
}

impl Drawn {
    fn add(&mut self, [w, h]: [u32; 2], pixels: Vec<u8>, detail: u8) -> Result<Art, String> {
        let [x, y] = super::enemies::place(&mut self.cursor, [w as u16, h as u16])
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
    for (key, text) in [("sides", &s.sides), ("outline", &s.outline)] {
        if let Some(t) = text {
            let read = style.read(key, t).unwrap_or(Ok(()));
            read.map_err(|e| format!("{key}.txt: {e}"))?;
        }
    }
    let n = s.frames.len();
    if n > 0 && !arts.len().is_multiple_of(n) {
        return Err(format!(
            "the game's has {} frames: give that many, or a number that goes into it",
            arts.len()
        ));
    }
    for (k, ([w, h], px)) in s.frames.iter().enumerate() {
        if !(1..=MAX_FRAME).contains(w)
            || !(1..=MAX_FRAME).contains(h)
            || px.len() != (w * h * 4) as usize
        {
            return Err(format!("{k}.png is 1 to {MAX_FRAME} pixels a side"));
        }
    }
    let views = matches!(
        arts[0].stand(),
        Some(Stand::Carve { .. } | Stand::Turned { .. })
    );
    if views
        && stand.is_none()
        && s.frames
            .iter()
            .any(|(size, _)| *size != packed(atlas, arts[0]).0)
    {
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
        let detail = a.detail();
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
                (*size, px)
            }
            None => packed(atlas, a),
        };
        if n > 0 || clear.is_some() {
            let colors = clear.clone().unwrap_or_else(|| cleared(atlas, a));
            o.solid = Some(if colors.is_empty() {
                a
            } else {
                let copy = frame
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|p| {
                        if colors.contains(&[p[0], p[1], p[2]]) {
                            [0; 4]
                        } else {
                            [p[0], p[1], p[2], p[3]]
                        }
                    })
                    .collect();
                drawn.add(size, copy, detail)?
            });
        }
        if let Some((at, px)) = &s.top {
            if at[0] != size[0] || px.len() != (at[0] * at[1] * 4) as usize {
                return Err("a top strip is as wide as its frame".into());
            }
            o.top = Some(drawn.add(*at, hard(px), detail)?);
        }
        let own = |i: usize| s.side_art.get(i).and_then(Option::as_ref);
        if let Some((at, px)) = own(if n > 0 { k % n } else { k }).or(own(0)) {
            if *at != size || px.len() != (at[0] * at[1] * 4) as usize {
                return Err("a sides picture is as big as its frame".into());
            }
            o.sides = Some(drawn.add(size, hard(px), detail)?);
        }
        changes.push((a.0 as usize, o));
    }
    Ok(changes)
}
