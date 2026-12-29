//! Sets `LAST_HARVEST_BUILD`, the version the binary reports: `LAST_HARVEST_VERSION` from a release build, else
//! `dev` and the commit it was built from.

use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !text.is_empty()).then_some(text)
}

fn main() {
    println!("cargo:rerun-if-env-changed=LAST_HARVEST_VERSION");
    let version = match std::env::var("LAST_HARVEST_VERSION")
        .ok()
        .filter(|v| !v.is_empty())
    {
        Some(v) => v,
        None => {
            for file in ["HEAD", "packed-refs"]
                .into_iter()
                .map(String::from)
                .chain(git(&["symbolic-ref", "-q", "HEAD"]))
            {
                // A path that doesn't exist would rerun this on every build.
                if let Some(path) = git(&["rev-parse", "--git-path", &file])
                    .filter(|p| std::path::Path::new(p).exists())
                {
                    println!("cargo:rerun-if-changed={path}");
                }
            }
            git(&["rev-parse", "--short", "HEAD"])
                .map_or_else(|| "dev".to_string(), |sha| format!("dev-{sha}"))
        }
    };
    println!("cargo:rustc-env=LAST_HARVEST_BUILD={version}");
    window_icon();
    windows_icon();
    store_pak();
    pads();
}

/// Sets `cfg(pads)` where the desktop reads gamepads through gilrs: always on macOS and Windows, and on Linux only
/// with the `gamepads` feature.
fn pads() {
    println!("cargo::rustc-check-cfg=cfg(pads)");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let linux = os == "linux" && std::env::var_os("CARGO_FEATURE_GAMEPADS").is_some();
    if matches!(os.as_str(), "macos" | "windows") || linux {
        println!("cargo::rustc-cfg=pads");
    }
}

/// Points a store build at the `game_data.pak` it builds in: `LAST_HARVEST_STORE_PAK`, else the packer's
/// `target/game_data.pak`. An Android or iOS store build carries the pack as a file in the app instead.
/// `LAST_HARVEST_STORE_CONTENT` names a content pack to build in over it, which the game shares with its guests;
/// an empty file stands for none.
fn store_pak() {
    println!("cargo::rustc-check-cfg=cfg(store_content)");
    println!("cargo:rerun-if-env-changed=LAST_HARVEST_STORE_PAK");
    println!("cargo:rerun-if-env-changed=LAST_HARVEST_STORE_CONTENT");
    if std::env::var_os("CARGO_FEATURE_STORE").is_none()
        || matches!(
            std::env::var("CARGO_CFG_TARGET_OS").as_deref(),
            Ok("android" | "ios")
        )
    {
        return;
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = root.join(
        std::env::var_os("LAST_HARVEST_STORE_PAK").unwrap_or_else(|| "target/game_data.pak".into()),
    );
    let path = path.canonicalize().unwrap_or_else(|e| {
        panic!(
            "the store feature builds in {}: {e}. Build it first with `cargo run -p last-harvest-pack`.",
            path.display()
        )
    });
    println!("cargo:rerun-if-changed={}", path.display());
    println!(
        "cargo:rustc-env=LAST_HARVEST_BUNDLED_PAK={}",
        path.display()
    );
    let Some(content) = std::env::var_os("LAST_HARVEST_STORE_CONTENT").filter(|c| !c.is_empty())
    else {
        return;
    };
    let content = root.join(content);
    let content = content
        .canonicalize()
        .unwrap_or_else(|e| panic!("LAST_HARVEST_STORE_CONTENT: {}: {e}", content.display()));
    println!("cargo:rerun-if-changed={}", content.display());
    if std::fs::metadata(&content).is_ok_and(|m| m.len() == 0) {
        return;
    }
    println!(
        "cargo:rustc-env=LAST_HARVEST_BUNDLED_CONTENT={}",
        content.display()
    );
    println!("cargo::rustc-cfg=store_content");
}

/// Copies the window's icon to `OUT_DIR`, or a placeholder without the private art.
fn window_icon() {
    const ICONS: [&str; 2] = [
        "../../assets/private/icons/game-32.png",
        "../game/placeholder/icon_scarecrow.png",
    ];
    let icon = ICONS
        .into_iter()
        .find(|p| std::path::Path::new(p).exists())
        .expect("the repository has a placeholder icon");
    println!("cargo:rerun-if-changed=../../assets/private");
    println!("cargo:rerun-if-changed={icon}");
    let to = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("icon.png");
    std::fs::copy(icon, to).unwrap();
}

/// Builds the icon into a Windows binary; without the resource compiler, it goes without one.
fn windows_icon() {
    const ICO: &str = "../../assets/private/icons/game.ico";
    println!("cargo:rerun-if-changed={ICO}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon(ICO);
    if let Err(e) = res.compile() {
        println!("cargo:warning=no icon in the Windows binary: {e}");
    }
}
