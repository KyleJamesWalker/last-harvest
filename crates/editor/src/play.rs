//! Play pack in a window: the game beside this editor, started on a night with the pack as it is saved, in a folder of
//! its own that goes when the game or the editor does.

use std::path::{Path, PathBuf};
use std::process::{Child, Command};

use sprite_editor::modpack::Night;

/// The folder as the game's `--try` reads it.
const MODS: &str = "mods";
const SAVE: &str = "save.txt";
const PROBLEMS: &str = "problems.txt";

pub struct Play {
    game: PathBuf,
    dir: PathBuf,
    child: Option<Child>,
    told: bool,
}

impl Play {
    /// For the editor working in `work`, which only one opens at a time, so what is in its folder a crash left there.
    pub fn new(work: &Path) -> Self {
        let id = last_harvest_game::replay::fingerprint([work.as_os_str().as_encoded_bytes()]);
        let exe = std::env::current_exe().unwrap_or_default();
        Self::at(
            exe.with_file_name(format!("last-harvest{}", std::env::consts::EXE_SUFFIX)),
            std::env::temp_dir().join(format!("last-harvest-play-{id:016x}")),
        )
    }

    fn at(game: PathBuf, dir: PathBuf) -> Self {
        let play = Self {
            game,
            dir,
            child: None,
            told: false,
        };
        play.clear();
        play
    }

    fn clear(&self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }

    /// Why no game can be started from here, if none can.
    pub fn missing(&self) -> Option<&'static str> {
        (!self.game.is_file())
            .then_some("The game isn't beside the editor, so there's nothing to play the pack in")
    }

    /// Starts the game on `night`, closing the one started before.
    pub fn start(&mut self, night: &Night) -> Result<(), String> {
        self.stop();
        self.put(night)
            .map_err(|e| format!("{}: {e}", self.dir.display()))?;
        let started = Command::new(&self.game).arg("--try").arg(&self.dir).spawn();
        match started {
            Ok(child) => {
                (self.child, self.told) = (Some(child), false);
                Ok(())
            }
            Err(e) => {
                self.clear();
                Err(format!("{}: {e}", self.game.display()))
            }
        }
    }

    fn put(&self, night: &Night) -> std::io::Result<()> {
        std::fs::create_dir(&self.dir)?;
        std::fs::create_dir(self.dir.join(MODS))?;
        std::fs::write(
            self.dir.join(MODS).join(&night.pack.file),
            &night.pack.bytes,
        )?;
        std::fs::write(self.dir.join(SAVE), &night.picks)
    }

    /// The game's word on the pack, once it has one that says something is wrong.
    pub fn word(&mut self) -> Option<String> {
        let ended = self.child.as_mut()?.try_wait().ok().flatten();
        let mut said = None;
        if !self.told
            && let Ok(problems) = std::fs::read_to_string(self.dir.join(PROBLEMS))
        {
            self.told = true;
            let problems = problems.trim().replace('\n', "; ");
            said = match ended {
                _ if problems.is_empty() => None,
                Some(status) if !status.success() => {
                    Some(format!("The game can't play it: {problems}"))
                }
                _ => Some(format!("The game left out: {problems}")),
            };
        }
        if let Some(status) = ended {
            if !status.success() && said.is_none() {
                said = Some(format!("The game stopped by itself ({status})"));
            } else if !self.told {
                said = Some("The game closed before the night began".into());
            }
            self.child = None;
            self.clear();
        }
        said
    }

    /// Closes the game, which keeps nothing, and drops its folder.
    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.clear();
    }
}

impl Drop for Play {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use sprite_editor::modpack::Pack;
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    /// A folder with a stand-in for the game that notes how it was started, does `then` and waits to be closed.
    fn stub(name: &str, then: &str) -> (PathBuf, Play) {
        let root = std::env::temp_dir().join(format!("lh-play-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let game = root.join("last-harvest");
        let log = root.join("started");
        let text = format!(
            "#!/bin/sh\necho \"$# $1 $2 $(ls \"$2/mods\")\" >> '{}'\n{then}\n",
            log.display()
        );
        std::fs::write(&game, text).unwrap();
        std::fs::set_permissions(&game, std::fs::Permissions::from_mode(0o755)).unwrap();
        let dir = root.join("night");
        (root, Play::at(game, dir))
    }

    fn night() -> Night {
        Night {
            pack: Pack {
                file: "yard.pak".into(),
                bytes: b"the pack".to_vec(),
                holds: String::new(),
            },
            picks: "map=yard\nplayer=\n".into(),
        }
    }

    fn until<T>(mut f: impl FnMut() -> Option<T>) -> T {
        let from = Instant::now();
        loop {
            if let Some(t) = f() {
                return t;
            }
            assert!(from.elapsed() < Duration::from_secs(20), "nothing came");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn starts(root: &Path) -> Vec<String> {
        let text = std::fs::read_to_string(root.join("started")).unwrap_or_default();
        text.lines().map(String::from).collect()
    }

    #[test]
    fn the_game_is_started_on_a_folder_with_the_pack_and_the_night_and_one_at_a_time() {
        let (root, mut play) = stub("one", ": > \"$2/problems.txt\"\nexec sleep 60");
        assert_eq!(play.missing(), None);
        let dir = root.join("night");
        play.start(&night()).unwrap();
        until(|| (starts(&root).len() == 1).then_some(()));
        assert_eq!(
            starts(&root),
            [format!("2 --try {} yard.pak", dir.display())]
        );
        assert_eq!(
            std::fs::read(dir.join("mods/yard.pak")).unwrap(),
            b"the pack"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("save.txt")).unwrap(),
            "map=yard\nplayer=\n"
        );
        let first = play.child.as_ref().unwrap().id();
        play.start(&night()).unwrap();
        until(|| (starts(&root).len() == 2).then_some(()));
        let alive = |id: u32| {
            Command::new("kill")
                .args(["-0", &id.to_string()])
                .output()
                .unwrap()
                .status
                .success()
        };
        assert!(!alive(first), "the first game is closed");
        let second = play.child.as_ref().unwrap().id();
        assert_eq!((alive(second), play.word()), (true, None));
        drop(play);
        assert!(!alive(second) && !dir.exists(), "both go with the editor");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn what_the_game_says_reaches_the_editor_and_the_folder_goes_with_the_game() {
        for (then, says) in [
            (
                "echo 'yard.pak: bad row' > \"$2/problems.txt\"; exit 1",
                "The game can't play it: yard.pak: bad row",
            ),
            (
                "echo 'jo: bad card' > \"$2/problems.txt\"; exit 0",
                "The game left out: jo: bad card",
            ),
            ("exit 0", "The game closed before the night began"),
            (
                ": > \"$2/problems.txt\"; exit 3",
                "The game stopped by itself (exit status: 3)",
            ),
        ] {
            let (root, mut play) = stub("word", then);
            play.start(&night()).unwrap();
            // Seen while the game still runs, a refusal would read as something left out.
            let child = play.child.as_mut().unwrap();
            child.wait().unwrap();
            assert_eq!(play.word().as_deref(), Some(says));
            assert!(play.word().is_none() && !root.join("night").exists());
            std::fs::remove_dir_all(&root).unwrap();
        }
    }

    #[test]
    fn a_folder_a_crash_left_is_cleared_at_the_next_start_and_a_missing_game_is_said() {
        let work = std::env::temp_dir().join(format!("lh-play-work-{}", std::process::id()));
        let dir = std::mem::ManuallyDrop::new(Play::new(&work)).dir.clone();
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        assert_ne!(Play::new(&work.join("other")).dir, dir);
        assert!(dir.exists(), "another editor's night stays");
        let mut play = Play::new(&work);
        assert!(!dir.exists());
        play.game = work.join("last-harvest");
        assert!(play.missing().is_some());
        assert!(play.start(&night()).is_err() && !dir.exists());
    }
}
