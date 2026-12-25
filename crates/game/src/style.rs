//! How a sprite's depth and outline draw in the 3D view, as a game sprite's `depth.txt` and `outline.txt`, a card's
//! `depth` and `outline` lines and a prop's `depth_color` and `outline` lines write it.

/// How deep a figure stands in the 3D view, in game pixels.
pub const FIGURE_DEPTH: u32 = 3;

/// What colors a sprite's depth: the sides and tops behind its picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Depth {
    /// The sprite's own edge pixels, and its Top strip on the tops if it has one.
    #[default]
    Edge,
    /// Near black.
    Black,
    /// The Top strip on the tops; its clear pixels and the sides take the edge's color.
    Tops,
    /// The Top strip on the tops and the left and right sides; its clear pixels take the edge's color.
    TopsSides,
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

fn read<T: Copy>(what: &str, text: &str, all: &[(&str, T)]) -> Result<T, String> {
    let text = text.trim();
    let found = all.iter().find(|(name, _)| *name == text);
    found.map(|&(_, v)| v).ok_or_else(|| {
        let names: Vec<&str> = all.iter().map(|(name, _)| *name).collect();
        let (last, rest) = names.split_last().unwrap_or((&"", &[]));
        format!("{what} is {} or {last}, not {text:?}", rest.join(", "))
    })
}

impl Depth {
    pub const ALL: [Self; 4] = [Self::Edge, Self::Black, Self::Tops, Self::TopsSides];

    pub fn name(self) -> &'static str {
        ["edge", "black", "tops", "tops+sides"][self as usize]
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        read("depth", text, &Self::ALL.map(|v| (v.name(), v)))
    }

    /// Whether it is painted from a Top strip.
    pub fn painted(self) -> bool {
        matches!(self, Self::Tops | Self::TopsSides)
    }

    /// Whether a card's text says its depth is painted, so its sheet has strips. Read from its line alone: installing a
    /// pack comes here before the weapons a player card's other lines name are known.
    pub fn painted_in(text: &str) -> bool {
        let mut said = text.lines().filter_map(|l| {
            let mut words = l.split('#').next()?.split_whitespace();
            (words.next()? == "depth").then(|| words.next())?
        });
        said.next_back()
            .is_some_and(|v| Self::parse(v).is_ok_and(Self::painted))
    }
}

impl Outline {
    pub const ALL: [Self; 3] = [Self::None, Self::Thin, Self::Full];

    pub fn name(self) -> &'static str {
        ["none", "thin", "full"][self as usize]
    }

    /// In game pixels.
    pub fn width(self) -> f32 {
        [0.0, 0.5, 1.0][self as usize]
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        read("outline", text, &Self::ALL.map(|v| (v.name(), v)))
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
        for bad in ["", "Thin", "thin 2", "depth", "1"] {
            assert!(Depth::parse(bad).is_err() && Outline::parse(bad).is_err());
        }
        let mut s = Style::default();
        assert_eq!((s.depth(), s.outline()), (Depth::Edge, Outline::None));
        assert_eq!(s.read("outline", "thin"), Some(Ok(())));
        assert!(s.read("walk", "3").is_none() && s.read("depth", "12").unwrap().is_err());
        let front = Style {
            depth: Some(Depth::Black),
            outline: Some(Outline::Full),
        };
        assert_eq!(
            (s.or(front).depth(), s.or(front).outline()),
            (Depth::Black, Outline::Thin)
        );
    }

    #[test]
    fn a_cards_last_depth_line_says_whether_its_sheet_has_strips() {
        for (text, painted) in [
            ("[a]", false),
            ("[a]\ndepth black", false),
            ("[a]\ndepth tops # soft", true),
            ("[a]\n  depth  tops+sides", true),
            ("[a]\n# depth tops", false),
            ("[a]\ndepth tops\ndepth edge", false),
            ("[a]\ndepth top", false),
        ] {
            assert_eq!(Depth::painted_in(text), painted, "{text}");
        }
    }
}
