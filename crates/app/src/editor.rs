//! The mod editor, where a build ships it beside the game: Settings > Mod packs opens it on this player's folders.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::Mutex;

use crate::{log, pak};

/// The editor opened last, so a second press doesn't open another.
static OPEN: Mutex<Option<Child>> = Mutex::new(None);

fn beside(game: &Path) -> PathBuf {
    game.with_file_name(format!("mod-editor{}", std::env::consts::EXE_SUFFIX))
}

fn program() -> Option<PathBuf> {
    let editor = beside(&std::env::current_exe().ok()?);
    editor.is_file().then_some(editor)
}

pub fn found() -> bool {
    program().is_some()
}

/// Where the editor looks for the game's data, its mods folder and the player's work.
fn folders(home: &Path) -> Vec<(&'static str, OsString)> {
    let data = pak::for_editor(home).inspect_err(|e| log!("mod editor: {e}"));
    [
        ("LAST_HARVEST_PAK", data.ok().flatten()),
        ("LAST_HARVEST_MODS", pak::mods_folder()),
        ("LAST_HARVEST_EDITOR", Some(home.join("editor"))),
    ]
    .into_iter()
    .filter_map(|(k, v)| Some((k, v?.into_os_string())))
    .collect()
}

pub fn open() {
    let (Some(program), Some(home), Ok(mut open)) = (program(), crate::home(), OPEN.lock()) else {
        return;
    };
    if let Some(child) = &mut *open
        && matches!(child.try_wait(), Ok(None))
    {
        return log!("mod editor: already open");
    }
    match Command::new(&program).envs(folders(&home)).spawn() {
        Ok(child) => *open = Some(child),
        Err(e) => log!("mod editor: {}: {e}", program.display()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editor_sits_beside_the_game_and_works_in_the_players_folder() {
        let exe = std::env::consts::EXE_SUFFIX;
        let game = Path::new("games").join(format!("last-harvest{exe}"));
        let editor = Path::new("games").join(format!("mod-editor{exe}"));
        assert_eq!(beside(&game), editor);
        let home = std::env::temp_dir().join(format!("lh-opens-editor-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let folders = folders(&home);
        let of = |k: &str| {
            folders
                .iter()
                .find(|f| f.0 == k)
                .map(|f| PathBuf::from(&f.1))
        };
        assert_eq!(of("LAST_HARVEST_EDITOR"), Some(home.join("editor")));
        assert_eq!(of("LAST_HARVEST_MODS"), pak::mods_folder());
        #[cfg(feature = "store")]
        assert!(of("LAST_HARVEST_PAK").unwrap().starts_with(&home));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
