//! The player's own data folder, for a store build: its install folder may be read-only, and an update or uninstall
//! replaces it. The free builds never call `keep_files_in`, so they keep every file beside the binary.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static CHOSEN: OnceLock<PathBuf> = OnceLock::new();
static PLAYER: OnceLock<PathBuf> = OnceLock::new();

/// Keeps every file the game reads or writes (save, replays, screenshots, crash log, unsent play stats and `data/`)
/// in `dir` instead of beside the binary, creating it. Call once, before `desktop::run`; a later call does nothing.
pub fn keep_files_in(dir: PathBuf) {
    if let Err(e) = std::fs::create_dir_all(&dir) {
        crate::log!("files: {}: {e}", dir.display());
    }
    if let Err(dir) = CHOSEN.set(dir) {
        crate::log!("files: already chosen, not {}", dir.display());
    }
}

/// Keeps what belongs to one player (save, replays, screenshots and unsent play stats) in `dir`, creating it, while
/// `data/` and the crash log stay in the shared folder. For a store whose accounts may share a computer; call it once,
/// before `desktop::run`. The folder's path is left out of logs and crash reports, as it may name the account.
pub fn keep_player_in(dir: PathBuf) {
    if PLAYER.set(dir.clone()).is_err() {
        crate::log!("files: a player's folder is already chosen");
    } else if let Err(e) = std::fs::create_dir_all(&dir) {
        crate::log!("files: {}: {e}", dir.display());
    }
}

/// `text` without the player's folder, which may name their store account.
pub fn hide_player(text: String) -> String {
    match PLAYER.get().map(|dir| dir.display().to_string()) {
        Some(dir) if !dir.is_empty() => text.replace(&dir, "<player>"),
        _ => text,
    }
}

#[cfg(not(target_os = "ios"))]
pub(crate) fn player() -> Option<PathBuf> {
    PLAYER.get().cloned()
}

pub(crate) fn chosen() -> Option<PathBuf> {
    CHOSEN.get().cloned()
}

/// This system's per-user data folder for the game, or a temporary one when the system names none.
pub fn default_folder() -> PathBuf {
    folder(
        std::env::consts::OS,
        |k| std::env::var_os(k),
        std::env::home_dir(),
    )
    .unwrap_or_else(|| std::env::temp_dir().join("last-harvest"))
}

fn folder(
    os: &str,
    var: impl Fn(&str) -> Option<OsString>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    let home = home.filter(|h| !h.as_os_str().is_empty());
    let named = |k| var(k).map(PathBuf::from).filter(|p| p.is_absolute());
    let under = |parts: &str| home.as_deref().map(|h: &Path| h.join(parts));
    Some(match os {
        "windows" => named("LOCALAPPDATA")
            .or_else(|| under("AppData/Local"))?
            .join("Last Harvest"),
        "macos" => under("Library/Application Support")?.join("Last Harvest"),
        _ => named("XDG_DATA_HOME")
            .or_else(|| under(".local/share"))?
            .join("last-harvest"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_has_its_own_folder() {
        let home = std::env::temp_dir().join("someone");
        let named = home.join("elsewhere");
        let of = |os, var: Option<&Path>| {
            folder(os, |_| var.map(|p| p.into()), Some(home.clone())).unwrap()
        };
        assert_eq!(of("linux", None), home.join(".local/share/last-harvest"));
        assert_eq!(of("linux", Some(&named)), named.join("last-harvest"));
        assert_eq!(
            of("linux", Some(Path::new("relative"))),
            home.join(".local/share/last-harvest"),
            "the XDG spec ignores a relative path"
        );
        assert_eq!(
            of("macos", Some(&named)),
            home.join("Library/Application Support/Last Harvest")
        );
        assert_eq!(of("windows", Some(&named)), named.join("Last Harvest"));
        assert_eq!(of("windows", None), home.join("AppData/Local/Last Harvest"));
        assert_eq!(folder("linux", |_| None, None), None);
    }
}
