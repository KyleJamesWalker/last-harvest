//! A patch of one ground code on a small map, for an editor to show while the code changes. It is built from the text
//! alone and never touches the ground in use.

use super::ground::{self, Ground};
use super::{Cell, Map, TILE, farms};

const SIZE: [usize; 2] = [40, 30];
/// The patch, `#`, whose shape has every inner and outer corner, a run a cell wide each way and a cell alone, small enough
/// to show whole. Each `o` is one of the codes the edge joins, or more of what lies around it.
const SHAPE: [&str; 7] = [
    "..oo..#..",
    "..##....#",
    "######..#",
    "######..#",
    "######...",
    "..##..###",
    "..oo.....",
];
/// How far above the patch's middle the previews look, in tiles, clear of the words over the map.
const ABOVE: f32 = 0.1;

/// What to lay around a patch of `g`: open ground its edge doesn't join, plain if there is any; a code nobody has, which
/// draws as the first kind, if there is none.
fn around(kinds: &[Ground], g: &Ground) -> u8 {
    let other = |k: &&Ground| k.code != g.code && !g.joined.contains(&k.code);
    let open = |k: &&Ground| other(k) && k.cell == Cell::Open && !k.blocks;
    let plain = |k: &&Ground| open(k) && k.crop.is_none() && k.edge.is_none();
    let all = || kinds.iter();
    all()
        .find(plain)
        .or_else(|| all().find(open))
        .or_else(|| all().find(other))
        .map_or(0, |k| k.code)
}

impl Map {
    /// A patch of `code` as `text`, a `ground.txt` or a farm's, has it over the ground in use.
    pub fn patch(text: &str, code: u8) -> Result<Map, String> {
        let kinds = farms::lay_over(ground::ground(), ground::parse(text)?);
        let g = kinds
            .iter()
            .find(|k| k.code == code)
            .ok_or_else(|| format!("no [{}]", code as char))?;
        let around = around(&kinds, g);
        let known = |c: &&u8| **c != code && kinds.iter().any(|k| k.code == **c);
        let mut joined = g.joined.iter().filter(known);
        let [w, h] = SIZE;
        let mut codes = vec![around; w * h];
        let (x0, y0) = ((w - SHAPE[0].len()) / 2, (h - SHAPE.len()) / 2);
        // The near end first, which the 2.5D view opens on.
        for (y, row) in SHAPE.iter().enumerate().rev() {
            for (x, cell) in row.bytes().enumerate() {
                codes[(y0 + y) * w + x0 + x] = match cell {
                    b'#' => code,
                    b'o' => joined.next().copied().unwrap_or(around),
                    _ => around,
                };
            }
        }
        let mut map = Map::blank(w, h);
        map.lay_ground(&codes, &kinds);
        map.border();
        map.spawn = [
            (x0 as f32 + SHAPE[0].len() as f32 / 2.0) * TILE,
            (y0 as f32 + SHAPE.len() as f32 / 2.0 - ABOVE) * TILE,
        ];
        map.home = map.spawn;
        Ok(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art;

    fn edges(map: &Map) -> Vec<usize> {
        let mut seen: Vec<usize> = map
            .edges
            .iter()
            .flatten()
            .map(|a| art::PATH.iter().position(|p| p == a).unwrap())
            .collect();
        seen.sort();
        seen.dedup();
        seen
    }

    #[test]
    fn a_patch_shows_an_edges_frames_and_every_corner_and_leaves_the_ground_alone() {
        let before: Vec<u8> = ground::ground().iter().map(|g| g.code).collect();
        let sea = "[~]\nart GRASS\nfps 4\nblocks yes\nedge PATH\ncorner PATH\n";
        let map = Map::patch(sea, b'~').unwrap();
        assert_eq!(
            edges(&map),
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]
        );
        for k in 0..4 {
            let has = |c: &[Option<art::Art>; 4]| c[k] == Some(art::PATH[k]);
            assert_eq!(map.corners.iter().filter(|c| has(c)).count(), 1, "{k}");
        }
        let playing = map.playing.iter().flatten();
        assert!(playing.clone().count() > 25 && playing.clone().all(|p| p.1 == 4.0));
        let now: Vec<u8> = ground::ground().iter().map(|g| g.code).collect();
        assert_eq!(before, now);
    }

    #[test]
    fn a_patch_lies_against_the_codes_its_edge_joins_and_on_ground_that_is_not_itself() {
        // The patch's south end, whose first cell is its corner.
        let end = |text: &str| {
            let map = Map::patch(text, b'~').unwrap();
            let at = |x: usize, y: usize| map.i(x + 15, y + 11);
            let grass = art::GRASS.contains(&map.ground[at(2, 6)]);
            (map.edges[at(2, 5)], map.edges[at(3, 5)], grass)
        };
        let path = |mask: usize| Some(art::PATH[mask]);
        assert_eq!(end("[~]\nedge PATH\n"), (path(3), path(9), false));
        assert_eq!(end("[~]\nedge PATH ?g\n"), (path(7), path(9), true));
        assert_eq!(end("[~]\nedge PATH gs\n"), (path(7), path(13), true));
        let map = Map::patch("[.]\nart DIRT\nedge PATH\n", b'.').unwrap();
        assert!(
            edges(&map).len() > 10,
            "other ground lies around the first code"
        );
        let every: String = ground::ground().iter().map(|g| g.code as char).collect();
        assert!(Map::patch(&format!("[~]\nedge PATH {every}\n"), b'~').is_ok());
        assert!(Map::patch("[~]\nfps x\n", b'~').is_err());
        assert!(Map::patch("[~]\n", b'?').is_err());
    }
}
