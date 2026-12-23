//! Opens a store page in the player's browser, where the device has one.

/// The page of app number `app`: the only addresses this game ever opens.
fn steam_page(app: u32) -> String {
    format!("https://store.steampowered.com/app/{app}/")
}

/// Whether a page can open: not on a handheld, in Steam's Gaming Mode, or on Android yet.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn can_open() -> bool {
    true
}

#[cfg(target_os = "linux")]
pub fn can_open() -> bool {
    static CAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CAN.get_or_init(|| {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d != "gamescope");
        let path = std::env::var_os("PATH").unwrap_or_default();
        desktop && std::env::split_paths(&path).any(|d| d.join("xdg-open").is_file())
    })
}

/// A browser opens a page only just after a key or a click, and a pad's button is neither.
#[cfg(target_arch = "wasm32")]
pub fn can_open() -> bool {
    last_harvest_game::pad::active() == last_harvest_game::PadFamily::Keyboard
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "windows",
    target_os = "linux",
    target_arch = "wasm32"
)))]
pub fn can_open() -> bool {
    false
}

#[cfg(target_arch = "wasm32")]
pub fn open_steam_page(app: u32) {
    if let Some(w) = web_sys::window() {
        w.open_with_url_and_target_and_features(&steam_page(app), "_blank", "noopener")
            .ok();
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn open_steam_page(app: u32) {
    let (program, first): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("open", &[])
    } else if cfg!(windows) {
        ("rundll32", &["url.dll,FileProtocolHandler"])
    } else {
        ("xdg-open", &[])
    };
    let started = std::process::Command::new(program)
        .args(first)
        .arg(steam_page(app))
        .spawn();
    match started {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait().ok());
        }
        Err(e) => crate::log!("links: {program}: {e}"),
    }
}
