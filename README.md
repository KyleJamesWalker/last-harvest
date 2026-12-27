# Last Harvest

Last Harvest is a zombie survivors-like for the ANBERNIC RG DS Plus, a dual-screen Linux handheld. It also runs in a browser, on Android, on muOS handhelds, and on macOS, Windows and Linux. You hold a farm through one night while your weapons fire on their own, then run home at dawn. Players add their own zombies, looks, props, maps and mod packs without the source.

## Play

- **Download:** every [release](https://github.com/KyleJamesWalker/last-harvest/releases/latest) has a package for each platform and one shared `game_data.pak`. The RG DS, muOS and Android builds fetch the pack on first run. On a desktop, copy it into the `data` folder.
- **Browser:** [play the game](https://kylejameswalker.github.io/last-harvest/play/) or [open the card editor](https://kylejameswalker.github.io/last-harvest/editor/) to make cards, props and maps.
- **Learn:** the [game manual](docs/guides/GAME_MANUAL.md) covers controls, the night, powerups, photo mode and the card editor.

## Play stats

The free builds send anonymous play stats, on by default: play time (rounded to the minute), launch count, where the copy came from, how nights end, and crash reports. No account, lasting ID or IP address. The first launch says so, with a checkbox to turn them off; **Settings** turns them off at any time. The [privacy policy](PRIVACY.md) lists every field.

## Develop

The game is Rust, built on the [twinbit-ds](https://github.com/KyleJamesWalker/twinbit-ds) template. It builds and runs from this repository alone, with plain shapes in place of the art. See [development](docs/development.md) to set it up.

| Page | Covers |
|---|---|
| [Development](docs/development.md) | Setup, build, tests, CI checks, layout and environment variables |
| [Device](docs/device.md) | Deploy, debug mode, capture and hardware notes for the RG DS |
| [Platforms](docs/platforms.md) | The web, Android, muOS and desktop builds |
| [Modding](docs/modding.md) | Card, prop, map, mod pack, sound and data file formats |
| [Sprite editor](docs/sprite-editor.md) | The developer pixel editor, on a Mac or an iPad |
| [Releasing](docs/releasing.md) | Releases, GitHub Pages, itch.io and the launcher |

## Thanks

Last Harvest was inspired by the [Zombie Apocalypse Tileset](https://ittaimanero.itch.io/zombie-apocalypse-tileset) by Ittai Manero. The game began with that art, and would not exist without it.

## License

The code is under the [MIT License](LICENSE).

The game's art is not under that license. It lives in the private `assets/private` submodule, and may not be reused or redistributed. Published binaries and web pages never build it in, and read it from `game_data.pak` at run time. Without access to the submodule, the game builds with placeholder shapes.

The fonts are Atkinson Hyperlegible and Jersey 15, under the SIL Open Font License in `assets/fonts/OFL.txt`.
