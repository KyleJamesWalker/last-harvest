# /// script
# requires-python = ">=3.11"
# dependencies = ["mcp>=1.2,<2"]
# [[tool.uv.index]]
# url = "https://pypi.org/simple"
# default = true
# ///
"""Sound MCP server: drives the sprite editor's sound pages through its remote door.

Start the editor with SPRITE_EDITOR_REMOTE=8792 (or the card editor with scripts/mod-editor.sh --remote), then
run this with `uv run tools/sound-mcp/server.py`. Edits are undo steps the artist keeps with Save; recording,
keeping takes and importing keep takes as the editor's own buttons do.
"""
import os
import sys
import urllib.error
import urllib.parse
import urllib.request

from mcp.server.fastmcp import FastMCP, Image

EDITOR = os.environ.get("SPRITE_EDITOR_URL", "http://127.0.0.1:8792")
mcp = FastMCP("last-harvest-sound")


def door(method: str, path: str, body: bytes | None = None) -> tuple[int, bytes]:
    req = urllib.request.Request(EDITOR + path, data=body, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as r:
            return r.status, r.read()
    except urllib.error.HTTPError as e:
        return e.code, e.read()
    except urllib.error.URLError as e:
        return 0, f"the editor isn't answering at {EDITOR}: {e.reason}".encode()


def said(method: str, path: str, body: bytes | None = None) -> str:
    status, out = door(method, path, body)
    text = out.decode("utf-8", "replace")
    return text if status == 200 else f"[{status}] {text}"


def q(**kw) -> str:
    """A query string; True is a bare flag, and empty or False values are left out."""
    parts = [k if v is True else f"{k}={urllib.parse.quote_plus(str(v))}" for k, v in kw.items() if not (v is None or v is False or v == "")]
    return "?" + "&".join(parts) if parts else ""


def list_name(name: str) -> str:
    """recorder, groan-5, take:moan-001, or a list name as the editor shows it."""
    if name.lower() in ("recorder", "record", "sounds"):
        return "SOUNDS"
    if name.lower().startswith("take:"):
        return "TAKE_" + name[5:].upper()
    if name.startswith(("SOUND_", "TAKE_")):
        return name
    return "SOUND_" + name.upper()


@mcp.tool()
def sound_list(query: str = "") -> str:
    """Every sound (with or without a recipe) and every take; a query keeps takes whose id, tags, credit or note hold every word."""
    return said("GET", "/sound/list" + q(q=query))


@mcp.tool()
def sound_kinds() -> str:
    """Every edit a recipe can hold, with its numbers' ranges, steps and defaults."""
    return said("GET", "/sound/kinds")


@mcp.tool()
def sound_open(name: str) -> str:
    """Opens the recorder ('recorder'), a sound ('groan-5') or a take ('take:moan-001'). Refused while the open page has unsaved changes."""
    return said("POST", "/sound/open/" + urllib.parse.quote(list_name(name)))


@mcp.tool()
def sound_state() -> str:
    """The open sound page: its take's and result's length, peak, RMS and pitch, the recipe, the sounds found between quiet, the picked span, and the last status."""
    return said("GET", "/sound/state")


@mcp.tool()
def sound_set_recipe(recipe: str) -> str:
    """Replaces the open sound's recipe (a 'take ID' line then one edit a line) as one undo step, and renders it."""
    return said("PUT", "/sound/recipe", recipe.encode())


@mcp.tool()
def sound_add_edit(line: str) -> str:
    """Adds one edit line, such as 'pitch -3' or 'layer growl-002 0.05 -6', to the end of the open sound's recipe."""
    return said("POST", "/sound/edit", line.encode())


@mcp.tool()
def sound_select(start: float = 0.0, end: float = 0.0) -> str:
    """Picks the span from start to end seconds on the take, for Trim to the span or Keep the span; end <= start clears it."""
    return said("POST", "/sound/select" + q(**{"from": start, "to": end}))


def picture(path: str) -> Image:
    status, out = door("GET", path)
    if status != 200:
        raise RuntimeError(f"[{status}] {out.decode('utf-8', 'replace')}")
    return Image(data=out, format="png")


@mcp.tool()
def sound_waveform(which: str = "result", width: int = 800, height: int = 200) -> Image:
    """The waveform of the open sound's 'result' or its 'take' (or the recording), the picked span shaded."""
    return picture("/sound/wave.png" + q(which=which, w=width, h=height))


@mcp.tool()
def sound_spectrogram(which: str = "result", width: int = 600, height: int = 256) -> Image:
    """Loudness over time (across) and pitch (up, 40 Hz at the bottom): hiss shows as a haze to the top, hum as a line at the bottom."""
    return picture("/sound/spectrogram.png" + q(which=which, w=width, h=height))


@mcp.tool()
def sound_play(which: str = "result") -> str:
    """Plays on the Mac: 'result', 'take', 'audition' (as the game plays the cue, variations picked at random, over the ambience) or 'compare' (saved file, then the edit)."""
    return said("POST", "/sound/play" + q(which=which))


@mcp.tool()
def sound_stop() -> str:
    """Stops what is playing."""
    return said("POST", "/sound/stop")


@mcp.tool()
def sound_variants(n: int = 4, spread: float = 2.0) -> str:
    """Plays n versions of the open sound pitched evenly from -spread to +spread semitones, one after another, and describes each. None is kept: add the pitch line the artist picks with sound_add_edit."""
    return said("POST", "/sound/variants" + q(n=n, spread=spread))


@mcp.tool()
def sound_record_start() -> str:
    """Starts recording from the Mac's microphone; the recorder page must be open."""
    return said("POST", "/sound/record")


@mcp.tool()
def sound_record_stop() -> str:
    """Stops recording and finds each sound between quiet gaps."""
    return said("POST", "/sound/record/stop")


@mcp.tool()
def sound_keep_takes(base: str = "", tags: str = "", whole: bool = False) -> str:
    """Keeps the sounds found in the recording or open take as numbered takes from base (such as 'moan'), tagged; whole keeps it all as one take."""
    return said("POST", "/sound/keep" + q(base=base, tags=tags, whole=whole))


@mcp.tool()
def sound_import(path: str) -> str:
    """Keeps a WAV, Ogg or FLAC file on this machine as a new take and opens it."""
    return said("POST", "/sound/import" + q(path=path))


@mcp.tool()
def sound_press(label: str, shift: bool = False) -> str:
    """Presses one of the page's buttons by its label, as the editor's buttons list names it."""
    return said("POST", "/press" + q(shift=shift), label.encode())


@mcp.tool()
def sound_buttons() -> str:
    """The page's buttons, by label."""
    return said("GET", "/buttons")


@mcp.tool()
def sound_screenshot() -> Image:
    """A picture of the editor's window (the macOS editor only)."""
    return picture("/shot.png")


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        print(said("GET", "/sound/state"))
    else:
        mcp.run()
