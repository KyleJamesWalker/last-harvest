//! Skies on the sprite page: how a new one starts, its previews, and cutting a picture into one.

use last_harvest_game::art::Art;
use last_harvest_game::map_sky::{self, AROUND};

use super::{Editor, Went};
use crate::sprite::{self, Frame};

/// The tallest an imported sky can be, in its own pixels; what is above is cut off.
const TALLEST: usize = 192;

impl Editor {
    /// Whether the open sprite is a sky, its pixels on show or not.
    pub fn is_sky(&self) -> bool {
        self.map.is_none()
            && !self.picturing()
            && self.data.is_none()
            && self.sound.is_none()
            && map_sky::is_sky(&self.sprite.name)
    }

    /// The open sky's live frames for the 2.5D view, once it has enough to go around.
    pub fn live_sky(&self) -> Option<Vec<Art>> {
        let n = self.sprite.frames.len().min(self.live.len());
        let whole = if n >= 2 * AROUND { 2 * AROUND } else { AROUND };
        (self.is_sky() && n >= AROUND).then(|| self.live[..whole].to_vec())
    }

    /// The live picture of the sun, when that is the open sprite.
    pub fn live_sun(&self) -> Option<Art> {
        (self.sprite.name == map_sky::SUN)
            .then(|| self.live.first().copied())
            .flatten()
    }

    /// What a farm's `sky` line can name: bare fog, the game's skies and every player's.
    pub(super) fn sky_names(&self) -> Vec<String> {
        std::iter::once(map_sky::NONE.to_string())
            .chain(
                self.names
                    .iter()
                    .filter(|(n, _)| map_sky::is_sky(n))
                    .map(|(n, _)| n.clone()),
            )
            .collect()
    }

    /// Which quarter of the horizon the frame on show covers, from the east.
    pub fn sky_quarter(&self) -> Option<usize> {
        self.is_sky().then_some(self.frame % AROUND)
    }

    /// A new sky's frames: clear all the way around.
    pub(super) fn blank_sky() -> Vec<Frame> {
        let [w, h] = map_sky::FRAME;
        vec![Frame::blank(w, h); AROUND]
    }

    /// Cuts a picture of the whole horizon, east at its left edge, into the open sky's four frames, or into the four
    /// lit by lightning when one of those is on show.
    pub fn import_sky(&mut self, file: &str, bytes: &[u8]) -> Went {
        let picture = match sprite::decode_png(bytes) {
            Ok(p) => p,
            Err(e) => {
                self.say(format!("{file}: {e}"));
                return Went::Refused(Vec::new());
            }
        };
        let lit = self.frame >= AROUND;
        let [w, h] = if lit {
            [self.sprite.frames[0].w, self.sprite.frames[0].h]
        } else {
            let wide = map_sky::FRAME[0];
            let tall = picture.h * wide * AROUND / picture.w.max(1);
            [wide, tall.clamp(1, TALLEST)]
        };
        let whole = scaled(&picture, w * AROUND, h);
        let cut = (0..AROUND).map(|k| Frame {
            w,
            h,
            px: (0..h)
                .flat_map(|y| whole.px[(y * AROUND + k) * w..][..w].iter().copied())
                .collect(),
        });
        self.remember();
        if lit {
            self.sprite.frames.truncate(AROUND);
        } else {
            self.sprite.frames.clear();
            self.sprite.detail = map_sky::DETAIL;
        }
        self.sprite.frames.extend(cut);
        self.fit();
        self.say(format!(
            "Cut {file} into four frames of {w}x{h}, east first and turning south"
        ));
        Went::In
    }
}

/// `f` at `w` across, keeping its shape and its foot, on a canvas `h` tall: each pixel the mean of those it covers.
fn scaled(f: &Frame, w: usize, h: usize) -> Frame {
    let mut out = Frame::blank(w, h);
    let span = |k: usize, by: usize| {
        let (a, b) = (k * f.w / by, ((k + 1) * f.w).div_ceil(by));
        a..b.max(a + 1)
    };
    let all = (f.h * w).div_ceil(f.w.max(1)).max(1);
    for y in 0..h.min(all) {
        for x in 0..w {
            let (mut sum, mut solid, mut n) = ([0usize; 3], 0, 0);
            for sy in span(y, w).map(|v| f.h.checked_sub(v + 1)) {
                let Some(sy) = sy else { continue };
                for sx in span(x, w).filter(|v| *v < f.w) {
                    let p = f.px[sy * f.w + sx];
                    n += 1;
                    if p[3] >= 128 {
                        solid += 1;
                        for (s, v) in sum.iter_mut().zip(p) {
                            *s += usize::from(v);
                        }
                    }
                }
            }
            if solid > 0 && solid * 2 >= n {
                let [r, g, b] = sum.map(|s| (s / solid) as u8);
                out.px[(h - 1 - y) * w + x] = [r, g, b, 255];
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Ask, Key};
    use super::*;
    use crate::sprite::Rgba;
    use crate::store::FsStore;

    fn editor(name: &str) -> Editor {
        let dir = std::env::temp_dir().join(format!("lh-skies-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        )
    }

    fn new(e: &mut Editor, name: &str) {
        e.act(Action::Ask(Ask::New), false);
        name.chars().for_each(|ch| e.key(Key::Char(ch)));
        e.key(Key::Enter);
    }

    #[test]
    fn a_new_sky_starts_as_four_frames_that_go_around() {
        let _held = super::super::maps::prop_tests::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let mut e = editor(if modding { "new-mod" } else { "new" });
            e.modding = modding;
            new(&mut e, "prop sky dusk");
            assert_eq!(e.sprite.name, "PROP_SKY_DUSK");
            assert_eq!(
                sprite::section(&e.sprite.name),
                sprite::section("SKY_CLEAR")
            );
            let mut heads: Vec<_> = e.names.iter().map(|(n, _)| e.section(n)).collect();
            heads.dedup();
            let skies = heads.iter().filter(|h| **h == e.section("SKY_CLEAR"));
            assert_eq!(skies.count(), 1, "listed under one heading");
            let [w, h] = map_sky::FRAME;
            assert_eq!(
                e.sprite
                    .frames
                    .iter()
                    .map(|f| [f.w, f.h])
                    .collect::<Vec<_>>(),
                [[w, h]; AROUND]
            );
            assert_eq!(e.live_sky(), None, "not packed yet");
            e.set_live((0..4).map(Art).collect());
            assert_eq!(e.live_sky().map(|s| s.len()), Some(AROUND));
            assert!(e.shown().is_empty(), "it stands around, not on the ground");
        }
    }

    #[test]
    fn a_picture_of_the_horizon_is_cut_into_its_quarters() {
        let mut e = editor("cut");
        new(&mut e, "prop sky wide");
        let colors: [Rgba; 4] = [
            [200, 0, 0, 255],
            [0, 200, 0, 255],
            [0, 0, 200, 255],
            [90, 90, 0, 255],
        ];
        let picture = Frame {
            w: 2016,
            h: 200,
            px: (0..200)
                .flat_map(|y| {
                    (0..2016).map(move |x| {
                        if y < 100 {
                            sprite::CLEAR
                        } else {
                            colors[x / 504]
                        }
                    })
                })
                .collect(),
        };
        e.import_sky("wide.png", &sprite::encode_png(&picture));
        assert_eq!(e.sprite.frames.len(), AROUND);
        for (f, c) in e.sprite.frames.iter().zip(colors) {
            assert_eq!([f.w, f.h], [252, 100]);
            assert_eq!((f.get(9, 99), f.get(9, 0)), (Some(c), Some(sprite::CLEAR)));
        }
        e.act(Action::AddFrame, false);
        e.frame = AROUND;
        e.import_sky("lit.png", &sprite::encode_png(&picture));
        assert_eq!(e.sprite.frames.len(), 2 * AROUND, "a stormy sky");
        assert!(e.sprite.frames.iter().all(|f| [f.w, f.h] == [252, 100]));
        e.import_sky("bad.png", b"nope");
        assert_eq!(e.sprite.frames.len(), 2 * AROUND);
    }

    #[test]
    fn a_map_wears_a_players_sky_and_exports_with_it() {
        let _held = super::super::maps::prop_tests::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut e = editor("export");
        new(&mut e, "prop sky own");
        e.sprite
            .frames
            .iter_mut()
            .for_each(|f| f.px.fill([40, 40, 60, 255]));
        e.act(Action::Save, false);
        new(&mut e, "map night");
        let n = e.surfaces().len();
        e.set_live((0..n as u16).map(Art).collect());
        e.act(Action::MapSky(-1), false);
        let m = e.map.as_ref().unwrap();
        assert_eq!(m.src.sky.as_deref(), Some("PROP_SKY_OWN"));
        assert_eq!(m.problem, None);
        assert!(e.unsaved());
        e.act(Action::NewSky, false);
        assert!(e.ask.is_none(), "the map is saved first");
        e.act(Action::Save, false);
        let (_, files) = e.export_map().unwrap();
        let paths: Vec<&str> = files.iter().map(|(f, _)| f.as_str()).collect();
        assert_eq!(paths, ["maps/night.map.txt", "props/sky_own.prop.png"]);
        e.act(Action::NewSky, false);
        "two".chars().for_each(|ch| e.key(Key::Char(ch)));
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "PROP_SKY_TWO");
        assert!(e.map.is_none() && e.is_sky());
    }
}
