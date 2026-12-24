//! The part of a stand's text that the build, the game and the sprite editor all read.

/// The depth `turned` or `turned 2` gives, if any; None for another stand or a depth that isn't a number.
pub fn turned(how: &str) -> Option<Option<f32>> {
    match how.strip_prefix("turned")?.trim() {
        "" => Some(None),
        depth => depth.parse().ok().map(Some),
    }
}
