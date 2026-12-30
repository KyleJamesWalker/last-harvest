//! Data read at startup: from a data pack the app installs, else the copies built in with the `embed` feature.

use std::borrow::Cow;
use std::sync::{Arc, Mutex, OnceLock};

use crate::art::{self, ATLAS_H, ATLAS_W};
use crate::detail::Detail;
use crate::sets::{self, ForSet, Held, PerSet};

/// Files a data pack supplies; any it leaves out fall back to the built-in copy.
#[derive(Default)]
pub struct Data {
    pub atlas: Option<Arc<[u8]>>,
    pub font: Option<Vec<u8>>,
    pub powerups: Option<String>,
    pub enemies: Option<String>,
    /// `props.txt`: the game's own props a map can place, and how they stand in the way.
    pub props_table: Option<String>,
    /// A pack's `tuning.txt`, setting over the game's own numbers.
    pub tuning: Option<String>,
    /// `effects.txt`: what each effect, swing and animal plays.
    pub effects: Option<String>,
    /// `ground.txt`: the ground a map paints.
    pub ground: Option<String>,
    /// `farm.txt`: how the random farm lays itself out.
    pub farm: Option<String>,
    /// A pack's `strings.txt`, its lines laid over the game's own.
    pub strings: Option<String>,
    /// A pack's own farms, which a player card picks.
    pub farms: Vec<FarmFile>,
    pub cards: Vec<Card>,
    /// The names of the enemy cards that come with the game, not from a mod or the player.
    pub built_in_cards: Vec<String>,
    /// Player cards, the same sheet as an enemy's with three walking frames, and an id and name for text.
    pub players: Vec<Card>,
    /// Players' own props for maps, a sheet of frames one row high with an id and how they stand for text.
    pub props: Vec<Card>,
    /// Hand-made maps, as found; install keeps the ones that read.
    pub maps: Vec<MapFile>,
    /// Changes to the game's own sprites, by name.
    pub sprites: Vec<SpriteFiles>,
    /// The ids of what came with the game, before any mod; None when nothing else was laid.
    pub made: Option<Vec<(Made, String)>>,
}

/// A kind of thing a mod or the player can add, for `made_by_game`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    Powerup,
    Enemy,
    Player,
    Map,
    Farm,
}

/// Whether `id` came with the game and not from a mod or the player.
pub(crate) fn made_by_game(made: Made, id: &str) -> bool {
    data_of_own()
        .made
        .as_ref()
        .is_none_or(|all| all.iter().any(|(m, i)| *m == made && i == id))
}

/// A pack's `sprites/<NAME>/` folder: a change to the game's sprite NAME. Each part left out keeps the game's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpriteFiles {
    pub name: String,
    /// `0.png`, `1.png` and so on: each frame's size in texture pixels and its RGBA.
    pub frames: Vec<([u32; 2], Vec<u8>)>,
    /// `stand.txt`, such as `prop 12`.
    pub stand: Option<String>,
    /// `clear.txt`: the colors the 3D view leaves out, one hex color a line; empty for none.
    pub clear: Option<String>,
    /// `depth.txt` and `outline.txt`: its style in the 3D view, such as `black` and `thin`.
    pub depth: Option<String>,
    pub outline: Option<String>,
    /// `top.png`: its Top strip, as `Art::top` says.
    pub top: Option<([u32; 2], Vec<u8>)>,
    /// `back0.png`, `back1.png` and so on: what each frame shows from behind, as `crate::back` says. Without frames of
    /// its own, each goes with the game's.
    pub backs: Vec<Option<([u32; 2], Vec<u8>)>>,
    /// `detail.txt`: how finely its pictures are drawn, as `Detail::parse` reads it; the older grid's when left out.
    pub detail: Option<String>,
}

/// A pack's own farm: `farms/<id>.txt` lays it out in place of `farm.txt`, and `farms/<id>.ground.txt` lays its
/// ground over `ground.txt`'s, by code. Either may be left out.
#[derive(Clone, Debug, Default)]
pub struct FarmFile {
    pub id: String,
    pub farm: Option<String>,
    pub ground: Option<String>,
}

/// A hand-made map's file name and text, as found.
pub struct MapFile {
    pub file: String,
    pub text: String,
}

/// A map that reads: its id from the file name, the name it gives itself, and its text, read again each run so
/// its scatter differs.
pub struct LoadedMap {
    pub id: String,
    pub name: String,
    pub text: String,
}

/// An enemy card: one `enemies.txt` section and a sheet of `frame`-sized cells, three across and five down.
/// The rows walk front, side and back, then flash and hurt with one frame per facing.
pub struct Card {
    /// Where it came from, for messages.
    pub name: String,
    pub text: String,
    pub frame: [u32; 2],
    /// RGBA, `frame[0] * 3` wide and `frame[1] * 5` tall; with a painted depth, each row's Top strip follows, one under
    /// another on the left.
    pub sheet: Vec<u8>,
    /// A player card's `last-harvest-worn` chunk, as `worn::parse_card` reads it; empty without one.
    pub worn: String,
    /// How finely it is drawn, from its `last-harvest-detail` and `last-harvest-grid` chunks.
    pub detail: Detail,
}

/// The game's own data, and a host's while this device plays with it.
static OWN: OnceLock<Data> = OnceLock::new();
static SHARED: ForSet<Data> = ForSet::new();
/// Sound files by name, with their bytes.
pub type Sounds = Vec<(String, Vec<u8>)>;

/// The sounds that came with `SHARED` and differ from the game's own.
static SHARED_SOUNDS: ForSet<Sounds> = ForSet::new();
static SHARED_ORIGIN: ForSet<Origin> = ForSet::new();

/// Where a host's content comes from, by its own word.
#[derive(Clone, Debug, PartialEq)]
pub struct Origin {
    /// As it reads after "from", such as "the shop's version".
    pub from: crate::Words,
    /// The game's number on Steam's store.
    pub steam_app: Option<u32>,
}

/// Where the host's content in use comes from, if it says.
pub(crate) fn origin() -> Option<Arc<Origin>> {
    SHARED_ORIGIN.get()
}
static OWN_MAPS: OnceLock<Vec<LoadedMap>> = OnceLock::new();
static SHARED_MAPS: ForSet<Vec<LoadedMap>> = ForSet::new();

/// The most bytes of content a host can send.
pub use last_harvest_lobby::CONTENT_MAX;

/// Content a host shares with guests who lack it.
pub struct Layer {
    /// The pack as sent, and its SHA-256.
    pub bytes: Arc<[u8]>,
    pub hash: [u8; 32],
    /// The fingerprint of this game's data without it, which a guest's must match.
    pub base: u64,
}

/// The start of this game's own content's hash, if it has any: a replay made with it names it.
pub fn content_name() -> Option<String> {
    let hash = &load_report().layer.as_ref()?.hash;
    Some(hash[..8].iter().map(|b| format!("{b:02x}")).collect())
}

/// What loaded beside the game's own data, and what couldn't, for players who can't read the log.
#[derive(Default)]
pub struct LoadReport {
    pub cards: usize,
    pub mods: Vec<String>,
    /// A line for each card or mod left out, and why.
    pub problems: Vec<String>,
    /// The game's release, and the one its `game_data.pak` was built for.
    pub version: String,
    pub pack_version: Option<String>,
    /// Where to put which `game_data.pak`, when there is none.
    pub missing_pack: Option<String>,
    /// Each mod pack laid over the data, by name, with a fingerprint of its files.
    pub mod_packs: Vec<(String, u64)>,
    /// Every mod pack found, on or off, in the order they layer.
    pub packs: Vec<FoundPack>,
    /// The player's own mods, cards or other files may change what a night plays. Data that came with the build, or
    /// that a host shares, doesn't count.
    pub changed_by_player: bool,
    /// The content this game plays with and shares with guests, when it has any.
    pub layer: Option<Layer>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoundPack {
    pub file: String,
    /// Its key in the save's `mods_off`.
    pub key: String,
    pub name: String,
    /// Its number, when it came from the store and not from the mods folder.
    pub item: Option<u64>,
    /// Laid over the data at this start.
    pub on: bool,
}

impl LoadReport {
    /// The game's release, and the pack's when it differs.
    pub fn versions(&self) -> String {
        match &self.pack_version {
            Some(p) if *p != self.version => format!("{}, data {p}", self.version),
            _ => self.version.clone(),
        }
    }
}

static REPORT: OnceLock<LoadReport> = OnceLock::new();
static PRINT: PerSet<u64> = PerSet::new();

/// A hash of the installed data the rules read, or none for the data built in.
pub fn fingerprint() -> Option<u64> {
    PRINT.get().copied()
}

/// The hash of the game's own data, whatever is in use.
pub fn own_fingerprint() -> Option<u64> {
    PRINT.own().get().copied()
}

/// Reads a host's content, lays it with this game's data and calls `share`; its numbers are the content's bytes and
/// the fingerprint the result must have.
pub type Taker = fn(&[u8], u64) -> Result<(), &'static str>;

static TAKER: OnceLock<Taker> = OnceLock::new();

/// The app can take a host's content, with `f`.
pub fn set_taker(f: Taker) {
    TAKER.set(f).ok();
}

pub(crate) fn taker() -> Option<Taker> {
    TAKER.get().copied()
}

/// The sound files that came with a host's data, while it's in use.
pub fn shared_sounds() -> Option<Arc<Sounds>> {
    SHARED_SOUNDS.get()
}

/// The number of the data set in use: 0 for the game's own, and a new one for each a host shares, so the renderer and
/// the sounds know to load theirs again.
pub fn set_number() -> u32 {
    sets::current()
}

/// What the game's own props blocked before the print counted it; art that blocks the same adds nothing to a print.
const BLOCKED_AT_FIRST: u64 = 0xf21c_8c5b_1e26_a498;

/// The hash `install` gives `data`.
pub fn print_of(data: &Data) -> u64 {
    print_on(data, art::BLOCKS_HASH)
}

/// The print of `data` with the game's own art blocking what `blocks` is the hash of.
fn print_on(data: &Data, blocks: u64) -> u64 {
    fn text(t: &Option<String>) -> &[u8] {
        t.as_deref().unwrap_or("").as_bytes()
    }
    let built = [
        built_in::POWERUPS,
        built_in::ENEMIES,
        built_in::PROPS,
        built_in::TUNING,
        built_in::EFFECTS,
        built_in::GROUND,
        built_in::FARM,
    ];
    let tables = [
        &data.powerups,
        &data.enemies,
        &data.props_table,
        &data.tuning,
        &data.effects,
        &data.ground,
        &data.farm,
    ]
    .map(text)
    .into_iter()
    .zip(built)
    .map(|(own, b)| {
        if own.is_empty() {
            b.unwrap_or("").as_bytes()
        } else {
            own
        }
    });
    let cards = data
        .cards
        .iter()
        .chain(&data.players)
        .chain(&data.props)
        .flat_map(|c| {
            // Only what an older game wouldn't read adds to the print, so the rest keeps the one it had.
            let tag = (!c.detail.is_old()).then(|| c.detail.name().as_bytes());
            [c.name.as_bytes(), c.text.as_bytes(), &c.sheet]
                .into_iter()
                .chain(tag)
        });
    let farms = data.farms.iter().flat_map(|f| {
        [
            f.id.as_bytes(),
            f.farm.as_deref().unwrap_or("").as_bytes(),
            f.ground.as_deref().unwrap_or("").as_bytes(),
        ]
    });
    let maps = data
        .maps
        .iter()
        .flat_map(|m| [m.file.as_bytes(), m.text.as_bytes()]);
    let sprites = data.sprites.iter().flat_map(|s| {
        [s.name.as_bytes()]
            .into_iter()
            .chain(s.frames.iter().map(|(_, px)| px.as_slice()))
            .chain([
                s.stand.as_deref().unwrap_or("").as_bytes(),
                s.clear.as_deref().unwrap_or("").as_bytes(),
            ])
            .chain(s.top.iter().map(|(_, px)| px.as_slice()))
            .chain(s.outline.as_deref().map(str::as_bytes))
            .chain(s.depth.as_deref().map(str::as_bytes))
            .chain(s.detail.as_deref().map(str::as_bytes))
            .chain(
                s.backs
                    .iter()
                    .map(|b| b.as_ref().map_or(&[][..], |(_, px)| px)),
            )
    });
    let blocked = blocks.to_le_bytes();
    let art = (blocks != BLOCKED_AT_FIRST).then_some(&blocked[..]);
    crate::replay::fingerprint(
        tables
            .chain(cards)
            .chain(farms)
            .chain(maps)
            .chain(sprites)
            .chain(art),
    )
}

/// Keeps the app's account of what it loaded; the first one stays.
pub fn report(r: LoadReport) {
    REPORT.set(r).ok();
}

pub fn load_report() -> &'static LoadReport {
    REPORT.get_or_init(LoadReport::default)
}

/// Problems found after the data loaded, such as a mod's sound that won't play.
static LATER: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Adds a problem found after the report was made; one in a host's data is the host's to report.
pub fn note(problem: String) {
    if !sets::is_own() {
        return;
    }
    LATER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(problem);
}

#[cfg(test)]
pub fn noted() -> Vec<String> {
    LATER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// How many things couldn't load, and the first of them, if any.
pub fn problems() -> Option<(usize, String)> {
    let later = LATER.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = load_report().problems.iter().chain(later.iter());
    let first = all.next()?.clone();
    Some((all.count() + 1, first))
}

/// The font and the tables are the repository's own, so every build carries them; only the sprite atlas
/// waits on the `embed` feature.
mod built_in {
    #[cfg(feature = "embed")]
    pub const ATLAS: Option<&[u8]> = Some(include_bytes!(concat!(env!("OUT_DIR"), "/art.rgba")));
    #[cfg(not(feature = "embed"))]
    pub const ATLAS: Option<&[u8]> = None;
    pub const FONT: Option<&[u8]> = Some(include_bytes!(
        "../../../assets/fonts/AtkinsonHyperlegible-Regular.ttf"
    ));
    pub const SIGN_FONT: &[u8] = include_bytes!("../../../assets/fonts/Jersey15-Regular.ttf");
    pub const POWERUPS: Option<&str> = Some(include_str!("../powerups.txt"));
    pub const ENEMIES: Option<&str> = Some(include_str!("../enemies.txt"));
    pub const PROPS: Option<&str> = Some(include_str!("../props.txt"));
    pub const EFFECTS: Option<&str> = Some(include_str!("../effects.txt"));
    pub const GROUND: Option<&str> = Some(include_str!("../ground.txt"));
    pub const FARM: Option<&str> = Some(include_str!("../farm.txt"));
    pub const TUNING: Option<&str> = Some(include_str!("../tuning.txt"));
}

/// Installs a pack's data and draws its cards' sprites into the atlas. It must come before anything reads the
/// data, which then can't change. Returns a line for each card left out, and why.
pub fn install(data: Data) -> Result<Vec<String>, String> {
    if OWN.get().is_some() {
        return Err("the game data was already read".into());
    }
    lay(data)
}

/// Plays with a host's `data` until `drop_shared`, in place of the game's own, which stays as it is. Nothing built from
/// the set in use before may be played on. Its tables must already read, as `check_tables` checks them.
pub fn share(data: Data, sounds: Sounds, origin: Option<Origin>) -> Result<Vec<String>, String> {
    drop_shared();
    data_of_own();
    sets::begin();
    SHARED_SOUNDS.set(sounds);
    if let Some(origin) = origin {
        SHARED_ORIGIN.set(origin);
    }
    lay(data).inspect_err(|_| drop_shared())
}

/// Goes back to the game's own data and frees what a host shared.
pub fn drop_shared() {
    sets::back_to_own();
    SHARED.clear();
    SHARED_MAPS.clear();
    SHARED_SOUNDS.clear();
    SHARED_ORIGIN.clear();
    crate::harvest::drop_shared_shapes();
}

/// Whether a host's data is in use.
pub fn is_shared() -> bool {
    !sets::is_own()
}

fn lay(mut data: Data) -> Result<Vec<String>, String> {
    if let Some(atlas) = &data.atlas
        && atlas.len() != (ATLAS_W * ATLAS_H * 4) as usize
    {
        return Err(format!(
            "the atlas is {} bytes, not {ATLAS_W}x{ATLAS_H} RGBA",
            atlas.len()
        ));
    }
    PRINT.set(print_of(&data));
    let mut notes = Vec::new();
    let cards = std::mem::take(&mut data.cards);
    let players = std::mem::take(&mut data.players);
    let props = std::mem::take(&mut data.props);
    let sprites = std::mem::take(&mut data.sprites);
    if !cards.is_empty() || !players.is_empty() || !props.is_empty() || !sprites.is_empty() {
        match data.atlas.take().or(built_in::ATLAS.map(Arc::from)) {
            Some(packed) => {
                let mut atlas = vec![0; art::SHEETS * art::SHEET];
                atlas[..art::SHEET].copy_from_slice(&packed);
                drop(packed);
                let base = data
                    .enemies
                    .as_deref()
                    .or(built_in::ENEMIES)
                    .unwrap_or_else(|| missing("enemies.txt"));
                let effects = data
                    .effects
                    .as_deref()
                    .or(built_in::EFFECTS)
                    .unwrap_or_else(|| missing("effects.txt"));
                notes = crate::harvest::install_cards(
                    &cards,
                    &players,
                    &props,
                    &sprites,
                    (base, effects, &data.built_in_cards),
                    &mut atlas,
                );
                data.atlas = Some(atlas.into());
            }
            None => {
                notes = cards
                    .iter()
                    .chain(&players)
                    .chain(&props)
                    .map(|c| c.name.clone())
                    .chain(sprites.iter().map(|s| format!("sprites/{}", s.name)))
                    .map(|name| format!("{name}: no sprite atlas to draw it into"))
                    .collect()
            }
        }
    }
    let files = std::mem::take(&mut data.maps);
    let farms = std::mem::take(&mut data.farms);
    let owners = crate::harvest::powerup_owners(
        data.powerups
            .as_deref()
            .or(built_in::POWERUPS)
            .unwrap_or_default(),
    );
    // Maps are checked against the data being installed, its ground and props, so that comes first.
    if sets::is_own() {
        OWN.set(data)
            .map_err(|_| "the game data was already read".to_string())?;
    } else {
        SHARED.set(data);
    }
    notes.extend(crate::harvest::install_farms(&farms));
    let known = crate::harvest::farm_ids();
    for look in crate::harvest::player_looks() {
        if let Some(f) = look.farm.as_ref().filter(|f| !known.contains(f)) {
            notes.push(format!(
                "player {}: no farm called {f}, so it plays on the game's",
                look.id
            ));
        }
    }
    for (powerup, player) in owners
        .iter()
        .filter(|(_, p)| !crate::harvest::player_looks().iter().any(|l| l.id == *p))
    {
        notes.push(format!(
            "powerups.txt [{powerup}]: no player card is [{player}], so no one is offered it"
        ));
    }
    let mut maps: Vec<LoadedMap> = Vec::new();
    for file in files {
        match crate::harvest::check_map_on_any_farm(&file.file, file.text) {
            Ok(map) => {
                maps.retain(|m| m.id != map.id);
                maps.push(map);
            }
            Err(e) if sets::is_own() => note(e),
            Err(e) => notes.push(e),
        }
    }
    if sets::is_own() {
        OWN_MAPS.set(maps).ok();
    } else {
        SHARED_MAPS.set(maps);
    }
    Ok(notes)
}

fn data_of_own() -> &'static Data {
    OWN.get_or_init(Data::default)
}

/// One of the data's texts, from the set in use.
fn text(of: impl Fn(&Data) -> &Option<String>) -> Option<Cow<'static, str>> {
    if sets::is_own() {
        return of(data_of_own()).as_deref().map(Cow::Borrowed);
    }
    let shared = SHARED.get()?;
    of(&shared).clone().map(Cow::Owned)
}

/// The set in use's text, else the one built in.
fn table(
    of: impl Fn(&Data) -> &Option<String>,
    own: Option<&'static str>,
    name: &str,
) -> Cow<'static, str> {
    text(of)
        .or(own.map(Cow::Borrowed))
        .unwrap_or_else(|| missing(name))
}

fn missing(what: &str) -> ! {
    panic!("no {what}: this build reads its data from game_data.pak beside the binary")
}

/// The sheets of a program that only checks packs, its props drawn in.
static CHECKED: OnceLock<Vec<u8>> = OnceLock::new();

/// Room for every sheet with the built-in sprites on the first, to draw a pack's props into for checks.
pub(crate) fn sheets_for_checks() -> Vec<u8> {
    let mut atlas = vec![0; art::SHEETS * art::SHEET];
    if let Some(packed) = built_in::ATLAS {
        atlas[..art::SHEET].copy_from_slice(packed);
    }
    atlas
}

/// Has `atlas` read the sheets a pack's props were drawn into.
pub(crate) fn keep_for_checks(sheets: Vec<u8>) {
    CHECKED.set(sheets).ok();
}

/// The sprites' sheets, as `art::pixels` says.
pub fn atlas() -> Held<u8> {
    if let Some(atlas) = SHARED.get().and_then(|d| d.atlas.clone()) {
        return Held::Shared(atlas);
    }
    Held::Own(
        data_of_own()
            .atlas
            .as_deref()
            .or(CHECKED.get().map(Vec::as_slice))
            .or(built_in::ATLAS)
            .unwrap_or_else(|| missing("sprite atlas")),
    )
}

/// The font of the game's own data: a host's is never used.
pub fn font() -> &'static [u8] {
    data_of_own()
        .font
        .as_deref()
        .or(built_in::FONT)
        .unwrap_or_else(|| missing("font"))
}

/// The face of the game's signs, headings and numbers; none when the player's own data brings a font, which then
/// draws everything.
pub fn sign_font() -> Option<&'static [u8]> {
    (font() == built_in_font()).then_some(built_in::SIGN_FONT)
}

/// The font built into the game, for when a pack's won't do.
pub fn built_in_font() -> &'static [u8] {
    built_in::FONT.unwrap_or_else(|| missing("font"))
}

/// The hand-made maps that read, in the order found; a later one replaces an earlier with the same id.
pub fn maps() -> Maps {
    if sets::is_own() {
        Maps::Own(OWN_MAPS.get().map_or(&[], Vec::as_slice))
    } else {
        Maps::Shared(SHARED_MAPS.get().unwrap_or_default())
    }
}

/// The maps of the set in use.
pub enum Maps {
    Own(&'static [LoadedMap]),
    Shared(Arc<Vec<LoadedMap>>),
}

impl std::ops::Deref for Maps {
    type Target = [LoadedMap];

    fn deref(&self) -> &[LoadedMap] {
        match self {
            Maps::Own(m) => m,
            Maps::Shared(m) => m,
        }
    }
}

pub fn powerups() -> Cow<'static, str> {
    table(|d| &d.powerups, built_in::POWERUPS, "powerups.txt")
}

/// The game's own props, as `props.txt` lists them.
pub fn props() -> Cow<'static, str> {
    table(|d| &d.props_table, built_in::PROPS, "props.txt")
}

/// How the random farm lays itself out, as `farm.txt` says.
pub fn farm() -> Cow<'static, str> {
    table(|d| &d.farm, built_in::FARM, "farm.txt")
}

/// The ground a map paints, as `ground.txt` says.
pub fn ground() -> Cow<'static, str> {
    table(|d| &d.ground, built_in::GROUND, "ground.txt")
}

/// What each effect, swing and animal plays, as `effects.txt` says.
pub fn effects() -> Cow<'static, str> {
    table(|d| &d.effects, built_in::EFFECTS, "effects.txt")
}

/// A pack's `tuning.txt`, if it has one; the game's own numbers are built in.
pub fn tuning() -> Option<Cow<'static, str>> {
    text(|d| &d.tuning)
}

/// A pack's `strings.txt`, if it has one; the game's own words are built in.
pub fn strings() -> Option<Cow<'static, str>> {
    text(|d| &d.strings)
}

/// Whether the set in use has the game's own `strings.txt`, so its words needn't be read again.
pub(crate) fn has_own_strings() -> bool {
    SHARED
        .get()
        .is_none_or(|d| d.strings == data_of_own().strings)
}

pub fn enemies() -> Cow<'static, str> {
    table(|d| &d.enemies, built_in::ENEMIES, "enemies.txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_of_the_games_own_tables_prints_as_the_built_in_data() {
        let own = |t: Option<&str>| t.map(String::from);
        let pack = Data {
            powerups: own(built_in::POWERUPS),
            enemies: own(built_in::ENEMIES),
            props_table: own(built_in::PROPS),
            tuning: own(built_in::TUNING),
            effects: own(built_in::EFFECTS),
            ground: own(built_in::GROUND),
            farm: own(built_in::FARM),
            ..Default::default()
        };
        assert_eq!(
            print_of(&pack),
            print_of(&Data::default()),
            "a native dev build and the web build of one commit agree"
        );
    }

    #[test]
    fn a_detail_an_older_game_wouldnt_read_changes_the_print_and_no_other_does() {
        let prop = |detail| Data {
            props: vec![Card {
                name: "log.prop.png".into(),
                text: "[log]".into(),
                frame: [2, 2],
                sheet: vec![9; 16],
                worn: String::new(),
                detail,
            }],
            ..Default::default()
        };
        let print = |d| print_of(&prop(Detail::parse(d).unwrap()));
        assert_eq!(
            print("0.5"),
            print("2 old"),
            "as the game before either printed them"
        );
        assert_ne!(print("0.5"), print("1"));
        assert_ne!(print("1"), print("2"));
        let sprite = |detail: Option<&str>| {
            print_of(&Data {
                sprites: vec![SpriteFiles {
                    name: "CAR_H".into(),
                    detail: detail.map(String::from),
                    ..Default::default()
                }],
                ..Default::default()
            })
        };
        assert_ne!(sprite(None), sprite(Some("1")));
        let backs = |backs| {
            print_of(&Data {
                sprites: vec![SpriteFiles {
                    name: "CAR_H".into(),
                    backs,
                    ..Default::default()
                }],
                ..Default::default()
            })
        };
        let back = Some(([1, 1], vec![9; 4]));
        assert_eq!(backs(Vec::new()), sprite(None), "none adds nothing");
        assert_ne!(backs(vec![back.clone()]), backs(vec![None, back]));
    }

    #[test]
    fn art_that_blocks_other_ground_changes_the_print() {
        let data = Data::default();
        let print = |blocks| print_on(&data, blocks);
        assert_ne!(print(1), print(BLOCKED_AT_FIRST));
        assert_ne!(print(1), print(2));
        assert_eq!(print_of(&data), print(art::BLOCKS_HASH));
    }

    #[test]
    fn versions_name_the_pack_only_when_it_differs() {
        let report = |pack: Option<&str>| LoadReport {
            version: "v0.2.0".into(),
            pack_version: pack.map(String::from),
            ..Default::default()
        };
        assert_eq!(report(Some("v0.2.0")).versions(), "v0.2.0");
        assert_eq!(report(None).versions(), "v0.2.0");
        assert_eq!(report(Some("v0.1.0")).versions(), "v0.2.0, data v0.1.0");
    }
}
