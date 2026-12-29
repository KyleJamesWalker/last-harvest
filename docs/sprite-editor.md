# Sprite editor

The sprite editor is the pixel editor for the game's own sprites, cards, props, maps and data files. It runs on macOS, or in a browser on an iPad served from the Mac. It builds the private art in, so it is never published. The public card editor is the same program without that art. The [game manual](guides/GAME_MANUAL.md#the-card-editor) covers the buttons the two editors share.

```sh
cargo run -p sprite-editor
SPRITE_EDITOR_OPEN=CAR_H cargo run -p sprite-editor   # open a sprite at launch
```

The left pane lists every sprite in the catalog. The right panes show the open sprite as the game draws it: in the 2.5D view, and on the map. The 2.5D view counts the quads the sprite draws with, to compare stands and drawings by cost.

## Saving

Save writes each frame to `assets/private/sprites/NAME/0.png`, `1.png` and so on. `LAST_HARVEST_SPRITES` sets another folder.

A star after the name marks unsaved changes. Undoing back to the last save clears it.

- A changed stand goes to the sprite's line in `crates/game/art.txt`, such as `@prop 12`, `@fold 20`, `@slab 10`, `@figure` or `@ground`. A new sprite keeps its stand in `stand.txt` in its folder.
- A carved sprite keeps `south.png`, `east.png`, and the optional `footprint.png`, `roof.png`, `north.png` and `west.png`, with `carve` in `stand.txt`. A build without them, such as a fresh clone, stands it as a slab.
- Coats go in `paints.txt`.
- A see-through sprite keeps its [alpha](modding.md#alpha) in `alpha.txt`, and its [depth and outline](modding.md#depth-and-outline) in `depth.txt`, `outline.txt` and `top.png`.
- A prop keeps its frames' [backs](modding.md#backs) in `back0.png`, `back1.png` and so on.
- The next build packs a saved sprite in place of its placeholder in `art.txt`. A folder whose name is not in `art.txt` becomes a new sprite, `art::NAME`, for the code to use.
- Delete a sprite's folder to go back to its placeholder.

The game's art is private. Commit sprites in the `assets/private` submodule and push them there.

## Keys

| Action | Input |
|---|---|
| Draw, erase, fill | B, E, G, or the tool buttons. B again swaps the pencil and the eraser. |
| Swap back to the previous color | X |
| Draw a line, box or oval | The Line, Box and Oval buttons, then drag. Hold Shift as the drag starts to fill a shape or keep a line straight. |
| Draw a straight line | Shift-click with the pencil or eraser, from the last pixel drawn |
| Pick a color | Hold I or Option and click. Right-click always picks. |
| Search the sprite list | `/`, then type part of a name; a ground code's own name, such as Grass, finds it too. Enter opens the first match. Esc, or a tap off the list, clears the filter. |
| Mirror strokes left to right | M |
| Show the previous frame faintly | O, or Onion |
| Draw at finer pixels, same size in the game | Detail - and + step through `0.5`, `1`, `2` and `4`, up to `2` on a card. A new sprite is at `1`, 2 of its pixels to a game pixel. Going coarser keeps each block's most common color. See [Detail](modding.md#detail). |
| Draw a sprite or prop see-through | Alpha - and + step the frame on show by a tenth, from 0.1 to 1. Shift steps every frame. |
| Color a sprite's depth in the 3D view | Depth, in the 2.5D view, steps through `edge`, `black`, `tops` and `tops+sides`, on a sprite that stands as a Prop (unfolded) or a Figure and on any card. The last two open its [Top strip](modding.md#depth-and-outline), which starts in the colors its tops have now: paint each column from front, the first row, to back. The Top thumbnail beside the frames opens it again, the strip gains and loses rows with the prop's Depth, and Delete drops it. |
| Draw a frame's back | The Back thumbnail beside the frames, on a sprite that stands as a Prop, folded or not. Each frame has its own [back](modding.md#backs): its `+` starts it as the front, mirrored, and Delete drops it. |
| Outline a sprite in the 3D view | Outline, beside it, steps through `none`, `thin` and `full`. On a zombie's or player's `_FRONT` sprite, Depth and Outline cover the figure's other parts too, but each part has its own strip. |
| Place a player's ready grenade | W, or Grenade, on a player's walking part, then click. The first click sets every frame, a later click sets the frame on show, and Shift-click sets every frame. |
| Compare a sprite with its family | C, or Compare |
| Draw flash, hurt or dead frames from the walk | Generate, on a `_FLASH`, `_HURT` or `_DEAD` sprite. A three-frame `<KIND>_DEAD` sprite gives that kind its own corpse, and `<KIND>_ATKFRONT`, `_ATKSIDE` and `_ATKBACK` sprites its own attack. |
| Select, then move | S, then drag inside. The arrows nudge 1 pixel, or 8 with Shift. |
| Copy, cut, paste | Cmd+C, Cmd+X, Cmd+V. A paste floats until Enter, Esc or a click outside. |
| Delete the selection | Delete or Backspace |
| Undo, redo | Cmd+Z, Cmd+Shift+Z |
| Next and previous sprite | J and K |
| Previous and next frame | H and L, or Left and Right with nothing selected |
| Play the animation | Space |
| New sprite, or a copy | New, Copy, then a name and Enter or Create. Esc, Cancel or a tap outside the box backs out. |
| Resize every frame | W and H - and +, 8 at a time with Shift. The bottom center stays put. |
| Browse earlier versions | R, or History |
| Save | Cmd+S |
| Screenshot the window | F12, into `target/` |

In the previews, drag the 2.5D view to walk around and scroll to move closer. Drag on the map preview to move the sprite, and hold it at the edge to scroll; the 2.5D view follows, and Back to start returns it. Scroll it to zoom. The Night slider in the 2.5D view lights both previews as the game does that long after dusk; the light only changes in the last three minutes before dawn.

The previews stand every page on your own `ground.txt` and `farm.txt` once they are saved, with the sky and props those name. A page whose own pictures leave no room for the props shows without them.

## Stands

A stand sets how a sprite stands in the 3D view. Pick one under "Stands in 3D as".

| Stand | Shape | Suits |
|---|---|---|
| Prop | Upright and fixed to the map, extruded to a set depth. A fold makes the rows above the fold line lie flat as a roof. | Walls, and buildings drawn with the roof seen from above |
| Slab | Flat at a height, its edges drawn down to the ground. Float lifts it off the ground as a plate. | Sprites drawn from above, such as cars |
| Figure | Turns to face the camera. Float lifts it off the ground. A Top drawing can color each column's top. | Characters |
| Ground | Flat on the ground | Tiles and stains |
| Carve | A solid where three views agree. See [Carving](#carving). | Shapes with depth, such as a car with a cabin |
| Turned | Upright like a prop, but running north to south. Draw it seen from the east, south on the left. | Pieces drawn from above, such as a fence's sides |

### Carving

A carved sprite adds a south view (west on the left) and an east view (south on the left) beside its frames. Carve starts both as a plain block to erase into shape, and the height buttons set their height. The solid is every voxel all three views agree on. Each face takes its color from the view that looks at it.

Optional drawings refine it. Add each with its + tile, and remove it with Delete.

- **Footprint:** a copy of the sprite to erase into its true outline from above, when the sprite's outline differs. Only its clear pixels count.
- **Top:** colors the top in place of the sprite.
- **North** and **West:** color those sides in place of the south and east views.

A ledge or underside that the view from above can't see, such as a step on a trunk under its leaves, takes its color from the side view that sees it.

Save warns when a carving is off its grid, with a block only part filled, which carves whole. **Show me** goes to the first picture to fix, its blocks marked pink. Orange marks a block the other views cut away.

Top, North and West change colors only, never the shape. A clear pixel keeps the color the side would have without the drawing.

### No 3D

**No 3D** leaves the current color out of the 3D view, while the map keeps it. Use it for a backdrop color that should not extrude.

### Coats

Coats repaint a sprite, so one drawing comes in several colors.

1. Pick a shade of the part that changes, such as a car's body, and press **Paint**. Repeat for each shade.
2. Press **Coats**, then **Add coat**. The coat takes the current color, and its darker shades follow the drawing's. Click a shade to give it the current color.
3. Click a coat's picture to preview it, or As drawn for the drawing's own colors.

The build packs every frame once in each coat, the first coat first, and repaints the views, footprint and top to match. The random farm picks among them, and on a map each copy wears the coat its tile picks unless it has a `frame N`.

### Palette

The palette is `crates/game/palette.txt`. A color outside it shows its code in yellow. A test fails on any color in the game's drawings or coats that the file does not list. Add a new color there first, with what it is for.

**Lospec** loads a palette from [Lospec](https://lospec.com/palette-list) by name, such as `endesga-32`. A blank name goes back to the game's palette. The sprite editor fetches it through the native app or the sprite server, because Lospec blocks fetches from a web page. **Palette file** loads a downloaded `.hex` file instead. A mod's art can use any palette.

## History

R, or History, lists the commits that touched the open sprite in the assets repository, newest first. For a card's part or a prop, it lists the commits that touched its PNG. The editor only reads from git.

- J and K step through versions, read-only on the canvas and in the previews.
- Enter or Restore brings one back as unsaved changes.
- Esc or Back returns to what was open.

## Cards, props and maps

The editor lists the cards, props and maps in `assets/private/`.

It also lists the ones in `assets/private/steam/`, which holds what only the store builds carry, in the same folders: `enemies/`, `players/`, `props/` and `maps/`. Each saves back where it came from. A new one starts among the game's own; move its file to `steam/` to keep it out of the free game. No free build or device sync reads that folder.

- **Enemy cards** list under Zombies and player cards under Players, after the game's own. An enemy card is nine sprites: `CARD_<ID>_FRONT`, `_SIDE` and `_BACK` walking, then `_FLASH`, `_HURT` and `_DEAD`, then `_ATKFRONT`, `_ATKSIDE` and `_ATKBACK` attacking. **Player cards** list as `PLAYER_CARD_<ID>_FRONT` and so on, with `_SHOOTFRONT`, `_SHOOTSIDE` and `_SHOOTBACK` in place of the attack parts.
    - Each part saves into its row of the card's PNG. Resizing one part resizes the whole card.
    - A walking part takes 1 to 8 frames, and the other walking parts follow its count. On a player card it takes 1 to 16, and the shooting parts follow it too.
    - An attack part takes 1 to 8 frames, and the other two follow its count. Drawing in any of them gives the card attacks, and clearing all three takes them away. A player card's shooting parts work the same, always as long as its walk.
    - A new card leaves the flash, hurt and dead parts clear for the game to draw. Generate draws them in, and Clear empties them again.
    - New with a name starting `CARD_` starts a card. Copy on a part copies the whole card under a new id.
    - The Stats page (T) works as in the card editor.
- **Props** list with the game's own sprites, by what draws them: a tile of `ground.txt` under Ground, a powerup's icon under Icons, an effect's picture under Weapons and shots, and the rest under Buildings and props. The editor shows a prop's name without its `PROP_`, unless the game has a sprite of that name; maps and data files write it in full. The stand, fps, Cover, Broken frame, HP and Blocks buttons set the prop's text. New with a name starting `PROP_` starts one, and `PROP_SKY_` a [sky](modding.md#maps), which lists under Skies. Drop a PNG of the whole horizon on the window to cut it into an open sky's frames.
- **Maps** list as `MAP_<ID>`. New with a name starting `MAP_` starts a dirt map in `assets/private/maps/`. The map tools match the card editor's.
- **Delete** in the top row removes the open card, prop or map from `assets/private/`. Press it twice. The game's own sprites have no Delete.

A sprite that a `ground.txt` crop line names shows its place in the crop over the canvas, such as "Crop: north end of a Corn run (ground c)". Data opens that ground code. The line says when the sprite stands only on the map or only in 3D, by the code's `crop_3d` line. The 2.5D view and the map stand the crop in a field 3 tiles wide and 4 deep, in place of the sprite: its top, two middles and its bottom, picked as a map picks them. The map draws `crop`, and the 2.5D view `crop_3d`, `tall` cards high, swaying by `sway`. The open piece shows as drawn, and the other two as saved. See [Making a crop](modding.md#making-a-crop).

A sprite that a `ground.txt` or a farm's ground names as an `edge` or `corner` says over the canvas which sides the frame on show is for, such as "Edge of Sea (ground ~): joins N, E; other ground S, W".

Play and the 2.5D view run each sprite at the game's speed: a zombie's walk by its `speed`, the player's by its steps, a crow's peck, and the `fps` in `effects.txt`, `farm.txt` or a prop. They read `enemies.txt`, `tuning.txt` and the rest as last saved, so a speed changed on a Data page shows the next time the sprite opens. An attack plays at the speed of its swing after a bite; in the game the first half follows how close the zombie is. The fps buttons change only the preview, except on a prop.

The game's own sprites follow the card rules where the game needs them. A zombie's walk and attack take 1 to 8 frames, its flash, hurt and dead parts take 3.

The player's walk takes 1 to 8 frames: the standing frame, then the steps. A cycle covers the same ground however many steps it has, so more steps play faster. `PLAYER_FLASH`, which blinks after a hit, takes one frame per facing, or one for each walking frame: all of front's, then side's, then back's. `PLAYER_SHOOT`, the walk with a gun up, takes one frame of the walk's size for each walking frame in the same order; with any other count or size, the player walks as usual while shooting. `PLAYER_HURT` takes 3.

## Data pages

The Data pages work as in the card editor. A ground code's page shows a patch of it, as edited, in the previews, and a farm's `[light]` page lights them as edited. Save writes the file into `crates/game/` only when the game would read it. Try it builds the `last-harvest` binary beside the editor, so the game packs the sprites as saved, then starts it on the range.

## Sounds

The Sounds heading in the list holds the recorder, every sound file in `assets/private/sounds/`, and every take. A take is one recording kept as it came in, as FLAC, with its tags, credit, license and note. A sound is a take plus a recipe of edits, rendered to `<name>.ogg`. The recipe and the takes live in `assets/private/sounds-src/`, so a sound can be edited again later. Commit them in the submodule with the Ogg.

- **Record and import** records from the default microphone. Make each sound with a breath of quiet between, then Keep N takes saves each sound found between the quiet as its own take, numbered from Name new takes and tagged by Tag new takes. Quiet and Gap set what counts as quiet. Click a band to hear that sound. Drag across sounds you don't want and press Drop the span to leave them out, or Keep the span as a take to keep just that. Discard all takes two presses, and Cmd+Z brings back a discarded recording, one recorded over, or a dropped span. Drop a WAV, Ogg or FLAC file on the window to keep it as a take.
- **A take's page** plays the take, keeps a span dragged across the waveform as a new take, splits the take at its quiet, and makes a sound from it. A new sound starts trimmed to where the take is loud, centered, at a -1 dB peak and faded out.
- **A sound's page** shows its take, with the trim shaded, and the result. Add an edit from the list on the right. The edits run top to bottom, and -/+ steps each number (Shift for a tenth step). Trim to the span sets the trim from a span dragged on the take. Compare plays the saved file, then the edit. New variant copies the recipe to the next free `-2`, `-3` name.
- **Audition** plays the sound six times the way the game plays its cue: a variation picked at random each time, a few percent sharp or flat, over the ambience. Placed pans and fades each play as if from around the player. Plays and Every set the count and spacing. A spacing shorter than the sound overlaps the plays like rapid fire.
- A sound with no recipe yet plays and auditions as it is. Edit as a take keeps its file as a take and starts a recipe from it.

Save renders the recipe to Ogg. A sound may be at most 30 seconds, the longest the game plays; `music` and the `ambience` sounds, which stream, may be longer. Delete takes two presses and removes the take, or the sound file and its recipe. The recipe format is in [modding.md](modding.md#making-sounds-in-the-editors).

| Action | Input |
|---|---|
| Record or stop, on the recorder | R |
| Play, stop playing | Space, Esc |
| Audition | A |
| Undo, redo an edit | Cmd+Z, Cmd+Shift+Z |

## On an iPad

The same editor runs in a browser on an iPad on the Mac's network. Saves land in the Mac's `assets/private/sprites`, and History reads the same git log.

```sh
cargo install wasm-bindgen-cli --version <the version in Cargo.lock>
scripts/web-editor.sh                # build, then serve on port 8080
scripts/web-editor.sh --build-only   # build only
```

- The server prints the address to open, such as `http://192.168.1.20:8080/`. Add `?open=CAR_H` to start on a sprite.
- `SPRITE_SERVER_PORT` sets the port.
- The server also serves `target/web-game` under `/play/` for Try it. Build it with `scripts/web-game.sh`.
- Safari's Add to Home Screen gives the editor the whole screen. A hardware keyboard keeps the macOS shortcuts.

The build embeds the private art. The server answers only loopback, private-LAN and link-local addresses, so it refuses Tailscale clients (100.64.0.0/10). Never publish `target/web-editor` or expose the server to the internet. Anyone on the local network can open the editor and save sprites while it runs.

| Action | Touch |
|---|---|
| Draw | Apple Pencil, or a finger on the canvas |
| Zoom and pan the canvas | Pinch with two fingers. Fit resets it. |
| Turn the 2.5D view, move closer | Drag it, pinch it |
| Zoom the map | Pinch it |
| Move the sprite | Drag it over the map |
| Scroll the sprite list | Drag it. Tap a name to open it. |
| Keyboard shortcuts | The toolbar under the panes. Its Shift stays on until tapped again. |
| Shift for the next pencil press | Tap a Shift pad in a bottom corner. It lights until the pencil uses it. A second tap turns it off. |
| Name a sprite or search | Type in the field that appears |

## Remote control

`SPRITE_EDITOR_REMOTE` opens an HTTP door on `127.0.0.1` so a local program, such as an agent's MCP server, can drive the native editor while you watch. It refuses requests that carry an `Origin` header or another `Host`, so a web page can't reach it.

```sh
SPRITE_EDITOR_REMOTE=8792 SPRITE_EDITOR_OPEN=TRUCK cargo run -p sprite-editor
```

Add `SPRITE_EDITOR_HIDDEN=1` to run it with no window on screen, for scripts and agents. It never takes focus, plays no sound, opens no microphone and starts no game, and it runs at the usual rate until its process is stopped. Without a free port in `SPRITE_EDITOR_REMOTE` it doesn't start. `GET /shot.png` still shows the window.

Each redraw is one undo step and nothing saves until a save is asked for, so Cmd+Z takes any change back. A redraw waits while you're mid-stroke, have a pasted selection floating, browse history or have a page open, and opening another sprite waits for unsaved changes. While a question is up, `/press` on anything but its answers, and `/open`, answer 409 and say what waits; its keys still answer it.

| Call | Does |
|---|---|
| `GET /state` | The open sprite, its pictures and sizes, the one on show, the status line and any text being typed |
| `GET /surface/<pic>`, `PUT /surface/<pic>` | Read or redraw a picture as a PNG of the same size. A picture is a frame number, or `south`, `east`, `footprint`, `top`, `roof`, `north`, `west` or `back`, the back of the frame on show. |
| `POST /show/<pic>`, `POST /add/<pic>`, `POST /open/<NAME>` | Show a picture, add a carving's optional picture as its + tile does, open another sprite |
| `GET /buttons`, `POST /press` | List every button on show; press one by index, action or a label only it has. `?shift` presses as Shift-click. While a question is up, such as the one over unsaved changes, both know only its answers. |
| `GET /bar`, `POST /bar`, `POST /bar/name` | The desktop mod editor's top bar: read the pack's name, the buttons and what the editor last said; press the button the body names; name the pack |
| `POST /import?name=<file name>` | Mod editor: take in the pack, card, prop, map or sky picture in the body, as Import does. A plain PNG goes to the page of pictures, one a call. |
| `GET /pictures` | Mod editor: the [pictures waiting to be props](guides/GAME_MANUAL.md#turn-pictures-into-props), one a line: number, file, name, frames, detail, size, then `ready`, `replaces`, `fix` or `out`, and why. `GET /buttons` lists the buttons of the ones on show, such as `Picture(Frames(3, 1))`; `Picture(Name(3))` waits for `POST /text`, and `Keep all` keeps them. |
| `GET /export`, `GET /export/all` | Mod editor: the file Export or Export all makes, as saved, its name in `Content-Disposition`. Nothing is written to disk or downloaded. |
| `POST /key/<key>`, `POST /text` | Send a shortcut by name (`save`, `undo`, `slash`, a letter); replace the text in the field waiting for it. While a line is typed, `left`, `right`, `home`, `end` and `delete` move and edit at its cursor, as does a letter. |
| `POST /click?x=&y=`, `POST /drag?x=&y=&x1=&y1=` | Click or drag on canvas pixels with the tool in hand. On an open map, x and y are tiles and the map tool in hand paints, places or erases; press `MapTool(...)` and `Ground(<code>)` to pick them. |
| `POST /view?yaw=&closer=&night=&right=&down=`, `GET /shot.png` | Turn the 2.5D view, light it as `night` minutes after dusk, and move the sprite over the map by game pixels; a screenshot of the window |

An import answers with a `result` line, what the editor says, and a `left out <file>: <why>` line for each file it couldn't keep:

| Status, result | Means |
|---|---|
| 200 `in` | All of it came in |
| 200 `part` | Some was left out |
| 202 `waiting` | It is held behind the open page's unsaved changes: `POST /key/s` saves them, `/key/d` drops them and `/key/escape` leaves the file out; the answer's `status` line says how it went |
| 202 `page` | A plain PNG waits on the page of pictures for Keep all |
| 409 | Not taken: the artist is mid-stroke, or a question is open |
| 422 `refused` | Nothing in it could be kept |

An export answers 409 while the open work is unsaved and 404 when there is nothing to export. A body may be up to 128 MB; more is refused with 413. The sprite editor refuses both calls, except that an open sky takes a picture for its horizon. In a browser, a sound that doesn't fit the page's storage shows on the status line a moment after the answer.

The sound pages add calls under `/sound/`. Edits through them are undo steps, and none saves a sound. Recording, keeping takes and importing keep takes, as their buttons do. `tools/sound-mcp` wraps these calls as MCP tools; see its [README](../tools/sound-mcp/README.md).

| Call | Does |
|---|---|
| `GET /sound/list?q=`, `GET /sound/kinds` | Every sound and take, takes narrowed to those whose id, tags, credit or note hold every word; every edit a recipe can hold, with its ranges |
| `POST /sound/open/<NAME>`, `GET /sound/state` | Open `SOUNDS`, `SOUND_<NAME>` or `TAKE_<ID>`; the page's lengths, peaks, RMS, pitch, recipe and the sounds found between quiet |
| `PUT /sound/recipe`, `POST /sound/edit`, `POST /sound/select?from=&to=` | Replace the recipe, add one edit line, pick a span on the take in seconds |
| `GET /sound/wave.png`, `GET /sound/spectrogram.png`, `GET /sound/sound.wav` | The result, or the take with `?which=take`, as a picture or a WAV |
| `POST /sound/play?which=`, `POST /sound/stop` | Play `result`, `take`, `audition` or `compare` |
| `POST /sound/variants?n=&spread=` | Play n versions pitched from -spread to +spread semitones in turn, and describe each |
| `POST /sound/record`, `POST /sound/record/stop`, `POST /sound/keep?base=&tags=` | Record on the recorder, then keep what it found as takes; `&whole` keeps it all |
| `POST /sound/import?path=` | Keep a sound file on this machine as a take |

The card editor in a browser opens the same door through `tools/editor_relay.py`, which serves the page and relays each request to it:

```sh
scripts/mod-editor.sh --remote   # then open http://127.0.0.1:8094/?remote
```

Only the page opened with `?remote` answers, and only while it stays open. It adds two calls for its toolbar: `GET /acts` lists the buttons on show, and `POST /act/<name>` presses one by its name, such as `export-all`. A browser may block the tab `play-pack` opens this way until you allow pop-ups for the page. `GET /shot.png` pictures the panes, without the toolbar.

## The mod editor in a window

`cargo run -p sprite-editor --no-default-features --features modding` opens the card editor as a desktop program, with the browser one's rules and none of the game's art built in.

| Variable | Default, beside the program | Holds |
|---|---|---|
| `LAST_HARVEST_PAK` | `data/game_data.pak` | The game data for the previews and the game's sounds |
| `LAST_HARVEST_MODS` | `data/mods` | Where Export all puts the pack |
| `LAST_HARVEST_EDITOR` | `editor` | The player's work, a file for each card, prop, map, data file and sound |

One editor opens a work folder at a time. Export all replaces its own earlier pack, never another of the same name.

**Play pack** starts a night with everything saved, on the open map or as the open player card. It asks you to save first when the open page has changes.

- It runs the `last-harvest` program beside the editor with [`--try`](development.md#try-a-pack), on a temporary folder that holds the pack. No other pack or loose card plays, nothing is locked, and your own save gives only its settings, such as volume and controls.
- The night keeps nothing: no records, unlocks, play stats, replays or screenshots, and your mods folder isn't touched.
- The status line shows the game's reason when it can't play the pack, or when it leaves part of it out.
- One game runs at a time: pressing Play pack again closes the last one, and so does closing the editor. The folder goes with the game, and one that a crash left goes at the next start.

From a source checkout, build both programs with the same profile: `cargo build -p last-harvest`, then the editor.

A gamepad works the whole window, with a keyboard on screen while something is typed:

| Pad (Xbox names) | Does |
|---|---|
| Left stick; right stick | Moves the pointer, slower the lighter the push; scrolls |
| A or RT; X | Left click; right click |
| B; Start; Back | Escape; save; search |
| LB; RB | Undo; redo |
| LT held | Shift; with LB, RB and Back it copies, pastes and cuts |
| Y held | Picks a color |
| D-pad; right stick pressed | Arrow keys; play |

Import, Death sound and Palette then pick from a list of files inside the window, where Import can take every picture in a folder, and Export saves to the Downloads folder, never over a file there.

`SPRITE_EDITOR_SHOT` and `SPRITE_EDITOR_REMOTE` work as in the sprite editor.
