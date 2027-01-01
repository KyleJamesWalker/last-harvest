//! Finds `game_data.pak` and any enemy cards, hands their data to the game, and gathers the sound files.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use last_harvest_game::art;
use last_harvest_game::data::{self, Card, Data, Made, MapFile};
use last_harvest_game::{DAWN_MUSIC, NIGHT_MUSIC};
use last_harvest_pack::{self as pack, Home, Pak, card};

use crate::log;
use crate::map_music::Songs;
use crate::platform::Item;
use crate::samples::{self, Files};

/// The game's data, beside the binary: the pack and the enemy cards. What the game writes stays out of it.
const DATA: &str = "data";
const PAK: &str = "data/game_data.pak";

/// A store build's `game_data.pak`, built into the binary so it never looks beside it or downloads one.
#[cfg(all(feature = "store", not(any(target_os = "android", target_os = "ios"))))]
const STORE_PAK: &[u8] = include_bytes!(env!("LAST_HARVEST_BUNDLED_PAK"));

/// The weapon section the range tries, laid over the powerups the game installs.
static TRIED: Mutex<Option<String>> = Mutex::new(None);

/// The `effects.txt` sections the range tries, such as its weapon's shot style, laid over the effects installed.
static TRIED_EFFECTS: Mutex<Option<String>> = Mutex::new(None);

/// Lays a weapon's `powerups.txt` section over the powerups the next install hands the game.
pub fn try_section(section: &str) {
    if let Ok(mut t) = TRIED.lock() {
        *t = Some(section.to_string());
    }
}

/// Lays what a range setup tries over the next install: its weapon's section and its `effects.txt` sections.
pub fn try_setup(setup: &last_harvest_game::RangeSetup) {
    if let Some(section) = &setup.section {
        try_section(section);
    }
    if let (Some(effects), Ok(mut t)) = (&setup.effects, TRIED_EFFECTS.lock()) {
        *t = Some(effects.clone());
    }
}

/// What `LAST_HARVEST_RANGE` asks the range to try: a file holding a setup, or the setup itself, such as `rifle:3`.
/// Its section, if it has one, is laid over the powerups the game installs.
#[cfg(not(target_arch = "wasm32"))]
pub fn range_setup() -> Option<last_harvest_game::RangeSetup> {
    let value = std::env::var("LAST_HARVEST_RANGE").ok()?;
    let text = std::fs::read_to_string(&value).unwrap_or(value);
    match last_harvest_game::RangeSetup::read(&text) {
        Ok(setup) => {
            try_setup(&setup);
            log!("range: {} at level {}", setup.weapon, setup.level);
            Some(setup)
        }
        Err(e) => {
            log!("range: LAST_HARVEST_RANGE: {e}");
            None
        }
    }
}

fn data_folder() -> Option<PathBuf> {
    Some(crate::home()?.join(DATA))
}

/// `LAST_HARVEST_PAK`, else `data/game_data.pak` beside the binary.
fn find() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LAST_HARVEST_PAK") {
        return Some(path.into());
    }
    let pak = data_folder()?.join("game_data.pak");
    pak.is_file().then_some(pak)
}

/// A fetch that failed this session isn't tried again.
#[cfg(not(any(target_arch = "wasm32", feature = "store")))]
static FETCH_FAILED: AtomicBool = AtomicBool::new(false);

/// Downloads this release's `game_data.pak` into `data/` with the system's `curl`, keeping it only when it matches
/// the sha256 the release gives and reads. A dev build, or a run with `LAST_HARVEST_PAK` set, does not fetch one.
#[cfg(not(any(target_arch = "wasm32", feature = "store")))]
fn fetch_release_pack() -> Option<(Pak, PathBuf)> {
    if cfg!(feature = "embed")
        || std::env::var_os("LAST_HARVEST_PAK").is_some()
        || FETCH_FAILED.load(Ordering::Relaxed)
    {
        return None;
    }
    let dir = data_folder()?;
    let downloads = std::env::var("LAST_HARVEST_DOWNLOADS").ok();
    let base = downloads
        .as_deref()
        .unwrap_or("https://github.com/KyleJamesWalker/last-harvest/releases/download");
    let api = std::env::var("LAST_HARVEST_API").ok();
    let api = api
        .as_deref()
        .unwrap_or("https://api.github.com/repos/KyleJamesWalker/last-harvest/releases");
    let got = fetch_pack_into(&dir, crate::VERSION, base, api);
    FETCH_FAILED.store(got.is_none(), Ordering::Relaxed);
    got
}

#[cfg(not(any(target_arch = "wasm32", feature = "store")))]
fn curl() -> std::process::Command {
    let mut c = std::process::Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    c.args(["-fsSL", "--connect-timeout", "2"]);
    c
}

#[cfg(not(any(target_arch = "wasm32", feature = "store")))]
fn fetch_pack_into(
    dir: &std::path::Path,
    version: &str,
    downloads: &str,
    api: &str,
) -> Option<(Pak, PathBuf)> {
    use sha2::Digest;
    if !version.starts_with('v') {
        return None;
    }
    let index = format!("{api}/tags/{version}");
    let release = curl()
        .args(["--max-time", "10"])
        .arg(&index)
        .output()
        .ok()
        .filter(|o| o.status.success());
    let Some(want) = release.and_then(|o| pak_digest(&String::from_utf8_lossy(&o.stdout))) else {
        log!("data: no sha256 for game_data.pak from {index}");
        return None;
    };
    std::fs::create_dir_all(dir).ok()?;
    let dest = dir.join("game_data.pak");
    let part = dir.join("game_data.pak.part");
    let _ = std::fs::remove_file(&part);
    let url = format!("{downloads}/{version}/game_data.pak");
    log!("data: fetching {url}");
    let ok = curl()
        .args(["--max-time", "60", "-o"])
        .arg(&part)
        .arg(&url)
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        log!("data: couldn't download {url}");
        let _ = std::fs::remove_file(&part);
        return None;
    }
    let sum: String = std::fs::read(&part)
        .map(|b| {
            sha2::Sha256::digest(b)
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect()
        })
        .unwrap_or_default();
    if sum != want {
        log!("data: {url} doesn't match the release's sha256");
        let _ = std::fs::remove_file(&part);
        return None;
    }
    match Pak::open(&part) {
        Ok(pak) => {
            if let Err(e) = std::fs::rename(&part, &dest) {
                log!("data: {}: {e}", dest.display());
                let _ = std::fs::remove_file(&part);
                return None;
            }
            Some((pak, dest))
        }
        Err(e) => {
            log!("data: downloaded pack rejected: {e}");
            let _ = std::fs::remove_file(&part);
            None
        }
    }
}

#[cfg(any(target_arch = "wasm32", feature = "store"))]
fn fetch_release_pack() -> Option<(Pak, PathBuf)> {
    None
}

/// The sha256 a GitHub release's JSON gives its `game_data.pak` asset, whatever the key order and nesting.
#[cfg(not(any(target_arch = "wasm32", feature = "store")))]
fn pak_digest(json: &str) -> Option<String> {
    let b = json.as_bytes();
    let (mut i, mut depth, mut key) = (0, 0, None::<String>);
    let mut objects: Vec<(Option<String>, Option<String>)> = vec![(None, None)];
    while i < b.len() {
        match b[i] {
            b'"' => {
                let mut s = Vec::new();
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    if let Some(&c) = b.get(i) {
                        s.push(c);
                    }
                    i += 1;
                }
                let s = String::from_utf8_lossy(&s).into_owned();
                let next = b[(i + 1).min(b.len())..]
                    .iter()
                    .find(|c| !c.is_ascii_whitespace());
                if next == Some(&b':') {
                    key = Some(s);
                } else {
                    match key.take().as_deref() {
                        Some("name") => objects[depth].0 = Some(s),
                        Some("digest") => objects[depth].1 = Some(s),
                        _ => {}
                    }
                }
            }
            b'{' => {
                depth += 1;
                objects.resize(depth + 1, (None, None));
                objects[depth] = (None, None);
                key = None;
            }
            b'}' => {
                if let (Some("game_data.pak"), Some(d)) =
                    (objects[depth].0.as_deref(), objects[depth].1.as_deref())
                    && let Some(hex) = d.strip_prefix("sha256:")
                {
                    return Some(hex.to_ascii_lowercase());
                }
                depth = depth.saturating_sub(1);
            }
            b'[' | b',' => key = None,
            _ => {}
        }
        i += 1;
    }
    None
}

/// `LAST_HARVEST_ENEMIES`, else `data/enemies` beside the binary.
pub(crate) fn cards_folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LAST_HARVEST_ENEMIES") {
        return Some(dir.into());
    }
    Some(data_folder()?.join("enemies"))
}

/// `LAST_HARVEST_PLAYERS`, else `data/players` beside the binary.
pub(crate) fn players_folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LAST_HARVEST_PLAYERS") {
        return Some(dir.into());
    }
    Some(data_folder()?.join("players"))
}

/// `LAST_HARVEST_MAPS`, else `data/maps` beside the binary.
pub(crate) fn maps_folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LAST_HARVEST_MAPS") {
        return Some(dir.into());
    }
    Some(data_folder()?.join("maps"))
}

/// `LAST_HARVEST_FARMS`, else `data/farms` beside the binary.
fn farms_folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LAST_HARVEST_FARMS") {
        return Some(dir.into());
    }
    Some(data_folder()?.join("farms"))
}

/// The farms among a farms folder's `files`, by id, noting any that won't read.
fn read_farms(files: Vec<(String, Vec<u8>)>, problems: &mut Vec<String>) -> Vec<data::FarmFile> {
    let pak = Pak::from_files(
        files
            .into_iter()
            .map(|(name, bytes)| (format!("{}{name}", pack::FARMS), bytes))
            .collect(),
    );
    pak.farms()
        .into_iter()
        .filter_map(|f| f.map_err(|e| problems.push(e)).ok())
        .collect()
}

/// `LAST_HARVEST_PROPS`, else `data/props` beside the binary.
pub(crate) fn props_folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LAST_HARVEST_PROPS") {
        return Some(dir.into());
    }
    Some(data_folder()?.join("props"))
}

/// The props among `files`, by name, noting any that don't read.
fn read_props(files: Vec<(String, Vec<u8>)>, problems: &mut Vec<String>) -> Vec<Card> {
    let props = files
        .into_iter()
        .filter(|(name, _)| name.ends_with(pack::prop::EXTENSION));
    props
        .filter_map(|(name, bytes)| {
            pack::prop::read(&name, &bytes)
                .map_err(|e| problems.push(e))
                .ok()
        })
        .collect()
}

/// The map files among `files`, by name, noting any that aren't text.
fn read_maps(files: Vec<(String, Vec<u8>)>, problems: &mut Vec<String>) -> Vec<MapFile> {
    let ext = last_harvest_game::MAP_EXTENSION;
    let maps = files.into_iter().filter(|(name, _)| name.ends_with(ext));
    maps.filter_map(|(file, bytes)| match String::from_utf8(bytes) {
        Ok(text) => Some(MapFile { file, text }),
        Err(_) => {
            problems.push(format!("{file}: not text"));
            None
        }
    })
    .collect()
}

/// Each enemy card's own death sound by card name, as `kill-<id>.ogg` or `.wav` and its bytes, in the order read.
type OwnSounds = Vec<(String, Option<(String, Vec<u8>)>)>;

/// Reads the cards of `kind` among `files`, by name, noting any that aren't, and adds each enemy card's own death
/// sound, or None, to `own`. A sound that won't read is noted and the card loads without it.
fn read_cards(
    kind: card::Kind,
    files: Vec<(String, Vec<u8>)>,
    problems: &mut Vec<String>,
    own: &mut OwnSounds,
) -> Vec<Card> {
    let mut cards = Vec::new();
    for (name, bytes) in files
        .into_iter()
        .filter(|(name, _)| name.ends_with(kind.extension()))
    {
        match card::read_as(kind, &name, &bytes) {
            Ok(c) if kind == card::Kind::Enemy => {
                let id = last_harvest_game::card_fields(&c.text)
                    .map(|f| f.id)
                    .unwrap_or_default();
                let sound = card::sound(&bytes)
                    .map_err(|e| problems.push(format!("{name}: {e}")))
                    .ok()
                    .flatten();
                own.push((
                    name,
                    sound.map(|(ext, s)| (format!("kill-{id}.{ext}"), s.to_vec())),
                ));
                cards.push(c);
            }
            Ok(c) => cards.push(c),
            Err(e) => problems.push(e),
        }
    }
    cards
}

/// `LAST_HARVEST_MODS`, else `data/mods` beside the binary.
pub(crate) fn mods_folder() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LAST_HARVEST_MODS") {
        return Some(dir.into());
    }
    Some(data_folder()?.join("mods"))
}

/// A mod pack as the game lays it over its data, or why it can't be: it doesn't read, or its atlas or tables would
/// stop the game.
pub fn read_mod(pak: Result<Pak, String>) -> Result<Pak, String> {
    let pak = pak?;
    pak.check_mod()?;
    Ok(pak)
}

/// The packs in the mods folder, in name order, by file name; one that doesn't read is left out and noted.
pub(crate) fn read_mods(problems: &mut Vec<String>) -> Vec<(String, Pak)> {
    let Some(dir) = mods_folder() else {
        return Vec::new();
    };
    let mut mods = Vec::new();
    for (name, bytes) in samples::read_files(&dir, &[".pak"]) {
        match Pak::read(std::io::Cursor::new(bytes)) {
            Ok(p) => {
                let p = p.with_home(Home::At(dir.join(&name)));
                mods.push((name, p));
            }
            Err(e) => problems.push(format!("{name}: {e}")),
        }
    }
    mods
}

/// What the store has for this player, as the data was loaded.
static ITEMS: Mutex<Vec<Item>> = Mutex::new(Vec::new());

/// The mods folder's packs, as the data was loaded.
#[cfg(not(target_arch = "wasm32"))]
static MODS: Mutex<Option<Seen>> = Mutex::new(None);

/// Each pack's file name, length and time.
#[cfg(not(target_arch = "wasm32"))]
type Seen = Vec<(std::ffi::OsString, u64, Option<std::time::SystemTime>)>;

#[cfg(not(target_arch = "wasm32"))]
fn packs_in(dir: Option<PathBuf>) -> Seen {
    let files = dir.and_then(|d| std::fs::read_dir(d).ok());
    let mut seen: Seen = files
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "pak"))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((e.file_name(), m.len(), m.modified().ok()))
        })
        .collect();
    seen.sort();
    seen
}

/// Whether the mods folder's packs aren't the ones this start found, such as after the mod editor's Export all.
#[cfg(not(target_arch = "wasm32"))]
pub fn mods_changed() -> bool {
    let held = MODS.lock().ok().and_then(|held| held.clone());
    held.is_some_and(|held| held != packs_in(mods_folder()))
}

/// The game's own data as a file for the mod editor. A store build writes out the pack it carries, without the
/// store's own content.
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub(crate) fn for_editor(home: &std::path::Path) -> std::io::Result<Option<PathBuf>> {
    #[cfg(feature = "store")]
    if std::env::var_os("LAST_HARVEST_PAK").is_none() {
        let path = home.join("editor-data.pak");
        if std::fs::read(&path).is_ok_and(|b| b == STORE_PAK) {
            return Ok(Some(path));
        }
        let part = path.with_extension("part");
        std::fs::write(&part, STORE_PAK)?;
        std::fs::rename(&part, &path)?;
        return Ok(Some(path));
    }
    let _ = home;
    Ok(find())
}

/// Gives the store's items to lay under the mods folder's packs; call it before loading.
#[cfg(not(target_arch = "wasm32"))]
pub fn set_items(items: Vec<Item>) {
    if let Ok(mut held) = MODS.lock() {
        *held = Some(packs_in(mods_folder()));
    }
    if let Ok(mut held) = ITEMS.lock() {
        *held = items;
    }
}

/// Whether the store's items, now `items`, would load otherwise at the next start.
#[cfg(not(target_arch = "wasm32"))]
pub fn items_changed(items: &[Item]) -> bool {
    let ready = |items: &[Item]| {
        let ready = items.iter().filter(|i| i.folder.is_some());
        let mut ready: Vec<_> = ready.map(|i| (i.number, i.updated)).collect();
        ready.sort_unstable();
        ready
    };
    ITEMS.lock().is_ok_and(|held| ready(&held) != ready(items))
}

/// An item's name among the packs and its key in the save; a pack's file name ends in `.pak`, so none has it.
const ITEM: &str = "item-";

fn item_number(file: &str) -> Option<u64> {
    file.strip_prefix(ITEM)?.parse().ok()
}

/// The store's items and those in `LAST_HARVEST_ITEMS`, a folder of folders named by number, in number order. One
/// that doesn't read is left out and noted.
fn read_items(problems: &mut Vec<String>) -> Vec<(String, Pak)> {
    let mut folders: BTreeMap<u64, PathBuf> = std::env::var_os("LAST_HARVEST_ITEMS")
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path())))
        .collect();
    if let Ok(items) = ITEMS.lock() {
        let ready = items
            .iter()
            .filter_map(|i| Some((i.number, i.folder.clone()?)));
        folders.extend(ready);
    }
    let mut packs = Vec::new();
    for (number, folder) in folders {
        let file = format!("{ITEM}{number}");
        match Pak::read_folder(&folder) {
            Ok(p) if p.get(pack::ATLAS).is_some() => {
                problems.push(format!("{file}: it holds the game's own art"));
            }
            Ok(p) => packs.push((file, p)),
            Err(e) => problems.push(format!("{file}: {e}")),
        }
    }
    packs
}

/// The id every card editor export had before packs had names, so it names no pack.
const OLD_EDITOR_ID: &str = "my-cards";

/// The key a pack's own id gives it, if it has one.
pub(crate) fn pack_id(p: &Pak) -> Option<String> {
    p.id()
        .filter(|id| *id != OLD_EDITOR_ID)
        .map(last_harvest_game::pack_key)
        .filter(|k| !k.is_empty())
}

/// Each pack's key for the save: its id, else its file name, and its file name where two share an id.
pub(crate) fn mod_keys(packs: &[(String, Pak)]) -> Vec<String> {
    let own = |key: String| match item_number(&key) {
        Some(_) => last_harvest_game::pack_key(&format!("pak-{key}")),
        None => key,
    };
    let stem = |file: &str| match item_number(file) {
        Some(_) => file.to_string(),
        None => own(last_harvest_game::pack_key(
            file.strip_suffix(".pak").unwrap_or(file),
        )),
    };
    let first: Vec<String> = packs
        .iter()
        .map(|(file, p)| {
            let id = pack_id(p).filter(|_| item_number(file).is_none());
            id.map(own).unwrap_or_else(|| stem(file))
        })
        .collect();
    first
        .iter()
        .zip(packs)
        .map(|(k, (file, _))| {
            if first.iter().filter(|o| *o == k).count() > 1 {
                stem(file)
            } else {
                k.clone()
            }
        })
        .collect()
}

/// The packs to lay over the data, in order, and every pack found, on or off; an on pack `read_mod` refuses is
/// left out and noted.
fn choose_mods(
    found: Vec<(String, Pak)>,
    off: &[String],
    problems: &mut Vec<String>,
) -> (Vec<(String, Pak)>, Vec<data::FoundPack>) {
    let keys = mod_keys(&found);
    let (mut on, mut all) = (Vec::new(), Vec::new());
    for ((file, p), key) in found.into_iter().zip(keys) {
        let name = p
            .name()
            .or(p.id())
            .map(String::from)
            .unwrap_or_else(|| file.strip_suffix(".pak").unwrap_or(&file).to_string());
        let wanted = !off.contains(&key);
        let loaded = wanted
            && match read_mod(Ok(p)) {
                Ok(p) => {
                    on.push((file.clone(), p));
                    true
                }
                Err(e) => {
                    problems.push(format!("{file}: {e}"));
                    false
                }
            };
        if wanted && !loaded {
            continue;
        }
        all.push(data::FoundPack {
            item: item_number(&file),
            file,
            key,
            name,
            on: loaded,
        });
    }
    (on, all)
}

/// Installs the pack's data, with any mods laid over it, and the enemy cards in the game, which must happen before
/// the game starts, and returns the sound files: a sounds folder named by `LAST_HARVEST_SOUNDS`, else the pack's,
/// else a sounds folder found nearby, with the mods' sounds over either.
pub fn load() -> Result<Files, String> {
    load_without(&[])
}

/// `load` leaving out the mod packs whose keys are `off`.
pub fn load_without(off: &[String]) -> Result<Files, String> {
    #[cfg(all(feature = "store", not(any(target_os = "android", target_os = "ios"))))]
    if std::env::var_os("LAST_HARVEST_PAK").is_none() {
        return match Pak::read(std::io::Cursor::new(STORE_PAK)) {
            Ok(pak) => {
                log!(
                    "data: built-in game_data.pak ({})",
                    pak.version().unwrap_or("no version")
                );
                install_noting(Some(pak), None, Vec::new(), Vec::new(), off)
            }
            Err(e) => {
                log!("data: built-in game_data.pak: {e}");
                let missing = (!cfg!(feature = "embed"))
                    .then(|| format!("This build's game_data.pak won't open: {e}"));
                install_noting(
                    None,
                    missing,
                    Vec::new(),
                    vec![format!("game_data.pak: {e}")],
                    off,
                )
            }
        };
    }
    let mut missing_pack = None;
    let mut problems = Vec::new();
    let folder = || missing(data_folder().map_or_else(|| DATA.into(), |d| d.display().to_string()));
    let base = match find().map(|path| (Pak::open(&path), path)) {
        Some((Ok(pak), path)) => {
            log!(
                "data: {} ({})",
                path.display(),
                pak.version().unwrap_or("no version")
            );
            Some(pak)
        }
        // A pack that won't open is a missing one: an update that swapped the binary but not its pack leaves one.
        Some((Err(e), path)) => {
            log!("data: {}: {e}", path.display());
            if let Some((pak, fetched)) = fetch_release_pack() {
                log!(
                    "data: {} ({})",
                    fetched.display(),
                    pak.version().unwrap_or("no version")
                );
                Some(pak)
            } else {
                problems.push(format!("game_data.pak: {e}"));
                if cfg!(feature = "embed") {
                    log!("data: built in");
                } else {
                    missing_pack = Some(folder());
                }
                None
            }
        }
        None if !cfg!(feature = "embed") => {
            if let Some((pak, path)) = fetch_release_pack() {
                log!(
                    "data: {} ({})",
                    path.display(),
                    pak.version().unwrap_or("no version")
                );
                Some(pak)
            } else {
                let message = folder();
                log!("data: no {PAK} beside the binary. {message}");
                missing_pack = Some(message);
                None
            }
        }
        None => {
            log!("data: built in");
            None
        }
    };
    install_noting(base, missing_pack, Vec::new(), problems, off)
}

/// `load` with the pack already open, or none for the built-in data. A web page has no data folder beside it, so
/// it fetches the pack itself and finds no mods or cards.
pub fn install(base: Option<Pak>, missing_pack: Option<String>) -> Result<Files, String> {
    install_noting(base, missing_pack, Vec::new(), Vec::new(), &[])
}

/// `install` leaving out the mod packs whose keys are `off`.
pub fn install_without(
    base: Option<Pak>,
    missing_pack: Option<String>,
    off: &[String],
) -> Result<Files, String> {
    install_noting(base, missing_pack, Vec::new(), Vec::new(), off)
}

/// `install` with `mods` laid over the mods folder's, in order, by name, and `problems` already found reading them:
/// a web page keeps its mods in the browser.
pub fn install_with(
    base: Pak,
    mods: Vec<(String, Pak)>,
    problems: Vec<String>,
    off: &[String],
) -> Result<Files, String> {
    install_noting(Some(base), None, mods, problems, off)
}

/// Drops each of the base pack's tables that the game would refuse, noting why, so the built-in one stands in.
fn drop_refused_tables(pak: &mut Pak, problems: &mut Vec<String>) {
    for (file, e) in pak.table_problems() {
        pak.take(file);
        problems.push(format!("game_data.pak: {e}; using the game's own {file}"));
    }
}

fn install_noting(
    base: Option<Pak>,
    missing_pack: Option<String>,
    more: Vec<(String, Pak)>,
    problems: Vec<String>,
    off: &[String],
) -> Result<Files, String> {
    let pack_version = base.as_ref().and_then(Pak::version).map(String::from);
    let content = missing_pack.is_none().then(own_content).flatten();
    let keep = match &base {
        Some(b) => Some(b.clone().without_sounds()),
        None => missing_pack.is_none().then(Pak::empty),
    };
    let (content, shared) = content.map(|c| (c.pak, c.shared)).unzip();
    let laid = lay_out(
        base,
        content,
        missing_pack.is_some(),
        more.clone(),
        off,
        problems,
    )?;
    let layer = match (shared, &keep) {
        (Some(bytes), Some(base)) => {
            let base = lay_out(
                Some(base.clone()),
                None,
                false,
                more.clone(),
                off,
                Vec::new(),
            )?;
            Some(data::Layer {
                base: data::print_of(&base.data),
                hash: hash_of(&bytes),
                bytes: bytes.into(),
            })
        }
        _ => None,
    };
    if laid.packs.iter().any(|p| !p.on) {
        log!(
            "mods off: {:?}",
            laid.packs
                .iter()
                .filter(|p| !p.on)
                .map(|p| &p.file)
                .collect::<Vec<_>>()
        );
    }
    let mods: Vec<String> = laid.mods.iter().map(|(n, _)| n.clone()).collect();
    if !mods.is_empty() {
        log!("mods: {mods:?}");
    }
    let cards = laid.card_names();
    let mut problems = laid.problems;
    let left_out = data::install(laid.data)?;
    if !cards.is_empty() {
        log!("cards: {cards:?}");
    }
    let loaded = cards
        .iter()
        .filter(|c| {
            !left_out.iter().any(|l| {
                l.strip_prefix(c.as_str())
                    .is_some_and(|r| r.starts_with(": "))
            })
        })
        .count();
    problems.extend(left_out);
    for problem in &problems {
        log!("left out: {problem}");
    }
    if let Some(base) = keep.filter(|_| layer.is_none()) {
        SOURCE
            .set(Source {
                base,
                more,
                off: off.to_vec(),
            })
            .ok();
        data::set_taker(share);
    }
    SONGS.set(laid.songs).ok();
    data::report(data::LoadReport {
        cards: loaded,
        mods,
        problems,
        version: crate::VERSION.into(),
        pack_version,
        missing_pack,
        mod_packs: laid.mods,
        packs: laid.packs,
        layer,
        changed_by_player: laid.changed,
    });
    log!("audio: {} sound files", laid.sounds.len());
    Ok(laid.sounds)
}

/// What the game's own data was laid from, kept so a host's content can go under the player's mods in it.
struct Source {
    base: Pak,
    more: Vec<(String, Pak)>,
    off: Vec<String>,
}

static SOURCE: OnceLock<Source> = OnceLock::new();

static SONGS: OnceLock<Songs> = OnceLock::new();

/// The music the packs installed bring for their maps.
pub(crate) fn songs() -> Option<&'static Songs> {
    SONGS.get()
}

const _: () = assert!(pack::LAYER_MAX == data::CONTENT_MAX as usize);

/// Content laid between the base pack and the mods.
struct Content {
    pak: Pak,
    /// What a host shares of it with its guests: all but its maps' music, which would be most of what they wait for.
    shared: Vec<u8>,
}

/// The pack in `bytes` as a host shares it.
fn to_share(bytes: &[u8], mut pak: Pak) -> Option<Vec<u8>> {
    let all = pak.paths().len();
    Songs::default().take_from(&mut pak);
    if pak.paths().len() == all {
        return Some(bytes.to_vec());
    }
    let mut out = std::io::Cursor::new(Vec::new());
    pack::write(&mut out, &pak.into_files()).ok()?;
    Some(out.into_inner())
}

/// The content this build carries, or the pack `LAST_HARVEST_CONTENT` names; one a guest would refuse is left out.
fn own_content() -> Option<Content> {
    #[cfg(store_content)]
    let built_in = std::env::var_os("LAST_HARVEST_PAK").is_none().then(|| {
        let bytes: &[u8] = include_bytes!(env!("LAST_HARVEST_BUNDLED_CONTENT"));
        (std::borrow::Cow::Borrowed(bytes), Home::BuiltIn(bytes))
    });
    #[cfg(not(store_content))]
    let built_in: Option<(std::borrow::Cow<'static, [u8]>, Home)> = None;
    let named = || {
        let path = std::env::var_os("LAST_HARVEST_CONTENT")?;
        let bytes = std::fs::read(&path)
            .inspect_err(|e| log!("data: LAST_HARVEST_CONTENT: {e}"))
            .ok()?;
        Some((bytes.into(), Home::At(path.into())))
    };
    let (bytes, home) = built_in.or_else(named)?;
    match pack::read_layer(&bytes) {
        Ok(pak) => Some(Content {
            shared: to_share(&bytes, pak.clone())?,
            pak: pak.with_home(home),
        }),
        Err(e) => {
            log!("data: content left out: {e}");
            None
        }
    }
}

/// The prints of the game's own sounds, cards, props and sprites, which no pack may hand on.
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub(crate) fn own_prints() -> Result<std::collections::HashSet<[u8; 32]>, String> {
    #[cfg(feature = "store")]
    let built_in = std::env::var_os("LAST_HARVEST_PAK")
        .is_none()
        .then(|| Pak::read(std::io::Cursor::new(STORE_PAK)));
    #[cfg(not(feature = "store"))]
    let built_in = None;
    let base = built_in.or_else(|| Some(Pak::open(&find()?)));
    let base = base
        .unwrap_or_else(|| Err("no game_data.pak".into()))
        .map_err(|e| format!("The game's own files can't be read to check it against: {e}"))?;
    Ok(own_content()
        .map(|c| c.pak)
        .into_iter()
        .chain([base])
        .flat_map(|p| {
            let paths = p.paths();
            let all = paths
                .iter()
                .flat_map(|f| prints(f, p.get(f).unwrap_or_default()));
            all.collect::<Vec<_>>()
        })
        .collect())
}

/// The prints of a file of art or sound, and of the sound inside a card; none for a table or a map, which are text.
#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_os = "ios")))]
pub(crate) fn prints(path: &str, bytes: &[u8]) -> Vec<[u8; 32]> {
    if ![".png", ".ogg", ".wav"].iter().any(|e| path.ends_with(e)) {
        return Vec::new();
    }
    let inner = pack::card::sound(bytes).ok().flatten().map(|(_, s)| s);
    [Some(bytes), inner]
        .into_iter()
        .flatten()
        .map(hash_of)
        .collect()
}

pub fn hash_of(bytes: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(bytes).into()
}

/// Reading a host's content, whose words a panic's message may hold.
static READING: AtomicBool = AtomicBool::new(false);

/// What to report of a panic with a host's content about: only where it was, as its message may quote the content.
pub fn guarded_words(info: &std::panic::PanicHookInfo<'_>) -> Option<String> {
    if !READING.load(Ordering::Relaxed) && !data::is_shared() {
        return None;
    }
    let at = info.location().map(|l| l.to_string()).unwrap_or_default();
    Some(format!("panicked at {at} with a host's content in use"))
}

/// Plays with the content a host shared, laid under this player's own mods, until `data::drop_shared`. `print` is what
/// the host's rules come to with it. Nothing in it is logged, and an error names nothing in it.
pub fn share(bytes: &[u8], print: u64) -> Result<(), &'static str> {
    READING.store(true, Ordering::Relaxed);
    let shared = std::panic::catch_unwind(|| lay_shared(bytes, Some(print)));
    READING.store(false, Ordering::Relaxed);
    shared.unwrap_or_else(|_| {
        data::drop_shared();
        Err("its data won't read")
    })
}

/// `share` with whatever rules the content makes, and any panic let through, for a test of damaged content.
#[doc(hidden)]
pub fn share_any(bytes: &[u8]) -> Result<(), &'static str> {
    lay_shared(bytes, None)
}

fn lay_shared(bytes: &[u8], print: Option<u64>) -> Result<(), &'static str> {
    let source = SOURCE.get().ok_or("this game can't take shared content")?;
    let content = pack::read_layer(bytes)?;
    let origin = content.origin();
    let laid = lay_out(
        Some(source.base.clone()),
        Some(content),
        false,
        source.more.clone(),
        &source.off,
        Vec::new(),
    )
    .map_err(|_| "its tables won't read")?;
    if print.is_some_and(|p| p != data::print_of(&laid.data)) {
        return Err("it doesn't make the host's rules");
    }
    let mut sounds = laid.sounds;
    sounds.retain(|(_, bytes)| !bytes.is_empty());
    data::share(laid.data, sounds, origin).map_err(|_| "its data won't read")?;
    Ok(())
}

/// Packs and loose files laid over each other, ready to install.
struct Laid {
    data: Data,
    sounds: Files,
    songs: Songs,
    /// Each mod pack laid, with its fingerprint, and every one found, on or off.
    mods: Vec<(String, u64)>,
    packs: Vec<data::FoundPack>,
    /// The mods or loose files may change what a night plays.
    changed: bool,
    problems: Vec<String>,
}

impl Laid {
    fn card_names(&self) -> Vec<String> {
        self.data
            .cards
            .iter()
            .chain(&self.data.players)
            .map(|c| c.name.clone())
            .collect()
    }
}

/// The ids of what `pak`, or the build itself, holds as tables, maps and farms; its cards are named inside them.
fn made_ids(pak: &Pak) -> Vec<(Made, String)> {
    let table = |file: &str| {
        pak.get(file)
            .and_then(|b| std::str::from_utf8(b).ok())
            .or(last_harvest_game::built_in_table(file))
            .map(sections)
            .unwrap_or_default()
    };
    let stems = |dir: &str| {
        pak.names(dir)
            .into_iter()
            .filter_map(|n| Some(n.split_once('.')?.0.to_string()))
    };
    let (powerups, enemies) = (table(pack::POWERUPS), table(pack::ENEMIES));
    powerups
        .into_iter()
        .map(|id| (Made::Powerup, id))
        .chain(enemies.into_iter().map(|id| (Made::Enemy, id)))
        .chain(stems(pack::MAPS).map(|id| (Made::Map, id)))
        .chain(stems(pack::FARMS).map(|id| (Made::Farm, id)))
        .collect()
}

/// The names between brackets that head a table's sections.
fn sections(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix('[')?.split_once(']'))
        .map(|(id, _)| id.to_string())
        .collect()
}

/// Lays `content` over `base`, then the mods and the loose files.
fn lay_out(
    base: Option<Pak>,
    content: Option<Pak>,
    blank_atlas: bool,
    more: Vec<(String, Pak)>,
    off: &[String],
    mut problems: Vec<String>,
) -> Result<Laid, String> {
    let had_base = base.is_some();
    let mut pak = base.unwrap_or_else(Pak::empty);
    drop_refused_tables(&mut pak, &mut problems);
    let forced = std::env::var_os("LAST_HARVEST_SOUNDS").is_some();
    let loose = (forced || !had_base).then(samples::folder).flatten();
    let mut loose = loose.map(|dir| {
        log!("audio: sounds from {}", dir.display());
        samples::read_folder(&dir)
    });
    let mut songs = Songs::default();
    if let Some(files) = loose.as_mut().filter(|_| !forced) {
        songs.take_from_files(files);
    }
    songs.take_from(&mut pak);
    if let Some(mut content) = content {
        songs.take_from(&mut content);
        pak.overlay(content)?;
        if let Some((_, e)) = pak.table_problems().into_iter().next() {
            return Err(e);
        }
    }
    let mut found = read_items(&mut problems);
    let items: Vec<u64> = found.iter().map(|(_, p)| fingerprint(p)).collect();
    // A pack someone also has as an item would lay its `add/` sections twice.
    let mods = read_mods(&mut problems).into_iter();
    found.extend(mods.filter(|(_, p)| items.is_empty() || !items.contains(&fingerprint(p))));
    found.extend(more);
    let (mods, packs) = choose_mods(found, off, &mut problems);
    let named = ["LAST_HARVEST_PAK", "LAST_HARVEST_CONTENT"];
    let mut changed = mods.iter().any(|(_, m)| m.changes_play())
        || [&TRIED, &TRIED_EFFECTS]
            .iter()
            .any(|t| t.lock().is_ok_and(|t| t.is_some()))
        || (cfg!(feature = "store") && named.iter().any(|v| std::env::var_os(v).is_some()));
    let mod_packs: Vec<(String, u64)> = mods
        .iter()
        .map(|(n, p)| (n.clone(), fingerprint(p)))
        .collect();
    let mut built_in_cards = pak.names(pack::ENEMY_CARDS);
    let mut made = made_ids(&pak);
    let own_players = pak.names(pack::PLAYER_CARDS);
    let own_enemies = built_in_cards.clone();
    for (name, mut m) in mods {
        songs.take_from(&mut m);
        let brought = m.names(pack::ENEMY_CARDS);
        built_in_cards.retain(|c| !brought.contains(c));
        if let Err(e) = pak.overlay(m) {
            problems.push(format!("{name}: {e}"));
        }
    }
    let mut text = |file: &str| {
        pak.take(file)
            .map(String::from_utf8)
            .transpose()
            .map_err(|_| format!("{file} is not UTF-8"))
    };
    let (powerups, enemies, props_table, tuning, effects) = (
        text(pack::POWERUPS)?,
        text(pack::ENEMIES)?,
        text(pack::PROPS_TABLE)?,
        text(pack::TUNING)?,
        text(pack::EFFECTS)?,
    );
    let (ground, farm, strings) = (text(pack::GROUND)?, text(pack::FARM)?, text(pack::STRINGS)?);
    let farms = pak
        .farms()
        .into_iter()
        .filter_map(|f| f.map_err(|e| problems.push(e)).ok())
        .collect();
    let powerups = match TRIED.lock().ok().and_then(|t| t.clone()) {
        Some(section) => match last_harvest_game::powerups_with(
            powerups
                .as_deref()
                .or(last_harvest_game::built_in_table("powerups.txt"))
                .unwrap_or_default(),
            &section,
        ) {
            Ok(text) => Some(text),
            Err(e) => {
                problems.push(format!("the weapon tried: {e}"));
                powerups
            }
        },
        None => powerups,
    };
    let effects = match TRIED_EFFECTS.lock().ok().and_then(|t| t.clone()) {
        Some(sections) => match last_harvest_game::effects_with(
            effects
                .as_deref()
                .or(last_harvest_game::built_in_table("effects.txt"))
                .unwrap_or_default(),
            &sections,
        ) {
            Ok(text) => Some(text),
            Err(e) => {
                problems.push(format!("the shot tried: {e}"));
                effects
            }
        },
        None => effects,
    };
    let (enemy, player) = (card::Kind::Enemy, card::Kind::Player);
    let mut own = OwnSounds::new();
    let cards = read_cards(
        enemy,
        pak.take_dir(pack::ENEMY_CARDS),
        &mut problems,
        &mut own,
    );
    let players = read_cards(
        player,
        pak.take_dir(pack::PLAYER_CARDS),
        &mut problems,
        &mut Vec::new(),
    );
    let maps = read_maps(pak.take_dir(pack::MAPS), &mut problems);
    let props = read_props(pak.take_dir(pack::PROPS), &mut problems);
    let sprites = pak
        .sprites()
        .into_iter()
        .filter_map(|s| s.map_err(|e| problems.push(e)).ok())
        .collect();
    let mut data = Data {
        atlas: pak.take(pack::ATLAS).map(Into::into),
        font: pak.take(pack::FONT),
        powerups,
        enemies,
        props_table,
        tuning,
        effects,
        ground,
        farm,
        strings,
        farms,
        cards,
        built_in_cards,
        players,
        props,
        maps,
        sprites,
        made: None,
    };
    if blank_atlas && data.atlas.is_none() {
        data.atlas = Some(vec![0; (art::ATLAS_W * art::ATLAS_H * 4) as usize].into());
    }
    if let Some(dir) = props_folder() {
        let own_props = read_props(
            samples::read_files(&dir, &[pack::prop::EXTENSION]),
            &mut problems,
        );
        changed |= !own_props.is_empty();
        data.props.extend(own_props);
    }
    keep_last_of_each_name(&mut data.props);
    if let Some(dir) = maps_folder() {
        let own_maps = read_maps(
            samples::read_files(&dir, &[last_harvest_game::MAP_EXTENSION]),
            &mut problems,
        );
        changed |= !own_maps.is_empty();
        data.maps.extend(own_maps);
    }
    if let Some(dir) = farms_folder() {
        // A loose farm stands in for a pack's of the same id.
        for f in read_farms(samples::read_files(&dir, &[".txt"]), &mut problems) {
            changed = true;
            data.farms.retain(|p| p.id != f.id);
            data.farms.push(f);
        }
    }
    if let Some(dir) = cards_folder() {
        let added = read_cards(
            enemy,
            samples::read_files(&dir, &[enemy.extension()]),
            &mut problems,
            &mut own,
        );
        changed |= !added.is_empty();
        data.built_in_cards
            .retain(|c| !added.iter().any(|a| a.name == *c));
        data.cards.extend(added);
    }
    if let Some(dir) = players_folder() {
        let own_players = read_cards(
            player,
            samples::read_files(&dir, &[player.extension()]),
            &mut problems,
            &mut Vec::new(),
        );
        changed |= !own_players.is_empty();
        data.players.extend(own_players);
    }
    keep_last_of_each_name(&mut data.cards);
    keep_last_of_each_name(&mut data.players);
    for (kind, names, cards) in [
        (Made::Enemy, &own_enemies, &data.cards),
        (Made::Player, &own_players, &data.players),
    ] {
        let own = cards.iter().filter(|c| names.contains(&c.name));
        made.extend(own.flat_map(|c| sections(&c.text)).map(|id| (kind, id)));
    }
    data.made = Some(made);
    let mut sounds = pak.take_dir(pack::SOUNDS);
    if let Some(mut files) = loose {
        sounds = if forced {
            songs = Songs::default();
            songs.take_from_files(&mut files);
            files
        } else {
            overlay_sounds(files, sounds)
        };
    }
    Ok(Laid {
        data,
        sounds: with_own_sounds(sounds, own),
        songs,
        mods: mod_packs,
        packs,
        changed,
        problems,
    })
}

/// A pack's files by name and bytes, in name order, as one fingerprint.
fn fingerprint(pak: &Pak) -> u64 {
    let mut paths = pak.paths();
    paths.sort_unstable();
    last_harvest_game::replay::fingerprint(
        paths
            .into_iter()
            .flat_map(|p| [p.as_bytes(), pak.get(p).unwrap_or_default()]),
    )
}

/// Which `game_data.pak` to copy into `folder`: the one from this game's release.
fn missing(folder: String) -> String {
    match crate::VERSION {
        v if v.starts_with("dev") => {
            format!("Copy in a game_data.pak built with this game: {folder}")
        }
        v => format!("Copy game_data.pak from release {v} into {folder}"),
    }
}

/// Drops each card that a later one of the same file name replaces, so a loose card stands in for a pack's.
fn keep_last_of_each_name(cards: &mut Vec<Card>) {
    let mut seen = std::collections::HashSet::new();
    cards.reverse();
    cards.retain(|c| seen.insert(c.name.clone()));
    cards.reverse();
}

/// `base` with each of `top`'s files in place of the one of the same name. Music of `top`'s own takes the place of
/// all of `base`'s, whose layers would play a different song over it.
fn overlay_sounds(base: Files, top: Files) -> Files {
    let music = |file: &str| {
        let name = file.strip_suffix(".ogg").unwrap_or(file);
        NIGHT_MUSIC.contains(&name) || name == DAWN_MUSIC
    };
    let own = top.iter().any(|(n, _)| n == "music.ogg");
    let mut out: Files = base
        .into_iter()
        .filter(|(n, _)| !(own && music(n)))
        .filter(|(n, _)| !top.iter().any(|(t, _)| t == n))
        .collect();
    out.extend(top);
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// `sounds` with each card's own death sound, the last read under each card name, where no file has its cue.
fn with_own_sounds(mut sounds: Files, own: OwnSounds) -> Files {
    let last: std::collections::HashMap<String, Option<(String, Vec<u8>)>> =
        own.into_iter().collect();
    let stem = |file: &str| file.rsplit_once('.').map_or(file, |(s, _)| s).to_string();
    for (file, bytes) in last.into_values().flatten() {
        if !sounds.iter().any(|(n, _)| stem(n) == stem(&file)) {
            sounds.push((file, bytes));
        }
    }
    sounds.sort_by(|a, b| a.0.cmp(&b.0));
    sounds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_own_ids_are_told_from_what_is_laid_over_them() {
        let made = made_ids(&Pak::empty());
        let has = |m, id: &str| made.contains(&(m, id.to_string()));
        assert!(has(Made::Powerup, "pistol") && has(Made::Enemy, "skinny"));
        assert!(!has(Made::Powerup, "aunt_ednas_pan"));
        assert_eq!(sections("# [no]\n[a]\nx 1\n  [b] # c\n"), ["a", "b"]);
    }

    #[test]
    fn a_pack_is_keyed_by_its_id_or_its_file_where_ids_clash_or_are_missing() {
        let named = |id: &str| {
            Pak::from_files(vec![(
                pack::MANIFEST.into(),
                pack::mod_manifest(id).into_bytes(),
            )])
        };
        let packs = vec![
            ("a.pak".to_string(), named("my-cards")),
            ("B Side.pak".into(), named("my-cards")),
            ("c.pak".into(), named("Thanksgiving")),
            ("card editor".into(), Pak::empty()),
            ("d.pak".into(), named("dup")),
            ("e.pak".into(), named("dup")),
        ];
        assert_eq!(
            mod_keys(&packs),
            ["a", "b-side", "thanksgiving", "card-editor", "d", "e"]
        );
        assert_eq!(
            mod_keys(&packs[..1]),
            ["a"],
            "an old export keeps its key when another arrives"
        );
    }

    #[test]
    fn an_off_pack_is_listed_but_not_laid_over_and_a_refused_one_is_noted() {
        let named = |id: &str| {
            Pak::from_files(vec![(
                pack::MANIFEST.into(),
                pack::named_mod_manifest(id, &id.to_uppercase()).into_bytes(),
            )])
        };
        let mut bad = named("bad");
        bad.overlay(Pak::from_files(vec![(pack::ATLAS.into(), vec![0; 4])]))
            .unwrap();

        let mut problems = Vec::new();
        let (on, all) = choose_mods(
            vec![
                ("a.pak".into(), named("a")),
                ("b.pak".into(), named("b")),
                ("bad.pak".into(), bad),
            ],
            &["b".into()],
            &mut problems,
        );
        assert_eq!(
            on.iter().map(|(f, _)| f.as_str()).collect::<Vec<_>>(),
            ["a.pak"]
        );
        assert_eq!(
            all.iter()
                .map(|p| (p.key.as_str(), p.name.as_str(), p.on))
                .collect::<Vec<_>>(),
            [("a", "A", true), ("b", "B", false)]
        );
        assert!(
            problems.len() == 1 && problems[0].starts_with("bad.pak: "),
            "{problems:?}"
        );
    }

    #[test]
    fn a_card_that_wont_read_is_noted_and_the_rest_load() {
        let good = card::write("[ghoul]\nname Ghoul", 3, 5, &[0; 3 * 5 * 4]).unwrap();
        let files = vec![
            ("bad.enemy.png".to_string(), b"nope".to_vec()),
            ("ghoul.enemy.png".to_string(), good),
            ("notes.txt".to_string(), vec![]),
        ];
        let mut problems = Vec::new();
        let cards = read_cards(card::Kind::Enemy, files, &mut problems, &mut Vec::new());
        assert_eq!(
            cards.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["ghoul.enemy.png"]
        );
        assert_eq!(problems.len(), 1);
        assert!(problems[0].starts_with("bad.enemy.png: "), "{problems:?}");
    }

    #[test]
    fn a_loose_card_stands_in_for_a_packs_of_the_same_name() {
        let card = |name: &str, text: &str| Card {
            detail: last_harvest_game::detail::Detail::HALF,
            worn: String::new(),
            name: name.into(),
            text: text.into(),
            frame: [1, 1],
            sheet: vec![],
        };
        let mut cards = vec![
            card("ghoul.enemy.png", "pack"),
            card("bat.enemy.png", "pack"),
            card("ghoul.enemy.png", "loose"),
        ];
        keep_last_of_each_name(&mut cards);
        assert_eq!(
            cards
                .iter()
                .map(|c| (c.name.as_str(), c.text.as_str()))
                .collect::<Vec<_>>(),
            [("bat.enemy.png", "pack"), ("ghoul.enemy.png", "loose")]
        );
    }

    #[test]
    fn a_farms_folder_pairs_its_files_and_notes_a_stray() {
        let farm = last_harvest_game::built_in_table("farm.txt")
            .unwrap()
            .as_bytes()
            .to_vec();
        let files = vec![
            (
                "kd.ground.txt".to_string(),
                b"[k]\nname Cane\nart SOIL\ncell field\n".to_vec(),
            ),
            ("kd.txt".to_string(), farm),
            ("Notes.txt".to_string(), vec![]),
        ];
        let mut problems = Vec::new();
        let farms = read_farms(files, &mut problems);
        assert_eq!(
            farms
                .iter()
                .map(|f| (f.id.as_str(), f.farm.is_some(), f.ground.is_some()))
                .collect::<Vec<_>>(),
            [("kd", true, true)]
        );
        assert!(
            problems.len() == 1 && problems[0].starts_with("farms/Notes.txt: "),
            "{problems:?}"
        );
    }

    #[test]
    fn a_cards_own_sound_fills_in_only_where_no_file_has_its_cue() {
        let (ogg, wav) = (b"OggS".to_vec(), b"RIFF\0\0\0\0WAVE".to_vec());
        let sound = |file: &str, b: &[u8]| Some((file.to_string(), b.to_vec()));
        let own = vec![
            ("bat.enemy.png".to_string(), sound("kill-bat.ogg", &ogg)),
            ("ghoul.enemy.png".to_string(), sound("kill-ghoul.wav", &wav)),
            ("old.enemy.png".to_string(), sound("kill-old.ogg", &ogg)),
            ("old.enemy.png".to_string(), None),
        ];
        let files = vec![("kill-ghoul.ogg".to_string(), b"pack".to_vec())];
        let names: Vec<String> = with_own_sounds(files, own)
            .into_iter()
            .map(|(n, _)| n)
            .collect();
        assert_eq!(
            names,
            ["kill-bat.ogg", "kill-ghoul.ogg"],
            "the pack's ghoul wins, and a card replaced by one without a sound brings none"
        );
    }

    #[test]
    fn a_packs_own_music_takes_the_place_of_all_the_games() {
        let files = |names: &[&str]| -> Files {
            let named = names.iter().map(|n| (n.to_string(), Vec::new()));
            named.collect()
        };
        let names = |f: Files| -> Vec<String> { f.into_iter().map(|(n, _)| n).collect() };
        let base = [
            "ambience.ogg",
            "music-dawn.ogg",
            "music-near.ogg",
            "music.ogg",
        ];
        let over = |top: &[&str]| names(overlay_sounds(files(&base), files(top)));
        assert_eq!(over(&["music.ogg"]), ["ambience.ogg", "music.ogg"]);
        assert_eq!(
            over(&["music-dawn.ogg", "music.ogg"]),
            ["ambience.ogg", "music-dawn.ogg", "music.ogg"]
        );
        assert_eq!(over(&["music-dawn.ogg"]), base);
    }

    #[test]
    fn a_mods_sounds_replace_the_folders_by_name() {
        let base = vec![
            ("shot.ogg".to_string(), b"a".to_vec()),
            ("boom.ogg".to_string(), b"b".to_vec()),
        ];
        let top = vec![
            ("shot.ogg".to_string(), b"mod".to_vec()),
            ("kill-ghoul.ogg".to_string(), b"new".to_vec()),
        ];
        let names: Vec<(String, Vec<u8>)> = overlay_sounds(base, top);
        assert_eq!(
            names,
            [
                ("boom.ogg".into(), b"b".to_vec()),
                ("kill-ghoul.ogg".into(), b"new".to_vec()),
                ("shot.ogg".into(), b"mod".to_vec())
            ]
        );
    }

    #[cfg(not(feature = "store"))]
    #[test]
    fn a_release_json_gives_the_packs_sha256_wherever_its_keys_are() {
        let json = r#"{"tag_name":"v1","assets":[{"name":"x.tar.gz","digest":"sha256:aa"},{"uploader":{"name":"me","digest":"sha256:bb"},"digest":"sha256:CC","name":"game_data.pak"}]}"#;
        assert_eq!(pak_digest(json).as_deref(), Some("cc"));
        assert_eq!(
            pak_digest(r#"{"assets":[{"name":"game_data.pak"}]}"#),
            None,
            "no digest, no pack"
        );
    }

    #[cfg(not(feature = "store"))]
    #[test]
    fn fetching_a_release_pack_saves_it_only_when_it_matches_its_sha256_and_opens() {
        use sha2::Digest;
        let dir = std::env::temp_dir().join(format!("lh-fetch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let src = dir.join("releases/v0.1.0");
        let data = dir.join("data");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(dir.join("api/tags")).unwrap();
        let file_url = |p: &str| {
            format!(
                "file:///{}",
                dir.join(p).to_string_lossy().replace('\\', "/")
            )
        };
        let (url, api) = (file_url("releases"), file_url("api"));
        let index = |bytes: &[u8]| {
            let sum: String = sha2::Sha256::digest(bytes)
                .iter()
                .map(|x| format!("{x:02x}"))
                .collect();
            std::fs::write(dir.join("api/tags/v0.1.0"), format!(r#"{{"tag_name":"v0.1.0","assets":[{{"name":"game_data.pak","digest":"sha256:{sum}"}}]}}"#)).unwrap();
        };
        assert!(
            fetch_pack_into(&data, "dev-1234", &url, &api).is_none(),
            "a dev build never fetches a release's pack"
        );
        std::fs::write(src.join("game_data.pak"), b"not a zip").unwrap();
        index(b"not a zip");
        assert!(
            fetch_pack_into(&data, "v0.1.0", &url, &api).is_none(),
            "a bad pack is turned away"
        );
        assert!(!data.join("game_data.pak").exists() && !data.join("game_data.pak.part").exists());
        let mut buf = std::io::Cursor::new(Vec::new());
        pack::write(
            &mut buf,
            &[(pack::MANIFEST.into(), pack::manifest().into_bytes())],
        )
        .unwrap();
        let good = buf.into_inner();
        std::fs::write(src.join("game_data.pak"), &good).unwrap();
        assert!(
            fetch_pack_into(&data, "v0.1.0", &url, &api).is_none(),
            "a pack the release's sha256 doesn't match is turned away"
        );
        assert!(!data.join("game_data.pak").exists() && !data.join("game_data.pak.part").exists());
        index(&good);
        let (_, path) =
            fetch_pack_into(&data, "v0.1.0", &url, &api).expect("a valid pack is saved");
        assert_eq!(path, data.join("game_data.pak"));
        assert!(path.is_file() && !data.join("game_data.pak.part").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
