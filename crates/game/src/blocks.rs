//! Which part of each tile a picture blocks where it stands, as the build and the game both work it out.

pub const TILE: f32 = 16.0;
/// How many steps of a cell's box make a pixel: a sprite's finest grid.
pub const HALVES: u8 = 2;

/// A picture's outline in pixels of its own grid.
pub struct Outline<'a> {
    pub solid: &'a dyn Fn(usize, usize) -> bool,
    pub size: [usize; 2],
    /// Pixels of the grid to a game pixel.
    pub grid: u8,
}

impl Outline<'_> {
    /// Where its solid pixels are, as x0, y0, x1, y1 from its top-left in game pixels; the whole picture when none are.
    pub fn bounds(&self) -> [f32; 4] {
        let [w, h] = self.size;
        let cols: Vec<usize> = (0..w)
            .filter(|&x| (0..h).any(|y| (self.solid)(x, y)))
            .collect();
        let rows: Vec<usize> = (0..h)
            .filter(|&y| (0..w).any(|x| (self.solid)(x, y)))
            .collect();
        let found = match (cols.first(), rows.first(), cols.last(), rows.last()) {
            (Some(&x0), Some(&y0), Some(&x1), Some(&y1)) => [x0, y0, x1 + 1, y1 + 1],
            _ => [0, 0, w, h],
        };
        found.map(|v| v as f32 / f32::from(self.grid))
    }

    /// The box its solid pixels fill in the cell whose corner is at (`cx`, `cy`) game pixels from its top-left.
    pub fn fill(&self, [cx, cy]: [f32; 2]) -> Option<[u8; 4]> {
        let grid = f32::from(self.grid);
        let span = |c: f32, n: usize| {
            let at = |v: f32| ((v * grid).max(0.0) as usize).min(n);
            at(c)..at(c + TILE)
        };
        let mut b: Option<[f32; 4]> = None;
        for j in span(cy, self.size[1]) {
            for i in span(cx, self.size[0]).filter(|&i| (self.solid)(i, j)) {
                let (lx, ly) = (i as f32 - cx * grid, j as f32 - cy * grid);
                b = Some(b.map_or([lx, ly, lx + 1.0, ly + 1.0], |b| {
                    [
                        b[0].min(lx),
                        b[1].min(ly),
                        b[2].max(lx + 1.0),
                        b[3].max(ly + 1.0),
                    ]
                }));
            }
        }
        b.map(|b| b.map(|v| v as u8 * (HALVES / self.grid)))
    }
}

/// The part of rect `area` inside cell (x, y), as a box from its corner, on a sprite's `grid`.
pub fn clip(area: [f32; 4], x: usize, y: usize, grid: u8) -> [u8; 4] {
    let (cx, cy) = (x as f32 * TILE, y as f32 * TILE);
    let at = |v: f32, c: f32| ((v - c).clamp(0.0, TILE) * f32::from(grid)) as u8 * (HALVES / grid);
    [
        at(area[0], cx),
        at(area[1], cy),
        at(area[2], cx),
        at(area[3], cy),
    ]
}

pub fn tiles(px: f32) -> usize {
    (px / TILE).ceil() as usize
}
