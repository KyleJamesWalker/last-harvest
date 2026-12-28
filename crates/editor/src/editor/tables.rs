//! The data page: one section of one of the game's data files, such as `tuning.txt`'s [player], a line at a time.
//! Each section lists as its own sprite name, `DATA_TUNING_PLAYER`, under a heading for its file.

use last_harvest_game::GROUND_LINES;
use last_harvest_game::art::Art;
use last_harvest_pack::{ADD, STRINGS};

use crate::table::{self, Table};

use super::tints::{self, Tint};
use super::weapons::{self, Weapon};
use super::*;

const ROW_TOP: f32 = CANVAS.y + 48.0;
/// A line's height, and how much each more its value wraps to adds.
const ROW_H: f32 = 34.0;
const WRAP_H: f32 = 22.0;
/// The height the lines have, and the most one's value wraps to there.
const ROWS_H: f32 = 14.0 * ROW_H;
const WRAP_MOST: usize = 20;
const VALUE_X: f32 = CANVAS.x + 150.0;
const VALUE_SIZE: f32 = 18.0;
/// The size of a line's comment, and how much each more it wraps to adds.
const NOTE_SIZE: f32 = 12.0;
const NOTE_H: f32 = 14.0;
/// Where a line's sprites start, from the page's left edge.
const PICK_X: f32 = 366.0;
/// The sprites to pick from, beside the lines: thumbnails across and rows shown, and where they start.
const PICK_ACROSS: usize = 4;
const PICK_ROWS: usize = 8;
const PICK_TOP: f32 = CANVAS.y + 48.0;
const PICK_CELL: f32 = 57.0;
/// The codes an edge can join that show at once, a switch each.
const CODE_ROWS: usize = 13;
/// Files whose sections are ids a modder can add to, by copying one; a ground file's are one-character codes.
const COPYABLE: [&str; 4] = ["powerups.txt", "enemies.txt", "effects.txt", "ground.txt"];

/// The kind of data file `file` is, a farm's by what it replaces: `farm.txt` or `ground.txt`.
fn kind(file: &str) -> &str {
    last_harvest_game::table_kind(file).unwrap_or(file)
}

/// The sprites to pick from for one of a line's.
pub(super) struct Pick {
    /// The line, by its place in the section, and which of its sprites.
    row: usize,
    slot: usize,
    /// The first row of thumbnails shown.
    first: usize,
    /// Each sprite's name, and whether the game would take it there.
    sprites: Vec<(String, bool)>,
}

/// The other codes a ground's edge can join, beside the lines.
pub(super) struct Codes {
    /// The edge line, by its place in the section.
    row: usize,
    /// The first code shown.
    first: usize,
}

/// An `edge` line's value with `code` joined, or parted if it was.
fn with_code(value: &str, code: u8) -> String {
    let mut words = value.split_whitespace();
    let sprite = words.next().unwrap_or("PATH");
    let mut codes: String = words.collect();
    let code = code as char;
    match codes.contains(code) {
        true => codes.retain(|c| c != code),
        false => codes.push(code),
    }
    format!("{sprite} {codes}").trim_end().to_string()
}

/// The codes an `edge` line's value joins.
fn joined(value: &str) -> Vec<u8> {
    let codes = value.split_whitespace().skip(1);
    codes.flat_map(str::bytes).collect()
}

impl Pick {
    /// Moves the thumbnails `rows` rows on, or back for fewer than none, within what there is.
    fn scroll(&mut self, rows: i32) {
        let last = self
            .sprites
            .len()
            .div_ceil(PICK_ACROSS)
            .saturating_sub(PICK_ROWS);
        self.first = (self.first as i32 + rows).clamp(0, last as i32) as usize;
    }
}

pub(super) struct DataEdit {
    pub file: String,
    pub section: String,
    pub table: Table,
    pub dirty: bool,
    /// The file's text as last loaded or saved.
    saved: String,
    /// The first line shown.
    pub first: usize,
    /// The line whose value is being typed, by its place in the section.
    pub typing: Option<usize>,
    /// The file's text and the section shown, before each change.
    pub undo: Vec<(String, String)>,
    pub redo: Vec<(String, String)>,
    /// For a powerups.txt weapon, what its weapon page shows.
    pub weapon: Option<Weapon>,
    pub pick: Option<Pick>,
    pub codes: Option<Codes>,
    pub tint: Option<Tint>,
}

/// A line as the page shows it.
struct DataRow {
    /// Its place in the section; past the last, a new line being typed.
    at: usize,
    y: f32,
    value: String,
    /// How the value wraps, as `typing::wrap` has it.
    lines: Vec<std::ops::Range<usize>>,
    /// The line's comment, as it wraps.
    notes: Vec<String>,
}

impl DataRow {
    /// Where the comment starts, below the row's top.
    fn note_y(&self) -> f32 {
        ROW_H + self.lines.len().saturating_sub(1) as f32 * WRAP_H - 13.0
    }

    fn h(&self) -> f32 {
        self.note_y() + 13.0 + self.notes.len().saturating_sub(1) as f32 * NOTE_H
    }
}

impl DataEdit {
    pub(super) fn unkept(&mut self) {
        self.saved.clear();
        self.dirty = true;
    }

    pub(super) fn entry(&self, row: usize) -> Option<table::Entry> {
        self.table.entries(&self.section).into_iter().nth(row)
    }

    /// Closes what is open beside the lines.
    fn close_beside(&mut self) {
        (self.pick, self.codes, self.tint) = (None, None, None);
    }

    /// Why the game would refuse the ground code once `f` changes it, in its own words; None for one it refuses
    /// already, and for any other file, which only a save checks.
    fn refusal(
        &self,
        store: &dyn crate::store::Store,
        f: impl FnOnce(&mut Table, &str) -> bool,
    ) -> Option<String> {
        if kind(&self.file) != "ground.txt" {
            return None;
        }
        // One code reads alone, so another's mistake isn't blamed on this change.
        let mut t = Table::new(&self.file, &self.table.section_text(&self.section)?);
        store.check_table(&self.file, &t.text).ok()?;
        f(&mut t, &self.section);
        let e = store.check_table(&self.file, &t.text).err()?;
        let why = e.strip_prefix(&format!("{}:", self.file)).unwrap_or(&e);
        Some(
            why.trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start_matches(':')
                .trim()
                .to_string(),
        )
    }

    /// Makes one change as `change` does, or says why the game would refuse it.
    fn try_change(
        &mut self,
        store: &dyn crate::store::Store,
        f: impl Fn(&mut Table, &str) -> bool,
    ) -> Result<bool, String> {
        match self.refusal(store, &f) {
            Some(why) => Err(why),
            None => Ok(self.change(f)),
        }
    }

    /// Makes one more change to the table within the last step to undo.
    pub(super) fn change_again(&mut self, f: impl FnOnce(&mut Table, &str) -> bool) {
        f(&mut self.table, &self.section);
        self.dirty = self.table.text != self.saved;
    }

    /// Makes one change to the table as a step to undo; true if it changed anything.
    pub(super) fn change(&mut self, f: impl FnOnce(&mut Table, &str) -> bool) -> bool {
        let before = self.table.text.clone();
        if !f(&mut self.table, &self.section) || self.table.text == before {
            return false;
        }
        self.undo.push((before, self.section.clone()));
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = self.table.text != self.saved;
        true
    }
}

/// Whether the page is one of `tuning.txt`'s difficulties.
fn is_difficulty(d: &DataEdit) -> bool {
    d.file == "tuning.txt"
        && d.section != table::TOP
        && !last_harvest_game::tuning::is_base_section(&d.section)
}

/// Whether a line is a shot style's color, which steps through the palette.
fn is_color(d: &DataEdit, key: &str) -> bool {
    d.file == "effects.txt" && key == "color"
}

/// The words a line's value steps through, for a line that is one of a few: a powerup's `zone`, the condition
/// its `unlock` starts with, the player card whose own it is, how a zombie goes down, or a farm's sky.
fn choices(d: &DataEdit, key: &str, players: &[String], skies: &[String]) -> Option<Vec<String>> {
    let words = |w: &[&str]| Some(w.iter().map(|w| w.to_string()).collect());
    match (d.file.as_str(), key) {
        ("powerups.txt", "zone") if d.section != table::TOP => {
            words(&last_harvest_game::powerup_zones())
        }
        ("powerups.txt", "unlock") if d.section != table::TOP => {
            words(&last_harvest_game::unlock_conditions())
        }
        ("powerups.txt", "player") if d.section != table::TOP && !players.is_empty() => {
            Some(players.to_vec())
        }
        ("effects.txt", _) if d.section == "deaths" => {
            words(&last_harvest_game::Death::ALL.map(last_harvest_game::Death::name))
        }
        (file, "sky") if d.section == "farm" && kind(file) == "farm.txt" => Some(skies.to_vec()),
        ("tuning.txt", "kit") if is_difficulty(d) => words(&["easy", "normal", "hard"]),
        (file, _) if kind(file) == "ground.txt" => GROUND_LINES
            .iter()
            .find(|l| l.key == key && !l.choices.is_empty())
            .and_then(|l| words(l.choices)),
        _ => None,
    }
}

/// `value` with its first word stepped `by` through `words`. An unlock keeps its number, `start` takes none, and a
/// condition that had none takes 1.
fn step_choice(key: &str, value: &str, words: &[String], by: i32) -> String {
    let mut parts = value.split_whitespace();
    let first = match (key, parts.next().unwrap_or("")) {
        ("zone", "map") => "far",
        (_, first) => first,
    };
    let rest: Vec<&str> = parts.collect();
    let next = match words.iter().position(|w| *w == first) {
        Some(at) => words[(at as i32 + by).rem_euclid(words.len() as i32) as usize].as_str(),
        None => words[0].as_str(),
    };
    match key {
        "unlock" if next == "start" => next.to_string(),
        "unlock" if rest.is_empty() => format!("{next} 1"),
        "unlock" => format!("{next} {}", rest.join(" ")),
        _ => next.to_string(),
    }
}

/// Whether a name in the list is a sprite that can be drawn in the game: the catalog's, or a player's prop.
fn is_paintable(name: &str) -> bool {
    ![
        sprite::DATA_PREFIX,
        sprite::MAP_PREFIX,
        sprite::CARD_PREFIX,
        sprite::PLAYER_CARD_PREFIX,
        sprite::SOUND_PREFIX,
        sprite::TAKE_PREFIX,
        sprite::RECORDER,
    ]
    .iter()
    .any(|p| name.starts_with(p))
}

/// Whether a line names one of a shot style's sprites, which step through the sprites.
fn is_sprite(d: &DataEdit, key: &str) -> bool {
    d.file == "effects.txt" && last_harvest_game::SHOT_SPRITES.contains(&key)
}

/// How many sprites, at the front of its value, a line has to pick.
pub(super) fn sprites_in(file: &str, key: &str) -> usize {
    match (kind(file), key) {
        ("ground.txt", _) => GROUND_LINES
            .iter()
            .find(|l| l.key == key)
            .map_or(0, |l| l.sprites),
        ("powerups.txt", "icon") | ("effects.txt", "art") => 1,
        _ => 0,
    }
}

/// `value` with its `slot`th word made `name`, short values filled out with it.
fn with_word(value: &str, slot: usize, name: &str) -> String {
    let mut words: Vec<&str> = value.split_whitespace().collect();
    words.resize(words.len().max(slot + 1), name);
    words[slot] = name;
    words.join(" ")
}

/// A sprite's first frame: the game's, or a player's prop's as packed for the previews.
fn picture(name: &str) -> Option<Art> {
    if name.starts_with(last_harvest_game::PROP_PREFIX) {
        let props = last_harvest_game::named_props();
        return props
            .iter()
            .find(|p| p.name == name)?
            .frames
            .first()
            .copied();
    }
    let (_, frames) = last_harvest_game::art::ALL
        .iter()
        .find(|(n, _)| *n == name)?;
    frames.first().copied()
}

/// The ground lines the open code hasn't, when the page is one.
fn offers(d: &DataEdit) -> Vec<&'static last_harvest_game::GroundLine> {
    if kind(&d.file) != "ground.txt" || d.section == table::TOP {
        return Vec::new();
    }
    let have = d.table.entries(&d.section);
    GROUND_LINES
        .iter()
        .filter(|l| !have.iter().any(|e| e.key == l.key))
        .collect()
}

/// The list name for a section of a data file: `DATA_POWERUPS_PISTOL`, or `DATA_POWERUPS` for the lines before
/// its first heading.
pub(super) fn data_name(file: &str, section: &str) -> String {
    let stem: String = file
        .trim_end_matches(".txt")
        .chars()
        .map(|c| {
            if c == '/' || c == '.' {
                '_'
            } else {
                c.to_ascii_uppercase()
            }
        })
        .collect();
    // A ground code, `.` or `g`, is spelled as its hex: names are capitals, and `g` and `G` are two codes.
    let hex = |c: char| format!("_{:02X}", c as u32);
    let section: String = if kind(file) == "ground.txt" {
        section.chars().map(hex).collect()
    } else {
        section
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c.to_ascii_uppercase().to_string()
                } else {
                    hex(c)
                }
            })
            .collect()
    };
    if section.is_empty() {
        format!("{}{stem}", sprite::DATA_PREFIX)
    } else {
        format!("{}{stem}_{section}", sprite::DATA_PREFIX)
    }
}

impl Editor {
    /// The data files kept here: the game's, then each farm's, its rules before its ground.
    pub(super) fn table_files(&self) -> Vec<String> {
        let farms = self.store.farm_ids().into_iter().flat_map(|id| {
            [
                last_harvest_game::farm_file(&id, false),
                last_harvest_game::farm_file(&id, true),
            ]
        });
        last_harvest_game::TABLES
            .into_iter()
            .map(str::to_string)
            .chain(farms)
            .collect()
    }

    /// Every data file's sections, as names for the list, marked as saved where the file differs from the game's own.
    pub(super) fn data_names(&self) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        let mut grounds = self.ground_names.borrow_mut();
        grounds.clear();
        for file in self.table_files() {
            let file = file.as_str();
            let Some(text) = self.store.read_table(file) else {
                continue;
            };
            let changed = last_harvest_game::built_in_table(file) != Some(text.as_str());
            let table = Table::new(file, &text);
            let sections = table.sections();
            if kind(file) == "ground.txt" {
                for code in sections.iter().filter(|s| !s.is_empty()) {
                    let lines = table.entries(code);
                    if let Some(name) = lines.into_iter().find(|e| e.key == "name") {
                        grounds.insert(data_name(file, code), name.value);
                    }
                }
            }
            // A heading folds only a run of names, so the difficulties go after tuning.txt's base sections.
            let (base, difficulties): (Vec<&String>, Vec<&String>) =
                sections.iter().partition(|s| {
                    file != "tuning.txt"
                        || s.is_empty()
                        || last_harvest_game::tuning::is_base_section(s)
                });
            out.extend(
                base.into_iter()
                    .chain(difficulties)
                    .map(|s| (data_name(file, s), changed)),
            );
        }
        out
    }

    /// The data page section that says how a sprite plays: its props.txt section, else the first effects.txt
    /// section that plays it, else the ground.txt code whose crop it is part of.
    pub(super) fn data_link_for(&self, sprite: &str) -> Option<String> {
        let props = self
            .store
            .read_table("props.txt")
            .map(|t| Table::new("props.txt", &t));
        if props.is_some_and(|p| p.sections().iter().any(|s| s == sprite)) {
            return Some(data_name("props.txt", sprite));
        }
        let effects = self
            .store
            .read_table("effects.txt")
            .map(|t| Table::new("effects.txt", &t));
        let plays = |t: &Table, s: &String| {
            t.entries(s)
                .iter()
                .any(|e| e.key == "art" && e.value == sprite)
        };
        let effect = effects.and_then(|t| {
            t.sections()
                .iter()
                .find(|s| plays(&t, s))
                .map(|s| data_name("effects.txt", s))
        });
        effect.or_else(|| {
            self.store
                .read_table("ground.txt")
                .and_then(|t| super::Crop::find(&t, sprite))
                .map(|c| data_name("ground.txt", &c.code))
        })
    }

    /// A data file the mod changes, as kept here.
    pub fn changed_table(&self, file: &str) -> Option<String> {
        let text = self.store.read_table(file)?;
        (last_harvest_game::built_in_table(file) != Some(text.as_str())).then_some(text)
    }

    /// What to keep of a pack's own `parts` for `file`, with the sections added to it here before; None once only the
    /// whole file says it all.
    fn part(&self, file: &str, parts: &[(String, String)]) -> Option<String> {
        let (_, new) = parts.iter().find(|(f, _)| f == file)?;
        if file == STRINGS {
            return Some(new.clone());
        }
        let before = match self.changed_table(file) {
            Some(whole) => table::added(file, &self.store.pack_part(file)?, &whole)?,
            None => String::new(),
        };
        Some(table::join_added(file, &before, new))
    }

    /// A data file the mod changes, by its path in a pack: only the sections it adds or the lines it changes, where the
    /// game takes those.
    pub(super) fn table_to_pack(&self, file: &str) -> Option<(String, Vec<u8>)> {
        let whole = self.changed_table(file)?;
        let part = self.store.pack_part(file);
        if file == STRINGS {
            let as_it_came = part.filter(|p| last_harvest_game::same_strings(p, &whole));
            let text = last_harvest_game::changed_strings(&as_it_came.unwrap_or(whole));
            return Some((file.to_string(), text.into_bytes()));
        }
        Some(match part.and_then(|p| table::added(file, &p, &whole)) {
            Some(sections) => (format!("{ADD}{file}"), sections.into_bytes()),
            None => (file.to_string(), whole.into_bytes()),
        })
    }

    /// Takes in a pack's data files, by their paths in it, and hands the game the ground and farms they set.
    pub(super) fn import_tables(
        &mut self,
        files: Files,
        parts: &[(String, String)],
        took: &mut Took,
    ) {
        let mut texts = Vec::new();
        for (file, bytes) in files {
            match String::from_utf8(bytes) {
                Ok(text) => texts.push((file, text)),
                Err(_) => took.left(&file, "not text"),
            }
        }
        let had: Vec<bool> = texts
            .iter()
            .map(|(f, _)| {
                let joins = f != STRINGS && parts.iter().any(|(p, _)| p == f);
                self.changed_table(f).is_some() && !joins
            })
            .collect();
        let parts: Vec<Option<String>> = texts.iter().map(|(f, _)| self.part(f, parts)).collect();
        for ((((file, _), had), part), went) in texts
            .iter()
            .zip(had)
            .zip(parts)
            .zip(self.store.save_tables(&texts))
        {
            match went.and_then(|()| self.store.keep_pack_part(file, part.as_deref())) {
                Ok(()) => {
                    took.one(["data file", "data files"], file.clone());
                    if had {
                        took.replaced.push(file.clone());
                    }
                }
                Err(e) => took.left(file, &e),
            }
        }
        if texts.iter().any(|(f, _)| f == "ground.txt") {
            self.install_ground(true);
        }
        self.install_farm(texts.iter().any(|(f, _)| f == "farm.txt"));
    }

    /// Hands the game the store's `ground.txt` for maps to paint and lay, where it isn't the game's own, or always
    /// with `saved`, just after it is saved.
    pub(super) fn install_ground(&mut self, saved: bool) {
        let Some(text) = self.store.read_table("ground.txt") else {
            return;
        };
        let more = self.store.store_table("ground.txt");
        if !saved
            && more.is_none()
            && last_harvest_game::built_in_table("ground.txt") == Some(text.as_str())
        {
            return;
        }
        let all = format!("{text}\n{}", more.unwrap_or_default());
        if let Err(e) = last_harvest_game::set_map_ground(&all) {
            self.say(format!("ground.txt: {e}"));
        }
    }

    /// Opens a data file's section from the store; true if `name` is one.
    pub(super) fn open_table(&mut self, name: &str) -> bool {
        if !name.starts_with(sprite::DATA_PREFIX) {
            return false;
        }
        for file in self.table_files() {
            let file = file.as_str();
            let Some(text) = self.store.read_table(file) else {
                continue;
            };
            let t = Table::new(file, &text);
            if let Some(section) = t
                .sections()
                .into_iter()
                .find(|s| data_name(file, s) == name)
            {
                (self.map, self.data_link) = (None, None);
                self.leave_sound();
                let weapon = weapons::is_weapon(&t, &section).then(Weapon::new);
                self.data = Some(DataEdit {
                    file: file.to_string(),
                    section,
                    table: t,
                    dirty: false,
                    saved: text,
                    first: 0,
                    typing: None,
                    undo: Vec::new(),
                    redo: Vec::new(),
                    weapon,
                    pick: None,
                    codes: None,
                    tint: None,
                });
                self.refresh_weapon();
                self.sprite = Sprite {
                    detail: Detail::PLAIN,
                    alpha: Vec::new(),
                    style: Default::default(),
                    worn: Vec::new(),
                    name: name.into(),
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
                };
                (
                    self.frame,
                    self.view,
                    self.stats,
                    self.selection,
                    self.naming,
                ) = (0, None, false, None, None);
                self.undo.clear();
                self.redo.clear();
                (self.dirty, self.stand_touched, self.changed) = (false, false, true);
                return true;
            }
        }
        false
    }

    /// Whether the page's section can be copied to a new id.
    pub(super) fn copyable(d: &DataEdit) -> bool {
        (COPYABLE.contains(&kind(&d.file)) && ![table::TOP, "deaths"].contains(&&*d.section))
            || is_difficulty(d)
    }

    /// Hands the game the store's `farm.txt` for Randomize to lay out, where it isn't the game's own, or always
    /// with `saved`, just after it is saved; then the map page's farm again, over it.
    pub(super) fn install_farm(&mut self, saved: bool) {
        self.read_farm(saved);
        self.use_map_farm();
    }

    fn read_farm(&mut self, saved: bool) {
        if let Some(text) = self.store.read_table("farm.txt")
            && (saved || last_harvest_game::built_in_table("farm.txt") != Some(text.as_str()))
            && let Err(e) = last_harvest_game::set_farm(&text)
        {
            self.say(format!("farm.txt: {e}"));
        }
    }

    /// Has the game read the store's ground and farm again, now other props are set.
    pub(super) fn install_land(&mut self) {
        let changed = self.land.texts != self.laid.texts;
        self.install_ground(changed);
        self.read_farm(changed);
        self.read_map_farm();
        let sizes = |l: &maps::Land| l.frames.iter().map(|f| (f.w, f.h)).collect::<Vec<_>>();
        self.land_changed |=
            changed || self.land.props != self.laid.props || sizes(&self.land) != sizes(&self.laid);
        self.laid = self.land.clone();
    }

    /// Whether the previews' farm needs laying again since last asked, as the props it stands on are gone.
    pub fn take_land_change(&mut self) -> bool {
        std::mem::take(&mut self.land_changed)
    }

    /// Makes the farm `id` from the open farm rules, as written, and opens it.
    pub(super) fn new_farm(&mut self, id: &str) {
        let Some(d) = &self.data else { return };
        if !last_harvest_game::valid_farm_id(id) {
            return self.say(format!(
                "A farm's id is 1 to {} lowercase letters, digits and _",
                last_harvest_game::FARM_ID_MAX
            ));
        }
        let file = last_harvest_game::farm_file(id, false);
        if self.store.read_table(&file).is_some() {
            return self.say(format!("There's a farm {id} already"));
        }
        let (text, section) = (d.table.text.clone(), d.section.clone());
        if let Err(e) = self.store.save_table(&file, &text) {
            return self.say(format!("Not made: {e}"));
        }
        self.ask = None;
        self.names = self.all_names();
        self.open_table(&data_name(&file, &section));
        self.say(format!(
            "Made {file}: a player card plays on it once its Stats page picks it"
        ));
    }

    /// Puts the open ground kind into the farm `id`'s ground, in place of its own of the same code, and saves it.
    pub(super) fn ground_to_farm(&mut self, id: &str) {
        let Some(d) = &self.data else { return };
        if !last_harvest_game::valid_farm_id(id) {
            return self.say(format!(
                "A farm's id is 1 to {} lowercase letters, digits and _",
                last_harvest_game::FARM_ID_MAX
            ));
        }
        let file = last_harvest_game::farm_file(id, true);
        if file == d.file {
            return self.say("That's this farm's own ground");
        }
        let mut to = Table::new(&file, &self.store.read_table(&file).unwrap_or_default());
        let section = d.section.clone();
        let text = |t: &Table| Some(t.section_text(&section)?.trim_end().to_string());
        let own = text(&to);
        if own.is_some() && own != text(&d.table) && self.farm_replace.as_deref() != Some(id) {
            self.farm_replace = Some(id.to_string());
            return self.say(format!(
                "The farm {id} has its own [{section}]: press Enter again to replace it"
            ));
        }
        to.put_section(&d.table, &section);
        if let Err(e) = self.store.save_table(&file, &to.text) {
            return self.say(format!("Not saved: {e}"));
        }
        self.ask = None;
        self.names = self.all_names();
        self.say(format!(
            "[{section}] is in {file}: the farm {id} paints it in place of the game's"
        ));
    }

    /// Removes the open farm file on a second press within a few seconds, and leaves nothing open.
    pub(super) fn delete_farm_file(&mut self) {
        let Some(d) = &self.data else { return };
        let file = d.file.clone();
        if last_harvest_game::farm_of_file(&file).is_none() {
            return self.say("Only a farm's own files can be deleted");
        }
        if self.delete_armed <= 0.0 {
            self.delete_armed = DELETE_CONFIRM;
            return self.say(format!("Press Delete again to remove {file} for good"));
        }
        self.delete_armed = 0.0;
        if let Err(e) = self.store.delete_table(&file) {
            return self.say(format!("Couldn't delete {file}: {e}"));
        }
        self.data = None;
        self.sprite.name.clear();
        self.dirty = false;
        self.names = self.all_names();
        self.changed = true;
        self.use_map_farm();
        self.say(format!("Deleted {file}"));
    }

    /// Adds a copy of the open section under `[id]` as one step to undo, and shows it.
    pub(super) fn copy_section(&mut self, id: &str) {
        let Some(d) = &mut self.data else { return };
        let ground = kind(&d.file) == "ground.txt";
        let why = if id.is_empty() {
            Some("Name the copy first".to_string())
        } else if ground
            && !(id.len() == 1
                && id
                    .bytes()
                    .all(|b| b.is_ascii_graphic() && b != b'#' && b != b'[' && b != b']'))
        {
            Some("A ground's code is one character, such as k".to_string())
        } else if !ground
            && !id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            Some("An id uses lowercase letters, digits and _".to_string())
        } else if d.table.sections().iter().any(|s| s == id) {
            Some(format!("{} already has [{id}]", d.file))
        } else {
            None
        };
        if let Some(why) = why {
            return self.say(why);
        }
        self.ask = None;
        // Lines that default to the id keep the original's value.
        let mut keep = Vec::new();
        if d.file == "powerups.txt" {
            let has = |k: &str| d.table.entries(&d.section).iter().any(|e| e.key == k);
            if !has("icon") {
                keep.push(("icon", format!("ICON_{}", d.section.to_ascii_uppercase())));
            }
            if d.weapon.is_some() && !has("does") {
                keep.push(("does", d.section.clone()));
            }
        }
        let named = |t: &mut Table| {
            while let Some(at) = t
                .entries(id)
                .iter()
                .position(|e| e.key.starts_with("name."))
            {
                if !t.remove(id, at) {
                    return false;
                }
            }
            match t.entries(id).iter().position(|e| e.key == "name") {
                Some(at) => t.set(id, at, id),
                None => t.add(id, "name", id),
            }
        };
        let difficulty = is_difficulty(d);
        if d.change(|t, s| {
            t.copy(s, id) && keep.iter().all(|(k, v)| t.add(id, k, v)) && (!difficulty || named(t))
        }) {
            d.section = id.to_string();
            let file = d.file.clone();
            self.show_section();
            self.say(format!("[{id}] is new: Save writes it to {file}"));
        }
    }

    /// Shows the data page's section after it changes: its name, and its weapon page if it's a weapon.
    fn show_section(&mut self) {
        let Some(d) = &mut self.data else { return };
        let name = data_name(&d.file, &d.section);
        if self.sprite.name == name {
            return;
        }
        (d.first, d.typing) = (0, None);
        d.close_beside();
        d.weapon = weapons::is_weapon(&d.table, &d.section).then(Weapon::new);
        self.sprite.name = name;
        self.naming = None;
        self.changed = true;
        self.refresh_weapon();
    }

    pub(super) fn data_buttons(
        &self,
        d: &DataEdit,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        for (i, (a, l)) in [(Action::Revert, "Revert"), (Action::Save, "Save")]
            .into_iter()
            .enumerate()
        {
            push(
                716.0 + i as f32 * 102.0,
                8.0,
                94.0,
                34.0,
                a,
                l,
                a == Action::Save && d.dirty,
            );
        }
        let new_x = if d.weapon.is_some() || last_harvest_game::farm_of_file(&d.file).is_some() {
            308.0
        } else if kind(&d.file) == "farm.txt"
            || (kind(&d.file) == "ground.txt" && d.section != table::TOP)
        {
            410.0
        } else if Self::copyable(d) {
            512.0
        } else {
            614.0
        };
        push(new_x, 8.0, 94.0, 34.0, Action::Ask(Ask::New), "New", false);
        if Self::copyable(d) {
            push(
                if d.weapon.is_some() { 410.0 } else { 614.0 },
                8.0,
                94.0,
                34.0,
                Action::Ask(Ask::Copy),
                "Copy",
                false,
            );
        }
        match kind(&d.file) {
            "farm.txt" => push(
                512.0,
                8.0,
                94.0,
                34.0,
                Action::Ask(Ask::Farm),
                "New farm",
                false,
            ),
            "ground.txt" if d.section != table::TOP => push(
                512.0,
                8.0,
                94.0,
                34.0,
                Action::Ask(Ask::FarmGround),
                "To farm",
                false,
            ),
            _ => {}
        }
        if last_harvest_game::farm_of_file(&d.file).is_some() {
            push(
                410.0,
                8.0,
                94.0,
                34.0,
                Action::Delete,
                "Delete",
                self.delete_armed > 0.0,
            );
        }
        if let Some(w) = &d.weapon {
            push(512.0, 8.0, 94.0, 34.0, Action::WeaponTry, "Try it", false);
            push(
                614.0,
                8.0,
                94.0,
                34.0,
                Action::WeaponLines,
                if w.lines { "Weapon" } else { "Lines" },
                false,
            );
            if !w.lines {
                return self.weapon_buttons(d, w, push);
            }
        }
        let entries = d.table.entries(&d.section);
        let (players, skies) = (self.player_ids(), self.sky_names());
        for (row, y) in self.data_rows(d).into_iter().map(|r| (r.at, r.y)) {
            let Some(e) = entries.get(row) else { continue };
            if is_sprite(d, &e.key) {
                push(
                    CANVAS.x + 318.0,
                    y,
                    62.0,
                    30.0,
                    Action::DataPaint(row),
                    "Paint",
                    false,
                );
                push(
                    CANVAS.x + 384.0,
                    y,
                    40.0,
                    30.0,
                    Action::DataSprite(row, -1),
                    "<",
                    false,
                );
                push(
                    CANVAS.x + 428.0,
                    y,
                    40.0,
                    30.0,
                    Action::DataSprite(row, 1),
                    ">",
                    false,
                );
            } else if is_color(d, &e.key) || choices(d, &e.key, &players, &skies).is_some() {
                let step = if is_color(d, &e.key) {
                    Action::DataColor
                } else {
                    Action::DataChoice
                };
                push(CANVAS.x + 384.0, y, 40.0, 30.0, step(row, -1), "<", false);
                push(CANVAS.x + 428.0, y, 40.0, 30.0, step(row, 1), ">", false);
            } else if tints::tint(d, &e.key).is_some() {
                push(
                    CANVAS.x + PICK_X,
                    y,
                    102.0,
                    30.0,
                    Action::DataTint(row),
                    "Color",
                    d.tint.as_ref().is_some_and(|t| t.row == row),
                );
            } else if sprites_in(&d.file, &e.key) > 0 {
                let n = sprites_in(&d.file, &e.key);
                let codes = e.key == "edge";
                if codes {
                    push(
                        CANVAS.x + PICK_X + 34.0,
                        y,
                        68.0,
                        30.0,
                        Action::DataCodes(row),
                        "Codes",
                        d.codes.as_ref().is_some_and(|c| c.row == row),
                    );
                }
                let whole = n == 1 && !codes;
                for slot in 0..n {
                    push(
                        CANVAS.x + PICK_X + slot as f32 * 34.0,
                        y,
                        if whole { 102.0 } else { 30.0 },
                        30.0,
                        Action::DataPick(row, slot),
                        if n == 1 {
                            "Pick"
                        } else {
                            ["Top", "Middle", "Bottom"][slot]
                        },
                        d.pick
                            .as_ref()
                            .is_some_and(|p| (p.row, p.slot) == (row, slot)),
                    );
                }
            } else if table::step(&e.value, 1, false).is_some() {
                push(
                    CANVAS.x + 384.0,
                    y,
                    40.0,
                    30.0,
                    Action::DataStep(row, -1),
                    "-",
                    false,
                );
                push(
                    CANVAS.x + 428.0,
                    y,
                    40.0,
                    30.0,
                    Action::DataStep(row, 1),
                    "+",
                    false,
                );
            }
            push(
                CANVAS.x + 472.0,
                y,
                50.0,
                30.0,
                Action::DataEdit(row),
                "Edit",
                self.naming.is_some() && d.typing == Some(row),
            );
            push(
                CANVAS.x + 526.0,
                y,
                30.0,
                30.0,
                Action::DataRemove(row),
                "x",
                false,
            );
        }
        let bottom = CANVAS.y + CANVAS.h - 40.0;
        push(
            CANVAS.x,
            bottom,
            120.0,
            34.0,
            Action::DataAdd,
            "Add line",
            self.naming.as_ref().is_some_and(|(l, _)| *l == Line::Added),
        );
        self.beside_buttons(d, push);
        if self.first_that_fits(d, entries.len()) > 0 {
            push(
                CANVAS.x + 440.0,
                bottom,
                56.0,
                34.0,
                Action::DataPage(-1),
                "Up",
                false,
            );
            push(
                CANVAS.x + 500.0,
                bottom,
                56.0,
                34.0,
                Action::DataPage(1),
                "Down",
                false,
            );
        }
    }

    /// Where a line's buttons start, from the page's left edge, which is where its value's room ends.
    fn buttons_x(d: &DataEdit, e: &table::Entry, chosen: impl Fn(&str) -> bool) -> f32 {
        if is_sprite(d, &e.key) {
            318.0
        } else if is_color(d, &e.key) || chosen(&e.key) {
            384.0
        } else if tints::tint(d, &e.key).is_some() || sprites_in(&d.file, &e.key) > 0 {
            PICK_X
        } else if table::step(&e.value, 1, false).is_some() {
            384.0
        } else {
            472.0
        }
    }

    /// Every line of the section as the page would show it, all from its top, with the one being typed as typed.
    fn wrapped(&self, d: &DataEdit) -> Vec<DataRow> {
        let (players, skies) = (self.player_ids(), self.sky_names());
        let chosen = |key: &str| choices(d, key, &players, &skies).is_some();
        let row = |at: usize, value: String, comment: &str, end: f32| {
            let room = CANVAS.x + end - 8.0 - VALUE_X;
            let mut lines = typing::wrap(&value, room, VALUE_SIZE);
            lines.truncate(WRAP_MOST);
            let notes = typing::wrap(comment, room, NOTE_SIZE);
            let notes = notes.iter().map(|l| typing::part(comment, l));
            DataRow {
                at,
                y: ROW_TOP,
                notes: notes.filter(|n| !n.is_empty()).collect(),
                value,
                lines,
            }
        };
        let entries = d.table.entries(&d.section);
        let typed = |want: Line| {
            let naming = self.naming.as_ref().filter(|(l, _)| *l == want);
            naming.map(|(_, t)| t.clone())
        };
        let mut rows: Vec<DataRow> = Vec::new();
        for (at, e) in entries.iter().enumerate() {
            let value = typed(Line::Value).filter(|_| d.typing == Some(at));
            let value = value.unwrap_or_else(|| e.value.clone());
            rows.push(row(at, value, &e.comment, Self::buttons_x(d, e, chosen)));
        }
        rows.extend(typed(Line::Added).map(|t| row(entries.len(), t, "", CANVAS.w)));
        rows
    }

    /// The first line that shows with every one from it up to the `end`th on the page.
    fn first_that_fits(&self, d: &DataEdit, end: usize) -> usize {
        Self::fits_before(&self.wrapped(d), end)
    }

    fn fits_before(rows: &[DataRow], end: usize) -> usize {
        let end = end.min(rows.len());
        let (mut first, mut room) = (end, ROWS_H);
        while first > 0 {
            room -= rows[first - 1].h();
            if room < 0.0 && first < end {
                break;
            }
            first -= 1;
        }
        first
    }

    /// The lines on show, from the page's first, or a later one where the one being typed would run off the foot.
    fn data_rows(&self, d: &DataEdit) -> Vec<DataRow> {
        let mut rows = self.wrapped(d);
        let typed = match self.naming {
            Some((Line::Value, _)) => d.typing,
            Some((Line::Added, _)) => rows.len().checked_sub(1),
            _ => None,
        };
        let first = typed.map_or(0, |at| Self::fits_before(&rows, at + 1));
        rows.drain(..first.max(d.first).min(rows.len()));
        let mut y = ROW_TOP;
        for r in &mut rows {
            r.y = y;
            y += r.h();
        }
        rows.retain(|r| r.y == ROW_TOP || r.y + r.h() <= ROW_TOP + ROWS_H);
        rows
    }

    /// Scrolls the lines so the last shows.
    fn show_last_row(&mut self) {
        let Some(d) = &self.data else { return };
        let first = self.first_that_fits(d, usize::MAX);
        if let Some(d) = &mut self.data {
            d.first = d.first.max(first);
        }
    }

    /// Scrolls the lines back where fewer are left than fill the page.
    fn keep_page_full(&mut self) {
        let Some(d) = &self.data else { return };
        let first = self.first_that_fits(d, usize::MAX);
        if let Some(d) = &mut self.data {
            d.first = d.first.min(first);
        }
    }

    fn turn_page(&mut self, on: bool) {
        let Some(d) = &self.data else { return };
        let first = if on {
            self.data_rows(d).last().map_or(0, |r| r.at + 1)
        } else {
            self.first_that_fits(d, d.first)
        };
        if let Some(d) = &mut self.data {
            d.first = first;
        }
        self.keep_page_full();
    }

    /// The line being typed, if it is on show.
    fn typed_row(&self) -> Option<DataRow> {
        let d = self.data.as_ref()?;
        if d.weapon.as_ref().is_some_and(|w| !w.lines) {
            return None;
        }
        let at = match self.naming.as_ref()?.0 {
            Line::Value => d.typing?,
            Line::Added => d.table.entries(&d.section).len(),
            _ => return None,
        };
        self.data_rows(d).into_iter().find(|r| r.at == at)
    }

    /// Puts the cursor where `p` is in the line being typed; false when it is off it.
    pub(super) fn click_typed(&mut self, p: [f32; 2]) -> bool {
        let Some(r) = self.typed_row() else {
            return false;
        };
        let (x, y) = (p[0] - VALUE_X, p[1] - r.y);
        if x < -8.0 || p[0] >= CANVAS.x + CANVAS.w || !(0.0..r.h()).contains(&y) {
            return false;
        }
        let line = ((y / WRAP_H) as usize).min(r.lines.len() - 1);
        self.cursor = typing::nearest(&r.value, &r.lines, line, x, VALUE_SIZE);
        true
    }

    /// Moves the cursor a line up or down in a value that wraps, or to its start or end past the first or last.
    pub(super) fn cursor_line(&mut self, by: i32) {
        let (Some(r), Some(at)) = (self.typed_row(), self.cursor()) else {
            return;
        };
        let (line, x) = typing::place(&r.value, &r.lines, at, VALUE_SIZE);
        self.cursor = match line.checked_add_signed(by as isize) {
            None => 0,
            Some(to) if to >= r.lines.len() => CURSOR_END,
            Some(to) => typing::nearest(&r.value, &r.lines, to, x, VALUE_SIZE),
        };
    }

    /// Every code but the open one an edge on the page can join, each with its name: the page's own ground, then the
    /// game's under a farm's, then any the line joins that neither has.
    fn other_codes(&self, d: &DataEdit, joined: &[u8]) -> Vec<(u8, String)> {
        let mut out: Vec<(u8, String)> = Vec::new();
        let mut take = |t: &Table| {
            for s in t.sections() {
                let &[code] = s.as_bytes() else { continue };
                if s != d.section && !out.iter().any(|(c, _)| *c == code) {
                    let lines = t.entries(&s);
                    let name = lines.into_iter().find(|e| e.key == "name");
                    out.push((code, name.map_or(s, |e| e.value)));
                }
            }
        };
        take(&d.table);
        let games = [
            self.store.read_table("ground.txt"),
            self.store.store_table("ground.txt"),
        ];
        for text in games.iter().flatten() {
            take(&Table::new("ground.txt", text));
        }
        for &c in joined {
            if d.section.as_bytes() != [c] && !out.iter().any(|(o, _)| *o == c) {
                out.push((c, "no such code".into()));
            }
        }
        out
    }

    /// A switch for each code the edge can join, a page of them at a time.
    fn code_buttons(
        &self,
        d: &DataEdit,
        c: &Codes,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        let on = d.entry(c.row).map_or(Vec::new(), |e| joined(&e.value));
        let all = self.other_codes(d, &on);
        for (k, (code, name)) in all.iter().skip(c.first).take(CODE_ROWS).enumerate() {
            let label = format!("{}  {name}", *code as char);
            push(
                SIDE_X,
                PICK_TOP + k as f32 * ROW_H,
                SIDE_W,
                30.0,
                Action::DataCode(*code),
                &cut(&label, SIDE_W - 12.0, 18.0),
                on.contains(code),
            );
        }
        let y = PICK_TOP + PICK_ROWS as f32 * PICK_CELL + 2.0;
        if all.len() > CODE_ROWS {
            for (x, by, l) in [(0.0, -1, "<"), (78.0, 1, ">")] {
                push(
                    SIDE_X + x,
                    y,
                    74.0,
                    30.0,
                    Action::DataPickPage(by),
                    l,
                    false,
                );
            }
        }
        push(
            SIDE_X + 156.0,
            y,
            74.0,
            30.0,
            Action::DataPickDone,
            "Done",
            false,
        );
    }

    /// Scrolls the codes `rows` on, within what there is.
    fn scroll_codes(&mut self, rows: i32) {
        let Some(d) = &self.data else { return };
        let Some(c) = &d.codes else { return };
        let on = d.entry(c.row).map_or(Vec::new(), |e| joined(&e.value));
        let last = self.other_codes(d, &on).len().saturating_sub(CODE_ROWS);
        let first = (c.first as i32 + rows).clamp(0, last as i32) as usize;
        if let Some(c) = self.data.as_mut().and_then(|d| d.codes.as_mut()) {
            c.first = first;
        }
    }

    /// What is open beside the lines: the sprites to pick from or the codes to join, else the lines the ground code
    /// lacks.
    fn beside_buttons(
        &self,
        d: &DataEdit,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        if let Some(c) = &d.codes {
            return self.code_buttons(d, c, push);
        }
        if let Some(t) = &d.tint {
            return self.tint_buttons(d, t, push);
        }
        let Some(p) = &d.pick else {
            for (i, l) in offers(d).into_iter().enumerate() {
                push(
                    SIDE_X,
                    ROW_TOP + i as f32 * ROW_H,
                    72.0,
                    30.0,
                    Action::DataOffer(l.key),
                    l.key,
                    false,
                );
            }
            return;
        };
        let now = d.entry(p.row).map(|e| e.value).unwrap_or_default();
        let now = now.split_whitespace().nth(p.slot);
        let shown = p.sprites.iter().enumerate();
        for (k, (i, (name, _))) in shown
            .skip(p.first * PICK_ACROSS)
            .take(PICK_ACROSS * PICK_ROWS)
            .enumerate()
        {
            push(
                SIDE_X + (k % PICK_ACROSS) as f32 * PICK_CELL,
                PICK_TOP + (k / PICK_ACROSS) as f32 * PICK_CELL,
                PICK_CELL - 4.0,
                PICK_CELL - 4.0,
                Action::DataPicked(i),
                name,
                now == Some(name.as_str()),
            );
        }
        let y = PICK_TOP + PICK_ROWS as f32 * PICK_CELL + 2.0;
        push(SIDE_X, y, 74.0, 30.0, Action::DataPickPage(-1), "<", false);
        push(
            SIDE_X + 78.0,
            y,
            74.0,
            30.0,
            Action::DataPickPage(1),
            ">",
            false,
        );
        push(
            SIDE_X + 156.0,
            y,
            74.0,
            30.0,
            Action::DataPickDone,
            "Done",
            false,
        );
    }

    pub fn on_data_page(&self) -> bool {
        self.data.is_some() && !self.picturing()
    }

    /// The open ground code and its file's text as edited, for the previews to show a patch of.
    pub fn ground_patch(&self) -> Option<(&str, u8)> {
        let d = self.data.as_ref().filter(|_| !self.picturing())?;
        let &[code] = d.section.as_bytes() else {
            return None;
        };
        (kind(&d.file) == "ground.txt").then_some((d.table.text.as_str(), code))
    }

    /// The open section alone, for when another in its file won't read.
    pub fn section_alone(&self) -> Option<String> {
        let d = self.data.as_ref()?;
        d.table.section_text(&d.section)
    }

    /// Whether the previews pack the players' props: on a map, and on a data page that can name one.
    pub(super) fn shows_props(&self) -> bool {
        let named = |d: &super::DataEdit| {
            ["ground.txt", "farm.txt", "powerups.txt", "effects.txt"].contains(&kind(&d.file))
        };
        !self.picturing() && (self.map.is_some() || self.data.as_ref().is_some_and(named))
    }

    /// Opens the sprites to pick from for the line's `slot`th: the player's props, then the game's ground, then the
    /// rest, those the game would refuse there last.
    fn open_pick(&mut self, row: usize, slot: usize) {
        let Some(d) = &self.data else { return };
        let Some(e) = d.entry(row) else { return };
        let props = self.names.iter().map(|(n, _)| n.as_str()).filter(|n| {
            n.starts_with(last_harvest_game::PROP_PREFIX)
                && !n.starts_with(last_harvest_game::map_sky::OWN)
        });
        let games = last_harvest_game::art::ALL
            .iter()
            .map(|(n, _)| *n)
            .filter(|n| *n != "SCRATCH");
        let ground = kind(&d.file) == "ground.txt";
        let home = sprite::section("DIRT");
        let fits = |n: &str| {
            let value = with_word(&e.value, slot, n);
            d.refusal(&*self.store, |t, s| t.set(s, row, &value))
                .is_none()
        };
        let mut sprites: Vec<(String, bool)> = props
            .chain(games)
            .map(|n| (n.to_string(), fits(n)))
            .collect();
        sprites.sort_by_key(|(n, fits)| {
            let prop = n.starts_with(last_harvest_game::PROP_PREFIX);
            (!fits, !prop, ground && sprite::section(n) != home)
        });
        let now = e.value.split_whitespace().nth(slot);
        let at = sprites
            .iter()
            .position(|(n, _)| Some(n.as_str()) == now)
            .unwrap_or(0);
        let mut pick = Pick {
            row,
            slot,
            first: 0,
            sprites,
        };
        pick.scroll((at / PICK_ACROSS) as i32 / PICK_ROWS as i32 * PICK_ROWS as i32);
        if let Some(d) = &mut self.data {
            d.close_beside();
            d.pick = Some(pick);
        }
    }

    /// Scrolls the sprites to pick from over them, else pages the lines.
    pub(super) fn data_wheel(&mut self, p: [f32; 2], by: i32) {
        if p[0] >= SIDE_X && self.data.as_ref().is_some_and(|d| d.codes.is_some()) {
            return self.scroll_codes(by);
        }
        let pick = self.data.as_mut().and_then(|d| d.pick.as_mut());
        match pick.filter(|_| p[0] >= SIDE_X) {
            Some(pick) => pick.scroll(by),
            None => self.act(Action::DataPage(by), false),
        }
    }

    pub(super) fn data_act(&mut self, a: Action, shift: bool) -> bool {
        if self.weapon_act(a, shift) {
            return true;
        }
        let (players, skies) = (self.player_ids(), self.sky_names());
        let Some(d) = &mut self.data else {
            return false;
        };
        match a {
            Action::DataStep(row, by) => {
                let Some(e) = d.table.entries(&d.section).into_iter().nth(row) else {
                    return true;
                };
                if let Some(v) = table::step(&e.value, by, shift)
                    && let Err(why) = d.try_change(&*self.store, |t, s| t.set(s, row, &v))
                {
                    self.say(why);
                }
            }
            Action::DataColor(row, by) => {
                let Some(e) = d.table.entries(&d.section).into_iter().nth(row) else {
                    return true;
                };
                let hex = |[r, g, b, _]: [u8; 4]| format!("{r:02X}{g:02X}{b:02X}");
                let colors: Vec<String> = sprite::palette().into_iter().map(hex).collect();
                let next = match colors.iter().position(|c| c.eq_ignore_ascii_case(&e.value)) {
                    Some(at) => (at as i32 + by).rem_euclid(colors.len() as i32) as usize,
                    None => 0,
                };
                d.change(|t, s| t.set(s, row, &colors[next]));
            }
            Action::DataChoice(row, by) => {
                let Some(e) = d.table.entries(&d.section).into_iter().nth(row) else {
                    return true;
                };
                let Some(words) = choices(d, &e.key, &players, &skies) else {
                    return true;
                };
                // A value the game would refuse is passed over, so the ones past it stay in reach.
                let mut why = None;
                for k in 1..words.len() as i32 {
                    let v = step_choice(&e.key, &e.value, &words, by * k);
                    match d.try_change(&*self.store, |t, s| t.set(s, row, &v)) {
                        Ok(_) => break,
                        Err(e) => _ = why.get_or_insert(format!("Not {v}: {e}")),
                    }
                }
                if let Some(why) = why {
                    self.say(why);
                }
            }
            Action::DataOffer(key) => {
                let Some(l) = GROUND_LINES.iter().find(|l| l.key == key) else {
                    return true;
                };
                match d.try_change(&*self.store, |t, s| t.add(s, l.key, l.start)) {
                    Err(why) => self.say(why),
                    Ok(_) => {
                        let row = d.table.entries(&d.section).len() - 1;
                        self.show_last_row();
                        if l.sprites > 0 {
                            self.open_pick(row, 0);
                        }
                    }
                }
            }
            Action::DataPick(row, slot) => {
                let open = d.pick.take().map(|p| (p.row, p.slot));
                if open != Some((row, slot)) {
                    self.open_pick(row, slot);
                }
            }
            Action::DataPicked(i) => {
                let Some((row, slot, name)) = d
                    .pick
                    .as_ref()
                    .and_then(|p| Some((p.row, p.slot, p.sprites.get(i)?.0.clone())))
                else {
                    return true;
                };
                let Some(e) = d.entry(row) else { return true };
                let v = with_word(&e.value, slot, &name);
                let tile = kind(&d.file) == "ground.txt" && !e.key.starts_with("crop");
                match d.try_change(&*self.store, |t, s| t.set(s, row, &v)) {
                    Err(why) => self.say(format!("Not {name}: {why}")),
                    Ok(_) => {
                        self.status = None;
                        if tile && let Some(why) = self.off_tile(&name) {
                            self.say(why);
                        }
                    }
                }
            }
            Action::DataCodes(row) => {
                let open = d.codes.as_ref().is_some_and(|c| c.row == row);
                d.close_beside();
                d.codes = (!open).then_some(Codes { row, first: 0 });
            }
            Action::DataCode(code) => {
                let Some(row) = d.codes.as_ref().map(|c| c.row) else {
                    return true;
                };
                let Some(e) = d.entry(row) else { return true };
                let v = with_code(&e.value, code);
                if let Err(why) = d.try_change(&*self.store, |t, s| t.set(s, row, &v)) {
                    self.say(why);
                }
            }
            Action::DataPickPage(by) if d.codes.is_some() => {
                self.scroll_codes(by * CODE_ROWS as i32);
            }
            Action::DataPickPage(by) => {
                if let Some(p) = &mut d.pick {
                    p.scroll(by * PICK_ROWS as i32);
                }
            }
            Action::DataPickDone => d.close_beside(),
            Action::DataSprite(row, by) => {
                let Some(e) = d.table.entries(&d.section).into_iter().nth(row) else {
                    return true;
                };
                let sprites: Vec<&String> = self
                    .names
                    .iter()
                    .map(|(n, _)| n)
                    .filter(|n| is_paintable(n))
                    .collect();
                if sprites.is_empty() {
                    return true;
                }
                let next = match sprites.iter().position(|n| **n == e.value) {
                    Some(at) => (at as i32 + by).rem_euclid(sprites.len() as i32) as usize,
                    None => 0,
                };
                let name = sprites[next].clone();
                d.change(|t, s| t.set(s, row, &name));
            }
            Action::DataPaint(row) => {
                let Some(e) = d.table.entries(&d.section).into_iter().nth(row) else {
                    return true;
                };
                match self.names.iter().any(|(n, _)| *n == e.value) {
                    true => self.switch_to(e.value),
                    false => self.say(format!("No sprite called {}", e.value)),
                }
            }
            Action::DataEdit(row) => {
                let Some(e) = d.table.entries(&d.section).into_iter().nth(row) else {
                    return true;
                };
                d.typing = Some(row);
                (self.naming, self.cursor) = (Some((Line::Value, e.value)), CURSOR_END);
            }
            Action::DataRemove(row) => {
                d.close_beside();
                d.change(|t, s| t.remove(s, row));
                self.keep_page_full();
            }
            Action::DataTint(row) => {
                let open = d.tint.as_ref().is_some_and(|t| t.row == row);
                d.close_beside();
                d.tint = (!open).then_some(Tint::new(row));
                self.naming = None;
            }
            Action::DataHex => self.type_hex(),
            Action::DataAdd => {
                d.typing = None;
                (self.naming, self.cursor) = (Some((Line::Added, String::new())), CURSOR_END);
            }
            Action::DataPage(by) => {
                for _ in 0..by.abs() {
                    self.turn_page(by > 0);
                }
            }
            Action::Save => self.save_table(),
            Action::Delete => self.delete_farm_file(),
            Action::Revert => {
                let name = self.sprite.name.clone();
                self.open_table(&name);
                self.say("Reverted to the last save");
            }
            _ => return false,
        }
        true
    }

    /// Why the prop `name` leaves gaps between tiles or runs over them, when it isn't a tile's size.
    fn off_tile(&self, name: &str) -> Option<String> {
        if !name.starts_with(last_harvest_game::PROP_PREFIX) {
            return None;
        }
        let s = self.store.load(name)?;
        let (f, texels) = (s.frames.first()?, usize::from(s.detail.texels));
        let side = maps::TILE as usize * texels;
        ((f.w, f.h) != (side, side)).then(|| {
            format!(
                "{name} is {}x{} pixels, and a tile is {side}x{side}: it won't fit",
                f.w, f.h
            )
        })
    }

    /// Writes what was typed into the data page: a line's new value, or a whole new `key value` line.
    pub(super) fn commit_data(&mut self, line: Line, text: &str) {
        let Some(d) = &mut self.data else { return };
        match (line, d.typing.take()) {
            (Line::Value, Some(row)) => {
                d.change(|t, s| t.set(s, row, text));
            }
            (Line::Added, _) => {
                let (key, value) = text
                    .split_once(char::is_whitespace)
                    .map_or((text, ""), |(k, v)| (k, v.trim()));
                if !key.is_empty() && d.change(|t, s| t.add(s, key, value)) {
                    self.show_last_row();
                }
            }
            (Line::Hex, _) => self.set_hex(text),
            _ => {}
        }
        self.refresh_weapon();
    }

    /// Saves the open data file, once the game would read it; the list follows any section it adds or drops.
    pub(super) fn save_table(&mut self) {
        let Some(d) = &mut self.data else { return };
        match self.store.save_table(&d.file, &d.table.text) {
            Ok(()) => {
                (d.saved, d.dirty) = (d.table.text.clone(), false);
                self.dirty = false;
                let file = d.file.clone();
                self.names = self.all_names();
                self.reveal();
                match file.as_str() {
                    "ground.txt" => self.install_ground(true),
                    "farm.txt" => self.install_farm(true),
                    _ => self.use_map_farm(),
                }
                self.say(format!("Saved {file}"));
            }
            Err(e) => self.say(format!("Not saved: {e}")),
        }
    }

    pub(super) fn data_key(&mut self, key: Key) -> bool {
        if self.data.is_none() {
            return false;
        }
        match key {
            Key::Save => self.save_table(),
            Key::Undo | Key::Redo => {
                let Some(d) = &mut self.data else { return true };
                let (from, to) = if key == Key::Undo {
                    (&mut d.undo, &mut d.redo)
                } else {
                    (&mut d.redo, &mut d.undo)
                };
                if let Some((text, section)) = from.pop() {
                    to.push((
                        std::mem::replace(&mut d.table.text, text),
                        std::mem::replace(&mut d.section, section),
                    ));
                    d.dirty = d.table.text != d.saved;
                    (d.typing, self.status) = (None, None);
                    let tint = d.tint.take();
                    d.close_beside();
                    let key = |t: &Tint| d.entry(t.row).map(|e| e.key);
                    d.tint = tint.filter(|t| key(t).is_some_and(|k| tints::tint(d, &k).is_some()));
                    self.keep_page_full();
                }
                self.show_section();
                self.refresh_weapon();
            }
            // The page has no pixels for these to change.
            Key::Copy | Key::Cut | Key::Paste => {}
            Key::Escape
                if self
                    .data
                    .as_ref()
                    .is_some_and(|d| d.pick.is_some() || d.codes.is_some() || d.tint.is_some()) =>
            {
                self.data_act(Action::DataPickDone, false);
            }
            Key::Up => {
                self.data_act(Action::DataPage(-1), false);
            }
            Key::Down => {
                self.data_act(Action::DataPage(1), false);
            }
            _ => return false,
        }
        true
    }

    /// The words beside the lines: what the sprites are for, or what each line offered does.
    fn draw_beside(&self, c: &mut Canvas, d: &DataEdit) {
        let mut label = |text: &str, x: f32, y: f32, size: f32, color| {
            c.label(text, x, y, size, color, Align::Left)
        };
        if d.codes.is_some() {
            label("The edge joins", SIDE_X, CANVAS.y + 2.0, 20.0, HOT);
            let hint = "Lit: no edge shows beside it";
            return label(hint, SIDE_X, CANVAS.y + 27.0, 14.0, DIM);
        }
        if let Some(t) = &d.tint {
            return self.draw_tint(c, d, t);
        }
        let Some(p) = &d.pick else {
            let offers = offers(d);
            if !offers.is_empty() {
                label("Lines to add", SIDE_X, CANVAS.y + 12.0, 20.0, HOT);
            }
            for (i, l) in offers.into_iter().enumerate() {
                let y = ROW_TOP + i as f32 * ROW_H + 8.0;
                label(l.about, SIDE_X + 78.0, y, 13.0, DIM);
            }
            return;
        };
        let Some(e) = d.entry(p.row) else { return };
        let what = match sprites_in(&d.file, &e.key) {
            3 => format!("{}: {}", e.key, ["top", "middle", "bottom"][p.slot]),
            _ => e.key.clone(),
        };
        label(&what, SIDE_X, CANVAS.y + 2.0, 20.0, HOT);
        let hint = if p.sprites.iter().any(|(_, fits)| !fits) {
            "Dim: the game won't take it here"
        } else {
            "Click a picture to use it"
        };
        label(hint, SIDE_X, CANVAS.y + 27.0, 14.0, DIM);
    }

    pub(super) fn draw_data(&self, c: &mut Canvas, d: &DataEdit) {
        c.rect(LIST.x, LIST.y, LIST.w, LIST.h, PANEL);
        self.draw_list(c);
        self.draw_title(c, d.dirty);
        c.rect(CANVAS.x, CANVAS.y, CANVAS.w, CANVAS.h, PANEL);
        if d.weapon.as_ref().is_some_and(|w| !w.lines) {
            return self.draw_weapon(c);
        }
        let title = if d.section.is_empty() {
            format!("{}, before its first section", d.file)
        } else {
            format!("{} [{}]", d.file, d.section)
        };
        c.label(
            title,
            CANVAS.x + 12.0,
            CANVAS.y + 12.0,
            20.0,
            HOT,
            Align::Left,
        );
        let entries = d.table.entries(&d.section);
        for r in self.data_rows(d) {
            let e = entries.get(r.at);
            let key = e.map_or("New line", |e| &e.key);
            let size = super::label_size(key, 138.0, 18.0);
            c.label(key, CANVAS.x + 12.0, r.y + 2.0, size, TEXT, Align::Left);
            let typed = match self.naming {
                Some((Line::Value, _)) => d.typing == Some(r.at),
                Some((Line::Added, _)) => e.is_none(),
                _ => false,
            };
            let ink = if typed { HOT } else { TEXT };
            for (i, line) in r.lines.iter().enumerate() {
                let y = r.y + 2.0 + i as f32 * WRAP_H;
                let words = typing::part(&r.value, line);
                c.label(words, VALUE_X, y, VALUE_SIZE, ink, Align::Left);
            }
            if let Some(at) = self.cursor().filter(|_| typed) {
                let (line, x) = typing::place(&r.value, &r.lines, at, VALUE_SIZE);
                let y = r.y + line as f32 * WRAP_H;
                c.rect(VALUE_X + x - 2.0, y, 2.0, WRAP_H - 1.0, HOT);
            }
            for (i, note) in r.notes.iter().enumerate() {
                let y = r.y + r.note_y() + i as f32 * NOTE_H;
                c.label(note, VALUE_X, y, NOTE_SIZE, DIM, Align::Left);
            }
        }
        c.label(
            "key value, as the file writes it",
            CANVAS.x + 130.0,
            CANVAS.y + CANVAS.h - 30.0,
            15.0,
            DIM,
            Align::Left,
        );
        for b in self.buttons() {
            let r = b.rect;
            c.rect(r.x, r.y, r.w, r.h, if b.on { HOT } else { BUTTON });
            match b.action {
                Action::DataPick(row, slot) => {
                    let value = entries.get(row).map_or("", |e| e.value.as_str());
                    let art = value.split_whitespace().nth(slot).and_then(picture);
                    let square = Rect { w: r.h, ..r };
                    if let Some(a) = art {
                        maps::thumbnail(c, square, a, 1.0, 3.0);
                    }
                    if r.w > r.h {
                        let rest = Rect {
                            x: r.x + r.h,
                            w: r.w - r.h,
                            ..r
                        };
                        Button { rect: rest, ..b }.write_label(c, 18.0);
                    }
                }
                Action::DataPicked(i) => {
                    let fits = d
                        .pick
                        .as_ref()
                        .and_then(|p| p.sprites.get(i))
                        .is_some_and(|(_, fits)| *fits);
                    match picture(&b.label) {
                        Some(a) => maps::thumbnail(c, r, a, if fits { 1.0 } else { 0.3 }, 3.0),
                        None => b.write_label(c, 13.0),
                    }
                }
                Action::DataTint(row) => {
                    let swatch = Rect { w: r.h, ..r };
                    self.draw_swatch(c, d, row, swatch);
                    let rest = Rect {
                        x: r.x + r.h,
                        w: r.w - r.h,
                        ..r
                    };
                    Button { rect: rest, ..b }.write_label(c, 18.0);
                }
                _ => b.write_label(c, 18.0),
            }
        }
        self.draw_beside(c, d);
        let help = "Edit: type a value, arrows move in it, Enter keeps it   -/+: step, Shift by ten   Up/Down: page   Cmd+S: save";
        c.label(
            help,
            CANVAS.x,
            CANVAS.y + CANVAS.h + 12.0,
            15.0,
            DIM,
            Align::Left,
        );
        c.label(
            "The game checks the file as it would read it before it saves.",
            CANVAS.x,
            CANVAS.y + CANVAS.h + 34.0,
            15.0,
            DIM,
            Align::Left,
        );
        self.draw_overlays(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_map_zone_steps_as_far() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let zones: Vec<String> = last_harvest_game::powerup_zones()
            .iter()
            .map(|z| z.to_string())
            .collect();
        assert_eq!(step_choice("zone", "map", &zones, -1), "behind");
        assert_eq!(step_choice("zone", "map", &zones, 1), "ahead");
        assert_eq!(step_choice("zone", "far", &zones, -1), "behind");
    }

    fn act_on(e: &mut Editor, key: &str, a: impl Fn(usize) -> Action) {
        let d = e.data.as_ref().unwrap();
        let row = d
            .table
            .entries(&d.section)
            .iter()
            .position(|e| e.key == key);
        e.act(a(row.unwrap_or_else(|| panic!("no {key} line"))), false);
    }

    fn value(e: &Editor, key: &str) -> Option<String> {
        let d = e.data.as_ref().unwrap();
        let line = d.table.entries(&d.section).into_iter();
        line.into_iter().find(|e| e.key == key).map(|e| e.value)
    }

    fn pick(e: &mut Editor, name: &str) {
        let found = e.buttons().into_iter().find(|b| b.label == name);
        let found = found.unwrap_or_else(|| panic!("{name} isn't on show"));
        assert!(matches!(found.action, Action::DataPicked(_)));
        e.act(found.action, false);
    }

    fn new(e: &mut Editor, name: &str) {
        e.key(Key::Char('n'));
        e.set_text(name);
        e.key(Key::Enter);
    }

    fn said(e: &Editor) -> &str {
        e.status.as_ref().map_or("", |(t, _)| t)
    }

    /// The editor on a new code of its own, `~`, as a mod has it when `modding`.
    fn on_new_ground(modding: bool, name: &str) -> Editor {
        let dir = super::super::tests::tmp().join(format!("{name}-{modding}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = super::super::tests::editor_in(&dir, dir.join("art.txt"));
        if modding {
            e.set_modding();
        }
        e.switch_to("DATA_GROUND__2E".into());
        e.act(Action::Ask(Ask::Copy), false);
        e.set_text("~");
        e.key(Key::Enter);
        e
    }

    #[test]
    fn every_line_the_game_reads_is_offered_and_starts_from_a_value_it_takes() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let mut e = on_new_ground(modding, "ground-offers");
            for l in &GROUND_LINES {
                for _ in 0..e.data.as_ref().unwrap().table.entries("~").len() {
                    e.act(Action::DataRemove(0), false);
                }
                match l.key {
                    "crop_3d" => e.act(Action::DataOffer("crop"), false),
                    "corner" => e.act(Action::DataOffer("edge"), false),
                    _ => {}
                }
                let offered = e.buttons().into_iter().any(|b| b.label == l.key);
                assert!(
                    offered || e.data.as_ref().unwrap().pick.is_some(),
                    "{}",
                    l.key
                );
                e.act(Action::DataOffer(l.key), false);
                assert_eq!(value(&e, l.key).as_deref(), Some(l.start), "{}", said(&e));
                super::super::tests::buttons_fit(&e);
                e.act(Action::Save, false);
                assert!(!e.unsaved(), "{}: {}", l.key, said(&e));
                let entry = e.data.as_ref().unwrap().table.entries("~");
                let last = entry.last().unwrap();
                assert!(
                    l.sprites == sprites_in("ground.txt", l.key)
                        && (l.sprites > 0
                            || l.choices.len() > 1
                            || ["name", "sway"].contains(&l.key)
                            || table::step(&last.value, 1, false).is_some()),
                    "{} has a control of its own",
                    l.key
                );
            }
        }
    }

    #[test]
    fn a_water_code_is_made_by_buttons_alone() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let mut e = on_new_ground(modding, "ground-water");
            e.act(Action::DataOffer("blocks"), false);
            e.act(Action::DataOffer("fps"), false);
            act_on(&mut e, "fps", |row| Action::DataStep(row, 1));
            act_on(&mut e, "art", |row| Action::DataPick(row, 0));
            super::super::tests::buttons_fit(&e);
            pick(&mut e, "GRASS");
            e.act(Action::DataOffer("edge"), false);
            assert!(
                e.data.as_ref().unwrap().pick.is_some(),
                "the edge picks next"
            );
            pick(&mut e, "PATH");
            e.key(Key::Escape);
            assert!(e.data.as_ref().unwrap().pick.is_none());
            let before = e.data.as_ref().unwrap().table.text.clone();
            act_on(&mut e, "cell", |row| Action::DataChoice(row, 1));
            assert_eq!(value(&e, "cell").as_deref(), Some("field"));
            assert_eq!(
                said(&e),
                "Not road: [~] blocks, so it can't be a road or a path"
            );
            e.key(Key::Undo);
            assert_eq!(
                e.data.as_ref().unwrap().table.text,
                before,
                "one step undoes it"
            );
            act_on(&mut e, "blocks", |row| Action::DataChoice(row, 1));
            assert_eq!(value(&e, "blocks").as_deref(), Some("no"));
            act_on(&mut e, "blocks", |row| Action::DataChoice(row, 1));
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "{}", said(&e));
            let saved = e.store.read_table("ground.txt").unwrap();
            let water = Table::new("ground.txt", &saved);
            let lines: Vec<String> = water
                .entries("~")
                .into_iter()
                .map(|e| format!("{} {}", e.key, e.value))
                .collect();
            assert_eq!(
                lines[1..],
                ["art GRASS", "cell open", "blocks yes", "fps 4", "edge PATH"]
            );
        }
    }

    #[test]
    fn a_ground_code_lists_and_is_found_by_its_name() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let mut e = on_new_ground(modding, "ground-found");
            assert_eq!(e.label("DATA_GROUND__67"), "[g] Grass");
            let at = e.data.as_ref().unwrap().table.entries("~");
            let at = at.iter().position(|l| l.key == "name").unwrap();
            e.data
                .as_mut()
                .unwrap()
                .change(|t, s| t.set(s, at, "Warm shallows"));
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "{:?}", e.status);
            e.act(Action::Ask(Ask::FarmGround), false);
            e.set_text("shore");
            e.key(Key::Enter);
            assert_eq!(
                e.label("DATA_FARMS_SHORE_GROUND__7E"),
                "SHORE [~] Warm shallows"
            );
            for typed in ["shallows", "warm sh"] {
                e.key(Key::Char('/'));
                e.set_text(typed);
                let found: Vec<&str> = e.listed().iter().map(|(n, _)| n.as_str()).collect();
                assert_eq!(found, ["DATA_GROUND__7E", "DATA_FARMS_SHORE_GROUND__7E"]);
                e.key(Key::Escape);
            }
            e.act(Action::Revert, false);
            e.switch_to("BARREL".into());
        }
        last_harvest_game::set_map_ground(last_harvest_game::built_in_table("ground.txt").unwrap())
            .unwrap();
    }

    #[test]
    fn an_edge_joins_other_codes_by_their_names() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        assert_eq!(with_code("PATH", b'w'), "PATH w");
        assert_eq!(with_code("PATH wg", b'w'), "PATH g");
        assert_eq!(with_code("PATH w", b'w'), "PATH");
        for modding in [false, true] {
            let mut e = on_new_ground(modding, "ground-codes");
            e.act(Action::DataOffer("edge"), false);
            act_on(&mut e, "edge", Action::DataCodes);
            assert!(e.data.as_ref().unwrap().pick.is_none(), "one or the other");
            super::super::tests::buttons_fit(&e);
            let lit = |e: &Editor| {
                let on = e.buttons().into_iter().filter(|b| b.on);
                on.filter(|b| matches!(b.action, Action::DataCode(_)))
                    .map(|b| b.label)
                    .collect::<Vec<_>>()
            };
            let press = |e: &mut Editor, label: &str| {
                let r = e.remote("POST", "/press", label.as_bytes());
                assert_eq!(r.0, 200, "{label}");
            };
            press(&mut e, "g  Grass");
            press(&mut e, "s  Soil");
            assert_eq!(value(&e, "edge").as_deref(), Some("PATH gs"));
            assert_eq!(lit(&e), ["g  Grass", "s  Soil"]);
            press(&mut e, "g  Grass");
            assert_eq!(value(&e, "edge").as_deref(), Some("PATH s"));
            assert!(!e.buttons().iter().any(|b| b.label.starts_with("~  ")));
            press(&mut e, "Done");
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "{}", said(&e));

            let mut many = String::from("[w]\nname A lagoon with a very long name indeed\n");
            for c in b'A'..=b'Z' {
                many += &format!("[{0}]\nname Kind {0}\n", c as char);
            }
            many += "[s]\nname Mud\n[x]\nname Shallows\nedge PATH ~?\n";
            e.store.save_table("farms/kd.ground.txt", &many).unwrap();
            e.names = e.all_names();
            e.switch_to("DATA_FARMS_KD_GROUND__78".into());
            act_on(&mut e, "edge", Action::DataCodes);
            let mut seen = Vec::new();
            for _ in 0..4 {
                super::super::tests::buttons_fit(&e);
                for b in e.buttons() {
                    if matches!(b.action, Action::DataCode(_)) && !seen.contains(&b.label) {
                        assert!(last_harvest_game::text_width(&b.label, 18.0) <= SIDE_W);
                        seen.push(b.label);
                    }
                }
                e.act(Action::DataPickPage(1), false);
            }
            assert!(seen[0].starts_with("w  A lagoon") && seen[0].ends_with("..."));
            for name in ["s  Mud", "g  Grass", "~  Dirt", "?  no such code"] {
                assert!(seen.iter().any(|s| s == name), "{name}: {seen:?}");
            }
            assert!(!seen.iter().any(|s| s == "s  Soil"), "the farm's own name");
            press(&mut e, "?  no such code");
            assert_eq!(value(&e, "edge").as_deref(), Some("PATH ~"));
            e.key(Key::Escape);
            assert!(e.data.as_ref().unwrap().codes.is_none());
        }
    }

    #[test]
    fn a_copied_ground_code_refuses_one_in_use() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let mut e = on_new_ground(modding, "ground-in-use");
            e.act(Action::Save, false);
            let copy = |e: &mut Editor, code: char| {
                e.act(Action::Ask(Ask::Copy), false);
                e.key(Key::Char(code));
                e.key(Key::Enter);
            };
            copy(&mut e, 'g');
            assert_eq!(said(&e), "ground.txt already has [g]");
            assert!(e.ask.is_some() && !e.unsaved(), "the box waits for another");
            e.key(Key::Escape);

            let to_farm = |e: &mut Editor| {
                e.act(Action::Ask(Ask::FarmGround), false);
                e.set_text("kd");
                e.key(Key::Enter);
            };
            let kept = |e: &Editor| e.store.read_table("farms/kd.ground.txt").unwrap();
            to_farm(&mut e);
            to_farm(&mut e);
            assert!(e.ask.is_none(), "the same lines go in again: {}", said(&e));
            e.act(Action::DataOffer("fps"), false);
            let before = kept(&e);
            to_farm(&mut e);
            assert_eq!(
                said(&e),
                "The farm kd has its own [~]: press Enter again to replace it"
            );
            assert_eq!(kept(&e), before);
            e.key(Key::Enter);
            assert!(e.ask.is_none() && kept(&e).contains("fps"));
            e.act(Action::Save, false);

            e.switch_to("DATA_FARMS_KD_GROUND__7E".into());
            copy(&mut e, '~');
            assert_eq!(said(&e), "farms/kd.ground.txt already has [~]");
            e.key(Key::Escape);
            copy(&mut e, 'g');
            assert!(
                e.ask.is_none(),
                "a farm paints the game's codes its own way"
            );
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "{}", said(&e));
        }
    }

    #[test]
    fn the_naming_box_says_why_it_refuses() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut e = on_new_ground(true, "ground-why");
        let shown = |e: &Editor| {
            let mut c = Canvas::default();
            e.draw(&mut c);
            c.shapes
                .into_iter()
                .filter_map(|s| match s {
                    last_harvest_game::Shape::Text { text, color, .. } if color == WARN => {
                        Some(text)
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        e.act(Action::Ask(Ask::Copy), false);
        assert!(shown(&e).is_empty(), "nothing said before counts");
        e.set_text("g");
        e.key(Key::Enter);
        assert_eq!(shown(&e), ["ground.txt already has [g]"]);
    }

    #[test]
    fn every_data_page_has_new_beside_its_other_buttons() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let mut e = on_new_ground(modding, "data-new-button");
            e.act(Action::Save, false);
            for ask in [Ask::FarmGround, Ask::Farm] {
                if ask == Ask::Farm {
                    e.switch_to("DATA_FARM_FIELDS".into());
                }
                e.act(Action::Ask(ask), false);
                e.set_text("kd");
                e.key(Key::Enter);
            }
            for page in [
                "DATA_GROUND__2E",
                "DATA_TUNING_PLAYER",
                "DATA_TUNING_EASY",
                "DATA_FARM_FIELDS",
                "DATA_FARMS_KD_FIELDS",
                "DATA_FARMS_KD_GROUND__7E",
                "DATA_POWERUPS_PISTOL",
                "DATA_EFFECTS_BULLET",
            ] {
                e.switch_to(page.into());
                assert_eq!(e.sprite.name, page);
                let new = Action::Ask(Ask::New);
                assert!(e.buttons().iter().any(|b| b.action == new), "{page}");
                super::super::tests::buttons_fit(&e);
            }
        }
    }

    #[test]
    fn a_picked_prop_that_isnt_a_tiles_size_says_so() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut e = on_new_ground(true, "ground-size");
        e.act(Action::Save, false);
        for (name, small) in [("PROP_POND", true), ("PROP_REED", false)] {
            new(&mut e, name);
            if small {
                (0..16).for_each(|_| e.act(Action::Width(-1), false));
            }
            e.act(Action::Save, false);
        }
        e.switch_to("DATA_GROUND__7E".into());
        act_on(&mut e, "art", |row| Action::DataPick(row, 0));
        pick(&mut e, "PROP_POND");
        assert_eq!(
            said(&e),
            "PROP_POND is 16x32 pixels, and a tile is 32x32: it won't fit"
        );
        assert_eq!(value(&e, "art").as_deref(), Some("PROP_POND"));
        pick(&mut e, "PROP_REED");
        assert_eq!(said(&e), "", "and the last word goes with the next pick");
    }

    #[test]
    fn new_over_a_page_opens_what_it_makes_to_draw() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            for page in ["DATA_GROUND__7E", "SOUNDS", "MAP_CANE", "CORN"] {
                let mut e = on_new_ground(modding, "new-over");
                e.act(Action::Save, false);
                new(&mut e, "map cane");
                e.switch_to(page.into());
                assert_eq!(e.sprite.name, page);
                if page == "CORN" {
                    e.act(Action::Coats, false);
                }
                new(&mut e, "prop pond");
                assert_eq!(e.sprite.name, "PROP_POND", "{page}: {}", said(&e));
                assert!(e.data.is_none() && e.sound.is_none() && e.map.is_none());
                assert!(e.on_canvas([CANVAS.x + 9.0, CANVAS.y + 9.0]) && !e.settings_only());
                e.act(Action::Save, false);
                assert!(!e.unsaved(), "{page}: {}", said(&e));
                assert!(e.store.load("PROP_POND").is_some(), "{page}");
            }
        }
    }

    #[test]
    fn new_over_unsaved_changes_asks_first() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            for name in ["PROP_POND", "MAP_CANE", "PLAYER_CARD_KD_FRONT"] {
                let mut e = on_new_ground(modding, "new-asks");
                new(&mut e, name);
                assert!(e.pending.is_some() && e.data.is_some(), "{name}");
                e.key(Key::Escape);
                assert!(e.data.is_some() && e.unsaved(), "Stay keeps the page");
                new(&mut e, name);
                e.key(Key::Char('s'));
                assert_eq!(e.sprite.name, name, "{}", said(&e));
                let ground = |e: &Editor| e.store.read_table("ground.txt").unwrap();
                assert!(e.data.is_none() && ground(&e).contains("[~]"));

                e.act(Action::Save, false);
                e.switch_to("DATA_GROUND__7E".into());
                e.act(Action::DataOffer("fps"), false);
                new(&mut e, "prop reed");
                e.key(Key::Char('d'));
                assert_eq!(e.sprite.name, "PROP_REED", "{}", said(&e));
                assert!(e.data.is_none() && !ground(&e).contains("fps 3"));
                e.key(Key::Char('j'));
                assert!(e.pending.is_some(), "the new prop asks too");
            }
        }
    }

    #[test]
    fn a_pick_the_game_refuses_says_why_and_keeps_the_line() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut e = on_new_ground(true, "ground-refused");
        let d = e.data.as_mut().unwrap();
        d.change(|t, s| {
            t.add(s, "edge", "PATH .g") && t.add(s, "crop", "CORN_TOP CORN CORN_BOTTOM")
        });
        act_on(&mut e, "edge", |row| Action::DataPick(row, 0));
        let sprites = &e.data.as_ref().unwrap().pick.as_ref().unwrap().sprites;
        let at = |n: &str| sprites.iter().position(|(s, _)| s == n).unwrap();
        let (dirt, path) = (at("DIRT"), at("PATH"));
        assert!(!sprites[dirt].1 && sprites[path].1 && path < dirt);
        e.act(Action::DataPicked(dirt), false);
        assert_eq!(
            said(&e),
            "Not DIRT: an edge has 16 frames, one for each way its neighbours join"
        );
        assert_eq!(value(&e, "edge").as_deref(), Some("PATH .g"));
        assert_eq!(with_word("PATH .g", 0, "PROP_SHORE"), "PROP_SHORE .g");
        act_on(&mut e, "crop", |row| Action::DataPick(row, 1));
        pick(&mut e, "SPROUTS");
        assert_eq!(
            value(&e, "crop").as_deref(),
            Some("CORN_TOP SPROUTS CORN_BOTTOM")
        );
        e.act(Action::DataOffer("fps"), false);
        act_on(&mut e, "fps", Action::DataRemove);
        act_on(&mut e, "crop", Action::DataRemove);
        e.act(Action::DataOffer("crop_3d"), false);
        assert_eq!(said(&e), "crop_3d needs a crop line beside it");
        let shown = e.remote("GET", "/buttons", b"").2;
        assert!(
            String::from_utf8(shown)
                .unwrap()
                .contains("DataOffer(\"crop_3d\")")
        );
        assert_eq!(e.remote("POST", "/press", b"tall").0, 200);
        assert_eq!(value(&e, "tall").as_deref(), Some("2"));
    }

    #[test]
    fn a_data_page_picks_a_players_own_prop_by_its_frames() {
        let _held = super::super::maps::prop_tests::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let dir = super::super::tests::tmp().join(format!("ground-props-{modding}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("props")).unwrap();
            for (id, n) in [("shore", 16), ("deep", 2)] {
                let text = format!("[{id}]\nframes {n}");
                let png =
                    last_harvest_pack::prop::write(&text, 4 * n as u32, 4, &vec![255; 64 * n]);
                std::fs::write(dir.join(format!("props/{id}.prop.png")), png.unwrap()).unwrap();
            }
            let store = crate::store::FsStore {
                dir: dir.join("sprites"),
                catalog: dir.join("art.txt"),
                cards: dir.join("enemies"),
            };
            let mut e = Editor::new(Box::new(store), "");
            if modding {
                e.set_modding();
            }
            e.open("DATA_GROUND__2E");
            let n = e.surfaces().len();
            assert_eq!((n, e.live_detail().len()), (18, 18));
            e.set_live((1..=18).map(Art).collect());
            act_on(&mut e, "art", |row| Action::DataPick(row, 0));
            pick(&mut e, "PROP_DEEP");
            assert_eq!(value(&e, "art").as_deref(), Some("PROP_DEEP"));
            assert_eq!(picture("PROP_DEEP"), Some(Art(1)));
            e.act(Action::DataOffer("edge"), false);
            pick(&mut e, "PROP_SHORE");
            let sprites = &e.data.as_ref().unwrap().pick.as_ref().unwrap().sprites;
            let deep = sprites.iter().position(|(n, _)| n == "PROP_DEEP").unwrap();
            e.act(Action::DataPicked(deep), false);
            assert!(said(&e).contains("an edge has 16 frames"), "{}", said(&e));
            assert_eq!(value(&e, "edge").as_deref(), Some("PROP_SHORE"));
            e.act(Action::Save, false);
            assert!(!e.unsaved(), "{}", said(&e));
            last_harvest_game::set_props(Vec::new());
            last_harvest_game::set_map_ground(
                last_harvest_game::built_in_table("ground.txt").unwrap(),
            )
            .unwrap();
        }
    }

    #[test]
    fn a_long_line_shows_whole_and_its_cursor_moves_by_keys_and_clicks() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let blurb = "Añade a crow that pecks whatever comes near, and another at every level after, \
            until the sky is black with them and nothing gets as far as the porch";
        for modding in [false, true] {
            let dir = super::super::tests::tmp().join(format!("long-line-{modding}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = super::super::tests::editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_POWERUPS_PISTOL".into());
            e.act(Action::WeaponLines, false);
            act_on(&mut e, "blurb", Action::DataEdit);
            e.set_text(blurb);
            let drawn = |e: &Editor| {
                let mut c = Canvas::default();
                e.draw(&mut c);
                let words = c.shapes.into_iter().filter_map(|s| match s {
                    last_harvest_game::Shape::Text { text, .. } => Some(text.to_string()),
                    _ => None,
                });
                words.collect::<Vec<_>>().concat()
            };
            assert!(drawn(&e).contains(blurb));
            super::super::tests::buttons_fit(&e);

            e.key(Key::Home);
            e.key(Key::Right);
            e.key(Key::Right);
            e.key(Key::Backspace);
            e.key(Key::Char('n'));
            assert!(
                e.text().unwrap().starts_with("Anade a"),
                "a letter of two bytes"
            );
            e.key(Key::Left);
            e.key(Key::Delete);
            e.type_text("ñ#");
            assert_eq!(e.text(), Some(blurb), "a # would start a comment");
            assert_eq!(e.cursor(), Some(2));

            let r = e.typed_row().unwrap();
            assert!(r.lines.len() > 2);
            let y = r.y + WRAP_H * 1.5;
            e.mouse_down([VALUE_X, y], false, false);
            assert_eq!(e.cursor(), Some(r.lines[1].start));
            e.key(Key::Up);
            assert_eq!(e.cursor(), Some(0));
            e.key(Key::Down);
            assert_eq!(e.cursor(), Some(r.lines[1].start));
            e.key(Key::End);
            e.key(Key::Char('!'));
            assert_eq!(e.text(), Some(&*format!("{blurb}!")));
            assert_eq!(e.remote("POST", "/key/home", b"").0, 200);
            assert_eq!(e.remote("POST", "/text", "Señor".as_bytes()).0, 200);
            assert_eq!((e.text(), e.cursor()), (Some("Señor"), Some(5)));
            e.set_text(blurb);
            e.key(Key::Enter);
            assert_eq!(value(&e, "blurb").as_deref(), Some(blurb));
            assert!(drawn(&e).contains(blurb), "whole once kept, too");
        }
    }

    #[test]
    fn a_long_comment_shows_whole_clear_of_the_next_line() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for modding in [false, true] {
            let dir = super::super::tests::tmp().join(format!("long-note-{modding}"));
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = super::super::tests::editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            e.switch_to("DATA_FARM_LIGHT".into());
            let d = e.data.as_ref().unwrap();
            let (entries, rows) = (d.table.entries(&d.section), e.data_rows(d));
            assert!(rows.iter().any(|r| r.notes.len() > 1));
            for (i, r) in rows.iter().enumerate() {
                assert_eq!(r.notes.concat(), entries[r.at].comment);
                let foot = r.y + r.note_y() + r.notes.len() as f32 * NOTE_H;
                assert!(
                    rows.get(i + 1).is_none_or(|n| foot <= n.y + 2.0),
                    "{}",
                    r.at
                );
            }
            super::super::tests::buttons_fit(&e);
        }
    }

    #[test]
    fn paging_long_lines_shows_each_once_whole_and_goes_back() {
        let _held = crate::editor::SETS_PROPS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let dir = super::super::tests::tmp().join("long-pages");
        std::fs::create_dir_all(&dir).unwrap();
        let mut e = super::super::tests::editor_in(&dir, dir.join("art.txt"));
        let pages: Vec<String> = e.data_names().into_iter().map(|(n, _)| n).collect();
        for name in pages.iter().filter(|n| n.starts_with("DATA_STRINGS")) {
            assert!(e.open_table(name));
            let mut next = 0;
            let n = e
                .data
                .as_ref()
                .unwrap()
                .table
                .entries(&e.data.as_ref().unwrap().section);
            while next < n.len() {
                let rows = e.data_rows(e.data.as_ref().unwrap());
                let last = rows.last().unwrap();
                assert!(rows[0].at <= next && last.at >= next, "{name}: skips none");
                assert!(last.y + last.h() <= ROW_TOP + ROWS_H, "{name}");
                super::super::tests::buttons_fit(&e);
                next = last.at + 1;
                e.key(Key::Down);
            }
            for _ in 0..n.len() {
                e.key(Key::Up);
            }
            assert_eq!(e.data.as_ref().unwrap().first, 0, "{name}");
            e.act(Action::DataAdd, false);
            e.set_text(&"long ".repeat(60));
            assert!(e.typed_row().is_some(), "{name}: a new line is on show");
            e.key(Key::Escape);
        }
    }
}
