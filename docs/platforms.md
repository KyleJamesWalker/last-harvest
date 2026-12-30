# Web, Android, iOS, muOS and desktop

This page covers the builds beyond the RG DS: the web game, the card editor, Android, iOS, muOS and the desktops. Each section lists its script, what it needs, and how the platform differs. The [game manual](guides/GAME_MANUAL.md) covers how each one plays.

## Web

```sh
scripts/web-game.sh --serve   # the game, in target/web-game, on http://127.0.0.1:8095
scripts/web-game.sh --zip     # also packs target/last-harvest-web.zip, for itch.io
scripts/mod-editor.sh --serve # the card editor, in target/mod-editor, on http://127.0.0.1:8094
scripts/mod-editor.sh --remote # the same, with the remote door on 8792; see docs/sprite-editor.md
scripts/pages.sh --serve      # the whole Pages site, in target/pages, on http://127.0.0.1:8093
```

Both pages build without the private art: the game with `--no-default-features`, and the card editor with `--no-default-features --features modding`. The `embed` (game) and `tileset` (editor) features must never reach a published build. CI fails either page if it builds the game crate with `embed`.

The web game is `crates/app/src/web.rs`. It fetches `game_data.pak` from the path in its page's `data-pak` attribute: beside it in the zip, or `../game_data.pak` on Pages.

- **Save:** the browser's local storage, in the `save.txt` format.
- **Mod packs:** the start overlay's Add mod keeps them in IndexedDB. On the same site, the game also lays the card editor's saved work over them as a mod named `card editor`. It reads that work from IndexedDB by the keys in `crates/pack/src/browser.rs`, and from local storage until the card editor has moved it.
- **Screens:** one by default, or two with `?screens=2`.
- **Not supported:** brightness, rumble, screenshots and the device sensors.

The card editor is the sprite editor's public build. It keeps the player's work and their own `game_data.pak` in IndexedDB. On its first start after an update from a release that kept work in local storage, it copies the work over, reads it back and only then removes the old copy; a start that is cut short leaves the old copy for the next one to finish. Without IndexedDB it keeps work, but no sounds, in local storage. Its sound conversion uses libvorbis, vendored in `crates/editor/web/vendor/` and fetched on the first conversion only. Its offline copy loads a new release first whenever it can.

The Pages site shares its origin, `<owner>.github.io`, with the account's other Pages projects. Any of their pages can read or clear the cards and the game's save, so publish nothing untrusted there.

The touch layout lives in `crates/game/src/touch.rs`. A new platform passes the window's size and its fingers in pixels to `Game::set_phone`, then draws `Frame::phone`. The touch controls draw from the `TOUCH_` sprites in `art.txt`.

## Android

`scripts/android.sh` builds `target/android/last-harvest.apk` for arm64 devices on Android 8.0 or newer. `--install` installs it with `adb`.

It needs:

- The Android SDK and NDK: `ANDROID_HOME` and `ANDROID_NDK_HOME`, or the newest under `~/Library/Android/sdk`.
- JDK 17: `JAVA_HOME`, or Homebrew's `openjdk@17`.
- `cargo install cargo-ndk` and `rustup target add aarch64-linux-android`.

The game is a NativeActivity library (`crates/app/src/android.rs`) with `game_data.pak` as an APK asset. A small `MainActivity` (`crates/app/android/java/`) adds the vibrator, a second screen and the game folder. The script builds without Gradle: `javac` and `d8` compile the activity, and `aapt2`, `zipalign` and `apksigner` package the APK. It signs with the local debug key, `~/.android/debug.keystore`, and makes one if missing. A release build signs with the release key instead. See [releasing](releasing.md).

- **Second screen:** when Android reports a presentation display, `MainActivity` shows the bottom screen there and passes its touches on. To try it, turn on Developer options > Simulate secondary displays, or run `adb shell settings put global overlay_display_devices 1024x768/240`. `adb shell input -d <display> tap X Y` touches it.
- **Game folder:** Settings > Game folder opens `ACTION_OPEN_DOCUMENT_TREE`, and `MainActivity` keeps the grant, so the game needs no storage permission. At start it copies the folder's `mods/`, `enemies/`, `players/`, `props/` and `maps/` into internal storage. Without a folder, the game reads `Android/data/<app>/files/data`.
- **Pads:** each gamepad is read by its device id and seated as on muOS, so split-screen works with one screen. `MainActivity.padIds` lists the attached pads once a second, so an unplugged pad gives up its seat at the title. A joined pad doesn't rumble; the device's vibrator follows player 1.
- **Logs:** `adb logcat -s last-harvest`. The save sits in internal storage.
- **Online:** as on the other builds; see [online](online.md#playing-online). `MainActivity` holds a Wi-Fi multicast lock while in the foreground, so a browser peer's mDNS address resolves on the same network and the game hears [LAN hosts' beacons](online.md#playing-on-one-network).

## iOS

`scripts/ios.sh` builds `Last Harvest.app` for iPhones and iPads on iOS 16 or newer, under `target/ios`. It needs Xcode, `brew install xcodegen` and `rustup target add aarch64-apple-ios`. No release carries it yet.

```sh
scripts/ios.sh                                   # unsigned, to check that it builds
LAST_HARVEST_TEAM=<team id> LAST_HARVEST_DEVICE=<name> scripts/ios.sh --install   # signed, on a connected device
```

The game is a static library (`crates/app/src/ios.rs`) behind the C functions in `crates/app/ios/Sources/LastHarvest.h`. The Swift app beside that header owns the window, the OpenGL ES 3 context, touches and gamepads, and calls them from the main thread. `game_data.pak` is a file in the app, the save is in Application Support, and screenshots are in the app's folder in Files.

`PrivacyInfo.xcprivacy` declares what the app collects and the system calls Apple wants a reason for. Change it with [the privacy policy](../PRIVACY.md) when either changes. A `store` build asks before it sends play stats.

## muOS

`scripts/muxapp.sh` builds `target/muos/LastHarvest.muxapp` for [muOS](https://muos.dev) on the 64-bit H700 Anbernics, such as the RG34XX-SP, RG35XX Plus and RG40XX. Run `scripts/sysroot.sh` once first.

- **Install:** copy the file to `ARCHIVE/` on either card and install it with Applications > Archive Manager. `--install` builds and unpacks it over SSH instead, to `MUOS_HOST` (default: the `muos` SSH alias). `--install-release <tag>` installs a published release instead of a build: it downloads the release's `.muxapp` and its shared `game_data.pak`, copies the pack into `data/` and writes the tag to `data/pak-version`, so the launcher skips its download.
- **Card:** the install goes over the `LastHarvest` already in `/mnt/sdcard/MUOS/application` (card 2) or `/mnt/mmc/MUOS/application` (card 1), keeping `save.txt`; card 2 wins when both hold one. On a fresh device it uses card 2 when one is mounted at `/mnt/sdcard`, else card 1. `MUOS_DIR` names the application folder instead.
- **Trying the install:** `--dry-run` prints the copies and the device script instead of running them. `MUOS_ROOT` points the device side at a local directory laid out like a device (`proc/mounts`, `mnt/...`, `tmp/`), with no SSH.
- **Libraries:** the binary (`crates/app/src/muos.rs`, the `muos` feature) uses the device's own SDL2 for a GLES 3 window, ALSA for sound, and muOS's SDL controller mapping. The script copies `libSDL2` from the device once. `MUOS_SDL` names a local copy instead.
- **Play:** one screen, no touch. L2 aims grenades. Rumble drives the motor that muOS's device config names (`board/rumble`).
- **Launcher:** `mux_launch.sh` sets up SDL, runs the CPU at full speed during play, and writes `log.txt` beside the game.
- **Performance:** on an RG34XX-SP (720x480), a run holds 60 FPS with 50 zombies on screen.

## Desktop

`cargo run -p last-harvest` builds the desktop game for macOS, Windows or Linux. It opens one resizable window and plays as on a phone. `LAST_HARVEST_WINDOWS=2` opens a window per screen instead, as on the device. `LAST_HARVEST_WINDOW` and `LAST_HARVEST_TOUCH` emulate a handheld's screen. See [environment variables](development.md#environment-variables). Online play works on all three, as does [hosting on one network](online.md#playing-on-one-network); see there for the macOS and Windows firewall prompts.

Sound opens on its own thread, so a stuck sound server never holds up the game. If it fails at launch or its output goes away, the game tries again after 1 second, then twice as long each time up to a minute. On x86_64 Linux it plays through PulseAudio, or PipeWire's stand-in for it, and falls back to ALSA; the log says why. This links no new library. A server refuses a client with no `~/.config/pulse/cookie`, which any PulseAudio program creates. Other Linux builds, the handhelds' among them, use ALSA alone. The muOS build opens its sound once, at launch.

Gamepads go through [gilrs](https://gitlab.com/gilrs-project/gilrs) on all three. On Linux it links libudev, which the RG DS build must not, so it sits behind the `gamepads` feature: `cargo run -p last-harvest --features gamepads` needs `libudev-dev`, and the Linux release packages build with it. The pad is read from `/dev/input/event*`, which desktop sessions open to the logged-in user. Under Steam Input, a pad that Steam lists in `SDL_GAMECONTROLLER_IGNORE_DEVICES` is skipped while Steam's virtual pad stands in for it. CI checks that the device build stays free of libudev. Face buttons are read by position. `PadFamily::mark` tags the right and bottom ones of an Xbox or PlayStation pad, here and in the web build, and `Game` turns the tags into the run's buttons or the menu's before anything is recorded or sent.

### Where files go

The game keeps the save (settings included), `replays/`, `screenshots/`, `crash.log`, unsent play stats and `data/` (mods, maps, cards and props) in one folder: the binary's, or on macOS the one holding the app. A store's install folder may be read-only or replaced on an update, so a store's launcher calls `user_folder::keep_files_in(user_folder::default_folder())` before `desktop::run`, and the same files go in the player's data folder:

| System | Folder |
|---|---|
| Linux | `$XDG_DATA_HOME/last-harvest`, or `~/.local/share/last-harvest` |
| Windows | `%LOCALAPPDATA%\Last Harvest` |
| macOS | `~/Library/Application Support/Last Harvest` |

Mods for a store build therefore go in `data/mods/` and maps in `data/maps/` under that folder. The `store` feature alone does not move anything.

Where several store accounts may share one computer user, the launcher also calls `user_folder::keep_player_in(<a folder for the account>)`. The save, `replays/`, `screenshots/` and unsent play stats then go there, while `data/` and `crash.log` stay in the shared folder. Logs and crash reports show that folder as `<player>`, since its name may identify the account.

When the store doesn't start, the launcher doesn't know the account and skips that call, so the save goes in the shared folder. The next time an account plays and its cloud copy has been read, the title asks once whether to copy that separate save's progress into the account's (`crates/app/src/separate.rs`). It names the account by `Platform::account_name`, and asks nothing without one. Copying merges as a cloud sync does and leaves the separate save alone. The answer is kept in `separate-seen.txt`, a copy of the progress asked about: in the account's folder after a no, so another account is still asked, and in the shared folder after a yes. The question returns only when the separate save holds other progress than that and the account would gain from it.

Two copies of a save merge into one whenever they meet, in a cloud sync or that question. Bests take the higher value and unlocks combine. Kills, nights, dawns and level breakers add up without counting a night twice: each save keeps its own share of them under a random id (`device=` and `share.` lines in `save.txt`), a merge takes the higher value of each share, and the total is their sum (`crates/game/src/shares.rs`). What was earned before shares has no known device, so it merges by the higher value.

A progress reset reaches every device that syncs. A device that still has progress when it meets the reset copy asks first, on the title: reset here too, or bring the progress back on all of them. It sends nothing to the cloud until that is answered.

A launcher that links other crates than the released builds calls `last_harvest_game::credit_crates` with its own list, laid out as `crates/game/credits/crates.txt`, before `desktop::run`. The Credits page then shows that list and says `THIRD_PARTY_LICENSES.txt` is in the install folder, so ship one there.
