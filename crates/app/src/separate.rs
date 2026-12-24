//! Progress made while the store couldn't say who was playing: it is in the shared folder's save, and the title offers
//! once to copy it into the save of the account that plays next.

use std::fs;
use std::path::{Path, PathBuf};

use last_harvest_game::{Game, Save};

use crate::log;

/// The progress last answered about: in the account's folder after a no, and in the shared one after a yes, so no
/// other account is offered what one has taken.
const SEEN: &str = "separate-seen.txt";

pub struct Separate {
    shared: PathBuf,
    player: PathBuf,
    offered: Option<Save>,
}

impl Separate {
    /// None unless a store's launcher gave the player a folder of their own, and the save is in it.
    pub fn here() -> Option<Self> {
        if std::env::var_os("LAST_HARVEST_SAVE").is_some() {
            return None;
        }
        let player = crate::user_folder::player()?;
        Some(Self::between(crate::home()?, player))
    }

    fn between(shared: PathBuf, player: PathBuf) -> Self {
        Self {
            shared,
            player,
            offered: None,
        }
    }

    /// Has `game` ask about the separate save's progress, unless it was already answered for. Call once the cloud's
    /// copy is merged: a reset in it would undo what was copied before.
    pub fn offer(&mut self, game: &mut Game, account: Option<&str>) {
        let Some(account) = account.filter(|a| !a.trim().is_empty()) else {
            return;
        };
        let Some(other) = read(&self.shared.join("save.txt")) else {
            return;
        };
        let seen = [&self.shared, &self.player]
            .iter()
            .any(|dir| read(&dir.join(SEEN)).is_some_and(|s| s.progress() == other.progress()));
        if !seen && game.offer_progress(account, &other) {
            self.offered = Some(other.progress());
        }
    }

    /// Keeps the player's answer, once the save that holds what was copied is written.
    pub fn answered(&mut self, copied: bool) {
        let Some(other) = self.offered.take() else {
            return;
        };
        let dir = if copied { &self.shared } else { &self.player };
        if let Err(e) = crate::metrics::write_synced(&dir.join(SEEN), other.to_text().as_bytes()) {
            log!("separate save: keeping the answer: {e}");
        }
    }
}

fn read(path: &Path) -> Option<Save> {
    Some(Save::parse(&fs::read_to_string(path).ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use last_harvest_game::{Buttons, Difficulty, Input};

    fn folders(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lh-separate-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        for account in ["ana", "ben"] {
            fs::create_dir_all(dir.join(account)).unwrap();
        }
        dir
    }

    fn save(kills: u32) -> Save {
        let mut save = Save::default();
        save.records_mut(Difficulty::NORMAL).unwrap().kills = kills;
        save
    }

    fn played_apart(dir: &Path, kills: u32) {
        fs::write(dir.join("save.txt"), save(kills).to_text()).unwrap();
    }

    /// One start as `account` with `own` kills, pressing `answer` at whatever the title asks: the kills it ends with, or
    /// none when it wasn't asked.
    fn start(dir: &Path, account: &str, own: u32, answer: Buttons) -> Option<u32> {
        let mut game = Game::new(1);
        game.load(save(own));
        let mut separate = Separate::between(dir.into(), dir.join(account));
        separate.offer(&mut game, Some(account));
        for pressed in [Buttons::default(), answer] {
            let input = Input {
                pressed,
                ..Input::default()
            };
            game.update(&input, 0.016);
        }
        let copied = game.take_progress_answer()?;
        separate.answered(copied);
        Some(game.save().records(Difficulty::NORMAL).kills)
    }

    #[test]
    fn a_no_is_kept_for_that_account_until_there_is_new_progress() {
        let dir = folders("no");
        assert_eq!(start(&dir, "ana", 5, Buttons::B), None, "nobody played");
        played_apart(&dir, 40);
        assert_eq!(start(&dir, "ana", 5, Buttons::B), Some(5));
        assert_eq!(start(&dir, "ana", 5, Buttons::B), None);
        assert_eq!(
            fs::read_to_string(dir.join("save.txt")).unwrap(),
            save(40).to_text(),
            "the separate save stays"
        );
        played_apart(&dir, 60);
        assert_eq!(start(&dir, "ana", 5, Buttons::A), Some(60));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_no_leaves_it_for_the_other_account_and_a_yes_does_not() {
        let dir = folders("yes");
        played_apart(&dir, 40);
        assert_eq!(start(&dir, "ana", 0, Buttons::B), Some(0));
        assert_eq!(start(&dir, "ben", 7, Buttons::A), Some(40));
        assert_eq!(start(&dir, "ana", 0, Buttons::A), None);
        assert_eq!(start(&dir, "ben", 40, Buttons::A), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_answer_never_given_is_asked_for_again_and_settings_are_not_progress() {
        let dir = folders("again");
        played_apart(&dir, 40);
        assert_eq!(start(&dir, "ana", 0, Buttons::default()), None);
        assert_eq!(start(&dir, "ana", 0, Buttons::B), Some(0));
        let louder = Save {
            music: 9,
            ..save(40)
        };
        fs::write(dir.join("save.txt"), louder.to_text()).unwrap();
        assert_eq!(start(&dir, "ana", 0, Buttons::A), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_is_offered_without_a_name_for_the_account() {
        let dir = folders("nameless");
        played_apart(&dir, 40);
        let mut game = Game::new(1);
        let mut separate = Separate::between(dir.clone(), dir.join("ana"));
        separate.offer(&mut game, None);
        separate.offer(&mut game, Some(" "));
        assert!(separate.offered.is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}
