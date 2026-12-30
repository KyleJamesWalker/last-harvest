# Development

This page covers setup, the build, the tests and the checks a pull request must pass. It also lists the workspace layout and every environment variable. Platform builds have their own pages: [device](device.md), [web, Android, iOS and muOS](platforms.md), and [releasing](releasing.md).

## Requirements

- Rust 1.100.1, pinned in `rust-toolchain.toml`; rustup installs it, with clippy and rustfmt, on the first `cargo` command.
- For the device build: the `aarch64-unknown-linux-gnu` target, [cargo-zigbuild](https://github.com/rust-cross/cargo-zigbuild) 0.24 or later and [Zig](https://ziglang.org).
- For the web builds: the `wasm32-unknown-unknown` target and `wasm-bindgen-cli` at the version in `Cargo.lock`. The web scripts stop with the install command when the version differs.

## Setup

The game builds from this repository alone, with a plain shape in the game's colors for each sprite and synthesized sounds. The real art is in `assets/private/`, a submodule of a private repository. It also holds the icons, recorded sounds, and the cards, props, maps and mods that the deploy scripts copy to the device.

With access to the private repository, fetch the art:

```sh
git submodule update --init
```

For the device build, also run:

```sh
scripts/sysroot.sh   # copies the device's libasound into .sysroot/ for linking
```

## Build and run

```sh
cargo run -p last-harvest       # the game, in one desktop window
cargo run -p last-harvest-pack  # builds target/game_data.pak
cargo run -p sprite-editor      # the sprite editor; see sprite-editor.md
```

The default `embed` feature builds the game data into the binary. The binary still reads a pack when one is present. A build with `--no-default-features` reads its data only from `data/game_data.pak` beside the binary. If that pack is missing or built for a different atlas, the game starts with no sprites. The title then names the release whose pack to copy, and the log says why.

The `store` feature, for store builds, builds `game_data.pak` into the binary and turns off every download from GitHub releases. Build the pack first; the binary reads it from `target/game_data.pak`, or from `LAST_HARVEST_STORE_PAK` at build time. `LAST_HARVEST_STORE_CONTENT` names a second pack to build in at build time: content laid over the first, which the game [shares with guests](online.md#content-a-host-shares) when it hosts. An empty file stands for no content. On Android, the APK's `game_data.pak` asset is the pack, so build the APK without `LAST_HARVEST_NO_PAK`. The feature never builds for the web.

```sh
cargo run -p last-harvest-pack
cargo build --release -p last-harvest --no-default-features --features store
LAST_HARVEST_FEATURES=store scripts/android.sh
```

`game_data.pak` is a ZIP of the sprite atlas, sounds, font and data tables. Its `manifest.toml` names its atlas and its release: `LAST_HARVEST_VERSION` at the packer's build time, or `dev`. The binary reports its own release, or `dev-<commit>`, with `--version`, at the top of `log.txt`, and on the Stats page.

On a desktop, `LAST_HARVEST_WINDOWS=2` opens one window per screen, as on the device. The mouse is then a finger on the bottom window.

### Split-screen co-op

At the title or on Play's page, Start on a second pad joins it as P2, and again leaves; the title names who joined. Each seated player picks their card on Play's page with their own Left and Right. A run then starts with one player and one view per seat, up to four. Split-screen runs on desktop, web and muOS only, never on a touch screen, a phone or the two-screen handhelds.

Two views sit side by side in a wide or square window and stack in a tall one; three or four share a 2x2 grid, with the fourth cell black for three. The 3D view fills each view at its own aspect, and the HUD keeps to the view's edges. Each player has their own pad, view, corner map, L1 map, kit and cards. XP is shared: a level-up pauses everyone, deals each player three cards from their own kit and resumes once all have picked; banishes, rerolls and favors are each player's own. Start pauses everyone, and only the player who paused works the menu, its Settings, whose changes apply to everyone, and photo mode, which shows in their view only. Each pad rumbles for its own player: through gilrs on Windows and on Linux with the `gamepads` feature (macOS pads have no force feedback in gilrs), the gamepad's vibration actuator in the browser, and SDL rumble for a joined pad on muOS, where player 1 keeps the device's motor. Hit-stop never freezes the shared night, and grenade aiming never slows it. A player who turns while others stand leads the dead: a gold-lit leader zombie rises from their body with a swarm around it, their pad steers it (X calls the dead near it into the swarm), and its bites are its only harm. Its swarm drops nothing and counts no kills. Once the leader falls, the player has 15 s to pick, on their map, where the next one rises, at least 10 tiles from the living, or it rises where a horde's leader would (`[leader]` in `tuning.txt`). The end screen adds how long each led and how many bites their swarm landed. The save records the run as one night, with player 1's build and damage.

Without a second pad, `LAST_HARVEST_SPLIT=2` (up to `4`) shows at least that many views, and `LAST_HARVEST_BOTS` players fill the views past the seated ones. The web game takes `?split=2` instead.

```sh
LAST_HARVEST_SPLIT=2 LAST_HARVEST_BOTS=1 LAST_HARVEST_WINDOW=1280x720 LAST_HARVEST_START=harvest cargo run -p last-harvest
```

## Test and check

Run these before every commit. CI runs the same checks with `-D warnings`.

```sh
cargo fmt --all                          # CI runs cargo fmt --all --check
cargo clippy --workspace --all-targets   # zero warnings
cargo test --workspace
```

| Check | When to run it |
|---|---|
| `cargo deny check advisories` | Before a dependency change. Allow an advisory only in `deny.toml`, with its reason. |
| `uv run tools/sound-mcp/server.py` | An MCP server for the editors' Sounds pages, through the remote door. See its README. |
| `python3 tools/csp.py` | After editing an inline `<script>` in a web page. Each page's Content-Security-Policy allows its inline script by hash. |
| `python3 tools/manual_items.py` | After changing `powerups.txt` or `enemies.txt`. It fills the manual's weapon, passive and zombie tables. |
| `shellcheck --severity=error scripts/*.sh assets/LastHarvest.sh` | After editing a shell script. |
| `python3 tools/third_party.py --credits` | After adding, removing or updating a dependency. It rewrites `crates/game/credits/crates.txt`, the crate list on the Credits screen. |

Some tests guard the data and the art:

- `the_games_own_data_must_be_whole_and_name_its_sprites` fails on any bad entry in a `crates/game/*.txt` file and names the line.
- A palette test fails on any drawing or coat color that `crates/game/palette.txt` does not list.
- A test that calls `data::install` belongs in `crates/game/tests/` or `crates/app/tests/`, because each process installs the data once.
- A credits test fails when a sound in `crates/game/credits/assets.txt` has no row in the Sources table of `assets/private/README.md`, or a row's author and license differ from its credit. Add the row there first, then the credit.

## DPS sandbox

`last-harvest-sandbox` plays whole nights headless, with no renderer or audio, to put numbers behind a balance change in `powerups.txt`. Each night runs the normal spawn schedule, enemy mix and zombie cap on a generated farm, from a fixed seed. By default a scripted player walks a circle or a figure eight, turns round on a schedule, lobs a grenade straight ahead on a timer and takes no level-up card. It never aims. The build is forced from the command line, and the player is undying unless `--mortal` is given.

Options make the player closer to a real one. The defaults replay older CSVs exactly.

| Option | The player |
|---|---|
| `--walk corner` | Walks to the farm's nearest corner, turns round to face out and stands there, the way a corner camper plays. It stands wherever it got to after 60 s. |
| `--walk avoid` | Never stops walking, and turns toward the open way that leads least toward the zombies the map shows: each where the view ahead last saw it, fading as it's forgotten. It uses only the move and turn buttons and what the map shows, would rather veer than turn back, and never turns round on a schedule. Fair to weapons that hit behind or around the player. |
| `--pick random` | Takes one of the three level-up cards at random, from the game's own draw. |
| `--pick held` | Takes a card for a powerup it holds, rare first. With none on offer it rerolls, then banishes, while the run allows, then takes a new one. It favors a held weapon from `favor_level`. |
| `--pick first:a+b+c` | Takes the first powerup on the list that's on offer, rerolling once for one, else picks as `held`. |
| `--locked` | With a pick, offers only what a new player has unlocked; otherwise every powerup can come up. |
| `--unlocked N` | With a pick, plays a save with N powerups unlocked: the start ones, then the locked ones in book order, weapons and passives opened in step. The least N is `--locked` and the most every powerup. |
| `--no-throw` | Lobs no grenades, the same as `--throw-every 0`. The 12 s default flatters blast passives. |
| `--secs S` | Past 600 the night goes on after dawn, the Harvester awake and the dead growing stronger. A walker that happens home ends its night there. |
| `--net-sim SPEC` | Plays each seed online instead: a second, scripted player is a client behind a simulated link (`loss=0.1,lat=80,jitter=20`, in ms, any left out), its input crossing to the host and snapshots crossing back. Prints bytes a second each way and how far the client's picture strays from the host's, in pixels. With `--players 3` or `4`, the extra players are bots on the host. |
| `--replay FILE` | Plays a recorded night again instead. See [Replays](#replays). |
| `--players N` | 1 to 4 players, each walking the same script from its own spot by the spawn and carrying the build. A mortal night ends once all have fallen; a fallen player leads the dead at the nearest living one until then. The table adds a line per player (kills, useful damage, hearts, falls) and the first fall of any; the weapon lines are the first player's. |

With a pick, the forced build is the starting kit and cards add to it; `--json` records each night's final build and the cards taken, with the time of each, the held and new cards each level-up showed, and the rerolls and banishes spent. It also records the zombie cap and when the field first reached it, each player's falls, kills and time leading the dead, and per minute the zombies on the field (mean and most at once), the most shots in flight and effects at once, and the players still standing: the counts that weigh on the frame rate. The CSV's first line is a `#` comment with the settings it ran under; `--diff` and `report.py` skip it.

```sh
cargo build --release -p last-harvest --bin last-harvest-sandbox
target/release/last-harvest-sandbox                              # each weapon alone at levels 1 to top and its breaker, 3 seeds each
target/release/last-harvest-sandbox --weapons pistol,knife --seeds 5 --csv before.csv
target/release/last-harvest-sandbox pistol:top,hollow_points:3 scarecrow:break --mortal --difficulty hard
target/release/last-harvest-sandbox --diff before.csv after.csv  # what a data change did, by build and weapon
target/release/last-harvest-sandbox --mods my_mods/              # with mod packs laid over the data; --pak for another base pack
```

A night takes about a second and a half on one core, and nights run on every core. `--help` lists every option.

The table and the CSV give, per build and per weapon in it, mean over seeds:

| Column | Meaning |
|---|---|
| `kills`, `k/min` | Kills, with their spread over seeds. Per weapon, its killing blows. The headline number. |
| `useful`, `raw`, `over` | Damage capped at each zombie's remaining health, damage as dealt, and the share lost to overkill. |
| `dps`, `raw dps` | Useful and raw damage a second the weapon was held. |
| `hearts`, `lvl5`, `lvl` | Hearts picked up, and the level at minute 5 and at the end. The CSV has kills, hearts and level by minute. |
| `fell` | Nights where the player fell, and when on average. An undying player stands back up and plays on. |
| `survival`, `censored` | CSV only. The mean time to the first fall, a night that never fell counting as its whole length, and how many never fell. Treat those nights as censored at the night's length, not as a time: a build that never falls could have lasted longer. `fell_at` averages only the nights that fell. |
| `cap`, `ceil` | The share of the night at the zombie cap, and whether the build hit the kill-rate ceiling: under 2% of the night at the cap and kills at least 90% of the zombies that rose, as means over seeds, so the spawn rate, not the build, held its kills back. |

`grenades` covers grenades and barrels. `--json` writes every night played.

### Replays

The game records every night it plays or hosts: the night's setup, each tick's input that changed and a checksum of where every player and zombie stood. It writes the replay, gzipped, when the night ends, is left, or the game closes, into `replays/` beside `save.txt`, and keeps the last 10 as `night-<unix seconds>-<n>.lhr`. A won night's replay also keeps its highlights after the checksums, for jumping between them. A 12-minute night is about 30 to 80 KB. An online client records nothing; the host's replay holds every seat's input as the host played it. The web game keeps its last 5 in the browser's local storage instead, and Android keeps its 10 in the app's internal storage. Stats > Replays plays one back in the game; see the [manual](guides/GAME_MANUAL.md#menus-and-settings).

The viewer steps back by copying the whole night in memory: every 600 ticks played (about 0.3 to 0.5 MB each), and every 20 ticks near where it is (32 kept). A step back restores the nearest copy and plays on silently from there.

The sandbox plays a replay again headless and checks it tick by tick. It prints the header, then `match`, or the first tick that drifted and the first checkpoint that differs, and exits 1. `--watch dogs` also counts what each player's dogs spent the night doing. `--record` writes a sandbox night as a replay.

```sh
target/release/last-harvest-sandbox --replay night-1795237918-00.lhr --watch dogs
target/release/last-harvest-sandbox pistol:3,dog:3 --seed 7 --pick held --walk avoid --record dog.lhr
```

A replay made with [extra content](online.md#content-a-host-shares) names it, and a game without that content refuses it. A replay plays exactly only with the same build and data: its header names the game's version, a fingerprint of the data and of the ground the game's own props block, the pack, the mods and the device, and the sandbox flags any that differ here. The device may differ: a night recorded on the Mac replays on the RG DS, muOS, Windows or the web build. That holds only while the game crate's float functions come from `crates/game/src/fmath.rs` (the pure-Rust `libm`) rather than std's `sin`, `cos`, `atan2` or `powi`, which call each platform's own libm and round differently; `crates/game/clippy.toml` makes CI refuse them outside the drawing-only modules. `sqrt`, `rem_euclid`, `to_radians` and arithmetic are exact everywhere and stay on std. A change that moves the simulation's results bumps `replay::FORMAT`, so older replays say so instead of drifting. A change only to how a replay is written bumps it too, and `Replay::read` keeps reading the format before it (`OLDEST`). Pull replays from a handheld over SSH:

```sh
scp 'root@anbernic.local:/userdata/last-harvest/replays/*.lhr' .          # RG DS, deploy.sh
scp 'root@anbernic.local:/mnt/sdcard/PORTS/last-harvest/replays/*.lhr' .  # RG DS, install.sh
scp 'muos:/mnt/sdcard/MUOS/application/LastHarvest/replays/*.lhr' .       # muOS, card 2; /mnt/mmc for card 1
```

#### Export a replay as an MP4

The desktop binary renders a replay offscreen, one tick per frame at 60 fps, and pipes the raw frames to `ffmpeg` on the `PATH` (or `LAST_HARVEST_FFMPEG`), which encodes H.264. The sound is rendered offline beside it, so the export is the same on every run, then muxed in as AAC. Without ffmpeg it stops before rendering and says so. It opens a hidden GL window, so a headless Linux machine needs `xvfb-run`. Rendering runs as fast as the GPU and encoder allow; under Xvfb's software GL, 1080p runs at about a fifth of real time.

```sh
target/release/last-harvest --export-replay night-1795237918-00.lhr --out night.mp4
target/release/last-harvest --export-replay night.lhr --out both.mp4 --screens both --size 1024x1536 --from 60 --to 90
xvfb-run -a target/release/last-harvest --export-replay night.lhr --out night.mp4 --no-audio
```

`--size` is the whole video, each side even (default 1920x1080; 1024x1536 with `--screens both`, the top screen over the bottom). The 3D scene widens to fill it and the HUD keeps its proportions. `--from` and `--to` take seconds into the night, `--player N` follows another player's view, and `--export-replay` alone lists every option. The video shows the night without the replay viewer's controls or banner.

### Balance matrix

`tools/matrix/run.py` runs the sandbox over every weapon alone, every pair, every weapon with every passive, every set of three, and a few thousand random full builds, about 22,000 nights, roughly an hour on a 14-core Mac. `tools/matrix/report.py` turns the CSVs into one page with level curves, pair and passive heatmaps, and a fitted effect for each powerup and each pair.

```sh
tools/matrix/run.py                     # every tier into target/matrix; a finished tier is kept
tools/matrix/run.py t1 t2 --random 1000 # some tiers, and a smaller random tier
tools/matrix/run.py t1 --player avoid,held,nothrow   # the player's options for every tier, into target/matrix/avoid-held-nothrow
uv run --no-project --with numpy tools/matrix/report.py --findings notes.html   # target/matrix/report.html
```

`--player` takes a walk (`circle`, `eight`, `avoid`, `corner`), a pick (`none`, `random`, `held`, `first:a+b`), `nothrow`, `locked` and `mortal`; the report lists each tier's settings under "How it was run". An undying player's kills after its first fall come from standing in a full field it can't die in, and favor area and melee weapons; with `mortal` each night ends at the first fall, so kills stop there, survival is unchanged and the matrix runs several times faster.

Under the normal rules most builds kill nearly every zombie that rises by level 8, so kills tie. The pressure tiers lay `tools/matrix/pressure/tuning.txt` over the data (spawns up to 25/s, a cap of 600) to lift that ceiling; they need the `[spawn]` section of `tuning.txt` and are skipped without it. Survival, the time of the undying player's first fall, separates builds that still tie on kills.

## Continuous integration

| Workflow | Runs on | What it does |
|---|---|---|
| `ci.yml` | Every pull request and push to `main` | Clippy, the tests, the Windows, muOS and wasm builds, the check that neither wasm build holds the private art, `manual_items.py --check`, `csp.py --check`, `third_party.py --credits --check` and shellcheck |
| `audit.yml` | Every pull request, push to `main`, and each Monday | `cargo deny check advisories` against `Cargo.lock` |
| `build.yml` | Called by `release.yml`, and on pull requests that touch the build | The Android, muOS and desktop packages |
| `release.yml` | A published GitHub release | Every package, GitHub Pages and itch.io. See [releasing](releasing.md). |

CI reads the private submodule with the `ASSETS_DEPLOY_KEY` secret. A pull request from a fork has no access to the secret, so it skips the Rust steps.

## Layout

| Path | Contents |
|---|---|
| `crates/game` | Scenes, rules, input model, save format and data tables. No platform code. The loop is `App::tick` (app), then `Game::update`, then `Harvest::update`. |
| `crates/game/*.txt` | The data files: the game's rules, and its words in each language in `strings.txt`. Code asks for words by key with `strings::tr` and `trf`; a test fails on a key missing from any language. See [modding](modding.md#data-files). |
| `crates/game/art.txt` | The sprite catalog: each sprite's name, placeholder and stand. `build.rs` packs the private art, or the placeholders without it, into one texture. |
| `crates/game/placeholder` | Original placeholder art, such as the upgrade icons. A sprite saved in the editor replaces its placeholder. |
| `crates/render` | The OpenGL renderer: GL 3.3 on macOS, GLES 3.0 on the device. |
| `crates/app` | The device, desktop, Android, muOS and web binaries: windows, input, audio, saves, crash log and debug mode. |
| `crates/editor` | The sprite editor and the card editor (`web/`). |
| `crates/sprite-server` | Serves the sprite editor to an iPad on the local network. |
| `crates/pack` | Reads and writes data packs. Its binary builds `game_data.pak` and mod packs. |
| `crates/sound` | Decodes, edits, measures and encodes sounds for the editors' Sounds pages: recipes, takes and auditions. |
| `crates/net` | WebRTC peers in a matchbox signaling room, each with a reliable and an unreliable channel. Native and browser builds. Nothing uses it yet. |
| `crates/lobby` | The online co-op lobby: room codes, the join handshake, ready-up, start and drop-in. No transport of its own. See [online](online.md). |
| `crates/platform` | The hooks a store or console plugs into: achievements, cloud saves, metrics, the store overlay, input glyphs, the daily leaderboard and the packs players share. The public build's backend does nothing but send play stats when the build names a metrics Worker (`crates/app/src/sink.rs`, with the channel from `crates/app/src/channel.rs`); a recording backend lets tests check the calls. The metrics events, their outbox and the crash reports are in `crates/app/src/metrics.rs`. Another crate runs the desktop game with its own backend through `last_harvest::desktop::run`. |
| `crates/relay` | `last-harvest-relay`: signaling and TURN credentials for online co-op. Native only. See [online](online.md). |
| `deploy` | The relay's Dockerfile and a compose file with Caddy and coturn. Not deployed. |
| `scripts` | Build, deploy, install, debug, capture, web and Pages scripts. |
| `tools` | Python checks and generators for the manual, the CSP hashes and the third-party licenses. |
| `assets` | The font, the launchers, the data folder README and the Pages site. |
| `assets/private` | The private submodule: the art, icons, sounds, and test cards, props, maps and mods. |

## Try a pack

`last-harvest --try FOLDER` plays a night on one pack, away from the player's files. The mod editor's Play pack runs it.

| In the folder | Holds |
|---|---|
| `mods/` | The pack to lay over the game's data |
| `save.txt` | The night to start, as save lines: `map=<id>` and `player=<id>`, each optional |
| `problems.txt` | Written by the game once the data has loaded: a line for each thing it left out, or nothing |

The game takes only the settings from the player's save, opens everything, sends nothing to the store or as play stats, and writes only in the folder. It exits with 1, before it opens a window, when the pack or `game_data.pak` can't be used. In a browser, the game's page opened with `?try` does the same with the pack the card editor left in IndexedDB.

## Environment variables

### Game

| Variable | Effect |
|---|---|
| `LAST_HARVEST_START` | Opens a [debug scene](device.md#debug-scenes) at launch. |
| `LAST_HARVEST_RANGE` | The weapon the `range` scene holds: `id` or `id:level`, such as `rifle:3`. It can also name a file with a `level N` line and a `powerups.txt` section. An editor's Try it writes that file. |
| `LAST_HARVEST_DEBUG` | Turns on the debug command pipe. |
| `LAST_HARVEST_PIPE` | The debug command pipe. Default: `/tmp/last-harvest.ctl`. |
| `LAST_HARVEST_LOG_INPUT` | Logs every gamepad event. |
| `LAST_HARVEST_WINDOW` | The desktop window's size, such as `720x720`, to try a handheld's screen. Unset under gamescope (Steam Deck Gaming Mode), the window fills the screen. |
| `LAST_HARVEST_WINDOWS` | `2`: one window per screen, top above bottom. |
| `LAST_HARVEST_SPLIT` | `2` to `4`: every run shows at least that many split-screen views, `LAST_HARVEST_BOTS` players in those past the seated ones. See [Split-screen co-op](#split-screen-co-op). |
| `LAST_HARVEST_TOUCH` | `off`: the desktop window plays without touch, as on muOS. |
| `LAST_HARVEST_TOP` | The output for the top screen, such as `DSI-2`. |
| `LAST_HARVEST_SAVE` | The save file. `replays/` and `screenshots/` go in its folder; `crash.log` stays beside the binary. A store's launcher moves [all of them](platforms.md#where-files-go). |
| `LAST_HARVEST_FFMPEG` | The `ffmpeg` that `--export-replay` runs. Default: `ffmpeg` on the `PATH`. |
| `LAST_HARVEST_PAK` | The data pack. Default: `data/game_data.pak` beside the binary. |
| `LAST_HARVEST_CONTENT` | A pack of extra content to play with and [share as a host](online.md#content-a-host-shares). Native builds only. |
| `LAST_HARVEST_SOUNDS` | A folder of recorded sounds, over the pack's. Without a pack, the default is `sounds` beside the binary, then `assets/private/sounds`. |
| `LAST_HARVEST_ENEMIES` | Enemy cards. Default: `data/enemies` beside the binary. |
| `LAST_HARVEST_PLAYERS` | Player cards. Default: `data/players`. |
| `LAST_HARVEST_PROPS` | Props. Default: `data/props`. |
| `LAST_HARVEST_MAPS` | Maps. Default: `data/maps`. |
| `LAST_HARVEST_FARMS` | Farms a player card picks: `<id>.txt` and `<id>.ground.txt`. Default: `data/farms`. |
| `LAST_HARVEST_MODS` | Mod packs. Default: `data/mods`. |
| `LAST_HARVEST_ADS` | `free` or `bought`: tries the game as on a platform with ads, before or after the player pays to remove them. A stand-in for an ad stops the game for two seconds. The numbers are in `tuning.txt`, `[offers]`. |
| `LAST_HARVEST_ITEMS` | A folder of [packs left unzipped](modding.md#packs-from-a-store), each in a folder named by a number, as a store keeps the ones a player subscribed to. |
| `LAST_HARVEST_UNLOCK_ALL` | Offers every powerup and opens every player, whatever the save has unlocked. |
| `LAST_HARVEST_KIT` | Starts every run with these powerups, as comma-separated `id` or `id:level`, such as `scythe:3,crows,dog`. |
| `LAST_HARVEST_CLOCK` | Starts every night this many seconds in, such as `590` to try dawn. |
| `LAST_HARVEST_GRENADES` | `endless`: grenades are never spent. |
| `LAST_HARVEST_BOTS` | 1 to 3: scripted co-op teammates start every run beside you, each in another player card's look when there is one. They play by the online bots' teammate rules ([Online](online.md)): keep with the group, fight what's on a teammate, leave a health drop to whoever needs it more, lob grenades into crowds, take their own level-up cards and wait for you at dawn. Turned, they steer their leader at the nearest living player and rise again as soon as they may. |

### Build, editor and scripts

| Variable | Effect |
|---|---|
| `LAST_HARVEST_VERSION` | At build time, the release that the binary and `game_data.pak` report. |
| `LAST_HARVEST_METRICS_URL` | At build time, the metrics Worker the free build sends play stats to, such as `https://last-harvest-metrics.<account>.workers.dev`. Unset, the build sends nothing. See [releasing](releasing.md#play-stats). |
| `LAST_HARVEST_METRICS_KEY` | At build time, the key the Worker checks in `x-metrics-key`, when it has one. |
| `LAST_HARVEST_CHANNEL` | At build time, where this copy is published: `site`, `itch`, `github`, `steam` or `android`. Default: `dev`. |
| `LAST_HARVEST_STORE_PAK` | At build time, the `game_data.pak` a `store` build carries, relative to the workspace. Default: `target/game_data.pak`. |
| `LAST_HARVEST_FEATURES` | Cargo features `scripts/android.sh` and `scripts/ios.sh` add, such as `store`. |
| `LAST_HARVEST_TEAM`, `LAST_HARVEST_DEVICE`, `LAST_HARVEST_BUILD_NUMBER` | For `scripts/ios.sh`: the Apple developer team that signs, the device `--install` uses, and the app's build number. |
| `LAST_HARVEST_NO_PAK` | `1`: `scripts/android.sh` leaves `game_data.pak` out of the APK, which then fetches the release's pack on first run. Release builds set it. |
| `LAST_HARVEST_SPRITES` | Where the sprite editor saves. Default: `assets/private/sprites`. |
| `LAST_HARVEST_CATALOG` | The sprite catalog the native sprite editor writes stands to. Default: `crates/game/art.txt`. |
| `SPRITE_EDITOR_OPEN` | The sprite the editor opens at launch. |
| `SPRITE_SERVER_PORT` | The sprite server's port. Default: `8080`. |
| `RGDS_HOST` | The device's SSH target. Default: `root@anbernic.local`. |
| `MUOS_HOST` | The muOS device's SSH target. Default: the `muos` SSH alias. |
| `CAPTURE`, `POWERLOG`, `DEBUG`, `TIMEOUT` | Options for `scripts/deploy.sh`. See [device](device.md#deploy). |
| `LAST_HARVEST_API`, `LAST_HARVEST_DOWNLOADS`, `LAST_HARVEST_PLATFORM` | Point the launcher at another release source or platform, for testing. See [releasing](releasing.md#the-launcher). |

### Network tests

Native `last-harvest-net` peers read these.

| Variable | Effect |
|---|---|
| `LAST_HARVEST_NET_LAG_MS` | Delays each unreliable packet this long. |
| `LAST_HARVEST_NET_LOSS` | Drops this percentage of unreliable packets. |
| `LAST_HARVEST_NET_TEST_RESTART_MS` | The offering peer restarts ICE this long after it connects, once. |
| `LAST_HARVEST_NET_TEST_DROP_SIGNAL_MS` | Drops the signaling connection without a close this long after it opens, once. |
| `LAST_HARVEST_NET_TURN_URL`, `_USERNAME`, `_CREDENTIAL` | The `echo_peer` example connects through this TURN relay only. |

The relay's own settings (`LAST_HARVEST_RELAY_*`) are in [online](online.md#relay-settings).
