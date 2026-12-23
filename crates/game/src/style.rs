//! How a figure's sides and outline draw in the 3D view, as a game sprite's `depth.txt` and `outline.txt` and a card's
//! or prop's `depth` and `outline` lines write it.

/// What colors a figure's sides and tops.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Depth {
    /// The sprite's own edge pixels.
    #[default]
    Edge,
    /// Near black.
    Black,
    /// A picture the size of each frame, `0_depth.png` beside `0.png`; a clear pixel takes the edge's color.
    Painted,
}

/// A near-black line around a figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Outline {
    #[default]
    None,
    /// Half a game pixel wide.
    Half,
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

impl Depth {
    pub const ALL: [Self; 3] = [Self::Edge, Self::Black, Self::Painted];

    pub fn name(self) -> &'static str {
        ["edge", "black", "painted"][self as usize]
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        read("depth", text, Self::ALL.map(|v| (v.name(), v)))
    }
}

impl Outline {
    pub const ALL: [Self; 3] = [Self::None, Self::Half, Self::Full];

    pub fn name(self) -> &'static str {
        ["none", "half", "full"][self as usize]
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        read("outline", text, Self::ALL.map(|v| (v.name(), v)))
    }
}

/// A sprite's or card's style: what it leaves out comes from elsewhere, and in the end from the defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Style {
    pub depth: Option<Depth>,
    pub outline: Option<Outline>,
}

impl Style {
    /// Reads `value` when `key` is one of a style's.
    pub fn read(&mut self, key: &str, value: &str) -> Option<Result<(), String>> {
        Some(match key {
            "depth" => Depth::parse(value).map(|v| self.depth = Some(v)),
            "outline" => Outline::parse(value).map(|v| self.outline = Some(v)),
            _ => return None,
        })
    }

    /// The same with `other`'s where it leaves one out.
    pub fn or(self, other: Self) -> Self {
        Self {
            depth: self.depth.or(other.depth),
            outline: self.outline.or(other.outline),
        }
    }

    /// The same with the defaults where it leaves one out.
    pub fn whole(self) -> Self {
        self.or(Self {
            depth: Some(Depth::default()),
            outline: Some(Outline::default()),
        })
    }

    pub fn depth(self) -> Depth {
        self.depth.unwrap_or_default()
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
        for v in Depth::ALL {
            assert_eq!(Depth::parse(&format!(" {}\n", v.name())), Ok(v));
        }
        for v in Outline::ALL {
            assert_eq!(Outline::parse(&format!(" {}\n", v.name())), Ok(v));
        }
        for bad in ["", "Half", "half 2", "sides", "1"] {
            assert!(Depth::parse(bad).is_err() && Outline::parse(bad).is_err());
        }
        let mut s = Style::default();
        assert_eq!((s.depth(), s.outline()), (Depth::Edge, Outline::None));
        assert_eq!(s.read("outline", "half"), Some(Ok(())));
        assert!(s.read("walk", "3").is_none() && s.read("depth", "12").unwrap().is_err());
        let front = Style {
            depth: Some(Depth::Black),
            outline: Some(Outline::Full),
        };
        assert_eq!(
            (s.or(front).depth(), s.or(front).outline()),
            (Depth::Black, Outline::Half)
        );
    }
}
