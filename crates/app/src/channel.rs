//! Where this copy of the game came from, sent with play stats as the batch's `platform`, `<channel>-<os>`, so the
//! stats can be split by where players got the game: `site-web`, `itch-web`, `itch-windows`, `github-linux`,
//! `github-android`, `steam-linux`.
//!
//! The channel is baked in at build time from `LAST_HARVEST_CHANNEL` (`dev` without it), and two things can change it
//! at run time:
//!
//! - In a browser, a page served from itch.io's game hosts is `itch`, whatever the build says, since the one web zip
//!   goes both on the GitHub release and on itch.io.
//! - Elsewhere, a `channel.txt` in the game's folder (`home()`) names it, so the same download can be stamped for
//!   itch.io without a second build (`scripts/channel.sh`).
//!
//! A channel is at most `MAX` characters of `a-z`, `0-9` and `-`; anything else falls back to the baked one.

/// The longest channel name kept.
pub const MAX: usize = 24;

/// The channel this binary was built for.
pub const BUILT: &str = match option_env!("LAST_HARVEST_CHANNEL") {
    Some(c) => c,
    None => "dev",
};

/// The file in the game's folder that overrides the baked channel.
pub const FILE: &str = "channel.txt";

/// `raw` trimmed and lowercased, if it is a usable channel name.
pub fn clean(raw: &str) -> Option<String> {
    let c = raw.trim().to_ascii_lowercase();
    let ok = !c.is_empty()
        && c.len() <= MAX
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    ok.then_some(c)
}

/// The baked channel, or `dev` when the build set an unusable one.
pub fn built() -> String {
    clean(BUILT).unwrap_or_else(|| "dev".into())
}

/// The channel this copy reports.
pub fn channel() -> String {
    runtime().unwrap_or_else(built)
}

#[cfg(not(target_arch = "wasm32"))]
fn runtime() -> Option<String> {
    let text = std::fs::read_to_string(crate::home()?.join(FILE)).ok()?;
    clean(text.lines().next()?)
}

#[cfg(target_arch = "wasm32")]
fn runtime() -> Option<String> {
    let host = web_sys::window()?.location().hostname().ok()?;
    itch_host(&host).then(|| "itch".into())
}

/// Whether `host` is one itch.io serves HTML5 games from.
pub fn itch_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    ["itch.zone", "itch.io", "hwcdn.net"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// The operating system part of `platform`: `web` in a browser, else Rust's name for it (`linux`, `macos`, `windows`,
/// `android`).
pub fn os() -> &'static str {
    if cfg!(target_arch = "wasm32") {
        "web"
    } else {
        std::env::consts::OS
    }
}

/// The `platform` sent with every batch: `<channel>-<os>`.
pub fn platform() -> String {
    format!("{}-{}", channel(), os())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_is_short_lowercase_letters_digits_and_dashes() {
        assert_eq!(clean(" Itch \n").as_deref(), Some("itch"));
        assert_eq!(clean("github").as_deref(), Some("github"));
        assert_eq!(clean("play-store2").as_deref(), Some("play-store2"));
        for bad in ["", "  ", "it ch", "itch/web", "itch_web", "é"] {
            assert_eq!(clean(bad), None, "{bad:?}");
        }
        assert_eq!(clean(&"a".repeat(MAX + 1)), None);
    }

    #[test]
    fn itch_hosts_are_its_game_cdns_and_nothing_that_only_ends_alike() {
        for host in [
            "html.itch.zone",
            "html-classic.itch.zone",
            "v6p9d9t4.ssl.hwcdn.net",
            "kyle.itch.io",
            "HTML.ITCH.ZONE.",
        ] {
            assert!(itch_host(host), "{host}");
        }
        for host in ["kylejameswalker.github.io", "notitch.zone", "localhost", ""] {
            assert!(!itch_host(host), "{host}");
        }
    }

    #[test]
    fn the_platform_is_the_channel_then_the_os() {
        let p = platform();
        let (channel, os) = p.rsplit_once('-').unwrap();
        assert!(clean(channel).is_some(), "{p}");
        assert_eq!(os, super::os());
    }
}
