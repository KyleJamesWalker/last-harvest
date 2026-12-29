//! What the phone shells, `android.rs` and `ios.rs`, share: fingers, the save file and replays.

use std::path::{Path, PathBuf};

use last_harvest_game::{MAX_TOUCHES, Save};

use crate::log;

/// Seconds a changed save waits for more changes before it is written.
const SETTLE: f32 = 1.0;

/// A finger by slot, which it keeps until it lifts.
#[derive(Clone, Copy)]
struct Finger {
    id: i32,
    at: [f32; 2],
    /// A frame has seen it; a tap can lift before the next frame, and must still count.
    seen: bool,
    lifted: bool,
}

#[derive(Default)]
pub struct Fingers([Option<Finger>; MAX_TOUCHES]);

impl Fingers {
    pub fn down(&mut self, id: i32, at: [f32; 2]) {
        if let Some(slot) = self.0.iter_mut().find(|f| f.is_none()) {
            *slot = Some(Finger {
                id,
                at,
                seen: false,
                lifted: false,
            });
        }
    }

    pub fn moved(&mut self, id: i32, at: [f32; 2]) {
        if let Some(f) = self
            .0
            .iter_mut()
            .flatten()
            .find(|f| f.id == id && !f.lifted)
        {
            f.at = at;
        }
    }

    pub fn up(&mut self, id: i32) {
        for slot in &mut self.0 {
            if let Some(f) = slot
                && f.id == id
            {
                f.lifted = true;
                if f.seen {
                    *slot = None;
                }
            }
        }
    }

    /// Each slot's finger for this frame, mapped by `to`, dropping the ones that have lifted once a frame saw them.
    pub fn frame(&mut self, to: impl Fn([f32; 2]) -> [f32; 2]) -> [Option<[f32; 2]>; MAX_TOUCHES] {
        let mut out = [None; MAX_TOUCHES];
        for (o, slot) in out.iter_mut().zip(&mut self.0) {
            if let Some(f) = slot {
                *o = Some(to(f.at));
                f.seen = true;
                if f.lifted {
                    *slot = None;
                }
            }
        }
        out
    }
}

/// The save on disk, written once it has stopped changing.
pub struct SaveFile {
    path: Option<PathBuf>,
    written: Save,
    unsaved: f32,
}

impl SaveFile {
    /// The save at `path`, or a new one, and the file that keeps it.
    pub fn load(path: Option<PathBuf>) -> (Self, Save) {
        let save = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| Save::parse(&t))
            .unwrap_or_default();
        let file = Self {
            path,
            written: save.clone(),
            unsaved: 0.0,
        };
        (file, save)
    }

    /// Writes `save` once it has gone `SETTLE` without a write, or right away with `now`.
    pub fn update(&mut self, save: &Save, dt: f32, now: bool) {
        if *save == self.written {
            self.unsaved = 0.0;
            return;
        }
        self.unsaved += dt;
        if (now || self.unsaved >= SETTLE)
            && let Some(path) = &self.path
        {
            let tmp = path.with_extension("tmp");
            match std::fs::write(&tmp, save.to_text()).and_then(|()| std::fs::rename(&tmp, path)) {
                Ok(()) => self.written = save.clone(),
                Err(e) => log!("save: {}: {e}", path.display()),
            }
            self.unsaved = 0.0;
        }
    }
}

/// Writes each finished replay into `dir`, keeping the last ten.
pub fn keep_replays(dir: Option<&Path>, raws: Vec<Vec<u8>>) {
    let Some(dir) = dir else { return };
    for raw in raws {
        match crate::replays::keep(dir, &raw, log::unix_now()) {
            Ok(path) => log!(
                "replay: {} ({} bytes before gzip)",
                path.display(),
                raw.len()
            ),
            Err(e) => log!("replay: {}: {e}", dir.display()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use last_harvest_game::Buttons;

    #[test]
    fn a_tap_shorter_than_a_frame_is_still_seen_once() {
        let mut f = Fingers::default();
        f.down(7, [1.0, 1.0]);
        f.moved(7, [3.0, 4.0]);
        f.up(7);
        assert_eq!(f.frame(|p| p)[0], Some([3.0, 4.0]));
        assert_eq!(f.frame(|p| p)[0], None);
    }

    #[test]
    fn a_save_is_written_at_once_when_the_app_goes_away() {
        let dir = std::env::temp_dir().join(format!("lh-phone-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("save.txt");
        let (mut file, mut save) = SaveFile::load(Some(path.clone()));
        save.one_screen = !save.one_screen;
        file.update(&save, 0.1, false);
        assert!(!path.exists(), "still settling");
        file.update(&save, 0.1, true);
        assert_eq!(SaveFile::load(Some(path)).1, save);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn finished_replays_are_kept_in_their_folder() {
        let dir = std::env::temp_dir().join(format!("lh-phone-replays-{}", std::process::id()));
        keep_replays(Some(&dir), vec![b"a night".to_vec()]);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_ios_header_names_the_games_buttons() {
        let header = include_str!("../ios/Sources/LastHarvest.h");
        for (name, b) in [
            ("UP", Buttons::UP),
            ("DOWN", Buttons::DOWN),
            ("LEFT", Buttons::LEFT),
            ("RIGHT", Buttons::RIGHT),
            ("A", Buttons::A),
            ("B", Buttons::B),
            ("X", Buttons::X),
            ("Y", Buttons::Y),
            ("L1", Buttons::L1),
            ("R1", Buttons::R1),
            ("START", Buttons::START),
            ("SELECT", Buttons::SELECT),
            ("L2", Buttons::L2),
            ("R2", Buttons::R2),
        ] {
            let line = format!("LH_{name} = 1 << {},", b.0.trailing_zeros());
            assert!(header.contains(&line), "{line}");
        }
    }
}
