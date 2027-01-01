# Modding reference

This page specifies every file a player or modder can add: cards, props, maps, mod packs, sounds and the data files. The [game manual](guides/GAME_MANUAL.md#make-your-own) shows where the files go and how to make them in the card editor. Distances are in pixels, a tile is 16 pixels, and times are in seconds.

The game reads these files at start and skips any file that cannot load. The title screen shows the first reason, and the log lists them all.

## The packer

`last-harvest-pack` makes and checks cards, props and mod packs from the command line.

```sh
cargo run -p last-harvest-pack -- card sheet.png ghoul.txt ghoul.enemy.png     # an enemy card
cargo run -p last-harvest-pack -- player sheet.png jo.txt jo.player.png        # a player card
cargo run -p last-harvest-pack -- prop sheet.png tank.txt rusty_tank.prop.png  # a prop
cargo run -p last-harvest-pack -- mod <folder> ghoul.pak                       # a mod pack from a folder
cargo run -p last-harvest-pack -- lay game_data.pak <folder> out.pak            # game_data.pak with a folder laid over it
cargo run -p last-harvest-pack -- show ghoul.enemy.png                         # a card's frames, text and spawn mix
cargo run -p last-harvest-pack -- show ghoul.pak                               # a pack's files, and whether the game takes it
cargo run -p last-harvest-pack -- show old_farm.map.txt                        # whether a map reads, or its first mistake
```

`card`, `player` and `prop` take an optional last argument for the [detail](#detail): `0.5`, `1`, `2` or `4`. Without one the sheet is at `0.5`. The packer refuses a mod pack whose tables the game would refuse. `lay` takes a mod pack's folder, writes a whole base pack that needs no mod beside it, and also refuses a file the game reads nothing from.

## Enemy cards

An enemy card, `<id>.enemy.png`, adds a kind of zombie or replaces the kind with the same id. A new kind goes just before the last kind in `enemies.txt`.

The image holds the frames in rows. Every frame is the same size, up to 64 game pixels a side, and the sheet is as wide as its longest row.

| Row | Frames |
|---|---|
| 1 to 3 | Walking front, side and back. As many frames as the `walk` line says, 1 to 8, or 3 without one. |
| 4 | A flash frame for each facing |
| 5 | A hurt frame for each facing |
| 6, optional | A dead frame for each facing. An uncompressed `last-harvest-rows` text chunk of `6` marks it. |
| 7 to 9, optional | Attacking front, side and back. As many frames as the `attack` line says, 1 to 8. The sheet then has all nine rows, the dead row clear if unused, and a `last-harvest-rows` chunk of `9`. |
| Under those, with `depth tops` or `tops+sides` | A [Top strip](#depth-and-outline) for each row, one under another at the left: a frame wide and 3 game pixels tall. A clear attack strip takes the same facing's walking one, and any other clear strip falls back to `edge`. |

The game draws a fully clear flash or hurt frame from that facing's first walking frame. The flash is the figure's shape in one pale color. The hurt frame is the figure in reds, with its outline kept. A corpse tips its dead frame over, or the front hurt frame without one.

A zombie with attack frames raises them as it closes in on a player: the first half of the frames, from 12 pixels outside its bite's reach. The rest swing over up to 0.3 seconds from the moment a bite lands. It also holds the raising frames while it climbs out of the ground. Attack frames only show; when and how hard it bites stays the same. A fully clear attack frame shows the facing's first walking frame. A game from before attack frames leaves such a card out.

PNG chunks hold the rest:

- `last-harvest-enemy`, a compressed `iTXt` chunk, holds the card's [`enemies.txt`](#enemiestxt) section, without `look`. Its optional `about` line holds one sentence, up to 80 Latin letters, digits and plain punctuation. `name.es` and `about.es` lines [translate them](#other-languages).
- `lhSd`, an optional private chunk, holds the card's own death sound: a whole Ogg or WAV file of up to 512 KB. It plays as `kill-<id>` when the `sound` line names that cue. A sound file for the same cue in a pack or the sounds folder wins over it. A card whose sound is too big or damaged loads without it.
- `last-harvest-detail` and `last-harvest-grid`, optional and uncompressed. See [Detail](#detail).

Some apps strip a PNG's text chunks when they save it again. Share the file itself.

## Player cards

A player card, `<id>.player.png`, changes the player's look and can change the starting kit. Every frame is the same size, up to 64 game pixels a side. The sheet is as wide as its walk, and at least three frames. Shorter rows start at the left, and the rest of them stays clear.

| Row | Frames, from the left |
|---|---|
| 1 | Walking, front: as many frames as the `walk` line says, 1 to 16, or 3 without one. The first stands still, and the rest are the steps. |
| 2 | Walking, side, facing right: as many |
| 3 | Walking, back: as many |
| 4 | Three flash frames: front, side, back |
| 5 | Three hurt frames: front, side, back |
| 6, optional | Three dead frames: front, side, back |
| 7, with a `shoot` line | Shooting, front: as many frames as row 1, each the same step with the gun up |
| 8, with a `shoot` line | Shooting, side: as many |
| 9, with a `shoot` line | Shooting, back: as many |
| Under those, with `depth tops` or `tops+sides` | A Top strip for each row, as on [an enemy card](#enemy-cards) |

An uncompressed `last-harvest-rows` text chunk says how many rows there are: `6` with a dead row, or `9` with a `shoot` line, the dead row clear if unused. Without one there are five. The packer writes it, and refuses a sheet that doesn't split into the frames its lines name. For example, `walk 9` and `shoot` with frames of 28x32 pixels make a sheet of 252x288 pixels, and `walk 9` alone one of 252x160.

The shooting frames show while the player's gun is up. Without them the card keeps its walk. A clear shooting frame shows the walking frame of the same step. A clear flash or hurt frame is drawn from the facing's standing frame, as on an enemy card. A walk's cycle takes as long however many steps it has.

The card's `last-harvest-player` text chunk holds:

- `[id]` and a `name` line.
- An optional `about` line, up to 80 Latin letters, digits and plain punctuation, and `name.es` and `about.es` lines that [translate them](#other-languages).
- A `start DIFFICULTY WEAPON...` line for each difficulty whose starting weapons it sets, such as `start normal crows knife`. A weapon can be one the pack's own `powerups.txt` adds, or [this player's own](#a-players-own-weapons). A difficulty without a line keeps the game's own.
- Optional `hp`, `speed` and `magnet` lines for the start of a run. The rest come from `tuning.txt`.
- An optional `walk N` line for a walk of another length than three frames, and an optional `shoot` line, with nothing after it, for shooting rows.
- Optional `depth` and `outline` lines. See [Depth and outline](#depth-and-outline). With a painted depth, the sheet carries Top strips as [an enemy card](#enemy-cards)'s does.
- An optional `farm ID` line: the [farm](#a-players-own-farm) this player's runs lay out and paint with. Without one, or when no pack brings that farm, the player plays on the game's.
- An optional `unlock CONDITION` line, such as `unlock dawns 1`, that locks the player until it is met. It takes a [powerup's conditions](#powerupstxt), but counts every difficulty's records together. Without one, or with `unlock start`, the player is open from the first night.

Play's page shows a locked player as a silhouette with its name and its condition, and no night starts with it. A save that names one plays as the farmer, and keeps the choice for when it opens. The end screen of the night that opens a player says so.

A line the game doesn't read leaves the whole card out, with a note. So a version of the game from before `unlock`, `walk` or `shoot` leaves out a card that has one, and still reads every other card.

An optional uncompressed `last-harvest-worn` chunk says where the walking frames wear a ready grenade. Each `front`, `side` or `back` line gives `X Y` per frame, split by `;`, and the last pair carries on. `hide` leaves the grenade off. A facing without a line wears it on the right hip. The game's own player keeps the same in `grenade.txt` beside its frames.

## Detail

A sprite's detail says how many of its pixels make one game pixel, the unit that sizes, speeds and `stand` numbers use. A map tile is 16 game pixels.

| Detail | Pixels to a game pixel, across and down | A tile | Largest card frame | Largest prop or sprite frame |
|---|---|---|---|---|
| `0.5` | 1 | 16x16 | 64 | 256 |
| `1` | 2 | 32x32 | 128 | 512 |
| `2` | 4 | 64x64 | 128 | 512 |
| `4` | 8 | 128x128 | Not for cards | 512 |

`1` is the normal detail, and what New starts in the editors. `0.5` is for art from before it, and `2` and `4` add detail on top.

A file with no detail draws at `0.5`, so older cards, props and packs look as they always have:

- **Cards and props** say it in two uncompressed text chunks. `last-harvest-detail` is the pixels to a game pixel, `2`, `4` or `8`, and `last-harvest-grid` is `2`. The packer and the editors write both.
- **Changes to the game's own sprites** say it in the folder's `detail.txt`: `0.5`, `1`, `2` or `4`.

What follows the sprite's pixels, and what doesn't:

- 3D sides follow the outline at every pixel.
- Carvings and blocked tiles follow it at half a game pixel, whatever the detail, or a whole one at `0.5`. Fill every 2x2 block at `2`, or 4x4 at `4`. The editor counts the ones part filled.
- `stand` numbers are in game pixels, and halves work, such as `prop 2.5`. `views` and `top` count the file's own pixels.
- Every picture in one file or folder has the same detail.

A card or prop with a `last-harvest-detail` chunk but no `last-harvest-grid` is from an earlier version of the game. It draws at the same size and carves and blocks by whole game pixels. A version from before both chunks draws the file that many times bigger.

## Alpha

A sprite can draw see-through. Its alpha is one number from 0.1 to 1, or one number a frame, such as `1 0.8 0.5`. The last number carries on to later frames. The 3D view and the map both draw by it.

- A prop sets it with an `alpha` line. See [Props](#props).
- The game's own sprites take it from an `alpha.txt` beside their frames.
- A sprite without one draws opaque, as does a prop from before the line.

## Depth and outline

The 3D view stands a flat sprite up with some depth behind it: 3 game pixels for a figure, and the N of its `prop N` stand for a prop. Two settings style that: `depth` colors the tops and sides behind the picture, and `outline` draws a near-black line around it. The map draws neither.

| Depth | Colors the tops and sides |
|---|---|
| `edge` | From the frame's own edge pixels, except that a Top strip, if there is one, still colors the tops. The default. |
| `black` | Near black |
| `tops` | The tops from the Top strip, and the sides from the frame's edge |
| `tops+sides` | The tops and the left and right sides from the Top strip |

The Top strip is a picture as wide as a frame, with a row for each pixel of depth, the front row first. Each column colors every top in that column of the frame, such as a hat and the shoulder below it. With `tops+sides`, a side takes the column at its edge. A clear pixel falls back to `edge`, and undersides always do. All the frames share one strip. A strip with another number of rows stretches over the depth, so a single row colors all of it.

| Outline | Draws |
|---|---|
| `none` | No line. The default. |
| `thin` | A line half a game pixel wide |
| `full` | A line one game pixel wide |

The line runs around the face nearest the camera and outside the frame, so a figure can fill its frame. Nothing is drawn under its feet.

- An enemy card, a zombie's `enemies.txt` section and a player card set them with `depth` and `outline` lines, such as `outline thin`. They cover all the figure's frames. A prop's lines are `depth_color` and `outline`.
- The game's own sprites take them from `depth.txt`, `outline.txt` and `top.png` beside their frames, and a mod's change to one from the same files in its folder. A zombie's or player's part without a `depth.txt` or `outline.txt` takes its `_FRONT` sprite's. A line in `enemies.txt` wins over both.
- Zombies, players, drones, the scarecrow, and anything that stands as a [`figure` or an unfolded `prop`](sprite-editor.md#stands) take them. Anything else ignores them.
- A card keeps its strips only while its depth is `tops` or `tops+sides`.
- A corpse lies flat, so it draws the line but has no depth.
- A game from before these settings leaves out a card, prop or sprite folder that has one.

### Backs

From behind, a sprite that stands as a prop or a fold shows its front mirrored, so any words on it read backward. A back is a picture of one frame as seen from behind that shows there instead. It changes colors only: the outline stays the front's, and a clear pixel keeps the front's color. On a fold, only the rows below the roof show. A game from before backs leaves out a prop or sprite folder that has one.

## Props

A prop, `<id>.prop.png`, is a sprite for maps. Its frames sit side by side in one row, each up to 256 game pixels a side. A map places it as `PROP_<ID>`, in upper case. A weapon's `icon`, an effect's `art`, a shot style's sprites and the random farm's scatter can also name it. The game draws props into the sprite texture after the cards. Together, a player's cards, props and changed sprites have room for about 6 million pixels: a 1024 by 4096 sheet of their own, and what the game's sprites leave free on the first. What doesn't fit is left out, and the log names it.

Its compressed `last-harvest-prop` text chunk holds `[id]` and any of these lines that differ from the default:

| Line | Sets | Default |
|---|---|---|
| `frames N` | Frames across the sheet, 1 to 16 | 1 |
| `fps N` | Animation speed | Still |
| `open N` | Top rows a figure walks through | 0 |
| `blocks no` or `blocks W D` | What it blocks: nothing, such as a tuft of grass, or only a box W wide and D deep in game pixels at its foot, such as a palm's trunk. The box sits at the middle of the bottom edge, or the middle of a picture drawn from above. It replaces `open`, and `hp` and `cover` count only in the box. | Its picture |
| `stand prop N`, `fold N`, `slab N`, `slab N float N`, `figure`, `figure float N`, `ground`, `carve` or `turned [N]` | How it stands in 3D. See [stands](sprite-editor.md#stands). | Prop |
| `views N` | Height of the south and east views, for a prop that carves or turns | |
| `footprint yes` | A carving's outline from above comes from a footprint drawing | |
| `roof yes`, `north yes`, `west yes` | A carving's top, north or west side takes its colors from its own drawing | |
| `clear 5A6E3C ...` | Colors the 3D view leaves out. The 2D view keeps them. | |
| `paint ...` and `coat ...` | Its [coats](sprite-editor.md#coats) | |
| `cover no` | It lets shots through | It stops shots |
| `hp N` | Hit points before it breaks, 0 to 1000 | It never breaks |
| `broken yes` | Its last frame shows once it breaks, and the rest animate | It vanishes |
| `alpha N ...` | How opaque each frame draws. See [Alpha](#alpha). | Opaque |
| `top N` | How many rows its [Top strip](#depth-and-outline) has, up to 512. The strip sits under the frames and any views, at the left. | None |
| `back yes` | The sheet ends in a row of [backs](#backs), one under each frame and the same size. Leave a frame without one clear. | `no` |
| `depth_color edge`, `black`, `tops` or `tops+sides` | What colors the depth of a standing prop or figure in 3D. See [Depth and outline](#depth-and-outline). | `edge` |
| `outline none`, `thin` or `full` | A line around a standing prop or figure in 3D | `none` |

The editor also [makes props of plain PNGs](guides/GAME_MANUAL.md#turn-pictures-into-props), many at once. `crab_4.png` gives `crab` with 4 frames.

A prop that carves or turns keeps its south and east views under its frames, `views` pixels tall, then any north and west views. A carving's footprint and then its top follow the last frame.

## Maps

A map, `<id>.map.txt`, is a hand-made farm. The id is 1 to 24 lowercase letters, digits and `_`. It reads as a header, its ground, then its props:

```text
name Old Farm
size 40 30          # 16x12 to 160x120 tiles
spawn 12 17         # the player's tile
home 9 16           # the tile the player runs back to at dawn
sky SKY_CLEAR       # optional: the sky around the horizon, or none for bare fog; the farm's without one
scatter             # optional: trees, bushes and wrecks over the open ground, new each run
ground              # `size` rows of one code per tile
..........vvv...........,,,......ccccc..
props
HOUSE 6 9 open 1    # a sprite and its top-left tile, then optional `open`, `frame` and `fps`
CAR_H 20 9          # without `frame`, a sprite with coats wears the one its tile picks
SIGN 14 3 hp 60     # optional `hp` (0 to 1000, 0 for never breaks) and `cover yes` or `no`
fence rail 25 4 10 8 gate 4 cover yes
```

- **Ground:** one [`ground.txt`](#groundtxt) code per tile. The game's own codes are `.` dirt, `,` dirt with tufts, `g` grass, `s` soil, `p` sprouts and `c` corn. Roads are `v` (north-south) and `h` (east-west), and `=` is a path. Roads and paths join their neighbors, and corn grows a top and bottom at a field's edges.
- **Sky:** `SKY_HARVEST`, `SKY_CLEAR`, `SKY_COLD`, `SKY_STORM` or a prop of your own. A sky's four frames go once around the horizon, starting east and turning south, and stand on it; the fog shows through their clear pixels, which is how the tree line is cut out. Eight frames make a stormy sky: the second four are the first four lit by lightning, which the game flashes one at a time, unless the player turned flashes off. The editor offers props whose id starts with `sky`: **New sky** on the map page starts one, four clear frames of 252 by 96 at detail `0.5`. The 2.5D view stands it around the horizon and turns to the frame on show. With a sky open, **Import** takes a PNG of the whole horizon, east at its left edge, and cuts it into the four frames; with one of frames 5 to 8 on show it fills the lit four. Over the last three minutes of the night a fog bank climbs over any sky and `SKY_SUN` rises in the east; `sky none` has neither.
- **Props:** a sprite name from [`props.txt`](#propstxt), or `PROP_<ID>`, and its top-left tile.
- **Fences:** `rail` or `picket` around a rectangle, with an optional two-tile gate that many tiles from its left.
- **Soul harvest:** a `TRUCK` brings its driver, the Collector, who leans on its back. Only a map with a truck has a soul harvest.
- **Hit points and cover:** `hp` and `cover` on a line override the sprite's own. Zombies chew through what breaks, and shots and blasts break what is cover. A broken prop stops blocking.
- **Rules:** a ring of trees and bushes closes the edge, except where its ground [blocks](#ground-that-blocks). The spawn and home must be open, off the edge, and joined by open ground without breaking anything.

## Mod packs

A mod pack is a `.pak` file: a ZIP in the same layout as `game_data.pak`. The game lays each pack over `game_data.pak` in file-name order. A pack's file replaces the base file at the same path:

- a sound in `sounds/`
- a card in `enemies/` or `players/`
- a prop in `props/` or a map in `maps/`
- a [data file](#data-files), or a [farm](#a-players-own-farm) in `farms/`
- [sections to add](#adding-to-a-data-file) to a data file, in `add/`
- a file of a [change to the game's own sprite](#the-games-own-sprites) in `sprites/<NAME>/`

A card in `data/enemies/` or `data/players/` replaces a pack's card with the same file name. A pack with an atlas works only with the game version it came from. The game leaves out a pack that would break it, and Stats counts the cards and packs that loaded.

A pack's `manifest.toml` gives its `id` and, optionally, the `name` that Settings > Mod packs shows. The save keeps a pack turned off by its id, or by its file name when it has no id, shares one with another pack, or has `my-cards`, the id every card editor export had before packs had names. A pack turned off adds nothing at the next start, and the others still layer in file-name order. The card editor's Export all writes both from its Pack name field.

```toml
id = "thanksgiving"
name = "Thanksgiving"
version = "1"
format = 1
```

For a card with its own death sound as a separate file, put `enemies/ghoul.enemy.png` and `sounds/kill-ghoul.ogg` in a folder and run the packer's `mod` command.

### Packs from a store

A store build can also load the packs a player subscribed to. Each is a folder laid out as a mod pack, not zipped, under the number the store gives it.

- They layer in number order, before the packs in `data/mods`, so a player's own packs win.
- One with the same files as a pack in `data/mods` loads once.
- The save keeps one turned off as `item-<number>`, whatever its `id`, so an update stays off. Online, a refusal names it by its title and number.
- The game leaves out one with an atlas, a link, more than 4,096 files or folders more than four deep. Hidden files are passed over.
- A new, updated or removed one applies at the next start, and Settings > Mod packs says so.

Settings > Mod packs > Make a pack opens the mod editor where a `mod-editor` program sits beside the game. It reads the game's data, exports to `data/mods` and keeps its work in `editor/` in the same folder as `data/`.

On a computer, a store build can publish a pack of yours from `data/mods` too: Settings > Mod packs > Publish a pack.

- It sends only the files the game reads, laid out as above, with a picture made from up to four of the pack's own cards and props.
- It refuses a pack that holds the game's atlas, or an unchanged copy of one of the game's sounds, cards, props or sprites.
- `published.txt` beside the save keeps which item each pack became, by the pack's `id`, so publishing it again updates that item. Keep the `id` and that file.

To try one without a store, set `LAST_HARVEST_ITEMS` to a folder that holds it in a folder named by a number, such as `items/7/manifest.toml`.

## The game's own sprites

A pack's `sprites/<NAME>/` folder changes the game's sprite NAME, as the [sprite editor](sprite-editor.md) and the game's `art.txt` name it, such as `CAR_H`. The folder holds any of these, and each one left out keeps the game's:

| File | Changes |
|---|---|
| `0.png`, `1.png` and so on | The frames, with none missing. Give as many as the game's sprite has, or a number that goes into it: frame N then repeats every that many frames. A frame is up to 256 game pixels a side. |
| `detail.txt` | The frames' and Top strip's [detail](#detail): `0.5`, `1`, `2` or `4`. Without it they are at `0.5`. |
| `stand.txt` | How it stands in 3D: `prop N`, `fold N`, `slab N`, `slab N float N`, `figure`, `figure float N` or `ground`. See [stands](sprite-editor.md#stands). |
| `clear.txt` | The colors the 3D view leaves out, as [No 3D](sprite-editor.md#no-3d) sets them: one hex color a line, such as `#5A6E3C`. An empty file leaves out none. |
| `depth.txt` | What colors its [depth](#depth-and-outline): `edge`, `black`, `tops` or `tops+sides` |
| `top.png` | Its Top strip, as wide as a frame. Without frames of its own, as wide as the game's at this detail. |
| `back0.png`, `back1.png` and so on | What each frame shows [from behind](#backs), the size of its frame. Without frames of its own, the size of the game's at this detail. |
| `outline.txt` | Its [outline](#depth-and-outline): `none`, `thin` or `full` |

- New frames keep the game's other colors out of 3D unless `clear.txt` says otherwise.
- A sprite that carves or turns keeps its frames' size unless `stand.txt` gives it another stand, since its views are drawn to that size.
- Sprites that share an identical frame in the game share its change.
- Packs layer file by file, so a later pack's `stand.txt` replaces an earlier pack's and leaves its frames. A later pack's pictures at another detail replace all of the earlier pack's for that sprite.
- The game leaves out a folder for a sprite it lacks, or one with a file it doesn't read, keeps the rest of the pack, and the title screen says why. The packer's `mod` command refuses such a folder, and `show` names it.
- A blank frame beside drawn ones draws blank: give only the frames you drew, in a count that goes into the game's.

The card editor lists the game's sprites under their catalog headings. One opens showing the game's art, locked, with only the settings a pack can change. **Draw my own** swaps it for a blank canvas at the game's size and frame count, never with the game's pixels, so a pack carries only what you draw; **Game's art** goes back. Save keeps the frames, the Top strip and the backs once anything is drawn, the stand, depth and outline when they differ from the game's, and the No 3D colors. Export all packs them, and Delete drops the change.

## Sounds

The game synthesizes every sound at runtime. A recorded Ogg Vorbis or WAV file replaces a cue when a pack's `sounds/` folder holds a file named after it. The developer build reads them from `assets/private/sounds/`.

- Add `-2`, `-3` and so on for variations, such as `shot.wav` and `shot-2.wav`. Each play picks one at random.
- WAV files can be 8, 16, 24 or 32-bit PCM or 32-bit float. Either format can be mono or stereo, at any sample rate.
- Ogg Vorbis is about a tenth the size of WAV and decodes once at start.
- Every file plays a few percent sharp or flat at random. Explosions, rising, groans, crows and spit pan and fade with distance.
- A weapon's `sound` line can name a group of its own, such as `sound rattle` for `rattle.ogg` and `rattle-2.ogg`. See [powerups.txt](#powerupstxt), which also covers `sound_every`, `sound_after` and `sound_hit`.
- `music.ogg` replaces the synth drone. It plays quietly in the menus and swells with the danger in a night.
- `music-near.ogg` and `music-swarm.ogg` are layers over `music.ogg`: the first comes in as the dead close in, the second when they swarm. Make them exactly as long as `music.ogg`, as the three play in step.
- `music-dawn.ogg` takes over for the run home at dawn, from its start. A pack with its own `music.ogg` gets none of the game's layers or dawn music, so add your own or leave them out.
- `music.<map>.ogg` plays in place of `music.ogg` on one map's nights, so `music.pond.ogg` goes with `maps/pond.map.txt`. It takes `-near` and `-swarm` layers too, as in `music.pond-near.ogg`. The game reads it from the pack when the night starts. A pack with its own `music.ogg` replaces the map music of the packs under it as well.
- `ambience.ogg`, `ambience-2.ogg` and `ambience-3.ogg` play quietly underneath and fade out during a pause. These stream and loop.

| Cue | Plays when |
|---|---|
| `shot`, `blast`, `slash` | The pistol, shotgun or knife fires |
| `thud`, `crit` | A hit lands, or a critical hit |
| `kill-skinny`, `kill-kid`, `kill-big` | A Skinny, Little zombie or Big dies |
| `throw`, `boom` | A grenade leaves the player's hand, or anything explodes |
| `pickup` | The player collects a heart. Quick pickups play it higher, up a scale. |
| `heal`, `hurt`, `heartbeat` | The player picks up health, takes a hit, or runs low on health |
| `levelup`, `pick`, `pick-rare` | The bar fills, or an upgrade is chosen |
| `rise`, `groan`, `caw` | A zombie breaks out of the ground or groans, or a crow takes off |
| `spit`, `splat` | A ranged zombie spits, or its spit lands |
| `bell`, `horde`, `dawn`, `gameover` | Each minute, each horde, surviving, or dying |
| `start`, `miss` | A run starts, or a throw with no grenade ready |

The recorded sounds in the private submodule carry their own licenses. Check each before sharing it.

### Making sounds in the editors

Both editors record, edit and render sounds on their Sounds pages. See [the sprite editor's Sounds](sprite-editor.md#sounds). The card editor keeps its takes, recipes and sounds in the browser, and Export all puts the sounds in the pack's `sounds/` folder. A sound named after an enemy card's cue, such as `kill-ghoul`, plays for that card there.

A recipe names the take it starts from, then one edit a line, run in order. Times are in seconds, levels in dB and pitch in semitones.

```text
take moan-003
trim 0.04 0.61
pitch -3
layer growl-002 0.05 -6
highpass 120
normalize -1
fade_out 0.08
```

| Edit | Numbers |
|---|---|
| `trim START END` | Keep only this span |
| `fade_in S`, `fade_out S` | Fade from or to silence |
| `gain DB`, `normalize PEAK`, `loudness RMS` | Change the level, set the loudest peak, or set the average level |
| `dc`, `mono`, `reverse` | Center the waveform, mix to one channel, play backwards |
| `highpass HZ`, `lowpass HZ` | Cut rumble below, or hiss above |
| `denoise AMOUNT` | Remove steady hiss and hum with the RNNoise network, 0 to 1 |
| `gate DB` | Silence what stays under the level |
| `pitch ST`, `speed ST`, `stretch X` | Change the pitch at the same length; change pitch and length together; change the length at the same pitch |
| `distort DRIVE`, `crush BITS HOLD` | Soft clipping from 0 to 1; fewer levels and a held sample |
| `echo DELAY FEEDBACK MIX`, `reverb SIZE MIX` | Repeats that die away; a room |
| `layer TAKE AT GAIN` | Mix another take in, starting AT seconds in |

A take's words file holds `tags`, `credit`, `license` and `note` lines. In the developer build, takes live in `assets/private/sounds-src/takes/<id>.flac` and `<id>.txt`, and recipes in `assets/private/sounds-src/<name>.txt`.

## Data files

The game reads its rules from eight text files in `crates/game/`. The packer puts them in `game_data.pak`, and a mod pack can replace any of them. Each file's header comments list every key. A pack's `tuning.txt` and `strings.txt`, and the `[colors]` and `[deaths]` sections of its `effects.txt`, need only the lines they change. The other files replace the whole file, unless the pack [adds to them](#adding-to-a-data-file).

| File | Sets |
|---|---|
| [`tuning.txt`](#tuningtxt) | Numbers no card sets |
| [`props.txt`](#propstxt) | The game's own props a map can place |
| [`ground.txt`](#groundtxt) | Each ground code |
| [`farm.txt`](#farmtxt) | How the random farm lays itself out |
| [`effects.txt`](#effectstxt) | Effects, bullets, shot styles, particle colors and how zombies go down |
| [`powerups.txt`](#powerupstxt) | Every weapon and passive |
| [`enemies.txt`](#enemiestxt) | Every kind of zombie |
| [`strings.txt`](#stringstxt) | The game's words in each language |

### Adding to a data file

A pack's `add/powerups.txt`, `add/effects.txt`, `add/ground.txt` or `add/props.txt` holds only the `[section]`s it brings, so the pack keeps up with the game's own file and works beside other packs. Each section joins the file under it, from the game or an earlier pack. A section with a name already there replaces it, and a new one goes at the end.

```
# add/powerups.txt
[long_rake]
name Long rake
kind weapon
does scythe
icon ICON_SCYTHE
max 1
damage 20
```

- The lines before a file's first section, such as `slots`, can't be added. Put them in a whole file.
- The game leaves out all of a pack's added sections if a data file won't read with them, keeps the rest of the pack, and the title screen says why.
- The card editor shows the whole file a pack's added sections make, and exports the sections again, with any you changed or copied. Once a section is gone or you change one of the game's own, it exports the whole file instead.
- A game from before `add/` ignores the folder.
- A new zombie needs no `add/enemies.txt`: an [enemy card](#enemy-cards) adds it.

### tuning.txt

`key number` lines in these sections:

| Section | Sets |
|---|---|
| `[player]` | Health, speed, heart magnet, critical-hit chance, pickup reach and footprint before upgrades, and turn speed. Once `merge_after` hearts lie on the ground, above 0, a new heart joins a resting one within `merge_reach`, which draws `merge_grow` bigger each time its hearts double, up to twice the size. `drift` is how many pixels a second a drop on slow ground creeps toward the nearest normal ground, slowing over the last two tiles, and 0 leaves it where it fell. |
| `[night]` | The night's length, where zombies rise at dusk and dawn, how near home counts, the rare-card chance and the level-up push |
| `[spawn]` | How fast zombies arrive. `rate` a second at dusk, `growth` more a second each minute, up to `top`. A horde every `horde_every` seconds, above 0, of `horde` plus `horde_growth` each minute. Zombies owed while `[zombies]` `max` are up bank, up to `bank`, and rise `release` a second once there's room. A zombie off screen and farther than `straggler` pixels from the player for `straggler_time` seconds rises again in the ring ahead of the player, with the same kind and health. The Harvester never does. Each player past the first adds `per_player` of the rate and of each horde. |
| `[levelup]` | How a level-up deals its cards. `held_weight` makes a powerup the player holds that many times as likely as a new one, above 0, and 1 for even odds. `new_share`, from 0 to below 1, raises that weight in each draw as far as it takes for that share of the cards to be for new powerups, so a save with many powerups unlocked deals held ones as often as a new save; 0 turns it off. `night_pool` deals each night from that many powerups: the starting kit, then the rest drawn from those unlocked by the run's seed, and 0 for all of them. `banish`, `reroll` and `favor` are how many of each a run gets, and 0 turns one off. A favored powerup is `favor_weight` times as likely for the rest of the run, on top of `held_weight`, and favor is offered from level `favor_level` on. A rare card for a powerup one level below its top raises it one past it, the level breaker: each stat adds `breaker` times its last step, and 0 turns it off. Before they can be taken, the cards spin through pictures of upgrades: the first for `reel` seconds, each next one `reel_each` longer, and a rare or found one `reel_rare` longer still. A press skips it, and a `reel` of 0 turns it off. With `slots` in `powerups.txt`, these set how deep a run's build goes. |
| `[offers]` | Only where the platform shows ads, which no build from this repository does. A run alone starts with `start` banishes, rerolls and favors in all, an ad gives `uses` more, and `[levelup]` still caps each. A player who bought the game free of ads has all of them. `raises` is how many times a run the player can come back from the dead. No ad shows between runs for the first `after`, then one every `every`; 0 is none. All are whole numbers. |
| `[daily]` | The [daily night](guides/GAME_MANUAL.md#daily-night). `pool` is how many powerups its cards deal from: its starting kit, then a draw by the day's seed from every powerup, unlocked or not; 0 is all of them. `unlock` is how many nights reached at dawn, over every difficulty, open it. Both are whole numbers. |
| `[zombies]` | The most alive at once, and `per_player` of it more for each player past the first; `health_per_player`, the share of its health every zombie gains for each player past the first; rising time, with `rise_bite` multiplying each kind's `rise_bite` and `rise_bite_from` the share of the climb before it can bite; stagger, growth each minute, a leader's health, dawn's fury, footprint, walk speed, bite reach, `charge_reach`, spit speed and rate, `burrow_reach`, and chewing speed |
| `[roam]` | Once the run is over, the dead wander: at `speed` times their walk, picking a new way about every `turn` seconds, after standing over the fallen player up to `after` seconds |
| `[leader]` | With others still playing, a turned player leads the dead. Once their leader falls, `respawn_pick` seconds to pick where the next rises, at least `respawn_min_tiles` tiles from every living player, else it rises where a horde's leader would. The `swarm` that rises with each leader, the leader's walking `speed`, how near X's `call` reaches, and how near a living player a swarm zombie leaves the leader to `chase` them |
| `[camp]` | A living player who stays within `radius` tiles of one spot for `after` seconds (0 turns it off) has the dead rise around them on open ground, `ring` tiles away: `wave` zombies, then every `every` seconds another wave of `grow` more than the last, until they move on. Camp waves may rise past `[zombies]` `max` by `over` of it |
| `[harvester]` | Dawn's boss: health, speed, bite, how far away it rises, and the waves after it falls (`again`, `most`) |
| `[driver]` | Soul harvest: seconds into the night until the Collector's first tithe (`after`, 0 turns it off), seconds from one soul harvest to the next (`every`), and how near him, in pixels, pays the tithe (`reach`) |
| `[grenade]` | Recharge, flight time, radius, damage, bomblets, one-screen aiming (`aim_`), and R1's quick throw (`quick_near`, `quick_far`, `quick_grow`) |
| `[barrel]` | Health, blast radius and damage |
| `[weapons]` | The view ahead and behind, how near the pistol turns on a zombie outside the view (`point_blank`, 0 for never), crow and dog reach, how long fire burns, the ring at the end of a maul's crack past its top (`maul_shatter`, 0 turns it off), how far off a crowd a drone hovers, its gun's reach and its rounds' speed (`drone_hold`, `drone_reach`, `drone_bullet`), how near a burning soaked zombie sets soaked ones alight (`soak_spread`), and the burn a blast lights soaked zombies with (`soak_blast`); 0 turns either off |
| `[blast]` | How much any blast hurts the player, how near counts, and how far past that a weapon's lobbed blast lands from its thrower (`clear`) |
| `[map]` | The map's scale, how far the view sees zombies for the map, how long one out of sight takes to fade, the shade outside the view, and one-screen mode's corner map: `mini` its width in screen pixels (0 for none) and `mini_reach` how far it shows from the player |
| `[photo]` | `walk`: how fast photo mode's camera walks, in pixels a second. A won night's highlights: `highlights` how many (0 for none), `spacing` the seconds between them, `moment` the seconds a moment adds up over, its points for each kill, point of damage, kill of a blast that kills at least `blast_min`, scarecrow burst, big zombie down and close call (`kill`, `damage`, `blast`, `burst`, `heavy`, `close`), `close_hp` the share of a player's most HP a close call is, and `least` the fewest points a photo needs |

#### Difficulties

Any other section of `tuning.txt` is a difficulty. Play's page lists them in file order, the game's own first: `[stroll]`, `[easy]`, `[normal]`, `[hard]`, `[brutal]` and `[dead]`. A pack's `tuning.txt` can change one line of one of them, or add its own after them. The game keeps at most 16.

| Key | Sets |
|---|---|
| `name` | The name on Play's page. A new difficulty must have one, so a misspelt section fails. |
| `blurb` | The line under it |
| `kit` | `easy`, `normal` or `hard`: whose starting weapons and grenades it plays with, from `powerups.txt` and player cards' `start` lines. Default: `normal` |
| `damage` | Multiplies zombies' bite damage |
| `hurt_time` | Seconds a hit keeps the player safe |
| `health_drop` | One kill in this many drops health; the rest drop hearts |
| `heal` | Health a health drop gives back |
| `section.key` | Any number above for this difficulty only, such as `spawn.rate 1.2`, `zombies.max 400`, `leader.speed 48` or `camp.over 0.25` |

What a difficulty leaves out comes from its kit's difficulty, then from the sections above. Easy, Normal and Hard set only their bites and health, so they play the sections above as they are. Each difficulty keeps its own records and unlocks in the save, by id. Both editors list the difficulties under Data/difficulty; Copy makes a new one.

```
[nightmare]
name Nightmare
blurb Hard's bites and twice the dead
kit hard
spawn.rate 1.4
spawn.per_player 1.2
```

`last-harvest-sandbox --difficulty nightmare --mods my_mods/` plays it headless.

### props.txt

Each `[NAME]` section is a sprite from the game's art, with the prop lines `open N`, `blocks`, `cover no` and `hp N`. `[fence]` sets these for every fence piece, and `[other]` for any other sprite a map places.

### ground.txt

Each `[c]` section is one single-character ground code. The editors' paint buttons follow the file's order, and the first code is a new map's ground.

| Line | Sets |
|---|---|
| `name Text` | The paint button's label |
| `art NAME` | The tile. A tile with several frames picks one by the cell's position. |
| `joins across`, `joins down` | A run of cells takes the first, middle and last frames |
| `slow N` | Optional. Players and zombies on foot lose this share of their speed on it, 0 to 0.9, such as 0.4 for mud. A tunneling zombie keeps its speed. Hearts and health on it are pulled from further away to make up for it, and creep to the nearest normal ground at `tuning.txt`'s `[player] drift`. Default: 0. |
| `blocks yes` | Optional. Nobody on foot walks onto it: deep water, lava, a pit. See [ground that blocks](#ground-that-blocks). |
| `fps N` | Optional. The tile's frames play in turn, N a second up to 60, with every cell in step. Without it cells pick between them. Not for a road, a path or a tile that `joins`. |
| `edge NAME CODES` | Optional. A picture laid over the tile where other ground lies beside it, such as a shoreline. It has 16 frames: add 1 where the same code lies to the north, 2 east, 4 south and 8 west. Frame 15, joined all round, never shows. CODES, if given, are other codes it joins too, run together: `edge PROP_SURF d` on shallows draws no edge beside deep water `d`. |
| `corner NAME` | Optional. The edge's inner corners: a picture laid over the tile with the edge where the ground joins on two sides that meet, but other ground lies diagonally between them. It has 4 frames, clockwise: north-east, south-east, south-west and north-west. Without it a jagged shore shows a nick there. It needs an `edge` line and joins the same codes. |
| `cell open\|road\|path\|field` | Open ground, a road, a path that joins neighboring paths and roads, with 16 frames of `art` numbered as for `edge`, or a field the farm grows on |
| `crop TOP MIDDLE BOTTOM` | A crop on the cell, with TOP at a run's north end. Each is a sprite from the game's art or a `PROP_<ID>`. |
| `crop_3d TOP MIDDLE BOTTOM` | Optional. The pieces that stand in 3D instead of `crop`'s, for a piece drawn from above. The map always draws `crop`. Needs a `crop` line. |
| `sway DEGREES SECONDS` | Optional. The crop leans in the wind in 3D, up to DEGREES (0 to 30) each way, once each SECONDS (0.2 to 60). Without it the crop stands still. |
| `tall N` | Optional. The crop stands N cards high in 3D, 1 to 6. Default: 1. |

#### Ground that blocks

`blocks yes` stops players, zombies and dogs, who walk around it. Knockback stops at its edge.

- **What crosses it:** shots, throws, blasts, crows and drones. It is never cover. A burrower tunnels under it, unseen, and only surfaces on land.
- **What stays off it:** zombies rise only where they can walk to the players. Hearts, health and chests that land on it, or on land it cuts off, drift to the nearest ground a player can reach.
- **The map's edge:** painted on the edge, it takes the place of the ring of trees and bushes there, and the 2.5D view carries it on past the edge.
- **Props** can stand on it. Breaking one never opens the ground under it.
- **Random farms:** only a `[fields]` `plain` or `crops` code can block, which makes a pond of a field. The farm's other ground can't.

For a sea, give deep water `art` with a few frames and `fps`, an `edge` for its shore, and paint a code with `slow` around it for shallows:

```text
[d]
name Deep water
art PROP_DEEP
fps 3
blocks yes
edge PROP_SHORE
corner PROP_SHORE_CORNERS
```

To make it in either editor without typing a line or a sprite's name:

1. Draw and save the two props: `PROP_DEEP` with the water's frames, and `PROP_SHORE` with 16.
2. Open Data > ground > `[.]`, press **Copy** and type `d`.
3. Beside the lines, under **Lines to add**, press **blocks**, **fps** and **edge**. The edge's pictures open; click the shore, then **Done**. A sprite with fewer than 16 frames is refused.
4. On the `art` line, press **Pick** and click the water.
5. If the shore turns corners, draw `PROP_SHORE_CORNERS` with 4 frames, each clear but for the shore in one corner of the tile, and add it with **corner**.
6. For shallows that draw no shore beside the deep water, press **Codes** on their own `edge` line and light `d`.
7. Press **Edit** on the `name` line to name the paint button, then **Save**. The previews show a patch of it all along, with every edge and corner.

Once saved, open `PROP_SHORE` or `PROP_SHORE_CORNERS` to fix a frame: a line over the canvas says which sides the one on show is for, such as "Edge of Deep water (ground d): joins N, E; other ground S, W". Draw the shore on the sides of the other ground.

#### Making a crop

A crop is three sprites stacked down a north-south run of its ground code. Corn is `crop CORN_TOP CORN CORN_BOTTOM`. Its middle is drawn from above, so in 3D it stands `crop_3d CORN_TOP CORN_BOTTOM CORN_BOTTOM`: whole stalks from the side. It sways with `sway 5 3.5`, and stands `tall 3`, over the player's head.

| Piece | Where it stands | Frames |
|---|---|---|
| TOP | The run's north end | Any number |
| MIDDLE | Every cell between the ends | Any number |
| BOTTOM | The run's south end | Any number |

Each cell picks one of its piece's frames by its position, so a field mixes them and looks the same every time. Draw the edges so that any frame joins any other.

A run of one cell is a TOP alone, and a run of two a TOP and a BOTTOM. Each piece stands upright on the cell, 2 pixels deep, whatever its own stand.

With `tall N`, each cell stands a column of N cards in 3D. The top card is one of TOP's frames, picked by the cell's position, and the cards under it are the cell's piece. At the run's north end, which the cap already ends, they are MIDDLE. The map still draws one piece a cell. With `sway`, the column bends as one stalk: its base stays put and its top leans east and west the most. Cards stack picture on picture: clear rows under or over a piece's picture are skipped, so the column has no gaps. A wave runs across the field, so neighbors lean at different moments, and slow gusts swell and ease it.

To add a crop such as wheat in the card editor:

1. New `PROP_WHEAT_TOP`, `PROP_WHEAT` and `PROP_WHEAT_BOTTOM`, draw each, and save them. A 16-pixel frame fills one tile.
2. Open Data > ground > `[s]`, the game's soil, press **Copy** and type `w`. Edit its `name` to Wheat.
3. Under **Lines to add**, press **crop**. Its three pictures show on the line, TOP, MIDDLE and BOTTOM: press each and click its prop, then save. Add `sway` for wind, `tall` for a crop taller than the player, and `crop_3d` if a piece drawn for the map looks wrong standing up.
4. Open any of the three pieces. A line over the canvas names its place, such as "Crop: north end of a Wheat run (ground w)", and says when it stands only on the map or only in 3D. The previews stand the crop in a small field, with the open piece as drawn: the map with `crop`, the 2.5D view with `crop_3d`, swaying.
5. Paint Wheat on a map and Export it. The pack carries the map, the three props and the mod's `ground.txt`.

The game's own `ground.txt` names only sprites in `art.txt`. A mod's tile or crop can be its own `PROP_<ID>`: 16 game pixels a side for a tile, standing as `ground`. One that a mod leaves out is left off, the tile showing dirt, and the title screen says so.

### farm.txt

`farm.txt` lays out the random farm around its road. A count `N` means one for each N cells of the map.

Ground codes come from `ground.txt`. A sprite can be `PROP_<ID>`; one with several frames puts down one at random. Any line but `[farm]`'s five counts can be left out, which keeps the game's own value; the game's `farm.txt` states each.

- `[farm]` sets `tufts`, `grass`, `corpses`, `fields` and `more_fields`. Its `ground`, `tufted` and `patch` lines pick the ground codes, `border` the sprites ringing the map in turn, each cell showing any of its sprite's frames and blocking as the first, `corpse` a corpse's sprite, and `sky` the [sky](#maps) of every map that names none.
- `[light]` sets the light a night is seen in, on every map: a sunny day, a dusk, a colored night. Both editors set its colors by slider or hex and [show them before you save](guides/GAME_MANUAL.md#the-data-pages).
    - `fog`, `ambient` and `lantern` are `RED GREEN BLUE`: what everything fades into with distance, what falls on everything, and what the lantern adds around the player. A color goes from 0 to 1, or to 2 for `ambient` and `lantern`.
    - `wash` is `RED GREEN BLUE AMOUNT`, laid over the map.
    - `dawn_fog`, `dawn_ambient`, `dawn_lantern` and `dawn_wash` are what each turns into over the last three minutes. For a day that stays a day, set them too.
    - `fog_from` is how many tiles from the eye the fog starts, 0 to 15. It is solid at 16, where the view ends, so match `fog` to the sky's horizon. For example: `fog 0.75 0.9 0.96`, `ambient 0.95 0.95 0.9`, `lantern 0.1 0.09 0.06`, `wash 1 1 1 0` and `fog_from 10`.
- `[fields]` shapes each field: `soil` is the code under it, `plain` and `crops` list `CODE WEIGHT` pairs it picks its kind from (a crop code is a `cell field` with a `crop` line, such as `crops c 2 k 1`), `width` and `height` are `LEAST MOST` tiles, `fenced N` fences one in N, `fence TOP SIDE BOTTOM [GATE]` is its fence (TOP and BOTTOM have 3 frames, the left end, the middle and the right end, or more threes that the cells pick between; SIDE has 2), and `scarecrow NAME N` stands in one plain field in N.
- `[road]` sets the road's `ground` code, `signs N NAME ...` on its shoulders, its `barrier`, and `wrecks LEAST MOST NAME` on it.
- `[gas_station]` sets its `station`, `pump`, `car`, `truck NAME [FPS]` and the truck's `driver NAME [FPS]`, each playing its frames at FPS a second, and `parked N`, the most tiles from the forecourt the truck and car park.
- `[windmill]` sets its `mill` and turning `fan NAME [FPS]`; `[graveyard]` its `tombstone` and `fence`.
- `[scatter]` lists props strewn on free ground, as a sprite and a count.
- Every other section is a building. The first building that stands is home. Each takes these lines:
    - `sprites NAME ...`: the sprites it picks from at random.
    - `within N`: the most tiles from the middle it may stand.
    - `margin N`: tiles kept clear around it.
    - `door N`: tiles in from its left to its door.
    - `near NAME N [door]`: a sprite within N tiles of the building's middle, or of its door step.
    - `near windmill` or `near graveyard`: the windmill with its fan, or tombstones in a picket fence.

### A player's own farm

A pack's `farm.txt` and `ground.txt` change every player's runs. A farm changes only the runs of a player whose card picks it with a `farm ID` line. It is one or both of:

- `farms/<id>.txt`: a whole [`farm.txt`](#farmtxt), in place of the game's. Without it, the farm lays out as `farm.txt` says.
- `farms/<id>.ground.txt`: [`ground.txt`](#groundtxt) sections laid over the game's by code. A section replaces the game's code of the same name, and a new code joins the rest. List only the codes that change.

The id is 1 to 24 lowercase letters, digits and `_`. The farm's ground applies to the whole run, hand-made maps included, so a player can repaint the game's own tiles. A hand-made map may paint a code that only a farm brings. The game checks each farm at start and leaves out one that won't read, or whose ground codes are missing; its players play on the game's. Loose farms in `data/farms/` replace a pack's farm of the same id.

In the card editor:

1. Open any page of Data > random farm, or of a farm, and press **New farm**. Name it, such as `kd`. It lists under Data > farms, as `DATA_FARMS_KD_...`, a copy of the farm you were on.
2. Open a ground code under Data > ground, such as `[c]`, and press **To farm** with the farm's id. The code joins `farms/kd.ground.txt`.
3. Open it there and change it, or press **Copy** and type one character for a new code, such as `k`. Add the new code to the farm's `crops` line.
4. On the player card's Stats page, **Plays on the farm** < and > pick it.
5. On a map, the **Farm** row's < and > pick the farm that painting and **Randomize** use. Step it back to the game's, and a code of the farm's own shows as the game's first ground, as it does for every other player; the line under the map names the farm.

### effects.txt

Each section names what an effect, swing, bullet, thrown item, pickup or animal plays. A section with a new name is a new effect a weapon or a ranged zombie can use.

| Line | Sets |
|---|---|
| `art NAME` | The sprite, which can be `PROP_<ID>`. Its frames play in order. |
| `fps N` | Frames a second |
| `life N` | A swing's seconds |
| `reach N` | How far out a swing sweeps, as a fraction of the weapon's range or area |
| `alpha N` | How opaque it draws, 0.1 to 1. Default: 1. |
| `fade_in N` | The fraction of its play, 0 to 1, it takes to come in from clear |
| `fade_out N` | The fraction of its play, 0 to 1, it takes to fade to clear at the end |
| `ground` | Stands it on the ground just in front of what it plays on, from every camera angle, so it hides a zombie climbing out. Without it, it floats a little above the ground. |

Alpha and fades apply to an effect that plays once where it happens, such as a blast or a puff, and to a swing. `ground` applies only to the first kind, and not to a slab sprite. The game's blasts, smoke and the soil a rising zombie breaks through fade out. The zombie stays solid. In a shot style, alpha and fades apply to its smoke puffs over their life, and its sparks and tracer stay opaque. A shot style without them takes `[bullet]`'s.

A slab sprite lies flat and turns with the swing. Any other sprite faces the camera. Draw a swing's sprite pointing up: its top leads the thrust or sweep. A mod's file may leave out `[dog_attack]`, `[spit]`, `[mound]`, `[mound_breaks]`, `[maul]`, `[ground_crack]` and `[drone]` and keep the game's. `[ground_crack]` is drawn pointing right and laid end to end along a maul's crack.

A section can instead set a shot style, which a weapon fires with `bullet NAME`. A shot style draws a tracer, a muzzle flare, sparks and smoke, and sparks where the bullet hits.

| Line | Sets | Limit |
|---|---|---|
| `color RRGGBB` | The tracer and sparks, as `palette.txt` writes a color | |
| `length N` | The tracer's length | 64 |
| `size N` | The tracer's width at its head, and the sparks' size | 8 |
| `sparks N` | Sparks from the muzzle per shot, 0 for none | 32 |
| `impact N` | Sparks where each bullet hits, 0 for none | 32 |
| `trail N` | Sparks a second each bullet sheds behind it as it flies, 0 for none | 120 |
| `core N` | The muzzle flare's reach | 16 |
| `tracer NAME` | The sprite stretched along the path, head to the right | |
| `spark NAME`, `smoke NAME` | Each spark's and smoke puff's sprite, its frames played over its life | |
| `flare NAME` | The muzzle flare's sprite, pointing right | |

A shot-style section needs no `art`. It takes what it leaves out from `[bullet]`, the style of a gun without a `bullet` line. The pistol fires `[pistol_shot]`, the shotgun and back holster `[shotgun_pellet]`, and the rifle `[rifle_round]`. A missing or unknown sprite draws as a plain colored shape. The game's own shot sprites are the `SHOT_` placeholders.

`[colors]` sets the particle colors `blood`, `dark_blood`, `dirt`, `spark`, `ember`, `gold`, `firefly` and `soak`, each as red, green and blue from 0 to 1. `soak` also tints a zombie soaked in fuel.

`[deaths]` sets how a zombie goes down by what killed it: `shot` for a bullet, a blow or anything not below, `cut` for a blade, `blast`, and `fire`. A file can leave any of them out. It changes only the look, never what a night plays. The game's own uses `knees`, `split`, `flung` and `ash`, in that order.

| Style | The zombie |
|---|---|
| `topple` | Tips over whole |
| `knees` | Drops to its knees, sways and keels over |
| `flung` | Is thrown off its feet, bounces and slides |
| `split` | Comes apart at the waist |
| `ash` | Chars and crumbles away |
| `soil` | Is dragged back under the field |

### powerups.txt

The file opens with lines for the whole run:

| Line | Sets |
|---|---|
| `slots weapons N`, `slots passives N` | How many of each a run carries |
| `start DIFFICULTY ID ...` | The starting weapons at each difficulty |
| `grenades N` | Grenades every run starts with |
| `finds N` | The most powerups one run can find |
| `first_level N` | Hearts for the first level-up |

Each `[id]` section is one powerup:

| Line | Sets |
|---|---|
| `name`, `blurb`, `icon` | Its card. The blurb gets smaller and takes a second line as it needs to; past about 100 letters it is cut short. `icon` can be `PROP_<ID>`. |
| `kind` | `weapon`, `passive` or `filler`. Fillers appear only when nothing else remains. A filler takes `heal`, `refill`, `money` and any passive stat, and its passive stats add up again each time it is taken. |
| `zone` | `ahead`, `around`, `behind` or `far`. `map`, the old name for `far`, still reads |
| `unlock` | `start`, `kills N`, `night SECONDS`, `level N`, `nights N`, `dawns N`, `breakers N` or `breaker_dawns N`. `breakers` counts nights with a level breaker, and `breaker_dawns` those of them survived until dawn |
| `find`, `after`, `chest` | How often it shows as a find, the earliest minute, and chest-only |
| `player ID` | Makes it the player card `[ID]`'s [own](#a-players-own-weapons). Without it, every player's. |
| `max` | Its highest level |

Each stat line lists its value at each level, and a short list repeats its last value. Weapon stats are `cooldown`, `damage`, `count`, `range`, `area`, `pierce`, `speed`, `duration`, `spread`, `knockback`, `slow`, `gap`, `soak` and `soak_burn`. Passive stats add together. The header lists every passive stat and which ones take a percentage.

#### Weapons from data

A new weapon needs no code. Copy a weapon's section under a new id and change its lines; **Copy** on the weapon's Data page in either editor does it. `does` picks the behavior and defaults to the id, so `does scythe` under a new id is a second scythe. These behaviors take their shape from data:

- `does gun` fires `count` shots at what its `aim` finds: `nearest` (the default), `ahead`, `behind`, `around`, `strongest` (the most health left), `farthest` or `random`, all within `range`. `pattern` spreads them:
    - `fan`: evenly across `spread` degrees, the default.
    - `ring`: evenly all the way round.
    - `spray`: at random across `spread`.
    - `burst`: one after another, `gap` seconds apart, each aimed as it fires. `does pistol` also fires bursts.
- With `targets each`, each later shot of a burst goes to the nearest unshot zombie in range and in clear line of fire. `targets same`, the default, keeps every shot on one target.
- `outside N` limits how far, in pixels, those later shots reach a zombie outside the view. Left out, they reach the whole `range`; `outside 0` keeps them in view. Once every zombie they may reach has been shot, they go again at the nearest of those, and hold fire when there is none. The burst's first shot aims as usual.
- `homing N` turns a gun's shots up to N degrees a second toward the zombie each was fired at. When it falls, a shot turns on the nearest zombie to it within 160 pixels. Homing shots fly 1.5 times as long as `range` takes, to curve onto their target. With `aim random`, each shot of a fan, ring or spray picks its own zombie.
- `explode N` pops a gun's shot in an N-pixel blast where it hits a zombie, cover or runs out, playing the `[pop]` effect from `effects.txt`. The blast deals the shot's `damage` to every zombie in it and sets off barrels, grows with Bigger blast and area passives, and never hurts a player itself, though a barrel it sets off can.
- `through 1` sends a gun's shots through every zombie but the one each was fired at, while that one stands; after it falls they hit as usual. Cover still stops them. With `aim strongest` it reaches a Big or the Harvester behind a crowd.
- `does blade` cuts everything within `area` across `spread` degrees, toward what its `aim` finds. A `spread` of 360 cuts all round.
- `does maul` smashes the ground ahead when a zombie is within `range`: `count` cracks, `range` long and `area` wide, fan out across `spread` degrees. Each zombie on one takes `damage` and is knocked aside by `knockback`. Past its top, each crack ends in a ring (`maul_shatter` in `tuning.txt`).
- `does drone` flies `count` drones at `speed` to zombies within `range` of the player. Each hovers off its target and fires a burst for `duration` seconds, a round every `gap` seconds across `spread` degrees, then rests for `cooldown`. Its rounds fly over cover.
- `does jumper_cables` drives a stake in behind the player every `cooldown`; each stands for `duration` seconds, and a player has at most `count` standing, the oldest pulled first. Current arcs from the player to each of their stakes within `range`, and every zombie on an arc, `area` wide, takes `damage` a second. With `teammate 1`, an arc also runs to the nearest living teammate within `range`; arcs never hurt players. Left out or 0, it reaches only stakes. The jumper cables have it on.
- `does mine` plants a charge behind the player every `cooldown`. Each lies for `duration` seconds, and a player has at most `count` of one weapon's down, the oldest taken up for a new one. After `arm SECONDS`, 0.6 when left out and at most 10, it blows up when a zombie comes within `range`, or within its blast when that is smaller. The blast deals `damage` to every zombie within `area`, sets off barrels, and grows with Bigger blast and area passives. It never hurts a player itself, though a barrel it sets off can. `patch NAME` is the `effects.txt` effect it lies as, the grenade when left out; `effect` and `sound_hit` play where it blows up.
- `does dog` runs `count` dogs at `speed` to the zombie nearest the player within `range`, each biting for `damage` every `cooldown`. With `kill_resets 1`, a bite that kills is ready again at once, so a dog runs straight on through weak zombies; left out or 0, every bite waits its `cooldown`. With `fetches 1`, a dog with nothing to bite picks up a heart lying past its player's magnet, within `range` (or `charge`, if farther), and carries it back; the heart counts for that dog's player. With `charge N`, a dog with nothing to bite or fetch runs into a horde up to N pixels from its player: a zombie with `[weapons]` `dog_horde` others within `dog_horde_spread` pixels. Dogs take no damage, so a charge costs only the time away. The farm dog has all three on, with `charge 160`.
- `does sprayer` wets everything in a cone `range` long and `spread` degrees wide along the player's heading, for `damage` and `knockback`, once anything is in it. With `soak`, that wets it in fuel.
- `does lob` throws `count` at a crowd within `range`. `lands` sets what happens there, with its `damage`, `area`, `duration` and `slow`: `blast` (the default), `fire`, `pool` (a ring of fires that burns as one pool, with a flash and a soft boom), `flare` (a lit patch that burns, ringed as it lands) or `tacks`. The Molotov lands as a pool and the Flare gun as a flare. `does molotov` is also a lob, with `lands pool` and `bullet molotov` unless the section says otherwise, and `does flare` one with `lands flare` and `bullet flare`; a `[molotov]` or `[flare]` section with no `does` is the same. A blast lands far enough out that its thrower stands clear of its hurt, `tuning.txt`'s `[blast] near` of its radius plus `[blast] clear` pixels.

Any weapon's `soak` line wets each zombie its hits, bullets and burner flame reach, crows, dogs and drones included, for that many seconds. Fire pools, tacks, throws and blasts don't soak. Fire then burns a soaked zombie `soak_burn` times hotter and longer, credited to whoever lit it. A burning soaked zombie sets soaked zombies within `soak_spread` alight, and a blast lights the soaked ones it catches. The Kerosene sprayer is `does sprayer` with `soak`.

Any weapon can also take:

| Line | Sets |
|---|---|
| `effect NAME` | An `effects.txt` effect in place of its behavior's own. A lob plays it where it lands. |
| `bullet NAME` | An `effects.txt` section its bullets fly as. A lob without one flies as the grenade. |
| `sound NAME` | The sound group it plays: `NAME.ogg`, `NAME-2.ogg` and on in a pack's `sounds/` folder or the sounds folder. NAME takes lowercase letters, digits, `_` and `-`, and can't end in `-N`. `shot`, `blast`, `slash`, `zap`, `bark` and `throw` have a synth voice of their own; any other group with no clips plays the behavior's own sound. |
| `sound_every N` | Plays its sound once every N rounds, for a recording of several shots, such as a drone's three-round burst. A burst counts from its first round again. 1 when left out. |
| `sound_after NAME` | A sound group that follows its own sound, such as a bolt worked after a rifle shot. Jumper cables also play it again and again while their current runs. A group with no clips plays nothing. |
| `sound_delay SECONDS` | How long `sound_after` waits after the sound. 0.4 when left out. |
| `arc PIXELS` | For a gun, how high its shots climb on the way to their target before they dive onto it. While higher than 6 pixels a shot flies over zombies and cover. Left out or 0, it flies level. The bottle rockets have `arc 40`. |
| `sound_hit NAME` | A sound group its shots play where they hit a zombie, its shots' pops play, and its throws play where they land, in place of the thud or boom. A group with no clips plays nothing. |
| `kick N`, `punch N`, `shake N` | The camera's kick back, punch in and shake on each attack |
| `flash R G B REACH SECONDS` | A flash of light on each attack. A color above 1 is brighter than white. REACH is in tiles. |

An `effect`, `bullet` or `patch` must name a section of the pack's own `effects.txt`, or of the game's when the pack has none. The packer and the editors refuse any other name, giving the `powerups.txt` line.

#### A player's own weapons

Without a `player` line, a powerup is every player's, as before. With `player ID`, it belongs to the player card `[ID]` alone. Picking any other player leaves it out of:

- level-up cards, finds and chests;
- the unlock count and **Next to find** on the title, and **Powerups unlocked** on Stats;
- the starting kit: another player card's `start` line passes over it.

The game's own `start` lines can't name one player's weapon, and a filler can't have a `player` line. A run's history still shows what that run carried. The title's problems list a `player` line naming a card no pack brings.

For the Kuldeep pack, `player kd` in `[urumi]` and `[desi_katta]` keeps both with `PLAYER_KD`.

In either editor, the weapon's Data page has a **player** row: < and > step through the player cards, and **Everyone** takes the line out. On the Lines view, the `player` line steps the same way. A player card's Stats page lists only the weapons it can start with.

### enemies.txt

Each `[id]` section is one kind of zombie:

| Key | Sets |
|---|---|
| `name` | Its name on the Enemies page |
| `about` | One sentence on what to expect, up to 80 Latin letters, digits and plain punctuation |
| `look` | Its sprites from the game's art. A card leaves this out. |
| `walk` | On a card, walking frames per facing, 1 to 8. Default 3. |
| `hp` | Health at dusk. It grows through the night. |
| `speed` | Pixels a second |
| `damage` | A bite |
| `xp` | The hearts it drops |
| `mass` | Divides knockback |
| `gibs` | Blood specks when it dies |
| `sound` | Its death sound. Default `kill-<id>`. |
| `after` | The earliest minute it arrives |
| `chance` | It arrives on a roll under this, from 0 to 1, that no kind above it takes. Default 1. |
| `per_minute` | Added to `chance` each minute |
| `charge` | Its speed multiple within `tuning.txt`'s `charge_reach`. Default 1. |
| `ranged` | How near it stops to spit, up to 160. Default 0, a biter. |
| `shot` | The `effects.txt` section its shot plays. Default `spit`. |
| `shot_speed` | Pixels a second its shot flies, 20 to 300. Default 0: `tuning.txt`'s `spit_speed`. |
| `shot_every` | Seconds between its shots, 0.5 to 30. Default 0: `tuning.txt`'s `spit_every`. |
| `burrow` | Seconds it stays up before it tunnels again, up to 60. Default 0, never. |
| `rise_bite` | The share of its bite it lands while still climbing out, rooted, times `tuning.txt`'s `rise_bite`. 0 is harmless until it's out. Default 1. |
| `depth`, `outline` | How its depth and outline draw in the 3D view. See [Depth and outline](#depth-and-outline). Its sprites' own when left out. |
| `blood` | Its blood color as `RRGGBB`. Default: `effects.txt`'s `blood`. |
| `heavy` | A crit or hard hit roots it, and its death shakes the screen |
| `leader` | A horde's leader, which carries the chest, is one of these |
| `harvester` | Dawn's Harvester wears its sprites |

Each arriving zombie rolls a number from 0 to 1 and becomes the first kind, top to bottom, whose chance is above the roll. So a kind's share of arrivals is what its chance adds past the highest chance above it: under a `[big]` of 0.15, a `chance` of 0.2 is 5% of them. The Enemies page shows each kind's share over the night. Put the rarest kinds first, and end on one with no chance. A fallen player rises as the last kind.

- A `ranged` zombie walks in until it is that near with a clear shot, then stands and spits. It stands for half a second before each shot, the first included, or half of `shot_every` if that is shorter. The first half of its attack frames play as it raises the shot, and the rest as the shot leaves. Each shot does its `damage` and splashes on cover. By default it flies slower than the player walks.
- `shot` gives a ranged zombie a projectile of its own. An unknown name is an error, which leaves a card out. Its section needs an `art` sprite; a shot style isn't drawn. A sprite wider than tall points along its flight on both screens, so draw it pointing right. Any other faces the camera in the 3D view. `[spit]` takes the zombie's `blood` color, and a shot of another name keeps its art's colors.

  A pack brings a shot as a prop, `props/thorn.prop.png`, and a section for it in `add/effects.txt`:

  ```
  [thorn]
  art PROP_THORN
  fps 8
  ```

  The enemy card's text then names it:

  ```
  [thrower]
  name       Thrower
  ranged     90
  shot       thorn
  shot_speed 60
  shot_every 2
  attack     6
  ```
- A `burrow` zombie tunnels as a moving dirt mound that nothing can hit, chewing through fences in its way and following lures and a swarm's leader as walking zombies do. Within `burrow_reach` of the player, it breaks out and climbs out over `rise` seconds, biting as its `rise_bite` allows. `[mound]` and `[mound_breaks]` in `effects.txt` set its look.

### strings.txt

The words the game itself says, in English and Spanish. The languages come first, then each `[section]` holds a line for each key in each language:

```
language en English
language es Español

[menu]
play.en Play
play.es Jugar
```

- A pack needs only the lines it changes. To add a language, add its `language CODE NAME` line and its lines for each key; Settings then lists it. A key the language lacks shows in English.
- The card editor shows the whole file, and exports only its languages and the lines that change something.
- A line that changes a key's English drops the game's own translations of it, so your English shows in every language you don't translate it to, wherever the lines stand.
- Like every data file, the last pack's `strings.txt` replaces an earlier pack's whole: two packs' words don't combine.
- The game fills in `{0}`, `{1}` and so on, in any order, and replaces `{A}`, `{L1}`, `{Start}` and the like with the pad's own button names. In menus, `{A}` and `{B}` name the buttons that confirm and go back on that pad. Each language needs the same marks as English.
- The fonts draw Latin letters, accents included; the big pixel titles draw only Spanish's accents. A label too long for its place shrinks.
- It changes no rules: a replay plays in any language, and players in different languages can play online together. Online players still need the same mod packs, even one that changes only words.

Both editors list it on their Data pages.

### Other languages

Names and sentences in the other files stay in those files. A line after the English one, with the language's code, translates it:

| File | Lines |
|---|---|
| `powerups.txt`, and a difficulty in `tuning.txt` | `name.es`, `blurb.es` |
| `enemies.txt`, enemy cards and player cards | `name.es`, `about.es` |

Without one, the game's own translation still shows where the English is unchanged; otherwise the English shows. On a card's Stats page, the **EN** button switches Rename and About to the next of the game's own languages. For a language a pack adds, put `name.fr` and `about.fr` in the text the card is [made from](#the-packer).

Maps, props and mod packs have one name in every language.
