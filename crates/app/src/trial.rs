//! `--try FOLDER`: a night on the one pack the mod editor left in FOLDER. The player's packs, cards, save, records and
//! play stats stay out of it, and everything the game writes goes in FOLDER.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use last_harvest_game::{Game, Save, data};

use crate::log;

/// What FOLDER holds: the pack in `MODS`, and a save naming the map and player.
pub const MODS: &str = "mods";
pub const SAVE: &str = "save.txt";
/// What the game writes there once the pack has loaded: a line for each thing left out, or nothing.
pub const PROBLEMS: &str = "problems.txt";

struct Trial {
    dir: PathBuf,
    /// The player's own save as it was, for its settings.
    settings: String,
}

static ON: OnceLock<Trial> = OnceLock::new();

/// Points everything the game reads or writes for the player at `dir`, taking only the settings in their `save`. Call it
/// before anything else reads the environment or starts a thread.
pub fn set_up(dir: PathBuf, save: &Path) {
    let settings = std::fs::read_to_string(save).unwrap_or_default();
    for (var, sub) in [
        ("LAST_HARVEST_MODS", MODS),
        ("LAST_HARVEST_SAVE", SAVE),
        ("LAST_HARVEST_ITEMS", "items"),
        ("LAST_HARVEST_ENEMIES", "enemies"),
        ("LAST_HARVEST_PLAYERS", "players"),
        ("LAST_HARVEST_PROPS", "props"),
        ("LAST_HARVEST_MAPS", "maps"),
        ("LAST_HARVEST_FARMS", "farms"),
    ] {
        // SAFETY: the caller has started no thread.
        unsafe { std::env::set_var(var, dir.join(sub)) };
    }
    if ON.set(Trial { dir, settings }).is_err() {
        log!("try: already trying a pack");
    }
}

/// The folder this run keeps to, when it is trying a pack.
pub fn folder() -> Option<&'static Path> {
    ON.get().map(|t| &*t.dir)
}

/// Leaves word in the folder of how `loaded`, the game's data, went. An error means there is no night to play.
pub fn report<T>(loaded: Result<T, String>) -> Result<T, String> {
    let Some(dir) = folder() else { return loaded };
    let (went, said) = match loaded {
        Err(e) => (Err(e.clone()), e),
        Ok(data) => {
            let report = data::load_report();
            let said = report.problems.join("\n");
            match &report.missing_pack {
                Some(missing) => (Err(missing.clone()), missing.clone()),
                None if report.mods.is_empty() => {
                    let why = if said.is_empty() {
                        "there is no pack to try".to_string()
                    } else {
                        said
                    };
                    (Err(why.clone()), why)
                }
                None => (Ok(data), said),
            }
        }
    };
    let part = dir.join("problems.part");
    if let Err(e) =
        std::fs::write(&part, said).and_then(|()| std::fs::rename(&part, dir.join(PROBLEMS)))
    {
        log!("try: {}: {e}", dir.display());
    }
    went
}

/// Starts the night `picks` names on `game`, whatever is locked.
pub fn start(game: &mut Game, picks: &Save) {
    let own = ON.get().map_or("", |t| &t.settings);
    game.unlock_everything();
    game.load(Save::parse(own).for_trial(picks));
    game.open(last_harvest_game::Scene::Harvest);
}
