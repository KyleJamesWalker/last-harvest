//! The part of a stand's text that the build, the game and the sprite editor all read.

/// The depth and the cut that `turned`, `turned 2` or `turned 2 cell 21 10` gives, the cut empty when none is said.
pub fn turned(how: &str) -> Option<(Option<f32>, &str)> {
    let rest = how.strip_prefix("turned")?.trim();
    let (first, cut) = rest
        .split_once(char::is_whitespace)
        .map_or((rest, ""), |(a, b)| (a, b.trim()));
    Some(match first.parse() {
        Ok(depth) => (Some(depth), cut),
        Err(_) => (None, rest),
    })
}
