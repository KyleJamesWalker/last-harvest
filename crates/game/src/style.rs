//! How a figure's sides and outline draw in the 3D view, as a game sprite's `sides.txt` and `outline.txt` and a card's
//! or prop's `sides` and `outline` lines write it.

/// What colors a figure's sides and tops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sides {
    /// The sprite's own edge pixels.
    #[default]
    Edge,
    /// Near black.
    Black,
    /// A picture the size of each frame, `0_sides.png` beside `0.png`; a clear pixel takes the edge's color.
    Painted,
}

/// A near-black line around a figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Outline {
    #[default]
    None,
    /// Half a game pixel wide.
    Thin,
    /// One game pixel wide.
    Full,
}

fn read<T: Copy>(what: &str, text: &str, all: [(&str, T); 3]) -> Result<T, String> {
    let text = text.trim();
    let [a, b, c] = all.map(|(name, _)| name);
    all.iter()
        .find(|(name, _)| *name == text)
        .map(|&(_, v)| v)
        .ok_or_else(|| format!("{what} is {a}, {b} or {c}, not {text:?}"))
}

impl Sides {
    pub const ALL: [Self; 3] = [Self::Edge, Self::Black, Self::Painted];

    pub fn name(self) -> &'static str {
        ["edge", "black", "painted"][self as usize]
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        read("sides", text, Self::ALL.map(|v| (v.name(), v)))
    }
}

impl Outline {
    pub const ALL: [Self; 3] = [Self::None, Self::Thin, Self::Full];

    pub fn name(self) -> &'static str {
        ["none", "thin", "full"][self as usize]
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        read("outline", text, Self::ALL.map(|v| (v.name(), v)))
    }
}

/// A sprite's or card's style: what it leaves out comes from elsewhere, and in the end from the defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub sides: Option<Sides>,
    pub outline: Option<Outline>,
}

impl Style {
    /// Reads `value` when `key` is one of a style's.
    pub fn read(&mut self, key: &str, value: &str) -> Option<Result<(), String>> {
        Some(match key {
            "sides" => Sides::parse(value).map(|v| self.sides = Some(v)),
            "outline" => Outline::parse(value).map(|v| self.outline = Some(v)),
            _ => return None,
        })
    }

    /// The same with `other`'s where it leaves one out.
    pub fn or(self, other: Self) -> Self {
        Self {
            sides: self.sides.or(other.sides),
            outline: self.outline.or(other.outline),
        }
    }

    /// The same with the defaults where it leaves one out.
    pub fn whole(self) -> Self {
        self.or(Self {
            sides: Some(Sides::default()),
            outline: Some(Outline::default()),
        })
    }

    pub fn sides(self) -> Sides {
        self.sides.unwrap_or_default()
    }

    pub fn outline(self) -> Outline {
        self.outline.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_reads_back_by_its_name_and_nothing_else_reads() {
        for v in Sides::ALL {
            assert_eq!(Sides::parse(&format!(" {}\n", v.name())), Ok(v));
        }
        for v in Outline::ALL {
            assert_eq!(Outline::parse(&format!(" {}\n", v.name())), Ok(v));
        }
        for bad in ["", "Thin", "thin 2", "sides", "1"] {
            assert!(Sides::parse(bad).is_err() && Outline::parse(bad).is_err());
        }
        let mut s = Style::default();
        assert_eq!((s.sides(), s.outline()), (Sides::Edge, Outline::None));
        assert_eq!(s.read("outline", "thin"), Some(Ok(())));
        assert!(s.read("walk", "3").is_none() && s.read("sides", "12").unwrap().is_err());
        let front = Style {
            sides: Some(Sides::Black),
            outline: Some(Outline::Full),
        };
        assert_eq!(
            (s.or(front).sides(), s.or(front).outline()),
            (Sides::Black, Outline::Thin)
        );
    }
}
