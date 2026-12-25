//! How finely a sprite is drawn. A sprite's own grid is 2 of its pixels to a game pixel, or 1 for art drawn for the
//! older grid, and extra detail draws every pixel of that grid as a block of 2 or 4.

/// A sprite folder's file that says its detail, as `Detail::parse` reads it.
pub const FILE: &str = "detail.txt";

/// The most pixels a side any picture of a sprite can have, at any detail.
pub const FRAME_MOST: u32 = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Detail {
    /// Texture pixels to a game pixel across and down.
    pub texels: u8,
    /// Pixels of the sprite's own grid to a game pixel: what carvings, blocked tiles and outlines go by.
    pub grid: u8,
}

impl Default for Detail {
    fn default() -> Self {
        Self::PLAIN
    }
}

impl Detail {
    /// As sprites are drawn unless they say otherwise.
    pub const PLAIN: Self = Self { texels: 2, grid: 2 };
    /// Drawn for the older grid, a pixel to a game pixel: half as fine as `PLAIN`.
    pub const HALF: Self = Self { texels: 1, grid: 1 };
    /// The details a sprite can be given, coarsest first.
    pub const ALL: [Self; 4] = [
        Self::HALF,
        Self::PLAIN,
        Self { texels: 4, grid: 2 },
        Self { texels: 8, grid: 2 },
    ];

    /// The older grid's own details of 2 and 4, which older cards and props have.
    const OLDER: [Self; 2] = [Self { texels: 2, grid: 1 }, Self { texels: 4, grid: 1 }];

    /// Reads `0.5`, `1`, `2` or `4`, as `detail.txt` says it, or another detail as `name` writes it.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        Self::ALL
            .into_iter()
            .chain(Self::OLDER)
            .find(|d| d.name() == text)
            .ok_or_else(|| format!("a detail is 0.5, 1, 2 or 4, not {text:?}"))
    }

    /// `texels` to a game pixel on a grid of `grid`, where the game draws that.
    pub fn of(texels: u8, grid: u8) -> Option<Self> {
        let d = Self { texels, grid };
        Self::ALL
            .iter()
            .chain(&Self::OLDER)
            .any(|k| *k == d)
            .then_some(d)
    }

    /// How it reads next to `PLAIN`: 0.5, 1, 2 or 4, and `1 old` or `2 old` for as fine on the older grid.
    pub fn name(self) -> &'static str {
        match (self.texels, self.grid) {
            (1, _) => "0.5",
            (2, 1) => "1 old",
            (4, 1) => "2 old",
            (2, _) => "1",
            (4, _) => "2",
            _ => "4",
        }
    }

    /// How many texture pixels a side make one of its grid's.
    pub fn block(self) -> u8 {
        self.texels / self.grid
    }

    /// The most pixels a side a picture of the game's sprites or of a prop can have.
    pub fn frame_most(self) -> u32 {
        FRAME_MOST / 2 * u32::from(self.grid)
    }

    /// Whether it is on the older grid.
    pub fn is_old(self) -> bool {
        self.grid == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_detail_reads_back_as_it_is_written() {
        for d in Detail::ALL.into_iter().chain(Detail::OLDER) {
            assert_eq!(Detail::parse(&format!("{}\n", d.name())), Ok(d));
            assert_eq!(Detail::of(d.texels, d.grid), Some(d));
        }
        assert_eq!(Detail::ALL.map(Detail::block), [1, 1, 2, 4]);
        for bad in ["", "3", "8", "1x", "0"] {
            assert!(Detail::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn older_art_keeps_the_details_it_had() {
        for texels in [1, 2, 4] {
            let d = Detail::of(texels, 1).unwrap();
            assert_eq!((d.block(), d.is_old()), (texels, true));
        }
        for (texels, grid) in [(3, 1), (8, 1), (1, 2), (3, 2), (2, 4), (0, 1)] {
            assert_eq!(Detail::of(texels, grid), None);
        }
    }
}
