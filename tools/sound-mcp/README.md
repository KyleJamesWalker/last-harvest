# Sound MCP

An MCP server that drives the sprite editor's sound pages (and the card editor's) through the editor's local remote door, so an agent can list and tag takes, edit a recipe, look at waveforms and spectrograms, read loudness and pitch, and play results on the Mac while the artist listens.

```sh
SPRITE_EDITOR_REMOTE=8792 cargo run -p sprite-editor     # or: scripts/mod-editor.sh --remote
claude mcp add last-harvest-sound -- uv run "$PWD/tools/sound-mcp/server.py"
uv run tools/sound-mcp/server.py --check                 # prints the open sound page's state
```

`SPRITE_EDITOR_URL` points it at another door. Its tools map one to one onto the door's `/sound/` calls; `sound_kinds` lists every edit a recipe can hold. Edits are undo steps and nothing saves a sound: the artist presses Save. Recording, keeping takes and importing keep takes, as the editor's own buttons do.
