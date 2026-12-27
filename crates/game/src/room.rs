//! Room for more sprites in the texture: the packed ones' lower edge, and pictures set down in its lowest gaps.

use crate::art::{ATLAS_H, ATLAS_W};

const PAD: u16 = 1;

/// The first free row under each run of columns, left to right: where it starts and the row.
#[derive(Clone)]
pub(crate) struct Room {
    edge: Vec<[u16; 2]>,
}

impl Room {
    /// The room below `rects`, each x, y, w, h.
    pub fn below(rects: &[[u16; 4]]) -> Self {
        let mut free = [PAD; ATLAS_W as usize];
        for &[x, y, w, h] in rects {
            let end = (x + w + PAD).min(ATLAS_W as u16);
            for f in &mut free[usize::from(x)..usize::from(end)] {
                *f = (*f).max(y + h + PAD);
            }
        }
        let mut edge: Vec<[u16; 2]> = Vec::new();
        for (x, &row) in free.iter().enumerate().skip(usize::from(PAD)) {
            if edge.last().is_none_or(|e| e[1] != row) {
                edge.push([x as u16, row]);
            }
        }
        Self { edge }
    }

    /// Takes a place for a `w` by `h` picture, the one that leaves its foot highest; None when it doesn't fit.
    pub fn place(&mut self, [w, h]: [u16; 2]) -> Option<[u16; 2]> {
        let (wide, tall) = (w.checked_add(PAD)?, h.checked_add(PAD)?);
        let [x, y] = self
            .edge
            .iter()
            .map(|e| e[0])
            .filter(|&x| u32::from(x) + u32::from(wide) <= ATLAS_W)
            .map(|x| [x, self.row(x, x + wide)])
            .min_by_key(|&[x, y]| (y, x))?;
        if u32::from(y) + u32::from(h) > ATLAS_H {
            return None;
        }
        let end = x + wide;
        let after = self.edge.iter().rev().find(|e| e[0] <= end)?[1];
        self.edge.retain(|e| !(x..=end).contains(&e[0]));
        self.edge.push([x, y + tall]);
        if u32::from(end) < ATLAS_W {
            self.edge.push([end, after]);
        }
        self.edge.sort_unstable();
        Some([x, y])
    }

    /// The first row free all the way from column `x` to `end`.
    fn row(&self, x: u16, end: u16) -> u16 {
        let from = self.edge.iter().rposition(|e| e[0] <= x).unwrap_or(0);
        self.edge[from..]
            .iter()
            .take_while(|e| e[0] < end)
            .map(|e| e[1])
            .max()
            .unwrap_or(PAD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    fn apart(a: [u16; 4], b: [u16; 4]) -> bool {
        a[0] + a[2] < b[0] || b[0] + b[2] < a[0] || a[1] + a[3] < b[1] || b[1] + b[3] < a[1]
    }

    #[test]
    fn pictures_never_touch_and_fill_most_of_the_room() {
        for seed in 0..20 {
            let mut rng = Rng::new(seed);
            let mut rects = vec![[1, 1, 500, 300], [502, 1, 200, 90]];
            let mut room = Room::below(&rects);
            let mut area = 0;
            loop {
                let [w, h] = [1 + rng.below(250) as u16, 1 + rng.below(180) as u16];
                let Some([x, y]) = room.place([w, h]) else {
                    break;
                };
                let new = [x, y, w, h];
                assert!(u32::from(x + w) < ATLAS_W && u32::from(y + h) <= ATLAS_H);
                assert!(rects.iter().all(|&r| apart(new, r)), "{new:?} is clear");
                area += u32::from(w) * u32::from(h);
                rects.push(new);
            }
            assert!(area > ATLAS_W * ATLAS_H * 3 / 4, "seed {seed}: {area}");
        }
    }

    #[test]
    fn a_picture_wider_or_taller_than_the_room_finds_none() {
        let mut room = Room::below(&[]);
        assert_eq!(room.place([ATLAS_W as u16, 1]), None);
        assert_eq!(room.place([1, ATLAS_H as u16 + 1]), None);
        assert_eq!(room.place([10, 10]), Some([1, 1]));
        assert_eq!(room.place([10, 20]), Some([12, 1]));
    }
}
