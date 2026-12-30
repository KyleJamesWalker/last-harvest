//! The editing pane: sprite list, pixel canvas, tools, palette and frames, laid out on a 1024x768 canvas.

use std::rc::Rc;

use last_harvest_game::art::{self, Art};
use last_harvest_game::detail::Detail;
use last_harvest_game::worn::{self, Worn};
use last_harvest_game::{Align, Canvas, Color, Depth, FIGURE_DEPTH, Outline, Stand, Style, alpha};

use crate::history::Commit;
use crate::sprite::{self, CLEAR, Frame, Rgba, Sprite};
use crate::store::Store;
use crate::typing;

mod cards;
mod coats;
mod crops;
mod edges;
mod maps;
#[cfg(test)]
pub(crate) use maps::prop_tests::SETS_PROPS;
mod pace;
mod palette;
mod pictures;
mod remote;
mod skies;
mod sounds;
mod tables;
mod tints;
mod weapons;

pub use cards::{Files, Incoming, Went};
use cards::{HeldImport, Took};
use crops::Crop;
use maps::{MapEdit, MapTool, PROP_HP_Y, PROP_PALETTE_ROWS};
use pictures::{PictureAct, Pictures};
pub use sounds::Playback;
use sounds::SoundEdit;
use tables::DataEdit;

const UNDO_DEPTH: usize = 100;
const LIST: Rect = Rect {
    x: 8.0,
    y: 52.0,
    w: 200.0,
    h: 690.0,
};
const LIST_ROW: f32 = 22.0;
/// What a press that needs an open sprite says without one.
const NONE_OPEN: &str = "Pick a sprite from the list, or press N for a new one";
const CANVAS: Rect = Rect {
    x: 216.0,
    y: 52.0,
    w: 560.0,
    h: 560.0,
};
const SIDE_X: f32 = 784.0;
const SIDE_W: f32 = 232.0;
const SWATCH: f32 = 23.0;
const THUMB: f32 = 64.0;
/// How many of a sprite's family Compare lays out at once.
const FAMILY_MAX: usize = 6;
/// How opaque Onion draws the previous frame.
const ONION: f32 = 0.3;
/// The most pixels a side a sprite can be resized to, however fine; its most in the game is half that.
const MAX_SIZE: usize = 256;
const STANDS: [&str; 6] = ["Prop", "Slab", "Figure", "Ground", "Carve", "Turned"];
const CARVE: u8 = 4;
const TURNED: u8 = 5;
const VIEW_NAMES: [&str; 8] = [
    "South view",
    "East view",
    "Footprint",
    "Top",
    "Top",
    "North view",
    "West view",
    "Back",
];
/// Each view's name on its thumbnail.
const VIEW_LABELS: [&str; 8] = [
    "South",
    "East",
    "Footprint",
    "Top",
    "Top",
    "North",
    "West",
    "Back",
];
const VIEW_HINTS: [&str; 8] = [
    "the sprite seen from the south: west on the left",
    "the sprite seen from the east: south on the left",
    "the outline from above: only opaque or clear counts",
    "the colors behind each column in 3D, front row first; clear leaves its own",
    "the colors on top in 3D; clear leaves the sprite's",
    "the sprite seen from the north: east on the left; clear leaves the south view's",
    "the sprite seen from the west: north on the left; clear leaves the east view's",
    "this frame seen from behind; clear leaves the front's, mirrored",
];
/// The most a capital letter or digit takes of a title's size across, on average over a name.
const TITLE_WIDTH: f32 = 0.66;
const FOOTPRINT: usize = 2;
/// The view that is a figure's or prop's Top strip.
const TOP: usize = 3;
/// A carving's top colors, and its north and west views.
const ROOF: usize = 4;
const NORTH: usize = 5;
const WEST: usize = 6;
/// What the frame on show shows from behind, for a prop; each frame has its own.
const BEHIND: usize = 7;
/// The pictures a carving may have or not, in the order they pack after its south and east views.
const CARVE_EXTRAS: [usize; 4] = [FOOTPRINT, ROOF, NORTH, WEST];
/// Every picture a sprite may have or not.
const OPTIONAL: [usize; 5] = [FOOTPRINT, TOP, ROOF, NORTH, WEST];
/// How a sprite stands, by its button: prop, slab, figure, ground, carve, turned.
const FIGURE: u8 = 2;
/// The row of the side pane that places a player's grenade, free beside a figure's stands or a card's Hurt and Kill.
const GRENADE_Y: f32 = 640.0;
/// The row that sets a sprite's detail, under the palette and over its stand.
const DETAIL_Y: f32 = 500.0;
/// How much higher the stand's rows sit while a game sprite shows only its settings.
const SETTINGS_UP: f32 = 262.0;
const DRAW_OWN: Rect = Rect {
    x: SIDE_X,
    y: 112.0,
    w: SIDE_W,
    h: 36.0,
};
/// The row that sets how opaque a sprite's frames draw, under its detail.
const ALPHA_Y: f32 = 529.0;
/// The row that floats a slab or figure, or folds a prop.
const FLOAT_Y: f32 = 672.0;
/// Rows of swatches a sprite's palette shows, above the detail row.
const PALETTE_ROWS: usize = 8;
const DIALOG: Rect = Rect {
    x: 212.0,
    y: 250.0,
    w: 600.0,
    h: 230.0,
};
/// The box a new sprite's or a palette's name is typed in.
const ASK_BOX: Rect = Rect {
    x: 262.0,
    y: 280.0,
    w: 500.0,
    h: 210.0,
};
/// The unsaved-changes dialog's choices: save then switch, discard then switch, or stay.
const CHOICES: [(&str, Choice); 3] = [
    ("Save and switch  S", Choice::Save),
    ("Discard  D", Choice::Discard),
    ("Stay  Esc", Choice::Stay),
];

/// New pack's dialog: export first, clear for good, or cancel.
const CLEAR_CHOICES: [(&str, ClearChoice); 3] = [
    ("Export all first  E", ClearChoice::Export),
    ("Clear everything  C", ClearChoice::Clear),
    ("Cancel  Esc", ClearChoice::Cancel),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClearChoice {
    Export,
    Clear,
    Cancel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Save,
    Discard,
    Stay,
}

/// An answer to the question over the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    Clear(ClearChoice),
    Decide(Choice),
    /// Show what the last save found wrong, or leave it.
    Warned(bool),
    /// Take what the box asked for, or close it.
    Ask(bool),
}

const TEXT: Color = [0.92, 0.92, 0.95, 1.0];
const DIM: Color = [0.6, 0.6, 0.66, 1.0];
const PANEL: Color = [0.16, 0.16, 0.19, 1.0];
const BUTTON: Color = [0.24, 0.24, 0.28, 1.0];
const HOT: Color = [0.95, 0.75, 0.3, 1.0];
const WARN: Color = [1.0, 0.45, 0.2, 1.0];
const DANGER: Color = [0.9, 0.4, 0.35, 1.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn contains(&self, [px, py]: [f32; 2]) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pencil,
    Eraser,
    Fill,
    Picker,
    Select,
    Line,
    Rect,
    Ellipse,
    /// Places where a player's frame wears its ready grenade.
    Grenade,
}

impl Tool {
    /// Whether it draws a shape by dragging from one corner to the other.
    fn shapes(self) -> bool {
        matches!(self, Tool::Line | Tool::Rect | Tool::Ellipse)
    }
}

/// A shape being dragged out: where it started, the surface as it was, and whether Shift was held at the start.
#[derive(Clone)]
struct Drawing {
    from: (i32, i32),
    base: Frame,
    shift: bool,
}

/// A rectangle of pixels picked out with the select tool. Once moved or pasted, its pixels float above the
/// surface until placed, and only their opaque pixels land.
#[derive(Clone, Debug, PartialEq)]
struct Selection {
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    float: Option<Frame>,
}

impl Selection {
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w as i32 && y < self.y + self.h as i32
    }
}

/// What the select tool is doing while the mouse is down.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    /// Drawing a new rectangle from this corner.
    From(i32, i32),
    /// Moving the selection, held this far from its top-left.
    Move(i32, i32),
}

/// A picture of a carving with blocks that won't carve as drawn.
struct Fault {
    frame: usize,
    view: Option<usize>,
    name: String,
    /// Blocks only part filled, and blocks the other views cut away.
    partial: usize,
    cut: usize,
}

/// What a save found wrong with a carving, and the first picture it is in.
struct Warning {
    name: String,
    lines: Vec<String>,
    frame: usize,
    view: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    New,
    Copy,
    /// A new farm's id, made from the open farm rules.
    Farm,
    /// The farm whose ground takes the open ground kind.
    FarmGround,
    /// A Lospec palette's name, to draw from its colors.
    Palette,
    /// What the open prop blocks at its foot.
    Blocks,
}

/// A card line's key in language `at` of the game's, such as `name` or `name.es`.
fn line_key(line: Line, at: usize) -> String {
    match last_harvest_game::languages().get(at) {
        Some((code, _)) if at > 0 => format!("{}.{code}", line.key()),
        _ => line.key().to_string(),
    }
}

/// A line of a card's text typed on its stats page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Name,
    About,
    /// A data file's line's value.
    Value,
    /// A new `key value` line for a data file's section.
    Added,
    /// A light's color, as hex.
    Hex,
    /// A take's words.
    Tags,
    Credit,
    License,
    Note,
    /// The name of a sound to make from the open take.
    SoundName,
    /// The name new takes number from.
    TakeBase,
    /// An edit of the open sound's recipe, as its line.
    OpText,
    /// A name for a picture about to be a prop.
    Picture,
}

impl Line {
    fn key(self) -> &'static str {
        match self {
            Line::Name => "name",
            Line::About => "about",
            _ => "",
        }
    }

    /// Whether `c` can be typed into this line; a `#` would start a comment.
    fn takes(self, c: char) -> bool {
        match self {
            Line::Name | Line::Value | Line::Added | Line::OpText => !c.is_control() && c != '#',
            Line::About => last_harvest_game::drawable(c) && c != '#',
            Line::SoundName | Line::TakeBase => c.is_ascii_alphanumeric() || c == '-' || c == '_',
            Line::Picture => c.is_ascii_alphanumeric() || c == '_' || c == ' ',
            Line::Hex => c.is_ascii_hexdigit() || c == '#',
            Line::Tags | Line::Credit | Line::License | Line::Note => !c.is_control(),
        }
    }

    fn max(self) -> usize {
        match self {
            Line::Name => NAME_MAX,
            Line::About => last_harvest_game::ABOUT_MAX,
            Line::SoundName | Line::TakeBase => 40,
            Line::Picture => last_harvest_game::PLAYER_ID_MAX,
            Line::Hex => 7,
            Line::Value | Line::Added => 600,
            _ => 300,
        }
    }
}

/// The cursor after every character of a line.
const CURSOR_END: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Picture(PictureAct),
    Ask(Ask),
    Save,
    Delete,
    Revert,
    Tool(Tool),
    Mirror,
    AddFrame,
    DeleteFrame,
    MoveFrame(i32),
    Frame(usize),
    View(usize),
    /// Adds one of a carving's extras, by its view.
    AddView(usize),
    AddTop,
    History,
    Restore,
    Back,
    Play,
    Width(i32),
    Height(i32),
    Stand(u8),
    Depth(i32),
    /// Floats a slab higher or lower.
    Float(i32),
    /// Moves a prop's fold, the row its roof ends at, down or up.
    Fold(i32),
    Fps(i32),
    Color(Rgba),
    Onion,
    Compare,
    /// Shows a card's stats on the canvas, or its pixels again.
    Stats,
    /// Steps one of `CARD_NUMBERS` by its step times the value.
    StatStep(usize, i32),
    Flag(usize),
    /// Steps the effects.txt section a zombie's shot plays.
    Shot(i32),
    Sound(i32),
    DropSound,
    /// Steps a card's own blood color through the game's palette, or back to effects.txt's.
    Blood(i32),
    EditName,
    EditAbout,
    /// Turns the name and about to the next language, to translate them.
    CardLanguage,
    /// Turns a weapon, by its place in `weapons()`, on or off in a player card's start at a difficulty.
    StartWeapon(usize, usize),
    /// Gives a player card the game's own start at a difficulty.
    StartDefault(usize),
    /// Steps the farm a player card plays on through the game's and each farm kept here.
    PlayerFarm(i32),
    /// Steps what opens a player card through its conditions, `start` being open from the first night.
    PlayerUnlock(i32),
    /// Steps the number of a player card's `unlock`.
    PlayerUnlockBy(i32),
    /// Steps the farm the map page paints and lays out with through the game's and each farm kept here.
    MapFarm(i32),
    MapSky(i32),
    NewSky,
    MapTool(MapTool),
    Ground(u8),
    /// Picks a prop by its place in the map editor's picker.
    PickProp(usize),
    /// Turns the prop picker a page back or on.
    PickPage(i32),
    Picket(bool),
    /// Grows or shrinks the map by tiles across and down.
    MapSize(i32, i32),
    /// Lays a farm out as the random generator does, over the whole map.
    Randomize,
    MapFit,
    /// Hits the card's figure in the previews, killing it when true.
    Strike(bool),
    /// Steps what Kill puts the figure down with.
    KillBy,
    /// Turns whether a prop stops shots, the open prop's or the map's selected one.
    Cover,
    /// Steps a prop's hit points, the open prop's or the map's selected one, by 10 times the value.
    Hp(i32),
    /// Keeps the open prop's last frame for when it breaks, or not.
    Broken,
    /// Gives the map's selected prop its sprite's hit points and cover again.
    PropDefaults,
    /// Fills a blank flash, hurt or dead part with the game's own frames.
    Generate,
    /// Blanks a flash, hurt or dead part, so the game draws it.
    ClearPart,
    /// Clears every pixel of the paint color.
    ClearColor,
    /// Swaps the game's art, shown for its settings, for a blank canvas to draw on.
    DrawOwn,
    /// Drops what's drawn over the game's art.
    KeepGames,
    /// Steps how many of the open prop's top rows a figure walks through, or the map's selected prop's.
    Open(i32),
    /// Opens the data page section that says how the open sprite plays.
    Data,
    /// Steps a player card's health, speed or magnet down or up.
    PlayerBase(usize, i32),
    /// Steps which frame the map's selected prop shows, through each one and back to all of them animating.
    LineFrame(i32),
    /// Steps how fast the map's selected prop animates; 0 keeps its sprite's own pace.
    LineFps(i32),
    /// Steps the data page's line, by its place in the section, down or up.
    DataStep(usize, i32),
    /// Starts typing the data page's line's value.
    DataEdit(usize),
    DataRemove(usize),
    /// Opens a light's color beside the lines, or closes it.
    DataTint(usize),
    /// Types the open color as hex.
    DataHex,
    /// Steps the data page's `color` line through the game's palette.
    DataColor(usize, i32),
    /// Steps the data page's line through the words it can give, such as a powerup's `zone` or `unlock`.
    DataChoice(usize, i32),
    /// Steps the data page's shot sprite line through the sprites, a mod's props among them.
    DataSprite(usize, i32),
    /// Opens the sprite the data page's line names, to paint it.
    DataPaint(usize),
    DataAdd,
    DataPage(i32),
    /// Adds the ground line of this name that the page's code lacks.
    DataOffer(&'static str),
    /// Opens the sprites to pick from for the data page's line, by which of its sprites, or closes them.
    DataPick(usize, usize),
    /// Gives the line the sprite at this place among those to pick from.
    DataPicked(usize),
    /// Turns the sprites to pick from a page back or on.
    DataPickPage(i32),
    DataPickDone,
    /// Shows the other codes a ground's edge can join, for the line.
    DataCodes(usize),
    /// Joins the edge with a code, or parts them.
    DataCode(u8),
    /// Shows the weapon page's lines as the data page does, or the weapon page again.
    WeaponLines,
    /// Picks the level whose numbers the weapon page steps.
    WeaponLevel(usize),
    WeaponMax(i32),
    /// Sets the weapon's behaviour, by its place in `weapon_behaviours`.
    WeaponDoes(usize),
    /// Steps a weapon stat at the picked level, by its place in `weapon_stats`.
    WeaponStep(usize, i32),
    /// Starts typing a weapon stat's line.
    WeaponType(usize),
    /// Steps the weapon's effect, bullet or sound through what it can name; 0 leaves its behaviour's own.
    WeaponPick(usize, i32),
    /// Shows a tab of the weapon page's pickers.
    WeaponTab(usize),
    /// Opens the effects.txt section of the weapon's bullet, whose shot style it fires.
    WeaponStyle,
    /// Opens the game's weapon range on the section as edited, at the picked level.
    WeaponTry,
    /// Leaves the paint color out of the 3D view, or puts it back.
    ClearIn3d,
    /// Shows the Coats page on the canvas, or the pixels again.
    Coats,
    /// Marks the brush's color as paint, or not.
    PaintColor,
    /// Shows a coat in the previews, or the frames as drawn.
    Coat(Option<usize>),
    /// Gives a coat's shade of a paint color the brush's color.
    Shade(usize, usize),
    DropCoat(usize),
    AddCoat,
    /// Hides the ready grenade on the open player facing, or lets the game place it again.
    HideGrenade,
    /// Steps a figure's detail down or up through `art::DETAILS`, redrawing its frames to keep its size in the game.
    Detail(i32),
    /// Steps the open frame's alpha down or up a tenth, or every frame's with Shift.
    Alpha(i32),
    SoundPlay,
    SoundStop,
    /// Plays the span picked on the waveform.
    SoundPlaySel,
    /// Plays the take a sound's recipe starts from.
    SoundPlayTake,
    /// Plays the saved file, then the sound as edited.
    SoundCompare,
    /// Plays the sound over and over as the game would.
    SoundAudition,
    SoundPlays(i32),
    /// Steps the time between an audition's plays.
    SoundBeat(i32),
    SoundPlaced,
    SoundBed,
    /// Adds an edit, by its place in `KINDS`.
    SoundAdd(usize),
    /// Steps an edit's number: the edit's place, the number's place, and which way.
    SoundStep(usize, usize, i32),
    SoundMove(usize, i32),
    SoundRemove(usize),
    SoundEditOp(usize),
    SoundOpPage(i32),
    /// Trims the sound to the span picked on its take.
    SoundTrimSel,
    /// Reads the takes again and renders.
    SoundRefresh,
    SoundVariant,
    /// Keeps a sound with no recipe as a take and starts one from it.
    SoundAsTake,
    SoundMake,
    SoundKeepSel,
    /// Keeps the sounds found in the take or recording as takes, or all of it with true.
    SoundKeep(bool),
    SoundDiscard,
    /// Leaves the found sounds in the picked span out of the split.
    SoundDropSel,
    SoundRecord,
    SoundThreshold(i32),
    SoundGap(i32),
    /// Starts typing a take's words, by their place in the page's lines; 4 is the name new takes number from.
    SoundLine(usize),
    SoundImport,
    /// Steps what colors its depth in the 3D view on through `Depth::ALL`, and round again.
    DepthColor,
    /// Steps a figure's outline in the 3D view on through `Outline::ALL`, and round again.
    Outline,
}

/// What each of a card's numbers is called on its stats page, and how far a press of - or + moves it.
const STAT_ROWS: [(&str, f32); 15] = [
    ("Health", 5.0),
    ("Speed", 1.0),
    ("Bite", 1.0),
    ("Hearts", 1.0),
    ("Weight", 0.1),
    ("Gibs", 1.0),
    ("Arrives after (minutes)", 0.5),
    ("Arrival roll (not its share)", 0.01),
    ("Arrival roll added a minute", 0.005),
    ("Charge (times speed near you)", 0.1),
    ("Spits from (pixels, 0 bites)", 5.0),
    ("Burrows after (seconds up)", 1.0),
    ("Bite while rising (share)", 0.1),
    ("Shot speed (0 the game's)", 5.0),
    ("Seconds between shots (0 the game's)", 0.25),
];
const FLAG_NAMES: [&str; 3] = ["Heavy", "Leads hordes", "Harvester"];
const STAT_TOP: f32 = CANVAS.y + 100.0;
const STAT_ROW: f32 = 17.5;
const STAT_BUTTON: f32 = 16.5;
const NAME_MAX: usize = 24;
const DELETE_CONFIRM: f32 = 3.0;
/// A player card's stats: a block per difficulty with its weapon toggles, four rows of at least five across.
const START_TOP: f32 = CANVAS.y + 100.0;
const START_BLOCK: f32 = 126.0;
const START_ACROSS: usize = 5;
const START_ROWS: usize = 4;
const START_ROW: f32 = 24.0;
const START_WIDE: f32 = 520.0;
/// A player card's health, speed and magnet, under its starting weapons.
const BASE_Y: f32 = START_TOP + 3.0 * START_BLOCK - 2.0;
/// Where a player card's farm sits on its stats page.
const FARM_Y: f32 = BASE_Y + 27.0;
/// Where what opens a player card sits, under its farm.
const UNLOCK_Y: f32 = FARM_Y + 27.0;

/// The farm `d` steps on from `now` through the game's, None, and then `ids`; one no longer kept steps from the
/// game's.
fn step_farm(ids: &[String], now: Option<&str>, d: i32) -> Option<String> {
    let at = now
        .and_then(|n| ids.iter().position(|i| i == n))
        .map_or(0, |i| i + 1) as i32;
    let next = (at + d).rem_euclid(ids.len() as i32 + 1) as usize;
    next.checked_sub(1).map(|i| ids[i].clone())
}
/// How far a press of - or + moves a player card's health, speed and magnet.
const BASE_STEPS: [f32; 3] = [5.0, 2.0, 2.0];

pub(crate) struct Button {
    pub(crate) rect: Rect,
    action: Action,
    pub(crate) label: String,
    on: bool,
}

/// Keys the editor responds to, after the window has made sense of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Char(char),
    Enter,
    Escape,
    Backspace,
    /// Takes the character after the cursor in a line being typed, else as Backspace.
    Delete,
    Left,
    Right,
    Home,
    End,
    Undo,
    Redo,
    Save,
    Up,
    Down,
    Copy,
    Cut,
    Paste,
}

/// Browsing a sprite's committed versions: the commits, the one on show, and what was open before.
struct Browse {
    commits: Vec<Commit>,
    at: usize,
    /// The sprite's files differ from its last commit.
    changed: bool,
    before: Stash,
}

/// The sprite as it was before browsing began, to go back to.
struct Stash {
    sprite: Sprite,
    stand: u8,
    depth: f32,
    height: f32,
    lift: f32,
    fold: f32,
    frame: usize,
    view: Option<usize>,
    dirty: bool,
    stand_touched: bool,
}

const HISTORY_ROW: f32 = 40.0;
/// How far each nesting level of the list steps in.
const INDENT: f32 = 12.0;
const HISTORY_TOP: f32 = LIST.y + 48.0;
const RESTORE: Rect = Rect {
    x: LIST.x + 8.0,
    y: LIST.y + LIST.h - 44.0,
    w: 88.0,
    h: 36.0,
};
const BACK: Rect = Rect {
    x: LIST.x + 104.0,
    y: LIST.y + LIST.h - 44.0,
    w: 88.0,
    h: 36.0,
};

/// Everything an undo puts back: the frames, the carving views, the optional pictures in `OPTIONAL` order, the
/// backs, the grenade's spots and the detail.
type Snapshot = (
    Vec<Frame>,
    Option<[Frame; 2]>,
    [Option<Frame>; 5],
    Vec<Option<Frame>>,
    Vec<Worn>,
    Detail,
);

/// One of the pictures a sprite may have or not, by its view.
fn optional(s: &Sprite, view: usize) -> &Option<Frame> {
    match view {
        FOOTPRINT => &s.footprint,
        ROOF => &s.roof,
        NORTH => &s.north,
        WEST => &s.west,
        _ => &s.top,
    }
}

fn optional_mut(s: &mut Sprite, view: usize) -> &mut Option<Frame> {
    match view {
        FOOTPRINT => &mut s.footprint,
        ROOF => &mut s.roof,
        NORTH => &mut s.north,
        WEST => &mut s.west,
        _ => &mut s.top,
    }
}

fn snapshot_of(s: &Sprite) -> Snapshot {
    (
        s.frames.clone(),
        s.views.clone(),
        OPTIONAL.map(|v| optional(s, v).clone()),
        s.backs.clone(),
        s.worn.clone(),
        s.detail,
    )
}

fn restore(s: &mut Sprite, (frames, views, pictures, backs, worn, detail): Snapshot) {
    (s.frames, s.views, s.backs, s.worn, s.detail) = (frames, views, backs, worn, detail);
    for (v, f) in OPTIONAL.into_iter().zip(pictures) {
        *optional_mut(s, v) = f;
    }
}

/// A line of the sprite list.
enum Row<'a> {
    Heading {
        title: &'static str,
        depth: usize,
        count: usize,
        saved: usize,
        open: bool,
    },
    Sprite(&'a (String, bool)),
}

pub struct Editor {
    store: Box<dyn Store>,
    pub sprite: Sprite,
    names: Vec<(String, bool)>,
    /// The list's headings that are unfolded; the open sprite's always is.
    unfolded: Vec<&'static str>,
    scroll: f32,
    frame: usize,
    tool: Tool,
    /// The tool to go back to once the picker has taken a color.
    before_pick: Tool,
    drawing: Option<Drawing>,
    mirror: bool,
    /// The previous frame shows faintly under the one being drawn.
    onion: bool,
    /// The canvas lays out the open sprite's family side by side, each with its frames.
    compare: bool,
    family: Vec<(String, Vec<Frame>)>,
    color: Rgba,
    /// The brush's color before the last pick, which X swaps back to.
    previous_color: Rgba,
    palette: Vec<Rgba>,
    /// The Lospec palette drawn from, else the game's own.
    palette_name: Option<String>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Edits not yet saved.
    dirty: bool,
    /// The open sprite as last loaded or saved; None for one never saved.
    saved: Option<Sprite>,
    /// Its stand as last loaded or saved; None for a guess.
    saved_stand: Option<String>,
    /// The previews need repacking.
    pub changed: bool,
    /// A Hurt (false) or Kill (true) for the previews to play.
    pub strike: Option<bool>,
    /// What Kill puts the figure down with.
    pub cause: last_harvest_game::Cause,
    /// A weapon range setup Try it asked the platform to open in the game.
    pub tried: Option<String>,
    /// New pack's dialog is open.
    clearing: bool,
    /// The dialog's Export all first, for the platform to carry out.
    pub export_all_asked: bool,
    /// Everything was cleared, for the platform to reset what it shows.
    pub cleared: bool,
    /// An import may have named the pack, for the platform to show the name.
    pub named: bool,
    /// Where the last packing put a card's figure among the surfaces, and whether it has dead frames.
    figure_at: Option<(usize, bool)>,
    /// Where the last packing put the frames' 3D copies among the surfaces, and how many there are.
    solids_at: Option<(usize, usize)>,
    /// Where the last packing put the Coats page's rows among the surfaces.
    coats_at: Option<usize>,
    /// The open card's parts as saved, read when it opens or saves.
    card_parts: Vec<Vec<Frame>>,
    /// Their Top strips, as saved.
    card_tops: Vec<Option<Frame>>,
    /// Which of `surfaces` colors another's depth in the previews: the picture's place, then its Top strip's.
    tops_at: Vec<(usize, usize)>,
    /// Each packed frame and what it shows from behind, by place.
    backs_at: Vec<(usize, usize)>,
    /// The hand-made map being edited, in place of a sprite.
    map: Option<MapEdit>,
    /// The data file section open on the data page, if one is.
    data: Option<DataEdit>,
    /// The data page section that says how the open sprite plays, found when it opens.
    data_link: Option<String>,
    /// The crop the open sprite is part of, found when it opens.
    crop: Option<Crop>,
    /// The ground codes whose edge or corner the open sprite is, found when it opens.
    edges: Vec<edges::EdgeUse>,
    /// Where the last packing put the crop's other pieces among the surfaces.
    crop_at: Option<usize>,
    /// The players' props packed for the previews, before the page's own pictures, with the farm they stand on.
    land: Rc<maps::Land>,
    /// Where they were packed.
    prop_arts: Vec<Art>,
    /// The land the game was last given.
    laid: Rc<maps::Land>,
    /// Whether the store may hold another land than `land`.
    land_stale: std::cell::Cell<bool>,
    /// Whether the previews' farm was laid with other props than those set now.
    land_changed: bool,
    playing: bool,
    clock: f32,
    /// When the pictures page closed, by `clock`: one tap too many there would press Revert or Save under it.
    pictures_shut: Option<f32>,
    /// An index into `STANDS`.
    stand: u8,
    /// Which carving view is on the canvas instead of a frame.
    view: Option<usize>,
    depth: f32,
    height: f32,
    /// How far a slab floats off the ground.
    lift: f32,
    /// The rows of a prop above its fold, laid flat as its roof; 0 for no fold.
    fold: f32,
    /// Whether the stand has been changed since it was loaded or saved.
    stand_touched: bool,
    pub fps: f32,
    /// The fps the open sprite was last given to match the game.
    paced: f32,
    ask: Option<(Ask, String)>,
    /// What the last save found wrong with a carving, until it is read.
    warning: Option<Warning>,
    /// A sprite to switch to once the current one's unsaved changes are saved or dropped.
    pending: Option<String>,
    /// The page of plain PNGs to make props of, while it covers the editor.
    pictures: Option<Pictures>,
    /// An import over the open card, held with `pending` until its unsaved changes are saved or dropped.
    held_import: Option<HeldImport>,
    /// Whether `pending` names something New makes, rather than something to open.
    held_new: bool,
    /// The farm To farm asked about replacing a ground code of, until it is confirmed.
    farm_replace: Option<String>,
    selection: Option<Selection>,
    grab: Option<Grab>,
    /// Rows of the south, east, north and west views cut off by lowering the carving's height, highest first.
    trimmed: [Vec<Vec<Rgba>>; 4],
    /// Narrows the sprite list to names containing it; `typing` while it's being typed.
    filter: String,
    typing: bool,
    /// The color picker stands in for the tool while a key is held.
    peek: bool,
    /// The last pixel drawn, which a Shift-click draws a line from.
    last_dot: Option<(i32, i32)>,
    browse: Option<Browse>,
    /// Pixels an arrow key moves a selection: 8 with Shift held.
    pub nudge: i32,
    /// Copied pixels and where they were copied from.
    clipboard: Option<(Frame, i32, i32)>,
    status: Option<(String, f32)>,
    /// The last pixel a stroke painted, so a fast drag joins up.
    stroke: Option<(i32, i32)>,
    channel: Option<usize>,
    hover: Option<[f32; 2]>,
    /// The frames, then the carving views, as packed into the scratch area, when they fit.
    live: Vec<Art>,
    /// Magnification of the pixel canvas past fitting it, and how far it is moved off center.
    lens: f32,
    pan: [f32; 2],
    /// A card's stats are on the canvas in place of its pixels.
    stats: bool,
    /// The Coats page is on the canvas in place of the pixels.
    coats_page: bool,
    /// The coat the previews show, else the frames as drawn.
    coat: Option<usize>,
    /// The card's name or about as it's being typed.
    naming: Option<(Line, String)>,
    /// The characters of it before the cursor, or more for its end.
    cursor: usize,
    /// The language a card's name and about show and change, by its place in the game's.
    card_language: usize,
    /// The other cards' texts, read when the stats page opens, for the spawn mix.
    other_cards: Vec<(String, String)>,
    /// The open card's own death sound, by file name, when it has one.
    own_sound: Option<String>,
    /// The style the open sprite takes where it has none of its own.
    front_style: Style,
    mix: Option<Result<last_harvest_game::SpawnMix, String>>,
    /// The public mod editor: every sprite is an enemy card, and cards come and go by Import and Export.
    modding: bool,
    /// The game's frames of the open sprite, when the mod editor has one of the game's open.
    game: Vec<Frame>,
    /// The game's own stand, when it's one a mod can't give and none is chosen.
    game_stand: Option<Stand>,
    /// The canvas takes the player's own drawing in place of the game's art.
    draw_own: bool,
    /// Seconds left for a second press of Delete to go ahead.
    delete_armed: f32,
    /// The farm the map page paints and lays out with, by id; None for the game's.
    map_farm: Option<String>,
    /// Whether this editor handed the game a farm, which it must take back for the game's.
    farm_in_use: bool,
    /// The sound page open in place of a sprite.
    sound: Option<SoundEdit>,
    /// The recorder as it was left, with its recording.
    recorder: Option<SoundEdit>,
    playback: Option<Playback>,
    /// Import a sound file was pressed, for the platform to offer a file.
    pub import_asked: bool,
    /// Takes' words as the list's search last read them, by id.
    take_words: std::cell::RefCell<std::collections::HashMap<String, last_harvest_sound::TakeMeta>>,
    /// Where the props that a data file draws list.
    prop_homes: std::cell::RefCell<std::collections::HashMap<String, &'static str>>,
    /// What each ground code's `name` line calls it, by its name in the list.
    ground_names: std::cell::RefCell<std::collections::HashMap<String, String>>,
}

/// `size`, or smaller where a button `w` wide wouldn't hold `label` at it.
fn label_size(label: &str, w: f32, size: f32) -> f32 {
    size.min(size * (w - 6.0) / last_harvest_game::text_width(label, size).max(1.0))
}

/// The smallest a name that doesn't fit is drawn before it is cut short.
const LABEL_LEAST: f32 = 13.0;

/// `text` cut short with dots after it where it is wider than `room` at `size`.
fn cut(text: &str, room: f32, size: f32) -> String {
    let fits = |t: &str| last_harvest_game::text_width(t, size) <= room;
    if fits(text) {
        return text.to_string();
    }
    let mut kept = text.to_string();
    while !kept.is_empty() && !fits(&format!("{kept}...")) {
        kept.pop();
    }
    kept + "..."
}

/// The end of `text`, with dots before it where the whole is wider than `room` at `size`.
fn cut_front(text: &str, room: f32, size: f32) -> String {
    let fits = |t: &str| last_harvest_game::text_width(t, size) <= room;
    if fits(text) {
        return text.to_string();
    }
    let mut kept = text;
    while !kept.is_empty() && !fits(&format!("...{kept}")) {
        kept = &kept[kept.chars().next().map_or(0, char::len_utf8)..];
    }
    format!("...{kept}")
}

/// The status line in as few lines as show it at a size to read, `w` wide.
fn status_lines(text: &str, w: f32) -> Vec<String> {
    let mut width = text.chars().count();
    let mut lines = vec![text.to_string()];
    while lines.len() < 4 && width > 8 && lines.iter().any(|l| label_size(l, w, 18.0) < 14.0) {
        width -= 1;
        lines = maps::wrap(text, width);
    }
    lines
}

/// The label of the button that takes what a box asks for.
fn ask_done(kind: Ask) -> &'static str {
    match kind {
        Ask::Palette => "Load",
        Ask::Blocks => "Set",
        _ => "Create",
    }
}

impl Button {
    /// Writes a long label over two lines where one would be too small to read, cut short where two are.
    fn write_name(&self, c: &mut Canvas, size: f32) {
        let r = self.rect;
        if label_size(&self.label, r.w, size) >= LABEL_LEAST {
            return self.write_label(c, size);
        }
        let room = r.w - 6.0;
        let mut lines = vec![String::new()];
        for word in self.label.split(' ') {
            let line = lines.last_mut().unwrap();
            let longer = format!("{line} {word}");
            if line.is_empty() {
                line.push_str(word);
            } else if lines.len() == 2
                || last_harvest_game::text_width(&longer, LABEL_LEAST) <= room
            {
                *lines.last_mut().unwrap() = longer;
            } else {
                lines.push(word.to_string());
            }
        }
        let high = LABEL_LEAST + 1.0;
        let top = r.y + (r.h - high * lines.len() as f32) / 2.0;
        for (i, line) in lines.iter().enumerate() {
            c.label(
                cut(line, room, LABEL_LEAST),
                r.x + r.w / 2.0,
                top + high * i as f32,
                LABEL_LEAST,
                if self.on { [0.1, 0.1, 0.1, 1.0] } else { TEXT },
                Align::Center,
            );
        }
    }

    fn write_label(&self, c: &mut Canvas, size: f32) {
        let r = self.rect;
        let size = label_size(&self.label, r.w, size);
        c.label(
            self.label.clone(),
            r.x + r.w / 2.0,
            r.y + (r.h - size) / 2.0,
            size,
            if self.on { [0.1, 0.1, 0.1, 1.0] } else { TEXT },
            Align::Center,
        );
    }
}

impl Editor {
    /// An editor on the sprite `name`, or on none until one is picked when `name` is empty.
    pub fn new(store: Box<dyn Store>, name: &str) -> Self {
        let loaded = store.load(name);
        let known = loaded.is_some();
        let broken = !known && store.read(name, "0.png").is_some();
        let sprite = loaded.unwrap_or(Sprite {
            detail: Detail::PLAIN,
            alpha: Vec::new(),
            style: Default::default(),
            worn: Vec::new(),
            name: if broken { String::new() } else { name.into() },
            frames: vec![Frame::blank(32, 32)],
            views: None,
            footprint: None,
            roof: None,
            north: None,
            west: None,
            top: None,
            backs: Vec::new(),
            card: None,
            clear_in_3d: Vec::new(),
            paint: Default::default(),
        });
        let names = store.names();
        let mut e = Self {
            store,
            sprite,
            names,
            unfolded: Vec::new(),
            scroll: 0.0,
            frame: 0,
            tool: Tool::Pencil,
            before_pick: Tool::Pencil,
            drawing: None,
            mirror: false,
            onion: false,
            compare: false,
            family: Vec::new(),
            color: [0x55, 0x3c, 0x2a, 255],
            previous_color: [0x55, 0x3c, 0x2a, 255],
            palette: sprite::palette(),
            palette_name: None,
            undo: Vec::new(),
            redo: Vec::new(),
            dirty: false,
            saved: None,
            saved_stand: None,
            changed: true,
            strike: None,
            cause: Default::default(),
            tried: None,
            clearing: false,
            export_all_asked: false,
            cleared: false,
            named: false,
            figure_at: None,
            solids_at: None,
            coats_at: None,
            card_parts: Vec::new(),
            card_tops: Vec::new(),
            tops_at: Vec::new(),
            backs_at: Vec::new(),
            map: None,
            data: None,
            data_link: None,
            crop: None,
            edges: Vec::new(),
            crop_at: None,
            land: Default::default(),
            prop_arts: Vec::new(),
            laid: Default::default(),
            land_stale: std::cell::Cell::new(true),
            land_changed: false,
            playing: false,
            clock: 0.0,
            pictures_shut: None,
            stand: 0,
            view: None,
            depth: 12.0,
            height: 10.0,
            lift: 0.0,
            fold: 0.0,
            stand_touched: false,
            fps: 6.0,
            paced: 6.0,
            ask: None,
            warning: None,
            pending: None,
            held_import: None,
            held_new: false,
            farm_replace: None,
            pictures: None,
            selection: None,
            grab: None,
            trimmed: Default::default(),
            filter: String::new(),
            typing: false,
            peek: false,
            last_dot: None,
            browse: None,
            nudge: 1,
            clipboard: None,
            status: None,
            stroke: None,
            channel: None,
            hover: None,
            live: Vec::new(),
            lens: 1.0,
            pan: [0.0; 2],
            stats: false,
            coats_page: false,
            coat: None,
            naming: None,
            cursor: CURSOR_END,
            card_language: 0,
            other_cards: Vec::new(),
            own_sound: None,
            front_style: Style::default(),
            mix: None,
            modding: false,
            game: Vec::new(),
            game_stand: None,
            draw_own: false,
            delete_armed: 0.0,
            map_farm: None,
            farm_in_use: false,
            sound: None,
            recorder: None,
            playback: None,
            import_asked: false,
            take_words: Default::default(),
            prop_homes: Default::default(),
            ground_names: Default::default(),
        };
        e.names = e.all_names();
        e.install_ground(false);
        if !e.open_table(name) && !e.open_sound(name) {
            e.open_map(name);
        }
        e.install_farm(false);
        e.load_stand();
        e.saved = known.then(|| e.sprite.clone());
        e.load_front_style();
        e.load_card_parts();
        e.load_crop();
        e.load_edges();
        e.pace();
        e.data_link = e.data_link_for(name);
        e.reveal();
        if broken {
            e.say(Self::undecodable(name));
        }
        e
    }

    fn undecodable(name: &str) -> String {
        format!(
            "{name} can't be opened: a picture in its folder doesn't decode, so nothing is opened over it"
        )
    }

    /// Makes this the mod editor: names typed for New and Copy are card ids, and there's no history to browse.
    pub fn set_modding(&mut self) {
        self.modding = true;
        self.names = self.all_names();
        self.load_game_art();
    }

    /// Notes the game's art of the open sprite, and whether the mod draws its own over it.
    fn load_game_art(&mut self) {
        let arts = crate::store::own::frames(&self.sprite.name).filter(|_| self.modding);
        self.game = arts.map_or(Vec::new(), |a| {
            a.iter().map(|&a| Frame::from_art(a)).collect()
        });
        let kept = self
            .store
            .read(&self.sprite.name, last_harvest_pack::STAND_FILE)
            .is_some();
        self.game_stand = arts
            .and_then(|a| a.first()?.stand())
            .filter(|s| !kept && matches!(s, Stand::Carve { .. } | Stand::Turned { .. }));
        self.draw_own = self.drawn_on();
    }

    fn drawn_on(&self) -> bool {
        let s = &self.sprite;
        let pictures = s
            .frames
            .iter()
            .chain(&s.top)
            .chain(s.backs.iter().flatten());
        pictures.into_iter().any(|f| f.px.iter().any(|p| p[3] > 0))
    }

    /// Whether the mod editor has one of the game's own sprites open.
    fn changes_game(&self) -> bool {
        !self.game.is_empty() && !self.none_open()
    }

    /// Whether the canvas shows the game's art, locked, for its settings alone.
    fn settings_only(&self) -> bool {
        self.changes_game() && !self.draw_own
    }

    /// The frames on show: the sprite's, or the game's while only its settings change.
    fn pictured(&self) -> &[Frame] {
        if self.settings_only() {
            &self.game
        } else {
            &self.sprite.frames
        }
    }

    fn set_draw_own(&mut self, own: bool) {
        self.deselect();
        if !own && self.drawn_on() {
            self.remember();
            for f in &mut self.sprite.frames {
                f.px.fill(CLEAR);
            }
            self.sprite.top = None;
            self.sprite.backs.clear();
        }
        self.draw_own = own;
        self.view = None;
        self.changed = true;
        self.say(if own {
            "Draw it your way: the game keeps its own art until you draw something"
        } else {
            "Back to the game's art; Cmd+Z brings your drawing back"
        });
    }

    /// The stand as the buttons show it.
    fn stand_shown(&self) -> u8 {
        match self.game_stand.filter(|_| self.settings_only()) {
            Some(Stand::Carve { .. }) => CARVE,
            Some(_) => TURNED,
            None => self.stand,
        }
    }

    /// No sprite is open yet: the list waits for a pick, or New.
    fn none_open(&self) -> bool {
        self.sprite.name.is_empty()
    }

    /// How the sprite should stand in the previews.
    pub fn stand(&self) -> Stand {
        if self.picturing() {
            return self.picture_stand();
        }
        if let Some(s) = self.game_stand.filter(|_| self.settings_only()) {
            return s;
        }
        let n = self.sprite.frames.len();
        match self.stand {
            0 if self.fold > 0.0 => Stand::Fold { rows: self.fold },
            0 => Stand::Prop { depth: self.depth },
            2 => Stand::Figure { lift: self.lift },
            3 => Stand::Ground,
            CARVE if self.own_packed() == n + 2 + self.carve_extras().count() => {
                let at = |v: usize| {
                    optional(&self.sprite, v)
                        .as_ref()
                        .and_then(|_| self.live.get(self.surface_of(v)).copied())
                };
                Stand::Carve {
                    footprint: at(FOOTPRINT),
                    roof: at(ROOF),
                    south: self.live[n],
                    east: self.live[n + 1],
                    north: at(NORTH),
                    west: at(WEST),
                }
            }
            TURNED => match self.live.get(n + 1).filter(|_| self.sprite.views.is_some()) {
                Some(&east) => Stand::Turned {
                    east,
                    depth: Some(self.depth),
                },
                None => Stand::Prop { depth: self.depth },
            },
            _ => Stand::Slab {
                height: self.height,
                lift: self.lift,
            },
        }
    }

    /// How many of the packed pictures are the sprite's own frames and views, before any 3D copies or Coats rows.
    fn own_packed(&self) -> usize {
        self.solids_at
            .map(|(k, _)| k)
            .or(self.backs_at.first().map(|&(_, k)| k))
            .or(self.coats_at)
            .or(self.crop_at)
            .unwrap_or(self.live.len())
            .min(self.live.len())
    }

    /// The stand as the catalog and `stand.txt` write it.
    fn stand_text(&self) -> String {
        match self.stand {
            CARVE => "carve".into(),
            TURNED => format!("turned {}", self.depth),
            _ => sprite::stand_text(self.stand()),
        }
    }

    /// How many game pixels across the frame on show is drawn: how thick it is seen from above.
    fn outline_width(&self) -> f32 {
        let (f, detail) = (&self.sprite.frames[self.frame], self.sprite.detail);
        let d = i32::from(detail.block());
        let filled = |x: i32| (0..f.h as i32).any(|y| f.get(x, y).is_some_and(|p| p[3] > 0));
        ((0..(f.w as i32 + d - 1) / d)
            .filter(|&b| (b * d..b * d + d).any(filled))
            .count() as f32
            / f32::from(detail.grid))
        .max(1.0)
    }

    /// Whether the sprite stands by its views, carved or turned, and has them.
    fn by_views(&self) -> bool {
        matches!(self.stand, CARVE | TURNED) && self.sprite.views.is_some()
    }

    /// Everything to pack for the previews: the frames, then the carving views when carving, with any
    /// floating pixels shown where they would land, then a card's figure.
    pub fn surfaces(&mut self) -> Vec<Frame> {
        self.find_land();
        let own = self.page_surfaces();
        self.land.frames.iter().cloned().chain(own).collect()
    }

    /// How many of `surfaces` are the farm's props rather than the page's own.
    pub fn props_packed(&self) -> usize {
        self.land.frames.len()
    }

    fn page_surfaces(&mut self) -> Vec<Frame> {
        self.tops_at.clear();
        self.backs_at.clear();
        if self.picturing() {
            (self.figure_at, self.solids_at) = (None, None);
            (self.coats_at, self.crop_at) = (None, None);
            return self.picture_surfaces();
        }
        if self.map.is_some() || self.data.is_some() || self.sound.is_some() {
            self.figure_at = None;
            self.solids_at = None;
            return Vec::new();
        }
        let mut out = self.own_surfaces();
        self.figure_at = None;
        if let Some((figure, dead)) = self.figure_frames() {
            self.figure_at = Some((out.len(), dead));
            out.extend(figure);
        }
        self.add_tops(&mut out);
        self.solids_at = None;
        let clear = &self.sprite.clear_in_3d;
        if !clear.is_empty() && !self.none_open() {
            let n = self.sprite.frames.len();
            let solids: Vec<Frame> = out[..n]
                .iter()
                .zip(self.pictured())
                .map(|(f, drawn)| Frame {
                    px: f
                        .px
                        .iter()
                        .zip(&drawn.px)
                        .map(|(p, d)| if clear.contains(d) { CLEAR } else { *p })
                        .collect(),
                    ..f.clone()
                })
                .collect();
            self.solids_at = Some((out.len(), n));
            out.extend(solids);
        }
        self.add_backs(&mut out);
        self.coats_at = None;
        if self.coats_page && !self.none_open() {
            self.coats_at = Some(out.len());
            out.extend(self.coat_rows());
        }
        self.crop_at = self.crop.is_some().then_some(out.len());
        out.extend(self.crop_surfaces());
        out
    }

    /// How Kill's cause puts a zombie down, by the `effects.txt` kept here.
    pub fn death(&self) -> last_harvest_game::Death {
        let text = self.store.read_table("effects.txt").unwrap_or_default();
        last_harvest_game::death_in(&text, self.cause)
    }

    /// The card's figure as packed for the previews, for Hurt and Kill.
    pub fn figure(&self) -> Option<last_harvest_game::Figure> {
        let (k, dead) = self.figure_at?;
        let a = self.live.get(k..k + cards::FIGURE_FRAMES)?;
        let three = |i: usize| [a[i], a[i + 1], a[i + 2]];
        let fields = self
            .sprite
            .card
            .as_deref()
            .and_then(|t| last_harvest_game::card_fields(t).ok());
        let gibs = fields
            .as_ref()
            .and_then(|f| {
                f.numbers
                    .iter()
                    .find(|(k, _)| *k == "gibs")
                    .map(|(_, v)| *v as usize)
            })
            .unwrap_or(9);
        let blood = fields.and_then(|f| f.blood);
        Some(last_harvest_game::Figure {
            stand: three(0),
            flash: three(3),
            hurt: three(6),
            dead: dead.then(|| three(9)),
            gibs,
            blood,
        })
    }

    fn own_surfaces(&self) -> Vec<Frame> {
        if self.none_open() {
            return Vec::new();
        }
        let extras = self
            .carve_extras()
            .map(|v| optional(&self.sprite, v).as_ref().unwrap())
            .filter(|_| self.stand == CARVE);
        let views = self
            .sprite
            .views
            .iter()
            .flatten()
            .chain(extras)
            .filter(|_| self.by_views());
        let top = self.sprite.top.iter().filter(|_| self.stands_whole());
        let back = self.sprite.back(self.frame).filter(|_| self.has_backs());
        let mut out: Vec<Frame> = self
            .pictured()
            .iter()
            .chain(views)
            .chain(top)
            .chain(back)
            .map(|f| self.in_coat(f))
            .collect();
        if let Some(Selection {
            x,
            y,
            float: Some(f),
            ..
        }) = &self.selection
        {
            let i = self.view.map_or(self.frame, |v| self.surface_of(v));
            if let Some(target) = out.get_mut(i) {
                stamp(target, f, *x, *y);
            }
        }
        out
    }

    /// Where a view's drawing sits among `surfaces`: the carving views follow the frames, then the carving's extras
    /// it has, a Top strip follows the frames, and the back of the frame on show follows any Top strip.
    fn surface_of(&self, view: usize) -> usize {
        let n = self.sprite.frames.len();
        match view {
            TOP => n,
            BEHIND => n + (self.sprite.top.is_some() && self.stands_whole()) as usize,
            0 | 1 => n + view,
            _ => n + 2 + self.carve_extras().take_while(|&v| v != view).count(),
        }
    }

    /// Pairs the pictures packed in `out` with their Top strips, packing a card's other rows' after them.
    fn add_tops(&mut self, out: &mut Vec<Frame>) {
        if self.none_open() || !self.stands_whole() {
            return;
        }
        let n = self.sprite.frames.len();
        let row = sprite::card_part(&self.sprite.name).map(|(_, row)| row);
        if row.is_none() {
            if self.sprite.top.is_some() {
                let top = self.surface_of(TOP);
                self.tops_at = (0..n).map(|i| (i, top)).collect();
            }
            return;
        }
        if !self.style_shown().depth().painted() {
            return;
        }
        let mut pack = |row: usize| {
            let strip = self.card_strip(row)?.clone();
            out.push(strip);
            Some(out.len() - 1)
        };
        let mut pairs = Vec::new();
        if let Some(top) = row.and_then(&mut pack) {
            pairs.extend((0..n).map(|i| (i, top)));
        }
        if let Some((k, _)) = self.figure_at {
            for (row, places) in [(0, 0..1), (1, 1..2), (2, 2..3), (3, 3..6), (4, 6..9)] {
                if let Some(top) = pack(row) {
                    pairs.extend(places.map(|i| (k + i, top)));
                }
            }
        }
        self.tops_at = pairs;
    }

    /// Packs what each frame with a back shows from behind, as it stands in 3D.
    fn add_backs(&mut self, out: &mut Vec<Frame>) {
        if self.none_open() || !self.has_backs() {
            return;
        }
        // Its 3D copies follow the pictures; without colors cleared in 3D the frames stand themselves.
        let stands = self.solids_at.map_or(0, |(k, _)| k);
        for k in 0..self.sprite.frames.len() {
            let Some(own) = self.sprite.back(k) else {
                continue;
            };
            let back = if k == self.frame {
                out[self.surface_of(BEHIND)].clone()
            } else {
                self.in_coat(own)
            };
            self.backs_at.push((k, out.len()));
            out.push(back.seen_behind(&out[stands + k]));
        }
    }

    /// Whether the open sprite can show a picture of its own from behind: a prop, folded or not.
    fn has_backs(&self) -> bool {
        self.stand == 0 && !self.is_card()
    }

    /// The Top strip the game gives a card's `row`: its own, or for an attack or shooting row without one its walking row's.
    fn card_strip(&self, row: usize) -> Option<&Frame> {
        let open = sprite::card_part(&self.sprite.name).is_some_and(|(_, r)| r == row);
        let own = if open {
            self.sprite.top.as_ref()
        } else {
            self.card_tops.get(row)?.as_ref()
        };
        own.filter(|f| f.px.iter().any(|p| p[3] >= 128))
            .or_else(|| self.card_strip(row.checked_sub(sprite::CARD_ATTACK)?))
    }

    /// The carving's extras the sprite has, in the order they pack.
    fn carve_extras(&self) -> impl Iterator<Item = usize> + '_ {
        CARVE_EXTRAS
            .into_iter()
            .filter(|&v| optional(&self.sprite, v).is_some())
    }

    /// The frames to show in the previews: all of them while playing, else the one being edited.
    /// A still part's frames show as the game draws them: blank ones from the walk.
    pub fn shown(&self) -> Vec<Art> {
        if self.picturing() {
            return self.picture_shown();
        }
        if self.map.is_some()
            || self.data.is_some()
            || self.sound.is_some()
            || self.live_sky().is_some()
        {
            return Vec::new();
        }
        let n = self.sprite.frames.len().min(self.live.len());
        let still = self.still_row().and_then(|row| {
            self.figure()
                .map(|f| [f.flash, f.hurt, f.dead.unwrap_or(f.hurt)][row - 3])
        });
        let art = |i: usize| {
            still
                .and_then(|s| s.get(i).copied())
                .unwrap_or(self.live[i])
        };
        if self.playing {
            (self.first_played()..n).map(art).collect()
        } else {
            (self.frame < n)
                .then(|| art(self.frame))
                .into_iter()
                .collect()
        }
    }

    /// The live pictures' Top strips, by place, for the previews.
    pub fn live_tops(&self) -> Vec<Option<Art>> {
        self.live_with(&self.land.tops, &self.tops_at)
    }

    /// The live pictures' backs, by place, for the previews.
    pub fn live_backs(&self) -> Vec<Option<Art>> {
        self.live_with(&self.land.backs, &self.backs_at)
    }

    /// By place, the live picture that goes with each first of the props' pairs, then of the page's `own`.
    fn live_with(&self, props: &[(usize, usize)], own: &[(usize, usize)]) -> Vec<Option<Art>> {
        let with = |arts: &[Art], pairs: &[(usize, usize)]| {
            let mut out = vec![None; arts.len()];
            for &(i, picture) in pairs {
                if let Some(with) = out.get_mut(i) {
                    *with = arts.get(picture).copied();
                }
            }
            out
        };
        let mut out = with(&self.prop_arts, props);
        out.extend(with(&self.live, own));
        out
    }

    /// Takes where `surfaces` were packed, in their order.
    pub fn set_live(&mut self, mut props: Vec<Art>) {
        let live = props.split_off(self.props_packed().min(props.len()));
        self.prop_arts = props;
        let mut solids = self.solids_at.map_or(Vec::new(), |(k, n)| {
            (0..n)
                .filter_map(|i| Some((*live.get(i)?, *live.get(k + i)?)))
                .collect()
        });
        self.live = live;
        solids.extend(self.register_props());
        last_harvest_game::art::set_live_solids(solids);
    }

    pub fn title(&self) -> String {
        let app = if self.modding {
            "LastHarvest card editor"
        } else {
            "LastHarvest sprite editor"
        };
        if self.none_open() {
            return app.into();
        }
        format!(
            "{}{} - {app}",
            self.shown_name(&self.sprite.name),
            if self.unsaved() || self.writing() {
                " *"
            } else {
                ""
            }
        )
    }

    pub fn unsaved(&self) -> bool {
        self.dirty
            || self.stand_touched
            || self.map.as_ref().is_some_and(|m| m.dirty)
            || self.data.as_ref().is_some_and(|d| d.dirty)
            || self.sound.as_ref().is_some_and(|s| s.dirty)
    }

    /// What the canvas shows: a frame, or a carving view.
    fn current(&self) -> &Frame {
        match (self.view, &self.sprite.views) {
            (Some(v), Some(views)) if v < 2 => &views[v],
            (Some(v), _) if v >= 2 => self.picture(v).unwrap_or(&self.sprite.frames[self.frame]),
            _ => &self.pictured()[self.frame],
        }
    }

    /// One of the pictures the sprite may have or not, by its view; a back is the frame's on show.
    fn picture(&self, view: usize) -> Option<&Frame> {
        match view {
            BEHIND => self.sprite.back(self.frame),
            _ => optional(&self.sprite, view).as_ref(),
        }
    }

    fn picture_mut(&mut self, view: usize) -> Option<&mut Frame> {
        match view {
            BEHIND => self.sprite.backs.get_mut(self.frame)?.as_mut(),
            _ => optional_mut(&mut self.sprite, view).as_mut(),
        }
    }

    fn current_mut(&mut self) -> &mut Frame {
        match self.view {
            Some(v) if v < 2 && self.sprite.views.is_some() => {
                &mut self.sprite.views.as_mut().unwrap()[v]
            }
            Some(v) if v >= 2 && self.picture(v).is_some() => self.picture_mut(v).unwrap(),
            _ => &mut self.sprite.frames[self.frame],
        }
    }

    /// Settles what an undo or redo changed; card text, coats and the stand have no steps, so they may still differ.
    fn stepped(&mut self) {
        self.dirty = self.saved.as_ref() != Some(&self.sprite);
        self.stand_touched &= self.saved_stand.as_ref() != Some(&self.stand_text());
        (self.changed, self.status) = (true, None);
        self.repace();
    }

    fn snapshot(&self) -> Snapshot {
        snapshot_of(&self.sprite)
    }

    /// The carving height, which is how tall the views are.
    fn view_height(&self) -> usize {
        self.sprite
            .views
            .as_ref()
            .map_or(self.in_texels(self.height), |v| v[0].h)
    }

    /// `size` game pixels in the open sprite's own.
    fn in_texels(&self, size: f32) -> usize {
        (size * f32::from(self.sprite.detail.texels)).round() as usize
    }

    /// The most pixels a side the open sprite's frames and views can have.
    fn most_side(&self) -> usize {
        if self.is_card() {
            last_harvest_game::card_frame_most(self.sprite.detail) as usize
        } else {
            (MAX_SIZE / 2 * usize::from(self.sprite.detail.texels)).min(MAX_SIZE)
        }
    }

    /// The stand as saved, or a guess from the name and size when none was.
    fn load_stand(&mut self) {
        let saved = self.store.stand(&self.sprite.name);
        let known = saved.is_some();
        self.apply_stand(saved);
        self.saved_stand = (known && self.game_stand.is_none()).then(|| self.stand_text());
    }

    /// Sets the stand from how it was written, or a guess from the name and size when it wasn't.
    fn apply_stand(&mut self, saved: Option<String>) {
        self.stand_touched = false;
        self.view = None;
        let packed = last_harvest_game::art::ALL
            .iter()
            .find(|(n, _)| *n == self.sprite.name)
            .and_then(|(_, a)| a.first().copied());
        let open = self.open_prop_fields().map_or(0, |f| f.open);
        let (f, d) = (self.current(), f32::from(self.sprite.detail.texels));
        self.depth =
            last_harvest_game::default_prop_depth(f.w as f32 / d, f.h as f32 / d, packed, open);
        self.height = 10.0;
        self.lift = 0.0;
        self.fold = 0.0;
        let guess = || {
            let n = &self.sprite.name;
            if ["PLAYER", "SKINNY", "KID", "BIG", "CROW"]
                .iter()
                .any(|k| n.starts_with(k))
            {
                Stand::Figure { lift: 0.0 }
            } else if [
                "DIRT", "GRASS", "PATH", "ROAD", "SOIL", "SPROUTS", "BLOOD", "CORPSE",
            ]
            .iter()
            .any(|k| n.starts_with(k))
            {
                Stand::Ground
            } else {
                Stand::Prop { depth: self.depth }
            }
        };
        if saved.as_deref() == Some("carve") && self.sprite.views.is_some() {
            self.stand = CARVE;
            return;
        }
        if let Some(depth) = saved
            .as_deref()
            .and_then(last_harvest_game::turned)
            .filter(|_| self.sprite.views.is_some())
        {
            self.stand = TURNED;
            self.depth = depth.unwrap_or_else(|| self.outline_width());
            return;
        }
        let s = saved
            .as_deref()
            .and_then(sprite::parse_stand)
            .unwrap_or_else(guess);
        self.stand = match s {
            Stand::Prop { depth } => {
                self.depth = depth;
                0
            }
            Stand::Fold { rows } => {
                self.fold = rows;
                0
            }
            Stand::Slab { height, lift } => {
                (self.height, self.lift) = (height, lift);
                1
            }
            Stand::Figure { lift } => {
                self.lift = lift;
                2
            }
            Stand::Ground => 3,
            Stand::Carve { .. } => CARVE,
            Stand::Turned { .. } => TURNED,
        };
    }

    /// Makes `c` the brush's color, keeping the one before it for X to swap back to.
    fn pick_color(&mut self, c: Rgba) {
        if c != self.color {
            self.previous_color = std::mem::replace(&mut self.color, c);
        }
    }

    /// The words the status line shows now.
    /// Whether the last save is still being written, so nothing says it is saved yet.
    pub fn writing(&self) -> bool {
        self.store.writing()
    }

    /// The status line and its age, once the save it may tell of is written.
    fn status_now(&self) -> Option<(&str, f32)> {
        let (text, age) = self.status.as_ref()?;
        match self.writing() {
            true => Some(("Saving...", 0.0)),
            false => Some((text, *age)),
        }
    }

    /// The key the mod editor keeps the open page under, one ending in `/` for a folder of files.
    fn page_key(&self) -> Option<String> {
        use last_harvest_pack::browser::{MAP_KEY, PROP_KEY, SPRITE_KEY, TABLE_KEY, card_key};
        let name = &self.sprite.name;
        if let Some(id) = self.open_map_id() {
            return Some(format!("{MAP_KEY}{id}"));
        }
        if let Some(d) = &self.data {
            return Some(format!("{TABLE_KEY}{}", d.file));
        }
        if self.sound.is_some() {
            return self.sound_kept_as();
        }
        if let Some(id) = crate::store::props::id(name) {
            return Some(format!("{PROP_KEY}{id}"));
        }
        if let Some((kind, id)) = sprite::card_kind(name).zip(sprite::card_id(name)) {
            return Some(card_key(kind, &id));
        }
        (!name.is_empty()).then(|| format!("{SPRITE_KEY}{name}/"))
    }

    /// Marks the open page unsaved again where its save couldn't be written.
    fn mark_unkept(&mut self) {
        if self.unsaved() || !self.page_key().is_some_and(|k| self.store.unkept(&k)) {
            return;
        }
        if let Some(m) = &mut self.map {
            m.unkept();
        } else if let Some(d) = &mut self.data {
            d.unkept();
        } else if let Some(s) = &mut self.sound {
            s.unkept();
        } else {
            (self.saved, self.dirty) = (None, true);
            self.stand_touched = !self.is_card();
        }
    }

    pub fn said(&self) -> Option<&str> {
        self.status.as_ref().map(|s| &s.0[..])
    }

    /// Each picture of the open carving with blocks part filled or cut away by the other views: the picture, as a
    /// frame or a view, its name and how many of each.
    fn carving_faults(&self) -> Vec<Fault> {
        if self.stand != CARVE || self.is_card() {
            return Vec::new();
        }
        let d = usize::from(self.sprite.detail.block());
        let cut = self.sprite.cut_blocks().map(|c| c.len());
        let outline = if self.sprite.footprint.is_some() {
            Some(FOOTPRINT)
        } else {
            None
        };
        let frames = self.sprite.frames.iter().enumerate().map(|(i, f)| {
            let lost = if i == 0 && outline.is_none() {
                cut[2]
            } else {
                0
            };
            (i, None, format!("Frame {}", i + 1), f, lost)
        });
        let views = self.sprite.views.iter().flatten().enumerate();
        let views = views.map(|(v, f)| (0, Some(v), VIEW_NAMES[v].to_string(), f, cut[v]));
        let extras = CARVE_EXTRAS.iter().filter_map(|&v| {
            let lost = if Some(v) == outline { cut[2] } else { 0 };
            Some((
                0,
                Some(v),
                VIEW_NAMES[v].to_string(),
                self.picture(v)?,
                lost,
            ))
        });
        frames
            .chain(views)
            .chain(extras)
            .map(|(frame, view, name, f, cut)| Fault {
                frame,
                view,
                name,
                partial: f.partial_blocks(d).len(),
                cut,
            })
            .filter(|f| f.partial + f.cut > 0)
            .collect()
    }

    /// What to say about the carving just saved, when it is off its grid.
    fn carving_warning(&self) -> Option<Warning> {
        let faults = self.carving_faults();
        let (frame, view) = faults
            .iter()
            .find(|f| f.partial > 0)
            .map(|f| (f.frame, f.view))?;
        let count = |of: fn(&Fault) -> usize| {
            let named = faults.iter().filter(|f| of(f) > 0);
            let named: Vec<_> = named.map(|f| format!("{}: {}", f.name, of(f))).collect();
            let more = named.len().saturating_sub(4);
            let said = named[..named.len() - more].join(", ");
            match (named.is_empty(), more) {
                (true, _) => None,
                (_, 0) => Some(said),
                _ => Some(format!("{said} and {more} more")),
            }
        };
        let d = self.sprite.detail.block();
        let off = count(|f| f.partial).map(|n| {
            let why = format!(
                "{} is off the {d}x{d} grid, so each whole block fills in:",
                self.sprite.name
            );
            [why, n]
        });
        let cut = count(|f| f.cut).map(|n| {
            let why = "Also drawn in one view but cut away by the others:".to_string();
            [why, n]
        });
        Some(Warning {
            name: self.sprite.name.clone(),
            lines: off.into_iter().chain(cut).flatten().collect(),
            frame,
            view,
        })
    }

    /// Goes to the first picture the warning is about, its blocks marked.
    fn show_warned(&mut self) {
        let Some(w) = self.warning.take() else {
            return;
        };
        if self.sprite.name != w.name {
            self.open(&w.name);
        }
        self.frame = w.frame.min(self.sprite.frames.len() - 1);
        self.view = w.view;
        self.say("The marked blocks are the ones to fix");
    }

    pub fn say(&mut self, text: impl Into<String>) {
        let text = text.into();
        // Shown from age 0 to 4, so a long one starts before 0.
        let more = (text.chars().count() as f32 / 18.0 - 4.0).max(0.0);
        self.status = Some((text, -more));
    }

    fn remember(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        self.changed = true;
    }

    fn open(&mut self, name: &str) {
        self.selection = None;
        self.last_dot = None;
        self.status.take_if(|s| s.0 == NONE_OPEN);
        self.names = self.all_names();
        if self.open_table(name) || self.open_map(name) || self.open_sound(name) {
            return;
        }
        if let Some(s) = self.store.load(name) {
            self.data = None;
            self.leave_sound();
            self.data_link = self.data_link_for(name);
            self.map = None;
            self.trimmed = Default::default();
            self.sprite = s;
            self.frame = 0;
            self.undo.clear();
            self.redo.clear();
            self.dirty = false;
            self.changed = true;
            self.fit();
            self.load_stand();
            self.saved = Some(self.sprite.clone());
            self.load_game_art();
            self.load_family();
            self.load_front_style();
            self.load_card_parts();
            self.load_crop();
            self.load_edges();
            self.pace();
            self.stats &= self.is_card();
            self.coats_page &= !self.is_card() && !self.changes_game();
            if self.tool == Tool::Grenade && !self.wears_grenade() {
                self.tool = Tool::Pencil;
            }
            self.coat = None;
            self.naming = None;
            self.delete_armed = 0.0;
            if self.stats {
                self.load_other_cards();
            }
        } else if self.store.read(name, "0.png").is_some() {
            self.say(Self::undecodable(name));
        }
    }

    /// The sprites named like this one but for the last word, such as `KID_FRONT`, `KID_SIDE` and `KID_HURT`,
    /// in catalog order; at most `FAMILY_MAX`, around this one.
    fn family_names(&self) -> Vec<String> {
        let stem = |n: &str| n.rsplit_once('_').map(|(s, _)| s.to_string());
        let Some(mine) = stem(&self.sprite.name) else {
            return vec![self.sprite.name.clone()];
        };
        let all: Vec<String> = self
            .names
            .iter()
            .map(|(n, _)| n.clone())
            .filter(|n| stem(n).as_ref() == Some(&mine))
            .collect();
        let at = all.iter().position(|n| *n == self.sprite.name).unwrap_or(0);
        let start = at
            .saturating_sub(FAMILY_MAX / 2)
            .min(all.len().saturating_sub(FAMILY_MAX));
        all.into_iter().skip(start).take(FAMILY_MAX).collect()
    }

    /// Loads the rest of the family's frames for Compare; the open sprite draws from its live copy.
    fn load_family(&mut self) {
        self.family = if self.compare {
            self.family_names()
                .into_iter()
                .map(|n| {
                    let frames = if n == self.sprite.name {
                        Vec::new()
                    } else {
                        self.store.load(&n).map(|s| s.frames).unwrap_or_default()
                    };
                    (n, frames)
                })
                .collect()
        } else {
            Vec::new()
        };
    }

    /// Where Compare puts each of the family on the canvas, and the shared size of a pixel; None when it's off.
    fn compare_layout(&self) -> Option<(Vec<[f32; 2]>, f32)> {
        if !self.compare || self.view.is_some() || self.family.len() < 2 {
            return None;
        }
        let shown: Vec<&Frame> = self
            .family
            .iter()
            .map(|(n, frames)| self.family_frame(n, frames))
            .collect();
        let gap = 16.0;
        let across: f32 = shown.iter().map(|f| f.w as f32).sum();
        let tall = shown.iter().map(|f| f.h).max().unwrap_or(1) as f32;
        let room = CANVAS.w - gap * (shown.len() + 1) as f32;
        let zoom = (room / across)
            .min((CANVAS.h - 60.0) / tall)
            .floor()
            .max(1.0);
        let mut x = CANVAS.x + (CANVAS.w - (across * zoom + gap * (shown.len() - 1) as f32)) / 2.0;
        let origins = shown
            .iter()
            .map(|f| {
                let at = [x, CANVAS.y + (CANVAS.h - f.h as f32 * zoom) / 2.0];
                x += f.w as f32 * zoom + gap;
                at
            })
            .collect();
        Some((origins, zoom))
    }

    /// The frame Compare shows for one of the family: the same frame number as the open one, where it has it.
    fn family_frame<'a>(&'a self, name: &str, frames: &'a [Frame]) -> &'a Frame {
        if name == self.sprite.name {
            self.current()
        } else {
            frames
                .get(self.frame.min(frames.len().saturating_sub(1)))
                .unwrap_or(self.current())
        }
    }

    pub fn tick(&mut self, dt: f32) {
        self.clock += dt;
        self.sound_tick();
        self.delete_armed = (self.delete_armed - dt).max(0.0);
        self.mark_unkept();
        let writing = self.writing();
        if let Some((_, age)) = self.status.as_mut().filter(|_| !writing) {
            *age += dt;
            if *age > 4.0 {
                self.status = None;
            }
        }
        if self.playing && !self.sprite.frames.is_empty() {
            let first = self.first_played();
            let next =
                first + (self.clock * self.fps) as usize % (self.sprite.frames.len() - first);
            if next != self.frame {
                self.deselect();
            }
            self.frame = next;
        }
    }

    /// Canvas origin and size of one sprite pixel.
    fn grid(&self) -> ([f32; 2], f32) {
        if let Some((origins, zoom)) = self.compare_layout() {
            let at = self
                .family
                .iter()
                .position(|(n, _)| *n == self.sprite.name)
                .unwrap_or(0);
            return (origins[at], zoom);
        }
        let f = self.current();
        let fit = (CANVAS.w / f.w as f32)
            .min(CANVAS.h / f.h as f32)
            .floor()
            .max(1.0);
        let zoom = (fit * self.lens).round().max(1.0);
        let (w, h) = (f.w as f32 * zoom, f.h as f32 * zoom);
        (
            [
                CANVAS.x + (CANVAS.w - w) / 2.0 + self.pan[0],
                CANVAS.y + (CANVAS.h - h) / 2.0 + self.pan[1],
            ],
            zoom,
        )
    }

    /// Magnifies the pixel canvas `factor` times about `center`, then moves it by `pan`, in pane units.
    pub fn zoom_canvas(&mut self, center: [f32; 2], factor: f32, pan: [f32; 2]) {
        if self.map.is_some() {
            return self.map_pinch(center, factor, pan);
        }
        let (o, zoom) = self.grid();
        let under = [(center[0] - o[0]) / zoom, (center[1] - o[1]) / zoom];
        self.lens = (self.lens * factor).clamp(1.0, 32.0);
        self.pan = [0.0; 2];
        let (base, zoom) = self.grid();
        let (w, h) = (
            self.current().w as f32 * zoom,
            self.current().h as f32 * zoom,
        );
        // Some of the sprite always stays in sight.
        let reach = [(w + CANVAS.w) / 2.0 - 48.0, (h + CANVAS.h) / 2.0 - 48.0].map(|v| v.max(0.0));
        self.pan = [0, 1]
            .map(|i| (center[i] - under[i] * zoom - base[i] + pan[i]).clamp(-reach[i], reach[i]));
    }

    /// Fits the whole surface on the canvas again.
    pub fn fit(&mut self) {
        (self.lens, self.pan) = (1.0, [0.0; 2]);
    }

    /// Whether `p` is on the pixel canvas with nothing in front of it.
    pub fn on_canvas(&self, p: [f32; 2]) -> bool {
        CANVAS.contains(p)
            && self.pending.is_none()
            && self.ask.is_none()
            && !self.picturing()
            && !self.stats
            && !self.coats_page
            && !self.none_open()
    }

    /// Whether a pinch at `p` zooms what is drawn there; a page of lines or sounds has nothing to zoom.
    pub fn zooms(&self, p: [f32; 2]) -> bool {
        self.on_canvas(p) && self.data.is_none() && self.sound.is_none()
    }

    /// Whether `p` is on a row of the sprite list, or on the cards of the page of pictures.
    pub fn on_list(&self, p: [f32; 2]) -> bool {
        if self.picturing() {
            return self.on_pictures(p);
        }
        LIST.contains(p)
            && p[1] >= self.list_top()
            && self.browse.is_none()
            && self.pending.is_none()
            && self.ask.is_none()
    }

    /// Scrolls the sprite list `dy` pane units, the way a finger drags it.
    pub fn drag_list(&mut self, dy: f32) {
        if self.picturing() {
            return self.drag_pictures(dy);
        }
        self.wheel([LIST.x + 1.0, LIST.y + LIST.h - 1.0], dy / (LIST_ROW * 3.0));
    }

    /// Forgets where the pointer is, once a finger or pen lifts.
    pub fn unhover(&mut self) {
        self.hover = None;
    }

    /// The name or search being typed, while one is.
    pub fn text(&self) -> Option<&str> {
        if let Some((_, name)) = &self.naming {
            return Some(name);
        }
        if self.typing {
            Some(&self.filter)
        } else {
            self.ask.as_ref().map(|(_, name)| name.as_str())
        }
    }

    /// Whether the text being typed takes any case and spaces, as a card's name does, rather than a sprite name's capitals.
    pub fn free_text(&self) -> bool {
        self.naming.is_some()
            || match self.ask {
                Some((Ask::Palette | Ask::Blocks, _)) => true,
                Some((Ask::Copy | Ask::Farm | Ask::FarmGround, _)) => self.data.is_some(),
                _ => false,
            }
    }

    /// The box of the question that is open over the page.
    pub fn question_box(&self) -> Option<Rect> {
        if self.clearing || self.pending.is_some() {
            return Some(DIALOG);
        }
        (self.warning.is_some() || self.ask.is_some()).then_some(ASK_BOX)
    }

    /// The room the open page's title has, left of the buttons in its row, where nothing is pressed.
    pub fn title_room(&self) -> Rect {
        let row = self.buttons().into_iter().filter(|b| b.rect.y < 40.0);
        let end = row.map(|b| b.rect.x).fold(CANVAS.x + CANVAS.w, f32::min);
        Rect {
            x: LIST.x,
            y: 4.0,
            w: end - 8.0 - LIST.x,
            h: LIST.y - 8.0,
        }
    }

    /// The characters before the cursor, in a line that takes any letters.
    pub fn cursor(&self) -> Option<usize> {
        let (_, text) = self.naming.as_ref()?;
        Some(self.cursor.min(text.chars().count()))
    }

    /// Puts the cursor after `at` characters of the line being typed.
    pub fn set_cursor(&mut self, at: usize) {
        self.cursor = at;
    }

    /// Types `text` at the cursor, as much as the line takes; false when no line that takes any letters is open.
    pub fn type_text(&mut self, text: &str) -> bool {
        let Some(at) = self.cursor() else {
            return false;
        };
        if let Some((line, so_far)) = &mut self.naming {
            let room = line.max().saturating_sub(so_far.chars().count());
            let more: String = text.chars().filter(|&c| line.takes(c)).take(room).collect();
            so_far.insert_str(typing::byte_at(so_far, at), &more);
            self.cursor = at + more.chars().count();
        }
        true
    }

    /// Takes the character after the cursor, or the one before it when `back`.
    fn rub_out(&mut self, back: bool) {
        let Some(at) = self.cursor().and_then(|at| at.checked_sub(back.into())) else {
            return;
        };
        if let Some((_, text)) = &mut self.naming {
            let i = typing::byte_at(text, at);
            if i < text.len() {
                text.remove(i);
            }
            self.cursor = at;
        }
    }

    /// The line being typed with its cursor, up to `most` characters round it.
    fn typed(&self, most: usize) -> String {
        let text = self.naming.as_ref().map_or("", |(_, t)| t);
        typing::marked(text, self.cursor, most)
    }

    /// Replaces the name or search being typed, as typing `text` key by key would leave it.
    pub fn set_text(&mut self, text: &str) {
        if let Some((line, name)) = &mut self.naming {
            self.cursor = CURSOR_END;
            *name = text
                .chars()
                .filter(|&c| line.takes(c))
                .take(line.max())
                .collect();
            return;
        }
        if let Some((Ask::Palette, name)) = &mut self.ask {
            *name = text.chars().filter_map(lospec_char).take(64).collect();
            return;
        }
        if let Some((Ask::Blocks, value)) = &mut self.ask {
            *value = text.chars().filter_map(blocks_char).take(16).collect();
            return;
        }
        if let (Some((Ask::Copy | Ask::Farm | Ask::FarmGround, name)), Some(_)) =
            (&mut self.ask, &self.data)
        {
            *name = text.trim().chars().take(NAME_MAX).collect();
            return;
        }
        let clean: String = text
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == ' ')
            .map(|c| {
                if c == ' ' {
                    '_'
                } else {
                    c.to_ascii_uppercase()
                }
            })
            .collect();
        if self.typing {
            self.filter = clean;
            self.scroll = 0.0;
        } else if let Some((_, name)) = &mut self.ask {
            *name = clean;
        }
    }

    fn pixel_at(&self, p: [f32; 2]) -> (i32, i32) {
        let (o, zoom) = self.grid();
        (
            ((p[0] - o[0]) / zoom).floor() as i32,
            ((p[1] - o[1]) / zoom).floor() as i32,
        )
    }

    fn buttons(&self) -> Vec<Button> {
        let mut b = Vec::new();
        let mut push = |x: f32, y: f32, w: f32, h: f32, action: Action, label: &str, on: bool| {
            b.push(Button {
                rect: Rect { x, y, w, h },
                action,
                label: label.into(),
                on,
            });
        };
        if self.picturing() {
            self.picture_buttons(&mut push);
            return b;
        }
        if let Some(m) = &self.map {
            self.map_buttons(m, &mut push);
            return b;
        }
        if let Some(d) = &self.data {
            self.data_buttons(d, &mut push);
            return b;
        }
        if let Some(s) = &self.sound {
            self.sound_buttons(s, &mut push);
            return b;
        }
        if self.is_card() {
            push(410.0, 8.0, 94.0, 34.0, Action::Stats, "Stats T", self.stats);
        } else if self.built_in_still().is_some() {
            push(410.0, 8.0, 94.0, 34.0, Action::Generate, "Generate", false);
        } else if self.data_link.is_some() {
            push(410.0, 8.0, 94.0, 34.0, Action::Data, "Data", false);
        }
        let coats = if self.built_in_still().is_some() || self.data_link.is_some() {
            312.0
        } else {
            410.0
        };
        if !self.is_card() && !self.none_open() && !self.changes_game() {
            push(
                coats,
                8.0,
                94.0,
                34.0,
                Action::Coats,
                "Coats",
                self.coats_page,
            );
        }
        // The card editor's page has Delete in its toolbar.
        if !self.modding && (self.is_card() || self.is_prop()) {
            let x = if self.is_card() || coats == 410.0 {
                312.0
            } else {
                214.0
            };
            push(
                x,
                8.0,
                94.0,
                34.0,
                Action::Delete,
                "Delete",
                self.delete_armed > 0.0,
            );
        }
        if self.coats_page && !self.none_open() {
            self.coat_buttons(&mut push);
        }
        if self.stats && self.is_player_card() {
            self.line_buttons(&mut push);
            let starts = self.player_starts();
            let weapons = self.weapon_labels();
            let across = START_ACROSS.max(weapons.len().div_ceil(START_ROWS));
            let pitch = START_WIDE / across as f32;
            for (d, start) in starts.iter().enumerate() {
                let top = START_TOP + d as f32 * START_BLOCK;
                push(
                    CANVAS.x + 400.0,
                    top,
                    140.0,
                    26.0,
                    Action::StartDefault(d),
                    "Default",
                    start.is_none(),
                );
                let have = start.clone().unwrap_or_else(|| {
                    last_harvest_game::default_start(last_harvest_game::Tier::ALL[d])
                });
                for (w, (id, label)) in weapons.iter().enumerate() {
                    let (col, row) = (w % across, w / across);
                    let on = have.contains(id);
                    push(
                        CANVAS.x + 20.0 + col as f32 * pitch,
                        top + 30.0 + row as f32 * START_ROW,
                        pitch - 4.0,
                        22.0,
                        Action::StartWeapon(d, w),
                        label,
                        on,
                    );
                }
            }
            for i in 0..3 {
                let x = CANVAS.x + 20.0 + i as f32 * 180.0;
                push(
                    x + 100.0,
                    BASE_Y,
                    34.0,
                    26.0,
                    Action::PlayerBase(i, -1),
                    "-",
                    false,
                );
                push(
                    x + 138.0,
                    BASE_Y,
                    34.0,
                    26.0,
                    Action::PlayerBase(i, 1),
                    "+",
                    false,
                );
            }
            push(
                CANVAS.x + 400.0,
                FARM_Y,
                66.0,
                26.0,
                Action::PlayerFarm(-1),
                "<",
                false,
            );
            push(
                CANVAS.x + 474.0,
                FARM_Y,
                66.0,
                26.0,
                Action::PlayerFarm(1),
                ">",
                false,
            );
            for (x, w, action, label) in [
                (400.0, 32.0, Action::PlayerUnlock(-1), "<"),
                (436.0, 32.0, Action::PlayerUnlock(1), ">"),
                (472.0, 32.0, Action::PlayerUnlockBy(-1), "-"),
                (508.0, 32.0, Action::PlayerUnlockBy(1), "+"),
            ] {
                push(CANVAS.x + x, UNLOCK_Y, w, 25.0, action, label, false);
            }
        } else if self.stats {
            self.line_buttons(&mut push);
            for i in 0..STAT_ROWS.len() {
                let y = STAT_TOP + i as f32 * STAT_ROW;
                push(
                    CANVAS.x + 400.0,
                    y,
                    66.0,
                    STAT_BUTTON,
                    Action::StatStep(i, -1),
                    "-",
                    false,
                );
                push(
                    CANVAS.x + 474.0,
                    y,
                    66.0,
                    STAT_BUTTON,
                    Action::StatStep(i, 1),
                    "+",
                    false,
                );
            }
            let y = STAT_TOP + STAT_ROWS.len() as f32 * STAT_ROW;
            for (x, d, label) in [(400.0, -1, "<"), (474.0, 1, ">")] {
                push(
                    CANVAS.x + x,
                    y,
                    66.0,
                    STAT_BUTTON,
                    Action::Shot(d),
                    label,
                    false,
                );
            }
            let y = y + STAT_ROW;
            push(
                CANVAS.x + 400.0,
                y,
                66.0,
                STAT_BUTTON,
                Action::Sound(-1),
                "<",
                false,
            );
            push(
                CANVAS.x + 474.0,
                y,
                66.0,
                STAT_BUTTON,
                Action::Sound(1),
                ">",
                false,
            );
            if self.own_sound.is_some() {
                push(
                    CANVAS.x + 120.0,
                    y,
                    90.0,
                    STAT_BUTTON,
                    Action::DropSound,
                    "Drop own",
                    false,
                );
            }
            let y = y + STAT_ROW;
            push(
                CANVAS.x + 400.0,
                y,
                66.0,
                STAT_BUTTON,
                Action::Blood(-1),
                "<",
                false,
            );
            push(
                CANVAS.x + 474.0,
                y,
                66.0,
                STAT_BUTTON,
                Action::Blood(1),
                ">",
                false,
            );
            let fields = self
                .sprite
                .card
                .as_deref()
                .and_then(|t| last_harvest_game::card_fields(t).ok());
            for (i, name) in FLAG_NAMES.into_iter().enumerate() {
                let on = fields.as_ref().is_some_and(|f| f.flags[i].1);
                push(
                    CANVAS.x + 20.0 + i as f32 * 176.0,
                    y + STAT_ROW + 1.0,
                    168.0,
                    24.0,
                    Action::Flag(i),
                    name,
                    on,
                );
            }
        }
        let header = [
            (Action::Ask(Ask::New), "New"),
            (Action::Ask(Ask::Copy), "Copy"),
            (Action::History, "History R"),
            (Action::Revert, "Revert"),
            (Action::Save, "Save"),
        ];
        for (i, (a, l)) in header
            .into_iter()
            .enumerate()
            .filter(|(_, (a, _))| !(self.modding && *a == Action::History))
        {
            let on = (a == Action::Save && self.unsaved())
                || (a == Action::History && self.browse.is_some());
            push(512.0 + i as f32 * 102.0, 8.0, 94.0, 34.0, a, l, on);
        }
        if self.browse.is_some() {
            push(
                RESTORE.x,
                RESTORE.y,
                RESTORE.w,
                RESTORE.h,
                Action::Restore,
                "Restore",
                true,
            );
            push(BACK.x, BACK.y, BACK.w, BACK.h, Action::Back, "Back", false);
        }
        let tools = [
            (Tool::Pencil, "Pencil B"),
            (Tool::Eraser, "Eraser E"),
            (Tool::Fill, "Fill G"),
            (Tool::Picker, "Pick I"),
            (Tool::Select, "Select S"),
        ];
        let cell = |i: usize| (SIDE_X + (i % 3) as f32 * 79.0, 52.0 + (i / 3) as f32 * 38.0);
        for (i, (t, l)) in tools.into_iter().enumerate() {
            let (x, y) = cell(i);
            push(x, y, 74.0, 32.0, Action::Tool(t), l, self.tool_now() == t);
        }
        let (x, y) = cell(5);
        push(x, y, 74.0, 32.0, Action::Mirror, "Mirror M", self.mirror);
        push(
            SIDE_X + 128.0,
            192.0,
            50.0,
            26.0,
            Action::ClearColor,
            "Erase",
            false,
        );
        if !self.is_card() {
            push(
                SIDE_X + 182.0,
                192.0,
                50.0,
                26.0,
                Action::ClearIn3d,
                "No 3D",
                self.sprite.clear_in_3d.contains(&self.color),
            );
            push(
                SIDE_X,
                192.0,
                56.0,
                26.0,
                Action::PaintColor,
                "Paint",
                self.sprite
                    .paint
                    .colors
                    .contains(&[self.color[0], self.color[1], self.color[2]]),
            );
        }
        for (i, (t, l)) in [
            (Tool::Line, "Line"),
            (Tool::Rect, "Box"),
            (Tool::Ellipse, "Oval"),
        ]
        .into_iter()
        .enumerate()
        {
            let (x, y) = cell(6 + i);
            push(x, y, 74.0, 32.0, Action::Tool(t), l, self.tool_now() == t);
        }
        push(
            SIDE_X + 132.0,
            289.0,
            100.0,
            24.0,
            Action::Ask(Ask::Palette),
            "Lospec",
            self.palette_name.is_some(),
        );
        let cols = (SIDE_W / SWATCH) as usize;
        for (i, &c) in self.palette.iter().enumerate().take(
            cols * if self.is_prop() {
                PROP_PALETTE_ROWS
            } else {
                PALETTE_ROWS
            },
        ) {
            let (x, y) = (
                SIDE_X + (i % cols) as f32 * SWATCH,
                316.0 + (i / cols) as f32 * SWATCH,
            );
            push(
                x,
                y,
                SWATCH - 2.0,
                SWATCH - 2.0,
                Action::Color(c),
                "",
                self.color == c,
            );
        }
        if self.none_open() {
            return b;
        }
        self.prop_buttons(&mut push);
        if self.is_card() {
            push(
                SIDE_X,
                566.0,
                74.0,
                30.0,
                Action::Strike(false),
                "Hurt",
                false,
            );
            push(
                SIDE_X + 78.0,
                566.0,
                74.0,
                30.0,
                Action::Strike(true),
                "Kill",
                false,
            );
            push(
                SIDE_X + 156.0,
                566.0,
                76.0,
                30.0,
                Action::KillBy,
                ["by shot", "by cut", "by blast", "by fire"][self.cause as usize],
                false,
            );
            if self.still_row().is_some() {
                push(
                    SIDE_X,
                    600.0,
                    114.0,
                    30.0,
                    Action::Generate,
                    "Generate",
                    false,
                );
                push(
                    SIDE_X + 118.0,
                    600.0,
                    114.0,
                    30.0,
                    Action::ClearPart,
                    "Clear",
                    false,
                );
            }
        }
        for (i, l) in STANDS.into_iter().enumerate().filter(|_| !self.is_card()) {
            push(
                SIDE_X + (i % 3) as f32 * 78.0,
                573.0 + (i / 3) as f32 * 32.0,
                74.0,
                30.0,
                Action::Stand(i as u8),
                l,
                self.stand == i as u8,
            );
        }
        if (self.stand < 2 || matches!(self.stand, CARVE | TURNED)) && !self.is_card() {
            push(
                SIDE_X + 130.0,
                640.0,
                46.0,
                30.0,
                Action::Depth(-1),
                "-",
                false,
            );
            push(
                SIDE_X + 182.0,
                640.0,
                46.0,
                30.0,
                Action::Depth(1),
                "+",
                false,
            );
        }
        if self.floats() {
            push(
                SIDE_X + 130.0,
                FLOAT_Y,
                46.0,
                28.0,
                Action::Float(-1),
                "-",
                false,
            );
            push(
                SIDE_X + 182.0,
                FLOAT_Y,
                46.0,
                28.0,
                Action::Float(1),
                "+",
                false,
            );
        }
        if self.stand == 0 && !self.is_card() {
            push(
                SIDE_X + 130.0,
                672.0,
                46.0,
                28.0,
                Action::Fold(-1),
                "-",
                false,
            );
            push(
                SIDE_X + 182.0,
                672.0,
                46.0,
                28.0,
                Action::Fold(1),
                "+",
                false,
            );
        }
        if self.takes_detail() {
            push(
                SIDE_X + 130.0,
                DETAIL_Y,
                46.0,
                28.0,
                Action::Detail(-1),
                "-",
                false,
            );
            push(
                SIDE_X + 182.0,
                DETAIL_Y,
                46.0,
                28.0,
                Action::Detail(1),
                "+",
                false,
            );
        }
        if self.takes_alpha() {
            push(
                SIDE_X + 130.0,
                ALPHA_Y,
                46.0,
                26.0,
                Action::Alpha(-1),
                "-",
                false,
            );
            push(
                SIDE_X + 182.0,
                ALPHA_Y,
                46.0,
                26.0,
                Action::Alpha(1),
                "+",
                false,
            );
        }
        if self.wears_grenade() {
            push(
                SIDE_X,
                GRENADE_Y,
                114.0,
                30.0,
                Action::Tool(Tool::Grenade),
                "Grenade W",
                self.tool_now() == Tool::Grenade,
            );
            push(
                SIDE_X + 118.0,
                GRENADE_Y,
                114.0,
                30.0,
                Action::HideGrenade,
                "Hide",
                self.sprite.worn == [Worn::Hidden],
            );
        }
        push(
            SIDE_X + 130.0,
            704.0,
            46.0,
            28.0,
            Action::Fps(-1),
            "-",
            false,
        );
        push(
            SIDE_X + 182.0,
            704.0,
            46.0,
            28.0,
            Action::Fps(1),
            "+",
            false,
        );
        push(
            SIDE_X,
            736.0,
            114.0,
            28.0,
            Action::Onion,
            "Onion O",
            self.onion,
        );
        push(
            SIDE_X + 118.0,
            736.0,
            114.0,
            28.0,
            Action::Compare,
            "Compare C",
            self.compare,
        );
        let carving = self.stand == CARVE && self.sprite.views.is_some();
        let room = self.frames_shown();
        let shown = self.sprite.frames.len().min(room);
        let first = self
            .frame
            .saturating_sub(room - 1)
            .min(self.sprite.frames.len() - shown);
        for i in first..first + shown {
            push(
                CANVAS.x + (i - first) as f32 * (THUMB + 6.0),
                622.0,
                THUMB,
                THUMB,
                Action::Frame(i),
                "",
                i == self.frame && self.view.is_none(),
            );
        }
        let after = CANVAS.x + shown as f32 * (THUMB + 6.0);
        push(after, 622.0, 44.0, THUMB, Action::AddFrame, "+", false);
        if self.stands_whole() {
            let action = if self.sprite.top.is_some() {
                Action::View(TOP)
            } else {
                Action::AddTop
            };
            push(
                after + 56.0,
                622.0,
                THUMB,
                THUMB,
                action,
                "",
                self.view == Some(TOP),
            );
        }
        if self.has_backs() {
            let action = if self.sprite.back(self.frame).is_some() {
                Action::View(BEHIND)
            } else {
                Action::AddView(BEHIND)
            };
            let beside = if self.stands_whole() {
                THUMB + 6.0
            } else {
                0.0
            };
            push(
                after + 56.0 + beside,
                622.0,
                THUMB,
                THUMB,
                action,
                "",
                self.view == Some(BEHIND),
            );
        }
        if carving {
            // Narrower than a frame's, so all six fit beside two frames.
            let slot = 52.0;
            for (i, v) in [0, 1].into_iter().chain(CARVE_EXTRAS).enumerate() {
                let action = if v < 2 || optional(&self.sprite, v).is_some() {
                    Action::View(v)
                } else {
                    Action::AddView(v)
                };
                push(
                    after + 56.0 + i as f32 * (slot + 4.0),
                    622.0,
                    slot,
                    THUMB,
                    action,
                    "",
                    self.view == Some(v),
                );
            }
        } else if self.by_views() {
            push(
                after + 56.0,
                622.0,
                THUMB,
                THUMB,
                Action::View(1),
                "",
                self.view == Some(1),
            );
        }
        let row = 700.0;
        push(CANVAS.x, row, 40.0, 30.0, Action::MoveFrame(-1), "<", false);
        push(
            CANVAS.x + 46.0,
            row,
            40.0,
            30.0,
            Action::MoveFrame(1),
            ">",
            false,
        );
        push(
            CANVAS.x + 92.0,
            row,
            70.0,
            30.0,
            Action::DeleteFrame,
            "Delete",
            false,
        );
        push(
            CANVAS.x + 168.0,
            row,
            70.0,
            30.0,
            Action::Play,
            if self.playing { "Stop" } else { "Play" },
            self.playing,
        );
        push(
            CANVAS.x + 368.0,
            row,
            34.0,
            30.0,
            Action::Width(-1),
            "-",
            false,
        );
        push(
            CANVAS.x + 404.0,
            row,
            34.0,
            30.0,
            Action::Width(1),
            "+",
            false,
        );
        push(
            CANVAS.x + 490.0,
            row,
            34.0,
            30.0,
            Action::Height(-1),
            "-",
            false,
        );
        push(
            CANVAS.x + 526.0,
            row,
            34.0,
            30.0,
            Action::Height(1),
            "+",
            false,
        );
        if self.settings_only() {
            self.settings_buttons(&mut b);
        } else if self.changes_game() {
            b.retain(|b| !matches!(b.action, Action::PaintColor | Action::Stand(CARVE | TURNED)));
            b.push(Button {
                rect: Rect {
                    x: if self.data_link.is_some() {
                        312.0
                    } else {
                        410.0
                    },
                    y: 8.0,
                    w: 94.0,
                    h: 34.0,
                },
                action: Action::KeepGames,
                label: "Game's art".into(),
                on: false,
            });
        }
        b
    }

    /// Leaves only what changes the game's sprite without drawing it, its stand moved up into the palette's place.
    fn settings_buttons(&self, b: &mut Vec<Button>) {
        let games = self.game_stand.is_some();
        b.retain(|b| match b.action {
            Action::Stand(s @ (CARVE | TURNED)) => s == self.stand_shown(),
            Action::Depth(_) | Action::Float(_) | Action::Fold(_) => !games,
            Action::Ask(k) => k != Ask::Palette,
            Action::Revert
            | Action::Save
            | Action::Data
            | Action::ClearIn3d
            | Action::Stand(_)
            | Action::Frame(_)
            | Action::Play => true,
            _ => false,
        });
        for b in b.iter_mut() {
            match b.action {
                Action::Stand(s) => {
                    b.on = s == self.stand_shown();
                    b.rect.y -= SETTINGS_UP;
                }
                Action::Depth(_) | Action::Float(_) | Action::Fold(_) => b.rect.y -= SETTINGS_UP,
                Action::Play => b.rect.x = CANVAS.x,
                _ => {}
            }
        }
        b.push(Button {
            rect: DRAW_OWN,
            action: Action::DrawOwn,
            label: "Draw my own".into(),
            on: true,
        });
    }

    pub fn mouse_down(&mut self, p: [f32; 2], right: bool, shift: bool) {
        let shut = self
            .pictures_shut
            .take_if(|at| self.clock - *at < pictures::EXTRA_TAP);
        if shut.is_some() && p[1] < CANVAS.y {
            return;
        }
        if self.clearing {
            if let Some(&(_, choice)) = CLEAR_CHOICES
                .iter()
                .enumerate()
                .find(|(i, _)| clear_rect(*i).contains(p))
                .map(|(_, c)| c)
            {
                self.decide_clear(choice);
            }
            return;
        }
        if self.pending.is_some() {
            if let Some(&(_, choice)) = CHOICES
                .iter()
                .enumerate()
                .find(|(i, _)| choice_rect(*i).contains(p))
                .map(|(_, c)| c)
            {
                self.decide(choice);
            }
            return;
        }
        if self.warning.is_some() {
            if ask_rect(0).contains(p) {
                self.show_warned();
            } else if ask_rect(1).contains(p) || !ASK_BOX.contains(p) {
                self.warning = None;
            }
            return;
        }
        if self.ask.is_some() {
            if ask_rect(0).contains(p) {
                self.confirm_ask();
            } else if ask_rect(1).contains(p) || !ASK_BOX.contains(p) {
                self.ask = None;
            }
            return;
        }
        if self.picturing() {
            match self.buttons().into_iter().find(|b| b.rect.contains(p)) {
                Some(b) => self.act(b.action, shift),
                None => self.settle_name(),
            }
            return;
        }
        if self.browse.is_some() {
            let allowed = |a: &Action| {
                matches!(
                    a,
                    Action::History
                        | Action::Restore
                        | Action::Back
                        | Action::Frame(_)
                        | Action::View(_)
                        | Action::Play
                )
            };
            if let Some(b) = self
                .buttons()
                .into_iter()
                .find(|b| b.rect.contains(p) && allowed(&b.action))
            {
                self.act(b.action, shift);
            } else if LIST.contains(p) && p[1] >= HISTORY_TOP {
                let i = ((p[1] - HISTORY_TOP) / HISTORY_ROW) as usize;
                if self.browse.as_ref().is_some_and(|b| i < b.commits.len()) {
                    self.show_version(i);
                }
            }
            return;
        }
        if self.typing && !LIST.contains(p) {
            return self.cancel_search();
        }
        if LIST.contains(p) {
            if p[1] < self.list_top() {
                self.typing = true;
                return;
            }
            let i = ((p[1] - self.list_top() + self.scroll) / LIST_ROW) as usize;
            match self.rows().get(i) {
                Some(Row::Heading { title, .. }) => {
                    let title = *title;
                    match self.unfolded.iter().position(|t| *t == title) {
                        Some(at) => _ = self.unfolded.remove(at),
                        None => self.unfolded.push(title),
                    }
                    self.wheel([LIST.x + 1.0, LIST.y + 1.0], 0.0);
                }
                Some(Row::Sprite((name, _))) => {
                    let name = name.clone();
                    self.typing = false;
                    self.switch_to(name);
                }
                None => {}
            }
            return;
        }
        if self.data.is_some() {
            match self.buttons().into_iter().find(|b| b.rect.contains(p)) {
                Some(b) => self.act(b.action, shift),
                None if self.click_typed(p) || self.press_tint(p) => {}
                None => self.naming = None,
            }
            return;
        }
        if self.sound.is_some() {
            match self.buttons().into_iter().find(|b| b.rect.contains(p)) {
                Some(b) => self.act(b.action, shift),
                None => self.sound_down(p),
            }
            return;
        }
        if self.map.is_some() {
            match self.buttons().into_iter().find(|b| b.rect.contains(p)) {
                Some(b) => self.act(b.action, shift),
                None => self.map_down(p, right, shift),
            }
            return;
        }
        for (i, bar) in self.bars().iter().enumerate() {
            if bar.contains(p) {
                self.channel = Some(i);
                self.drag(p);
                return;
            }
        }
        if let Some(b) = self.buttons().into_iter().find(|b| b.rect.contains(p)) {
            self.act(b.action, shift);
            return;
        }
        if self.naming.take().is_some() {
            return;
        }
        if let Some((origins, zoom)) = self.compare_layout().filter(|_| CANVAS.contains(p)) {
            let hit = self.family.iter().zip(&origins).find(|((n, frames), o)| {
                let f = self.family_frame(n, frames);
                *n != self.sprite.name
                    && (o[0]..o[0] + f.w as f32 * zoom).contains(&p[0])
                    && (o[1]..o[1] + f.h as f32 * zoom).contains(&p[1])
            });
            if let Some(((name, _), _)) = hit {
                let name = name.clone();
                self.switch_to(name);
                return;
            }
        }
        if CANVAS.contains(p) && !self.stats && !self.coats_page && !self.none_open() {
            let (x, y) = self.pixel_at(p);
            if self.settings_only() {
                if let Some(c) = self.current().get(x, y).filter(|c| c[3] > 0) {
                    self.previous_color = std::mem::replace(&mut self.color, c);
                }
                return;
            }
            if self.tool_now() == Tool::Grenade {
                if !right && self.wears_grenade() {
                    self.place_grenade(x, y, shift);
                }
                return;
            }
            if self.tool_now() == Tool::Select && !right {
                self.grab = Some(match &self.selection {
                    Some(sel) if sel.contains(x, y) => {
                        self.lift();
                        let sel = self.selection.as_ref().unwrap();
                        Grab::Move(x - sel.x, y - sel.y)
                    }
                    _ => {
                        self.place();
                        self.selection = None;
                        Grab::From(x, y)
                    }
                });
                return;
            }
            if self.tool_now().shapes() && !right {
                self.remember();
                self.drawing = Some(Drawing {
                    from: (x, y),
                    base: self.current().clone(),
                    shift,
                });
                self.draw_shape((x, y));
                return;
            }
            if right || self.tool_now() == Tool::Picker {
                if let Some(c) = self.current().get(x, y).filter(|c| c[3] > 0) {
                    self.pick_color(c);
                    if !right && self.tool == Tool::Picker {
                        self.tool = self.before_pick;
                    }
                }
                return;
            }
            self.remember();
            match self
                .last_dot
                .filter(|_| shift && matches!(self.tool, Tool::Pencil | Tool::Eraser))
            {
                Some(from) => self.line(from, (x, y)),
                None => self.paint(x, y),
            }
            self.stroke = Some((x, y));
        }
    }

    pub fn drag(&mut self, p: [f32; 2]) {
        self.hover = Some(p);
        if self.picturing() {
            return;
        }
        if self.map.is_some() {
            return self.map_drag(p);
        }
        if self.data.is_some() {
            return self.slide_tint(p);
        }
        if self.sound.is_some() {
            return self.sound_drag(p);
        }
        if let Some(i) = self.channel {
            let bar = self.bars()[i];
            self.color[i] = (((p[0] - bar.x) / bar.w).clamp(0.0, 1.0) * 255.0).round() as u8;
            self.color[3] = 255;
            return;
        }
        if let Some(grab) = self.grab {
            let (x, y) = self.pixel_at(p);
            match grab {
                Grab::From(ax, ay) => {
                    let f = self.current();
                    let clamp = |v: i32, max: usize| v.clamp(0, max as i32 - 1);
                    let (x0, x1) = (clamp(ax.min(x), f.w), clamp(ax.max(x), f.w));
                    let (y0, y1) = (clamp(ay.min(y), f.h), clamp(ay.max(y), f.h));
                    self.selection = Some(Selection {
                        x: x0,
                        y: y0,
                        w: (x1 - x0 + 1) as usize,
                        h: (y1 - y0 + 1) as usize,
                        float: None,
                    });
                }
                Grab::Move(gx, gy) => self.shift_selection(x - gx, y - gy),
            }
            return;
        }
        if self.drawing.is_some() {
            let to = self.pixel_at(p);
            self.draw_shape(to);
            return;
        }
        let Some((lx, ly)) = self.stroke else { return };
        if matches!(self.tool_now(), Tool::Fill | Tool::Picker | Tool::Select) {
            return;
        }
        let (x, y) = self.pixel_at(p);
        // Every pixel on the line from the last one, so a quick drag leaves no gaps.
        self.line((lx, ly), (x, y));
        self.stroke = Some((x, y));
    }

    pub fn mouse_up(&mut self) {
        self.map_up();
        self.let_go_of_tint();
        self.sound_up();
        self.stroke = None;
        self.drawing = None;
        self.channel = None;
        if matches!(self.grab.take(), Some(Grab::From(..)))
            && self.selection.as_ref().is_some_and(|s| s.w * s.h == 1)
        {
            self.selection = None;
        }
    }

    /// Lifts the selected pixels off the surface so they can move, leaving clear pixels behind.
    fn lift(&mut self) {
        let Some(sel) = self.selection.clone().filter(|s| s.float.is_none()) else {
            return;
        };
        self.remember();
        let mut float = Frame::blank(sel.w, sel.h);
        let f = self.current_mut();
        for y in 0..sel.h as i32 {
            for x in 0..sel.w as i32 {
                float.set(x, y, f.get(sel.x + x, sel.y + y).unwrap_or(CLEAR));
                f.set(sel.x + x, sel.y + y, CLEAR);
            }
        }
        self.selection = Some(Selection {
            float: Some(float),
            ..sel
        });
    }

    /// Puts floating pixels down where they are; the selection stays as a rectangle.
    fn place(&mut self) {
        let Some(Selection {
            x,
            y,
            float: Some(f),
            ..
        }) = self.selection.clone()
        else {
            return;
        };
        stamp(self.current_mut(), &f, x, y);
        if let Some(sel) = &mut self.selection {
            sel.float = None;
        }
        self.changed = true;
    }

    /// Ends the selection, putting any floating pixels down first.
    fn deselect(&mut self) {
        self.place();
        self.selection = None;
        self.grab = None;
    }

    fn shift_selection(&mut self, x: i32, y: i32) {
        self.lift();
        if let Some(sel) = &mut self.selection {
            (sel.x, sel.y) = (x, y);
        }
        self.changed = true;
    }

    fn copy(&mut self) {
        if self.none_open() {
            return;
        }
        let Some(sel) = &self.selection else {
            self.say("Select some pixels first: S, then drag");
            return;
        };
        let pixels = match &sel.float {
            Some(f) => f.clone(),
            None => {
                let mut out = Frame::blank(sel.w, sel.h);
                for y in 0..sel.h as i32 {
                    for x in 0..sel.w as i32 {
                        out.set(
                            x,
                            y,
                            self.current().get(sel.x + x, sel.y + y).unwrap_or(CLEAR),
                        );
                    }
                }
                out
            }
        };
        let (w, h) = (pixels.w, pixels.h);
        self.clipboard = Some((pixels, sel.x, sel.y));
        self.say(format!(
            "Copied {w} x {h}: pick a surface and paste with Cmd+V"
        ));
    }

    /// Clears the selected pixels, or drops floating ones.
    fn clear_selection(&mut self) {
        let Some(sel) = self.selection.clone() else {
            return;
        };
        if sel.float.is_none() {
            self.remember();
            let f = self.current_mut();
            for y in 0..sel.h as i32 {
                for x in 0..sel.w as i32 {
                    f.set(sel.x + x, sel.y + y, CLEAR);
                }
            }
        }
        self.selection = None;
        self.changed = true;
    }

    /// Clears the paint color from every frame, or from the carving view on the canvas.
    fn clear_color(&mut self) {
        let c = self.color;
        let hex = sprite::hex(c);
        let in_view = self.view.is_some();
        let count = |f: &Frame| f.px.iter().filter(|&&p| p == c).count();
        let n = if in_view {
            count(self.current())
        } else {
            self.sprite.frames.iter().map(count).sum()
        };
        if n == 0 {
            return self.say(format!("No {hex} pixels to clear"));
        }
        self.remember();
        let frames = if in_view {
            std::slice::from_mut(self.current_mut())
        } else {
            &mut self.sprite.frames[..]
        };
        frames
            .iter_mut()
            .flat_map(|f| f.px.iter_mut())
            .filter(|p| **p == c)
            .for_each(|p| *p = CLEAR);
        self.say(format!("Cleared {n} {hex} pixels"));
    }

    /// Leaves the paint color out of the 3D view, keeping it in 2D, or puts it back.
    fn clear_in_3d(&mut self) {
        let (c, list) = (self.color, &mut self.sprite.clear_in_3d);
        let gone = match list.iter().position(|&k| k == c) {
            Some(i) => {
                list.remove(i);
                false
            }
            None => {
                list.push(c);
                true
            }
        };
        let n = list.len();
        self.dirty = true;
        self.changed = true;
        self.say(format!(
            "{} {} the 3D view; {n} color{} cleared in 3D",
            sprite::hex(c),
            if gone { "left out of" } else { "back in" },
            if n == 1 { "" } else { "s" }
        ));
    }

    fn paste(&mut self) {
        if self.none_open() {
            return self.say(NONE_OPEN);
        }
        let Some((pixels, x, y)) = self.clipboard.clone() else {
            self.say("Nothing copied yet");
            return;
        };
        self.deselect();
        self.remember();
        let f = self.current();
        // Where it was copied from, pulled in to the nearest edge; one too big for the surface lines up with its far edge.
        let inside = |v: i32, size: usize, max: usize| {
            let room = max as i32 - size as i32;
            v.min(room).max(room.min(0))
        };
        let (x, y) = (inside(x, pixels.w, f.w), inside(y, pixels.h, f.h));
        self.selection = Some(Selection {
            x,
            y,
            w: pixels.w,
            h: pixels.h,
            float: Some(pixels),
        });
        self.tool = Tool::Select;
        self.say("Pasted: drag or use the arrow keys to line it up, Enter to place");
    }

    pub fn wheel(&mut self, p: [f32; 2], dy: f32) {
        if self.picturing() {
            // A wheel's notch is a whole row; a trackpad's many small steps add up to one.
            let rows = if dy.abs() < 1.0 { dy * 0.3 } else { dy.round() };
            return self.scroll_pictures(-rows);
        }
        if self.map.is_some() && !LIST.contains(p) {
            return self.map_wheel(p, dy);
        }
        if self.data.is_some() && !LIST.contains(p) {
            if dy != 0.0 {
                self.data_wheel(p, if dy > 0.0 { -1 } else { 1 });
            }
            return;
        }
        if self.sound.is_some() && !LIST.contains(p) {
            if dy != 0.0 {
                self.act(Action::SoundOpPage(if dy > 0.0 { -1 } else { 1 }), false);
            }
            return;
        }
        if LIST.contains(p) {
            let max = (self.rows().len() as f32 * LIST_ROW - (LIST.h - (self.list_top() - LIST.y)))
                .max(0.0);
            self.scroll = (self.scroll - dy * LIST_ROW * 3.0).clamp(0.0, max);
        }
    }

    /// Paints every pixel from `a` to `b`, leaving out `a` itself, which is already painted.
    fn line(&mut self, (ax, ay): (i32, i32), (bx, by): (i32, i32)) {
        let steps = (bx - ax).abs().max((by - ay).abs()).max(1);
        for k in 1..=steps {
            let t = k as f32 / steps as f32;
            self.paint(
                ax + ((bx - ax) as f32 * t).round() as i32,
                ay + ((by - ay) as f32 * t).round() as i32,
            );
        }
    }

    /// Redraws the shape being dragged out, from where it started to `to`, over the surface as it was.
    fn draw_shape(&mut self, (bx, by): (i32, i32)) {
        let Some(d) = self.drawing.clone() else {
            return;
        };
        *self.current_mut() = d.base;
        let (ax, ay) = d.from;
        match self.tool_now() {
            Tool::Line => {
                let (mut dx, mut dy) = (bx - ax, by - ay);
                if d.shift {
                    // Straight: across, down, or at 45 degrees, whichever the drag is nearest.
                    if dx.abs() > 2 * dy.abs() {
                        dy = 0;
                    } else if dy.abs() > 2 * dx.abs() {
                        dx = 0;
                    } else {
                        let n = dx.abs().max(dy.abs());
                        (dx, dy) = (n * dx.signum(), n * dy.signum());
                    }
                }
                self.paint(ax, ay);
                self.line((ax, ay), (ax + dx, ay + dy));
            }
            Tool::Rect | Tool::Ellipse => {
                let (x0, x1, y0, y1) = (ax.min(bx), ax.max(bx), ay.min(by), ay.max(by));
                let inside = |x: i32, y: i32| {
                    if self.tool_now() == Tool::Rect {
                        return (x0..=x1).contains(&x) && (y0..=y1).contains(&y);
                    }
                    let (rx, ry) = ((x1 - x0 + 1) as f32 / 2.0, (y1 - y0 + 1) as f32 / 2.0);
                    let (cx, cy) = (x0 as f32 + rx, y0 as f32 + ry);
                    let (u, v) = ((x as f32 + 0.5 - cx) / rx, (y as f32 + 0.5 - cy) / ry);
                    u * u + v * v <= 1.0
                };
                let edge = |x: i32, y: i32| {
                    [(1, 0), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(ox, oy)| !inside(x + ox, y + oy))
                };
                let dots: Vec<(i32, i32)> = (y0..=y1)
                    .flat_map(|y| (x0..=x1).map(move |x| (x, y)))
                    .filter(|&(x, y)| inside(x, y) && (d.shift || edge(x, y)))
                    .collect();
                for (x, y) in dots {
                    self.paint(x, y);
                }
            }
            _ => {}
        }
        self.changed = true;
    }

    fn paint(&mut self, x: i32, y: i32) {
        self.last_dot = Some((x, y));
        let c = if self.tool == Tool::Eraser {
            CLEAR
        } else {
            self.color
        };
        let w = self.current().w as i32;
        let (mirror, tool) = (self.mirror, self.tool);
        let f = self.current_mut();
        match tool {
            Tool::Fill => {
                f.fill(x, y, c);
                if mirror {
                    f.fill(w - 1 - x, y, c);
                }
            }
            _ => {
                f.set(x, y, c);
                if mirror {
                    f.set(w - 1 - x, y, c);
                }
            }
        }
        self.changed = true;
    }

    fn bars(&self) -> [Rect; 3] {
        [0, 1, 2].map(|i| Rect {
            x: SIDE_X + 34.0,
            y: 226.0 + i as f32 * 22.0,
            w: SIDE_W - 34.0,
            h: 16.0,
        })
    }

    fn act(&mut self, a: Action, shift: bool) {
        if let Action::Picture(a) = a {
            return self.picture_act(a);
        }
        if a == Action::Save
            && let Some((line, text)) = self.naming.take()
        {
            self.commit_line(line, text);
        }
        let step = if shift { 8 } else { 1 };
        // A stand's numbers move by a pixel of the sprite's own grid.
        let nudge = step as f32 / f32::from(self.sprite.detail.grid);
        let any_sprite = matches!(
            a,
            Action::Ask(Ask::New)
                | Action::Tool(_)
                | Action::Color(_)
                | Action::Mirror
                | Action::Onion
                | Action::Fps(_)
        );
        if self.none_open() && !any_sprite {
            return self.say(NONE_OPEN);
        }
        if self.settings_only() && self.map.is_none() && self.data.is_none() && self.sound.is_none()
        {
            let draws = matches!(
                a,
                Action::Tool(_)
                    | Action::Mirror
                    | Action::Onion
                    | Action::Compare
                    | Action::ClearColor
                    | Action::AddFrame
                    | Action::DeleteFrame
                    | Action::MoveFrame(_)
                    | Action::AddView(_)
                    | Action::AddTop
                    | Action::Width(_)
                    | Action::Height(_)
                    | Action::Detail(_)
            );
            if draws {
                return self.say("This is the game's art: press Draw my own to draw over it");
            }
        }
        if self.map.is_some() && self.map_act(a, shift) {
            return;
        }
        if self.data.is_some() && self.data_act(a, shift) {
            return;
        }
        if self.sound.is_some() && self.sound_act(a, shift) {
            return;
        }
        match a {
            Action::SoundPlay
            | Action::SoundStop
            | Action::SoundPlaySel
            | Action::SoundPlayTake
            | Action::SoundCompare
            | Action::SoundAudition
            | Action::SoundPlays(_)
            | Action::SoundBeat(_)
            | Action::SoundPlaced
            | Action::SoundBed
            | Action::SoundAdd(_)
            | Action::SoundStep(..)
            | Action::SoundMove(..)
            | Action::SoundRemove(_)
            | Action::SoundEditOp(_)
            | Action::SoundOpPage(_)
            | Action::SoundTrimSel
            | Action::SoundRefresh
            | Action::SoundVariant
            | Action::SoundAsTake
            | Action::SoundMake
            | Action::SoundKeepSel
            | Action::SoundKeep(_)
            | Action::SoundDiscard
            | Action::SoundDropSel
            | Action::SoundRecord
            | Action::SoundThreshold(_)
            | Action::SoundGap(_)
            | Action::SoundLine(_)
            | Action::SoundImport => {}
            Action::MapTool(_)
            | Action::Ground(_)
            | Action::PickProp(_)
            | Action::PickPage(_)
            | Action::Picket(_)
            | Action::MapSize(..)
            | Action::MapSky(_)
            | Action::NewSky
            | Action::Randomize
            | Action::MapFit
            | Action::PropDefaults => {}
            Action::DataStep(..)
            | Action::DataEdit(_)
            | Action::DataRemove(_)
            | Action::DataTint(_)
            | Action::DataHex
            | Action::DataColor(..)
            | Action::DataChoice(..)
            | Action::DataSprite(..)
            | Action::DataPaint(_)
            | Action::DataAdd
            | Action::DataPage(_)
            | Action::DataOffer(_)
            | Action::DataPick(..)
            | Action::DataPicked(_)
            | Action::DataPickPage(_)
            | Action::DataPickDone
            | Action::DataCodes(_)
            | Action::DataCode(_) => {}
            Action::WeaponLines
            | Action::WeaponLevel(_)
            | Action::WeaponMax(_)
            | Action::WeaponDoes(_)
            | Action::WeaponStep(..)
            | Action::WeaponType(_)
            | Action::WeaponPick(..)
            | Action::WeaponTab(_)
            | Action::WeaponStyle
            | Action::WeaponTry => {}
            Action::LineFrame(_) | Action::LineFps(_) => {}
            Action::PlayerBase(i, d) => {
                let t = last_harvest_game::tuning::tuning();
                let own = [t.player_hp, t.player_speed, t.player_magnet][i];
                let now =
                    last_harvest_game::player_fields(self.sprite.card.as_deref().unwrap_or(""))
                        .ok()
                        .and_then(|f| f.base[i])
                        .unwrap_or(own);
                let next = (now + BASE_STEPS[i] * (d * step) as f32).clamp(1.0, 1000.0);
                let value = (next != own).then(|| next.to_string());
                self.set_card(last_harvest_game::PLAYER_BASE_KEYS[i], value.as_deref());
            }
            Action::Picture(_) => {}
            Action::Data => {
                if let Some(name) = self.data_link.clone() {
                    self.switch_to(name);
                }
            }
            Action::Cover => self.edit_prop(|f| f.cover = !f.cover),
            Action::Open(d) => {
                self.edit_prop(|f| f.open = (f.open as i32 + d * step).clamp(0, 64) as usize)
            }
            Action::Hp(d) => self.edit_prop(|f| {
                f.hp = (f.hp + (d * step * 10) as f32).clamp(0.0, last_harvest_game::PROP_MAX_HP)
            }),
            Action::Broken if self.sprite.frames.len() < 2 => {
                self.say("Add a frame first: the last one shows once the prop breaks")
            }
            Action::Broken => self.edit_prop(|f| f.broken = !f.broken),
            Action::Ask(Ask::Blocks) => {
                let now = self.open_prop_fields().and_then(|f| f.blocks);
                let now = now.map_or(String::new(), last_harvest_game::prop_blocks_text);
                self.ask = Some((Ask::Blocks, now));
            }
            Action::Ask(_) if self.browse.is_some() => {
                self.say("Restore this version or go back first")
            }
            Action::Ask(k) => {
                (self.farm_replace, self.status) = (None, None);
                self.ask = Some((k, String::new()));
            }
            Action::Save if self.browse.is_some() => {
                self.say("Restore this version or go back first")
            }
            Action::Save => {
                self.deselect();
                let new = !self.names.iter().any(|(n, _)| *n == self.sprite.name);
                // A carving lives in the sprite's folder, so it saves the pixels too.
                let carving = matches!(self.stand, CARVE | TURNED) && self.stand_touched;
                let pixels = if self.dirty || new || carving {
                    self.store.save(&self.sprite)
                } else {
                    Ok(())
                };
                let stand = if self.stand_touched {
                    self.store.save_stand(&self.sprite.name, &self.stand_text())
                } else {
                    Ok(())
                };
                match pixels.and(stand) {
                    Ok(()) => {
                        self.dirty = false;
                        self.saved = Some(self.sprite.clone());
                        if std::mem::take(&mut self.stand_touched) {
                            self.saved_stand = Some(self.stand_text());
                        }
                        self.names = self.all_names();
                        self.load_card_parts();
                        self.changed = true;
                        self.reveal();
                        let next = if self.is_card() && !self.modding {
                            "Restart the game to load it."
                        } else if self.is_sky() && !matches!(self.sprite.frames.len(), 4 | 8) {
                            "A sky needs 4 frames, or 8 with lightning, before a map can use it."
                        } else if self.modding {
                            "Export all to play it."
                        } else {
                            "Rebuild the game to see it in play."
                        };
                        let cut: usize = self.carving_faults().iter().map(|f| f.cut).sum();
                        let cut = if cut > 0 {
                            format!(" {cut} blocks marked orange are cut away by the other views.")
                        } else {
                            String::new()
                        };
                        self.say(format!("Saved {}.{cut} {next}", self.sprite.name));
                        self.warning = self.carving_warning();
                    }
                    Err(e) => self.say(format!("Save failed: {e}")),
                }
            }
            Action::Revert => {
                let name = self.sprite.name.clone();
                if self.names.iter().any(|(n, _)| *n == name) {
                    self.open(&name);
                } else {
                    self.remember();
                    let (w, h) = (self.current().w, self.current().h);
                    self.sprite.frames = vec![Frame::blank(w, h)];
                    self.frame = 0;
                }
                self.say("Reverted to the last save");
            }
            Action::Tool(t) => {
                if t != Tool::Select {
                    self.deselect();
                }
                if t == Tool::Picker && self.tool != Tool::Picker {
                    self.before_pick = self.tool;
                }
                self.tool = t;
                match t {
                    Tool::Line => {
                        self.say("Drag to draw a line; hold Shift as you start to keep it straight")
                    }
                    Tool::Rect | Tool::Ellipse => {
                        self.say("Drag from corner to corner; hold Shift as you start to fill it")
                    }
                    Tool::Grenade => self.say(
                        "Click where this frame wears a ready grenade; Shift-click for every frame",
                    ),
                    _ => {}
                }
            }
            Action::Mirror => self.mirror = !self.mirror,
            Action::Onion => self.onion = !self.onion,
            Action::Compare => {
                self.compare = !self.compare;
                self.load_family();
            }
            Action::AddFrame | Action::DeleteFrame | Action::MoveFrame(_)
                if self.view.is_none() && self.frames_refused(a) => {}
            Action::Stand(_) if self.is_card() => self.say("A card stands as a figure"),
            Action::Strike(kill) => self.strike = Some(kill),
            Action::KillBy => {
                let all = last_harvest_game::Cause::ALL;
                self.cause = all[(self.cause as usize + 1) % all.len()];
                self.strike = Some(true);
            }
            Action::Generate => self.generate_part(),
            Action::ClearPart => self.clear_part(),
            Action::DrawOwn => self.set_draw_own(true),
            Action::KeepGames => self.set_draw_own(false),
            Action::ClearColor => self.clear_color(),
            Action::ClearIn3d if self.is_card() => {
                self.say("A card stands as a figure, which keeps every color")
            }
            Action::ClearIn3d => self.clear_in_3d(),
            Action::Delete => self.delete_card(),
            Action::Coats => {
                self.coats_page = !self.coats_page;
                self.changed = true;
            }
            Action::PaintColor => self.toggle_paint(),
            Action::Coat(k) => {
                self.coat = k;
                self.changed = true;
            }
            Action::Shade(k, j) => self.set_shade(k, j),
            Action::DropCoat(k) => self.drop_coat(k),
            Action::Detail(by) => self.step_detail(by),
            Action::Alpha(by) => self.step_alpha(by, shift),
            Action::DepthColor => self.step_depth_color(),
            Action::Outline => self.step_outline(),
            Action::HideGrenade => {
                self.remember();
                self.sprite.worn = if self.sprite.worn == [Worn::Hidden] {
                    Vec::new()
                } else {
                    vec![Worn::Hidden]
                };
                self.dirty = true;
                self.say(if self.sprite.worn.is_empty() {
                    "The game places the grenade again; Grenade W to place it yourself"
                } else {
                    "No grenade shows on this facing"
                });
            }
            Action::AddCoat => self.add_coat(),
            Action::Stats => {
                self.stats = !self.stats;
                self.naming = None;
                self.load_other_cards();
            }
            Action::StatStep(i, d) => {
                let Some(f) = self
                    .sprite
                    .card
                    .as_deref()
                    .and_then(|t| last_harvest_game::card_fields(t).ok())
                else {
                    return;
                };
                let (key, value) = f.numbers[i];
                let (_, step) = STAT_ROWS[i];
                let bigger = if shift { 10.0 } else { 1.0 };
                let lo = if matches!(key, "mass" | "charge") {
                    0.1
                } else {
                    0.0
                };
                let mut v = ((value + step * bigger * d as f32) / step).round() * step;
                v = v.max(lo);
                let least = match key {
                    "shot_speed" => last_harvest_game::SHOT_SPEED[0],
                    "shot_every" => last_harvest_game::SHOT_EVERY[0],
                    _ => 0.0,
                };
                if v < least {
                    v = if d < 0 { 0.0 } else { least };
                }
                if key == "chance" {
                    v = v.min(1.0);
                }
                let text = format!("{}", (v * 1000.0).round() / 1000.0);
                self.set_card(key, Some(&text));
            }
            Action::Flag(i) => {
                let Some(f) = self
                    .sprite
                    .card
                    .as_deref()
                    .and_then(|t| last_harvest_game::card_fields(t).ok())
                else {
                    return;
                };
                let (key, on) = f.flags[i];
                self.set_card(key, if on { None } else { Some("") });
            }
            Action::Shot(d) => {
                let Some(f) = self
                    .sprite
                    .card
                    .as_deref()
                    .and_then(|t| last_harvest_game::card_fields(t).ok())
                else {
                    return;
                };
                let mut shots = weapons::effect_sections(&*self.store);
                if !shots.contains(&f.shot) {
                    shots.push(f.shot.clone());
                }
                let at = shots.iter().position(|s| *s == f.shot).unwrap_or(0) as i32;
                let next = &shots[(at + d).rem_euclid(shots.len() as i32) as usize];
                let own = (next != last_harvest_game::SPIT).then_some(next.as_str());
                self.set_card("shot", own);
            }
            Action::Sound(d) => {
                let Some(f) = self
                    .sprite
                    .card
                    .as_deref()
                    .and_then(|t| last_harvest_game::card_fields(t).ok())
                else {
                    return;
                };
                let mut sounds: Vec<String> = last_harvest_game::kill_sounds()
                    .map(str::to_string)
                    .collect();
                sounds.dedup();
                if !sounds.contains(&f.sound) {
                    sounds.push(f.sound.clone());
                }
                let at = sounds.iter().position(|s| *s == f.sound).unwrap_or(0) as i32;
                let next = sounds[(at + d).rem_euclid(sounds.len() as i32) as usize].clone();
                self.set_card("sound", Some(&next));
            }
            Action::DropSound => self.drop_sound(),
            Action::Blood(d) => {
                let Some(f) = self
                    .sprite
                    .card
                    .as_deref()
                    .and_then(|t| last_harvest_game::card_fields(t).ok())
                else {
                    return;
                };
                let mut colors: Vec<Option<[u8; 3]>> = vec![None];
                colors.extend(
                    sprite::palette()
                        .into_iter()
                        .map(|[r, g, b, _]| Some([r, g, b])),
                );
                if !colors.contains(&f.blood) {
                    colors.insert(1, f.blood);
                }
                let at = colors.iter().position(|c| *c == f.blood).unwrap_or(0) as i32;
                let next = colors[(at + d).rem_euclid(colors.len() as i32) as usize];
                self.set_card(
                    "blood",
                    next.map(|[r, g, b]| format!("{r:02X}{g:02X}{b:02X}"))
                        .as_deref(),
                );
            }
            Action::StartWeapon(d, w) => {
                let difficulty = last_harvest_game::Tier::ALL[d];
                let mut have = self.player_starts()[d]
                    .clone()
                    .unwrap_or_else(|| last_harvest_game::default_start(difficulty));
                let Some((id, _)) = self.weapon_labels().into_iter().nth(w) else {
                    return;
                };
                match have.iter().position(|h| *h == id) {
                    Some(at) => _ = have.remove(at),
                    None if have.len() >= last_harvest_game::weapon_slots() => {
                        return self.say(format!(
                            "A run carries at most {} weapons",
                            last_harvest_game::weapon_slots()
                        ));
                    }
                    None => have.push(id),
                }
                self.set_start(difficulty, Some(&have));
            }
            Action::StartDefault(d) => self.set_start(last_harvest_game::Tier::ALL[d], None),
            Action::PlayerFarm(d) => {
                let Some(text) = self.sprite.card.clone() else {
                    return;
                };
                let now = last_harvest_game::player_fields(&text)
                    .ok()
                    .and_then(|f| f.farm);
                let next = step_farm(&self.store.farm_ids(), now.as_deref(), d);
                self.sprite.card = Some(last_harvest_game::set_player_farm(&text, next.as_deref()));
                self.dirty = true;
            }
            Action::PlayerUnlock(d) => self.step_unlock(d, 0),
            Action::PlayerUnlockBy(d) => self.step_unlock(0, d * step),
            Action::MapFarm(_) => {}
            Action::EditName => self.edit_line(Line::Name),
            Action::EditAbout => self.edit_line(Line::About),
            Action::CardLanguage => {
                if let Some((was, text)) = self.naming.take() {
                    self.commit_line(was, text);
                }
                let all = last_harvest_game::languages().len();
                self.card_language = (self.card_language + 1) % all;
            }
            Action::AddFrame | Action::MoveFrame(_) if self.view.is_some() => {
                self.say("Pick a frame first: frames are added and moved from a frame, not a view")
            }
            Action::AddFrame => {
                self.remember();
                let copy = self.current().clone();
                self.sprite.frames.insert(self.frame + 1, copy);
                if self.frame < self.sprite.backs.len() {
                    let back = self.sprite.backs[self.frame].clone();
                    self.sprite.backs.insert(self.frame + 1, back);
                }
                self.frame += 1;
                self.repace();
            }
            Action::DeleteFrame if self.view == Some(TOP) => {
                self.remember();
                self.sprite.top = None;
                self.view = None;
                if self.is_card() {
                    self.say("Top strip removed: this part's depth takes the color of its edge");
                } else {
                    if self.style().depth().painted() {
                        self.set_style("depth", Depth::Edge.name());
                    }
                    self.say("Top strip removed: its depth takes the color of its edge again");
                }
            }
            Action::DeleteFrame if self.view.is_some_and(|v| CARVE_EXTRAS.contains(&v)) => {
                let v = self.view.take().unwrap();
                self.remember();
                *optional_mut(&mut self.sprite, v) = None;
                self.say(match v {
                    FOOTPRINT => {
                        "Footprint removed: the sprite's own outline shapes the solid again"
                    }
                    ROOF => "Top removed: the sprite colors the top again",
                    NORTH => "North view removed: the south view colors the north side again",
                    _ => "West view removed: the east view colors the west side again",
                });
            }
            Action::DeleteFrame if self.view == Some(BEHIND) => {
                self.remember();
                self.sprite.set_back(self.frame, None);
                self.view = None;
                self.say("Back removed: this frame shows its front mirrored from behind again");
            }
            Action::DeleteFrame if self.view.is_some() => {
                self.say("Pick a frame first: a view isn't one of the frames")
            }
            Action::DeleteFrame if self.sprite.frames.len() > 1 => {
                self.remember();
                self.sprite.frames.remove(self.frame);
                if self.frame < self.sprite.backs.len() {
                    self.sprite.backs.remove(self.frame);
                }
                self.repace();
                self.frame = self.frame.min(self.sprite.frames.len() - 1);
            }
            Action::DeleteFrame => self.say("A sprite keeps at least one frame"),
            Action::MoveFrame(d) => {
                let to = self.frame as i32 + d;
                if to >= 0 && (to as usize) < self.sprite.frames.len() {
                    self.remember();
                    self.sprite.frames.swap(self.frame, to as usize);
                    let backs = &mut self.sprite.backs;
                    if !backs.is_empty() {
                        backs.resize(self.sprite.frames.len(), None);
                        backs.swap(self.frame, to as usize);
                    }
                    self.frame = to as usize;
                }
            }
            Action::Frame(i) => {
                self.deselect();
                self.last_dot = None;
                self.frame = i;
                self.view = None;
                self.playing = false;
                self.changed = true;
            }
            Action::History if self.browse.is_some() => self.leave_history(),
            Action::History => self.open_history(),
            Action::Restore => self.restore_version(),
            Action::Back => self.leave_history(),
            Action::AddTop => {
                if !self.style_shown().depth().painted() {
                    self.set_style("depth", Depth::Tops.name());
                }
                self.open_strip();
                self.say("Paint its depth for 3D: each column from front, the first row, to back");
            }
            Action::AddView(BEHIND) => {
                self.deselect();
                self.last_dot = None;
                self.playing = false;
                self.remember();
                let front = self.sprite.frames[self.frame].mirrored();
                self.sprite.set_back(self.frame, Some(front));
                self.view = Some(BEHIND);
                self.say("Paint this frame's back; what's clear shows its front, mirrored");
            }
            Action::AddView(v) => {
                let Some([south, east]) = self.sprite.views.clone() else {
                    return;
                };
                self.deselect();
                self.remember();
                let frame = self.sprite.frames[self.frame].clone();
                let (start, hint) = match v {
                    FOOTPRINT => (frame, "Erase what isn't solid from above"),
                    ROOF => (
                        frame,
                        "Paint the top's colors; what's clear keeps the sprite's",
                    ),
                    NORTH => (
                        south.mirrored(),
                        "Paint the north side, east on the left; what's clear keeps the south view's",
                    ),
                    _ => (
                        east.mirrored(),
                        "Paint the west side, north on the left; what's clear keeps the east view's",
                    ),
                };
                *optional_mut(&mut self.sprite, v) = Some(start);
                self.view = Some(v);
                self.say(hint);
            }
            Action::View(v) => {
                self.deselect();
                self.last_dot = None;
                self.view = Some(v);
                self.playing = false;
            }
            Action::Play => {
                self.deselect();
                self.playing = !self.playing;
                self.changed = true;
            }
            Action::Width(_) if self.view.is_some() => {
                self.say("A view is as wide as the sprite: resize the frames instead")
            }
            Action::Height(_) if self.view == Some(TOP) => {
                self.say(if self.stand == 0 && !self.is_card() {
                    "The Top strip is as tall as the prop is deep: change Depth instead"
                } else {
                    "The Top strip is as tall as a figure is deep, 3 game pixels"
                })
            }
            Action::Height(_) if self.view == Some(BEHIND) => {
                self.say("A back is its frame's size: resize the frames instead")
            }
            Action::Height(_) if self.view == Some(FOOTPRINT) => {
                self.say("The footprint is the sprite's size: resize the frames instead")
            }
            Action::Height(_) if self.view == Some(ROOF) => {
                self.say("The top is the sprite's size: resize the frames instead")
            }
            Action::Height(d) if self.view.is_some() => {
                self.resize_views(self.view_height() as i32 + d * step)
            }
            Action::Width(d) | Action::Height(d) => {
                let top = &self.sprite.frames[self.frame];
                let (w, h) = (top.w as i32, top.h as i32);
                let (w, h) = if matches!(a, Action::Width(_)) {
                    (w + d * step, h)
                } else {
                    (w, h + d * step)
                };
                let max = self.most_side() as i32;
                if (w > max || h > max) && self.is_card() {
                    self.say(format!("A card's frames are at most {max}x{max} pixels"));
                }
                let (w, h) = (w.clamp(1, max) as usize, h.clamp(1, max) as usize);
                self.remember();
                for f in &mut self.sprite.frames {
                    *f = f.resized(w, h);
                }
                // The south view spans the sprite's width and the east view its height.
                if let Some([south, east]) = &mut self.sprite.views {
                    *south = south.resized(w, south.h);
                    *east = east.resized(h, east.h);
                    self.trimmed = Default::default();
                }
                for f in [&mut self.sprite.footprint, &mut self.sprite.roof]
                    .into_iter()
                    .flatten()
                {
                    *f = f.resized(w, h);
                }
                for f in self.sprite.backs.iter_mut().flatten() {
                    *f = f.resized(w, h);
                }
                if let Some(f) = &mut self.sprite.north {
                    *f = f.resized(w, f.h);
                }
                if let Some(f) = &mut self.sprite.west {
                    *f = f.resized(h, f.h);
                }
                if let Some(t) = &mut self.sprite.top {
                    *t = t.resized(w, t.h);
                }
            }
            Action::Stand(CARVE | TURNED) if self.changes_game() => {
                self.say("A pack can stand the game's art as a prop, slab, figure or ground")
            }
            Action::Stand(s) => {
                self.game_stand = None;
                self.stand = s;
                self.stand_touched = true;
                self.changed = true;
                if matches!(s, CARVE | TURNED) && self.sprite.views.is_none() {
                    self.remember();
                    self.sprite.views = Some(sprite::block_views(
                        &self.sprite.frames[self.frame],
                        self.in_texels(self.height),
                    ));
                }
                match s {
                    CARVE => self.say("Carve: erase the south and east views to shape the solid"),
                    TURNED => {
                        self.depth = self.outline_width();
                        self.view = Some(1);
                        self.say("Turned: draw it seen from the east, south on the left; it stands where the frame's outline is");
                    }
                    _ => self.view = None,
                }
                self.fit_strip();
            }
            Action::Depth(d) if self.stand == CARVE => self.resize_views(
                self.view_height() as i32 + d * step * i32::from(self.sprite.detail.block()),
            ),
            Action::Depth(_) if self.stand == 0 && self.fold > 0.0 => {
                self.say("A folded prop is as deep as its roof: move the fold instead")
            }
            Action::Depth(d) => {
                let size = if matches!(self.stand, 0 | TURNED) {
                    &mut self.depth
                } else {
                    &mut self.height
                };
                *size = (*size + d as f32 * nudge)
                    .clamp(1.0, if self.stand == TURNED { 64.0 } else { 96.0 });
                self.fit_strip();
                self.stand_touched = true;
                self.changed = true;
            }
            Action::Float(d) => {
                self.lift = (self.lift + d as f32 * nudge).clamp(0.0, 96.0);
                self.stand_touched = true;
                self.changed = true;
            }
            Action::Fold(d) => {
                let detail = self.sprite.detail;
                let own = self.sprite.frames[self.frame].h / usize::from(detail.block());
                let rows = (own as f32 - 1.0) / f32::from(detail.grid);
                self.fold = (self.fold + d as f32 * nudge).clamp(0.0, rows.max(0.0));
                if !self.stands_whole() && self.view == Some(TOP) {
                    self.view = None;
                }
                self.stand_touched = true;
                self.changed = true;
                self.say(if self.fold > 0.0 {
                    "Fold: the rows above the line lie flat as the roof, as deep as they are tall"
                } else {
                    "No fold: it stands upright, extruded back by its depth"
                });
            }
            Action::Fps(d) => {
                self.fps = (self.fps + d as f32).clamp(1.0, pace::MAX_FPS);
                self.changed = true;
                if let Some(mut f) = self
                    .sprite
                    .card
                    .as_deref()
                    .filter(|_| crate::store::props::id(&self.sprite.name).is_some())
                    .and_then(|t| last_harvest_game::prop_fields(t).ok())
                {
                    f.fps = self.fps;
                    self.sprite.card = Some(last_harvest_game::prop_text(&f));
                    self.dirty = true;
                }
            }
            Action::Color(c) => {
                self.pick_color(c);
                if self.tool == Tool::Eraser {
                    self.tool = Tool::Pencil;
                }
            }
        }
    }

    fn stash(&self) -> Stash {
        Stash {
            sprite: self.sprite.clone(),
            stand: self.stand,
            depth: self.depth,
            height: self.height,
            lift: self.lift,
            fold: self.fold,
            frame: self.frame,
            view: self.view,
            dirty: self.dirty,
            stand_touched: self.stand_touched,
        }
    }

    fn unstash(&mut self, s: Stash) {
        (
            self.sprite,
            self.stand,
            self.depth,
            self.height,
            self.lift,
            self.fold,
            self.frame,
            self.view,
        ) = (
            s.sprite, s.stand, s.depth, s.height, s.lift, s.fold, s.frame, s.view,
        );
        (self.dirty, self.stand_touched) = (s.dirty, s.stand_touched);
        self.changed = true;
    }

    /// Starts browsing the sprite's committed versions, showing the newest.
    fn open_history(&mut self) {
        let Some((commits, changed)) = self.store.history(&self.sprite.name) else {
            self.say(if self.modding {
                "The card editor keeps no history; the sprite editor reads it from git"
            } else {
                "Its folder isn't in a git repository"
            });
            return;
        };
        if commits.is_empty() {
            self.say(format!("{} has no commits yet", self.sprite.name));
            return;
        }
        self.deselect();
        self.playing = false;
        self.browse = Some(Browse {
            commits,
            at: 0,
            changed,
            before: self.stash(),
        });
        self.show_version(0);
    }

    /// Puts the sprite as it was at the `i`th commit on show, read-only.
    fn show_version(&mut self, i: usize) {
        let Some(b) = &mut self.browse else { return };
        b.at = i.min(b.commits.len() - 1);
        let (id, name) = (b.commits[b.at].id.clone(), self.sprite.name.clone());
        let loaded = Sprite::load_from(&name, |file| self.store.version(&id, &name, file));
        let stand = self
            .store
            .version(&id, &name, "stand.txt")
            .map(|t| String::from_utf8_lossy(&t).trim().to_string());
        let said = self.store.version(&id, &name, sprite::DETAIL_FILE);
        if let Some(mut s) = loaded {
            s.detail = version_detail(said.as_deref(), s.frames[0].w, world_width(&self.sprite));
            self.sprite = s;
            self.frame = 0;
            self.view = None;
            let stand = stand.or_else(|| self.store.stand(&name));
            self.apply_stand(stand);
            self.changed = true;
        }
    }

    /// Keeps the version on show as the sprite, unsaved; undo goes back to what was open before.
    fn restore_version(&mut self) {
        let Some(b) = self.browse.take() else { return };
        let before = b.before.sprite;
        self.undo.push(snapshot_of(&before));
        self.redo.clear();
        self.dirty = true;
        self.stand_touched = true;
        let c = &b.commits[b.at];
        self.say(format!(
            "Restored {} from {}: Save to keep it",
            c.id, c.date
        ));
    }

    fn leave_history(&mut self) {
        if let Some(b) = self.browse.take() {
            self.unstash(b.before);
        }
    }

    /// Sets how tall the carving is, keeping the views' bottoms on the ground.
    /// Rows lowering the height cut off are kept, and come back as it rises; past them, the top row repeats.
    fn resize_views(&mut self, height: i32) {
        let h = height.clamp(1, self.most_side() as i32) as usize;
        let Some(views) = &self.sprite.views else {
            return;
        };
        if views[0].h == h {
            return;
        }
        self.remember();
        let Some([south, east]) = &mut self.sprite.views else {
            return;
        };
        let sides = [
            Some(south),
            Some(east),
            self.sprite.north.as_mut(),
            self.sprite.west.as_mut(),
        ];
        for (v, kept) in sides.into_iter().zip(&mut self.trimmed) {
            let Some(v) = v else { continue };
            let rows: Vec<Vec<Rgba>> = v.px.chunks(v.w).map(<[Rgba]>::to_vec).collect();
            let rows = if h < rows.len() {
                // The cut rows sit just below any cut before, which were higher up.
                kept.extend(rows[..rows.len() - h].iter().cloned());
                rows[rows.len() - h..].to_vec()
            } else {
                let mut grown = Vec::with_capacity(h);
                let back = (h - rows.len()).min(kept.len());
                let top = rows.first().cloned().unwrap_or_default();
                grown.extend(std::iter::repeat_n(top, h - rows.len() - back));
                grown.extend(kept.drain(kept.len() - back..));
                grown.extend(rows);
                grown
            };
            *v = Frame {
                w: v.w,
                h,
                px: rows.concat(),
            };
        }
        self.height = h as f32;
        self.stand_touched = true;
    }

    /// Opens another sprite, first asking what to do with unsaved changes to this one.
    fn switch_to(&mut self, name: String) {
        if name == self.sprite.name {
            return;
        }
        if self.unsaved() {
            self.pending = Some(name);
        } else {
            self.open(&name);
            self.reveal();
        }
    }

    /// Whether New waits to make `name` while the page asks what to do with its unsaved changes.
    fn holds_new(&mut self, kind: Ask, name: &str) -> bool {
        let holds = kind == Ask::New && self.unsaved();
        if holds {
            self.ask = None;
            self.pending = Some(name.to_string());
            self.held_new = true;
        }
        holds
    }

    /// What comes once the unsaved changes are answered for.
    fn pending_then(&self, name: &str) -> String {
        match &self.held_import {
            Some(held) => format!("importing {}", held.source),
            None if self.held_new => format!("making {name}"),
            None => format!("opening {name}"),
        }
    }

    fn choice_label(&self, choice: Choice, label: &'static str) -> &'static str {
        if choice == Choice::Save && self.held_import.is_some() {
            "Save and import  S"
        } else {
            label
        }
    }

    /// What the naming box asks.
    fn ask_title(&self, kind: Ask) -> String {
        match (kind, self.modding, &self.data) {
            (Ask::Copy, _, Some(d)) => format!("Name the copy of [{}]", d.section),
            (Ask::New, true, _) => match self.ask.as_ref().map_or("", |(_, n)| n) {
                "" => "Name the new card, prop or map",
                n if n.starts_with(sprite::MAP_PREFIX) => "Name the new map",
                n if last_harvest_game::map_sky::is_sky(n) => "Name the new sky",
                n if n.starts_with(last_harvest_game::PROP_PREFIX) => "Name the new prop",
                n if n.starts_with("PLAYER_") => "Name the new player card",
                _ => "Name the new enemy card",
            }
            .into(),
            (Ask::New, false, _) => "Name the new sprite".into(),
            (Ask::Copy, _, None) => "Name the copy".into(),
            (Ask::Farm, _, _) => "Name the new farm".into(),
            (Ask::FarmGround, _, d) => format!(
                "Which farm paints [{}] its own way?",
                d.as_ref().map_or("", |d| d.section.as_str())
            ),
            (Ask::Palette, _, _) => "Draw from a Lospec palette".into(),
            (Ask::Blocks, _, _) => "What does it block?".into(),
        }
    }

    /// The question over the editor, if one is up, and its answers by their buttons' labels, each with its key after two
    /// spaces.
    fn question(&self) -> Option<(String, Vec<(String, Answer)>)> {
        if self.clearing {
            let answers = CLEAR_CHOICES.map(|(l, c)| (l.to_string(), Answer::Clear(c)));
            return Some(("Start a new pack?".into(), answers.into()));
        }
        if let Some(name) = &self.pending {
            let answers =
                CHOICES.map(|(l, c)| (self.choice_label(c, l).to_string(), Answer::Decide(c)));
            let what = format!(
                "{} has unsaved changes. Save them before {}?",
                self.sprite.name,
                self.pending_then(name)
            );
            return Some((what, answers.into()));
        }
        if let Some(w) = &self.warning {
            let answers = vec![
                ("Show me  Enter".to_string(), Answer::Warned(true)),
                ("Leave it  Esc".to_string(), Answer::Warned(false)),
            ];
            let what = format!(
                "Saved, but it won't look right in 3D: {}.",
                w.lines.join(" ")
            );
            return Some((what, answers));
        }
        let (kind, _) = self.ask.as_ref()?;
        let answers = vec![
            (format!("{}  Enter", ask_done(*kind)), Answer::Ask(true)),
            ("Cancel  Esc".to_string(), Answer::Ask(false)),
        ];
        Some((format!("{}.", self.ask_title(*kind)), answers))
    }

    fn answer(&mut self, a: Answer) {
        match a {
            Answer::Clear(c) => self.decide_clear(c),
            Answer::Decide(c) => self.decide(c),
            Answer::Warned(true) => self.show_warned(),
            Answer::Warned(false) => self.warning = None,
            Answer::Ask(true) => self.confirm_ask(),
            Answer::Ask(false) => self.ask = None,
        }
    }

    fn decide(&mut self, choice: Choice) {
        let Some(name) = self.pending.take() else {
            return;
        };
        let held = self.held_import.take();
        let new = std::mem::take(&mut self.held_new);
        match choice {
            Choice::Save => {
                self.act(Action::Save, false);
                if self.unsaved() {
                    if held.is_some() {
                        (self.pending, self.held_import) = (Some(name), held);
                    }
                    return;
                }
            }
            Choice::Discard => {
                self.dirty = false;
                self.stand_touched = false;
                if (held.is_some() || new) && self.unsaved() {
                    let open = self.sprite.name.clone();
                    self.open(&open);
                }
                self.names = self.all_names();
            }
            Choice::Stay => return,
        }
        match held {
            Some(HeldImport { source, what, then }) => {
                match what {
                    Some(what) => _ = self.import_all(&source, what),
                    None => self.keep_pictures(),
                }
                if !then.is_empty() {
                    crate::modpack::import_files(self, then);
                }
            }
            None if new => {
                self.ask = Some((Ask::New, name));
                self.confirm_ask();
            }
            None => {
                self.open(&name);
                self.reveal();
            }
        }
    }

    /// The sprites the list shows: all of them, or those matching the search.
    fn listed(&self) -> Vec<&(String, bool)> {
        let want = self.filter.to_ascii_uppercase();
        let words = want.to_ascii_lowercase().replace('_', " ");
        let tagged = |n: &str| {
            n.strip_prefix(sprite::TAKE_PREFIX).is_some_and(|id| {
                let id = id.to_ascii_lowercase();
                let mut words_of = self.take_words.borrow_mut();
                words_of
                    .entry(id.clone())
                    .or_insert_with(|| {
                        last_harvest_sound::TakeMeta::parse(
                            &self.store.take_meta(&id).unwrap_or_default(),
                        )
                    })
                    .matches(&id, &words)
            })
        };
        let grounds = self.ground_names.borrow();
        let ground = |n: &str| {
            let name = grounds.get(n);
            name.is_some_and(|g| g.to_ascii_uppercase().replace(' ', "_").contains(&want))
        };
        self.names
            .iter()
            .filter(|(n, _)| n.contains(&want) || (!want.is_empty() && (tagged(n) || ground(n))))
            .collect()
    }

    /// The list's rows: a heading over each group, nested by `/` in its title, then its sprites if every heading
    /// over them is unfolded. A search unfolds every group with a match.
    fn rows(&self) -> Vec<Row<'_>> {
        let searching = !self.filter.is_empty();
        let mut rows = Vec::new();
        let listed = self.listed();
        for (i, entry) in listed.iter().enumerate() {
            let title = self.section(&entry.0);
            let before = i.checked_sub(1).map(|b| self.section(&listed[b].0));
            let mut shown = true;
            for (depth, path) in sprite::section_path(title).enumerate() {
                let open = searching || self.unfolded.contains(&path);
                if !before.is_some_and(|b| sprite::within(b, path)) {
                    let group = listed[i..]
                        .iter()
                        .take_while(|e| sprite::within(self.section(&e.0), path));
                    let (count, saved) = group.fold((0, 0), |(n, s), e| (n + 1, s + e.1 as usize));
                    rows.push(Row::Heading {
                        title: path,
                        depth,
                        count,
                        saved,
                        open,
                    });
                }
                if !open {
                    shown = false;
                    break;
                }
            }
            if shown {
                rows.push(Row::Sprite(entry));
            }
        }
        rows
    }

    /// Where the list's rows start: below the search box when there is one.
    fn list_top(&self) -> f32 {
        if self.typing || !self.filter.is_empty() {
            LIST.y + LIST_ROW + 6.0
        } else {
            LIST.y
        }
    }

    /// Steps `by` places through the sprites the list shows.
    fn step_sprite(&mut self, by: i32) {
        let listed = self.listed();
        let n = listed.len() as i32;
        let at = listed
            .iter()
            .position(|(m, _)| *m == self.sprite.name)
            .map_or(if by > 0 { -1 } else { 0 }, |i| i as i32);
        let next = (at + by).rem_euclid(n.max(1)) as usize;
        if let Some((name, _)) = listed.get(next).map(|e| (*e).clone()) {
            self.switch_to(name);
        }
    }

    /// The tool that acts now: the picker while a key holds it, else the one chosen.
    fn tool_now(&self) -> Tool {
        if self.peek { Tool::Picker } else { self.tool }
    }

    /// Holds the color picker in place of the tool, until `on` goes false.
    pub fn peek(&mut self, on: bool) {
        self.peek = on;
    }

    /// Creates the sprite or loads the palette the naming box names, as Enter there does.
    fn confirm_ask(&mut self) {
        if let Some((Ask::Palette, name)) = &self.ask {
            let name = name.clone();
            self.ask = None;
            return self.load_lospec(&name);
        }
        if let Some((Ask::Blocks, value)) = &self.ask {
            let blocks = last_harvest_game::parse_prop_blocks(value.trim());
            if blocks.is_none() && !value.trim().is_empty() {
                return self.say(last_harvest_game::PROP_BLOCKS_HELP);
            }
            self.ask = None;
            return self.edit_prop(|f| f.blocks = blocks);
        }
        if let (Some((Ask::Copy, id)), Some(_)) = (&self.ask, &self.data) {
            let id = id.clone();
            return self.copy_section(&id);
        }
        match &self.ask {
            Some((Ask::Farm, id)) => return self.new_farm(&id.clone()),
            Some((Ask::FarmGround, id)) => return self.ground_to_farm(&id.clone()),
            _ => {}
        }
        let Some((kind, name)) = self.ask.clone() else {
            return;
        };
        let typed = || match name.strip_prefix("PLAYER_") {
            Some(id) => (sprite::CardKind::Player, id.to_ascii_lowercase()),
            None => (sprite::CardKind::Enemy, name.to_ascii_lowercase()),
        };
        let prop = crate::store::props::id(&name).is_some();
        let wanted = sprite::card_wanted(&name)
            .or_else(|| (self.modding && !name.is_empty() && !prop).then(typed));
        if name.starts_with(sprite::MAP_PREFIX) && kind == Ask::New {
            self.make_map(&name);
        } else if let Some((card, id)) = wanted {
            self.make_card(kind, card, &id);
        } else if !sprite::valid_name(&name) {
            self.say("Names start with a letter and use A-Z, 0-9 and _");
        } else if self.names.iter().any(|(n, _)| *n == name) {
            self.say(format!("{name} already exists"));
        } else if !self.holds_new(kind, &name) {
            self.ask = None;
            (self.map, self.data, self.data_link) = (None, None, None);
            self.leave_sound();
            let sky = last_harvest_game::map_sky::is_sky(&name);
            let pictures = if kind == Ask::Copy {
                self.snapshot()
            } else {
                (
                    if sky {
                        Self::blank_sky()
                    } else {
                        vec![Frame::blank(32, 32)]
                    },
                    None,
                    Default::default(),
                    Vec::new(),
                    Vec::new(),
                    if sky {
                        last_harvest_game::map_sky::DETAIL
                    } else {
                        Detail::PLAIN
                    },
                )
            };
            let card = crate::store::props::id(&name)
                .map(|id| last_harvest_game::prop_text(&crate::store::props::blank(&id)));
            let clear_in_3d = if kind == Ask::Copy {
                self.sprite.clear_in_3d.clone()
            } else {
                Vec::new()
            };
            let paint = if kind == Ask::Copy {
                self.sprite.paint.clone()
            } else {
                Default::default()
            };
            self.sprite = Sprite {
                detail: Detail::PLAIN,
                alpha: Vec::new(),
                style: Default::default(),
                worn: Vec::new(),
                name: name.clone(),
                frames: Vec::new(),
                views: None,
                footprint: None,
                roof: None,
                north: None,
                west: None,
                top: None,
                backs: Vec::new(),
                card,
                clear_in_3d,
                paint,
            };
            restore(&mut self.sprite, pictures);
            self.fit();
            (self.view, self.stats, self.coats_page) = (None, false, false);
            (self.selection, self.last_dot, self.naming, self.coat) = (None, None, None, None);
            self.frame = 0;
            if kind == Ask::New {
                self.trimmed = Default::default();
                self.load_stand();
            }
            self.load_game_art();
            self.load_family();
            self.load_front_style();
            self.load_crop();
            self.load_edges();
            self.undo.clear();
            self.redo.clear();
            (self.saved, self.dirty) = (None, true);
            self.changed = true;
            if !self.names.iter().any(|(n, _)| *n == name) {
                let mut names = std::mem::take(&mut self.names);
                names.push((name.clone(), false));
                self.group(&mut names);
                self.names = names;
            }
            self.reveal();
            self.pace();
            self.say(if sky && kind == Ask::New {
                format!("{name} is new: frames 1 to 4 are east, south, west and north")
            } else {
                format!("{name} is new: Save keeps it")
            });
        }
    }

    /// Stops typing the search and lists every sprite again, as Esc there does.
    fn cancel_search(&mut self) {
        self.typing = false;
        self.filter.clear();
        self.reveal();
    }

    /// Closes the naming box after a tap off the editor's pane; whether one was open.
    pub fn tap_away(&mut self) -> bool {
        self.ask.take().is_some()
    }

    /// Whether keys are typing a name or a search, so letters shouldn't act as shortcuts.
    pub fn wants_text(&self) -> bool {
        self.typing || self.ask.is_some() || self.naming.is_some()
    }

    /// Starts typing the card's `line`, or keeps what's typed when it's already being typed, as Enter does.
    fn edit_line(&mut self, line: Line) {
        self.cursor = CURSOR_END;
        match self.naming.take() {
            Some((was, text)) => {
                self.commit_line(was, text);
                if was != line {
                    self.naming = self.card_line(line).map(|t| (line, t));
                }
            }
            None => self.naming = self.card_line(line).map(|t| (line, t)),
        }
    }

    fn commit_line(&mut self, line: Line, text: String) {
        let text = text.trim();
        match line {
            Line::Picture => self.name_picture(text),
            Line::Value | Line::Added | Line::Hex => self.commit_data(line, text),
            Line::Tags
            | Line::Credit
            | Line::License
            | Line::Note
            | Line::SoundName
            | Line::TakeBase
            | Line::OpText => self.commit_sound_line(line, text),
            Line::Name if text.is_empty() && self.card_language == 0 => {
                self.say("A card needs a name")
            }
            _ => {
                let key = line_key(line, self.card_language);
                self.set_card(&key, Some(text).filter(|t| !t.is_empty()));
            }
        }
    }

    /// Unfolds the open sprite's group and scrolls the list so the sprite shows.
    fn reveal(&mut self) {
        if self.none_open() {
            return;
        }
        for title in sprite::section_path(self.section(&self.sprite.name)) {
            if !self.unfolded.contains(&title) {
                self.unfolded.push(title);
            }
        }
        let Some(i) = self
            .rows()
            .iter()
            .position(|r| matches!(r, Row::Sprite((m, _)) if *m == self.sprite.name))
        else {
            return;
        };
        let (y, room) = (i as f32 * LIST_ROW, LIST.h - (self.list_top() - LIST.y));
        if y < self.scroll {
            self.scroll = y;
        } else if y + LIST_ROW > self.scroll + room {
            self.scroll = y + LIST_ROW - room;
        }
    }

    /// Whether the open sprite is one of a player's walking facings, which wear a ready grenade.
    fn player_facing(&self) -> bool {
        let farmer =
            ["PLAYER_FRONT", "PLAYER_SIDE", "PLAYER_BACK"].contains(&self.sprite.name.as_str());
        farmer
            || (self.is_player_card()
                && sprite::card_part(&self.sprite.name).is_some_and(|(_, row)| row < 3))
    }

    /// Whether the open sprite plays in the walk's time: a player's walking part, or a player card's shooting one.
    fn player_steps(&self) -> bool {
        self.player_facing()
            || (self.is_player_card()
                && sprite::card_part(&self.sprite.name)
                    .is_some_and(|(_, row)| row >= sprite::CARD_ATTACK))
    }

    /// Whether the open sprite takes a detail: any sprite, its frames on show.
    fn takes_detail(&self) -> bool {
        !self.none_open()
            && self.view.is_none()
            && !self.settings_only()
            && !self.stats
            && !self.coats_page
            && self.map.is_none()
            && self.data.is_none()
    }

    /// Steps the detail down or up, redrawing the frames, views, top strip and grenade spots so the sprite keeps its
    /// size in the game: up copies each pixel into a block to paint over, down keeps each block's most common color.
    fn step_detail(&mut self, by: i32) {
        let from = self.sprite.detail;
        let at = |d: Detail| Detail::ALL.iter().position(|k| k.texels == d.texels);
        let steps = Detail::ALL
            .iter()
            .filter(|d| !self.is_card() || last_harvest_game::card_takes(**d))
            .count();
        // Up from one of the older grid's finer details is the same picture on the finer grid.
        let regrid = by > 0 && from.is_old() && from.block() > 1;
        let by = if regrid { 0 } else { by };
        let to =
            Detail::ALL[(at(from).unwrap_or(0) as i32 + by).clamp(0, steps as i32 - 1) as usize];
        if to == from {
            return;
        }
        self.remember();
        for f in &mut self.sprite.frames {
            *f = f.redetailed(from, to);
        }
        if let Some(top) = &mut self.sprite.top {
            // A single row colors all of the depth, at any detail.
            let rows = if top.h == 1 { 1 } else { usize::MAX };
            let finer = top.redetailed(from, to);
            *top = finer.with_rows(finer.h.min(rows));
        }
        let s = &mut self.sprite;
        for f in s.views.iter_mut().flatten().chain(
            [&mut s.footprint, &mut s.roof, &mut s.north, &mut s.west]
                .into_iter()
                .flatten()
                .chain(s.backs.iter_mut().flatten()),
        ) {
            *f = f.redetailed(from, to);
        }
        self.trimmed = Default::default();
        for w in &mut self.sprite.worn {
            *w = w.at_detail(from, to);
        }
        self.sprite.detail = to;
        self.fit_strip();
        self.selection = None;
        self.dirty = true;
        self.changed = true;
        self.fit();
        let (name, k) = (to.name(), to.texels / from.texels);
        self.say(if regrid {
            format!("Detail {name}x: as drawn, but a carving and what it blocks now follow each pixel")
        } else if k > 1 {
            format!("Detail {name}x: each pixel is {k}x{k} now, as big in the game, so paint finer over the copy")
        } else {
            format!("Detail {name}x: each block kept its most common color; Undo brings the detail back")
        });
    }

    /// Whether the open sprite takes an alpha: a game sprite or a prop, its frames on show.
    fn takes_alpha(&self) -> bool {
        self.takes_detail() && !self.is_card() && !self.changes_game()
    }

    /// How opaque the open sprite's frames draw: a prop's `alpha` line, else its `alpha.txt`.
    fn alpha_spec(&self) -> Vec<f32> {
        self.open_prop_fields()
            .map_or_else(|| self.sprite.alpha.clone(), |f| f.alpha)
    }

    /// Steps the open frame's alpha, or every frame's when `all`, a tenth down or up from `alpha::MIN` to 1.
    fn step_alpha(&mut self, by: i32, all: bool) {
        let was = self.alpha_spec();
        let step = |a: f32| ((a * 10.0).round() + by as f32).clamp(alpha::MIN * 10.0, 10.0) / 10.0;
        let spec: Vec<f32> = (0..self.sprite.frames.len())
            .map(|i| alpha::of_frame(&was, i))
            .enumerate()
            .map(|(i, a)| if all || i == self.frame { step(a) } else { a })
            .collect();
        if self.is_prop() {
            self.edit_prop(|f| f.alpha = spec.clone());
        } else {
            self.sprite.alpha = spec.clone();
            self.dirty = true;
            self.changed = true;
        }
        let now = alpha::of_frame(&spec, self.frame);
        self.say(if all {
            format!("Every frame draws at alpha {now}")
        } else {
            format!(
                "Frame {} draws at alpha {now}; Shift steps every frame",
                self.frame + 1
            )
        });
    }

    /// The live sprites' alphas, by place, for the previews: the open sprite's frames, or a map's props' frames.
    pub fn live_alpha(&self) -> Vec<f32> {
        let mut out = self.land.alpha();
        if self.picturing() || self.map.is_some() || self.data.is_some() || self.is_card() {
            return out;
        }
        let spec = self.alpha_spec();
        out.extend((0..self.sprite.frames.len()).map(|i| alpha::of_frame(&spec, i)));
        out
    }

    /// Whether the side pane floats the open sprite: a slab or a figure, but not the player, who always walks.
    fn floats(&self) -> bool {
        matches!(self.stand, 1 | 2) && !self.is_card() && !self.wears_grenade()
    }

    /// Whether the open sprite's solid takes a style: a card's, a figure's, or a prop's that isn't folded.
    fn stands_whole(&self) -> bool {
        self.is_card() || self.stand == FIGURE || self.stand == 0 && self.fold == 0.0
    }

    /// The 2.5D view's switches for how the open sprite draws there, at `rect` in that pane, or none if it takes no style.
    pub(crate) fn style_switches(&self) -> Vec<Button> {
        let paged =
            self.picturing() || self.map.is_some() || self.data.is_some() || self.sound.is_some();
        if self.none_open() || paged || !self.stands_whole() {
            return Vec::new();
        }
        let shown = self.style_shown();
        let switch = |i: usize, action, label| Button {
            rect: Rect {
                x: 16.0 + 278.0 * i as f32,
                y: 58.0,
                w: 270.0,
                h: 56.0,
            },
            action,
            label,
            on: false,
        };
        vec![
            switch(
                0,
                Action::DepthColor,
                format!("Depth: {}", shown.depth().name()),
            ),
            switch(
                1,
                Action::Outline,
                format!("Outline: {}", shown.outline().name()),
            ),
        ]
    }

    /// Every button on show, in any pane.
    fn all_buttons(&self) -> Vec<Button> {
        let mut all = self.buttons();
        all.extend(self.style_switches());
        all
    }

    /// Presses the switch under `p` in the 2.5D view, if there is one.
    pub(crate) fn press_switch(&mut self, p: [f32; 2]) -> bool {
        let hit = self
            .style_switches()
            .into_iter()
            .find(|b| b.rect.contains(p));
        hit.is_some_and(|b| {
            self.act(b.action, false);
            true
        })
    }

    /// How many frames fit under the canvas beside what else the sprite shows there.
    fn frames_shown(&self) -> usize {
        let carving = self.stand == CARVE && self.sprite.views.is_some();
        if carving {
            2
        } else if self.has_backs() && self.stands_whole() {
            5
        } else if self.by_views() || self.stands_whole() || self.has_backs() {
            6
        } else {
            7
        }
    }

    /// The open sprite's own style: its card's or prop's lines, else its files.
    fn style(&self) -> Style {
        let card = || {
            let text = self.sprite.card.as_deref().filter(|_| self.is_card())?;
            if self.is_player_card() {
                last_harvest_game::player_fields(text).ok().map(|f| f.style)
            } else {
                last_harvest_game::card_fields(text).ok().map(|f| f.style)
            }
        };
        self.open_prop_fields()
            .map(|f| f.style)
            .or_else(card)
            .unwrap_or(self.sprite.style)
    }

    /// The style the game draws the open sprite in: its own, else that of its figure's front walk.
    fn style_shown(&self) -> Style {
        self.style().or(self.front_style)
    }

    /// Reads the style the open sprite takes where it has none: its figure's front walk's, as saved.
    fn load_front_style(&mut self) {
        let name = &self.sprite.name;
        let front = name
            .rsplit_once('_')
            .filter(|(_, part)| *part != "FRONT" && last_harvest_game::frame_limits(name).is_some())
            .map(|(figure, _)| format!("{figure}_FRONT"));
        self.front_style = front
            .and_then(|f| self.store.load(&f))
            .map_or(Style::default(), |s| s.style);
    }

    /// Writes the open sprite's `key`, or drops it when that is what it would draw as anyway.
    fn set_style(&mut self, key: &'static str, name: &'static str) {
        let kept = |style: &mut Style, front: Style| {
            let _ = style.read(key, name);
            if style.depth == Some(front.depth()) {
                style.depth = None;
            }
            if style.outline == Some(front.outline()) {
                style.outline = None;
            }
        };
        let front = self.front_style;
        if self.is_prop() {
            self.edit_prop(|f| kept(&mut f.style, front));
        } else if self.is_card() {
            let mut one = Style::default();
            kept(&mut one, front);
            self.set_card(key, (one != Style::default()).then_some(name));
        } else {
            kept(&mut self.sprite.style, front);
            self.dirty = true;
        }
        self.changed = true;
    }

    fn step_depth_color(&mut self) {
        let at = self.style_shown().depth() as usize;
        let to = Depth::ALL[(at + 1) % Depth::ALL.len()];
        self.set_style("depth", to.name());
        if to.painted() {
            self.open_strip();
        }
        let strip = self.sprite.top.is_some();
        self.say(match to {
            Depth::Edge | Depth::Black if self.is_card() && strip => {
                "Its depth isn't painted now: saving the card drops its Top strips"
            }
            Depth::Edge if strip => {
                "Its sides take the color of its edge, and its tops the Top strip's until you delete it"
            }
            Depth::Edge => "Its depth takes the color of its edge in 3D",
            Depth::Black => "Its depth is near black in 3D",
            Depth::Tops => "Paint its tops for 3D: each column from front, the first row, to back",
            Depth::TopsSides => "The Top strip colors its left and right sides too",
        });
    }

    fn step_outline(&mut self) {
        let at = self.style_shown().outline() as usize;
        let to = Outline::ALL[(at + 1) % Outline::ALL.len()];
        self.set_style("outline", to.name());
        self.say(match to {
            Outline::None => "No line around it in 3D",
            Outline::Thin => "A dark line half a pixel wide around it in 3D",
            Outline::Full => "A dark line a pixel wide around it in 3D",
        });
    }

    /// How many rows its Top strip has: its depth in its own pixels.
    fn strip_rows(&self) -> usize {
        let deep = if self.stand == 0 && !self.is_card() {
            self.depth
        } else {
            FIGURE_DEPTH as f32
        };
        let most = self.sprite.detail.frame_most() as usize;
        self.in_texels(deep).clamp(1, most)
    }

    /// Opens its Top strip to paint, as many rows as it is deep; a new one starts in the colors its tops have now.
    fn open_strip(&mut self) {
        self.deselect();
        self.last_dot = None;
        self.playing = false;
        let rows = self.strip_rows();
        if self.sprite.top.as_ref().is_none_or(|t| t.h != rows) {
            self.remember();
            let deep = self.stand == 0 && !self.is_card();
            let s = &mut self.sprite;
            let top = s
                .top
                .take()
                .unwrap_or_else(|| sprite::top_strip(&s.frames[self.frame], s.detail, deep));
            s.top = Some(top.with_rows(rows));
        }
        self.view = Some(TOP);
        self.changed = true;
    }

    /// Gives its Top strip as many rows as it is deep now, but leaves a single row, which colors all of the depth, unless
    /// its depth is set to be painted.
    fn fit_strip(&mut self) {
        let painted = self.style_shown().depth().painted();
        if !self.stands_whole() {
            return;
        }
        let rows = self.strip_rows();
        if let Some(t) = self.sprite.top.as_mut().filter(|t| t.h > 1 || painted) {
            *t = t.with_rows(rows);
            self.changed = true;
        }
    }

    /// The live sprites' styles, by place, for the previews: the open sprite's pictures, or a map's props'.
    pub fn live_style(&self) -> Vec<Style> {
        let mut out = self.land.by_place(|(f, ..)| f.style);
        if !self.picturing() && self.data.is_none() {
            out.extend(vec![self.style_shown(); self.live.len()]);
        }
        out
    }

    /// The live sprites' details, by place, for the previews: all of a sprite's pictures share its detail, and a map's
    /// props each their own.
    pub fn live_detail(&self) -> Vec<Detail> {
        let mut out = self.land.by_place(|&(.., d)| d);
        out.extend(if self.picturing() {
            self.picture_details()
        } else {
            vec![self.sprite.detail; self.live.len()]
        });
        out
    }

    /// The first frame Play shows: a player walks through its steps, past the frame it stands in.
    fn first_played(&self) -> usize {
        (self.player_steps() && self.sprite.frames.len() > 1) as usize
    }

    /// Whether the grenade can be placed on the canvas now: a player's walking facing, its frames on show.
    fn wears_grenade(&self) -> bool {
        self.player_facing()
            && self.view.is_none()
            && !self.stats
            && !self.coats_page
            && !self.changes_game()
    }

    /// The live frames with where each wears the grenade, and whether the previews show it.
    pub fn live_worn(&self) -> (Vec<(Art, Worn)>, bool) {
        if self.picturing() {
            return (Vec::new(), false);
        }
        let n = self.sprite.frames.len().min(self.live.len());
        let worn = (0..n)
            .filter_map(|i| Some((self.live[i], worn::frame(&self.sprite.worn, i)?)))
            .collect();
        (
            worn,
            self.player_facing() && self.map.is_none() && self.data.is_none(),
        )
    }

    /// Where the frame on show wears the grenade, and whether the game picks it; None when the facing hides it.
    fn grenade_at(&self) -> Option<([u8; 2], bool)> {
        match worn::frame(&self.sprite.worn, self.frame) {
            Some(Worn::At(p)) => Some((p, false)),
            Some(Worn::Hidden) => None,
            None => {
                let f = &self.sprite.frames[self.frame];
                Some((
                    worn::default_at(f.w, f.h, self.sprite.detail, |x, y| {
                        f.px[y * f.w + x][3] > 0
                    }),
                    true,
                ))
            }
        }
    }

    /// Puts the grenade's middle on pixel (x, y) of the frame on show, or of every frame. The first one placed goes on
    /// every frame, so a look that doesn't bob needs one click.
    fn place_grenade(&mut self, x: i32, y: i32, every: bool) {
        let f = self.current();
        let fits = |v: i32, n: usize| v >= 0 && (v as usize) < n && v < 256;
        if !fits(x, f.w) || !fits(y, f.h) {
            return;
        }
        self.remember();
        let at = Worn::At([x as u8, y as u8]);
        if every || !self.sprite.worn.iter().any(|w| matches!(w, Worn::At(_))) {
            self.sprite.worn = vec![at];
            self.say(format!(
                "Every frame wears it at {x}, {y}; click a frame of its own to move it there alone"
            ));
        } else {
            let mut each: Vec<Worn> = (0..self.sprite.frames.len())
                .map(|i| worn::frame(&self.sprite.worn, i).unwrap_or(at))
                .collect();
            each[self.frame] = at;
            self.sprite.worn = each;
            self.say(format!("Frame {} wears it at {x}, {y}", self.frame + 1));
        }
        self.dirty = true;
    }

    fn step_frame(&mut self, by: i32) {
        let n = self.sprite.frames.len() as i32;
        self.act(
            Action::Frame((self.frame as i32 + by).rem_euclid(n) as usize),
            false,
        );
    }

    /// The shortcut `c` from a button that stands in for its key, which must not type into an open line.
    pub fn shortcut(&mut self, c: char) {
        if self.wants_text() {
            return self.say("Enter keeps what you are typing, Esc drops it");
        }
        self.key(Key::Char(c));
    }

    pub fn key(&mut self, key: Key) {
        let key = match key {
            Key::Delete if self.naming.is_none() => Key::Backspace,
            key => key,
        };
        if self.clearing {
            match key {
                Key::Char('e') => self.decide_clear(ClearChoice::Export),
                Key::Char('c') => self.decide_clear(ClearChoice::Clear),
                Key::Escape => self.decide_clear(ClearChoice::Cancel),
                _ => {}
            }
            return;
        }
        if self.warning.is_some() {
            match key {
                Key::Enter => self.show_warned(),
                Key::Escape => self.warning = None,
                _ => {}
            }
            return;
        }
        if let Some(b) = &self.browse {
            let (at, n) = (b.at, b.commits.len());
            match key {
                Key::Char('j') => self.show_version((at + 1).min(n - 1)),
                Key::Char('k') => self.show_version(at.saturating_sub(1)),
                Key::Enter => self.restore_version(),
                Key::Escape | Key::Char('r') => self.leave_history(),
                Key::Left | Key::Char('h') => self.step_frame(-1),
                Key::Right | Key::Char('l') => self.step_frame(1),
                Key::Char(' ') => self.act(Action::Play, false),
                _ => {}
            }
            return;
        }
        if self.pending.is_some() {
            match key {
                Key::Char('s') | Key::Enter => self.decide(Choice::Save),
                Key::Char('d') => self.decide(Choice::Discard),
                Key::Escape | Key::Char('c') => self.decide(Choice::Stay),
                _ => {}
            }
            return;
        }
        if let Some(at) = self.cursor() {
            match key {
                Key::Char(c) => _ = self.type_text(c.encode_utf8(&mut [0; 4])),
                Key::Backspace => self.rub_out(true),
                Key::Delete => self.rub_out(false),
                Key::Left => self.cursor = at.saturating_sub(1),
                Key::Right => self.cursor = at + 1,
                Key::Up => self.cursor_line(-1),
                Key::Down => self.cursor_line(1),
                Key::Home => self.cursor = 0,
                Key::End => self.cursor = CURSOR_END,
                Key::Escape => self.naming = None,
                Key::Save if !self.picturing() => self.act(Action::Save, false),
                Key::Enter => {
                    if let Some((line, text)) = self.naming.take() {
                        self.commit_line(line, text);
                    }
                }
                _ => {}
            }
            return;
        }
        if self.picturing() {
            return self.picture_key(key);
        }
        if self.typing {
            match key {
                Key::Char(c) if c.is_ascii_alphanumeric() || c == '_' || c == ' ' => {
                    self.filter.push(if c == ' ' {
                        '_'
                    } else {
                        c.to_ascii_uppercase()
                    });
                    self.scroll = 0.0;
                }
                Key::Backspace => {
                    self.filter.pop();
                }
                Key::Escape => self.cancel_search(),
                Key::Enter => {
                    self.typing = false;
                    let open_one = !self.listed().iter().any(|(n, _)| *n == self.sprite.name);
                    if let Some((name, _)) = self
                        .listed()
                        .first()
                        .map(|e| (*e).clone())
                        .filter(|_| open_one)
                    {
                        self.switch_to(name);
                    }
                    self.reveal();
                }
                _ => {}
            }
            return;
        }
        if let Some((Ask::Palette, name)) = &mut self.ask {
            match key {
                Key::Char(c) => name.extend(lospec_char(c).filter(|_| name.len() < 64)),
                Key::Backspace => _ = name.pop(),
                Key::Escape => self.ask = None,
                Key::Enter => self.confirm_ask(),
                _ => {}
            }
            return;
        }
        if let Some((Ask::Blocks, value)) = &mut self.ask {
            match key {
                Key::Char(c) => value.extend(blocks_char(c).filter(|_| value.len() < 16)),
                Key::Backspace => _ = value.pop(),
                Key::Escape => self.ask = None,
                Key::Enter => self.confirm_ask(),
                _ => {}
            }
            return;
        }
        let id = self.data.is_some()
            && matches!(
                &self.ask,
                Some((Ask::Copy | Ask::Farm | Ask::FarmGround, _))
            );
        // A ground's code is any one character, and g and G are two.
        let code = matches!(&self.ask, Some((Ask::Copy, _)))
            && self
                .data
                .as_ref()
                .is_some_and(|d| d.file.ends_with("ground.txt"));
        if let Some((_, name)) = &mut self.ask {
            match key {
                Key::Char(c) if code && c.is_ascii_graphic() => {
                    name.clear();
                    name.push(c);
                }
                Key::Char(c) if c.is_ascii_alphanumeric() || c == '_' || c == ' ' => {
                    name.push(if c == ' ' {
                        '_'
                    } else if id {
                        c.to_ascii_lowercase()
                    } else {
                        c.to_ascii_uppercase()
                    });
                }
                Key::Backspace => {
                    name.pop();
                }
                Key::Escape => self.ask = None,
                Key::Enter => self.confirm_ask(),
                _ => {}
            }
            return;
        }
        if self.map.is_some() && self.map_key(key) {
            return;
        }
        if self.data_key(key) {
            return;
        }
        if self.sound_key(key) {
            return;
        }
        if self.selection.is_some() {
            let moved = match key {
                Key::Left => Some((-1, 0)),
                Key::Right => Some((1, 0)),
                Key::Up => Some((0, -1)),
                Key::Down => Some((0, 1)),
                _ => None,
            };
            if let Some((dx, dy)) = moved {
                let sel = self.selection.as_ref().unwrap();
                let (x, y) = (sel.x + dx * self.nudge, sel.y + dy * self.nudge);
                self.shift_selection(x, y);
                return;
            }
            match key {
                Key::Enter | Key::Escape => return self.deselect(),
                Key::Backspace => return self.clear_selection(),
                _ => {}
            }
        }
        match key {
            Key::Copy => self.copy(),
            Key::Cut => {
                self.copy();
                self.clear_selection();
            }
            Key::Paste if self.settings_only() => {
                self.say("This is the game's art: press Draw my own to draw over it")
            }
            Key::Paste => self.paste(),
            // As in Photoshop, B again swaps the pencil for the eraser and back.
            Key::Char('b') => self.act(
                Action::Tool(if self.tool == Tool::Pencil {
                    Tool::Eraser
                } else {
                    Tool::Pencil
                }),
                false,
            ),
            Key::Char('p') => self.act(Action::Tool(Tool::Pencil), false),
            Key::Char('x') => self.act(Action::Color(self.previous_color), false),
            Key::Char('e') => self.act(Action::Tool(Tool::Eraser), false),
            Key::Char('g' | 'f') => self.act(Action::Tool(Tool::Fill), false),
            Key::Char('r') => self.open_history(),
            Key::Char('/') => {
                self.typing = true;
                self.filter.clear();
            }
            Key::Escape if !self.filter.is_empty() => {
                self.filter.clear();
                self.reveal();
            }
            Key::Char('s') => self.act(Action::Tool(Tool::Select), false),
            Key::Char('m') => self.act(Action::Mirror, false),
            Key::Char('w') if self.wears_grenade() => self.act(Action::Tool(Tool::Grenade), false),
            Key::Char('o') => self.act(Action::Onion, false),
            Key::Char('c') => self.act(Action::Compare, false),
            Key::Char('t') if self.is_card() => self.act(Action::Stats, false),
            Key::Char(' ') => self.act(Action::Play, false),
            Key::Char('n') => self.act(Action::Ask(Ask::New), false),
            Key::Left | Key::Char('h') => self.step_frame(-1),
            Key::Right | Key::Char('l') => self.step_frame(1),
            Key::Char('j') => self.step_sprite(1),
            Key::Char('k') => self.step_sprite(-1),
            Key::Save => self.act(Action::Save, false),
            Key::Undo => {
                self.selection = None;
                self.trimmed = Default::default();
                if let Some(prev) = self.undo.pop() {
                    let now = self.snapshot();
                    restore(&mut self.sprite, prev);
                    self.draw_own |= self.drawn_on();
                    self.redo.push(now);
                    self.frame = self.frame.min(self.sprite.frames.len() - 1);
                    self.stepped();
                }
            }
            Key::Redo => {
                self.selection = None;
                self.trimmed = Default::default();
                if let Some(next) = self.redo.pop() {
                    let now = self.snapshot();
                    restore(&mut self.sprite, next);
                    self.draw_own |= self.drawn_on();
                    self.undo.push(now);
                    self.frame = self.frame.min(self.sprite.frames.len() - 1);
                    self.stepped();
                }
            }
            _ => {}
        }
    }

    /// The open sprite's name, small enough to end before the buttons beside it, with a star while it has unsaved changes.
    pub(crate) fn draw_title(&self, c: &mut Canvas, unsaved: bool) {
        let name = self.shown_name(&self.sprite.name);
        let star = if unsaved || self.writing() { " *" } else { "" };
        let title = format!("{name}{star}");
        let row = self.buttons().into_iter().filter(|b| b.rect.y < 40.0);
        let room = row.map(|b| b.rect.x).fold(CANVAS.x + CANVAS.w, f32::min) - 24.0;
        let size = (room / (title.chars().count() as f32 * TITLE_WIDTH)).min(26.0);
        c.label(title, 12.0, 25.0 - size / 2.0, size, TEXT, Align::Left);
    }

    pub fn draw(&self, c: &mut Canvas) {
        c.clear = [0.1, 0.1, 0.12, 1.0];
        if let Some(page) = &self.pictures {
            return self.draw_pictures(c, page);
        }
        if let Some(m) = &self.map {
            return self.draw_map(c, m);
        }
        if let Some(d) = &self.data {
            return self.draw_data(c, d);
        }
        if let Some(s) = &self.sound {
            return self.draw_sound(c, s);
        }
        if self.none_open() {
            c.label("No sprite open", 12.0, 12.0, 26.0, DIM, Align::Left);
        } else {
            self.draw_title(c, self.unsaved());
        }

        c.rect(LIST.x, LIST.y, LIST.w, LIST.h, PANEL);
        if let Some(b) = &self.browse {
            self.draw_history(c, b);
        } else {
            self.draw_list(c);
        }

        if self.none_open() {
            c.rect(CANVAS.x, CANVAS.y, CANVAS.w, CANVAS.h, PANEL);
            let (big, small) = if self.modding {
                (
                    "Make a card",
                    [
                        "New starts one from a plain figure, PLAYER_ for a player card;",
                        "Import opens a card or a .pak",
                    ],
                )
            } else {
                (
                    "Pick a sprite from the list",
                    [
                        "or press N for a new one;",
                        "a name starting CARD_ makes an enemy card",
                    ],
                )
            };
            c.label(
                big,
                CANVAS.x + CANVAS.w / 2.0,
                CANVAS.y + CANVAS.h / 2.0 - 40.0,
                26.0,
                TEXT,
                Align::Center,
            );
            for (i, line) in small.into_iter().enumerate() {
                c.label(
                    line,
                    CANVAS.x + CANVAS.w / 2.0,
                    CANVAS.y + CANVAS.h / 2.0 + i as f32 * 24.0,
                    17.0,
                    DIM,
                    Align::Center,
                );
            }
        } else if self.stats {
            self.draw_stats(c);
        } else if self.coats_page {
            self.draw_coats(c);
        } else {
            self.draw_canvas(c);
        }
        let roles = self.crop_role().into_iter().chain(self.edge_roles());
        let covered = self.browse.is_some() || self.stats || self.coats_page;
        for (i, role) in roles.enumerate().take_while(|_| !covered) {
            let y = CANVAS.y + 28.0 * i as f32;
            let size = label_size(&role, CANVAS.w - 10.0, 16.0);
            c.rect(
                CANVAS.x,
                y,
                last_harvest_game::text_width(&role, size) + 16.0,
                28.0,
                [0.0, 0.0, 0.0, 0.6],
            );
            c.label(
                role,
                CANVAS.x + 8.0,
                y + 14.0 - size / 2.0,
                size,
                HOT,
                Align::Left,
            );
        }
        if let Some(b) = &self.browse {
            let commit = &b.commits[b.at];
            c.rect(CANVAS.x, CANVAS.y, CANVAS.w, 30.0, [0.0, 0.0, 0.0, 0.7]);
            let line: String =
                format!("Viewing {}  {}  {}", commit.id, commit.date, commit.subject)
                    .chars()
                    .take(62)
                    .collect();
            c.label(line, CANVAS.x + 8.0, CANVAS.y + 6.0, 16.0, HOT, Align::Left);
        }
        self.draw_controls(c);
    }

    fn draw_history(&self, c: &mut Canvas, b: &Browse) {
        c.label(
            format!("{} history", self.sprite.name),
            LIST.x + 8.0,
            LIST.y + 6.0,
            17.0,
            HOT,
            Align::Left,
        );
        let note = if b.changed {
            "Saved changes aren't committed"
        } else {
            "J/K: browse   Enter: restore"
        };
        c.label(note, LIST.x + 8.0, LIST.y + 28.0, 13.0, DIM, Align::Left);
        let rows = ((RESTORE.y - HISTORY_TOP - 8.0) / HISTORY_ROW) as usize;
        let first = b.at.saturating_sub(rows.saturating_sub(1));
        for (i, commit) in b.commits.iter().enumerate().skip(first).take(rows) {
            let y = HISTORY_TOP + (i - first) as f32 * HISTORY_ROW;
            if i == b.at {
                c.rect(LIST.x, y, LIST.w, HISTORY_ROW - 2.0, [0.35, 0.3, 0.18, 1.0]);
            }
            c.label(
                format!("{}  {}", commit.date, commit.id),
                LIST.x + 8.0,
                y + 3.0,
                13.0,
                DIM,
                Align::Left,
            );
            let subject: String = commit.subject.chars().take(26).collect();
            c.label(subject, LIST.x + 8.0, y + 19.0, 15.0, TEXT, Align::Left);
        }
    }

    fn draw_list(&self, c: &mut Canvas) {
        let top = self.list_top();
        if top > LIST.y {
            c.rect(
                LIST.x + 2.0,
                LIST.y + 2.0,
                LIST.w - 4.0,
                LIST_ROW + 2.0,
                if self.typing {
                    [0.3, 0.27, 0.15, 1.0]
                } else {
                    BUTTON
                },
            );
            let caret = if self.typing && (self.clock * 2.0) as i32 % 2 == 0 {
                "_"
            } else {
                ""
            };
            let count = self.listed().len().to_string();
            let room = LIST.w - 24.0 - last_harvest_game::text_width(&count, 15.0);
            c.label(
                format!("/{}{caret}", cut_front(&self.filter, room - 18.0, 17.0)),
                LIST.x + 8.0,
                LIST.y + 4.0,
                17.0,
                HOT,
                Align::Left,
            );
            c.label(
                count,
                LIST.x + LIST.w - 8.0,
                LIST.y + 4.0,
                15.0,
                DIM,
                Align::Right,
            );
        }
        // Only whole rows, so a list scrolled part of a row doesn't spill past its panel.
        let first = (self.scroll / LIST_ROW).ceil() as usize;
        let rows = ((LIST.h - (top - LIST.y) - (first as f32 * LIST_ROW - self.scroll)) / LIST_ROW)
            as usize;
        for (i, row) in self.rows().into_iter().enumerate().skip(first).take(rows) {
            let y = top + i as f32 * LIST_ROW - self.scroll;
            match row {
                Row::Heading {
                    title,
                    depth,
                    count,
                    saved,
                    open,
                } => {
                    c.rect(LIST.x, y + 1.0, LIST.w, LIST_ROW - 2.0, BUTTON);
                    let title: String = title
                        .rsplit('/')
                        .next()
                        .unwrap_or(title)
                        .chars()
                        .take(20 - 2 * depth)
                        .collect();
                    let tally = if saved > 0 {
                        format!("{saved}*  {count}")
                    } else {
                        count.to_string()
                    };
                    let title = format!("{} {title}", if open { "-" } else { "+" });
                    let x = LIST.x + 6.0 + INDENT * depth as f32;
                    let room = LIST.x + LIST.w - 6.0 - last_harvest_game::text_width(&tally, 13.0);
                    let size = label_size(&title, room - x, 15.0);
                    c.label(title, x, y + 3.0, size, TEXT, Align::Left);
                    c.label(
                        tally,
                        LIST.x + LIST.w - 6.0,
                        y + 4.0,
                        13.0,
                        if saved > 0 { HOT } else { DIM },
                        Align::Right,
                    );
                }
                Row::Sprite((name, saved)) => {
                    if *name == self.sprite.name {
                        c.rect(LIST.x, y, LIST.w, LIST_ROW, [0.35, 0.3, 0.18, 1.0]);
                    }
                    let mark = if *saved { "  *" } else { "" };
                    let depth = self.section(name).matches('/').count() as f32;
                    let x = LIST.x + 14.0 + INDENT * depth;
                    let room = LIST.x + LIST.w - x;
                    let marked = last_harvest_game::text_width(mark, LABEL_LEAST);
                    let label = cut(&self.label(name), room - 6.0 - marked, LABEL_LEAST);
                    let label = format!("{label}{mark}");
                    let size = label_size(&label, room, 17.0);
                    let color = if *saved { HOT } else { TEXT };
                    c.label(label, x, y + 2.0, size, color, Align::Left);
                }
            }
        }
    }

    /// How the list shows `name`: in full where a card's part would read as one of the game's own sprites.
    fn label(&self, name: &str) -> String {
        let short = list_label(self.shown_name(name));
        if let Some(ground) = self.ground_names.borrow().get(name) {
            return format!("{short} {ground}");
        }
        if sprite::card_id(name).is_some() && self.names.iter().any(|(n, _)| *n == short) {
            return name.to_string();
        }
        short
    }

    fn draw_controls(&self, c: &mut Canvas) {
        for b in self.buttons() {
            let r = b.rect;
            if let Action::Color(col) = b.action {
                if b.on {
                    c.rect(r.x - 2.0, r.y - 2.0, r.w + 4.0, r.h + 4.0, TEXT);
                }
                c.rect(r.x, r.y, r.w, r.h, rgba(col));
                // A color cleared in 3D wears a corner mark, and paint another.
                if self.sprite.clear_in_3d.contains(&col) {
                    c.rect(r.x + r.w - 8.0, r.y, 8.0, 8.0, [0.0, 0.0, 0.0, 1.0]);
                    c.rect(r.x + r.w - 6.0, r.y + 2.0, 4.0, 4.0, [1.0; 4]);
                }
                if self.sprite.paint.colors.contains(&[col[0], col[1], col[2]]) {
                    c.rect(r.x, r.y + r.h - 8.0, 8.0, 8.0, [0.0, 0.0, 0.0, 1.0]);
                    c.rect(r.x + 2.0, r.y + r.h - 6.0, 4.0, 4.0, HOT);
                }
                continue;
            }
            if let Action::Shade(k, j) = b.action {
                c.rect(r.x - 1.0, r.y - 1.0, r.w + 2.0, r.h + 2.0, TEXT);
                c.rect(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    rgba(self.shade_color(k, j).unwrap_or(CLEAR)),
                );
                continue;
            }
            let thumb = match b.action {
                Action::Frame(i) => Some((i, None)),
                Action::Coat(k) => self.coats_at.map(|at| (at + k.map_or(0, |k| k + 1), None)),
                Action::View(v) => Some((self.surface_of(v), Some(VIEW_LABELS[v]))),
                _ => None,
            };
            let added = match b.action {
                Action::AddView(v) => Some(v),
                Action::AddTop => Some(TOP),
                _ => None,
            };
            if let Some(v) = added {
                c.rect(r.x, r.y, r.w, r.h, BUTTON);
                c.label("+", r.x + r.w / 2.0, r.y + 6.0, 30.0, TEXT, Align::Center);
                let label = VIEW_LABELS[v];
                c.label(
                    label,
                    r.x + r.w / 2.0,
                    r.y + r.h - 18.0,
                    13.0,
                    DIM,
                    Align::Center,
                );
                continue;
            }
            if let Some((i, label)) = thumb {
                c.rect(r.x, r.y, r.w, r.h, if b.on { HOT } else { PANEL });
                c.rect(
                    r.x + 2.0,
                    r.y + 2.0,
                    r.w - 4.0,
                    r.h - 4.0,
                    [0.22, 0.22, 0.25, 1.0],
                );
                if let Some(&a) = self.live.get(i) {
                    let s = ((r.w - 8.0) / a.w().max(a.h())).min(4.0);
                    c.art(
                        a,
                        r.x + (r.w - a.w() * s) / 2.0,
                        r.y + (r.h - a.h() * s) / 2.0,
                        s,
                        false,
                        [1.0; 4],
                    );
                }
                if let Some(l) = label {
                    c.label(
                        l,
                        r.x + r.w / 2.0,
                        r.y + r.h - 16.0,
                        14.0,
                        TEXT,
                        Align::Center,
                    );
                }
                continue;
            }
            c.rect(r.x, r.y, r.w, r.h, if b.on { HOT } else { BUTTON });
            b.write_label(c, 18.0);
        }

        // Color: a swatch, then red, green and blue bars.
        c.label("Color", SIDE_X, 172.0, 18.0, DIM, Align::Left);
        c.rect(SIDE_X + 60.0, 168.0, 60.0, 48.0, rgba(self.color));
        // A color the palette lacks shows in the warning color: the game's own art keeps to its palette.
        let off = !self.palette.contains(&self.color);
        c.label(
            format!(
                "#{:02X}{:02X}{:02X}",
                self.color[0], self.color[1], self.color[2]
            ),
            SIDE_X + 130.0,
            168.0,
            18.0,
            if off { HOT } else { TEXT },
            Align::Left,
        );
        if self.settings_only() {
            self.draw_settings_words(c);
        } else {
            for (i, bar) in self.bars().iter().enumerate() {
                c.label(
                    ["R", "G", "B"][i],
                    SIDE_X + 4.0,
                    bar.y - 2.0,
                    18.0,
                    DIM,
                    Align::Left,
                );
                for k in 0..16 {
                    let mut col = self.color;
                    col[i] = (k * 17) as u8;
                    c.rect(
                        bar.x + k as f32 * bar.w / 16.0,
                        bar.y,
                        bar.w / 16.0 + 0.5,
                        bar.h,
                        rgba(col),
                    );
                }
                c.rect(
                    bar.x + self.color[i] as f32 / 255.0 * bar.w - 2.0,
                    bar.y - 3.0,
                    4.0,
                    bar.h + 6.0,
                    TEXT,
                );
            }
            c.label(self.palette_label(), SIDE_X, 294.0, 16.0, DIM, Align::Left);
        }
        let up = if self.settings_only() {
            SETTINGS_UP
        } else {
            0.0
        };
        if !self.is_card() && !self.none_open() {
            c.label(
                "Stands in 3D as",
                SIDE_X,
                556.0 - up,
                16.0,
                DIM,
                Align::Left,
            );
        }
        match self.stand {
            _ if self.none_open() || self.settings_only() && self.game_stand.is_some() => {}
            0 => {
                let depth = if self.fold > 0.0 {
                    self.fold
                } else {
                    self.depth
                };
                c.label(
                    format!("Depth {depth} px"),
                    SIDE_X,
                    645.0 - up,
                    18.0,
                    TEXT,
                    Align::Left,
                );
                c.label(
                    if self.fold > 0.0 {
                        format!("Fold {} rows", self.fold)
                    } else {
                        "Fold: none".into()
                    },
                    SIDE_X,
                    676.0 - up,
                    18.0,
                    TEXT,
                    Align::Left,
                );
            }
            1 => {
                c.label(
                    format!("Height {} px", self.height),
                    SIDE_X,
                    645.0 - up,
                    18.0,
                    TEXT,
                    Align::Left,
                );
                c.label(
                    format!("Float {} px", self.lift),
                    SIDE_X,
                    676.0 - up,
                    18.0,
                    TEXT,
                    Align::Left,
                );
            }
            2 if self.floats() => c.label(
                format!("Float {} px", self.lift),
                SIDE_X,
                676.0 - up,
                18.0,
                TEXT,
                Align::Left,
            ),
            CARVE => c.label(
                format!(
                    "Height {} px",
                    self.view_height() as f32 / f32::from(self.sprite.detail.texels)
                ),
                SIDE_X,
                645.0 - up,
                18.0,
                TEXT,
                Align::Left,
            ),
            TURNED => c.label(
                format!("Depth {} px", self.depth),
                SIDE_X,
                645.0 - up,
                18.0,
                TEXT,
                Align::Left,
            ),
            _ => {}
        }
        if let Some(v) = self.view {
            c.label(
                format!("{}: {}", VIEW_NAMES[v], VIEW_HINTS[v]),
                CANVAS.x + 8.0,
                CANVAS.y + 6.0,
                16.0,
                HOT,
                Align::Left,
            );
        }
        if let Some(f) = self.open_prop_fields() {
            c.label(
                if f.hp > 0.0 {
                    format!("HP {}", f.hp)
                } else {
                    "Won't break".into()
                },
                SIDE_X,
                PROP_HP_Y + 5.0,
                18.0,
                TEXT,
                Align::Left,
            );
        }
        if self.wears_grenade() {
            let said = match self.grenade_at() {
                None => "Grenade: hidden".to_string(),
                Some((_, true)) => "Grenade: the game's pick".to_string(),
                Some(([x, y], false)) => format!("Grenade at {x}, {y}"),
            };
            c.label(
                said,
                CANVAS.x + CANVAS.w - 8.0,
                CANVAS.y + 6.0,
                16.0,
                HOT,
                Align::Right,
            );
        }
        if self.takes_detail() {
            c.label(
                {
                    let name = self.sprite.detail.name();
                    match name.strip_suffix(" old") {
                        Some(name) => format!("Detail {name}x old"),
                        None => format!("Detail {name}x"),
                    }
                },
                SIDE_X,
                DETAIL_Y + 4.0,
                18.0,
                TEXT,
                Align::Left,
            );
        }
        if self.takes_alpha() {
            c.label(
                format!("Alpha {}", alpha::of_frame(&self.alpha_spec(), self.frame)),
                SIDE_X,
                ALPHA_Y + 3.0,
                18.0,
                TEXT,
                Align::Left,
            );
        }
        let f = self.current();
        if !self.none_open() {
            c.label(
                format!("{} / {}", self.frame + 1, self.sprite.frames.len()),
                CANVAS.x + if self.settings_only() { 80.0 } else { 248.0 },
                704.0,
                18.0,
                DIM,
                Align::Left,
            );
        }
        if !self.none_open() && !self.settings_only() {
            c.label(
                format!("{} fps", (self.fps * 10.0).round() / 10.0),
                SIDE_X,
                708.0,
                18.0,
                TEXT,
                Align::Left,
            );
            c.label(
                format!("W {}", f.w),
                CANVAS.x + 362.0,
                704.0,
                18.0,
                TEXT,
                Align::Right,
            );
            c.label(
                format!("H {}", f.h),
                CANVAS.x + 484.0,
                704.0,
                18.0,
                TEXT,
                Align::Right,
            );
        }
        if let Some(((_, row), kind)) = sprite::card_part(&self.sprite.name)
            .zip(sprite::card_kind(&self.sprite.name))
            .filter(|_| self.view.is_none() && !self.stats)
        {
            c.label(
                sprite::card_frame_name(kind, row, self.frame),
                CANVAS.x + 8.0,
                CANVAS.y + 6.0,
                16.0,
                HOT,
                Align::Left,
            );
        }
        if let Some(p) = self.hover.filter(|p| CANVAS.contains(*p)) {
            let (x, y) = self.pixel_at(p);
            if f.get(x, y).is_some() {
                c.label(
                    format!("{x}, {y}"),
                    CANVAS.x + CANVAS.w,
                    30.0,
                    16.0,
                    DIM,
                    Align::Right,
                );
            }
        }

        let help = if self.settings_only() {
            "/: search   J/K: parts   H/L: frames   Space: play   Cmd+S: save"
        } else if self.modding {
            "/: search   J/K: parts   H/L: frames   T: stats   S: select   Cmd+C/X/V   hold I: pick   Shift-click: line   Cmd+S: save"
        } else {
            "/: search   J/K: sprites   H/L: frames   R: history   S: select   Cmd+C/X/V   hold I: pick   Shift-click: line   Cmd+S: save"
        };
        c.label(help, 12.0, 748.0, 13.0, DIM, Align::Left);
        self.draw_overlays(c);
    }

    /// Says what a game sprite's settings page is for, beside its art.
    fn draw_settings_words(&self, c: &mut Canvas) {
        for (y, size, color, line) in [
            (52.0, 20.0, HOT, "The game's own art"),
            (76.0, 15.0, TEXT, "Change its settings here, or"),
            (92.0, 15.0, TEXT, "draw a new one in its place."),
            (226.0, 14.0, DIM, "Click the art to pick a color. No 3D"),
            (242.0, 14.0, DIM, "leaves it out of the 3D view."),
        ] {
            c.label(line, SIDE_X, y, size, color, Align::Left);
        }
        c.rect(CANVAS.x, CANVAS.y, CANVAS.w, 28.0, [0.0, 0.0, 0.0, 0.6]);
        c.label(
            "Settings only: the art is locked",
            CANVAS.x + 8.0,
            CANVAS.y + 6.0,
            16.0,
            HOT,
            Align::Left,
        );
    }

    /// The status line, then the open question over everything else.
    fn draw_overlays(&self, c: &mut Canvas) {
        if let Some((text, age)) = self.status_now() {
            let a = (4.0 - age).clamp(0.0, 1.0);
            let (x, w, foot) = if self.picturing() {
                (
                    0.0,
                    last_harvest_game::SCREEN_W,
                    last_harvest_game::SCREEN_H,
                )
            } else if self.data.is_some() {
                // Under the help, clear of the buttons at the page's foot.
                (CANVAS.x, CANVAS.w, last_harvest_game::SCREEN_H)
            } else {
                (CANVAS.x, CANVAS.w, CANVAS.y + CANVAS.h)
            };
            let lines = status_lines(text, w);
            let deep = 22.0 + 18.0 * lines.len() as f32;
            c.rect(x, foot - deep, w, deep, [0.0, 0.0, 0.0, 0.7 * a]);
            for (i, line) in lines.into_iter().enumerate() {
                let size = label_size(&line, w, 18.0);
                c.label(
                    line,
                    x + w / 2.0,
                    foot - deep + 19.0 + 18.0 * i as f32 - size / 2.0,
                    size,
                    [1.0, 1.0, 1.0, a],
                    Align::Center,
                );
            }
        }
        self.draw_questions(c);
    }

    /// The unsaved-changes, naming and other dialogs, dimming what is under them.
    fn draw_questions(&self, c: &mut Canvas) {
        if self.clearing {
            c.rect(0.0, 0.0, 1024.0, 768.0, [0.0, 0.0, 0.0, 0.65]);
            let d = DIALOG;
            c.rect(d.x - 3.0, d.y - 3.0, d.w + 6.0, d.h + 6.0, DANGER);
            c.rect(d.x, d.y, d.w, d.h, PANEL);
            c.label(
                "Start a new pack?",
                d.x + d.w / 2.0,
                d.y + 24.0,
                28.0,
                DANGER,
                Align::Center,
            );
            for (i, line) in [
                "Clearing removes every card and its parts, prop, map, sound,",
                if cfg!(target_arch = "wasm32") {
                    "edited data file and farm, and the pack name, from this browser."
                } else {
                    "edited data file and farm, and the pack name, from this computer."
                },
                "It can't be undone: Export all first keeps a copy.",
            ]
            .into_iter()
            .enumerate()
            {
                c.label(
                    line,
                    d.x + d.w / 2.0,
                    d.y + 66.0 + i as f32 * 26.0,
                    19.0,
                    TEXT,
                    Align::Center,
                );
            }
            for (i, (label, choice)) in CLEAR_CHOICES.iter().enumerate() {
                let r = clear_rect(i);
                let (fill, ink) = match choice {
                    ClearChoice::Export => (HOT, [0.1, 0.1, 0.1, 1.0]),
                    ClearChoice::Clear => (DANGER, [0.1, 0.1, 0.1, 1.0]),
                    ClearChoice::Cancel => (BUTTON, TEXT),
                };
                c.rect(r.x, r.y, r.w, r.h, fill);
                c.label(
                    *label,
                    r.x + r.w / 2.0,
                    r.y + (r.h - 18.0) / 2.0,
                    18.0,
                    ink,
                    Align::Center,
                );
            }
        }
        if let Some(name) = &self.pending {
            c.rect(0.0, 0.0, 1024.0, 768.0, [0.0, 0.0, 0.0, 0.65]);
            let d = DIALOG;
            c.rect(d.x - 3.0, d.y - 3.0, d.w + 6.0, d.h + 6.0, HOT);
            c.rect(d.x, d.y, d.w, d.h, PANEL);
            let title = format!("{} has unsaved changes", self.sprite.name);
            let size = label_size(&title, d.w - 24.0, 28.0);
            c.label(title, d.x + d.w / 2.0, d.y + 24.0, size, HOT, Align::Center);
            c.label(
                format!("Save them before {}?", self.pending_then(name)),
                d.x + d.w / 2.0,
                d.y + 70.0,
                22.0,
                TEXT,
                Align::Center,
            );
            for (i, (label, choice)) in CHOICES.iter().enumerate() {
                let r = choice_rect(i);
                c.rect(
                    r.x,
                    r.y,
                    r.w,
                    r.h,
                    if *choice == Choice::Save { HOT } else { BUTTON },
                );
                let ink = if *choice == Choice::Save {
                    [0.1, 0.1, 0.1, 1.0]
                } else {
                    TEXT
                };
                c.label(
                    self.choice_label(*choice, label),
                    r.x + r.w / 2.0,
                    r.y + (r.h - 20.0) / 2.0,
                    20.0,
                    ink,
                    Align::Center,
                );
            }
        }
        if let Some(w) = &self.warning {
            c.rect(0.0, 0.0, 1024.0, 768.0, [0.0, 0.0, 0.0, 0.6]);
            let d = ASK_BOX;
            c.rect(d.x - 4.0, d.y - 4.0, d.w + 8.0, d.h + 8.0, WARN);
            c.rect(d.x, d.y, d.w, d.h, PANEL);
            let title = "Saved, but it won't look right in 3D";
            c.label(title, 512.0, d.y + 16.0, 22.0, WARN, Align::Center);
            for (i, line) in w.lines.iter().enumerate() {
                c.label(
                    line.as_str(),
                    512.0,
                    d.y + 50.0 + 22.0 * i as f32,
                    label_size(line, d.w, 15.0),
                    TEXT,
                    Align::Center,
                );
            }
            for (i, label) in ["Show me", "Leave it"].into_iter().enumerate() {
                let r = ask_rect(i);
                c.rect(r.x, r.y, r.w, r.h, if i == 0 { HOT } else { BUTTON });
                c.label(
                    label,
                    r.x + r.w / 2.0,
                    r.y + (r.h - 20.0) / 2.0,
                    20.0,
                    if i == 0 { [0.1, 0.1, 0.1, 1.0] } else { TEXT },
                    Align::Center,
                );
            }
        }
        if let Some((kind, name)) = &self.ask {
            c.rect(0.0, 0.0, 1024.0, 768.0, [0.0, 0.0, 0.0, 0.6]);
            let d = ASK_BOX;
            c.rect(d.x, d.y, d.w, d.h, PANEL);
            c.label(
                self.ask_title(*kind),
                512.0,
                300.0,
                24.0,
                TEXT,
                Align::Center,
            );
            let hint = if let Some(d) = self.data.as_ref().filter(|_| *kind == Ask::Copy) {
                if d.file.ends_with("ground.txt") {
                    format!("Its code in {}: one character", d.file)
                } else {
                    format!("Its id in {}: lowercase letters, digits and _", d.file)
                }
            } else if matches!(kind, Ask::Farm | Ask::FarmGround) {
                let have = self.store.farm_ids();
                let have = if have.is_empty() {
                    String::new()
                } else {
                    format!("; kept here: {}", have.join(", "))
                };
                format!("Its id: lowercase letters, digits and _{have}")
            } else if *kind == Ask::Palette {
                "Its name from lospec.com/palette-list, such as endesga-32; blank for the game's"
                    .to_string()
            } else if *kind == Ask::Blocks {
                "Width and depth of a box at its foot, such as 6 4; no for nothing; blank for its picture"
                    .to_string()
            } else if self.modding {
                "PLAYER_ makes a player card, PROP_ a prop, PROP_SKY_ a sky, MAP_ a map".to_string()
            } else {
                format!(
                    "Start with {} for an enemy card, {} for a player card",
                    sprite::CARD_PREFIX,
                    sprite::PLAYER_CARD_PREFIX
                )
            };
            let size = label_size(&hint, d.w, 15.0);
            c.label(hint, 512.0, 328.0, size, DIM, Align::Center);
            let caret = if (self.clock * 2.0) as i32 % 2 == 0 {
                "_"
            } else {
                " "
            };
            c.label(
                format!("{name}{caret}"),
                512.0,
                350.0,
                30.0,
                HOT,
                Align::Center,
            );
            let (done, keys) = match ask_done(*kind) {
                "Load" => ("Load", "Enter to load, Esc or a tap outside to cancel"),
                "Set" => ("Set", "Enter to set, Esc or a tap outside to cancel"),
                done => (done, "Enter to create, Esc or a tap outside to cancel"),
            };
            let (line, ink) = match &self.status {
                Some((why, age)) if *age < 4.0 => (why.as_str(), WARN),
                _ => (keys, DIM),
            };
            let size = label_size(line, ASK_BOX.w, 15.0);
            c.label(line, 512.0, 396.0, size, ink, Align::Center);
            for (i, label) in [done, "Cancel"].into_iter().enumerate() {
                let r = ask_rect(i);
                c.rect(r.x, r.y, r.w, r.h, if i == 0 { HOT } else { BUTTON });
                c.label(
                    label,
                    r.x + r.w / 2.0,
                    r.y + (r.h - 20.0) / 2.0,
                    20.0,
                    if i == 0 { [0.1, 0.1, 0.1, 1.0] } else { TEXT },
                    Align::Center,
                );
            }
        }
    }

    /// With Onion on, the frame before the one being drawn, wrapping round from the first.
    fn onion_frame(&self) -> Option<&Frame> {
        let n = self.sprite.frames.len();
        (self.onion && self.view.is_none() && n > 1)
            .then(|| &self.sprite.frames[(self.frame + n - 1) % n])
    }

    /// Compare's other sprites, read-only beside the open one, each named underneath.
    fn draw_family(&self, c: &mut Canvas, zoom: f32) {
        let Some((origins, _)) = self.compare_layout() else {
            return;
        };
        for ((name, frames), o) in self.family.iter().zip(&origins) {
            let f = self.family_frame(name, frames);
            let (w, h) = (f.w as f32 * zoom, f.h as f32 * zoom);
            let mine = *name == self.sprite.name;
            clip(
                c,
                o[0] - 3.0,
                o[1] - 3.0,
                w + 6.0,
                h + 6.0,
                if mine { HOT } else { [0.25, 0.25, 0.29, 1.0] },
            );
            clip(c, o[0], o[1], w, h, [0.3, 0.3, 0.33, 1.0]);
            if !mine {
                for y in 0..f.h {
                    for x in 0..f.w {
                        let p = f.px[y * f.w + x];
                        if p[3] > 0 {
                            clip(
                                c,
                                o[0] + x as f32 * zoom,
                                o[1] + y as f32 * zoom,
                                zoom,
                                zoom,
                                rgba(p),
                            );
                        }
                    }
                }
            }
            let short = name.rsplit_once('_').map_or(name.as_str(), |(_, s)| s);
            c.label(
                short,
                o[0] + w / 2.0,
                o[1] + h + 8.0,
                15.0,
                if mine { HOT } else { DIM },
                Align::Center,
            );
        }
    }

    fn draw_canvas(&self, c: &mut Canvas) {
        c.rect(CANVAS.x, CANVAS.y, CANVAS.w, CANVAS.h, PANEL);
        let f = self.current();
        let (o, zoom) = self.grid();
        self.draw_family(c, zoom);
        let (w, h) = (f.w as f32 * zoom, f.h as f32 * zoom);
        // A checkerboard under clear pixels.
        let cell = 16.0;
        // The cells `size` big from `at` that fall within `from..from + extent`, of `n`.
        let seen = |from: f32, extent: f32, at: f32, size: f32, n: usize| {
            let first = ((from - at) / size).floor().max(0.0) as usize;
            (
                first.min(n),
                (((from + extent - at) / size).ceil().max(0.0) as usize).min(n),
            )
        };
        let (gx0, gx1) = seen(CANVAS.x, CANVAS.w, o[0], cell, (w / cell).ceil() as usize);
        let (gy0, gy1) = seen(CANVAS.y, CANVAS.h, o[1], cell, (h / cell).ceil() as usize);
        for gy in gy0..gy1 {
            for gx in gx0..gx1 {
                let (x, y) = (gx as f32 * cell, gy as f32 * cell);
                let shade = if (gx + gy) % 2 == 0 {
                    [0.3, 0.3, 0.33, 1.0]
                } else {
                    [0.36, 0.36, 0.4, 1.0]
                };
                clip(
                    c,
                    o[0] + x,
                    o[1] + y,
                    cell.min(w - x),
                    cell.min(h - y),
                    shade,
                );
            }
        }
        if let Some(prev) = self.onion_frame() {
            for y in 0..prev.h.min(f.h) {
                for x in 0..prev.w.min(f.w) {
                    let p = prev.px[y * prev.w + x];
                    if p[3] > 0 {
                        let [r, g, b, _] = rgba(p);
                        clip(
                            c,
                            o[0] + x as f32 * zoom,
                            o[1] + y as f32 * zoom,
                            zoom,
                            zoom,
                            [r, g, b, ONION],
                        );
                    }
                }
            }
        }
        let (x0, x1) = seen(CANVAS.x, CANVAS.w, o[0], zoom, f.w);
        let (y0, y1) = seen(CANVAS.y, CANVAS.h, o[1], zoom, f.h);
        for y in y0..y1 {
            for x in x0..x1 {
                let p = f.px[y * f.w + x];
                if p[3] > 0 {
                    clip(
                        c,
                        o[0] + x as f32 * zoom,
                        o[1] + y as f32 * zoom,
                        zoom,
                        zoom,
                        rgba(p),
                    );
                }
            }
        }
        if zoom >= 8.0 {
            let line = [1.0, 1.0, 1.0, 0.07];
            for x in x0..=x1 {
                clip(c, o[0] + x as f32 * zoom, o[1], 1.0, h, line);
            }
            for y in y0..=y1 {
                clip(c, o[0], o[1] + y as f32 * zoom, w, 1.0, line);
            }
        }
        if self.mirror {
            clip(c, o[0] + w / 2.0 - 1.0, o[1], 2.0, h, [0.4, 0.8, 1.0, 0.5]);
        }
        let d = usize::from(self.sprite.detail.block());
        if d > 1 || self.stand == CARVE {
            // The pixels of the sprite's grid, and a carving's blocks only partly filled.
            let line = [1.0, 1.0, 1.0, 0.25];
            for x in (0..=f.w).step_by(d).filter(|_| d > 1) {
                clip(c, o[0] + x as f32 * zoom, o[1], 1.0, h, line);
            }
            for y in (0..=f.h).step_by(d).filter(|_| d > 1) {
                clip(c, o[0], o[1] + y as f32 * zoom, w, 1.0, line);
            }
            let partial = if self.stand == CARVE && self.view != Some(TOP) {
                f.partial_blocks(d)
            } else {
                Vec::new()
            };
            let cut = match (self.stand == CARVE, self.view) {
                (true, Some(v)) if v < FOOTPRINT => self.sprite.cut_blocks()[v].clone(),
                (true, Some(FOOTPRINT)) => self.sprite.cut_blocks()[2].clone(),
                (true, None) if self.frame == 0 && self.sprite.footprint.is_none() => {
                    self.sprite.cut_blocks()[2].clone()
                }
                _ => Vec::new(),
            };
            let (s, mark) = (d as f32 * zoom, [1.0, 0.35, 0.65, 0.95]);
            for (&(bx, by), mark) in
                (cut.iter().map(|b| (b, WARN))).chain(partial.iter().map(|b| (b, mark)))
            {
                let (x, y) = (o[0] + (bx * d) as f32 * zoom, o[1] + (by * d) as f32 * zoom);
                for (rx, ry, rw, rh) in [
                    (x, y, s, 2.0),
                    (x, y + s - 2.0, s, 2.0),
                    (x, y, 2.0, s),
                    (x + s - 2.0, y, 2.0, s),
                ] {
                    clip(c, rx, ry, rw, rh, mark);
                }
            }
            if !partial.is_empty() {
                let said = format!(
                    "{} blocks part filled: the carving takes the whole block",
                    partial.len()
                );
                c.label(
                    said,
                    CANVAS.x + 8.0,
                    CANVAS.y + CANVAS.h - 24.0,
                    16.0,
                    mark,
                    Align::Left,
                );
            }
            if !cut.is_empty() {
                let said = format!("{} blocks the other views cut away", cut.len());
                let y = CANVAS.y + CANVAS.h - if partial.is_empty() { 24.0 } else { 44.0 };
                c.label(said, CANVAS.x + 8.0, y, 16.0, WARN, Align::Left);
            }
        }
        if let Some(([ax, ay], picked)) = self
            .grenade_at()
            .filter(|_| self.wears_grenade() && self.tool_now() == Tool::Grenade)
        {
            // Each of the grenade's own pixels is `d` of the frame's, its middle one on the spot picked.
            let (g, fine) = (
                Frame::from_art(art::GRENADE_WORN),
                art::GRENADE_WORN.detail(),
            );
            let texels = f32::from(self.sprite.detail.texels);
            let d = texels / f32::from(fine.texels);
            let corner = |a: u8, n: usize| {
                let middle = (n / usize::from(fine.block()) / 2) as f32 + 0.5;
                a as f32 + 0.5 - middle / f32::from(fine.grid) * texels
            };
            let (gx, gy) = (corner(ax, g.w), corner(ay, g.h));
            for y in 0..g.h {
                for x in 0..g.w {
                    let [r, gr, b, a] = rgba(g.px[y * g.w + x]);
                    if a > 0.0 {
                        clip(
                            c,
                            o[0] + (gx + x as f32 * d) * zoom,
                            o[1] + (gy + y as f32 * d) * zoom,
                            zoom * d,
                            zoom * d,
                            [r, gr, b, if picked { 0.5 } else { 1.0 }],
                        );
                    }
                }
            }
            let (px, py) = (o[0] + ax as f32 * zoom, o[1] + ay as f32 * zoom);
            for (x, y, w, h) in [
                (px, py, zoom, 2.0),
                (px, py + zoom - 2.0, zoom, 2.0),
                (px, py, 2.0, zoom),
                (px + zoom - 2.0, py, 2.0, zoom),
            ] {
                clip(c, x, y, w, h, HOT);
            }
        }
        if self.stand == 0 && self.fold > 0.0 && self.view.is_none() {
            clip(
                c,
                o[0],
                o[1] + self.fold * f32::from(self.sprite.detail.texels) * zoom - 1.0,
                w,
                2.0,
                [1.0, 0.6, 0.2, 0.8],
            );
        }
        if let Some(sel) = &self.selection {
            if let Some(f) = &sel.float {
                for y in 0..f.h {
                    for x in 0..f.w {
                        let p = f.px[y * f.w + x];
                        let (px, py) = (
                            o[0] + (sel.x + x as i32) as f32 * zoom,
                            o[1] + (sel.y + y as i32) as f32 * zoom,
                        );
                        if p[3] > 0 {
                            clip(c, px, py, zoom, zoom, rgba(p));
                        }
                    }
                }
            }
            // Marching ants: the outline's dashes walk around it.
            let (x0, y0) = (o[0] + sel.x as f32 * zoom, o[1] + sel.y as f32 * zoom);
            let (sw, sh) = (sel.w as f32 * zoom, sel.h as f32 * zoom);
            let dash = 6.0;
            let phase = (self.clock * 12.0) % (dash * 2.0);
            let edges = [
                (x0, y0, sw, true),
                (x0, y0 + sh - 2.0, sw, true),
                (x0, y0, sh, false),
                (x0 + sw - 2.0, y0, sh, false),
            ];
            for (ex, ey, len, across) in edges {
                let mut t = -phase;
                while t < len {
                    let (a, b) = (t.max(0.0), (t + dash).min(len));
                    if b > a {
                        let r = if across {
                            [ex + a, ey, b - a, 2.0]
                        } else {
                            [ex, ey + a, 2.0, b - a]
                        };
                        clip(c, r[0], r[1], r[2], r[3], HOT);
                    }
                    t += dash * 2.0;
                }
            }
        }
        if let Some(p) = self.hover.filter(|p| CANVAS.contains(*p)) {
            let (x, y) = self.pixel_at(p);
            if f.get(x, y).is_some() {
                let (px, py) = (o[0] + x as f32 * zoom, o[1] + y as f32 * zoom);
                let edge = [1.0, 1.0, 1.0, 0.8];
                clip(c, px, py, zoom, 1.0, edge);
                clip(c, px, py + zoom - 1.0, zoom, 1.0, edge);
                clip(c, px, py, 1.0, zoom, edge);
                clip(c, px + zoom - 1.0, py, 1.0, zoom, edge);
            }
        }
    }
}

/// How wide a sprite is in the game.
fn world_width(s: &Sprite) -> f32 {
    s.frames[0].w as f32 / f32::from(s.detail.texels)
}

/// The detail of a committed version whose frames are `w` pixels wide and whose `detail.txt` is `said`: one from before
/// the finer grid counted from the older one, which its width tells when the sprite is `wide` game pixels.
fn version_detail(said: Option<&[u8]>, w: usize, wide: f32) -> Detail {
    let said = said.and_then(|b| std::str::from_utf8(b).ok());
    let now = said.map_or(Ok(Detail::PLAIN), Detail::parse);
    let now = now.unwrap_or_default();
    let then = Detail::of(now.block(), 1).unwrap_or(now);
    let fits = |d: &Detail| w as f32 / f32::from(d.texels) == wide;
    [now, then].into_iter().find(fits).unwrap_or(now)
}

/// Draws the part of a rectangle that falls on the pixel canvas.
fn clip(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, color: Color) {
    let (x0, y0) = (x.max(CANVAS.x), y.max(CANVAS.y));
    let (x1, y1) = (
        (x + w).min(CANVAS.x + CANVAS.w),
        (y + h).min(CANVAS.y + CANVAS.h),
    );
    if x1 > x0 && y1 > y0 {
        c.rect(x0, y0, x1 - x0, y1 - y0, color);
    }
}

/// Lays the opaque pixels of `top` over `f` with its top-left at (x, y).
fn stamp(f: &mut Frame, top: &Frame, x: i32, y: i32) {
    for ty in 0..top.h as i32 {
        for tx in 0..top.w as i32 {
            if let Some(c) = top.get(tx, ty).filter(|c| c[3] > 0) {
                f.set(x + tx, y + ty, c);
            }
        }
    }
}

/// How the list shows a sprite: a card's part without the prefix its heading already gives, its id cut short to fit.
fn list_label(name: &str) -> String {
    const ROOM: usize = 16;
    if name == sprite::RECORDER {
        return "Record and import".into();
    }
    if let Some(id) = name
        .strip_prefix(sprite::SOUND_PREFIX)
        .or_else(|| name.strip_prefix(sprite::TAKE_PREFIX))
    {
        return id.to_ascii_lowercase();
    }
    // Under its file's heading, a data section shows by its own name; a ground code by its character.
    if let Some(rest) = name.strip_prefix(sprite::DATA_PREFIX) {
        if let Some((farm, code)) = rest
            .strip_prefix("FARMS_")
            .and_then(|r| r.rsplit_once("_GROUND__"))
            && let Ok(c) = u8::from_str_radix(code, 16)
        {
            return format!("{farm} [{}]", c as char);
        }
        return match rest.split_once('_').map_or("", |(_, s)| s) {
            "" => "(top of the file)".to_string(),
            s if s.len() == 3 && s.starts_with('_') => u8::from_str_radix(&s[1..], 16)
                .map_or(s.to_string(), |c| format!("[{}]", c as char)),
            s => s.to_string(),
        };
    }
    let Some(((id, row), kind)) = sprite::card_part(name).zip(sprite::card_kind(name)) else {
        return name.to_string();
    };
    let (id, part) = (id.to_ascii_uppercase(), sprite::card_parts(kind)[row]);
    if id.len() + 1 + part.len() <= ROOM {
        return format!("{id}_{part}");
    }
    let keep = ROOM.saturating_sub(part.len() + 2).max(1);
    format!("{}~_{part}", id[..keep.min(id.len())].trim_end_matches('_'))
}

/// The naming box's Create (or Load) button, then its Cancel.
fn ask_rect(i: usize) -> Rect {
    let w = 150.0;
    Rect {
        x: ASK_BOX.x + ASK_BOX.w / 2.0 - w - 7.0 + i as f32 * (w + 14.0),
        y: ASK_BOX.y + ASK_BOX.h - 62.0,
        w,
        h: 44.0,
    }
}

fn clear_rect(i: usize) -> Rect {
    let widths = [196.0, 196.0, 150.0];
    let x = DIALOG.x + 24.0 + widths[..i].iter().map(|w| w + 14.0).sum::<f32>();
    Rect {
        x,
        y: DIALOG.y + DIALOG.h - 76.0,
        w: widths[i],
        h: 48.0,
    }
}

fn choice_rect(i: usize) -> Rect {
    let widths = [220.0, 150.0, 150.0];
    let x = DIALOG.x + 24.0 + widths[..i].iter().map(|w| w + 14.0).sum::<f32>();
    Rect {
        x,
        y: DIALOG.y + DIALOG.h - 76.0,
        w: widths[i],
        h: 48.0,
    }
}

fn rgba(c: Rgba) -> Color {
    [
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
        if c[3] == 0 { 0.0 } else { 1.0 },
    ]
}

/// A character a `blocks` value takes: `no`, or numbers.
fn blocks_char(c: char) -> Option<char> {
    (c.is_ascii_digit() || " .no".contains(c)).then_some(c)
}

/// A character typed into a Lospec palette's name, as its address writes it.
fn lospec_char(c: char) -> Option<char> {
    match c {
        ' ' | '_' | '-' => Some('-'),
        c if c.is_ascii_alphanumeric() => Some(c.to_ascii_lowercase()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::store::FsStore;

    /// Where this test's editor saves.
    pub(super) fn tmp() -> PathBuf {
        std::env::temp_dir().join(format!(
            "lh-editor-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ))
    }

    pub(super) fn editor_in(dir: &Path, catalog: PathBuf) -> Editor {
        Editor::new(
            Box::new(FsStore {
                dir: dir.to_path_buf(),
                catalog,
                cards: dir.join("enemies"),
            }),
            "BARREL",
        )
    }

    pub(super) fn editor() -> Editor {
        editor_in(&tmp(), tmp().join("art.txt"))
    }

    fn editor_on(name: &str) -> Editor {
        let dir = tmp();
        Editor::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            name,
        )
    }

    fn click_pixel(e: &mut Editor, x: i32, y: i32) {
        let (o, zoom) = e.grid();
        let p = [
            o[0] + (x as f32 + 0.5) * zoom,
            o[1] + (y as f32 + 0.5) * zoom,
        ];
        e.mouse_down(p, false, false);
        e.mouse_up();
    }

    /// Walks a saved page through undo, redo and Save, `edit` making the nth of its edits, each one step.
    pub(super) fn undo_follows_the_save(e: &mut Editor, mut edit: impl FnMut(&mut Editor, usize)) {
        let page = e.sprite.name.clone();
        assert!(!e.unsaved(), "{page}: as opened");
        let mut n = 0;
        let mut one = |e: &mut Editor| {
            edit(e, n);
            n += 1;
            assert!(e.unsaved(), "{page}: edit {n}");
        };
        one(e);
        one(e);
        e.key(Key::Undo);
        assert!(e.unsaved(), "{page}: one edit is left");
        e.key(Key::Undo);
        assert!(!e.unsaved(), "{page}: back as opened");
        e.key(Key::Undo);
        assert!(!e.unsaved(), "{page}: nothing more to undo");
        e.key(Key::Redo);
        assert!(e.unsaved(), "{page}: redone");
        e.key(Key::Undo);
        one(e);
        one(e);
        e.key(Key::Save);
        assert!(!e.unsaved(), "{page}: {:?}", e.status);
        e.key(Key::Undo);
        assert!(e.unsaved(), "{page}: a step before the save");
        e.key(Key::Redo);
        assert!(!e.unsaved(), "{page}: back at the save");
        e.key(Key::Undo);
        one(e);
        e.key(Key::Undo);
        assert!(e.unsaved(), "{page}: the save went with the redo steps");
        e.key(Key::Save);
        for _ in 0..UNDO_DEPTH + 1 {
            one(e);
        }
        for _ in 0..UNDO_DEPTH + 5 {
            e.key(Key::Undo);
        }
        assert!(e.unsaved(), "{page}: the oldest edit has no step left");
        e.key(Key::Save);
        assert!(!e.unsaved(), "{page}: {:?}", e.status);
    }

    #[test]
    fn undo_back_to_the_save_clears_the_mark_on_a_sprite_map_and_data_page() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let dir = tmp().join("undo-saved");
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let store: Box<dyn Store> = if modding {
                Box::new(crate::disk::open(&dir, Vec::new()).unwrap())
            } else {
                Box::new(FsStore {
                    dir: dir.join("sprites"),
                    catalog: dir.join("art.txt"),
                    cards: dir.join("enemies"),
                })
            };
            let mut e = Editor::new(store, "");
            if modding {
                e.set_modding();
            }
            let make = |e: &mut Editor, name: &str| {
                e.act(Action::Ask(Ask::New), false);
                type_in(e, name);
                e.key(Key::Enter);
            };
            make(&mut e, "prop post");
            assert!(e.unsaved(), "a new prop has no save to go back to");
            draw(&mut e, 0);
            e.key(Key::Undo);
            assert!(e.unsaved(), "nor has it after an undo");
            e.key(Key::Save);
            undo_follows_the_save(&mut e, draw);

            draw(&mut e, 0);
            e.act(Action::Cover, false);
            e.key(Key::Undo);
            assert!(e.unsaved(), "undo leaves the prop's text changed");
            e.act(Action::Cover, false);
            draw(&mut e, 0);
            e.key(Key::Undo);
            assert!(!e.unsaved());
            e.act(Action::Depth(1), false);
            draw(&mut e, 0);
            e.key(Key::Undo);
            assert!(e.unsaved(), "undo leaves the stand changed");
            e.key(Key::Save);

            make(&mut e, "map yard");
            undo_follows_the_save(&mut e, |e, n| {
                let m = e.map.as_ref().unwrap();
                let (a, b) = (
                    m.screen([n % 40, n / 40]),
                    m.screen([n % 40 + 1, n / 40 + 1]),
                );
                e.mouse_down([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], false, false);
                e.mouse_up();
            });
            e.act(Action::Randomize, false);
            e.key(Key::Undo);
            assert!(!e.unsaved() && e.said().is_none(), "{:?}", e.said());

            e.switch_to("DATA_TUNING_PLAYER".into());
            undo_follows_the_save(&mut e, |e, n| {
                e.act(Action::DataEdit(0), false);
                e.set_text(&(200 + n).to_string());
                e.key(Key::Enter);
            });
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    /// Draws one pixel no other `n` draws.
    fn draw(e: &mut Editor, n: usize) {
        e.act(Action::Tool(Tool::Pencil), false);
        e.color = [9, 9, 9, 255];
        click_pixel(e, (n % 32) as i32, (n / 32) as i32);
    }

    #[test]
    fn a_sprite_whose_picture_wont_decode_is_never_opened_over() {
        let dir = tmp().join("undecodable");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sprites/BARREL")).unwrap();
        std::fs::write(dir.join("sprites/BARREL/0.png"), b"not a png").unwrap();
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "BARREL");
        assert!(
            e.none_open()
                && e.status
                    .as_ref()
                    .is_some_and(|(t, _)| t.contains("doesn't decode")),
            "{:?}",
            e.status
        );
        e.switch_to("GRASS".into());
        e.switch_to("BARREL".into());
        assert_eq!(
            (
                e.sprite.name.as_str(),
                std::fs::read(dir.join("sprites/BARREL/0.png")).unwrap()
            ),
            ("GRASS", b"not a png".to_vec())
        );
        assert!(
            e.status
                .as_ref()
                .is_some_and(|(t, _)| t.contains("doesn't decode"))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_cards_still_parts_start_blank_and_generate_from_the_walk() {
        let dir = tmp().join("still-parts");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "BARREL");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card ghoul");
        e.key(Key::Enter);
        let stand = e.sprite.frames[0].clone();
        e.switch_to("CARD_GHOUL_HURT".into());
        assert!(
            e.sprite
                .frames
                .iter()
                .all(|f| f.px.iter().all(|p| p[3] == 0)),
            "a new card leaves hurt to the game"
        );
        let (figure, dead) = e.figure_frames().unwrap();
        assert_eq!((figure.len(), dead), (cards::FIGURE_FRAMES, false));
        let derived: Vec<Rgba> = stand
            .px
            .iter()
            .map(|&p| last_harvest_game::hurt_pixel(p))
            .collect();
        assert_eq!(
            figure[6].px, derived,
            "the preview shows the hurt frame the game will draw"
        );
        e.act(Action::Generate, false);
        assert_eq!(e.sprite.frames[0].px, derived);
        e.act(Action::ClearPart, false);
        assert!(
            e.sprite
                .frames
                .iter()
                .all(|f| f.px.iter().all(|p| p[3] == 0))
        );
        e.switch_to("CARD_GHOUL_DEAD".into());
        e.decide(Choice::Discard);
        assert_eq!(e.sprite.name, "CARD_GHOUL_DEAD");
        click_pixel(&mut e, 0, 0);
        e.act(Action::Save, false);
        let bytes = std::fs::read(dir.join("enemies/ghoul.enemy.png")).unwrap();
        let card = last_harvest_pack::card::read("ghoul.enemy.png", &bytes).unwrap();
        assert_eq!(
            card.sheet.len(),
            (32 * 3 * 32 * 6 * 4) as usize,
            "a drawn dead part saves a sixth row"
        );
        assert!(e.figure_frames().unwrap().1);
    }

    #[test]
    fn a_game_figures_still_sprites_generate_from_its_walk() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let mut e = editor_on("SKINNY_HURT");
        assert_eq!(e.built_in_still(), Some(4));
        let front = e.store.load("SKINNY_FRONT").unwrap().frames[0].clone();
        e.act(Action::Generate, false);
        assert_eq!(e.sprite.frames.len(), 3, "one per facing");
        assert_eq!(
            e.sprite.frames[0].px,
            front
                .px
                .iter()
                .map(|&p| last_harvest_game::hurt_pixel(p))
                .collect::<Vec<_>>()
        );
        e.key(Key::Undo);
        assert_ne!(
            e.sprite.frames[0].px,
            front
                .px
                .iter()
                .map(|&p| last_harvest_game::hurt_pixel(p))
                .collect::<Vec<_>>(),
            "Undo puts the drawn ones back"
        );
        assert_eq!(
            editor_on("BARREL_FLASH").built_in_still(),
            None,
            "a barrel has no walk to draw from"
        );
        let mut dead = editor_on("SKINNY_HURT");
        dead.sprite.name = "SKINNY_DEAD".into();
        dead.set_live(vec![Art(1), Art(2), Art(3)]);
        dead.frame = 1;
        assert_eq!(
            dead.lying_figure().and_then(|f| f.dead),
            Some([Art(2); 3]),
            "the frame being edited lies down"
        );
    }

    #[test]
    fn painting_undoes_and_redoes() {
        let mut e = editor();
        e.color = [1, 2, 3, 255];
        let before = e.current().clone();
        click_pixel(&mut e, 0, 0);
        assert_eq!(e.current().get(0, 0), Some([1, 2, 3, 255]));
        assert!(e.dirty);
        e.key(Key::Undo);
        assert_eq!(*e.current(), before);
        e.key(Key::Redo);
        assert_eq!(e.current().get(0, 0), Some([1, 2, 3, 255]));
    }

    /// Drags a shape from one pixel to another, with Shift held at the start or not, and lists the painted pixels.
    fn drag_shape(
        tool: Tool,
        from: (i32, i32),
        to: (i32, i32),
        shift: bool,
    ) -> (Editor, Vec<(i32, i32)>) {
        let mut e = editor();
        e.sprite.frames[0] = Frame::blank(16, 16);
        e.act(Action::Tool(tool), false);
        e.color = [5, 6, 7, 255];
        let px = |e: &Editor, x: i32, y: i32| {
            let (o, zoom) = e.grid();
            [
                o[0] + (x as f32 + 0.5) * zoom,
                o[1] + (y as f32 + 0.5) * zoom,
            ]
        };
        e.mouse_down(px(&e, from.0, from.1), false, shift);
        e.drag(px(&e, 15, 15));
        e.drag(px(&e, to.0, to.1));
        e.mouse_up();
        let painted = (0..16)
            .flat_map(|y| (0..16).map(move |x| (x, y)))
            .filter(|&(x, y)| e.current().get(x, y) == Some([5, 6, 7, 255]))
            .collect();
        (e, painted)
    }

    #[test]
    fn a_box_outlines_or_fills_and_leaves_no_trail_of_its_drag() {
        let (_, outline) = drag_shape(Tool::Rect, (2, 2), (5, 4), false);
        assert_eq!(
            outline.len(),
            10,
            "the 4x3 border, and nothing of the larger box the drag passed through: {outline:?}"
        );
        assert!(!outline.contains(&(3, 3)) && outline.contains(&(5, 4)));
        let (_, filled) = drag_shape(Tool::Rect, (5, 4), (2, 2), true);
        assert_eq!(
            filled.len(),
            12,
            "Shift fills, whichever corner it starts from"
        );
    }

    #[test]
    fn an_oval_is_round_and_symmetric() {
        let (_, ring) = drag_shape(Tool::Ellipse, (0, 0), (8, 8), false);
        let (_, disc) = drag_shape(Tool::Ellipse, (0, 0), (8, 8), true);
        assert!(
            ring.contains(&(4, 0))
                && ring.contains(&(0, 4))
                && ring.contains(&(8, 4))
                && ring.contains(&(4, 8))
        );
        assert!(
            !ring.contains(&(0, 0)) && !ring.contains(&(4, 4)),
            "no corners, and hollow"
        );
        assert!(disc.contains(&(4, 4)) && disc.len() > ring.len());
        assert!(
            ring.iter()
                .all(|&(x, y)| ring.contains(&(8 - x, y)) && ring.contains(&(x, 8 - y)))
        );
    }

    #[test]
    fn a_line_snaps_straight_with_shift_and_undoes_in_one_step() {
        let (_, slant) = drag_shape(Tool::Line, (0, 0), (6, 2), false);
        assert!(slant.contains(&(0, 0)) && slant.contains(&(6, 2)) && slant.len() == 7);
        let (mut e, flat) = drag_shape(Tool::Line, (0, 5), (6, 6), true);
        assert!(
            flat.iter().all(|&(_, y)| y == 5) && flat.len() == 7,
            "{flat:?}"
        );
        e.key(Key::Undo);
        assert!(
            (0..16).all(|x| e.current().get(x, 5) != Some([5, 6, 7, 255])),
            "one undo takes the whole line"
        );
    }

    #[test]
    fn mirror_paints_both_sides() {
        let mut e = editor();
        e.mirror = true;
        e.color = [9, 9, 9, 255];
        click_pixel(&mut e, 1, 3);
        let w = e.current().w as i32;
        assert_eq!(e.current().get(w - 2, 3), Some([9, 9, 9, 255]));
    }

    #[test]
    fn clear_color_clears_it_in_every_frame_in_one_undo() {
        let mut e = editor();
        e.color = [9, 9, 9, 255];
        click_pixel(&mut e, 1, 3);
        click_pixel(&mut e, 5, 7);
        e.color = [4, 4, 4, 255];
        click_pixel(&mut e, 2, 2);
        e.sprite.frames.push(e.sprite.frames[0].clone());
        e.color = [9, 9, 9, 255];
        e.act(Action::ClearColor, false);
        for f in &e.sprite.frames {
            assert_eq!((f.get(1, 3), f.get(5, 7)), (Some(CLEAR), Some(CLEAR)));
            assert_eq!(f.get(2, 2), Some([4, 4, 4, 255]), "other colors stay");
        }
        e.key(Key::Undo);
        assert!(
            e.sprite
                .frames
                .iter()
                .all(|f| f.get(1, 3) == Some([9, 9, 9, 255]))
        );
    }

    #[test]
    fn a_lospec_palette_replaces_the_games_until_cleared() {
        let mut e = editor();
        assert_eq!(e.palette, sprite::palette(), "the game's palette to start");
        e.act(Action::Ask(Ask::Palette), false);
        e.set_text("Endesga 32!");
        assert_eq!(
            e.ask.as_ref().map(|(_, n)| n.as_str()),
            Some("endesga-32"),
            "typed as Lospec writes its names"
        );
        e.use_palette("tiny", "be4a2f\nd77643\n");
        assert_eq!(
            (e.palette.len(), e.palette_label()),
            (2, "tiny".to_string())
        );
        e.use_palette("broken", "nope");
        assert_eq!(
            e.palette.len(),
            2,
            "a file that isn't a palette leaves the one in use"
        );
        e.ask = Some((Ask::Palette, String::new()));
        e.key(Key::Enter);
        assert_eq!(
            (e.palette.clone(), e.palette_label()),
            (sprite::palette(), "Game palette".to_string()),
            "blank goes back to the game's"
        );
    }

    #[test]
    fn a_new_coats_darker_shades_keep_to_the_palette() {
        let mut e = editor();
        e.sprite.paint = last_harvest_game::paint::parse("paint 917662 726650 4E4637").unwrap();
        e.color = [0xAD, 0x64, 0x4B, 255];
        e.act(Action::AddCoat, false);
        let coat = &e.sprite.paint.coats[0];
        assert_eq!(coat.len(), 3);
        assert!(
            coat.iter()
                .all(|c| e.palette.contains(&[c[0], c[1], c[2], 255])),
            "{coat:?}"
        );
    }

    #[test]
    fn coats_repaint_the_previews_and_save() {
        let mut e = editor();
        e.color = [200, 100, 50, 255];
        click_pixel(&mut e, 1, 3);
        e.act(Action::AddCoat, false);
        assert!(
            e.sprite.paint.coats.is_empty(),
            "no coat before a paint color"
        );
        e.act(Action::PaintColor, false);
        e.color = [20, 40, 160, 255];
        e.act(Action::Coats, false);
        e.act(Action::AddCoat, false);
        assert!(
            !e.on_canvas([CANVAS.x + 100.0, CANVAS.y + 100.0]),
            "the page covers the pixels"
        );
        assert_eq!(
            e.current().get(1, 3),
            Some([200, 100, 50, 255]),
            "the drawing keeps its colors"
        );
        let surfaces = e.surfaces();
        let at = e.coats_at.unwrap();
        assert_eq!(
            (
                surfaces[0].get(1, 3),
                surfaces[at].get(1, 3),
                surfaces[at + 1].get(1, 3)
            ),
            (
                Some([20, 40, 160, 255]),
                Some([200, 100, 50, 255]),
                Some([20, 40, 160, 255])
            ),
            "the previews show the coat picked; the page's rows each one"
        );
        e.color = [0, 255, 0, 255];
        e.act(Action::Shade(0, 0), false);
        assert_eq!(e.sprite.paint.coats[0], [[0, 255, 0]]);
        for _ in 1..last_harvest_game::paint::MAX_COATS {
            e.act(Action::AddCoat, false);
        }
        for b in e.buttons() {
            assert!(
                CANVAS.contains([b.rect.x, b.rect.y + b.rect.h - 1.0])
                    || !matches!(
                        b.action,
                        Action::Coat(_) | Action::Shade(..) | Action::DropCoat(_)
                    ),
                "{:?}",
                b.action
            );
        }
        let back = Sprite::from_files(&e.sprite.name, &e.sprite.files()).unwrap();
        assert_eq!(back.paint, e.sprite.paint);
        e.act(Action::Coat(None), false);
        assert_eq!(
            e.surfaces()[0].get(1, 3),
            Some([200, 100, 50, 255]),
            "As drawn shows the drawing"
        );
        e.color = [200, 100, 50, 255];
        e.act(Action::PaintColor, false);
        assert!(
            e.sprite.paint.colors.is_empty() && e.sprite.paint.text().is_empty(),
            "no paint color, no coats saved"
        );
    }

    #[test]
    fn a_color_cleared_in_3d_stays_in_2d_and_saves() {
        let mut e = editor();
        e.color = [9, 9, 9, 255];
        click_pixel(&mut e, 1, 3);
        e.act(Action::ClearIn3d, false);
        assert_eq!(
            e.current().get(1, 3),
            Some([9, 9, 9, 255]),
            "the 2D frame keeps it"
        );
        let surfaces = e.surfaces();
        let (k, n) = e.solids_at.unwrap();
        assert_eq!(
            (surfaces.len(), surfaces[k].get(1, 3)),
            (k + n, Some(CLEAR)),
            "the 3D copy leaves it out"
        );
        let files = e.sprite.files();
        let back = Sprite::from_files(&e.sprite.name, &files).unwrap();
        assert_eq!(back.clear_in_3d, vec![[9, 9, 9, 255]]);
        e.act(Action::ClearIn3d, false);
        assert!(
            e.sprite.clear_in_3d.is_empty() && e.surfaces().len() == n,
            "pressing again puts it back"
        );
    }

    pub(super) fn type_in(e: &mut Editor, text: &str) {
        text.chars().for_each(|ch| e.key(Key::Char(ch)));
    }

    /// Fails if any two of the editor's buttons overlap or one leaves the pane.
    pub(super) fn buttons_fit(e: &Editor) {
        let b = e.buttons();
        for x in &b {
            assert!(
                x.rect.x >= 0.0
                    && x.rect.y >= 0.0
                    && x.rect.x + x.rect.w <= 1024.0
                    && x.rect.y + x.rect.h <= 768.0,
                "{:?}",
                x.action
            );
            for y in &b {
                let apart = x.rect.x + x.rect.w <= y.rect.x
                    || y.rect.x + y.rect.w <= x.rect.x
                    || x.rect.y + x.rect.h <= y.rect.y
                    || y.rect.y + y.rect.h <= x.rect.y;
                assert!(
                    std::ptr::eq(x, y) || apart,
                    "{:?} overlaps {:?}",
                    x.action,
                    y.action
                );
            }
        }
    }

    #[test]
    fn a_new_card_lists_as_nine_parts_that_save_into_one_png() {
        let dir = tmp().join("cards");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "BARREL");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card ghoul");
        e.key(Key::Enter);
        assert!(
            dir.join("enemies/ghoul.enemy.png").exists(),
            "New writes the card from the template"
        );
        assert_eq!(e.sprite.name, "CARD_GHOUL_FRONT");
        let parts: Vec<&str> = e
            .names
            .iter()
            .map(|(n, _)| n.as_str())
            .filter(|n| n.starts_with("CARD_"))
            .collect();
        assert_eq!(
            parts,
            [
                "CARD_GHOUL_FRONT",
                "CARD_GHOUL_SIDE",
                "CARD_GHOUL_BACK",
                "CARD_GHOUL_FLASH",
                "CARD_GHOUL_HURT",
                "CARD_GHOUL_DEAD",
                "CARD_GHOUL_ATKFRONT",
                "CARD_GHOUL_ATKSIDE",
                "CARD_GHOUL_ATKBACK"
            ]
        );
        assert_eq!(e.sprite.frames.len(), 3);
        assert!(
            e.sprite
                .frames
                .iter()
                .all(|f| (f.w, f.h) == (32, 32) && f.px.iter().any(|p| p[3] > 0)),
            "it starts from a figure"
        );
        assert_ne!(
            e.sprite.frames[0].px, e.sprite.frames[1].px,
            "whose legs take turns"
        );
        assert_eq!(e.stand(), Stand::Figure { lift: 0.0 });
        e.act(Action::AddFrame, false);
        assert_eq!(
            e.sprite.frames.len(),
            4,
            "a walking part takes another frame"
        );
        e.act(Action::Save, false);
        e.act(Action::Compare, false);
        assert_eq!(
            e.family.len(),
            6,
            "Compare lays out the first of the card's parts like a built-in zombie's"
        );
        e.act(Action::Compare, false);
        e.switch_to("CARD_GHOUL_SIDE".into());
        click_pixel(&mut e, 0, 0);
        e.act(Action::Stats, false);
        buttons_fit(&e);
        let kinds = |e: &Editor| {
            e.mix
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .kinds
                .iter()
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(kinds(&e), ["big", "kid", "ghoul", "skinny"]);
        let skinny_total = |e: &Editor| {
            e.mix
                .as_ref()
                .unwrap()
                .as_ref()
                .unwrap()
                .shares
                .iter()
                .map(|s| s[3])
                .sum::<f32>()
        };
        assert_eq!(
            skinny_total(&e),
            0.0,
            "a new card's chance of 1 leaves skinnies none"
        );
        for _ in 0..70 {
            e.act(Action::StatStep(7, -1), false);
        }
        assert!(
            skinny_total(&e) > 0.0,
            "and lowering it gives them some back, unsaved"
        );
        e.draw(&mut Canvas::default());
        e.act(Action::StatStep(0, 1), false);
        e.act(Action::StatStep(1, 1), true);
        e.act(Action::StatStep(9, 1), false);
        assert_eq!(
            last_harvest_game::card_fields(e.sprite.card.as_deref().unwrap())
                .unwrap()
                .numbers[9],
            ("charge", 1.1)
        );
        e.act(Action::StatStep(10, 1), true);
        e.act(Action::StatStep(11, 1), false);
        let f = last_harvest_game::card_fields(e.sprite.card.as_deref().unwrap()).unwrap();
        assert_eq!(
            (f.numbers[10], f.numbers[11]),
            (("ranged", 50.0), ("burrow", 1.0))
        );
        assert!(
            e.sprite
                .card
                .as_deref()
                .unwrap()
                .contains("ranged      50\nburrow      1\n"),
            "each a line of the card's text"
        );
        let now = |e: &Editor| {
            let f = last_harvest_game::card_fields(e.sprite.card.as_deref().unwrap()).unwrap();
            (f.numbers[13].1, f.numbers[14].1, f.shot)
        };
        assert_eq!(now(&e), (0.0, 0.0, "spit".into()));
        for i in [13, 14] {
            e.act(Action::StatStep(i, 1), false);
        }
        e.act(Action::Shot(1), false);
        assert_eq!(
            now(&e),
            (20.0, 0.5, "mound".into()),
            "each starts at its least"
        );
        for i in [13, 14] {
            e.act(Action::StatStep(i, -1), false);
        }
        e.act(Action::Shot(-1), false);
        assert_eq!(
            now(&e),
            (0.0, 0.0, "spit".into()),
            "and steps back to the game's"
        );
        assert!(!e.sprite.card.as_deref().unwrap().contains("shot  "));
        e.act(Action::Blood(1), false);
        e.act(Action::Blood(1), false);
        let [r, g, b, _] = sprite::palette()[1];
        assert_eq!(
            last_harvest_game::card_fields(e.sprite.card.as_deref().unwrap())
                .unwrap()
                .blood,
            Some([r, g, b]),
            "> steps through the palette"
        );
        e.act(Action::Blood(-1), false);
        e.act(Action::Blood(-1), false);
        assert!(
            !e.sprite.card.as_deref().unwrap().contains("blood"),
            "past the first color is the game's own, and no line"
        );
        e.act(Action::Blood(-1), false);
        let [r, g, b, _] = *sprite::palette().last().unwrap();
        assert!(
            e.sprite
                .card
                .as_deref()
                .unwrap()
                .contains(&format!("blood       {r:02X}{g:02X}{b:02X}\n")),
            "< wraps to the last color"
        );
        buttons_fit(&e);
        e.act(Action::Flag(0), false);
        e.act(Action::EditName, false);
        for _ in 0..5 {
            e.key(Key::Backspace);
        }
        assert!(e.wants_text() && e.free_text());
        type_in(&mut e, "Bog Ghoul");
        e.act(Action::EditAbout, false);
        assert_eq!(
            e.text(),
            Some(""),
            "About keeps the name typed so far and starts on an empty about"
        );
        type_in(&mut e, "Wet, slow and #hungry");
        assert_eq!(
            e.text(),
            Some("Wet, slow and hungry"),
            "a # would start a comment"
        );
        e.set_text(&format!("Wet\u{2014}slow {}", "z".repeat(100)));
        assert!(
            e.text().is_some_and(
                |t| t.starts_with("Wetslow") && t.len() == last_harvest_game::ABOUT_MAX
            ),
            "only the font's characters, up to the limit"
        );
        e.set_text("Wet and slow, but it never gives up.");
        e.draw(&mut Canvas::default());
        e.key(Key::Enter);
        e.act(Action::Save, false);
        assert!(!e.unsaved(), "{:?}", e.status);
        let saved = last_harvest_pack::card::read(
            "ghoul.enemy.png",
            &std::fs::read(dir.join("enemies/ghoul.enemy.png")).unwrap(),
        )
        .unwrap();
        let f = last_harvest_game::card_fields(&saved.text).unwrap();
        assert_eq!(
            (f.id.as_str(), f.name.base(), f.about.base()),
            ("ghoul", "Bog Ghoul", "Wet and slow, but it never gives up.")
        );
        assert_eq!(
            (f.numbers[0].1, f.numbers[1].1, f.flags[0].1),
            (15.0, 30.0, true),
            "health 10 + 5, speed 20 + 10, heavy"
        );
        assert_eq!(
            (f.numbers[10].1, f.numbers[11].1),
            (50.0, 1.0),
            "it spits and burrows once saved"
        );
        assert_eq!(f.blood, Some([r, g, b]), "and bleeds its own color");
        assert_eq!(saved.frame, [32, 32]);
        let side = Editor::new(Box::new(store()), "CARD_GHOUL_SIDE");
        assert_eq!(
            side.sprite.frames[0].get(0, 0),
            Some(e.color),
            "the pixel landed in the side row"
        );
        let front = Editor::new(Box::new(store()), "CARD_GHOUL_FRONT");
        assert_eq!(
            front.sprite.frames[0].get(0, 0),
            Some([0, 0, 0, 0]),
            "and nowhere else"
        );
        assert_eq!(sprite::section("CARD_GHOUL_HURT"), sprite::CARD_SECTION);
    }

    #[test]
    fn what_the_steam_folder_holds_lists_with_the_rest_and_saves_back_there() {
        let dir = tmp().join("steam-folder");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        for (typed, folder, file, part) in [
            ("card paid", "enemies", "paid.enemy.png", "CARD_PAID_FRONT"),
            (
                "player card paid",
                "players",
                "paid.player.png",
                "PLAYER_CARD_PAID_FRONT",
            ),
            ("prop paid", "props", "paid.prop.png", "PROP_PAID"),
        ] {
            let mut e = Editor::new(Box::new(store()), "");
            e.act(Action::Ask(Ask::New), false);
            type_in(&mut e, typed);
            e.key(Key::Enter);
            e.act(Action::Save, false);
            let (own, paid) = (dir.join(folder).join(file), dir.join("steam").join(folder));
            std::fs::create_dir_all(&paid).unwrap();
            let paid = paid.join(file);
            std::fs::rename(&own, &paid).unwrap();
            let was = std::fs::read(&paid).unwrap();

            let mut e = Editor::new(Box::new(store()), part);
            assert!(e.names.iter().any(|(n, _)| n == part), "{part} lists");
            click_pixel(&mut e, 1, 1);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "{part}");
            assert!(!own.exists(), "{part} stays out of the free game's folder");
            assert_ne!(std::fs::read(&paid).unwrap(), was, "{part} saved");
        }
    }

    #[test]
    fn a_prop_lists_by_what_draws_it_and_without_its_prefix() {
        let dir = tmp().join("prop-homes");
        let _ = std::fs::remove_dir_all(&dir);
        for f in ["props", "steam/props", "steam/add"] {
            std::fs::create_dir_all(dir.join(f)).unwrap();
        }
        for (folder, id) in [
            ("props", "barrel"),
            ("props", "skiff"),
            ("steam/props", "reed"),
        ] {
            let named = last_harvest_pack::prop::write(&format!("[{id}]"), 8, 8, &[255; 256]);
            std::fs::write(
                dir.join(folder).join(format!("{id}.prop.png")),
                named.unwrap(),
            )
            .unwrap();
        }
        std::fs::write(
            dir.join("steam/add/ground.txt"),
            "[~]\nart PROP_REED\ncell field\n",
        )
        .unwrap();
        let e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "PROP_SKIFF",
        );
        for (name, home, shown) in [
            ("PROP_SKIFF", sprite::section("GAS_STATION"), "SKIFF"),
            ("PROP_REED", sprite::section("DIRT"), "REED"),
            ("PROP_BARREL", sprite::PROP_SECTION, "PROP_BARREL"),
        ] {
            assert_eq!((e.section(name), e.shown_name(name)), (home, shown));
        }
        let mut e = e;
        for card in ["CARD_GHOUL_FRONT", "CARD_BIG_FRONT", "PLAYER_CARD_JO_FRONT"] {
            e.names.push((card.into(), true));
        }
        let mut names = std::mem::take(&mut e.names);
        e.group(&mut names);
        e.names = names;
        assert_eq!(e.section("CARD_GHOUL_FRONT"), e.section("SKINNY_FRONT"));
        assert_eq!(e.section("PLAYER_CARD_JO_FRONT"), e.section("PLAYER_FRONT"));
        assert_eq!(e.label("CARD_GHOUL_FRONT"), "GHOUL_FRONT");
        assert_eq!(e.label("CARD_BIG_FRONT"), "CARD_BIG_FRONT");
        let mut heads: Vec<_> = e.names.iter().map(|(n, _)| e.section(n)).collect();
        heads.dedup();
        let count = heads.len();
        heads.sort();
        heads.dedup();
        assert_eq!(heads.len(), count, "each heading shows once");
        for (_, home) in sprite::PROP_USES {
            assert!(
                heads.contains(&home),
                "{home} is a heading of the catalog's"
            );
        }
    }

    #[test]
    fn a_long_button_label_shrinks_to_fit() {
        assert_eq!(label_size("Dirt", 74.0, 18.0), 18.0);
        let size = label_size("Swamp water", 74.0, 18.0);
        assert!(size < 18.0 && last_harvest_game::text_width("Swamp water", size) <= 74.0);
    }

    #[test]
    fn a_map_opens_on_the_ground_only_the_store_builds_carry() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let dir = tmp().join("steam-ground");
        let _ = std::fs::remove_dir_all(&dir);
        for f in ["maps", "steam/add"] {
            std::fs::create_dir_all(dir.join(f)).unwrap();
        }
        let mut wet = last_harvest_game::MapSource::new("Wet", [40, 40]);
        wet.ground[5] = b'~';
        std::fs::write(dir.join("maps/wet.map.txt"), wet.to_text()).unwrap();
        let ground = "[~]\nname Mire\nart PROP_NOT_HERE\nslow 0.5\n";
        std::fs::write(dir.join("steam/add/ground.txt"), ground).unwrap();
        let store = FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let e = Editor::new(Box::new(store), "MAP_WET");
        assert!(e.map.is_some(), "{:?}", e.status);
        last_harvest_game::set_map_ground(last_harvest_game::built_in_table("ground.txt").unwrap())
            .unwrap();
    }

    #[test]
    fn a_card_walks_its_parts_in_step_and_holds_its_stills_to_three() {
        let dir = tmp().join("walk");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card long");
        e.key(Key::Enter);
        e.act(Action::AddFrame, false);
        e.act(Action::AddFrame, false);
        e.act(Action::Save, false);
        let side = Editor::new(Box::new(store()), "CARD_LONG_SIDE");
        assert_eq!(
            side.sprite.frames.len(),
            5,
            "the other walking parts follow"
        );
        assert!(
            side.sprite.card.as_deref().unwrap().contains("walk"),
            "and the text says how long the walk is"
        );
        let saved = last_harvest_pack::card::read(
            "x",
            &std::fs::read(dir.join("enemies/long.enemy.png")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            saved.frame,
            [32, 32],
            "a five-wide sheet still has 32-pixel frames"
        );
        let mut hurt = Editor::new(Box::new(store()), "CARD_LONG_HURT");
        hurt.act(Action::AddFrame, false);
        hurt.act(Action::DeleteFrame, false);
        assert_eq!(
            hurt.sprite.frames.len(),
            3,
            "a still part keeps one frame per facing"
        );
        let mut front = Editor::new(Box::new(store()), "CARD_LONG_FRONT");
        for _ in 0..10 {
            front.act(Action::DeleteFrame, false);
        }
        assert_eq!(
            front.sprite.frames.len(),
            1,
            "a walk keeps at least one frame"
        );
    }

    #[test]
    fn a_players_walk_plays_its_steps_in_the_games_time() {
        let mut e = editor_on("PLAYER_FRONT");
        let steps = e.sprite.frames.len();
        assert_eq!(e.fps, last_harvest_game::step_fps(steps));
        e.act(Action::AddFrame, false);
        assert_eq!(e.fps, last_harvest_game::step_fps(steps + 1));
        e.act(Action::Play, false);
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..2 * steps {
            e.tick(1.0 / e.fps);
            seen.insert(e.frame);
        }
        assert!(seen.into_iter().eq(1..=steps), "never the standing frame");
        e.act(Action::Play, false);
        e.act(Action::DeleteFrame, false);
        assert_eq!(e.fps, last_harvest_game::step_fps(steps));
    }

    #[test]
    fn stills_keep_their_frame_counts() {
        let mut e = editor_on("PLAYER_HURT");
        e.act(Action::AddFrame, false);
        assert_eq!(e.sprite.frames.len(), 3);
        let mut e = editor_on("PLAYER_FLASH");
        let n = e.sprite.frames.len();
        e.act(Action::AddFrame, false);
        assert_eq!(e.sprite.frames.len(), n + 1, "it may match the walk's");
        let mut e = editor_on("KID_FLASH");
        e.act(Action::DeleteFrame, false);
        assert_eq!(e.sprite.frames.len(), 3);
        let mut e = editor_on("KID_FRONT");
        let n = e.sprite.frames.len();
        e.act(Action::AddFrame, false);
        assert_eq!(e.sprite.frames.len(), n + 1, "a zombie's walk can grow");
        let mut e = editor_on("BARREL");
        e.act(Action::AddFrame, false);
        assert_eq!(e.sprite.frames.len(), 2, "other sprites are free");
    }

    #[test]
    fn a_player_card_sets_its_starting_weapons() {
        let dir = tmp().join("player");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "player card jo");
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "PLAYER_CARD_JO_FRONT");
        assert_eq!(sprite::section(&e.sprite.name), sprite::PLAYER_SECTION);
        e.act(Action::Stats, false);
        buttons_fit(&e);
        assert!(e.mix.is_none(), "no spawn mix for a player");
        let crows = last_harvest_game::weapons()
            .iter()
            .position(|(id, _)| id == "crows")
            .unwrap();
        e.act(Action::StartWeapon(1, crows), false);
        e.act(Action::StartWeapon(2, crows), false);
        e.act(Action::StartDefault(2), false);
        e.act(Action::EditAbout, false);
        type_in(&mut e, "Up with the sun.");
        e.act(Action::EditAbout, false);
        e.act(Action::EditAbout, false);
        assert_eq!(
            e.text(),
            Some("Up with the sun."),
            "About again types over what's saved"
        );
        e.set_text("  ");
        e.key(Key::Enter);
        assert_eq!(
            last_harvest_game::player_fields(e.sprite.card.as_deref().unwrap())
                .unwrap()
                .about,
            "",
            "an empty about takes the line out"
        );
        e.act(Action::EditAbout, false);
        type_in(&mut e, "Up with the sun.");
        e.key(Key::Enter);
        e.act(Action::PlayerBase(0, 1), false);
        e.act(Action::PlayerBase(1, 1), false);
        e.act(Action::PlayerBase(1, -1), false);
        e.draw(&mut Canvas::default());
        e.act(Action::Save, false);
        let path = dir.join("players/jo.player.png");
        let saved = last_harvest_pack::card::read_as(
            sprite::CardKind::Player,
            "jo",
            &std::fs::read(path).unwrap(),
        )
        .unwrap();
        let f = last_harvest_game::player_fields(&saved.text).unwrap();
        assert_eq!(f.about, "Up with the sun.");
        assert_eq!(
            f.base,
            [
                Some(last_harvest_game::tuning::tuning().player_hp + 5.0),
                None,
                None
            ],
            "back at the game's own, a number leaves the card"
        );
        assert_eq!(
            f.start,
            [
                None,
                Some(vec!["pistol".into(), "knife".into(), "crows".into()]),
                None
            ],
            "Normal adds crows to the game's pistol and knife; Hard went back to the default"
        );
        let e = Editor::new(Box::new(store()), "");
        assert!(e.names.iter().any(|(n, _)| n == "PLAYER_CARD_JO_HURT"));
    }

    #[test]
    fn a_player_cards_walk_grows_and_its_shooting_frames_follow_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(format!("player-walk-{modding}"));
            let _ = std::fs::remove_dir_all(&dir);
            let store = FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            };
            let mut e = Editor::new(Box::new(store), "");
            e.modding = modding;
            let saved = || {
                let bytes = std::fs::read(dir.join("players/jo.player.png")).unwrap();
                last_harvest_pack::card::read_as(sprite::CardKind::Player, "jo", &bytes).unwrap()
            };
            let sheet = || last_harvest_game::player_sheet(&saved().text);
            e.act(Action::Ask(Ask::New), false);
            type_in(&mut e, "player card jo");
            e.key(Key::Enter);
            assert_eq!(sheet(), Ok((3, false)));
            assert!(!saved().text.contains("walk"), "three frames need no line");
            for _ in 0..20 {
                e.act(Action::AddFrame, false);
            }
            assert_eq!(e.sprite.frames.len(), last_harvest_game::MAX_PLAYER_WALK);
            for _ in 9..last_harvest_game::MAX_PLAYER_WALK {
                e.act(Action::DeleteFrame, false);
            }
            assert_eq!(e.fps, last_harvest_game::step_fps(9));
            e.act(Action::Save, false);
            assert_eq!(sheet(), Ok((9, false)));

            e.switch_to("PLAYER_CARD_JO_SHOOTSIDE".into());
            assert_eq!(e.sprite.frames.len(), 9, "as many as the walk");
            assert_eq!(e.fps, last_harvest_game::step_fps(9));
            buttons_fit(&e);
            e.draw(&mut Canvas::default());
            e.sprite.frames[4].px[0] = [90, 60, 40, 255];
            e.dirty = true;
            e.act(Action::Save, false);
            assert_eq!(sheet(), Ok((9, true)), "{:?}", e.status);

            e.switch_to("PLAYER_CARD_JO_BACK".into());
            assert_eq!(e.sprite.frames.len(), 9);
            e.act(Action::DeleteFrame, false);
            e.act(Action::Save, false);
            assert_eq!(sheet(), Ok((8, true)));
            e.switch_to("PLAYER_CARD_JO_SHOOTSIDE".into());
            assert_eq!(e.sprite.frames.len(), 8, "the shooting frames follow");
            let blank = Frame::blank(e.sprite.frames[0].w, e.sprite.frames[0].h);
            e.sprite.frames.fill(blank);
            e.dirty = true;
            e.act(Action::Save, false);
            assert_eq!(sheet(), Ok((8, false)), "all clear, there are none");
        }
    }

    #[test]
    fn a_player_card_can_start_with_a_weapon_the_mods_own_data_adds() {
        let dir = tmp().join("player-mod-weapon");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let built_in = last_harvest_game::built_in_table("powerups.txt").unwrap();
        std::fs::write(
            dir.join("powerups.txt"),
            format!("{built_in}\n[urumi]\nname      Urumi\nkind      weapon\ndoes      blade\n"),
        )
        .unwrap();
        let store = FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store), "");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "player card kd");
        e.key(Key::Enter);
        e.act(Action::Stats, false);
        buttons_fit(&e);
        let urumi = e
            .weapon_labels()
            .iter()
            .position(|(id, _)| id == "urumi")
            .expect("the mod's weapon is offered");
        e.act(Action::StartWeapon(1, urumi), false);
        assert!(
            e.player_starts()[1]
                .as_ref()
                .is_some_and(|s| s.contains(&"urumi".to_string()))
        );
    }

    #[test]
    fn copy_on_a_data_page_adds_a_section_under_a_new_id() {
        let dir = tmp().join("data-copy");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_POWERUPS_SCYTHE".into());
        buttons_fit(&e);
        let text = |e: &Editor| e.data.as_ref().unwrap().table.text.clone();
        let start = text(&e);
        let scythe = e.data.as_ref().unwrap().table.entries("scythe");
        for bad in ["", "scythe", "Urumi", "bad-id"] {
            assert_eq!(e.remote("POST", "/press", b"Copy").0, 200);
            assert_eq!(e.remote("POST", "/text", bad.as_bytes()).0, 200);
            e.status = None;
            e.remote("POST", "/key/enter", b"");
            assert!(
                e.ask.is_some() && text(&e) == start && e.sprite.name == "DATA_POWERUPS_SCYTHE",
                "{bad:?} is refused"
            );
            assert!(e.status.is_some(), "{bad:?} says why");
            e.key(Key::Escape);
        }
        e.remote("POST", "/press", b"Copy");
        e.remote("POST", "/text", b"urumi");
        e.remote("POST", "/key/enter", b"");
        assert_eq!(e.sprite.name, "DATA_POWERUPS_URUMI");
        let d = e.data.as_ref().unwrap();
        assert!(d.dirty && d.weapon.is_some() && d.section == "urumi" && e.unsaved());
        assert!(
            d.table.text.starts_with(start.trim_end())
                && d.table.sections().iter().filter(|s| *s == "urumi").count() == 1
        );
        let keys = |es: Vec<crate::table::Entry>| {
            es.into_iter().map(|e| (e.key, e.value)).collect::<Vec<_>>()
        };
        let mut kept = keys(scythe.clone());
        kept.extend(
            [("icon", "ICON_SCYTHE"), ("does", "scythe")]
                .map(|(k, v)| (k.to_string(), v.to_string())),
        );
        assert_eq!(
            keys(d.table.entries("urumi")),
            kept,
            "lines that default to the id keep the scythe's"
        );
        e.key(Key::Undo);
        assert_eq!(
            (text(&e), e.sprite.name.as_str()),
            (start.clone(), "DATA_POWERUPS_SCYTHE"),
            "one step undoes the copy"
        );
        e.key(Key::Redo);
        assert_eq!(e.sprite.name, "DATA_POWERUPS_URUMI");
        assert!(
            !e.weapon_labels().iter().any(|(id, _)| id == "urumi"),
            "not until it's saved"
        );
        e.act(Action::Save, false);
        assert!(!e.unsaved(), "{:?}", e.status);
        assert!(e.weapon_labels().iter().any(|(id, _)| id == "urumi"));
        assert!(e.names.iter().any(|(n, _)| n == "DATA_POWERUPS_URUMI"));
    }

    #[test]
    fn a_new_sprite_made_from_a_cards_stats_page_closes_it() {
        let dir = tmp().join("stats-to-prop");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card ghoul");
        e.key(Key::Enter);
        e.act(Action::Stats, false);
        assert!(e.stats);
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "prop urumi");
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "PROP_URUMI");
        assert!(!e.stats, "a prop has no stats page");
    }

    #[test]
    fn a_long_weapon_list_keeps_each_difficultys_toggles_in_its_block() {
        let dir = tmp().join("player-many-weapons");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut table = last_harvest_game::built_in_table("powerups.txt")
            .unwrap()
            .to_string();
        for i in 0..9 {
            table +=
                &format!("\n[blade{i}]\nname      Blade {i}\nkind      weapon\ndoes      blade\n");
        }
        std::fs::write(dir.join("powerups.txt"), table).unwrap();
        let store = FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store), "");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "player card kd");
        e.key(Key::Enter);
        e.act(Action::Stats, false);
        buttons_fit(&e);
        let count = e.weapon_labels().len();
        assert!(count > START_ACROSS * START_ROWS, "{count} weapons");
        let toggles: Vec<_> = e
            .buttons()
            .into_iter()
            .filter_map(|b| match b.action {
                Action::StartWeapon(d, _) => Some((d, b.rect)),
                _ => None,
            })
            .collect();
        assert_eq!(toggles.len(), 3 * count);
        for (d, r) in toggles {
            let top = START_TOP + d as f32 * START_BLOCK;
            assert!(
                r.y >= top
                    && r.y + r.h <= top + START_BLOCK
                    && r.x >= CANVAS.x
                    && r.x + r.w <= CANVAS.x + CANVAS.w,
                "{r:?}"
            );
        }
    }

    fn coarsest(e: &mut Editor) {
        while e.sprite.detail != Detail::HALF {
            e.act(Action::Detail(-1), false);
        }
    }

    #[test]
    fn a_figures_detail_redraws_its_frames_at_the_same_game_size_and_undoes() {
        let dir = tmp().join("detail");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "PLAYER_SIDE");
        coarsest(&mut e);
        let plain = e.sprite.frames.clone();
        e.sprite.worn = vec![Worn::At([3, 10])];
        assert!(e.takes_detail());
        buttons_fit(&e);
        e.draw(&mut Canvas::default());
        e.act(Action::Detail(1), false);
        assert_eq!(e.sprite.detail, Detail::PLAIN);
        assert_eq!(
            (e.sprite.frames[0].w, e.sprite.frames[0].h),
            (plain[0].w * 2, plain[0].h * 2)
        );
        assert_eq!(
            e.sprite.frames[0].get(7, 21),
            plain[0].get(3, 10),
            "each pixel is a 2x2 block"
        );
        assert_eq!(
            e.sprite.worn,
            [Worn::At([6, 20])],
            "the grenade stays on the same spot"
        );
        e.act(Action::Width(1), false);
        assert_eq!(e.sprite.frames[0].w, plain[0].w * 2 + 1);
        e.key(Key::Undo);
        e.act(Action::Save, false);
        assert_eq!(
            std::fs::read_to_string(dir.join("sprites/PLAYER_SIDE/detail.txt")).unwrap(),
            "1\n"
        );
        let again = Editor::new(Box::new(store()), "PLAYER_SIDE");
        assert_eq!(
            (again.sprite.detail, again.sprite.frames[0].w),
            (Detail::PLAIN, plain[0].w * 2)
        );
        e.key(Key::Undo);
        assert_eq!(
            (e.sprite.detail, &e.sprite.frames),
            (Detail::HALF, &plain),
            "undo takes the detail back too"
        );
        e.act(Action::Detail(-1), false);
        assert_eq!(e.sprite.detail, Detail::HALF, "the least");
        e.act(Action::Save, false);
        assert_eq!(
            std::fs::read_to_string(dir.join("sprites/PLAYER_SIDE/detail.txt")).unwrap(),
            "0.5\n"
        );
        e.view = Some(0);
        assert!(
            !e.takes_detail()
                && !e
                    .buttons()
                    .iter()
                    .any(|b| matches!(b.action, Action::Detail(_))),
            "only with the frames on show"
        );
    }

    #[test]
    fn a_cards_detail_redraws_the_whole_card_when_one_part_saves() {
        let dir = tmp().join("detail-card");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card ghost");
        e.key(Key::Enter);
        e.act(Action::Save, false);
        assert_eq!(e.sprite.detail, Detail::PLAIN, "a new card's");
        e.act(Action::Detail(1), false);
        e.act(Action::Detail(1), false);
        let most = Detail::parse("2").unwrap();
        assert_eq!(e.sprite.detail, most, "a card's sheet has room for no more");
        buttons_fit(&e);
        e.act(Action::Save, false);
        let saved = last_harvest_pack::card::read_as(
            sprite::CardKind::Enemy,
            "ghost",
            &std::fs::read(dir.join("enemies/ghost.enemy.png")).unwrap(),
        )
        .unwrap();
        assert_eq!((saved.detail, saved.frame), (most, [64, 64]));
        e.switch_to("CARD_GHOST_HURT".into());
        assert_eq!(
            (e.sprite.detail, e.sprite.frames[0].w),
            (most, 64),
            "every part is redrawn at the card's detail"
        );
        e.act(Action::Width(1), false);
        assert_eq!(
            e.sprite.frames[0].w, 65,
            "a detailed card's frames reach past 64 pixels"
        );
    }

    #[test]
    fn the_farmer_places_its_grenade_on_every_frame_then_one_frame_hides_it_and_undoes() {
        let dir = tmp().join("grenade");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "PLAYER_FRONT");
        assert_eq!(
            e.grenade_at().map(|g| g.1),
            Some(true),
            "the game picks until one is placed"
        );
        e.key(Key::Char('w'));
        assert_eq!(e.tool, Tool::Grenade);
        buttons_fit(&e);
        e.draw(&mut Canvas::default());
        let at = |x, y| Worn::At([x, y]);
        click_pixel(&mut e, 10, 10);
        assert_eq!(e.sprite.worn, [at(10, 10)], "the first goes on every frame");
        e.act(Action::Frame(1), false);
        click_pixel(&mut e, 10, 11);
        let mut placed = vec![at(10, 10); e.sprite.frames.len()];
        placed[1] = at(10, 11);
        assert_eq!(e.sprite.worn, placed);
        e.mouse_down(e.grid().0, false, true);
        e.mouse_up();
        assert_eq!(e.sprite.worn, [at(0, 0)], "Shift puts it on every frame");
        e.key(Key::Undo);
        assert_eq!(e.sprite.worn, placed);
        e.act(Action::Save, false);
        assert_eq!(
            std::fs::read_to_string(dir.join("sprites/PLAYER_FRONT/grenade.txt")).unwrap(),
            "10 10 ; 10 11 ; 10 10\n"
        );
        e.act(Action::HideGrenade, false);
        assert_eq!(e.grenade_at(), None);
        e.act(Action::Save, false);
        assert_eq!(
            Editor::new(Box::new(store()), "PLAYER_FRONT").sprite.worn,
            [Worn::Hidden]
        );
        e.act(Action::HideGrenade, false);
        e.act(Action::Save, false);
        assert!(
            !dir.join("sprites/PLAYER_FRONT/grenade.txt").exists(),
            "back to the game's pick"
        );
        e.switch_to("BARREL".into());
        assert_eq!(e.tool, Tool::Pencil, "a barrel wears nothing");
        assert!(!e.buttons().iter().any(|b| b.action == Action::HideGrenade));
    }

    #[test]
    fn a_player_cards_walking_parts_keep_their_grenade_in_the_card() {
        let dir = tmp().join("grenade-card");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "player card jo");
        e.key(Key::Enter);
        e.act(Action::Tool(Tool::Grenade), false);
        buttons_fit(&e);
        click_pixel(&mut e, 5, 9);
        e.act(Action::Save, false);
        e.switch_to("PLAYER_CARD_JO_BACK".into());
        e.act(Action::HideGrenade, false);
        e.act(Action::Save, false);
        let saved = last_harvest_pack::card::read_as(
            sprite::CardKind::Player,
            "jo",
            &std::fs::read(dir.join("players/jo.player.png")).unwrap(),
        )
        .unwrap();
        assert_eq!(saved.worn, "front 5 9\nback hide\n");
        e.act(Action::Ask(Ask::Copy), false);
        type_in(&mut e, "player card jo2");
        e.key(Key::Enter);
        let copy = last_harvest_pack::card::read_as(
            sprite::CardKind::Player,
            "jo2",
            &std::fs::read(dir.join("players/jo2.player.png")).unwrap(),
        )
        .unwrap();
        assert_eq!(copy.worn, saved.worn, "a copy wears it where the card does");
        e.switch_to("PLAYER_CARD_JO_FRONT".into());
        assert_eq!(e.sprite.worn, [Worn::At([5, 9])]);
        e.switch_to("PLAYER_CARD_JO_HURT".into());
        assert!(
            !e.wears_grenade(),
            "a hurt frame wears it where the standing one does"
        );
    }

    #[test]
    fn the_mod_editor_makes_a_player_card_from_a_player_name() {
        let dir = tmp().join("modplayer");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        e.set_modding();
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "player sam");
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "PLAYER_CARD_SAM_FRONT");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "bat");
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "CARD_BAT_FRONT");
    }

    #[test]
    fn a_player_cards_unlock_steps_through_every_condition_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "unlock-mod" } else { "unlock" });
            let _ = std::fs::remove_dir_all(&dir);
            let mut e = Editor::new(
                Box::new(FsStore {
                    dir: dir.join("sprites"),
                    catalog: dir.join("art.txt"),
                    cards: dir.join("enemies"),
                }),
                "",
            );
            if modding {
                e.set_modding();
            }
            e.act(Action::Ask(Ask::New), false);
            type_in(
                &mut e,
                if modding {
                    "player jo"
                } else {
                    "player card jo"
                },
            );
            e.key(Key::Enter);
            e.act(Action::Stats, false);
            buttons_fit(&e);
            let line = |e: &Editor| {
                last_harvest_game::player_fields(e.sprite.card.as_deref().unwrap())
                    .unwrap()
                    .unlock
                    .line()
            };
            assert_eq!(line(&e), "start", "a new card is open");
            for a in [
                Action::PlayerUnlock(-1),
                Action::PlayerUnlock(1),
                Action::PlayerUnlockBy(-1),
                Action::PlayerUnlockBy(1),
            ] {
                assert!(e.buttons().iter().any(|b| b.action == a), "{a:?}");
            }
            e.act(Action::PlayerUnlockBy(1), false);
            assert_eq!(line(&e), "start", "open has no number");
            let mut seen = Vec::new();
            for _ in last_harvest_game::unlock_conditions() {
                seen.push(line(&e).split(' ').next().unwrap().to_string());
                e.draw(&mut Canvas::default());
                e.act(Action::PlayerUnlock(1), false);
            }
            assert_eq!(seen, last_harvest_game::unlock_conditions());
            assert_eq!(line(&e), "start", "and round again");
            assert!(!e.sprite.card.as_deref().unwrap().contains("unlock"));
            while line(&e) != "dawns 1" {
                e.act(Action::PlayerUnlock(1), false);
            }
            e.act(Action::PlayerUnlockBy(1), false);
            assert_eq!(line(&e), "dawns 2");
            e.act(Action::PlayerUnlockBy(-1), false);
            e.act(Action::PlayerUnlockBy(-1), false);
            assert_eq!(line(&e), "dawns 1", "never below one");
            e.act(Action::Save, false);
            assert!(!e.unsaved());
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn resizing_one_part_resizes_the_whole_card() {
        let dir = tmp().join("resize");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card tall");
        e.key(Key::Enter);
        e.act(Action::Height(4), false);
        e.act(Action::Save, false);
        let hurt = Editor::new(Box::new(store()), "CARD_TALL_HURT");
        assert_eq!((hurt.sprite.frames[0].w, hurt.sprite.frames[0].h), (32, 36));
    }

    #[test]
    fn a_card_stops_at_the_games_frame_size_and_never_saves_over_an_unreadable_card() {
        let dir = tmp().join("bigcard");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card big");
        e.key(Key::Enter);
        e.act(Action::Height(120), false);
        assert_eq!(e.current().h, 128, "64 game pixels");
        let path = dir.join("enemies/big.enemy.png");
        std::fs::write(&path, b"not a png").unwrap();
        click_pixel(&mut e, 0, 0);
        e.act(Action::Save, false);
        assert!(e.unsaved(), "{:?}", e.status);
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"not a png",
            "the file is left for the player to sort out"
        );
    }

    #[test]
    fn importing_over_the_open_card_waits_for_its_changes_then_shows_the_import() {
        let dir = tmp().join("reimport");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card twin");
        e.key(Key::Enter);
        let shared = std::fs::read(dir.join("enemies/twin.enemy.png")).unwrap();
        click_pixel(&mut e, 0, 0);
        e.import_card("twin.enemy.png", &shared);
        assert!(
            e.unsaved() && e.pending.is_some(),
            "the import waits on the unsaved changes"
        );
        e.key(Key::Escape);
        assert!(
            e.unsaved() && e.held_import.is_none(),
            "Stay keeps the changes and drops the import"
        );
        e.import_card("twin.enemy.png", &shared);
        e.key(Key::Char('d'));
        assert!(
            !e.unsaved()
                && e.status
                    .as_ref()
                    .is_some_and(|(t, _)| t.starts_with("Imported twin.enemy.png")),
            "{:?}",
            e.status
        );
        e.color = [1, 2, 3, 255];
        click_pixel(&mut e, 0, 0);
        e.act(Action::Save, false);
        e.import_card("twin.enemy.png", &shared);
        assert_ne!(
            e.sprite.frames[0].get(0, 0),
            Some([1, 2, 3, 255]),
            "the imported card shows, not the one it replaced"
        );
    }

    #[test]
    fn a_held_import_waits_out_a_save_that_fails() {
        let dir = tmp().join("held-import");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card twin");
        e.key(Key::Enter);
        let path = dir.join("enemies/twin.enemy.png");
        let shared = std::fs::read(&path).unwrap();
        click_pixel(&mut e, 0, 0);
        e.import_card("twin.enemy.png", &shared);
        std::fs::write(&path, b"not a png").unwrap();
        e.key(Key::Char('s'));
        assert!(
            e.unsaved() && e.pending.is_some() && e.held_import.is_some(),
            "the import is still there to go ahead with"
        );
        e.key(Key::Char('d'));
        assert!(
            !e.unsaved()
                && e.status
                    .as_ref()
                    .is_some_and(|(t, _)| t.starts_with("Imported twin.enemy.png")),
            "{:?}",
            e.status
        );
    }

    #[test]
    fn a_pak_with_maps_waits_whole_on_unsaved_changes() {
        let dir = tmp().join("pak-held");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        for id in ["other", "twin"] {
            e.act(Action::Ask(Ask::New), false);
            type_in(&mut e, &format!("card {id}"));
            e.key(Key::Enter);
        }
        let other = (
            "other.enemy.png".to_string(),
            std::fs::read(dir.join("enemies/other.enemy.png")).unwrap(),
        );
        let map = (
            "pakfarm.map.txt".to_string(),
            last_harvest_game::MapSource::new("Pak Farm", [72, 54])
                .to_text()
                .into_bytes(),
        );
        click_pixel(&mut e, 0, 0);
        let what = Incoming {
            cards: vec![other],
            maps: vec![map],
            ..Default::default()
        };
        e.import_all("mod.pak", what);
        assert!(
            e.unsaved() && e.pending.is_some() && e.held_import.is_some(),
            "{:?}",
            e.status
        );
        assert!(
            !dir.join("maps/pakfarm.map.txt").exists(),
            "nothing comes in yet"
        );
        e.key(Key::Char('d'));
        assert!(dir.join("maps/pakfarm.map.txt").exists(), "{:?}", e.status);
        let said = e
            .status
            .as_ref()
            .map(|(t, _)| t.clone())
            .unwrap_or_default();
        assert!(
            said.starts_with("Imported 1 card and 1 map from mod.pak"),
            "{said}"
        );
    }

    #[test]
    fn the_spawn_mix_lists_cards_in_the_order_the_game_reads_them() {
        let dir = tmp().join("mixorder");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        for id in ["zz", "aa", "mm"] {
            e.act(Action::Ask(Ask::New), false);
            type_in(&mut e, &format!("card {id}"));
            e.key(Key::Enter);
        }
        e.act(Action::Stats, false);
        let mine = e.sprite.card.clone().unwrap();
        e.other_cards.sort_by(|a, b| b.0.cmp(&a.0));
        e.refresh_mix();
        let mut files: Vec<(String, String)> = ["zz", "aa"]
            .iter()
            .map(|id| {
                (
                    format!("{id}.enemy.png"),
                    e.other_cards
                        .iter()
                        .find(|(f, _)| f.starts_with(id))
                        .unwrap()
                        .1
                        .clone(),
                )
            })
            .collect();
        files.push(("mm.enemy.png".into(), mine));
        last_harvest_pack::sort_by_name(&mut files);
        let texts: Vec<&str> = files.iter().map(|(_, t)| t.as_str()).collect();
        let game = last_harvest_game::spawn_mix(&texts, &[1.0]).unwrap();
        let shown = e.mix.as_ref().unwrap().as_ref().unwrap();
        assert_eq!(shown.kinds, game.kinds);
        let ids: Vec<&str> = shown.kinds.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids[ids.len() - 4..], ["aa", "mm", "zz", "skinny"]);
    }

    #[test]
    fn importing_says_which_saved_cards_it_replaces() {
        let dir = tmp().join("replace");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        for id in ["one", "two"] {
            e.act(Action::Ask(Ask::New), false);
            type_in(&mut e, &format!("card {id}"));
            e.key(Key::Enter);
        }
        let read = |id: &str| {
            (
                format!("{id}.enemy.png"),
                std::fs::read(dir.join(format!("enemies/{id}.enemy.png"))).unwrap(),
            )
        };
        let (one, two) = (read("one"), read("two"));
        std::fs::remove_file(dir.join("enemies/two.enemy.png")).unwrap();
        e.names = e.store.names();
        let what = Incoming {
            cards: vec![one, two, ("x.enemy.png".into(), b"no".to_vec())],
            ..Default::default()
        };
        e.import_all("my-cards.pak", what);
        let said = e
            .status
            .as_ref()
            .map(|(t, _)| t.clone())
            .unwrap_or_default();
        assert!(
            said.starts_with("Left out x.enemy.png: ")
                && said.ends_with("Imported 2 cards from my-cards.pak, replacing your one"),
            "{said}"
        );
    }

    #[test]
    fn the_list_shows_a_cards_parts_without_their_prefix_and_cut_to_fit() {
        assert_eq!(list_label("PLAYER_CARD_JO_FRONT"), "JO_FRONT");
        assert_eq!(list_label("CARD_GHOUL_HURT"), "GHOUL_HURT");
        assert_eq!(
            list_label("CARD_NORTHERN_FIELDS_GHOUL_FLASH"),
            "NORTHERN~_FLASH"
        );
        assert_eq!(list_label("BARREL"), "BARREL");
    }

    #[test]
    fn a_death_sound_needs_an_enemy_card_and_rides_inside_it() {
        let dir = tmp().join("sound");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        let said = |e: &Editor| {
            e.status
                .as_ref()
                .map(|(t, _)| t.clone())
                .unwrap_or_default()
        };
        assert!(
            e.attach_sound("boo.ogg", b"OggS....").is_none() && said(&e).contains("enemy card")
        );
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card ghoul");
        e.key(Key::Enter);
        assert!(
            e.attach_sound("boo.mp3", b"ID3....").is_none()
                && said(&e).contains("isn't an Ogg or WAV")
        );
        assert!(
            e.attach_sound(
                "big.ogg",
                &[b"OggS".as_slice(), &vec![0; 600 * 1024]].concat()
            )
            .is_none()
                && said(&e).contains("at most 512 KB")
        );
        e.stats = true;
        let drop = |e: &Editor| e.buttons().iter().any(|b| b.action == Action::DropSound);
        assert!(
            !drop(&e),
            "Drop own shows only for a card with its own sound"
        );
        let boo = [b"OggS".as_slice(), &[5; 40]].concat();
        assert_eq!(
            e.attach_sound("boo.ogg", &boo).as_deref(),
            Some("kill-ghoul.ogg"),
            "{}",
            said(&e)
        );
        assert!(drop(&e));
        buttons_fit(&e);
        let path = dir.join("enemies/ghoul.enemy.png");
        let in_card = |bytes: &[u8]| {
            last_harvest_pack::card::sound(bytes)
                .unwrap()
                .map(|(ext, s)| (ext, s.to_vec()))
        };
        e.act(Action::Save, false);
        assert_eq!(
            in_card(&std::fs::read(&path).unwrap()),
            Some(("ogg", boo.clone())),
            "saving the card keeps its sound inside it"
        );
        let (file, bytes) = e.export_card().unwrap();
        assert_eq!(
            (file.as_str(), in_card(&bytes)),
            ("ghoul.enemy.png", Some(("ogg", boo.clone()))),
            "Export carries it"
        );
        assert!(said(&e).contains("with its death sound"), "{}", said(&e));
        e.act(Action::DropSound, false);
        assert!(
            e.own_sound.is_none() && in_card(&std::fs::read(&path).unwrap()).is_none(),
            "{}",
            said(&e)
        );
    }

    #[test]
    fn a_card_copies_to_a_card_with_its_own_id() {
        let dir = tmp().join("copy");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        e.act(Action::Ask(Ask::Copy), false);
        type_in(&mut e, "card nope");
        e.key(Key::Enter);
        assert!(e.ask.is_some(), "a plain sprite doesn't copy to a card");
        e.ask = None;
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card a");
        e.key(Key::Enter);
        e.act(Action::StatStep(0, 1), false);
        e.act(Action::Ask(Ask::Copy), false);
        type_in(&mut e, "card b");
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "CARD_B_FRONT");
        let f = last_harvest_game::card_fields(e.sprite.card.as_deref().unwrap()).unwrap();
        assert_eq!(
            (f.id.as_str(), f.numbers[0].1),
            ("b", 15.0),
            "the copy keeps unsaved stats"
        );
        assert!(
            dir.join("enemies/b.enemy.png").exists() && dir.join("enemies/a.enemy.png").exists()
        );
    }

    #[test]
    fn with_nothing_open_the_editor_waits_for_a_pick() {
        let mut e = editor_on("");
        assert!(e.none_open() && e.surfaces().is_empty());
        e.draw(&mut Canvas::default());
        assert!(!e.on_canvas([CANVAS.x + 10.0, CANVAS.y + 10.0]));
        e.act(Action::Save, false);
        e.act(Action::AddFrame, false);
        assert!(
            e.status
                .as_ref()
                .is_some_and(|(t, _)| t.contains("Pick a sprite"))
        );
        assert!(
            !e.unsaved() && e.names.iter().all(|(_, saved)| !saved),
            "nothing was written"
        );
        e.key(Key::Char('j'));
        assert!(!e.none_open(), "J opens the first sprite in the list");
    }

    #[test]
    fn delete_card_takes_two_presses_and_leaves_nothing_open() {
        let dir = tmp().join("delete");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card gone");
        e.key(Key::Enter);
        e.delete_card();
        assert!(
            dir.join("enemies/gone.enemy.png").exists(),
            "one press only asks"
        );
        e.tick(DELETE_CONFIRM + 0.1);
        e.delete_card();
        assert!(
            dir.join("enemies/gone.enemy.png").exists(),
            "the question times out"
        );
        e.delete_card();
        assert!(!dir.join("enemies/gone.enemy.png").exists());
        assert!(e.none_open() && !e.names.iter().any(|(n, _)| n.starts_with("CARD_GONE")));
        assert!(
            !e.buttons().iter().any(|b| matches!(
                b.action,
                Action::Frame(_) | Action::AddFrame | Action::Width(_) | Action::Play
            )),
            "nothing open shows no frame controls"
        );
        e.draw(&mut Canvas::default());
    }

    #[test]
    fn delete_removes_a_prop_or_a_map_but_never_the_games_own_art() {
        let dir = tmp().join("delete-prop-map");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "prop beacon");
        e.key(Key::Enter);
        e.act(Action::Save, false);
        let prop = dir.join(format!(
            "props/beacon{}",
            last_harvest_pack::prop::EXTENSION
        ));
        assert!(prop.exists(), "{:?}", e.status);
        e.delete_card();
        assert_eq!(
            e.status.as_ref().map(|s| s.0.as_str()),
            Some("Press Delete again to remove PROP_BEACON for good")
        );
        e.delete_card();
        assert_eq!(
            e.status.as_ref().map(|s| s.0.as_str()),
            Some("Deleted PROP_BEACON")
        );
        assert!(
            !prop.exists() && e.none_open() && !e.names.iter().any(|(n, _)| n == "PROP_BEACON")
        );

        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "map beacon farm");
        e.key(Key::Enter);
        let map = dir.join(format!(
            "maps/beacon_farm{}",
            last_harvest_game::MAP_EXTENSION
        ));
        assert!(map.exists() && e.map.is_some(), "{:?}", e.status);
        e.delete_card();
        e.delete_card();
        assert_eq!(
            e.status.as_ref().map(|s| s.0.as_str()),
            Some("Deleted MAP_BEACON_FARM")
        );
        assert!(
            !map.exists()
                && e.map.is_none()
                && e.none_open()
                && !e.names.iter().any(|(n, _)| n == "MAP_BEACON_FARM")
        );

        e.switch_to("BARREL".into());
        assert_eq!(e.sprite.name, "BARREL");
        e.delete_card();
        e.delete_card();
        assert_eq!(e.sprite.name, "BARREL", "the game's own art stays");
        assert!(
            e.store.delete_prop("../barrel").is_err() && e.store.delete_map("../farm").is_err()
        );
    }

    #[test]
    fn the_sprite_editors_delete_button_removes_a_prop_through_the_door() {
        let dir = tmp().join("door-delete");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "prop beacon");
        e.key(Key::Enter);
        e.act(Action::Save, false);
        buttons_fit(&e);
        let prop = dir.join(format!(
            "props/beacon{}",
            last_harvest_pack::prop::EXTENSION
        ));
        assert!(
            prop.exists()
                && String::from_utf8(e.remote("GET", "/buttons", b"").2)
                    .unwrap()
                    .contains("\tDelete\tDelete\t0")
        );
        assert_eq!(e.remote("POST", "/press", b"Delete").0, 200);
        assert!(prop.exists(), "one press only asks");
        assert_eq!(e.remote("POST", "/press", b"Delete").0, 200);
        assert!(!prop.exists() && e.none_open());
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "map beacon farm");
        e.key(Key::Enter);
        buttons_fit(&e);
        assert!(
            e.buttons().iter().any(|b| b.action == Action::Delete),
            "a map has it too"
        );
        e.modding = true;
        assert!(
            !e.buttons().iter().any(|b| b.action == Action::Delete),
            "the card editor's toolbar has its own"
        );
    }

    #[test]
    fn the_games_own_art_has_no_delete_and_survives_one() {
        let dir = tmp().join("door-delete-own");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = editor_in(&dir, dir.join("art.txt"));
        assert_eq!(e.sprite.name, "BARREL");
        assert!(!e.buttons().iter().any(|b| b.action == Action::Delete));
        e.act(Action::Delete, false);
        e.act(Action::Delete, false);
        assert_eq!(e.sprite.name, "BARREL");
        assert!(e.names.iter().any(|(n, _)| n == "BARREL"));
    }

    #[test]
    fn a_new_sprite_needs_a_good_unused_name() {
        let mut e = editor();
        e.act(Action::Ask(Ask::New), false);
        for ch in "barrel".chars() {
            e.key(Key::Char(ch));
        }
        e.key(Key::Enter);
        assert!(e.ask.is_some(), "BARREL is taken");
        for _ in 0..6 {
            e.key(Key::Backspace);
        }
        for ch in "big rock".chars() {
            e.key(Key::Char(ch));
        }
        e.key(Key::Enter);
        assert!(e.ask.is_none());
        assert_eq!(e.sprite.name, "BIG_ROCK");
        assert_eq!((e.current().w, e.current().h), (32, 32));
        assert_eq!(e.sprite.detail, Detail::PLAIN);
    }

    #[test]
    fn frames_add_move_and_delete() {
        let mut e = editor();
        e.act(Action::AddFrame, false);
        assert_eq!((e.sprite.frames.len(), e.frame), (2, 1));
        e.sprite.frames[1].set(0, 0, [7, 7, 7, 255]);
        e.act(Action::MoveFrame(-1), false);
        assert_eq!(e.sprite.frames[0].get(0, 0), Some([7, 7, 7, 255]));
        e.act(Action::DeleteFrame, false);
        e.act(Action::DeleteFrame, false);
        assert_eq!(e.sprite.frames.len(), 1);
    }

    #[test]
    fn every_button_fits_the_pane_and_none_overlap() {
        let e = editor();
        let b = e.buttons();
        for x in &b {
            assert!(
                x.rect.x >= 0.0
                    && x.rect.y >= 0.0
                    && x.rect.x + x.rect.w <= 1024.0
                    && x.rect.y + x.rect.h <= 768.0,
                "{:?}",
                x.action
            );
            for y in &b {
                let apart = x.rect.x + x.rect.w <= y.rect.x
                    || y.rect.x + y.rect.w <= x.rect.x
                    || x.rect.y + x.rect.h <= y.rect.y
                    || y.rect.y + y.rect.h <= x.rect.y;
                assert!(
                    std::ptr::eq(x, y) || apart,
                    "{:?} overlaps {:?}",
                    x.action,
                    y.action
                );
            }
        }
    }

    #[test]
    fn carving_starts_from_a_block_and_paints_on_the_views() {
        let mut e = editor();
        coarsest(&mut e);
        e.act(Action::Stand(CARVE), false);
        let [south, east] = e.sprite.views.clone().unwrap();
        assert_eq!((south.w, east.w, south.h), (e.sprite.frames[0].w, 16, 10));
        e.act(Action::View(1), false);
        e.tool = Tool::Eraser;
        click_pixel(&mut e, 0, 0);
        assert_eq!(e.sprite.views.as_ref().unwrap()[1].get(0, 0), Some(CLEAR));
        assert_eq!(e.surfaces().len(), e.sprite.frames.len() + 2);
        e.act(Action::Depth(2), false);
        assert_eq!(e.view_height(), 12);
        e.key(Key::Undo);
        e.key(Key::Undo);
        assert_eq!(
            e.sprite.views.as_ref().unwrap()[1].get(0, 0),
            east.get(0, 0)
        );
        assert_eq!(e.stand_text(), "carve");
    }

    #[test]
    fn saving_a_carving_that_wont_carve_as_drawn_warns_until_answered() {
        let dir = tmp().join("warns");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("art.txt"), "BARREL disc A3202F 12 16  @prop 8\n").unwrap();
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        e.sprite.detail = Detail::of(2, 1).unwrap();
        e.act(Action::Stand(CARVE), false);
        for f in e.sprite.frames.iter_mut() {
            f.px.fill([9, 9, 9, 255]);
        }
        for f in e.sprite.views.iter_mut().flatten() {
            f.px.fill([9, 9, 9, 255]);
        }
        e.act(Action::Save, false);
        assert!(e.warning.is_none(), "every view agrees");
        let east = &mut e.sprite.views.as_mut().unwrap()[1];
        east.set(0, 0, CLEAR);
        e.dirty = true;
        e.act(Action::Save, false);
        assert!(!e.unsaved(), "it saves all the same: {:?}", e.status);
        let w = e.warning.as_ref().unwrap();
        assert_eq!((w.frame, w.view), (0, Some(1)));
        assert!(w.lines.contains(&"East view: 1".into()), "{:?}", w.lines);
        e.key(Key::Char('b'));
        assert!(e.warning.is_some(), "a tool's key doesn't dismiss it");
        e.key(Key::Enter);
        assert!(e.warning.is_none() && e.view == Some(1));
        let east = &mut e.sprite.views.as_mut().unwrap()[1];
        let w = east.w as i32;
        (0..w).for_each(|x| (0..2).for_each(|y| east.set(x, y, CLEAR)));
        e.dirty = true;
        e.act(Action::Save, false);
        assert!(e.warning.is_none(), "a cut block alone is no fault");
        let said = &e.status.as_ref().unwrap().0;
        assert!(said.contains("blocks marked orange"), "{said}");
        let east = &mut e.sprite.views.as_mut().unwrap()[1];
        east.set(0, 2, CLEAR);
        e.dirty = true;
        e.act(Action::Save, false);
        assert!(e.warning.as_ref().unwrap().lines.len() == 4);
        e.mouse_down([1.0, 1.0], false, false);
        assert!(e.warning.is_none());
    }

    #[test]
    fn frame_buttons_leave_the_frames_alone_while_a_view_is_open() {
        let mut e = editor();
        e.act(Action::Stand(CARVE), false);
        e.act(Action::AddFrame, false);
        let frames = e.sprite.frames.clone();
        e.act(Action::View(1), false);
        for a in [
            Action::AddFrame,
            Action::DeleteFrame,
            Action::MoveFrame(-1),
            Action::MoveFrame(1),
        ] {
            e.status = None;
            e.act(a, false);
            assert!(e.sprite.frames == frames && e.status.is_some(), "{a:?}");
        }
        assert!(
            e.sprite.views.is_some() && e.view == Some(1),
            "the view stays as it was"
        );
    }

    #[test]
    fn carving_buttons_fit_and_none_overlap() {
        let mut e = editor();
        e.act(Action::Stand(CARVE), false);
        for _ in 0..8 {
            e.act(Action::AddFrame, false);
        }
        let b = e.buttons();
        assert!(b.iter().any(|b| b.action == Action::View(1)));
        for x in &b {
            assert!(
                x.rect.x + x.rect.w <= 1024.0 && x.rect.y + x.rect.h <= 768.0,
                "{:?}",
                x.action
            );
            assert!(
                !matches!(x.action, Action::Frame(_)) || x.rect.x + x.rect.w <= CANVAS.x + CANVAS.w,
                "{:?}",
                x.action
            );
            for y in &b {
                let apart = x.rect.x + x.rect.w <= y.rect.x
                    || y.rect.x + y.rect.w <= x.rect.x
                    || x.rect.y + x.rect.h <= y.rect.y
                    || y.rect.y + y.rect.h <= x.rect.y;
                assert!(
                    std::ptr::eq(x, y) || apart,
                    "{:?} overlaps {:?}",
                    x.action,
                    y.action
                );
            }
        }
    }

    #[test]
    fn a_sprite_with_no_stand_shows_the_depth_the_game_gives_it() {
        let mut e = editor();
        e.switch_to("BUSH".into());
        e.decide(Choice::Discard);
        let game = last_harvest_game::default_prop_depth(
            16.0,
            16.0,
            Some(last_harvest_game::art::BUSH[0]),
            0,
        );
        assert_eq!(
            (e.sprite.name.as_str(), e.stand()),
            ("BUSH", Stand::Prop { depth: game })
        );
        e.switch_to("MAILBOX".into());
        e.decide(Choice::Discard);
        assert_eq!(
            e.depth,
            last_harvest_game::default_prop_depth(
                16.0,
                16.0,
                Some(last_harvest_game::art::MAILBOX),
                0
            )
        );
    }

    #[test]
    fn the_naming_box_says_what_the_name_would_make() {
        let mut e = editor();
        e.set_modding();
        e.key(Key::Char('n'));
        for (name, makes) in [
            ("", "Name the new card, prop or map"),
            ("ghoul", "Name the new enemy card"),
            ("player_jo", "Name the new player card"),
            ("prop_post", "Name the new prop"),
            ("prop_sky_dusk", "Name the new sky"),
            ("map_yard", "Name the new map"),
        ] {
            e.set_text(name);
            assert_eq!(e.ask_title(Ask::New), makes, "{name}");
        }
    }

    #[test]
    fn a_long_search_shows_its_end_clear_of_the_count() {
        let mut e = editor();
        e.key(Key::Char('/'));
        e.set_text(&format!("{}end", "wide_".repeat(12)));
        let mut c = Canvas::default();
        e.draw(&mut c);
        let search = c.shapes.iter().find_map(|s| match s {
            last_harvest_game::Shape::Text { text, size, .. } if text.starts_with('/') => {
                Some((text.to_string(), *size))
            }
            _ => None,
        });
        let (text, size) = search.unwrap();
        assert!(text.starts_with("/...") && text.trim_end_matches('_').ends_with("END"));
        assert!(last_harvest_game::text_width(&text, size) < LIST.w - 24.0);
    }

    #[test]
    fn the_data_page_steps_types_adds_and_saves_only_what_the_game_reads() {
        let dir = tmp().join("data");
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        assert!(
            e.names.iter().any(|(n, _)| n == "DATA_TUNING_PLAYER")
                && e.names.iter().any(|(n, _)| n == "DATA_POWERUPS_PISTOL")
        );
        assert!(
            e.names.iter().any(|(n, _)| n == "DATA_TUNING_DRIVER"),
            "collection day's numbers"
        );
        assert_eq!(sprite::section("DATA_TUNING_PLAYER"), "Data/tuning");
        assert_eq!(
            (
                list_label("DATA_GROUND__67"),
                list_label("DATA_GROUND__47"),
                list_label("DATA_TUNING_PLAYER"),
                list_label("DATA_FARMS_OLD_KD_GROUND__77"),
            ),
            (
                "[g]".into(),
                "[G]".into(),
                "PLAYER".into(),
                "OLD_KD [w]".into()
            )
        );
        assert!(
            ["DATA_GROUND__2E", "DATA_GROUND__3D", "DATA_GROUND__67"]
                .iter()
                .all(|n| e.names.iter().any(|(m, _)| m == n)),
            "ground codes list apart"
        );
        e.switch_to("DATA_TUNING_PLAYER".into());
        e.act(Action::DataStep(0, 1), false);
        assert!(e.unsaved());
        buttons_fit(&e);
        e.act(Action::DataEdit(1), false);
        e.set_text("52");
        e.key(Key::Enter);
        e.act(Action::DataAdd, false);
        e.set_text("wings 2");
        e.key(Key::Enter);
        e.act(Action::Save, false);
        assert!(e.unsaved(), "the game has no wings to read");
        let last = e
            .data
            .as_ref()
            .map_or(0, |d| d.table.entries(&d.section).len() - 1);
        e.act(Action::DataRemove(last), false);
        e.key(Key::Save);
        assert!(!e.unsaved());
        let saved = std::fs::read_to_string(dir.join("tuning.txt")).unwrap();
        assert!(
            saved.contains("hp 101          # health") && saved.contains("speed 52"),
            "{saved}"
        );
        assert_eq!(
            last_harvest_game::tuning::parse(&saved, None)
                .unwrap()
                .player_speed,
            52.0
        );

        for (typed, by_key) in [("53", true), ("54", false)] {
            e.act(Action::DataEdit(1), false);
            e.set_text(typed);
            if by_key {
                e.key(Key::Save);
            } else {
                e.act(Action::Save, false);
            }
            let saved = std::fs::read_to_string(dir.join("tuning.txt")).unwrap();
            assert!(
                saved.contains(&format!("speed {typed}")) && e.text().is_none(),
                "Save keeps the line being typed: {saved}"
            );
        }
    }

    #[test]
    fn both_editors_list_the_difficulties_on_their_own_page_and_copy_one_to_a_new_one() {
        for modding in [false, true] {
            let dir = tmp().join(if modding {
                "difficulty-mod"
            } else {
                "difficulty"
            });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            let listed: Vec<&String> = e
                .names
                .iter()
                .map(|(n, _)| n)
                .filter(|n| sprite::section(n) == sprite::DIFFICULTY_SECTION)
                .collect();
            assert_eq!(
                listed,
                [
                    "DATA_TUNING_STROLL",
                    "DATA_TUNING_EASY",
                    "DATA_TUNING_NORMAL",
                    "DATA_TUNING_HARD",
                    "DATA_TUNING_BRUTAL",
                    "DATA_TUNING_DEAD"
                ],
                "modding {modding}"
            );
            assert_eq!(sprite::section("DATA_TUNING_SPAWN"), "Data/tuning");
            assert!(
                e.names.iter().any(|(n, _)| n == "DATA_TUNING_PHOTO")
                    && sprite::section("DATA_TUNING_PHOTO") == "Data/tuning",
                "photo mode's walk speed, modding {modding}"
            );
            e.switch_to("DATA_TUNING_BRUTAL".into());
            let kit = e
                .data
                .as_ref()
                .unwrap()
                .table
                .entries("brutal")
                .iter()
                .position(|x| x.key == "kit")
                .unwrap();
            e.act(Action::DataChoice(kit, -1), false);
            assert_eq!(
                e.data.as_ref().unwrap().table.entries("brutal")[kit].value,
                "normal",
                "kit steps through the tiers"
            );
            e.act(Action::Ask(Ask::Copy), false);
            type_in(&mut e, "nightmare");
            e.key(Key::Enter);
            assert_eq!(e.sprite.name, "DATA_TUNING_NIGHTMARE", "{:?}", e.status);
            e.key(Key::Save);
            let copy = e.data.as_ref().unwrap().table.entries("nightmare");
            assert!(
                copy.iter().any(|x| x.key == "name") && !copy.iter().any(|x| x.key == "name.es"),
                "the original's Spanish name goes, modding {modding}"
            );
            assert!(e.unsaved(), "the game's own file needs a Spanish name");
            e.act(Action::DataAdd, false);
            e.set_text("name.es Pesadilla");
            e.key(Key::Enter);
            e.key(Key::Save);
            assert!(!e.unsaved(), "{:?}", e.status);
            let saved = std::fs::read_to_string(dir.join("tuning.txt")).unwrap();
            let rules = last_harvest_game::tuning::parse(
                &saved,
                Some(&last_harvest_game::tuning::built_in()),
            )
            .unwrap();
            let nightmare = rules.presets.last().unwrap();
            let brutal = rules.presets.iter().find(|p| p.id == "brutal").unwrap();
            assert_eq!(
                (
                    nightmare.id.as_str(),
                    nightmare.name.base(),
                    nightmare.tuning.spawn_rate
                ),
                ("nightmare", "nightmare", 1.0),
                "modding {modding}"
            );
            assert_eq!(
                (nightmare.name.line("es"), nightmare.blurb.line("es")),
                (Some("Pesadilla"), brutal.blurb.line("es")),
                "modding {modding}"
            );
            assert!(e.names.iter().any(|(n, _)| n == "DATA_TUNING_NIGHTMARE"));
        }
    }

    #[test]
    fn new_from_a_data_page_names_a_sprite_not_a_data_id() {
        let dir = tmp().join("data-new");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_TUNING_PLAYER".into());
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "map cane");
        assert_eq!(e.ask.as_ref().map(|(_, n)| n.as_str()), Some("MAP_CANE"));
        e.key(Key::Enter);
        assert!(e.map.is_some(), "{:?}", e.status);
        e.switch_to("DATA_TUNING_PLAYER".into());
        e.act(Action::Ask(Ask::New), false);
        e.set_text("player card kd");
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "PLAYER_CARD_KD_FRONT", "{:?}", e.status);
        e.switch_to("DATA_POWERUPS_PISTOL".into());
        e.act(Action::Ask(Ask::Copy), false);
        type_in(&mut e, "Blaster");
        assert_eq!(
            e.ask.as_ref().map(|(_, n)| n.as_str()),
            Some("blaster"),
            "Copy on a data page still takes an id"
        );
    }

    #[test]
    fn the_grenade_data_page_lists_the_quick_throw_numbers() {
        let dir = tmp().join("quick");
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_TUNING_GRENADE".into());
        let keys: Vec<String> = e
            .data
            .as_ref()
            .map(|d| {
                d.table
                    .entries(&d.section)
                    .into_iter()
                    .map(|x| x.key)
                    .collect()
            })
            .unwrap_or_default();
        for key in ["quick_near", "quick_far", "quick_grow"] {
            assert!(keys.iter().any(|k| k == key), "{key} in {keys:?}");
        }
    }

    #[test]
    fn the_levelup_data_page_lists_the_draw_numbers_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "levelup-mod" } else { "levelup" });
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_TUNING_LEVELUP".into());
            let keys: Vec<String> = e
                .data
                .as_ref()
                .map(|d| {
                    d.table
                        .entries(&d.section)
                        .into_iter()
                        .map(|x| x.key)
                        .collect()
                })
                .unwrap_or_default();
            assert_eq!(
                keys,
                [
                    "held_weight",
                    "new_share",
                    "night_pool",
                    "banish",
                    "reroll",
                    "favor",
                    "favor_weight",
                    "favor_level",
                    "breaker",
                    "reel",
                    "reel_each",
                    "reel_rare",
                ],
                "modding {modding}"
            );
        }
    }

    #[test]
    fn both_editors_change_the_games_words_and_refuse_a_line_with_the_wrong_marks() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "strings-mod" } else { "strings" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            assert_eq!(sprite::section("DATA_STRINGS_MENU"), "Data/strings");
            let set = |e: &mut Editor, section: &str, key: &str, text: &str| {
                e.switch_to(section.into());
                let at = e.data.as_ref().and_then(|d| {
                    let entries = d.table.entries(&d.section);
                    entries.iter().position(|x| x.key == key)
                });
                e.act(Action::DataEdit(at.expect("the line")), false);
                e.set_text(text);
                e.key(Key::Enter);
                e.draw(&mut Canvas::default());
                buttons_fit(e);
                e.act(Action::Save, false);
            };
            set(&mut e, "DATA_STRINGS_MENU", "play.es", "¡Juega ya!");
            assert!(!e.unsaved(), "{:?}", e.status);
            let saved = std::fs::read_to_string(dir.join("strings.txt")).unwrap();
            assert!(saved.contains("play.es ¡Juega ya!"));
            set(&mut e, "DATA_STRINGS_STATS", "of.es", "{0}");
            assert!(e.unsaved(), "{{1}} is gone");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn a_cards_name_and_about_are_translated_on_its_stats_page() {
        for (card, modding) in [("card wight", false), ("player card ana", true)] {
            let dir = tmp().join(if modding { "words-mod" } else { "words" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.act(Action::Ask(Ask::New), false);
            type_in(&mut e, card);
            e.key(Key::Enter);
            e.act(Action::Stats, false);
            let name = e.card_line(Line::Name).unwrap();
            e.act(Action::CardLanguage, false);
            e.draw(&mut Canvas::default());
            buttons_fit(&e);
            assert_eq!(e.card_line(Line::Name).as_deref(), Some(""));
            e.act(Action::EditName, false);
            e.set_text("Araña");
            e.act(Action::EditAbout, false);
            e.set_text("Pequeña, pero ¡cuidado!");
            e.act(Action::CardLanguage, false);
            assert_eq!(e.card_line(Line::Name), Some(name), "the English stays");
            let text = e.sprite.card.clone().unwrap();
            let words = last_harvest_game::card_fields(&text)
                .map(|f| (f.name, f.about))
                .or_else(|_| last_harvest_game::player_fields(&text).map(|f| (f.name, f.about)))
                .unwrap();
            assert_eq!(
                (words.0.line("es"), words.1.line("es")),
                (Some("Araña"), Some("Pequeña, pero ¡cuidado!"))
            );
            e.act(Action::CardLanguage, false);
            e.act(Action::EditName, false);
            e.set_text("");
            e.key(Key::Enter);
            let text = e.sprite.card.clone().unwrap();
            assert!(!text.contains("name.es"), "{text}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_daily_data_page_lists_its_pool_and_unlock_with_help_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "daily-mod" } else { "daily" });
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_TUNING_DAILY".into());
            let lines: Vec<(String, bool)> = e
                .data
                .as_ref()
                .map(|d| {
                    d.table
                        .entries(&d.section)
                        .into_iter()
                        .map(|x| (x.key, !x.comment.is_empty()))
                        .collect()
                })
                .unwrap_or_default();
            assert_eq!(
                lines,
                [("pool".into(), true), ("unlock".into(), true)],
                "modding {modding}"
            );
        }
    }

    #[test]
    fn the_weapon_page_steps_a_dogs_kill_resets_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "resets-mod" } else { "resets" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_DOG".into());
            let resets = |e: &Editor| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == "kill_resets")
                    })
                    .map(|l| l.value)
            };
            let pick = weapons::pick("kill_resets");
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(resets(&e), None, "Own leaves it off");
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(resets(&e).as_deref(), Some("0"), "modding {modding}");
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1)),
                "its tab shows"
            );
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(resets(&e), None, "Own drops the line");
            e.act(Action::WeaponPick(pick, 1), false);
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(resets(&e).as_deref(), Some("1"));
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_steps_what_a_lob_lands_as_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "lands-mod" } else { "lands" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_MOLOTOV".into());
            let lands = |e: &Editor| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == "lands")
                    })
                    .map(|l| l.value)
            };
            assert_eq!(lands(&e).as_deref(), Some("pool"), "modding {modding}");
            let pick = weapons::pick("lands");
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(lands(&e).as_deref(), Some("flare"), "modding {modding}");
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1)),
                "its tab shows"
            );
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(lands(&e), None, "Own drops the line, for a blast");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_steps_a_dogs_fetches_and_charge_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "fetch-mod" } else { "fetch" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_DOG".into());
            let line = |e: &Editor, key: &str| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == key)
                    })
                    .map(|l| l.value)
            };
            for (key, first, second) in [("fetches", "0", "1"), ("charge", "0", "120")] {
                let pick = weapons::pick(key);
                e.act(Action::WeaponPick(pick, 0), false);
                assert_eq!(line(&e, key), None, "Own leaves {key} off");
                e.act(Action::WeaponPick(pick, 1), false);
                assert_eq!(
                    line(&e, key).as_deref(),
                    Some(first),
                    "{key}, modding {modding}"
                );
                e.act(Action::WeaponPick(pick, 1), false);
                assert_eq!(
                    line(&e, key).as_deref(),
                    Some(second),
                    "{key}, modding {modding}"
                );
                assert!(
                    e.buttons()
                        .iter()
                        .any(|b| b.action == Action::WeaponPick(pick, 1)),
                    "its picker shows"
                );
            }
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_steps_jumper_cables_teammate_arc_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "teammate-mod" } else { "teammate" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_JUMPER_CABLES".into());
            let line = |e: &Editor| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == "teammate")
                    })
                    .map(|l| l.value)
            };
            assert_eq!(
                line(&e).as_deref(),
                Some("1"),
                "the game's own arcs to a teammate"
            );
            let pick = weapons::pick("teammate");
            e.act(Action::WeaponTab(weapons::tab_of(pick)), false);
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1)),
                "its picker shows"
            );
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(line(&e), None, "Own leaves it off");
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(line(&e).as_deref(), Some("0"), "modding {modding}");
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(line(&e).as_deref(), Some("1"), "modding {modding}");
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_sets_a_mine_and_how_long_it_arms_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "arm-mod" } else { "arm" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            assert!(last_harvest_game::weapon_behaviours().contains(&"mine"));
            e.switch_to("DATA_POWERUPS_STUMP_CHARGE".into());
            let line = |e: &Editor| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == "arm")
                    })
                    .map(|l| l.value)
            };
            let pick = weapons::pick("arm");
            e.act(Action::WeaponTab(weapons::tab_of(pick)), false);
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1)),
                "its picker shows"
            );
            assert_eq!(line(&e), None);
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(line(&e).as_deref(), Some("0"), "modding {modding}");
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(line(&e).as_deref(), Some("0.3"), "modding {modding}");
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(line(&e), None, "Own leaves it off");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_steps_a_bursts_outside_reach_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "outside-mod" } else { "outside" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_PISTOL".into());
            let outside = |e: &Editor| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == "outside")
                    })
                    .map(|l| l.value)
            };
            assert_eq!(
                outside(&e).as_deref(),
                Some("0"),
                "the pistol keeps its later shots in view"
            );
            let pick = weapons::pick("outside");
            e.act(Action::WeaponTab(weapons::tab_of(pick)), false);
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1))
            );
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(outside(&e), None, "Own reaches its whole range");
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(outside(&e).as_deref(), Some("0"), "modding {modding}");
            e.act(Action::WeaponPick(pick, 1), false);
            e.act(Action::WeaponPick(pick, 1), false);
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(outside(&e).as_deref(), Some("30"));
            let line = |e: &Editor, k: &str| {
                e.data
                    .as_ref()
                    .and_then(|d| d.table.entries(&d.section).into_iter().find(|l| l.key == k))
                    .map(|l| l.value)
            };
            for (k, want) in [
                ("aim", "nearest"),
                ("homing", "60"),
                ("explode", "8"),
                ("through", "0"),
            ] {
                e.act(Action::WeaponPick(weapons::pick(k), 1), false);
                assert_eq!(line(&e, k).as_deref(), Some(want), "{k}, modding {modding}");
                assert!(
                    e.buttons()
                        .iter()
                        .any(|b| b.action == Action::WeaponPick(weapons::pick(k), 1)),
                    "{k}'s tab shows"
                );
                buttons_fit(&e);
            }
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(outside(&e), None, "Own drops the line");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_steps_how_often_a_sound_plays_and_what_follows_it_in_both_editors() {
        for modding in [false, true] {
            let root = tmp().join(if modding {
                "sound-after-mod"
            } else {
                "sound-after"
            });
            let _ = std::fs::remove_dir_all(&root);
            let dir = root.join("sprites");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::create_dir_all(root.join("sounds")).unwrap();
            std::fs::write(root.join("sounds").join("bolt.ogg"), b"ogg").unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_SHOTGUN".into());
            let line = |e: &Editor, key: &str| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == key)
                    })
                    .map(|l| l.value)
            };
            let [every, after, delay] =
                ["sound_every", "sound_after", "sound_delay"].map(weapons::pick);
            e.act(Action::WeaponPick(every, 1), false);
            e.act(Action::WeaponPick(every, 1), false);
            assert_eq!(
                line(&e, "sound_every").as_deref(),
                Some("3"),
                "modding {modding}"
            );
            e.act(Action::WeaponPick(after, -1), false);
            assert!(
                line(&e, "sound_after").is_some(),
                "the last sound offered, modding {modding}"
            );
            if !modding {
                assert_eq!(
                    line(&e, "sound_after").as_deref(),
                    Some("bolt"),
                    "the groups beside the sprites"
                );
            }
            e.act(Action::WeaponPick(delay, 1), false);
            assert_eq!(line(&e, "sound_delay").as_deref(), Some("0.1"));
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads them, modding {modding}");
            for pick in [every, after, delay] {
                e.act(Action::WeaponPick(pick, 0), false);
            }
            assert_eq!(
                ["sound_every", "sound_after", "sound_delay"].map(|k| line(&e, k)),
                [None, None, None],
                "Own drops the lines"
            );
            std::fs::remove_dir_all(&root).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_steps_what_a_lobs_tacks_lie_as_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "patch-mod" } else { "patch" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_WIRE_COIL".into());
            let line = |e: &Editor| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == "patch")
                    })
                    .map(|l| l.value)
            };
            let pick = weapons::pick("patch");
            e.act(Action::WeaponTab(weapons::tab_of(pick)), false);
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1)),
                "its picker shows"
            );
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(line(&e), None, "Own lies as the game's tacks");
            e.act(Action::WeaponPick(pick, 1), false);
            assert!(line(&e).is_some(), "an effect, modding {modding}");
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it, modding {modding}");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_steps_how_high_a_guns_shots_arc_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "arc-mod" } else { "arc" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_PISTOL".into());
            let line = |e: &Editor| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == "arc")
                    })
                    .map(|l| l.value)
            };
            assert_eq!(line(&e), None, "the pistol flies level");
            let pick = weapons::pick("arc");
            e.act(Action::WeaponTab(weapons::tab_of(pick)), false);
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1)),
                "its picker shows"
            );
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(line(&e).as_deref(), Some("10"), "modding {modding}");
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it, modding {modding}");
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(line(&e), None, "Own drops the line");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_steps_the_sound_a_weapon_hits_with_in_both_editors() {
        for modding in [false, true] {
            let root = tmp().join(if modding {
                "sound-hit-mod"
            } else {
                "sound-hit"
            });
            let _ = std::fs::remove_dir_all(&root);
            let dir = root.join("sprites");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::create_dir_all(root.join("sounds")).unwrap();
            std::fs::write(root.join("sounds").join("tick.ogg"), b"ogg").unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_SHOTGUN".into());
            let line = |e: &Editor| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == "sound_hit")
                    })
                    .map(|l| l.value)
            };
            let pick = weapons::pick("sound_hit");
            e.act(Action::WeaponTab(weapons::tab_of(pick)), false);
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1)),
                "its picker shows"
            );
            e.act(Action::WeaponPick(pick, -1), false);
            assert!(
                line(&e).is_some(),
                "the last sound offered, modding {modding}"
            );
            if !modding {
                assert_eq!(
                    line(&e).as_deref(),
                    Some("tick"),
                    "the groups beside the sprites"
                );
            }
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it, modding {modding}");
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(line(&e), None, "Own drops the line");
            std::fs::remove_dir_all(&root).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_offers_the_sound_groups_found_beside_the_sprites() {
        let root = tmp().join("sound-groups");
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("sprites");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(root.join("sounds")).unwrap();
        for f in [
            "rattle.ogg",
            "rattle-2.ogg",
            "music.ogg",
            "shot-3.wav",
            "notes.txt",
        ] {
            std::fs::write(root.join("sounds").join(f), b"ogg").unwrap();
        }
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_POWERUPS_PISTOL".into());
        let sound = |e: &Editor| {
            e.data
                .as_ref()
                .and_then(|d| {
                    d.table
                        .entries(&d.section)
                        .into_iter()
                        .find(|l| l.key == "sound")
                })
                .map(|l| l.value)
        };
        let offered: Vec<String> = (0..last_harvest_game::weapon_sound_names().len() + 2)
            .filter_map(|_| {
                e.act(Action::WeaponPick(weapons::pick("sound"), 1), false);
                sound(&e)
            })
            .collect();
        assert_eq!(
            offered,
            ["shot", "blast", "slash", "zap", "bark", "throw", "rattle"],
            "the voices, then each group found once, no loops"
        );
        e.act(Action::WeaponPick(weapons::pick("sound"), -1), false);
        assert_eq!(sound(&e).as_deref(), Some("rattle"));
        e.act(Action::Save, false);
        assert!(!e.unsaved(), "the game reads any group");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_spawn_data_page_lists_the_horde_numbers_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "spawn-mod" } else { "spawn" });
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_TUNING_SPAWN".into());
            let keys: Vec<String> = e
                .data
                .as_ref()
                .map(|d| {
                    d.table
                        .entries(&d.section)
                        .into_iter()
                        .map(|x| x.key)
                        .collect()
                })
                .unwrap_or_default();
            assert_eq!(
                keys,
                [
                    "rate",
                    "growth",
                    "top",
                    "horde_every",
                    "horde",
                    "horde_growth",
                    "bank",
                    "release",
                    "straggler",
                    "straggler_time",
                    "per_player"
                ],
                "modding {modding}"
            );
        }
    }

    #[test]
    fn the_leader_data_page_lists_the_turned_players_numbers_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "leader-mod" } else { "leader" });
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_TUNING_LEADER".into());
            let keys: Vec<String> = e
                .data
                .as_ref()
                .map(|d| {
                    d.table
                        .entries(&d.section)
                        .into_iter()
                        .map(|x| x.key)
                        .collect()
                })
                .unwrap_or_default();
            assert_eq!(
                keys,
                [
                    "respawn_pick",
                    "respawn_min_tiles",
                    "swarm",
                    "speed",
                    "call",
                    "chase"
                ],
                "modding {modding}"
            );
        }
    }

    #[test]
    fn the_photo_data_page_sets_the_night_in_photos_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding {
                "highlights-mod"
            } else {
                "highlights"
            });
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_TUNING_PHOTO".into());
            let entries = e
                .data
                .as_ref()
                .map(|d| d.table.entries(&d.section))
                .unwrap_or_default();
            let keys: Vec<&str> = entries.iter().map(|x| x.key.as_str()).collect();
            assert_eq!(
                keys,
                [
                    "walk",
                    "highlights",
                    "spacing",
                    "moment",
                    "kill",
                    "damage",
                    "blast",
                    "blast_min",
                    "burst",
                    "heavy",
                    "close",
                    "close_hp",
                    "least"
                ],
                "modding {modding}"
            );
            assert!(
                entries.iter().all(|x| !x.comment.is_empty()),
                "each has help, modding {modding}"
            );
        }
    }

    #[test]
    fn the_camp_data_page_lists_the_camping_numbers_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "camp-mod" } else { "camp" });
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_TUNING_CAMP".into());
            let keys: Vec<String> = e
                .data
                .as_ref()
                .map(|d| {
                    d.table
                        .entries(&d.section)
                        .into_iter()
                        .map(|x| x.key)
                        .collect()
                })
                .unwrap_or_default();
            assert_eq!(
                keys,
                ["after", "radius", "every", "wave", "grow", "ring", "over"],
                "modding {modding}"
            );
        }
    }

    #[test]
    fn an_effect_can_be_set_on_the_ground_and_off_it_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding {
                "ground-fx-mod"
            } else {
                "ground-fx"
            });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            let row = |e: &Editor| {
                let d = e.data.as_ref().unwrap();
                let lines = d.table.entries(&d.section);
                lines.iter().position(|l| l.key == "ground")
            };
            e.switch_to("DATA_EFFECTS_PLAYER_RISES".into());
            assert_eq!(row(&e), None, "modding {modding}");
            e.act(Action::DataAdd, false);
            e.set_text("ground");
            e.key(Key::Enter);
            assert!(row(&e).is_some(), "modding {modding}");
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            e.switch_to("DATA_EFFECTS_ZOMBIE_RISES".into());
            let at = row(&e).expect("the game's own stands on the ground");
            e.act(Action::DataRemove(at), false);
            assert_eq!(row(&e), None, "modding {modding}");
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it without");
        }
    }

    #[test]
    fn any_weapon_can_be_set_to_soak_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "soak-mod" } else { "soak" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_SHOTGUN".into());
            let stat = |k: &str| {
                last_harvest_game::weapon_stats()
                    .iter()
                    .position(|s| s.0 == k)
                    .unwrap()
            };
            let text = |e: &Editor| e.data.as_ref().unwrap().table.text.clone();
            for key in ["soak", "soak_burn"] {
                assert!(
                    e.buttons()
                        .iter()
                        .any(|b| b.action == Action::WeaponStep(stat(key), 1)),
                    "{key}, modding {modding}"
                );
            }
            e.act(Action::WeaponType(stat("soak")), false);
            e.set_text("soak 3");
            e.key(Key::Enter);
            e.act(Action::WeaponType(stat("soak_burn")), false);
            e.set_text("soak_burn 2");
            e.key(Key::Enter);
            let levels = last_harvest_game::weapon_levels(&text(&e), "shotgun").unwrap();
            assert_eq!(
                (
                    levels.stats[stat("soak")].2[0],
                    levels.stats[stat("soak_burn")].2[0]
                ),
                (3.0, 2.0),
                "modding {modding}"
            );
            buttons_fit(&e);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            for (page, key) in [
                ("DATA_TUNING_WEAPONS", "soak_spread"),
                ("DATA_TUNING_WEAPONS", "soak_blast"),
                ("DATA_EFFECTS_COLORS", "soak"),
            ] {
                e.switch_to(page.into());
                let row = e
                    .data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .iter()
                            .position(|l| l.key == key)
                    })
                    .unwrap_or_else(|| panic!("{page} lists {key}"));
                let edits = |a: &Action| matches!(*a, Action::DataStep(r, _) | Action::DataEdit(r) | Action::DataColor(r, _) if r == row);
                for _ in 0..4 {
                    if !e.buttons().iter().any(|b| edits(&b.action)) {
                        e.act(Action::DataPage(1), false);
                    }
                }
                assert!(
                    e.buttons().iter().any(|b| edits(&b.action)),
                    "{page} {key}, modding {modding}"
                );
                buttons_fit(&e);
            }
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn how_zombies_go_down_is_picked_by_cause_in_both_editors_and_kill_plays_it() {
        use last_harvest_game::{CAUSES, Cause, Death};
        for modding in [false, true] {
            let dir = tmp().join(format!("deaths-{modding}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_EFFECTS_DEATHS".into());
            let rows = |e: &Editor| e.data.as_ref().unwrap().table.entries("deaths");
            assert_eq!(rows(&e).iter().map(|r| &*r.key).collect::<Vec<_>>(), CAUSES);
            let fire = Cause::Fire as usize;
            for row in 0..CAUSES.len() {
                assert!(
                    e.buttons()
                        .iter()
                        .any(|b| b.action == Action::DataChoice(row, 1)),
                    "row {row}, modding {modding}"
                );
            }
            assert!(
                !e.buttons()
                    .iter()
                    .any(|b| b.action == Action::Ask(Ask::Copy))
            );
            buttons_fit(&e);
            let mut seen = Vec::new();
            for _ in Death::ALL {
                e.act(Action::DataChoice(fire, 1), false);
                seen.push(rows(&e)[fire].value.clone());
            }
            seen.sort();
            let mut all = Death::ALL.map(Death::name);
            all.sort();
            assert_eq!(seen, all, "it steps through every style");
            while rows(&e)[fire].value != "soil" {
                e.act(Action::DataChoice(fire, -1), false);
            }
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            let mut shown = Vec::new();
            for _ in Cause::ALL {
                e.act(Action::KillBy, false);
                assert_eq!(e.strike.take(), Some(true));
                shown.push((e.cause, e.death()));
            }
            assert_eq!(
                shown,
                [
                    (Cause::Cut, Death::Split),
                    (Cause::Blast, Death::Flung),
                    (Cause::Fire, Death::Soil),
                    (Cause::Shot, Death::Knees),
                ],
                "modding {modding}"
            );
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn the_weapon_page_rewrites_only_the_lines_it_changes() {
        let dir = tmp().join("weapon");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_POWERUPS_PISTOL".into());
        assert!(e.data.as_ref().is_some_and(|d| d.weapon.is_some()));
        buttons_fit(&e);
        let text = |e: &Editor| e.data.as_ref().unwrap().table.text.clone();
        let stat = |k: &str| {
            last_harvest_game::weapon_stats()
                .iter()
                .position(|s| s.0 == k)
                .unwrap()
        };
        let start = text(&e);
        e.act(Action::WeaponStep(stat("damage"), 1), false);
        assert_eq!(
            text(&e),
            start.replacen("damage    12 14 14", "damage 13 14 14", 1)
        );
        e.act(Action::WeaponLevel(3), false);
        e.act(Action::WeaponStep(stat("range"), -1), false);
        assert!(
            text(&e).contains("\nrange 150 150 149 150\n"),
            "a short list grows only to keep the levels after"
        );
        let gun = last_harvest_game::weapon_behaviours()
            .iter()
            .position(|b| *b == "gun")
            .unwrap();
        e.act(Action::WeaponDoes(gun), false);
        e.act(Action::WeaponPick(weapons::pick("effect"), 1), false);
        e.act(Action::WeaponPick(weapons::pick("sound"), -1), false);
        e.act(Action::WeaponMax(1), false);
        assert!(text(&e).contains("max 9\n") && text(&e).contains("pierce    0 0 0 0 1 1 1 1\noutside   0\ndoes gun\neffect muzzle_pistol\nsound throw\n\n"), "{}", text(&e));
        let pattern = |e: &Editor| {
            e.data
                .as_ref()
                .and_then(|d| {
                    d.table
                        .entries(&d.section)
                        .into_iter()
                        .find(|l| l.key == "pattern")
                })
                .map(|l| l.value)
        };
        e.act(Action::WeaponPick(weapons::pick("pattern"), -1), false);
        assert_eq!(
            pattern(&e).as_deref(),
            Some("spray"),
            "the patterns step from burst"
        );
        e.act(Action::WeaponPick(weapons::pick("pattern"), 1), false);
        assert_eq!(pattern(&e).as_deref(), Some("burst"));
        let targets = |e: &Editor| {
            e.data
                .as_ref()
                .and_then(|d| {
                    d.table
                        .entries(&d.section)
                        .into_iter()
                        .find(|l| l.key == "targets")
                })
                .map(|l| l.value)
        };
        e.act(Action::WeaponPick(weapons::pick("targets"), -1), false);
        assert_eq!(
            targets(&e).as_deref(),
            Some("same"),
            "the targets step from each"
        );
        e.key(Key::Undo);
        let line = |e: &Editor, k: &str| {
            e.data
                .as_ref()
                .and_then(|d| d.table.entries(&d.section).into_iter().find(|l| l.key == k))
                .map(|l| l.value)
        };
        e.act(Action::WeaponPick(weapons::pick("aim"), -1), false);
        e.act(Action::WeaponPick(weapons::pick("homing"), 1), false);
        e.act(Action::WeaponPick(weapons::pick("explode"), 1), false);
        assert_eq!(
            [line(&e, "aim"), line(&e, "homing"), line(&e, "explode")]
                .map(|v| v.unwrap_or_default()),
            ["random", "60", "8"]
        );
        assert!(
            last_harvest_game::weapon_levels(&text(&e), "pistol").is_ok(),
            "the game reads what the pickers wrote"
        );
        buttons_fit(&e);
        e.key(Key::Undo);
        e.key(Key::Undo);
        e.key(Key::Undo);
        let gap = stat("gap");
        e.act(Action::WeaponStep(gap, -1), false);
        assert!(
            text(&e).contains("\ngap 0.14 0.12 0.0 0.08 0.065"),
            "the gap steps at the picked level: {}",
            text(&e)
        );
        e.key(Key::Undo);
        e.key(Key::Undo);
        e.key(Key::Undo);
        assert_eq!(
            e.data.as_ref().unwrap().weapon.as_ref().unwrap().preview[0]
                .0
                .as_deref(),
            Some("muzzle_pistol")
        );
        e.act(Action::WeaponType(stat("area")), false);
        e.set_text("area 24");
        e.key(Key::Enter);
        let levels = last_harvest_game::weapon_levels(&text(&e), "pistol").unwrap();
        let at = |k: &str| levels.stats[stat(k)].2.clone();
        assert_eq!(
            (
                levels.max,
                at("damage")[0],
                at("range")[1..4].to_vec(),
                at("range")[8],
                at("area")[8]
            ),
            (9, 13.0, vec![150.0, 149.0, 150.0], 150.0, 24.0)
        );
        e.act(Action::WeaponPick(weapons::pick("sound"), 0), false);
        assert!(!text(&e).contains("sound throw"), "Own drops the line");
        buttons_fit(&e);
        e.act(Action::WeaponLines, false);
        assert!(
            e.buttons()
                .iter()
                .any(|b| matches!(b.action, Action::DataStep(..))),
            "Lines shows the data page"
        );
        buttons_fit(&e);
        e.act(Action::Save, false);
        assert!(!e.unsaved(), "the game reads it");
        for _ in 0..8 {
            e.key(Key::Undo);
        }
        assert_eq!(
            text(&e),
            start,
            "each change undoes, and the rest of the file stays as written"
        );
        e.key(Key::Redo);
        assert!(text(&e).contains("damage 13 14 14"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn try_it_hands_the_game_the_section_as_edited_at_the_picked_level() {
        let dir = tmp().join("weapon-try");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_POWERUPS_PISTOL".into());
        let damage = last_harvest_game::weapon_stats()
            .iter()
            .position(|s| s.0 == "damage")
            .unwrap();
        e.act(Action::WeaponLevel(3), false);
        e.act(Action::WeaponStep(damage, 1), false);
        assert!(e.unsaved());
        e.act(Action::WeaponTry, false);
        let setup = last_harvest_game::RangeSetup::read(
            &e.tried.take().expect("Try it asks for the range"),
        )
        .unwrap();
        assert_eq!((setup.weapon.as_str(), setup.level), ("pistol", 3));
        assert!(
            setup
                .section
                .as_deref()
                .is_some_and(|s| s.starts_with("[pistol]\n") && s.contains("damage 12 14 15")),
            "unsaved changes too: {setup:?}"
        );
        assert!(
            setup
                .section
                .as_deref()
                .is_some_and(|s| s.contains("pattern   burst")
                    && s.contains("targets   each")
                    && s.contains("\ngap ")),
            "the burst and its targets too"
        );
        let effects = setup.effects.as_deref().unwrap_or_default();
        assert!(
            effects.contains("[bullet]\n")
                && effects.contains("[pistol_shot]\n")
                && effects.contains("tracer SHOT_TRACER"),
            "and the shot style its bullets fly as: {effects}"
        );
        e.act(Action::WeaponLines, false);
        e.act(Action::WeaponTry, false);
        assert!(e.tried.is_some(), "the lines view tries it too");
        e.tried = None;
        e.act(Action::WeaponLines, false);
        e.act(Action::WeaponType(damage), false);
        e.set_text("damage lots");
        e.key(Key::Enter);
        e.act(Action::WeaponTry, false);
        assert!(
            e.tried.is_none(),
            "a section the game won't read isn't tried"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_data_page_undoes_and_redoes_each_edit() {
        let dir = tmp().join("data-undo");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_TUNING_PLAYER".into());
        let text = |e: &Editor| e.data.as_ref().unwrap().table.text.clone();
        let (start, rows) = (
            text(&e),
            e.data
                .as_ref()
                .map(|d| d.table.entries(&d.section).len())
                .unwrap(),
        );
        e.act(Action::DataStep(0, 1), false);
        let stepped = text(&e);
        e.act(Action::DataRemove(1), false);
        assert_eq!(
            e.data.as_ref().map(|d| d.table.entries(&d.section).len()),
            Some(rows - 1)
        );
        e.key(Key::Undo);
        assert_eq!(text(&e), stepped, "a removed line comes back");
        e.key(Key::Undo);
        assert_eq!(text(&e), start);
        e.key(Key::Redo);
        assert_eq!(text(&e), stepped);
        e.act(Action::DataEdit(1), false);
        e.set_text("52");
        e.key(Key::Enter);
        let typed = text(&e);
        e.key(Key::Redo);
        assert!(
            typed != stepped && text(&e) == typed,
            "a new edit drops what was left to redo"
        );
        e.key(Key::Undo);
        assert_eq!(text(&e), stepped);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn opening_what_wont_load_keeps_the_data_page_and_its_edits() {
        let dir = tmp().join("data-keep");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("BROKEN")).unwrap();
        std::fs::write(dir.join("BROKEN/0.png"), b"not a png").unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_TUNING_PLAYER".into());
        e.act(Action::DataStep(0, 1), false);
        e.open("BROKEN");
        assert_eq!(e.sprite.name, "DATA_TUNING_PLAYER");
        assert!(
            e.data.as_ref().is_some_and(|d| d.dirty),
            "the unsaved table edits stay"
        );
        e.open("HOUSE");
        assert!(e.data.is_none() && e.data_link.as_deref() == Some("DATA_PROPS_HOUSE"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_mod_editor_makes_a_prop_from_its_name() {
        let dir = tmp().join("mod-prop");
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.set_modding();
        assert!(
            e.names.iter().any(|(n, _)| n == "DATA_TUNING_DRIVER"),
            "the card editor's data page lists collection day's numbers"
        );
        e.act(Action::Ask(Ask::New), false);
        e.set_text("PROP_POST");
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "PROP_POST");
        assert!(
            e.is_prop() && e.open_prop_fields().is_some(),
            "a prop, not a card"
        );
        e.act(Action::Save, false);
        assert!(dir.join("props/post.prop.png").exists());
    }

    #[test]
    fn a_powerups_zone_and_unlock_step_through_their_words_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding { "choices-mod" } else { "choices" });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_MOLOTOV".into());
            if e.data.as_ref().is_some_and(|d| d.weapon.is_some()) {
                e.act(Action::WeaponLines, false);
            }
            let row = |e: &Editor, key: &str| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .iter()
                            .position(|l| l.key == key)
                    })
                    .unwrap()
            };
            let value = |e: &Editor, key: &str| {
                e.data
                    .as_ref()
                    .map(|d| d.table.entries(&d.section)[row(e, key)].value.clone())
                    .unwrap()
            };
            let (zone, unlock) = (row(&e, "zone"), row(&e, "unlock"));
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::DataChoice(zone, 1)),
                "modding {modding}"
            );
            buttons_fit(&e);
            assert_eq!(value(&e, "zone"), "far");
            e.act(Action::DataChoice(zone, 1), false);
            assert_eq!(value(&e, "zone"), "ahead", "it wraps round");
            e.act(Action::DataChoice(zone, -1), false);
            assert_eq!(value(&e, "zone"), "far");
            let picked: Vec<String> = (0..last_harvest_game::unlock_conditions().len())
                .map(|_| {
                    e.act(Action::DataChoice(unlock, 1), false);
                    value(&e, "unlock")
                })
                .collect();
            assert!(
                picked.iter().any(|v| v.starts_with("breakers "))
                    && picked.iter().any(|v| v.starts_with("breaker_dawns "))
                    && picked.iter().any(|v| v == "start"),
                "{picked:?}"
            );
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads every step");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn a_weapon_is_made_one_players_own_in_both_editors() {
        for modding in [false, true] {
            let dir = tmp().join(if modding {
                "player-weapon-mod"
            } else {
                "player-weapon"
            });
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            for id in ["kd", "jo"] {
                e.act(Action::Ask(Ask::New), false);
                e.set_text(&format!("player card {id}"));
                e.key(Key::Enter);
                e.act(Action::Save, false);
            }
            assert_eq!(e.player_ids(), ["jo", "kd"], "modding {modding}");
            e.switch_to("DATA_POWERUPS_CROWS".into());
            let pick = weapons::pick("player");
            let player = |e: &Editor| {
                e.data
                    .as_ref()
                    .and_then(|d| {
                        d.table
                            .entries(&d.section)
                            .into_iter()
                            .find(|l| l.key == "player")
                    })
                    .map(|l| l.value)
            };
            assert!(
                !e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1)),
                "not on the first tab"
            );
            e.act(Action::WeaponTab(weapons::tab_of(pick)), false);
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::WeaponPick(pick, 1))
            );
            buttons_fit(&e);
            e.act(Action::WeaponPick(pick, 1), false);
            e.act(Action::WeaponPick(pick, 1), false);
            assert_eq!(player(&e).as_deref(), Some("kd"));
            e.act(Action::WeaponLines, false);
            let row = e
                .data
                .as_ref()
                .and_then(|d| {
                    d.table
                        .entries(&d.section)
                        .iter()
                        .position(|l| l.key == "player")
                })
                .unwrap();
            e.act(Action::DataPage(1), false);
            assert!(
                e.buttons()
                    .iter()
                    .any(|b| b.action == Action::DataChoice(row, 1)),
                "the lines step it too"
            );
            e.act(Action::DataChoice(row, 1), false);
            assert_eq!(player(&e).as_deref(), Some("jo"), "it wraps round");
            e.act(Action::DataChoice(row, -1), false);
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "the game reads it");
            let starts = |e: &mut Editor, id: &str| {
                e.switch_to(format!("PLAYER_CARD_{}_FRONT", id.to_ascii_uppercase()));
                e.weapon_labels().iter().any(|(w, _)| w == "crows")
            };
            assert!(
                starts(&mut e, "kd") && !starts(&mut e, "jo"),
                "only its player can start with it"
            );
            e.switch_to("DATA_POWERUPS_CROWS".into());
            e.act(Action::WeaponLines, false);
            e.act(Action::WeaponPick(pick, 0), false);
            assert_eq!(player(&e), None, "Everyone takes the line out");
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }

    #[test]
    fn a_shot_style_steps_its_color_through_the_palette_and_the_weapon_page_shows_it() {
        let dir = tmp().join("shot-style");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_POWERUPS_PISTOL".into());
        let shown = |e: &Editor| {
            e.data
                .as_ref()
                .and_then(|d| d.weapon.as_ref())
                .and_then(|w| w.shot)
        };
        assert_eq!(
            shown(&e),
            last_harvest_game::shot_named(
                last_harvest_game::built_in_table("effects.txt").unwrap(),
                Some("pistol_shot")
            ),
            "the pistol fires its own style"
        );
        e.act(Action::WeaponStyle, false);
        assert_eq!(
            e.sprite.name, "DATA_EFFECTS_PISTOL_SHOT",
            "Style opens its bullet's section"
        );
        let d = e.data.as_ref().unwrap();
        let row = d
            .table
            .entries(&d.section)
            .iter()
            .position(|l| l.key == "color")
            .unwrap();
        assert!(
            e.buttons()
                .iter()
                .any(|b| b.action == Action::DataColor(row, 1))
                && !e
                    .buttons()
                    .iter()
                    .any(|b| b.action == Action::DataStep(row, 1))
        );
        buttons_fit(&e);
        let palette = sprite::palette();
        let hex = |c: [u8; 4]| format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2]);
        let color = |e: &Editor| {
            e.data
                .as_ref()
                .map(|d| d.table.entries(&d.section)[row].value.clone())
                .unwrap()
        };
        let at = palette
            .iter()
            .position(|c| hex(*c) == color(&e))
            .expect("the game's own color is the palette's");
        e.act(Action::DataColor(row, 1), false);
        assert_eq!(color(&e), hex(palette[(at + 1) % palette.len()]));
        e.act(Action::DataColor(row, -1), false);
        e.act(Action::DataColor(row, -1), false);
        assert_eq!(
            color(&e),
            hex(palette[(at + palette.len() - 1) % palette.len()])
        );
        e.act(Action::Save, false);
        assert!(!e.unsaved(), "the game reads it");
        e.switch_to("DATA_POWERUPS_PISTOL".into());
        let [r, g, b, _] = palette[(at + palette.len() - 1) % palette.len()];
        assert_eq!(
            shown(&e).map(|s| s.color),
            Some([r, g, b].map(|v| v as f32 / 255.0)),
            "the weapon page shows the saved style"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_shot_style_steps_its_sprites_and_paints_them_and_the_weapon_page_draws_them() {
        let dir = tmp().join("shot-sprites");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_POWERUPS_SHOTGUN".into());
        let art = |e: &Editor| {
            e.data
                .as_ref()
                .and_then(|d| d.weapon.as_ref())
                .map(|w| w.shot_art.iter().map(|f| f.len()).collect::<Vec<_>>())
                .unwrap()
        };
        assert_eq!(
            art(&e),
            [1, 3, 3, 2],
            "the pellet's tracer, spark, smoke and flare frames"
        );
        e.act(Action::WeaponStyle, false);
        assert_eq!(e.sprite.name, "DATA_EFFECTS_SHOTGUN_PELLET");
        let d = e.data.as_ref().unwrap();
        let row = d
            .table
            .entries(&d.section)
            .iter()
            .position(|l| l.key == "tracer")
            .unwrap();
        assert!(
            e.buttons()
                .iter()
                .any(|b| b.action == Action::DataSprite(row, 1))
                && e.buttons()
                    .iter()
                    .any(|b| b.action == Action::DataPaint(row))
        );
        buttons_fit(&e);
        let value = |e: &Editor| {
            e.data
                .as_ref()
                .map(|d| d.table.entries(&d.section)[row].value.clone())
                .unwrap()
        };
        e.act(Action::DataSprite(row, 1), false);
        let next = value(&e);
        assert_ne!(next, "SHOT_PELLET");
        assert!(
            !next.starts_with(sprite::DATA_PREFIX) && !next.starts_with(sprite::CARD_PREFIX),
            "only sprites: {next}"
        );
        e.act(Action::DataSprite(row, -1), false);
        assert_eq!(value(&e), "SHOT_PELLET");
        e.act(Action::Save, false);
        e.act(Action::DataPaint(row), false);
        assert_eq!(
            e.sprite.name, "SHOT_PELLET",
            "Paint opens the sprite to draw"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_sprite_links_to_the_data_that_says_how_it_plays() {
        let mut e = editor_on("HOUSE");
        assert_eq!(e.data_link.as_deref(), Some("DATA_PROPS_HOUSE"));
        e.act(Action::Data, false);
        assert_eq!(e.sprite.name, "DATA_PROPS_HOUSE");
        e.switch_to("SLASH".into());
        assert_eq!(e.data_link.as_deref(), Some("DATA_EFFECTS_SLASH"));
        e.switch_to("PLAYER_FRONT".into());
        assert_eq!(e.data_link, None);
    }

    #[test]
    fn a_crop_piece_says_where_it_stands_in_a_run_and_links_to_its_ground() {
        let e = editor_on("CORN_TOP");
        assert_eq!(
            e.crop_role().as_deref(),
            Some("Crop: north end of a Corn run (ground c)")
        );
        assert_eq!(e.data_link.as_deref(), Some("DATA_GROUND__63"));
        assert_eq!(
            editor_on("CORN").crop_role().as_deref(),
            Some("Crop: middle of a Corn run on the map only (ground c)")
        );
        assert_eq!(
            editor_on("CORN_BOTTOM").crop_role().as_deref(),
            Some("Crop: south end of a Corn run; in 3D, middle and south end (ground c)")
        );
        assert_eq!(
            editor_on("SOIL").crop_role(),
            None,
            "a ground's tile stacks nothing"
        );
    }

    #[test]
    fn a_slab_floats_as_set() {
        let mut e = editor();
        coarsest(&mut e);
        e.act(Action::Stand(1), false);
        e.act(Action::Float(1), true);
        buttons_fit(&e);
        assert_eq!(
            e.stand(),
            Stand::Slab {
                height: e.height,
                lift: 8.0
            }
        );
        assert_eq!(e.stand_text(), format!("slab {} float 8", e.height));
        assert_eq!(sprite::parse_stand(&e.stand_text()), Some(e.stand()));
    }

    #[test]
    fn every_catalog_sprite_opens_and_saves_with_its_stand() {
        let dir = tmp().join("stands");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let catalog = dir.join("art.txt");
        let text = include_str!("../../game/art.txt");
        std::fs::write(&catalog, text).unwrap();
        let mut e = editor_in(&dir.join("sprites"), catalog.clone());
        let read = |name: &str| sprite::read_stand(&dir.join("sprites"), &catalog, name);
        let mut wrong = Vec::new();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let Some(name) = line.split_whitespace().next() else {
                continue;
            };
            e.open(name);
            assert_eq!(e.sprite.name, name);
            let was = read(name);
            e.dirty = true;
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "{name}: {:?}", e.status);
            assert_eq!(read(name), was, "{name}, its stand untouched");
            let Some(was) = was else { continue };
            // Written back from what the editor holds, so a stand it misreads shows.
            e.stand_touched = true;
            e.act(Action::Save, false);
            let mut want = was.clone();
            if was == "turned" {
                want = format!("turned {}", e.outline_width());
            }
            let now = read(name).unwrap();
            if now != want {
                wrong.push(format!("{name}: {was} became {now}"));
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn turned_stands_up_the_east_view_alone() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let mut e = editor();
        coarsest(&mut e);
        e.act(Action::Stand(TURNED), false);
        let outline = e.outline_width();
        assert_eq!(
            e.depth, outline,
            "it starts as thick as it is seen from above"
        );
        e.act(Action::Depth(1), false);
        assert_eq!(
            (e.view, e.stand_text()),
            (Some(1), format!("turned {}", outline + 1.0)),
            "it opens the east view to draw, its depth as set"
        );
        for _ in 0..8 {
            e.act(Action::AddFrame, false);
        }
        buttons_fit(&e);
        let views: Vec<Action> = e
            .buttons()
            .iter()
            .map(|b| b.action)
            .filter(|a| matches!(a, Action::View(_) | Action::AddView(FOOTPRINT)))
            .collect();
        assert_eq!(views, [Action::View(1)], "only the east view shows");
        let n = e.surfaces().len();
        e.set_live((0..n).map(|i| Art(i as u16)).collect());
        assert_eq!(
            e.stand(),
            Stand::Turned {
                east: Art(e.sprite.frames.len() as u16 + 1),
                depth: Some(outline + 1.0)
            }
        );
    }

    #[test]
    fn j_and_k_walk_the_list_and_h_and_l_the_frames() {
        let mut e = editor();
        let at = |e: &Editor| {
            e.names
                .iter()
                .position(|(n, _)| *n == e.sprite.name)
                .unwrap()
        };
        let start = at(&e);
        e.key(Key::Char('j'));
        assert_eq!(at(&e), start + 1);
        e.key(Key::Char('k'));
        e.key(Key::Char('k'));
        assert_eq!(at(&e), start - 1);
        e.act(Action::AddFrame, false);
        e.key(Key::Char('h'));
        assert_eq!(e.frame, 0);
        e.key(Key::Char('l'));
        assert_eq!(e.frame, 1);
    }

    #[test]
    fn switching_away_from_changes_asks_first() {
        let mut e = editor();
        click_pixel(&mut e, 0, 0);
        let name = e.sprite.name.clone();
        e.key(Key::Char('j'));
        assert_eq!(e.sprite.name, name, "still here until a choice is made");
        assert!(e.pending.is_some());
        e.key(Key::Char('b'));
        assert!(e.pending.is_some(), "other keys wait");
        e.key(Key::Escape);
        assert!(e.pending.is_none() && e.dirty && e.sprite.name == name);
        e.key(Key::Char('j'));
        e.key(Key::Char('d'));
        assert_ne!(e.sprite.name, name);
        assert!(!e.dirty);
    }

    /// The mod editor's store of changes to the game's own sprites, kept in memory as the browser keeps them.
    #[derive(Default)]
    struct OwnOnly(std::cell::RefCell<std::collections::BTreeMap<String, String>>);

    impl crate::store::own::Keyed for OwnOnly {
        fn get(&self, key: &str) -> Option<String> {
            self.0.borrow().get(key).cloned()
        }
        fn set(&self, key: &str, value: &str) -> Result<(), String> {
            self.0.borrow_mut().insert(key.into(), value.into());
            Ok(())
        }
        fn remove(&self, key: &str) -> Result<(), String> {
            self.0.borrow_mut().remove(key);
            Ok(())
        }
        fn keys(&self) -> Vec<String> {
            self.0.borrow().keys().cloned().collect()
        }
    }

    impl crate::store::Store for OwnOnly {
        fn names(&self) -> Vec<(String, bool)> {
            crate::store::own::names(self)
        }
        fn read(&self, name: &str, file: &str) -> Option<Vec<u8>> {
            crate::store::own::read(self, name, file)
        }
        fn load(&self, name: &str) -> Option<Sprite> {
            crate::store::own::load(self, name)
        }
        fn save(&self, sprite: &Sprite) -> Result<(), String> {
            crate::store::own::save(self, sprite)
        }
        fn stand(&self, name: &str) -> Option<String> {
            crate::store::own::stand(self, name)
        }
        fn save_stand(&self, name: &str, how: &str) -> Result<(), String> {
            crate::store::own::save_stand(self, name, how)
        }
        fn history(&self, _name: &str) -> Option<(Vec<crate::history::Commit>, bool)> {
            None
        }
        fn version(&self, _id: &str, _name: &str, _file: &str) -> Option<Vec<u8>> {
            None
        }
        fn sprite_files(&self) -> Vec<(String, Vec<u8>)> {
            crate::store::own::files(self)
        }
        fn delete_change(&self, name: &str) -> Result<(), String> {
            crate::store::own::delete(self, name)
        }
    }

    #[test]
    fn the_mod_editor_opens_every_game_sprite_blank_and_saves_only_its_no_3d_colors() {
        let mut e = Editor::new(Box::<OwnOnly>::default(), "");
        e.set_modding();
        let names: Vec<String> = e.names.iter().map(|(n, _)| n.clone()).collect();
        assert!(names.len() > 100, "the catalog lists");
        for name in &names {
            e.open(name);
            assert_eq!(&e.sprite.name, name);
            assert!(
                e.sprite
                    .frames
                    .iter()
                    .all(|f| f.px.iter().all(|p| p[3] == 0)),
                "{name} opens blank"
            );
            e.draw(&mut Canvas::default());
        }
        e.open("HOUSE");
        e.color = [0x5A, 0x6E, 0x3C, 255];
        e.act(Action::ClearIn3d, false);
        e.act(Action::Save, false);
        let paths: Vec<String> = e.store.sprite_files().into_iter().map(|(p, _)| p).collect();
        assert_eq!(paths, ["sprites/HOUSE/clear.txt"], "{:?}", e.status);
        assert!(e.names.iter().any(|(n, changed)| n == "HOUSE" && *changed));
        assert!(
            !e.buttons().iter().any(|b| b.action == Action::Delete),
            "the card editor's Delete is in its toolbar"
        );
        e.delete_card();
        e.delete_card();
        assert!(e.store.sprite_files().is_empty(), "{:?}", e.status);
    }

    #[test]
    fn the_mod_editor_locks_a_game_sprite_to_its_settings_until_asked_to_draw() {
        let mut e = Editor::new(Box::<OwnOnly>::default(), "");
        e.set_modding();
        let names: Vec<String> = e.names.iter().map(|(n, _)| n.clone()).collect();
        for name in &names {
            e.open(name);
            if e.game.is_empty() {
                continue;
            }
            assert!(e.settings_only(), "{name}");
            let size = |f: &Frame| (f.w, f.h);
            assert!(
                e.game.iter().map(size).eq(e.sprite.frames.iter().map(size)),
                "{name}: the art fills the canvas it stands in for"
            );
        }
        let has = |e: &Editor, a: Action| e.buttons().iter().any(|b| b.action == a);
        e.open("HOUSE");
        for a in [
            Action::Tool(Tool::Pencil),
            Action::AddFrame,
            Action::Width(1),
            Action::Coats,
            Action::Alpha(1),
            Action::Ask(Ask::Palette),
        ] {
            assert!(!has(&e, a), "{a:?}");
        }
        let before = e.sprite.frames.clone();
        e.key(Key::Char('g'));
        let middle = [CANVAS.x + CANVAS.w / 2.0, CANVAS.y + CANVAS.h / 2.0];
        e.mouse_down(middle, false, false);
        assert_eq!(e.sprite.frames, before, "a click only picks a color");
        assert!(!e.unsaved());

        e.act(Action::Stand(3), false);
        e.act(Action::Save, false);
        let paths = |e: &Editor| -> Vec<String> {
            e.store.sprite_files().into_iter().map(|(p, _)| p).collect()
        };
        assert_eq!(paths(&e), ["sprites/HOUSE/stand.txt"], "{:?}", e.status);

        e.act(Action::DrawOwn, false);
        assert!(has(&e, Action::Tool(Tool::Pencil)) && has(&e, Action::KeepGames));
        assert!(has(&e, Action::Data));
        e.act(Action::Tool(Tool::Pencil), false);
        click_pixel(&mut e, 0, 0);
        e.act(Action::Save, false);
        e.open("CAR_H");
        e.open("HOUSE");
        assert!(!e.settings_only(), "a saved drawing opens to draw on");
        e.act(Action::KeepGames, false);
        assert!(e.settings_only() && e.unsaved());
        e.key(Key::Undo);
        assert!(!e.settings_only(), "Undo brings the drawing back");
        e.act(Action::KeepGames, false);
        e.act(Action::Save, false);
        assert_eq!(paths(&e), ["sprites/HOUSE/stand.txt"], "{:?}", e.status);
    }

    struct Clearable(FsStore, std::rc::Rc<std::cell::Cell<bool>>);

    impl crate::store::Store for Clearable {
        fn names(&self) -> Vec<(String, bool)> {
            self.0.names()
        }
        fn read(&self, name: &str, file: &str) -> Option<Vec<u8>> {
            self.0.read(name, file)
        }
        fn save(&self, sprite: &Sprite) -> Result<(), String> {
            self.0.save(sprite)
        }
        fn stand(&self, name: &str) -> Option<String> {
            self.0.stand(name)
        }
        fn save_stand(&self, name: &str, how: &str) -> Result<(), String> {
            self.0.save_stand(name, how)
        }
        fn history(&self, name: &str) -> Option<(Vec<crate::history::Commit>, bool)> {
            self.0.history(name)
        }
        fn version(&self, id: &str, name: &str, file: &str) -> Option<Vec<u8>> {
            self.0.version(id, name, file)
        }
        fn clear_all(&self) -> Result<(), String> {
            self.1.set(true);
            Ok(())
        }
    }

    #[test]
    fn new_pack_asks_first_and_clears_only_on_a_yes() {
        let dir = tmp();
        let cleared = std::rc::Rc::new(std::cell::Cell::new(false));
        let store = Clearable(
            FsStore {
                dir: dir.clone(),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            },
            cleared.clone(),
        );
        let mut e = Editor::new(Box::new(store), "BARREL");
        click_pixel(&mut e, 0, 0);
        e.new_pack();
        e.key(Key::Char('j'));
        e.key(Key::Char('b'));
        assert!(
            e.clearing && !cleared.get(),
            "other keys wait, and nothing goes yet"
        );
        e.key(Key::Char('e'));
        assert!(
            e.clearing && e.export_all_asked && !cleared.get(),
            "exporting first leaves the question open"
        );
        e.key(Key::Escape);
        assert!(
            !e.clearing && !cleared.get() && e.dirty,
            "cancel changes nothing"
        );
        e.new_pack();
        e.mouse_down([clear_rect(2).x + 5.0, clear_rect(2).y + 5.0], false, false);
        assert!(!e.clearing && !cleared.get(), "a tap on Cancel closes it");
        e.new_pack();
        e.mouse_down([clear_rect(1).x + 5.0, clear_rect(1).y + 5.0], false, false);
        assert!(
            !e.clearing && cleared.get() && e.cleared,
            "a tap on Clear everything clears"
        );
        assert!(e.sprite.name.is_empty() && !e.dirty);
        let _ = std::fs::remove_dir_all(tmp());
    }

    #[test]
    fn new_pack_says_so_where_nothing_can_be_cleared() {
        let mut e = editor();
        e.new_pack();
        e.key(Key::Char('c'));
        assert!(
            e.clearing && !e.cleared,
            "a store that can't clear keeps the question open and says why"
        );
        assert!(
            e.status
                .as_ref()
                .is_some_and(|(s, _)| s.starts_with("Couldn't clear"))
        );
    }

    #[test]
    fn save_and_switch_writes_then_opens() {
        let mut e = editor();
        click_pixel(&mut e, 0, 0);
        e.key(Key::Char('j'));
        let target = e.pending.clone().unwrap();
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, target);
        assert!(tmp().join("BARREL/0.png").exists());
        let _ = std::fs::remove_dir_all(tmp());
    }

    fn at(e: &Editor, x: i32, y: i32) -> [f32; 2] {
        let (o, zoom) = e.grid();
        [
            o[0] + (x as f32 + 0.5) * zoom,
            o[1] + (y as f32 + 0.5) * zoom,
        ]
    }

    #[test]
    fn dragging_a_selection_moves_its_pixels_and_undo_puts_them_back() {
        let mut e = editor();
        let before = e.current().clone();
        let px = |e: &Editor, x, y| e.current().get(x, y).unwrap();
        let original = px(&e, 5, 8);
        e.key(Key::Char('s'));
        e.mouse_down(at(&e, 4, 7), false, false);
        e.drag(at(&e, 6, 9));
        e.mouse_up();
        assert_eq!(
            e.selection.as_ref().map(|s| (s.x, s.y, s.w, s.h)),
            Some((4, 7, 3, 3))
        );
        e.mouse_down(at(&e, 5, 8), false, false);
        e.drag(at(&e, 7, 8));
        e.mouse_up();
        e.key(Key::Enter);
        assert_eq!(px(&e, 7, 8), original);
        assert!(e.selection.is_none());
        e.key(Key::Undo);
        assert_eq!(*e.current(), before);
    }

    #[test]
    fn playing_with_a_selection_leaves_every_frames_pixels_alone() {
        let mut e = editor();
        e.act(Action::Stand(CARVE), false);
        e.sprite.frames = vec![
            Frame::blank(16, 16),
            Frame::blank(16, 16),
            Frame::blank(16, 16),
        ];
        for (i, f) in e.sprite.frames.iter_mut().enumerate() {
            f.set(1, 1, [200, 0, 0, 255]);
            f.set(5, i as i32, [0, 200, 0, 255]);
        }
        let before = e.sprite.frames.clone();
        e.frame = 0;
        e.key(Key::Char('s'));
        e.mouse_down(at(&e, 0, 0), false, false);
        e.drag(at(&e, 2, 2));
        e.mouse_up();
        e.nudge = 1;
        e.key(Key::Right);
        assert!(e.selection.as_ref().is_some_and(|s| s.float.is_some()));
        e.act(Action::Play, false);
        for _ in 0..40 {
            e.tick(1.0 / e.fps);
        }
        e.act(Action::Play, false);
        assert_eq!(e.sprite.frames[1], before[1]);
        assert_eq!(e.sprite.frames[2], before[2]);
        assert_eq!(
            e.sprite.frames[0].get(1, 1),
            Some(before[0].get(0, 0).unwrap()),
            "the pixel it moved stays on the frame it was moved on"
        );
        assert_eq!(e.sprite.frames[0].get(2, 1), Some([200, 0, 0, 255]));
        let mut e = editor();
        e.sprite.frames = before.clone();
        e.frame = 1;
        e.key(Key::Char('s'));
        e.mouse_down(at(&e, 0, 0), false, false);
        e.drag(at(&e, 2, 2));
        e.mouse_up();
        e.act(Action::Play, false);
        e.tick(3.0 / e.fps);
        e.act(Action::Play, false);
        assert_eq!(
            e.sprite.frames, before,
            "a selection with nothing moved changes nothing either"
        );
    }

    #[test]
    fn copy_then_paste_onto_a_view_and_nudge_into_place() {
        let mut e = editor();
        e.act(Action::Stand(CARVE), false);
        e.sprite.frames[0] = Frame::blank(16, 16);
        e.sprite.frames[0].set(1, 1, [200, 0, 0, 255]);
        e.key(Key::Char('s'));
        e.mouse_down(at(&e, 0, 0), false, false);
        e.drag(at(&e, 2, 2));
        e.mouse_up();
        e.key(Key::Copy);
        e.act(Action::View(0), false);
        let under = e.current().get(3, 1).unwrap();
        let beside = e.current().get(2, 0).unwrap();
        e.key(Key::Paste);
        e.nudge = 1;
        e.key(Key::Right);
        e.key(Key::Right);
        assert!(
            e.surfaces()[e.sprite.frames.len()].get(3, 1) == Some([200, 0, 0, 255]),
            "previews show it while it floats"
        );
        e.key(Key::Enter);
        let v = &e.sprite.views.as_ref().unwrap()[0];
        assert_eq!(v.get(3, 1), Some([200, 0, 0, 255]));
        assert_eq!(
            v.get(2, 0),
            Some(beside),
            "clear pixels in a paste leave what was there"
        );
        e.key(Key::Undo);
        assert_eq!(e.sprite.views.as_ref().unwrap()[0].get(3, 1), Some(under));
    }

    #[test]
    fn a_paste_from_low_on_the_sprite_lands_at_the_bottom_of_a_shorter_view() {
        let mut e = editor();
        e.sprite.frames[0] = Frame::blank(48, 32);
        e.act(Action::Stand(CARVE), false);
        e.key(Key::Char('s'));
        e.mouse_down(at(&e, 2, 18), false, false);
        e.drag(at(&e, 45, 31));
        e.mouse_up();
        e.key(Key::Copy);
        e.act(Action::View(0), false);
        e.key(Key::Paste);
        let sel = e.selection.as_ref().unwrap();
        assert_eq!(
            (sel.x, sel.y + sel.h as i32),
            (2, e.current().h as i32),
            "taller than the view, so its bottom row is the view's"
        );
        e.key(Key::Escape);
        e.key(Key::Char('s'));
        e.mouse_down(at(&e, 0, 0), false, false);
        e.drag(at(&e, 3, 3));
        e.mouse_up();
        e.key(Key::Copy);
        e.act(Action::Frame(0), false);
        e.key(Key::Paste);
        let sel = e.selection.as_ref().unwrap();
        assert_eq!(
            (sel.x, sel.y),
            (0, 0),
            "a paste that fits stays where it was copied from"
        );
    }

    #[test]
    fn the_picker_hands_back_the_tool_it_took_over_from() {
        let mut e = editor();
        e.sprite.frames[0] = Frame::blank(16, 16);
        e.sprite.frames[0].set(4, 4, [10, 200, 30, 255]);
        e.act(Action::Tool(Tool::Eraser), false);
        e.act(Action::Tool(Tool::Picker), false);
        click_pixel(&mut e, 0, 0);
        assert_eq!(
            e.tool,
            Tool::Picker,
            "a clear pixel gives no color, so it stays"
        );
        click_pixel(&mut e, 4, 4);
        assert_eq!((e.color, e.tool), ([10, 200, 30, 255], Tool::Eraser));
    }

    #[test]
    fn compare_lays_out_the_family_and_a_tap_opens_another() {
        let mut e = editor_on("KID_SIDE");
        assert!(e.compare_layout().is_none());
        e.key(Key::Char('c'));
        let names: Vec<&str> = e.family.iter().map(|(n, _)| n.as_str()).collect();
        assert!(
            ["KID_FRONT", "KID_SIDE", "KID_BACK"]
                .iter()
                .all(|n| names.contains(n)),
            "{names:?}"
        );
        let (origins, zoom) = e.compare_layout().unwrap();
        let back = e.family.iter().position(|(n, _)| n == "KID_BACK").unwrap();
        let mine = e.family.iter().position(|(n, _)| n == "KID_SIDE").unwrap();
        assert_eq!(
            e.grid(),
            (origins[mine], zoom),
            "drawing lands on the open one"
        );
        e.mouse_down(
            [origins[back][0] + zoom, origins[back][1] + zoom],
            false,
            false,
        );
        assert_eq!(e.sprite.name, "KID_BACK");
        assert!(
            e.compare && e.family.iter().any(|(n, _)| n == "KID_SIDE"),
            "still comparing, from the new one"
        );
    }

    #[test]
    fn onion_shows_the_frame_before_wrapping_round() {
        let mut e = editor();
        e.sprite.frames = vec![
            Frame::blank(16, 16),
            Frame::blank(16, 16),
            Frame::blank(16, 16),
        ];
        assert!(e.onion_frame().is_none());
        e.key(Key::Char('o'));
        e.act(Action::Frame(0), false);
        assert!(std::ptr::eq(e.onion_frame().unwrap(), &e.sprite.frames[2]));
        e.act(Action::Frame(2), false);
        assert!(std::ptr::eq(e.onion_frame().unwrap(), &e.sprite.frames[1]));
    }

    #[test]
    fn a_figure_gets_a_top_strip_that_starts_as_the_3d_view_would_color_it() {
        let mut e = editor();
        coarsest(&mut e);
        let mut f = Frame::blank(3, 4);
        for (x, y, p) in [
            (0, 0, [10, 10, 10, 255]),
            (0, 1, [250, 250, 250, 255]),
            (1, 1, [10, 10, 10, 255]),
            (1, 2, [10, 10, 10, 255]),
        ] {
            f.set(x, y, p);
        }
        e.sprite.frames = vec![f];
        e.act(Action::Stand(FIGURE), false);
        assert!(e.buttons().iter().any(|b| b.action == Action::AddTop));
        e.act(Action::AddTop, false);
        e.draw(&mut Canvas::default());
        let top = e.sprite.top.clone().unwrap();
        assert_eq!((top.w, top.h, e.view), (3, 3, Some(TOP)));
        assert_eq!(top.px[..3], top.px[6..], "the same from front to back");
        assert_eq!(e.style().depth, Some(Depth::Tops));
        assert_eq!(
            top.get(0, 0),
            Some([250, 250, 250, 255]),
            "past a one-pixel outline"
        );
        assert_eq!(
            top.get(1, 0),
            Some([10, 10, 10, 255]),
            "dark all the way down stays dark"
        );
        assert_eq!(
            top.get(2, 0),
            Some(CLEAR),
            "an empty column leaves the 3D view's own"
        );
        e.act(Action::Width(1), false);
        assert_eq!(e.view, Some(TOP), "a view can't be resized");
        e.act(Action::Frame(0), false);
        e.act(Action::Width(1), false);
        assert_eq!(
            e.sprite.top.as_ref().unwrap().w,
            4,
            "it follows the frames' width"
        );
        e.act(Action::View(TOP), false);
        e.act(Action::DeleteFrame, false);
        assert!(e.sprite.top.is_none() && e.view.is_none());
        assert_eq!(e.style(), Style::default(), "edge again");
    }

    #[test]
    fn delete_clears_the_selection_and_cut_copies_first() {
        let mut e = editor();
        coarsest(&mut e);
        e.key(Key::Char('s'));
        e.mouse_down(at(&e, 0, 0), false, false);
        e.drag(at(&e, 15, 15));
        e.mouse_up();
        e.key(Key::Cut);
        assert!(e.current().px.iter().all(|p| p[3] == 0));
        e.key(Key::Paste);
        e.key(Key::Enter);
        assert!(e.current().px.iter().any(|p| p[3] > 0));
    }

    #[test]
    fn a_footprint_is_optional_and_carves_from_its_own_outline() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let mut e = editor();
        coarsest(&mut e);
        e.act(Action::Stand(CARVE), false);
        let n = e.sprite.frames.len();
        assert_eq!(e.surfaces().len(), n + 2, "no footprint until one is added");
        assert!(
            e.buttons()
                .iter()
                .any(|b| b.action == Action::AddView(FOOTPRINT))
        );
        e.act(Action::AddView(FOOTPRINT), false);
        assert_eq!(e.view, Some(FOOTPRINT));
        assert_eq!(e.surfaces().len(), n + 3);
        e.tool = Tool::Eraser;
        click_pixel(&mut e, 3, 3);
        assert_eq!(e.sprite.footprint.as_ref().unwrap().get(3, 3), Some(CLEAR));
        assert_ne!(
            e.sprite.frames[0].get(3, 3),
            Some(CLEAR),
            "the sprite keeps its colors"
        );
        e.set_live((0..n + 3).map(|i| Art(i as u16)).collect());
        assert!(matches!(
            e.stand(),
            Stand::Carve {
                footprint: Some(_),
                ..
            }
        ));
        e.color = e.sprite.frames[0]
            .px
            .iter()
            .copied()
            .find(|p| p[3] > 0)
            .unwrap();
        e.act(Action::ClearIn3d, false);
        e.act(Action::PaintColor, false);
        e.act(Action::Coats, false);
        e.act(Action::AddCoat, false);
        let packed = e.surfaces().len();
        e.set_live((0..packed).map(|i| Art(i as u16)).collect());
        assert!(
            matches!(
                e.stand(),
                Stand::Carve {
                    footprint: Some(_),
                    ..
                }
            ),
            "3D copies and Coats rows packed after it keep it carved"
        );
        e.act(Action::Width(2), false);
        assert_eq!(e.sprite.footprint.as_ref().unwrap().w, e.sprite.frames[0].w);
        e.act(Action::View(FOOTPRINT), false);
        e.act(Action::DeleteFrame, false);
        assert!(e.sprite.footprint.is_none() && e.view.is_none());
        e.key(Key::Undo);
        assert!(e.sprite.footprint.is_some());
    }

    #[test]
    fn a_footprint_saves_and_loads_beside_the_views() {
        let mut e = editor();
        e.act(Action::Stand(CARVE), false);
        e.act(Action::AddView(FOOTPRINT), false);
        e.act(Action::Save, false);
        let back = Sprite::load(&tmp(), "BARREL").unwrap();
        assert_eq!(back.footprint, e.sprite.footprint);
        assert!(back.views.is_some());
        let _ = std::fs::remove_dir_all(tmp());
    }

    #[test]
    fn b_swaps_pencil_and_eraser_and_x_swaps_the_last_two_colors() {
        let mut e = editor();
        e.act(Action::Tool(Tool::Fill), false);
        e.key(Key::Char('b'));
        assert_eq!(e.tool, Tool::Pencil);
        e.key(Key::Char('b'));
        assert_eq!(e.tool, Tool::Eraser);
        e.key(Key::Char('b'));
        assert_eq!(e.tool, Tool::Pencil);
        let first = e.color;
        e.act(Action::Color([1, 2, 3, 255]), false);
        e.key(Key::Char('x'));
        assert_eq!(e.color, first);
        e.key(Key::Char('x'));
        assert_eq!(e.color, [1, 2, 3, 255]);
        e.key(Key::Char('e'));
        e.key(Key::Char('x'));
        assert_eq!(
            (e.color, e.tool),
            (first, Tool::Pencil),
            "a color to draw with puts the pencil back"
        );
    }

    #[test]
    fn a_prop_folds_its_roof_rows_flat_and_saves_the_fold() {
        let mut e = editor();
        coarsest(&mut e);
        e.act(Action::Stand(0), false);
        assert!(e.buttons().iter().any(|b| b.action == Action::Fold(1)));
        assert!(
            matches!(e.stand(), Stand::Prop { .. }),
            "no fold until one is set"
        );
        for _ in 0..3 {
            e.act(Action::Fold(1), false);
        }
        assert_eq!(e.stand(), Stand::Fold { rows: 3.0 });
        e.act(Action::Depth(1), false);
        assert_eq!(
            e.stand(),
            Stand::Fold { rows: 3.0 },
            "the fold sets the depth"
        );
        e.act(Action::Save, false);
        let mut back = editor();
        back.apply_stand(Some(e.stand_text()));
        assert_eq!((back.stand, back.fold), (0, 3.0));
        for _ in 0..3 {
            e.act(Action::Fold(-1), false);
        }
        assert!(
            matches!(e.stand(), Stand::Prop { .. }),
            "a fold of 0 is none"
        );
        let _ = std::fs::remove_dir_all(tmp());
    }

    #[test]
    fn a_carving_takes_a_top_and_north_and_west_views_of_its_own() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let mut e = editor();
        e.act(Action::Stand(CARVE), false);
        let n = e.sprite.frames.len();
        for v in [WEST, ROOF, NORTH] {
            assert!(e.buttons().iter().any(|b| b.action == Action::AddView(v)));
            e.act(Action::AddView(v), false);
            assert_eq!(e.view, Some(v));
        }
        let [south, east] = e.sprite.views.clone().unwrap();
        assert_eq!(
            (e.sprite.north.as_ref(), e.sprite.west.as_ref()),
            (Some(&south.mirrored()), Some(&east.mirrored())),
            "each starts as its opposite seen from behind"
        );
        assert_eq!(
            (e.surface_of(ROOF), e.surface_of(NORTH), e.surface_of(WEST)),
            (n + 2, n + 3, n + 4),
            "packed in a fixed order, whatever order they were added in"
        );
        assert_eq!(e.surfaces().len(), n + 5);
        e.set_live((0..n + 5).map(|i| Art(i as u16)).collect());
        let at = |k: usize| Some(Art(k as u16));
        assert_eq!(
            e.stand(),
            Stand::Carve {
                footprint: None,
                roof: at(n + 2),
                south: Art(n as u16),
                east: Art(n as u16 + 1),
                north: at(n + 3),
                west: at(n + 4)
            }
        );
        e.act(Action::View(NORTH), false);
        e.act(Action::Height(1), false);
        assert_eq!(
            e.sprite.west.as_ref().unwrap().h,
            e.sprite.views.as_ref().unwrap()[0].h,
            "the sides keep the carving's height"
        );
        e.act(Action::Width(1), false);
        e.act(Action::Frame(0), false);
        e.act(Action::Width(2), false);
        let f = &e.sprite.frames[0];
        assert_eq!(
            (
                e.sprite.roof.as_ref().unwrap().w,
                e.sprite.north.as_ref().unwrap().w,
                e.sprite.west.as_ref().unwrap().w
            ),
            (f.w, f.w, f.h)
        );
        e.act(Action::Save, false);
        let back = Sprite::load(&tmp(), "BARREL").unwrap();
        assert_eq!(
            (&back.roof, &back.north, &back.west),
            (&e.sprite.roof, &e.sprite.north, &e.sprite.west)
        );
        e.act(Action::View(ROOF), false);
        e.act(Action::DeleteFrame, false);
        assert!(e.sprite.roof.is_none() && e.view.is_none());
        e.key(Key::Undo);
        assert!(e.sprite.roof.is_some());
        let _ = std::fs::remove_dir_all(tmp());
    }

    #[test]
    fn lowering_then_raising_the_carving_brings_its_rows_back() {
        let mut e = editor();
        e.act(Action::Stand(CARVE), false);
        let views = e.sprite.views.clone().unwrap();
        let h = views[0].h as i32;
        e.sprite.views.as_mut().unwrap()[0].set(2, 0, [9, 9, 9, 255]);
        let marked = e.sprite.views.clone().unwrap();
        e.resize_views(h - 3);
        e.resize_views(h - 5);
        assert_eq!(e.view_height(), (h - 5) as usize);
        e.resize_views(h);
        assert_eq!(
            e.sprite.views.clone().unwrap(),
            marked,
            "every cut row is back where it was"
        );
        e.resize_views(h + 2);
        let grown = &e.sprite.views.as_ref().unwrap()[0];
        assert_eq!(
            grown.get(2, 0),
            Some([9, 9, 9, 255]),
            "past the cut rows, the top row repeats"
        );
        assert_eq!(grown.get(2, 2), Some([9, 9, 9, 255]));
        assert_eq!(grown.get(3, 0), marked[0].get(3, 0));
    }

    fn type_keys(e: &mut Editor, text: &str) {
        text.chars().for_each(|c| e.key(Key::Char(c)));
    }

    #[test]
    fn slash_searches_the_list_and_j_steps_through_the_matches() {
        let mut e = editor();
        e.key(Key::Char('/'));
        assert!(e.wants_text());
        type_keys(&mut e, "car_");
        // Saved sprites with CAR_ in their names can join the two in the catalog.
        let found: Vec<String> = e.listed().iter().map(|(n, _)| n.clone()).collect();
        assert_eq!(found[..2], ["CAR_H", "CAR_V"]);
        assert!(found.iter().all(|n| n.contains("CAR_")));
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "CAR_H");
        assert!(!e.wants_text());
        e.key(Key::Char('j'));
        assert_eq!(e.sprite.name, "CAR_V");
        for _ in 1..found.len() {
            e.key(Key::Char('j'));
        }
        assert_eq!(e.sprite.name, "CAR_H", "it wraps within the matches");
        e.key(Key::Escape);
        assert!(e.filter.is_empty() && e.listed().len() == e.names.len());
    }

    #[test]
    fn a_new_copy_shows_in_the_list_before_it_is_saved() {
        let mut e = editor();
        e.act(Action::Ask(Ask::Copy), false);
        type_keys(&mut e, "barrel two");
        e.key(Key::Enter);
        assert!(e.names.iter().any(|(n, saved)| n == "BARREL_TWO" && !saved));
        e.key(Key::Char('/'));
        type_keys(&mut e, "two");
        assert_eq!(e.listed().len(), 1);
    }

    #[test]
    fn holding_the_picker_picks_without_painting_and_lets_go_to_the_tool() {
        let mut e = editor();
        let before = e.current().clone();
        let c = before.px.iter().copied().find(|p| p[3] > 0).unwrap();
        let i = before.px.iter().position(|p| *p == c).unwrap() as i32;
        e.peek(true);
        click_pixel(&mut e, i % 16, i / 16);
        assert_eq!(e.color, c);
        assert_eq!(*e.current(), before, "a held pick paints nothing");
        e.peek(false);
        assert_eq!(e.tool_now(), Tool::Pencil);
    }

    #[test]
    fn shift_click_draws_a_line_from_the_last_pixel_in_one_undo() {
        let mut e = editor();
        e.sprite.frames[0] = Frame::blank(16, 16);
        e.color = [5, 5, 5, 255];
        click_pixel(&mut e, 1, 1);
        e.mouse_down(at(&e, 7, 1), false, true);
        e.mouse_up();
        assert!((1..=7).all(|x| e.current().get(x, 1) == Some([5, 5, 5, 255])));
        e.key(Key::Undo);
        assert_eq!(e.current().get(4, 1), Some(CLEAR));
        assert_eq!(
            e.current().get(1, 1),
            Some([5, 5, 5, 255]),
            "the first dot was its own step"
        );
    }

    /// An editor on a sprite with two commits: BARREL with pixel (0, 0) red, then green; its files now say blue.
    fn with_history(tag: &str) -> (Editor, PathBuf) {
        use crate::history::tests::{commit, repo};
        let root = repo(tag);
        let dir = root.join("sprites");
        let mut s = Sprite::load(&dir, "BARREL").unwrap();
        for (c, message) in [([255, 0, 0, 255], "red"), ([0, 255, 0, 255], "green")] {
            s.frames[0].set(0, 0, c);
            s.save(&dir).unwrap();
            commit(&root, message);
        }
        s.frames[0].set(0, 0, [0, 0, 255, 255]);
        s.save(&dir).unwrap();
        (editor_in(&dir, root.join("art.txt")), root)
    }

    #[test]
    fn a_cards_part_shows_the_history_of_its_card() {
        use crate::history::tests::{commit, repo};
        let root = repo("card");
        let dir = root.join("sprites");
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.clone(),
                catalog: root.join("art.txt"),
                cards: root.join("enemies"),
            }),
            "BARREL",
        );
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card ghoul");
        e.key(Key::Enter);
        let part = e.sprite.name.clone();
        for (c, message) in [
            ([255, 0, 0, 255], "red"),
            ([0, 255, 0, 255], "green"),
            ([0, 0, 255, 255], ""),
        ] {
            e.sprite.frames[0].set(0, 0, c);
            e.dirty = true;
            e.act(Action::Save, false);
            if !message.is_empty() {
                commit(&root, message);
            }
        }
        e.key(Key::Char('r'));
        let b = e
            .browse
            .as_ref()
            .unwrap_or_else(|| panic!("{:?}", e.status));
        assert_eq!(
            b.commits
                .iter()
                .map(|c| c.subject.as_str())
                .collect::<Vec<_>>(),
            ["green", "red"]
        );
        assert!(b.changed, "the blue on disk isn't committed");
        assert_eq!(
            (e.sprite.name.as_str(), e.current().get(0, 0)),
            (part.as_str(), Some([0, 255, 0, 255]))
        );
        e.key(Key::Char('j'));
        assert_eq!(e.current().get(0, 0), Some([255, 0, 0, 255]));
        assert!(e.sprite.card.is_some(), "the version keeps its card's text");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn history_shows_each_commit_and_back_returns_to_the_work() {
        let (mut e, root) = with_history("browse");
        click_pixel(&mut e, 1, 1);
        let work = e.sprite.frames.clone();
        e.key(Key::Char('r'));
        let b = e.browse.as_ref().unwrap();
        assert_eq!(
            b.commits
                .iter()
                .map(|c| c.subject.as_str())
                .collect::<Vec<_>>(),
            ["green", "red"]
        );
        assert!(b.changed, "the blue on disk isn't committed");
        assert_eq!(e.current().get(0, 0), Some([0, 255, 0, 255]));
        e.key(Key::Char('j'));
        assert_eq!(e.current().get(0, 0), Some([255, 0, 0, 255]));
        let before = e.current().clone();
        click_pixel(&mut e, 2, 2);
        assert_eq!(*e.current(), before, "a version on show can't be painted");
        e.act(Action::Save, false);
        assert!(e.browse.is_some(), "nor saved");
        e.key(Key::Escape);
        assert!(e.browse.is_none());
        assert_eq!(e.sprite.frames, work);
        assert!(e.dirty);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn restoring_a_commit_is_one_undo_and_saving_writes_it() {
        let (mut e, root) = with_history("restore");
        e.key(Key::Char('r'));
        e.key(Key::Char('j'));
        e.key(Key::Enter);
        assert!(e.browse.is_none() && e.unsaved());
        assert_eq!(e.current().get(0, 0), Some([255, 0, 0, 255]));
        e.key(Key::Undo);
        assert_eq!(e.current().get(0, 0), Some([0, 0, 255, 255]));
        e.key(Key::Redo);
        e.act(Action::Save, false);
        let saved = Sprite::load(&root.join("sprites"), "BARREL").unwrap();
        assert_eq!(saved.frames[0].get(0, 0), Some([255, 0, 0, 255]));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn pinching_magnifies_about_the_fingers_and_opening_a_sprite_fits_it() {
        let mut e = editor();
        let p = at(&e, 3, 4);
        e.zoom_canvas(p, 3.0, [0.0; 2]);
        assert_eq!(
            e.pixel_at(p),
            (3, 4),
            "the pixel under the fingers stays there"
        );
        assert!(e.grid().1 > 30.0);
        e.zoom_canvas(p, 1.0, [-40.0, 0.0]);
        assert_eq!(e.pixel_at([p[0] - 40.0, p[1]]), (3, 4));
        e.zoom_canvas(p, 1.0, [1e6, 1e6]);
        let (o, zoom) = e.grid();
        assert!(
            o[0] < CANVAS.x + CANVAS.w && o[1] + 16.0 * zoom > CANVAS.y,
            "some of it stays in sight"
        );
        let mut big = Canvas::default();
        e.draw(&mut big);
        assert!(big.shapes.iter().all(|s| !matches!(s, last_harvest_game::Shape::Rect { x, w, .. } if *x < CANVAS.x && *x + *w > CANVAS.x + 1.0 && *w < CANVAS.w)), "pixels stay inside the canvas");
        e.key(Key::Char('j'));
        assert_eq!((e.lens, e.pan), (1.0, [0.0; 2]));
    }

    #[test]
    fn the_list_folds_into_headings_and_opens_where_you_are() {
        let mut e = editor();
        let rows = |e: &Editor| {
            e.rows()
                .iter()
                .map(|r| match r {
                    Row::Heading { title, .. } => format!("# {title}"),
                    Row::Sprite((n, _)) => n.clone(),
                })
                .collect::<Vec<_>>()
        };
        let here = sprite::section(&e.sprite.name);
        let shown = rows(&e);
        assert!(
            shown
                .iter()
                .filter(|r| !r.starts_with('#'))
                .all(|n| sprite::section(n) == here),
            "only the open sprite's group is unfolded"
        );
        assert!(
            shown.contains(&"# Ground".to_string()) && shown.contains(&"# Zombies".to_string())
        );
        let ground = shown.iter().position(|r| r == "# Ground").unwrap();
        e.mouse_down(
            [
                LIST.x + 10.0,
                e.list_top() + (ground as f32 + 0.5) * LIST_ROW - e.scroll,
            ],
            false,
            false,
        );
        assert!(
            rows(&e).contains(&"DIRT".to_string()),
            "tapping a heading unfolds it"
        );
        let tap = |e: &mut Editor, heading: &str| {
            let at = rows(e).iter().position(|r| r == heading).unwrap();
            e.scroll = at as f32 * LIST_ROW;
            e.mouse_down(
                [
                    LIST.x + 10.0,
                    e.list_top() + (at as f32 + 0.5) * LIST_ROW - e.scroll,
                ],
                false,
                false,
            );
        };
        let data = |e: &Editor| {
            rows(e)
                .into_iter()
                .filter(|r| r.starts_with("# Data"))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            data(&e),
            ["# Data"],
            "the data files fold under one heading"
        );
        tap(&mut e, "# Data");
        assert_eq!(
            data(&e).len(),
            2 + last_harvest_game::TABLES.len(),
            "a folder per data file, and one for the difficulties: {:?}",
            data(&e)
        );
        assert!(!rows(&e).contains(&"DATA_TUNING_PLAYER".to_string()));
        tap(&mut e, "# Data/tuning");
        assert!(
            rows(&e).contains(&"DATA_TUNING_PLAYER".to_string()),
            "a data file's folder unfolds its sections"
        );
        e.key(Key::Char('/'));
        e.set_text("player_b");
        assert!(
            rows(&e).contains(&"PLAYER_BACK".to_string()),
            "a search shows matches in folded groups"
        );
    }

    #[test]
    fn typed_text_arrives_whole_and_dragging_scrolls_the_list() {
        let mut e = editor();
        e.key(Key::Char('/'));
        e.set_text("car h!");
        assert_eq!(e.text(), Some("CAR_H"));
        e.key(Key::Escape);
        assert_eq!(e.text(), None);
        e.unfolded = e
            .names
            .iter()
            .flat_map(|(n, _)| sprite::section_path(sprite::section(n)))
            .collect();
        e.scroll = 0.0;
        e.drag_list(-200.0);
        assert_eq!(e.scroll, 200.0);
        e.drag_list(500.0);
        assert_eq!(e.scroll, 0.0);
        assert!(e.on_list([LIST.x + 10.0, LIST.y + 10.0]));
        e.act(Action::Ask(Ask::New), false);
        assert!(
            !e.on_list([LIST.x + 10.0, LIST.y + 10.0])
                && !e.on_canvas([CANVAS.x + 10.0, CANVAS.y + 10.0])
        );
        e.set_text("big rock");
        e.key(Key::Enter);
        assert_eq!(e.sprite.name, "BIG_ROCK");
    }

    fn tap(e: &mut Editor, p: [f32; 2]) {
        e.mouse_down(p, false, false);
        e.mouse_up();
    }

    fn middle(r: Rect) -> [f32; 2] {
        [r.x + r.w / 2.0, r.y + r.h / 2.0]
    }

    /// A point on the canvas under no button or color bar.
    fn bare_canvas(e: &Editor) -> [f32; 2] {
        let (buttons, bars) = (e.buttons(), e.bars());
        (0..40)
            .flat_map(|i| {
                (0..40).map(move |j| {
                    [
                        CANVAS.x + 2.0 + i as f32 * CANVAS.w / 40.0,
                        CANVAS.y + 2.0 + j as f32 * CANVAS.h / 40.0,
                    ]
                })
            })
            .find(|p| {
                !buttons.iter().any(|b| b.rect.contains(*p)) && !bars.iter().any(|r| r.contains(*p))
            })
            .unwrap()
    }

    #[test]
    fn a_tap_outside_the_naming_box_or_on_cancel_closes_it_and_create_does_what_enter_does() {
        let dir = tmp().join("tap-ask");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "rock");
        tap(&mut e, [ASK_BOX.x + 10.0, ASK_BOX.y + 10.0]);
        assert_eq!(
            e.text(),
            Some("ROCK"),
            "a tap inside the box, off its buttons, keeps it open"
        );
        tap(&mut e, [CANVAS.x + 10.0, CANVAS.y + 10.0]);
        assert_eq!(
            (e.ask.is_none(), e.sprite.name.as_str(), e.unsaved()),
            (true, "BARREL", false),
            "a tap outside cancels, as Esc does"
        );
        e.act(Action::Ask(Ask::Copy), false);
        type_in(&mut e, "rock");
        tap(&mut e, middle(ask_rect(1)));
        assert!(e.ask.is_none() && e.sprite.name == "BARREL", "Cancel");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "big rock");
        tap(&mut e, middle(ask_rect(0)));
        assert!(
            e.ask.is_none()
                && e.sprite.name == "BIG_ROCK"
                && e.names.iter().any(|(n, _)| n == "BIG_ROCK"),
            "Create makes it as Enter does"
        );
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "big rock");
        tap(&mut e, middle(ask_rect(0)));
        assert!(
            e.ask.is_some()
                && e.status
                    .as_ref()
                    .is_some_and(|(t, _)| t.contains("already exists")),
            "a taken name keeps the box open"
        );
        tap(&mut e, [4.0, 4.0]);
        assert!(e.ask.is_none());
        e.act(Action::Ask(Ask::Palette), false);
        tap(&mut e, middle(ask_rect(1)));
        assert!(e.ask.is_none());
        e.act(Action::Ask(Ask::Palette), false);
        tap(&mut e, middle(ask_rect(0)));
        assert!(
            e.ask.is_none()
                && e.status
                    .as_ref()
                    .is_some_and(|(t, _)| t.contains("game's palette")),
            "Load with no name goes back to the game's"
        );
    }

    #[test]
    fn the_mod_editors_naming_box_takes_taps_too() {
        let dir = tmp().join("tap-ask-mod");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "",
        );
        e.set_modding();
        e.act(Action::Ask(Ask::New), false);
        tap(&mut e, middle(LIST));
        assert!(e.ask.is_none() && e.none_open());
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "bat");
        tap(&mut e, middle(ask_rect(0)));
        assert_eq!(e.sprite.name, "CARD_BAT_FRONT");
    }

    #[test]
    fn a_tap_off_the_list_ends_a_search_as_esc_does() {
        let mut e = editor();
        e.key(Key::Char('/'));
        type_keys(&mut e, "car_");
        let first = [LIST.x + 10.0, e.list_top() + 4.0];
        tap(&mut e, first);
        assert!(e.wants_text(), "a tap on the list keeps the search going");
        let px = e.sprite.frames[0].px.clone();
        tap(&mut e, middle(CANVAS));
        assert!(!e.wants_text() && e.filter.is_empty());
        assert_eq!(e.sprite.frames[0].px, px, "the tap only ends the search");
    }

    #[test]
    fn a_shortcuts_button_types_nothing_into_an_open_line() {
        let mut e = editor();
        e.shortcut('n');
        assert!(e.ask.is_some() && e.question_box().is_some());
        type_keys(&mut e, "post");
        e.shortcut('m');
        assert_eq!(e.text(), Some("POST"));
        e.key(Key::Escape);
        e.shortcut('/');
        type_keys(&mut e, "car");
        e.shortcut('n');
        assert!(e.ask.is_none() && e.filter == "CAR", "{}", e.filter);
    }

    #[test]
    fn a_data_pages_status_is_clear_of_its_buttons_and_the_hint_to_open_one_goes() {
        let mut e = editor_in(&tmp(), tmp().join("art.txt"));
        e.sprite.name.clear();
        e.key(Key::Char('m'));
        e.act(Action::Save, false);
        assert_eq!(e.said(), Some(NONE_OPEN));
        e.open("DATA_TUNING_PLAYER");
        assert_eq!(e.said(), None);
        let on = [CANVAS.x + 9.0, CANVAS.y + 9.0];
        assert!(
            e.on_canvas(on) && !e.zooms(on),
            "two fingers scroll a phone"
        );

        let foot = |e: &Editor| {
            let mut c = Canvas::default();
            e.draw(&mut c);
            let y = c.shapes.into_iter().filter_map(|s| match s {
                last_harvest_game::Shape::Text { text, y, .. } if text.contains("wide") => Some(y),
                _ => None,
            });
            y.fold(f32::MAX, f32::min)
        };
        e.say("wide word ".repeat(30));
        assert!(foot(&e) > CANVAS.y + CANVAS.h, "{}", foot(&e));
    }

    #[test]
    fn a_long_status_breaks_into_lines_that_can_be_read() {
        assert_eq!(status_lines("Saved it", CANVAS.w), ["Saved it"]);
        let long = "Imported 5 cards, 80 props, 4 data files, 1 map, 33 sounds and 17 changed sprites \
                    from a_long_pack_name.pak, replacing your big, kid, small, tall and 135 more";
        let lines = status_lines(long, CANVAS.w);
        assert_eq!(lines.join(" "), long);
        let sizes = lines.iter().map(|l| label_size(l, CANVAS.w, 18.0));
        assert!(sizes.fold(18.0, f32::min) >= 14.0, "{lines:?}");

        let mut e = editor();
        e.say(long);
        (0..60).for_each(|_| e.tick(0.1));
        assert_eq!(
            e.said(),
            Some(long),
            "six seconds are too few to read it in"
        );
        (0..60).for_each(|_| e.tick(0.1));
        assert_eq!(e.said(), None);
    }

    #[test]
    fn a_tap_on_a_match_opens_it_and_ends_the_typing() {
        let mut e = editor();
        e.key(Key::Char('/'));
        type_keys(&mut e, "car_v");
        let row = [LIST.x + 10.0, e.list_top() + 4.0];
        tap(&mut e, row);
        assert!(e.wants_text(), "a heading keeps the search going");
        tap(&mut e, [row[0], row[1] + LIST_ROW]);
        assert_eq!(e.sprite.name, "CAR_V");
        assert!(!e.wants_text(), "keys work on the sprite again");
        assert_eq!(e.filter, "CAR_V", "the matches stay listed");
    }

    #[test]
    fn a_tap_on_no_button_drops_a_line_being_typed() {
        let dir = tmp().join("tap-naming");
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.switch_to("DATA_TUNING_PLAYER".into());
        let value = |e: &Editor| {
            e.data
                .as_ref()
                .map(|d| d.table.entries(&d.section)[1].value.clone())
        };
        let before = value(&e);
        e.act(Action::DataEdit(1), false);
        e.set_text("52");
        let p = bare_canvas(&e);
        tap(&mut e, p);
        assert!(
            !e.wants_text() && value(&e) == before && !e.unsaved(),
            "dropped, as Esc does"
        );
        e.act(Action::DataEdit(1), false);
        e.set_text("52");
        e.key(Key::Enter);
        assert_ne!(value(&e), before, "and typing still takes");

        let dir = tmp().join("tap-naming-card");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = editor_in(&dir, dir.join("art.txt"));
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card ghoul");
        e.key(Key::Enter);
        e.act(Action::Stats, false);
        let card = e.sprite.card.clone();
        e.act(Action::EditName, false);
        e.set_text("Bog Ghoul");
        let p = bare_canvas(&e);
        tap(&mut e, p);
        assert!(
            !e.wants_text() && e.sprite.card == card && e.stats,
            "the card keeps its name and its page"
        );
    }

    #[test]
    fn a_props_buttons_set_how_it_stands_in_the_way() {
        let dir = tmp().join("tough");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "prop crate");
        e.key(Key::Enter);
        assert!(
            !e.is_card() && e.buttons().iter().any(|b| b.action == Action::Stand(0)),
            "a prop isn't a card: it stands as a sprite does"
        );
        buttons_fit(&e);
        e.act(Action::Broken, false);
        assert!(
            !e.open_prop_fields().unwrap().broken,
            "one frame has none to spare"
        );
        e.act(Action::AddFrame, false);
        e.act(Action::Broken, false);
        e.act(Action::Cover, false);
        e.act(Action::Hp(1), false);
        e.act(Action::Hp(1), true);
        e.act(Action::Open(1), false);
        e.act(Action::Open(1), false);
        for (typed, blocks) in [
            ("6 4.5", Some([6.0, 4.5])),
            ("6", Some([6.0, 4.5])),
            ("no", Some([0.0; 2])),
            ("", None),
            ("8 3", Some([8.0, 3.0])),
        ] {
            e.act(Action::Ask(Ask::Blocks), false);
            e.ask = Some((Ask::Blocks, String::new()));
            type_in(&mut e, typed);
            e.key(Key::Enter);
            assert_eq!(e.open_prop_fields().unwrap().blocks, blocks, "{typed}");
            e.key(Key::Escape);
        }
        buttons_fit(&e);
        e.act(Action::Save, false);
        let saved = last_harvest_pack::prop::read(
            "c",
            &std::fs::read(dir.join("props/crate.prop.png")).unwrap(),
        )
        .unwrap();
        let f = last_harvest_game::prop_fields(&saved.text).unwrap();
        assert_eq!(
            (f.frames, f.broken, f.cover, f.hp, f.open, f.blocks),
            (2, true, false, 90.0, 2, Some([8.0, 3.0])),
            "{}",
            saved.text
        );
        e.act(Action::Hp(-1), true);
        e.act(Action::Hp(-1), true);
        assert_eq!(e.open_prop_fields().unwrap().hp, 0.0, "no lower than none");
    }

    #[test]
    fn a_props_detail_redraws_its_views_with_its_frames_and_saves_in_its_png() {
        let dir = tmp().join("detail-prop");
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "BARREL",
        );
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "prop tank");
        e.key(Key::Enter);
        e.act(Action::Stand(CARVE), false);
        e.act(Action::AddView(FOOTPRINT), false);
        e.act(Action::AddView(WEST), false);
        e.view = None;
        let sizes = |e: &Editor| {
            let s = &e.sprite;
            [
                &s.frames[0],
                &s.views.as_ref().unwrap()[0],
                &s.views.as_ref().unwrap()[1],
                s.footprint.as_ref().unwrap(),
                s.west.as_ref().unwrap(),
            ]
            .map(|f| (f.w, f.h))
        };
        let plain = sizes(&e);
        assert!(e.takes_detail());
        buttons_fit(&e);
        e.act(Action::Detail(1), false);
        assert_eq!(
            sizes(&e),
            plain.map(|(w, h)| (w * 2, h * 2)),
            "every picture goes finer together"
        );
        e.act(Action::Save, false);
        let saved = last_harvest_pack::prop::read(
            "t",
            &std::fs::read(dir.join("props/tank.prop.png")).unwrap(),
        )
        .unwrap();
        let finer = Detail::parse("2").unwrap();
        assert_eq!(
            (saved.detail, saved.frame),
            (finer, [plain[0].0 as u32 * 2, plain[0].1 as u32 * 2])
        );
        let again = Editor::new(
            Box::new(FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            }),
            "PROP_TANK",
        );
        assert_eq!((again.sprite.detail, sizes(&again)), (finer, sizes(&e)));
    }

    #[test]
    fn a_sprites_alpha_steps_a_frame_or_every_frame_and_saves_beside_its_frames() {
        let dir = tmp().join("alpha");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "SMOKE");
        assert!(e.takes_alpha() && e.sprite.frames.len() > 2);
        buttons_fit(&e);
        e.draw(&mut Canvas::default());
        e.act(Action::Alpha(-1), true);
        e.act(Action::Alpha(-1), true);
        e.frame = 1;
        e.act(Action::Alpha(-1), false);
        assert_eq!(e.live_alpha()[..3], [0.8, 0.7, 0.8]);
        e.act(Action::Save, false);
        assert_eq!(
            std::fs::read_to_string(dir.join("sprites/SMOKE/alpha.txt")).unwrap(),
            "0.8 0.7 0.8\n"
        );
        assert_eq!(
            Editor::new(Box::new(store()), "SMOKE").sprite.alpha,
            [0.8, 0.7, 0.8]
        );
        for _ in 0..20 {
            e.act(Action::Alpha(-1), false);
        }
        assert_eq!(e.live_alpha()[1], alpha::MIN, "never quite gone");
        for _ in 0..20 {
            e.act(Action::Alpha(1), true);
        }
        e.act(Action::Save, false);
        assert!(
            !dir.join("sprites/SMOKE/alpha.txt").exists(),
            "opaque needs no file"
        );
        e.view = Some(0);
        assert!(
            !e.takes_alpha()
                && !e
                    .buttons()
                    .iter()
                    .any(|b| matches!(b.action, Action::Alpha(_))),
            "only with the frames on show"
        );
    }

    fn style_store(name: &str) -> impl Fn() -> FsStore {
        let dir = tmp().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        move || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        }
    }

    fn steps(e: &Editor) -> usize {
        let on = |b: &&Button| matches!(b.action, Action::DepthColor | Action::Outline);
        e.style_switches().iter().filter(on).count()
    }

    #[test]
    fn a_figures_style_steps_saves_beside_its_frames_and_reaches_its_other_parts() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let store = style_store("style");
        let folder = store().dir.join("SKINNY_FRONT");
        let mut e = Editor::new(Box::new(store()), "SKINNY_FRONT");
        e.act(Action::Stand(FIGURE), false);
        e.set_live(vec![Art(0); 3]);
        assert_eq!((steps(&e), e.style()), (2, Style::default()));
        buttons_fit(&e);
        e.draw(&mut Canvas::default());
        e.act(Action::Outline, false);
        e.act(Action::DepthColor, false);
        let set = Style {
            depth: Some(Depth::Black),
            outline: Some(Outline::Thin),
        };
        assert_eq!(e.live_style(), [set; 3]);
        e.act(Action::Save, false);
        let text = |f: &str| std::fs::read_to_string(folder.join(f)).unwrap();
        assert_eq!(
            (text("outline.txt"), text("depth.txt")),
            ("thin\n".into(), "black\n".into())
        );

        let mut side = Editor::new(Box::new(store()), "SKINNY_SIDE");
        side.act(Action::Stand(FIGURE), false);
        side.set_live(vec![Art(0)]);
        assert_eq!(
            (side.style(), side.live_style()),
            (Style::default(), vec![set]),
            "it takes the front walk's"
        );
        side.act(Action::Outline, false);
        assert_eq!(
            side.live_style()[0].outline(),
            Outline::Full,
            "its own wins"
        );
        side.act(Action::Outline, false);
        assert_eq!(
            side.style().outline,
            Some(Outline::None),
            "none of its own, though the front has one"
        );
        side.act(Action::Outline, false);
        assert_eq!(side.style(), Style::default(), "the front's again");

        for _ in 0..2 {
            e.act(Action::Outline, false);
        }
        for _ in 0..3 {
            e.act(Action::DepthColor, false);
        }
        assert_eq!(e.style(), Style::default());
        e.act(Action::Save, false);
        assert!(!folder.join("outline.txt").exists() && !folder.join("depth.txt").exists());
        e.act(Action::Stand(3), false);
        assert_eq!(steps(&e), 0, "nothing flat takes one");
        e.act(Action::Stand(0), false);
        while e.sprite.frames.len() < 8 {
            e.act(Action::AddFrame, false);
        }
        for _ in Depth::ALL {
            assert_eq!(steps(&e), 2, "a prop does");
            buttons_fit(&e);
            e.act(Action::DepthColor, false);
        }
        for name in ["PLAYER_FRONT", "PLAYER_HURT", "PLAYER_CARD_JO_FRONT"] {
            e.switch_to(name.into());
            e.act(Action::Stand(FIGURE), false);
            buttons_fit(&e);
        }
    }

    #[test]
    fn each_frame_of_a_prop_gets_a_back_that_starts_as_its_front_mirrored_and_saves() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let store = style_store("backs");
        let folder = store().dir.join("SIGN");
        let red = [200, 0, 0, 255];
        for name in ["SIGN", "PROP_SIGN"] {
            let mut e = Editor::new(Box::new(store()), "SIGN");
            coarsest(&mut e);
            if name != "SIGN" {
                e.act(Action::Ask(Ask::New), false);
                name.chars().for_each(|c| e.key(Key::Char(c)));
                e.key(Key::Enter);
            }
            assert_eq!(e.sprite.name, name);
            e.act(Action::Stand(0), false);
            let mut front = Frame::blank(4, 3);
            front.set(0, 1, red);
            front.set(1, 1, [9, 9, 9, 255]);
            e.sprite.frames = vec![front.clone(), front.clone()];
            e.act(Action::Frame(1), false);
            buttons_fit(&e);
            e.act(Action::AddView(BEHIND), false);
            assert_eq!(e.sprite.back(1), Some(&front.mirrored()));
            assert_eq!((e.sprite.back(0), e.view), (None, Some(BEHIND)));
            e.current_mut().set(3, 1, CLEAR);
            e.current_mut().set(2, 1, [7, 7, 7, 255]);
            e.current_mut().set(0, 0, red);
            e.draw(&mut Canvas::default());

            let packed = e.surfaces();
            e.set_live((0..packed.len() as u16).map(Art).collect());
            assert_eq!(&packed[e.surface_of(BEHIND)], e.current());
            let behind = e.live_backs();
            assert_eq!(behind[0], None);
            let seen = &packed[behind[1].unwrap().0 as usize];
            assert_eq!(seen.get(3, 1), Some(red), "clear shows the front, mirrored");
            assert_eq!(seen.get(2, 1), Some([7, 7, 7, 255]));
            assert_eq!(
                seen.get(0, 0),
                Some(CLEAR),
                "never past the front's outline"
            );

            e.act(Action::Width(1), false);
            assert_eq!(e.current().w, 4, "it follows its frame");
            let back = e.sprite.back(1).cloned();
            e.act(Action::Save, false);
            let again = Editor::new(Box::new(store()), name);
            assert_eq!(again.sprite.backs, [None, back.clone()], "{:?}", e.status);

            e.act(Action::Frame(1), false);
            e.act(Action::MoveFrame(-1), false);
            assert_eq!(e.sprite.back(0), back.as_ref(), "it moves with its frame");
            e.act(Action::AddFrame, false);
            assert_eq!(e.sprite.back(1), back.as_ref(), "and is copied with it");
            e.act(Action::DeleteFrame, false);
            e.act(Action::View(BEHIND), false);
            e.act(Action::Frame(0), false);
            e.act(Action::View(BEHIND), false);
            e.act(Action::DeleteFrame, false);
            assert!(e.sprite.backs.iter().all(Option::is_none) && e.view.is_none());
            e.key(Key::Undo);
            assert_eq!(e.sprite.back(0), back.as_ref());
            e.key(Key::Redo);
            e.act(Action::Save, false);
            let again = Editor::new(Box::new(store()), name);
            assert!(again.sprite.backs.is_empty());
            e.act(Action::Stand(1), false);
            assert!(!e.has_backs(), "only a prop shows one");
        }
        assert!(!folder.join("back0.png").exists() && !folder.join("back1.png").exists());
    }

    #[test]
    fn the_mod_editor_packs_a_back_alone_as_the_game_reads_it() {
        let mut e = Editor::new(Box::<OwnOnly>::default(), "SIGN");
        e.set_modding();
        e.act(Action::DrawOwn, false);
        e.act(Action::Stand(0), false);
        e.act(Action::Frame(1), false);
        e.act(Action::AddView(BEHIND), false);
        e.current_mut().set(3, 1, [7, 7, 7, 255]);
        let back = e.current().clone();
        e.act(Action::Save, false);
        let files = e.store.sprite_files();
        let has = |f: &str| files.iter().any(|(p, _)| p == &format!("sprites/SIGN/{f}"));
        assert!(has("back1.png") && !has("back0.png") && !has("0.png"));
        let pak = last_harvest_pack::Pak::from_files(files.clone());
        let read = pak.sprites().remove(0).unwrap();
        let (size, px) = read.backs[1].clone().unwrap();
        assert_eq!(size, [back.w as u32, back.h as u32]);
        assert_eq!(px, back.px.as_flattened());
        e.open("SIGN");
        assert_eq!(e.sprite.back(1), Some(&back));
    }

    #[test]
    fn a_top_strip_has_a_row_for_each_pixel_of_depth_and_steps_through_the_ways_to_use_it() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let store = style_store("top-strip");
        let red = [200, 0, 0, 255];
        let mut e = Editor::new(Box::new(store()), "BARREL");
        coarsest(&mut e);
        e.act(Action::Stand(0), false);
        e.depth = 8.0;
        e.act(Action::Detail(1), false);
        let size = |e: &Editor| {
            let top = e.sprite.top.as_ref().unwrap();
            assert_eq!(top.w, e.sprite.frames[0].w);
            top.h
        };
        e.act(Action::DepthColor, false);
        assert!(e.sprite.top.is_none(), "black needs no strip");
        for depth in [Depth::Tops, Depth::TopsSides] {
            e.act(Action::DepthColor, false);
            assert_eq!((e.style().depth(), e.view), (depth, Some(TOP)));
            assert_eq!(size(&e), 16);
            buttons_fit(&e);
        }
        e.draw(&mut Canvas::default());
        e.current_mut().set(0, 15, red);
        e.act(Action::Height(1), false);
        assert_eq!(size(&e), 16, "it follows the depth");
        e.act(Action::Depth(4), false);
        assert_eq!(size(&e), 20, "a step is a pixel deep");
        let last = |e: &Editor| e.sprite.top.as_ref().unwrap().get(0, 19);
        assert_eq!(last(&e), Some(red), "its back row goes on");
        e.act(Action::Frame(0), false);
        e.act(Action::Detail(1), false);
        assert_eq!(size(&e), 40);
        e.act(Action::Width(4), false);
        assert_eq!(size(&e), 40);

        let n = e.surfaces().len();
        e.set_live((0..n as u16).map(Art).collect());
        let strip = Art(e.surface_of(TOP) as u16);
        assert_eq!(e.live_tops()[0], Some(strip));
        assert_eq!(e.live_tops()[strip.0 as usize], None);
        e.act(Action::Save, false);
        let again = Editor::new(Box::new(store()), "BARREL");
        assert_eq!(again.sprite.top, e.sprite.top);
        assert_eq!(again.style().depth(), Depth::TopsSides);

        e.act(Action::DepthColor, false);
        assert!(e.style() == Style::default() && e.sprite.top.is_some());
        assert_eq!(e.live_tops()[0], Some(strip), "edge still shows it on top");
        e.act(Action::Stand(FIGURE), false);
        assert_eq!(size(&e), 12, "a figure is three pixels deep");
        e.act(Action::Stand(1), false);
        assert!(e.surfaces().len() < n && e.live_tops().iter().all(Option::is_none));
    }

    #[test]
    fn a_one_row_top_strip_stays_one_row_until_its_depth_is_painted() {
        let store = style_store("one-row");
        let mut e = Editor::new(Box::new(store()), "SKINNY_FRONT");
        coarsest(&mut e);
        e.act(Action::Stand(FIGURE), false);
        let row = sprite::top_strip(&e.sprite.frames[0], e.sprite.detail, false);
        e.sprite.top = Some(row.clone());
        e.act(Action::Detail(1), false);
        e.act(Action::Width(1), false);
        e.act(Action::Stand(0), false);
        e.act(Action::Depth(1), false);
        assert_eq!(e.sprite.top.as_ref().unwrap().h, 1);
        e.act(Action::Width(-1), false);
        e.act(Action::Detail(-1), false);
        e.act(Action::Stand(FIGURE), false);
        assert_eq!(e.sprite.top, Some(row.clone()));
        e.act(Action::DepthColor, false);
        e.act(Action::DepthColor, false);
        assert_eq!(e.sprite.top, Some(row.with_rows(3)), "each row the same");
        e.key(Key::Undo);
        assert_eq!(e.sprite.top, Some(row));
    }

    #[test]
    fn a_cards_or_props_depth_saves_as_a_line_of_its_text_with_its_top_strips() {
        let _held = SETS_PROPS.lock().unwrap_or_else(|e| e.into_inner());
        let store = style_store("style-card");
        let red = [200, 0, 0, 255];
        let mut e = Editor::new(Box::new(store()), "BARREL");
        for (name, part) in [
            ("CARD_GHOUL", "_SIDE"),
            ("PLAYER_CARD_JO", "_SIDE"),
            ("PROP_IMP", ""),
        ] {
            e.act(Action::Ask(Ask::New), false);
            name.chars().for_each(|c| e.key(Key::Char(c)));
            e.key(Key::Enter);
            let open = format!("{name}{part}");
            if e.sprite.name != open {
                e.switch_to(open.clone());
            }
            assert_eq!(e.sprite.name, open, "{:?}", e.status);
            e.act(Action::Stand(FIGURE), false);
            buttons_fit(&e);
            e.act(Action::Outline, false);
            e.act(Action::DepthColor, false);
            assert_eq!(e.style().depth, Some(Depth::Black));
            e.act(Action::DepthColor, false);
            assert_eq!((e.style().depth(), e.view), (Depth::Tops, Some(TOP)));
            buttons_fit(&e);
            e.current_mut().set(3, 2, red);
            let painted = e.sprite.top.clone();
            assert_eq!(painted.as_ref().unwrap().h, 6);
            e.act(Action::Save, false);

            let mut again = Editor::new(Box::new(store()), &open);
            assert_eq!(again.style().outline(), Outline::Thin, "{open}");
            assert_eq!(again.style().depth(), Depth::Tops, "{open}: {:?}", e.status);
            assert_eq!(again.sprite.top, painted, "{open}");
            let live = |e: &mut Editor| {
                let n = e.surfaces().len();
                e.set_live((0..n as u16).map(Art).collect());
                e.live_tops()
            };
            assert!(live(&mut again)[0].is_some());
            if e.is_card() {
                let mut hurt = Editor::new(Box::new(store()), &format!("{name}_HURT"));
                assert!(hurt.sprite.top.is_none());
                let tops = live(&mut hurt);
                let stand = hurt.figure().unwrap().stand;
                let on = |a: Art| tops[a.0 as usize].is_some();
                assert_eq!(stand.map(on), [false, true, false], "the side's alone");
            }
            if name == "CARD_GHOUL" {
                let mut swing = Editor::new(Box::new(store()), "CARD_GHOUL_ATKSIDE");
                assert!(live(&mut swing)[0].is_some(), "its walk's");
            }
            let card = again.is_card();
            again.act(Action::DepthColor, false);
            again.act(Action::DepthColor, false);
            assert_eq!(live(&mut again)[0].is_none(), card);
            again.act(Action::Outline, false);
            again.act(Action::Outline, false);
            let text = again.sprite.card.as_ref().unwrap();
            let said = text.contains("outline") || text.contains("depth");
            assert!(!said, "{open}: the defaults need no line: {text}");
            again.act(Action::Save, false);
            let last = Editor::new(Box::new(store()), &open);
            assert_eq!(last.sprite.frames, e.sprite.frames, "{open}");
            assert_eq!(last.sprite.top.is_none(), card, "{open}");
        }
    }

    #[test]
    fn a_props_alpha_saves_as_a_line_of_its_text() {
        let dir = tmp().join("alpha-prop");
        let _ = std::fs::remove_dir_all(&dir);
        let store = || FsStore {
            dir: dir.join("sprites"),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        };
        let mut e = Editor::new(Box::new(store()), "BARREL");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "prop lamp");
        e.key(Key::Enter);
        buttons_fit(&e);
        e.act(Action::Alpha(-1), false);
        e.act(Action::Save, false);
        let saved = last_harvest_pack::prop::read(
            "t",
            &std::fs::read(dir.join("props/lamp.prop.png")).unwrap(),
        )
        .unwrap();
        assert!(saved.text.contains("alpha 0.9\n"), "{}", saved.text);
        assert_eq!(
            Editor::new(Box::new(store()), "PROP_LAMP").alpha_spec(),
            [0.9]
        );
    }

    #[test]
    fn history_explains_when_there_is_none() {
        let mut e = editor();
        e.key(Key::Char('r'));
        assert!(e.browse.is_none());
        assert!(e.status.is_some());
    }
}
