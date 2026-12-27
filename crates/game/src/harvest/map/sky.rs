//! The sky a map names: a sprite whose frames go once around the horizon.

use crate::art::{self, Art};
use crate::detail::Detail;
use crate::harvest::props;

/// What a `sky` line says for bare fog.
pub const NONE: &str = "none";
/// How many frames go around the horizon.
pub const AROUND: usize = 4;
/// What the sprite name of a player's own sky starts with.
pub const OWN: &str = "PROP_SKY";
/// A frame of the game's skies, in pixels at `DETAIL`.
pub const FRAME: [usize; 2] = [252, 96];
pub const DETAIL: Detail = Detail::HALF;

/// Whether a sprite of this name is a sky. The sun is not.
pub fn is_sky(name: &str) -> bool {
    name.starts_with(OWN) || (name.starts_with("SKY_") && name != SUN)
}

/// The sprite that comes up in the east at dawn.
pub const SUN: &str = "SKY_SUN";

/// The frames of the sky a line names, empty for `none`. A prop no pack brought is None. Twice `AROUND` frames are a
/// stormy sky's: the second half is the first lit by lightning.
pub fn frames(name: &str) -> Result<Option<&'static [Art]>, String> {
    if name == NONE {
        return Ok(Some(&[]));
    }
    match super::farm::frames(name) {
        Some(f) if f.len() == AROUND || f.len() == 2 * AROUND => Ok(Some(f)),
        Some(f) => Err(format!(
            "a sky has {AROUND} frames, or {} with lightning, but {name} has {}",
            2 * AROUND,
            f.len()
        )),
        None if name.starts_with(props::PREFIX) => Ok(None),
        None => Err(format!("no sprite called {name}")),
    }
}

/// A number with no pattern from one `n` to the next.
pub fn roll(n: usize) -> usize {
    super::ground::scramble([n, 7])
}

/// Every sky a map can name: the sprites called `SKY_*` and the props called `PROP_SKY*`.
pub fn names() -> Vec<String> {
    let props = props::props().into_iter().map(|p| p.name);
    art::ALL
        .iter()
        .map(|(n, _)| n.to_string())
        .filter(|n| n.starts_with("SKY_"))
        .chain(props.filter(|n| n.starts_with(OWN)))
        .filter(|n| frames(n).is_ok_and(|f| f.is_some()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harvest::map::{Map, MapSource};
    use crate::rng::Rng;

    #[test]
    fn a_map_keeps_the_sky_it_names_and_has_the_farms_without_one() {
        let mut src = MapSource::new("Open", [30, 20]);
        let sky = |src: &MapSource| {
            let back = MapSource::parse(&src.to_text()).unwrap();
            assert_eq!(back.sky, src.sky);
            Map::from_source(&back, &mut Rng::new(1), true)
                .unwrap()
                .skyline()
        };
        assert_eq!(sky(&src), art::SKY_HARVEST);
        src.sky = Some("SKY_STORM".into());
        assert_eq!(sky(&src), art::SKY_STORM);
        src.sky = Some(NONE.into());
        assert!(sky(&src).is_empty());
    }

    #[test]
    fn a_sky_must_be_a_sprite_that_goes_around() {
        for (line, says) in [
            ("sky HOUSE", "4 frames"),
            ("sky SKY_GREEN", "no sprite called"),
            ("sky", "one sprite"),
            ("sky SKY_CLEAR 2", "one sprite"),
        ] {
            let text = MapSource::new("Open", [30, 20])
                .to_text()
                .replace("ground\n", &format!("{line}\nground\n"));
            let e = MapSource::parse(&text).unwrap_err();
            assert!(e.contains(says), "{line}: {e}");
        }
        assert_eq!(frames("PROP_SKY_GONE"), Ok(None), "no pack brought it");
        assert!(names().iter().any(|n| n == "SKY_STORM"));
    }
}
