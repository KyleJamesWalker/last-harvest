//! The editing pane's cards: importing, exporting and deleting them, and their stats pages.

use super::*;
use last_harvest_pack::card;

/// The spawn mix chart under the stats: its plot, then the legend beside it.
const MIX: Rect = Rect {
    x: CANVAS.x + 20.0,
    y: CANVAS.y + 450.0,
    w: 370.0,
    h: 88.0,
};
const MIX_STEPS: usize = 40;
/// Kinds' colors in the spawn mix chart, in roster order; the open card's is `HOT`.
const MIX_COLORS: [Color; 6] = [
    [0.55, 0.62, 0.78, 1.0],
    [0.5, 0.75, 0.55, 1.0],
    [0.78, 0.5, 0.62, 1.0],
    [0.62, 0.55, 0.85, 1.0],
    [0.45, 0.7, 0.75, 1.0],
    [0.75, 0.68, 0.5, 1.0],
];

/// Files named and read, as Import hands them over.
pub type Files = Vec<(String, Vec<u8>)>;

/// What an import brings, by file name; `tables` are data files by their paths in a pack.
#[derive(Default)]
pub struct Incoming {
    pub cards: Files,
    pub sounds: Files,
    pub maps: Files,
    pub tables: Files,
    pub props: Files,
    /// Changes to the game's own sprites, by their paths in the pack.
    pub sprites: Files,
    pub manifest: Option<String>,
    /// What the pack itself holds of `tables` that come whole: the sections it adds, laid into the file kept here, or
    /// its lines of `strings.txt`.
    pub parts: Vec<(String, String)>,
    /// Files the editor has no place for, and why.
    pub left_out: Vec<(String, String)>,
}

impl Incoming {
    fn beside_cards(&self) -> bool {
        let rest = [
            &self.sounds,
            &self.maps,
            &self.tables,
            &self.props,
            &self.sprites,
        ];
        rest.iter().any(|files| !files.is_empty())
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty() && !self.beside_cards() && self.left_out.is_empty()
    }
}

/// An import waiting on the open page's unsaved changes.
pub struct HeldImport {
    pub source: String,
    /// None for what is ready on the page of pictures.
    pub what: Option<Incoming>,
    /// Files of the same drop to take in after it.
    pub then: Files,
}

/// What became of an import, with each file left out and why; `Editor::said` has the words for the player.
#[derive(Debug, PartialEq)]
pub enum Went {
    In,
    Part(Vec<(String, String)>),
    /// Held until the open page's unsaved changes are saved or dropped.
    Waits,
    /// On the page of pictures, for the player to look over and keep.
    Page,
    Refused(Vec<(String, String)>),
}

/// The name of the front of the card in `file`.
fn card_front(file: &str, bytes: &[u8]) -> Option<String> {
    let (kind, id) = crate::store::cards::identify(file, bytes).ok()?;
    Some(sprite::card_names_of(kind, &id)?[0].clone())
}

/// How an import went.
#[derive(Default)]
pub(super) struct Took {
    /// Each kind of thing, one and several, and what came in of it.
    kinds: Vec<([&'static str; 2], Vec<String>)>,
    pub(super) replaced: Vec<String>,
    /// What didn't come in, and why.
    left_out: Vec<(String, String)>,
}

impl Took {
    fn count(&self) -> usize {
        self.kinds.iter().map(|(_, names)| names.len()).sum()
    }

    /// Notes one more of `kind`.
    pub(super) fn one(&mut self, kind: [&'static str; 2], name: String) {
        match self.kinds.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, names)) => names.push(name),
            None => self.kinds.push((kind, vec![name])),
        }
    }

    /// Notes what was left out, `why` without the file's name over again.
    pub(super) fn left(&mut self, file: &str, why: &str) {
        let why = why.strip_prefix(&format!("{file}:")).unwrap_or(why).trim();
        self.left_out.push((file.to_string(), why.to_string()));
    }

    /// What was left out, then how much came in.
    fn says(&self, source: &str) -> String {
        let mut said = match &self.left_out[..] {
            [] => String::new(),
            [(file, why)] => format!("Left out {file}: {why}. "),
            all => {
                let names: Vec<String> = all.iter().map(|(f, _)| f.clone()).collect();
                let (file, why) = &all[0];
                format!("Left out {}: {} ({file}: {why}). ", all.len(), some(&names))
            }
        };
        let from = if source.ends_with(".pak") {
            format!(" from {source}")
        } else {
            String::new()
        };
        let counts: Vec<String> = self
            .kinds
            .iter()
            .map(|([one, many], names)| match names.len() {
                1 => format!("1 {one}"),
                n => format!("{n} {many}"),
            })
            .collect();
        said += &match (&self.kinds[..], counts.split_last()) {
            (_, None) => format!("Nothing came in from {source}"),
            ([(_, names)], _) if names.len() == 1 => format!("Imported {}{from}", names[0]),
            (_, Some((last, []))) => format!("Imported {last}{from}"),
            (_, Some((last, rest))) => {
                format!("Imported {} and {last}{from}", rest.join(", "))
            }
        };
        if !self.replaced.is_empty() {
            said += &format!(", replacing your {}", some(&self.replaced));
        }
        said
    }
}

/// The first few of `names`, and how many more there are.
fn some(names: &[String]) -> String {
    const SHOWN: usize = 4;
    match names.len().saturating_sub(SHOWN) {
        0 => names.join(", "),
        more => format!("{} and {more} more", names[..SHOWN].join(", ")),
    }
}

impl Editor {
    /// Takes in a card's PNG, as Import does, and opens it.
    pub fn import_card(&mut self, file: &str, bytes: &[u8]) -> Went {
        let what = Incoming {
            cards: vec![(file.to_string(), bytes.to_vec())],
            ..Default::default()
        };
        self.import_all(file, what)
    }

    /// Takes in all `source` brings, as Import does, opens a card, map or prop of it, and says what was left out and
    /// how much came in. Unsaved changes that any of it could open over hold the whole lot behind the save dialog.
    pub fn import_all(&mut self, source: &str, mut what: Incoming) -> Went {
        let open = (
            sprite::card_kind(&self.sprite.name),
            sprite::card_id(&self.sprite.name),
        );
        let over_open = what
            .cards
            .iter()
            .filter_map(|(file, bytes)| card_front(file, bytes))
            .any(|f| (sprite::card_kind(&f), sprite::card_id(&f)) == open);
        if (over_open || what.beside_cards()) && self.unsaved() {
            self.pending = Some(self.sprite.name.clone());
            self.held_import = Some(HeldImport {
                source: source.to_string(),
                what: Some(what),
                then: Files::new(),
            });
            return Went::Waits;
        }
        let fresh = self.keeps_nothing();
        let mut took = Took {
            left_out: std::mem::take(&mut what.left_out),
            ..Default::default()
        };
        let card = self.import_cards(&what.cards, &mut took);
        let prop = self.import_props(&what.props, &mut took);
        self.import_tables(what.tables, &what.parts, &mut took);
        let map = self.import_maps(&what.maps, &mut took);
        self.import_sounds(&what.sounds, &mut took);
        self.import_sprites(what.sprites, &mut took);
        if let Some(text) = what.manifest.filter(|_| took.count() > 0) {
            self.take_manifest(&text, fresh, &mut took);
        }
        self.names = self.all_names();
        match card.or(map).or(prop) {
            Some(name) if name != self.sprite.name => self.switch_to(name),
            Some(name) => {
                self.open(&name);
                self.reveal();
            }
            None if !self.sprite.name.is_empty() && !self.unsaved() => {
                let name = self.sprite.name.clone();
                self.open(&name);
            }
            None => {}
        }
        self.load_other_cards();
        self.say(took.says(source));
        match (took.count(), took.left_out) {
            (0, left_out) => Went::Refused(left_out),
            (_, left_out) if left_out.is_empty() => Went::In,
            (_, left_out) => Went::Part(left_out),
        }
    }

    /// Takes in `files` once an import held on unsaved changes has gone ahead.
    pub fn after_held(&mut self, files: Files) {
        if let Some(held) = &mut self.held_import {
            held.then.extend(files);
        }
    }

    /// Whether nothing is saved here yet.
    fn keeps_nothing(&self) -> bool {
        self.store.all_cards().is_empty()
            && self.all_maps_and_props().is_empty()
            && self.store.all_sounds().is_empty()
            && self.store.take_ids().is_empty()
    }

    /// Keeps an imported pack's manifest when it is all there is here, or the same pack again, and calls the work by
    /// its name unless the player has named it.
    fn take_manifest(&mut self, text: &str, fresh: bool, took: &mut Took) {
        use crate::modpack::{id_in, name_in};
        let kept = self.store.pack_manifest();
        let again = kept.as_deref().is_some_and(|k| id_in(k) == id_in(text));
        if !fresh && !again {
            return;
        }
        let name = self.pack_name();
        let unnamed = name.trim().is_empty() || kept.and_then(|k| name_in(&k)) == Some(name);
        let named = match name_in(text).filter(|_| unnamed) {
            Some(name) => self.store.keep_pack_name(&name),
            None => Ok(()),
        };
        if let Err(e) = named.and_then(|()| self.store.keep_pack_manifest(text)) {
            took.left(last_harvest_pack::MANIFEST, &e);
        }
        self.named = true;
    }

    /// Takes in each card; returns the last one's front.
    fn import_cards(&mut self, cards: &Files, took: &mut Took) -> Option<String> {
        let mut last = None;
        for (file, bytes) in cards {
            let existed =
                card_front(file, bytes).is_some_and(|f| self.names.iter().any(|(n, _)| *n == f));
            match self.store.import_card(file, bytes) {
                Ok(front) => {
                    let id = sprite::card_id(&front).unwrap_or_default();
                    took.one(["card", "cards"], format!("{file} as card {id}"));
                    if existed {
                        took.replaced.push(id);
                    }
                    last = Some(front);
                }
                Err(e) => took.left(file, &e),
            }
        }
        last
    }

    /// Takes in a pack's sounds: a death sound beside its enemy card, the rest on the sound pages.
    fn import_sounds(&mut self, sounds: &Files, took: &mut Took) {
        let kept: Vec<String> = self
            .store
            .all_sounds()
            .into_iter()
            .map(|(f, _)| f)
            .collect();
        for ((file, _), went) in sounds.iter().zip(self.store.import_sounds(sounds)) {
            match went {
                Ok(()) => {
                    took.one(["sound", "sounds"], file.clone());
                    if kept.contains(file) {
                        took.replaced.push(file.clone());
                    }
                }
                Err(e) => took.left(file, &e),
            }
        }
    }

    /// Takes in a pack's changes to the game's own sprites, by their paths in it, one sprite at a time.
    fn import_sprites(&mut self, files: Files, took: &mut Took) {
        let mut by_name = std::collections::BTreeMap::<String, Files>::new();
        for (path, bytes) in files {
            let rest = path
                .strip_prefix(last_harvest_pack::SPRITES)
                .unwrap_or(&path);
            let name = rest.split('/').next().unwrap_or(rest).to_string();
            by_name.entry(name).or_default().push((path, bytes));
        }
        let kept = self.store.sprite_files();
        for (name, files) in by_name {
            let dir = format!("{}{name}/", last_harvest_pack::SPRITES);
            match self.store.import_sprites(&files) {
                Ok(_) => {
                    took.one(
                        ["changed sprite", "changed sprites"],
                        format!("a change to {name}"),
                    );
                    if kept.iter().any(|(path, _)| path.starts_with(&dir)) {
                        took.replaced.push(name);
                    }
                }
                Err(e) => took.left(&name, &e),
            }
        }
    }

    /// Keeps `bytes`, an Ogg or WAV file, as the open enemy card's own death sound, and points the card at it.
    /// Returns the sound's file name once kept, for the page to play.
    pub fn attach_sound(&mut self, file: &str, bytes: &[u8]) -> Option<String> {
        const MAX_KB: usize = card::MAX_SOUND / 1024;
        let (Some(id), Some(sprite::CardKind::Enemy)) = (
            sprite::card_id(&self.sprite.name),
            sprite::card_kind(&self.sprite.name),
        ) else {
            self.say("Open an enemy card to give it a death sound");
            return None;
        };
        let Some(ext) = card::sound_kind(bytes) else {
            self.say(format!("{file} isn't an Ogg or WAV sound"));
            return None;
        };
        if bytes.len() > card::MAX_SOUND {
            self.say(format!(
                "{file} is {} KB; a death sound may be at most {MAX_KB} KB",
                bytes.len() / 1024
            ));
            return None;
        }
        let cue = format!("kill-{id}");
        let kept = format!("{cue}.{ext}");
        if let Err(e) = self.store.set_card_sound(&id, &kept, bytes) {
            self.say(format!("Couldn't keep {file}: {e}"));
            return None;
        }
        self.own_sound = Some(kept.clone());
        let points = self
            .sprite
            .card
            .as_deref()
            .and_then(|t| last_harvest_game::card_fields(t).ok())
            .is_some_and(|f| f.sound == cue);
        if points {
            self.say(format!(
                "{id} dies to {file} now; Export and Export all take it along"
            ));
        } else {
            self.set_card("sound", None);
            self.say(format!(
                "{id} dies to {file} now; Save the card, then Export takes it along"
            ));
        }
        Some(kept)
    }

    /// Forgets the open enemy card's own death sound; a card that pointed at it dies to the game's first again.
    pub(super) fn drop_sound(&mut self) {
        let Some(id) = sprite::card_id(&self.sprite.name) else {
            return;
        };
        if let Err(e) = self.store.remove_card_sound(&id) {
            return self.say(format!("Couldn't drop the sound: {e}"));
        }
        self.own_sound = None;
        let cue = format!("kill-{id}");
        let points = self
            .sprite
            .card
            .as_deref()
            .and_then(|t| last_harvest_game::card_fields(t).ok())
            .is_some_and(|f| f.sound == cue);
        match last_harvest_game::kill_sounds()
            .find(|s| *s != cue)
            .filter(|_| points)
        {
            Some(stock) => {
                self.set_card("sound", Some(stock));
                self.say(format!(
                    "{id} dies to {stock} again; Save the card to keep it"
                ));
            }
            None => self.say(format!("{id}'s own death sound is gone")),
        }
    }

    /// Every card's own death sound, for Export all.
    pub fn all_sounds(&self) -> Vec<(String, Vec<u8>)> {
        self.store.all_sounds()
    }

    /// The open card's file name and PNG as saved, carrying its own death sound, for Export; None with a word why
    /// when there's nothing to give.
    pub fn export_card(&mut self) -> Option<(String, Vec<u8>)> {
        let (Some(id), Some(kind)) = (
            sprite::card_id(&self.sprite.name),
            sprite::card_kind(&self.sprite.name),
        ) else {
            self.say("Open a card to export it");
            return None;
        };
        if self.unsaved() {
            self.say("Save the card first: Export gives the saved copy");
            return None;
        }
        let mut bytes = self.store.card_bytes(&self.sprite.name)?;
        let file = format!("{id}{}", kind.extension());
        let sound = self
            .store
            .card_sound(&id)
            .filter(|_| kind == sprite::CardKind::Enemy);
        if let Some((_, sound)) = &sound {
            match card::with_sound(&bytes, Some(sound)) {
                Ok(b) => bytes = b,
                Err(e) => {
                    self.say(format!("Couldn't export {file}: {e}"));
                    return None;
                }
            }
        }
        self.say(format!(
            "Exported {file}{}",
            if sound.is_some() {
                " with its death sound"
            } else {
                ""
            }
        ));
        Some((file, bytes))
    }

    pub fn open_player_id(&self) -> Option<String> {
        let name = &self.sprite.name;
        (sprite::card_kind(name) == Some(sprite::CardKind::Player))
            .then(|| sprite::card_id(name))?
    }

    pub fn card_unsaved(&self) -> bool {
        self.is_card() && self.unsaved()
    }

    /// Every saved card by file name, for Export all; none, with a word why, while the open card has unsaved changes.
    pub fn all_cards(&mut self) -> Vec<(String, Vec<u8>)> {
        if self.card_unsaved() {
            self.say("Save the open card first: Export all gives the saved copies");
            return Vec::new();
        }
        let cards = self.store.all_cards();
        if cards.is_empty() {
            self.say("There are no cards to export yet");
        }
        cards
    }

    /// Removes the open card, prop or map from the store on a second press within a few seconds, and leaves
    /// nothing open.
    pub fn delete_card(&mut self) {
        if self.picturing() {
            return self.say("Keep the pictures or cancel them first");
        }
        let name = self.sprite.name.clone();
        let (what, map) = match (
            sprite::card_id(&name),
            crate::store::props::id(&name),
            Self::map_id_of(&name).filter(|_| self.map.is_some()),
        ) {
            (Some(id), _, _) => (format!("card {id}"), None),
            (None, Some(_), _) => (name.clone(), None),
            (None, None, Some(id)) => (name.clone(), Some(id)),
            _ if self.modding && crate::store::own::frames(&name).is_some() => {
                (format!("the change to {name}"), None)
            }
            _ => return self.say("Open a card, a prop or a map to delete it"),
        };
        if self.delete_armed <= 0.0 {
            self.delete_armed = DELETE_CONFIRM;
            return self.say(format!("Press Delete again to remove {what} for good"));
        }
        self.delete_armed = 0.0;
        let gone = match (&map, crate::store::props::id(&name)) {
            (Some(id), _) => self.store.delete_map(id),
            (None, Some(id)) => self.store.delete_prop(&id),
            (None, None) if crate::store::own::frames(&name).is_some() => {
                self.store.delete_change(&name)
            }
            (None, None) => self.store.delete_card(&name),
        };
        if let Err(e) = gone {
            return self.say(format!("Couldn't delete {what}: {e}"));
        }
        self.close_open();
        self.say(format!("Deleted {what}"));
    }

    pub fn pack_name(&self) -> String {
        self.store.pack_name()
    }

    pub fn pack_manifest(&self) -> Option<String> {
        self.store.pack_manifest()
    }

    pub fn keep_pack_name(&mut self, name: &str) {
        if let Err(e) = self.store.keep_pack_name(name) {
            self.say(format!("Couldn't keep the pack's name: {e}"));
        }
    }

    /// Opens New pack's dialog, which asks before everything this browser keeps goes.
    pub fn new_pack(&mut self) {
        self.clearing = true;
    }

    pub(super) fn decide_clear(&mut self, choice: ClearChoice) {
        match choice {
            ClearChoice::Export => {
                self.export_all_asked = true;
                return;
            }
            ClearChoice::Cancel => {}
            ClearChoice::Clear => match self.store.clear_all() {
                Ok(()) => {
                    self.close_open();
                    self.install_ground(true);
                    self.install_farm(true);
                    self.cleared = true;
                    self.say("Cleared everything: the editor is as new");
                }
                Err(e) => return self.say(format!("Couldn't clear: {e}")),
            },
        }
        self.clearing = false;
    }

    /// Leaves the canvas with nothing open, and the list as the store has it.
    fn close_open(&mut self) {
        (self.map, self.data, self.data_link) = (None, None, None);
        self.sprite = Sprite {
            detail: Detail::PLAIN,
            alpha: Vec::new(),
            style: Default::default(),
            worn: Vec::new(),
            name: String::new(),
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
        (self.dirty, self.stand_touched, self.stats, self.frame) = (false, false, false, 0);
        self.undo.clear();
        self.redo.clear();
        self.names = self.all_names();
        self.changed = true;
    }

    pub(super) fn is_card(&self) -> bool {
        self.sprite.card.is_some() && !self.is_prop()
    }

    /// Sets a player card's start at `difficulty`, as `set_player_start` does.
    pub(super) fn set_start(
        &mut self,
        difficulty: last_harvest_game::Tier,
        weapons: Option<&[String]>,
    ) {
        let Some(text) = &self.sprite.card else {
            return;
        };
        self.sprite.card = Some(last_harvest_game::set_player_start(
            text, difficulty, weapons,
        ));
        self.dirty = true;
    }

    /// Sets one of the card's settings, as `set_card_field` does.
    pub(super) fn set_card(&mut self, key: &str, value: Option<&str>) {
        let Some(text) = &self.sprite.card else {
            return;
        };
        self.sprite.card = Some(last_harvest_game::set_card_field(text, key, value));
        self.dirty = true;
        self.refresh_mix();
        self.repace();
    }

    /// Steps what opens a player card through the conditions by `d`, or its number by `by` presses.
    pub(super) fn step_unlock(&mut self, d: i32, by: i32) {
        let conditions = last_harvest_game::unlock_conditions();
        let now = last_harvest_game::player_fields(self.sprite.card.as_deref().unwrap_or(""))
            .map_or(last_harvest_game::Unlock::Start, |f| f.unlock)
            .line();
        let mut words = now.split_whitespace();
        let key = words.next().unwrap_or("start");
        let n: Option<u32> = words.next().and_then(|n| n.parse().ok());
        let at = conditions.iter().position(|c| *c == key).unwrap_or(0) as i32;
        let next = conditions[(at + d).rem_euclid(conditions.len() as i32) as usize];
        let each = match next {
            "kills" => 10,
            "night" => 30,
            _ => 1,
        };
        let n = match n {
            Some(n) if next == key => n.saturating_add_signed(by * each).max(1),
            _ => each as u32,
        };
        let line = (next != "start").then(|| format!("{next} {n}"));
        self.set_card("unlock", line.as_deref());
    }

    /// Reads the other cards on disk, which the spawn mix counts alongside this one.
    pub(super) fn load_other_cards(&mut self) {
        let mine = sprite::card_id(&self.sprite.name);
        let enemy_front = |n: &String| {
            sprite::card_kind(n) == Some(sprite::CardKind::Enemy)
                && sprite::card_part(n)
                    .is_some_and(|(id, row)| row == 0 && Some(&id) != mine.as_ref())
        };
        let fronts: Vec<String> = self
            .names
            .iter()
            .map(|(n, _)| n.clone())
            .filter(enemy_front)
            .collect();
        let file = |n: &String| {
            sprite::card_id(n).map(|id| format!("{id}{}", card::Kind::Enemy.extension()))
        };
        self.other_cards = fronts
            .iter()
            .filter_map(|n| {
                Some((
                    file(n)?,
                    String::from_utf8(self.store.read(n, sprite::CARD_FILE)?).ok()?,
                ))
            })
            .collect();
        self.own_sound = mine
            .and_then(|id| self.store.card_sound(&id))
            .map(|(file, _)| file);
        self.refresh_mix();
    }

    /// Works out the night's spawn mix with this card as it stands now, unsaved changes and all.
    pub(super) fn refresh_mix(&mut self) {
        let enemy = sprite::card_kind(&self.sprite.name) == Some(sprite::CardKind::Enemy);
        self.mix = self
            .sprite
            .card
            .as_ref()
            .filter(|_| self.stats && enemy)
            .map(|mine| {
                let mine_file = sprite::card_id(&self.sprite.name)
                    .map(|id| format!("{id}{}", card::Kind::Enemy.extension()))
                    .unwrap_or_default();
                let mut cards: Vec<(String, &str)> = self
                    .other_cards
                    .iter()
                    .filter(|(_, t)| last_harvest_game::card_fields(t).is_ok())
                    .map(|(f, t)| (f.clone(), t.as_str()))
                    .collect();
                cards.push((mine_file, mine.as_str()));
                last_harvest_pack::sort_by_name(&mut cards);
                let cards: Vec<&str> = cards.into_iter().map(|(_, t)| t).collect();
                let minutes: Vec<f32> = (0..MIX_STEPS)
                    .map(|i| {
                        (i as f32 + 0.5) / MIX_STEPS as f32 * last_harvest_game::night_minutes()
                    })
                    .collect();
                last_harvest_game::spawn_mix(&cards, &minutes)
            });
    }

    pub(super) fn is_player_card(&self) -> bool {
        self.is_card() && sprite::card_kind(&self.sprite.name) == Some(sprite::CardKind::Player)
    }

    /// The open card's name or about as its text gives it.
    pub(super) fn card_line(&self, line: Line) -> Option<String> {
        let text = self.sprite.card.as_deref()?;
        let (name, about) = if self.is_player_card() {
            last_harvest_game::player_fields(text)
                .ok()
                .map(|f| (f.name, f.about))?
        } else {
            last_harvest_game::card_fields(text)
                .ok()
                .map(|f| (f.name, f.about))?
        };
        let words = if line == Line::Name { name } else { about };
        Some(
            match last_harvest_game::languages().get(self.card_language) {
                Some((code, _)) if self.card_language > 0 => {
                    words.line(code).unwrap_or_default().to_string()
                }
                _ => words.base().to_string(),
            },
        )
    }

    /// The Rename and About buttons beside a card's name.
    pub(super) fn line_buttons(
        &self,
        push: &mut impl FnMut(f32, f32, f32, f32, Action, &str, bool),
    ) {
        let typing = |line: Line| self.naming.as_ref().is_some_and(|(l, _)| *l == line);
        push(
            CANVAS.x + 300.0,
            CANVAS.y + 30.0,
            116.0,
            30.0,
            Action::EditName,
            "Rename",
            typing(Line::Name),
        );
        push(
            CANVAS.x + 424.0,
            CANVAS.y + 30.0,
            116.0,
            30.0,
            Action::EditAbout,
            "About",
            typing(Line::About),
        );
        if let Some((code, _)) = last_harvest_game::languages().get(self.card_language) {
            push(
                CANVAS.x + 476.0,
                CANVAS.y + 2.0,
                64.0,
                26.0,
                Action::CardLanguage,
                &code.to_uppercase(),
                self.card_language > 0,
            );
        }
    }

    /// A card's name and its about under it, wrapped to two lines, with a caret on whichever is being typed.
    fn draw_lines(&self, c: &mut Canvas) {
        const ABOUT_ACROSS: usize = 66;
        let x = CANVAS.x + 20.0;
        let caret = if (self.clock * 2.0) as i32 % 2 == 0 {
            "_"
        } else {
            " "
        };
        let typed = |line: Line| match &self.naming {
            Some((l, t)) if *l == line => (format!("{t}{caret}"), HOT),
            _ => (self.card_line(line).unwrap_or_default(), TEXT),
        };
        let (name, ink) = typed(Line::Name);
        let (name, ink) = if name.is_empty() && ink == TEXT {
            ("Not translated".to_string(), DIM)
        } else {
            (name, ink)
        };
        c.label(name, x, CANVAS.y + 32.0, 26.0, ink, Align::Left);
        let (about, ink) = typed(Line::About);
        let (about, ink) = if about.trim().is_empty() && ink == TEXT {
            (
                "No about yet: a sentence on what to expect, for the game's menus".to_string(),
                DIM,
            )
        } else {
            (about, ink)
        };
        let split = if about.chars().count() <= ABOUT_ACROSS {
            about.len()
        } else {
            let most = about.char_indices().nth(ABOUT_ACROSS + 1);
            let most = most.map_or(about.len(), |(end, _)| end);
            about[..most].rfind(' ').unwrap_or(most)
        };
        for (i, part) in [&about[..split], about[split..].trim_start()]
            .into_iter()
            .enumerate()
        {
            c.label(
                part,
                x,
                CANVAS.y + 64.0 + i as f32 * 16.0,
                14.0,
                ink,
                Align::Left,
            );
        }
    }

    /// A player card's starting weapons at each difficulty, by id; None where it keeps the game's own.
    pub(super) fn player_starts(&self) -> [Option<Vec<String>>; 3] {
        self.sprite
            .card
            .as_deref()
            .and_then(|t| last_harvest_game::player_fields(t).ok())
            .map(|f| f.start)
            .unwrap_or_default()
    }

    /// Makes card `id` of `card` kind in the store, from the template for New or from the open card for Copy, and
    /// opens its front.
    pub(super) fn make_card(&mut self, kind: Ask, card: sprite::CardKind, id: &str) {
        let Some(names) = sprite::card_names_of(card, id) else {
            return self.say("A card's id uses a-z, 0-9 and _");
        };
        if self.names.iter().any(|(n, _)| *n == names[0]) {
            return self.say(format!("Card {id} already exists"));
        }
        if self.holds_new(kind, &names[0]) {
            return;
        }
        let parts: Vec<Sprite> = match kind {
            Ask::Copy => {
                let (Some((from, _)), Some(was)) = (
                    sprite::card_part(&self.sprite.name),
                    sprite::card_kind(&self.sprite.name),
                ) else {
                    return self.say("Copy a card to make a card, or start one with New");
                };
                if was != card {
                    return self.say("Copy a card to a card of its own kind");
                }
                let text = self.sprite.card.clone().unwrap_or_default().replacen(
                    &format!("[{from}]"),
                    &format!("[{id}]"),
                    1,
                );
                let source = sprite::card_names_of(card, &from).unwrap_or_default();
                let mut parts = Vec::new();
                for (src, name) in source.iter().zip(&names) {
                    let (frames, worn, top) = if *src == self.sprite.name {
                        let s = &self.sprite;
                        (s.frames.clone(), s.worn.clone(), s.top.clone())
                    } else {
                        self.store
                            .load(src)
                            .map(|s| (s.frames, s.worn, s.top))
                            .unwrap_or_default()
                    };
                    parts.push(Sprite {
                        backs: Vec::new(),
                        detail: self.sprite.detail,
                        alpha: Vec::new(),
                        style: Default::default(),
                        worn,
                        name: name.clone(),
                        frames,
                        views: None,
                        footprint: None,
                        roof: None,
                        north: None,
                        west: None,
                        top,
                        card: Some(text.clone()),
                        clear_in_3d: Vec::new(),
                        paint: Default::default(),
                    });
                }
                parts
            }
            Ask::New | Ask::Palette | Ask::Blocks | Ask::Farm | Ask::FarmGround => {
                let text = format!(
                    "[{id}]\nname        {}\n",
                    id[..1].to_ascii_uppercase() + &id[1..]
                );
                let template = sprite::card_template();
                let finer = |f: &Frame| f.redetailed(Detail::HALF, Detail::PLAIN);
                let frames: Vec<Frame> = template.iter().map(finer).collect();
                names
                    .iter()
                    .zip(frames.chunks(sprite::CARD_PART_FRAMES))
                    .map(|(name, f)| Sprite {
                        detail: Detail::PLAIN,
                        alpha: Vec::new(),
                        style: Default::default(),
                        worn: Vec::new(),
                        name: name.clone(),
                        frames: f.to_vec(),
                        views: None,
                        footprint: None,
                        roof: None,
                        north: None,
                        west: None,
                        top: None,
                        backs: Vec::new(),
                        card: Some(text.clone()),
                        clear_in_3d: Vec::new(),
                        paint: Default::default(),
                    })
                    .collect()
            }
        };
        if let Err(e) = parts.iter().try_for_each(|p| self.store.save(p)) {
            return self.say(format!("Couldn't make the card: {e}"));
        }
        self.ask = None;
        self.dirty = false;
        self.stand_touched = false;
        self.open(&names[0]);
        self.reveal();
        self.say(format!(
            "Made card {id}: its parts are {}",
            sprite::card_parts(card).join(", ")
        ));
    }

    /// How many frames the open sprite may have, when the game holds it to a number or a range.
    pub(super) fn frame_limits(&self) -> Option<(usize, usize)> {
        match sprite::card_part(&self.sprite.name) {
            Some((_, row)) if !(3..sprite::CARD_ATTACK).contains(&row) => Some((
                1,
                sprite::card_walk_most(sprite::card_kind(&self.sprite.name)?),
            )),
            Some(_) => Some((sprite::CARD_PART_FRAMES, sprite::CARD_PART_FRAMES)),
            None => last_harvest_game::frame_limits(&self.sprite.name),
        }
    }

    /// Whether adding, deleting or moving a frame would take the sprite outside its limits, saying why if so.
    pub(super) fn frames_refused(&mut self, a: Action) -> bool {
        let Some((lo, hi)) = self.frame_limits() else {
            return false;
        };
        let n = self.sprite.frames.len();
        let stills = self.sprite.name.ends_with("_FLASH") || self.sprite.name.ends_with("_HURT");
        let fixed = || {
            if stills {
                format!(
                    "{} keeps {hi} frames, one for each facing",
                    self.sprite.name
                )
            } else {
                format!(
                    "{} keeps {hi} frames: the game walks it with that many",
                    self.sprite.name
                )
            }
        };
        let why = match a {
            Action::AddFrame if n >= hi => Some(if lo == hi {
                fixed()
            } else {
                format!("{} has at most {hi} frames", self.sprite.name)
            }),
            Action::DeleteFrame if n <= lo => Some(if lo == hi {
                fixed()
            } else {
                format!(
                    "{} keeps at least {}",
                    self.sprite.name,
                    if lo == 1 {
                        "one frame".into()
                    } else {
                        format!("{lo} frames")
                    }
                )
            }),
            Action::MoveFrame(_) if stills => Some(format!(
                "{}'s frames go front, side, back",
                self.sprite.name
            )),
            _ => None,
        };
        why.map(|w| self.say(w)).is_some()
    }

    /// A player card's stats page: its name and about, and the weapons it starts with at each difficulty.
    pub(super) fn draw_player_stats(&self, c: &mut Canvas) {
        c.rect(CANVAS.x, CANVAS.y, CANVAS.w, CANVAS.h, PANEL);
        let x = CANVAS.x + 20.0;
        let fields =
            match last_harvest_game::player_fields(self.sprite.card.as_deref().unwrap_or("")) {
                Ok(f) => f,
                Err(e) => {
                    c.label(
                        "This card's text doesn't read:",
                        x,
                        CANVAS.y + 20.0,
                        20.0,
                        HOT,
                        Align::Left,
                    );
                    c.label(e, x, CANVAS.y + 52.0, 16.0, TEXT, Align::Left);
                    return;
                }
            };
        c.label(
            format!("Player card [{}]", fields.id),
            x,
            CANVAS.y + 8.0,
            17.0,
            DIM,
            Align::Left,
        );
        c.label(
            format!("Up to {} weapons", last_harvest_game::weapon_slots()),
            CANVAS.x + CANVAS.w - 90.0,
            CANVAS.y + 10.0,
            13.0,
            DIM,
            Align::Right,
        );
        self.draw_lines(c);
        for (d, difficulty) in last_harvest_game::Tier::ALL.into_iter().enumerate() {
            let top = START_TOP + d as f32 * START_BLOCK;
            let how = if fields.start[d].is_some() {
                "starts with"
            } else {
                "starts as the game does, with"
            };
            c.label(
                format!("{} {how}", difficulty.name()),
                x,
                top + 4.0,
                16.0,
                DIM,
                Align::Left,
            );
        }
        let t = last_harvest_game::tuning::tuning();
        for (i, (label, own)) in [
            ("Health", t.player_hp),
            ("Speed", t.player_speed),
            ("Magnet", t.player_magnet),
        ]
        .into_iter()
        .enumerate()
        {
            let (v, ink) = fields.base[i].map_or((own, DIM), |v| (v, TEXT));
            c.label(
                format!("{label} {v}"),
                x + i as f32 * 180.0,
                BASE_Y + 5.0,
                16.0,
                ink,
                Align::Left,
            );
        }
        let farm = match &fields.farm {
            Some(id) if !self.store.farm_ids().contains(id) => {
                (format!("{id}, which isn't kept here"), HOT)
            }
            Some(id) => (id.clone(), TEXT),
            None => ("the game's".to_string(), DIM),
        };
        c.label("Plays on the farm", x, FARM_Y + 5.0, 16.0, DIM, Align::Left);
        c.label(
            farm.0,
            CANVAS.x + 380.0,
            FARM_Y + 5.0,
            16.0,
            farm.1,
            Align::Right,
        );
        c.label(
            "Unlock, over every difficulty",
            x,
            UNLOCK_Y + 4.0,
            16.0,
            DIM,
            Align::Left,
        );
        let (opens, ink) = match fields.unlock {
            last_harvest_game::Unlock::Start => ("open".to_string(), DIM),
            u => (u.line(), TEXT),
        };
        c.label(
            opens,
            CANVAS.x + 380.0,
            UNLOCK_Y + 4.0,
            16.0,
            ink,
            Align::Right,
        );
    }

    /// A card's stats page: its name, about, numbers, death sound and flags, as the game will read them.
    pub(super) fn draw_stats(&self, c: &mut Canvas) {
        if self.is_player_card() {
            return self.draw_player_stats(c);
        }
        c.rect(CANVAS.x, CANVAS.y, CANVAS.w, CANVAS.h, PANEL);
        let text = self.sprite.card.as_deref().unwrap_or("");
        let x = CANVAS.x + 20.0;
        let f = match last_harvest_game::card_fields(text) {
            Ok(f) => f,
            Err(e) => {
                c.label(
                    "This card's text doesn't read:",
                    x,
                    CANVAS.y + 20.0,
                    20.0,
                    HOT,
                    Align::Left,
                );
                c.label(e, x, CANVAS.y + 52.0, 16.0, TEXT, Align::Left);
                return;
            }
        };
        let replaces = self
            .mix
            .as_ref()
            .and_then(|m| m.as_ref().ok())
            .filter(|m| m.replaced.contains(&f.id))
            .map(|_| "  replaces the game's own");
        c.label(
            format!("Enemy card [{}]{}", f.id, replaces.unwrap_or("")),
            x,
            CANVAS.y + 8.0,
            17.0,
            if replaces.is_some() { HOT } else { DIM },
            Align::Left,
        );
        self.draw_lines(c);
        for (i, ((_, v), (label, _))) in f.numbers.iter().zip(STAT_ROWS).enumerate() {
            let y = STAT_TOP + i as f32 * STAT_ROW;
            c.label(label, x, y + 1.0, 16.0, DIM, Align::Left);
            c.label(
                format!("{}", (v * 1000.0).round() / 1000.0),
                CANVAS.x + 380.0,
                y + 1.0,
                16.0,
                TEXT,
                Align::Right,
            );
        }
        let y = STAT_TOP + STAT_ROWS.len() as f32 * STAT_ROW;
        c.label("Shot", x, y + 1.0, 16.0, DIM, Align::Left);
        c.label(
            f.shot.clone(),
            CANVAS.x + 380.0,
            y + 1.0,
            16.0,
            TEXT,
            Align::Right,
        );
        let y = y + STAT_ROW;
        c.label("Death sound", x, y + 1.0, 16.0, DIM, Align::Left);
        let own = self
            .own_sound
            .as_deref()
            .filter(|file| file.starts_with(&format!("{}.", f.sound)));
        c.label(
            own.unwrap_or(&f.sound),
            CANVAS.x + 380.0,
            y + 1.0,
            16.0,
            if own.is_some() { HOT } else { TEXT },
            Align::Right,
        );
        let y = y + STAT_ROW;
        c.label("Blood", x, y + 1.0, 16.0, DIM, Align::Left);
        match f.blood {
            Some([r, g, b]) => {
                c.rect(
                    CANVAS.x + 290.0,
                    y + 1.0,
                    14.0,
                    14.0,
                    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0],
                );
                c.label(
                    format!("{r:02X}{g:02X}{b:02X}"),
                    CANVAS.x + 380.0,
                    y + 1.0,
                    16.0,
                    HOT,
                    Align::Right,
                );
            }
            None => c.label(
                "the game's",
                CANVAS.x + 380.0,
                y + 1.0,
                16.0,
                TEXT,
                Align::Right,
            ),
        }
        self.draw_mix(c, &f.id);
        c.label(
            "Shift steps ten times as far.  T: back to the pixels",
            x,
            CANVAS.y + CANVAS.h - 22.0,
            13.0,
            DIM,
            Align::Left,
        );
    }

    /// The share of each kind among a night's spawns from dusk to dawn, stacked, with this card's in `HOT`, and a
    /// legend giving each kind's share over the night and flagging any that never come.
    pub(super) fn draw_mix(&self, c: &mut Canvas, mine: &str) {
        let m = MIX;
        c.label(
            "Spawn mix through the night",
            m.x,
            m.y - 4.0,
            15.0,
            DIM,
            Align::Left,
        );
        let (plot_y, plot_h) = (m.y + 18.0, m.h - 36.0);
        c.rect(m.x, plot_y, m.w, plot_h, [0.12, 0.12, 0.14, 1.0]);
        let mix = match &self.mix {
            Some(Ok(mix)) => mix,
            Some(Err(e)) => {
                return c.label(e.clone(), m.x + 8.0, plot_y + 8.0, 14.0, HOT, Align::Left);
            }
            None => return,
        };
        let color = |i: usize| {
            if mix.kinds[i].0 == mine {
                HOT
            } else {
                MIX_COLORS[i % MIX_COLORS.len()]
            }
        };
        let col = m.w / mix.shares.len() as f32;
        for (s, shares) in mix.shares.iter().enumerate() {
            let mut y = plot_y + plot_h;
            for (i, share) in shares.iter().enumerate() {
                let h = share * plot_h;
                if h > 0.0 {
                    c.rect(m.x + s as f32 * col, y - h, col + 0.5, h, color(i));
                }
                y -= h;
            }
        }
        let night = last_harvest_game::night_minutes();
        for minute in [0.0, night / 2.0, night] {
            let align = if minute == 0.0 {
                Align::Left
            } else if minute == night {
                Align::Right
            } else {
                Align::Center
            };
            c.label(
                format!("{minute} min"),
                m.x + minute / night * m.w,
                plot_y + plot_h + 2.0,
                13.0,
                DIM,
                align,
            );
        }
        let lx = m.x + m.w + 12.0;
        let pitch = ((CANVAS.y + CANVAS.h - m.y) / mix.kinds.len() as f32).min(18.0);
        for (i, (id, name)) in mix.kinds.iter().enumerate() {
            let y = m.y + i as f32 * pitch;
            let total = mix.shares.iter().map(|s| s[i]).sum::<f32>() / mix.shares.len() as f32;
            c.rect(lx, y + 3.0, 10.0, 10.0, color(i));
            let label: String = name.chars().take(13).collect();
            c.label(
                label,
                lx + 14.0,
                y,
                14.0,
                if id == mine { HOT } else { TEXT },
                Align::Left,
            );
            let (share, ink) = if total <= 0.0 {
                ("never".to_string(), [1.0, 0.45, 0.4, 1.0])
            } else {
                (format!("{:.0}%", total * 100.0), DIM)
            };
            c.label(
                share,
                CANVAS.x + CANVAS.w - 12.0,
                y,
                14.0,
                ink,
                Align::Right,
            );
        }
    }
}

/// Frames in a card's figure: each facing's first walking frame, then its flash, hurt and dead frames.
pub(super) const FIGURE_FRAMES: usize = 12;

fn blank(f: &Frame) -> bool {
    f.px.iter().all(|p| p[3] < 128)
}

/// A still frame for `row` (flash, hurt or dead) drawn from a standing frame, as the game draws a blank one.
fn derive(row: usize, stand: &Frame) -> Frame {
    let paint = if row == 3 {
        last_harvest_game::flash_pixel
    } else {
        last_harvest_game::hurt_pixel
    };
    Frame {
        w: stand.w,
        h: stand.h,
        px: stand.px.iter().map(|&p| paint(p)).collect(),
    }
}

impl Editor {
    /// Reads the open card's parts as saved, or none when a card isn't open.
    pub(super) fn load_card_parts(&mut self) {
        let names = sprite::card_part(&self.sprite.name)
            .and_then(|(id, _)| sprite::card_names_of(sprite::card_kind(&self.sprite.name)?, &id));
        let parts = names.and_then(|names| {
            names
                .iter()
                .map(|n| self.store.load(n).map(|s| (s.frames, s.top)))
                .collect::<Option<Vec<_>>>()
        });
        (self.card_parts, self.card_tops) = parts.unwrap_or_default().into_iter().unzip();
    }

    /// The open card's parts, with the open part's unsaved frames.
    fn card_rows(&self) -> Option<Vec<Vec<Frame>>> {
        let (_, row) = sprite::card_part(&self.sprite.name)?;
        let mut rows = self.card_parts.clone();
        *rows.get_mut(row)? = self.sprite.frames.clone();
        Some(rows)
    }

    /// The card's figure for the previews, `FIGURE_FRAMES` long, with blank still frames drawn as the game draws
    /// them, and whether it has dead frames of its own.
    pub(super) fn figure_frames(&self) -> Option<(Vec<Frame>, bool)> {
        let rows = self.card_rows()?;
        let stand: Vec<Frame> = rows[..3]
            .iter()
            .map(|r| r.first().cloned())
            .collect::<Option<_>>()?;
        let mut out = stand.clone();
        for (row, frames) in rows.iter().enumerate().take(sprite::CARD_ATTACK).skip(3) {
            for (facing, s) in stand.iter().enumerate() {
                let f = frames
                    .get(facing)
                    .filter(|f| !blank(f) && (f.w, f.h) == (s.w, s.h))
                    .cloned();
                out.push(f.unwrap_or_else(|| derive(row, s)));
            }
        }
        let dead = rows[5].iter().any(|f| !blank(f));
        Some((out, dead))
    }

    /// The row of the open card part when it is a still one: flash, hurt or dead.
    pub(super) fn still_row(&self) -> Option<usize> {
        sprite::card_part(&self.sprite.name)
            .map(|(_, row)| row)
            .filter(|r| (3..sprite::CARD_ATTACK).contains(r))
    }

    /// The row a game sprite's name gives it when it is a figure's flash, hurt or dead frames beside walking
    /// ones, such as `SKINNY_DEAD` beside `SKINNY_FRONT`.
    pub(super) fn built_in_still(&self) -> Option<usize> {
        let (prefix, part) = self.sprite.name.rsplit_once('_')?;
        let row = ["FLASH", "HURT", "DEAD"].iter().position(|p| *p == part)? + 3;
        let walks = ["FRONT", "SIDE", "BACK"].iter().all(|w| {
            self.names
                .iter()
                .any(|(n, _)| *n == format!("{prefix}_{w}"))
        });
        (!self.is_card() && walks).then_some(row)
    }

    /// Each facing's first walking frame, for drawing the open still sprite from.
    fn stand_frames(&self) -> Option<Vec<Frame>> {
        if self.is_card() {
            return self.card_rows()?[..3]
                .iter()
                .map(|r| r.first().cloned())
                .collect();
        }
        let (prefix, _) = self.sprite.name.rsplit_once('_')?;
        // Drawn at this sprite's detail, whatever the walk's is, so a still keeps the figure's size.
        let at_mine = |s: Sprite| {
            s.frames
                .first()
                .map(|f| f.redetailed(s.detail, self.sprite.detail))
        };
        ["FRONT", "SIDE", "BACK"]
            .iter()
            .map(|w| at_mine(self.store.load(&format!("{prefix}_{w}"))?))
            .collect()
    }

    /// Whether the open part is a card's dead frames, which the previews show lying down.
    pub fn dead_part(&self) -> bool {
        self.still_row() == Some(5)
    }

    /// The figure to lay down in the previews while dead frames are open, a card's or the game's, showing the
    /// frame being edited the way the game tips a corpse over.
    pub fn lying_figure(&self) -> Option<last_harvest_game::Figure> {
        let i = self.frame;
        if self.dead_part() {
            let mut f = self.figure()?;
            match &mut f.dead {
                Some(d) => *d = [d[i.min(2)]; 3],
                None => f.hurt = [f.hurt[i.min(2)]; 3],
            }
            return Some(f);
        }
        let a = *self
            .live
            .get(i)
            .filter(|_| self.built_in_still() == Some(5) && i < self.sprite.frames.len())?;
        Some(last_harvest_game::Figure {
            stand: [a; 3],
            flash: [a; 3],
            hurt: [a; 3],
            dead: Some([a; 3]),
            gibs: 0,
            blood: None,
        })
    }

    /// Draws the open still sprite's frames, one per facing, as the game draws a card's blank ones, to edit from.
    pub(super) fn generate_part(&mut self) {
        let Some(row) = self.still_row().or_else(|| self.built_in_still()) else {
            return;
        };
        let Some(stand) = self.stand_frames() else {
            return self
                .say("Generate draws from each facing's first walking frame, and one is missing");
        };
        self.remember();
        self.sprite.frames = stand.iter().map(|s| derive(row, s)).collect();
        self.frame = self.frame.min(self.sprite.frames.len() - 1);
        self.say("Drew each facing from its first walking frame; edit them, or Undo to go back");
    }

    /// Blanks the open still part, so the game draws it from the walk.
    pub(super) fn clear_part(&mut self) {
        if self.still_row().is_none() {
            return;
        }
        self.remember();
        for f in &mut self.sprite.frames {
            *f = Frame::blank(f.w, f.h);
        }
        self.say("Cleared: the game draws these from each facing's first walking frame");
    }
}

impl Editor {
    /// The player cards' ids, sorted, for a powerup to be one player's own.
    pub(super) fn player_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .names
            .iter()
            .filter(|(n, _)| sprite::card_kind(n) == Some(sprite::CardKind::Player))
            .filter_map(|(n, _)| sprite::card_part(n))
            .filter(|(_, row)| *row == 0)
            .map(|(id, _)| id)
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Every weapon a player card can start with, by id, with a label short enough for a toggle: its id,
    /// capitalized. A mod's own `powerups.txt` lists its new weapons too.
    pub(super) fn weapon_labels(&self) -> Vec<(String, String)> {
        let mine = sprite::card_part(&self.sprite.name)
            .map(|(id, _)| id)
            .unwrap_or_default();
        let ids: Vec<String> = match self.store.read_table("powerups.txt") {
            Some(text) => {
                let t = crate::table::Table::new("powerups.txt", &text);
                let theirs = |s: &String| {
                    t.entries(s)
                        .iter()
                        .any(|e| e.key == "player" && e.value != mine)
                };
                t.sections()
                    .into_iter()
                    .filter(|s| super::weapons::is_weapon(&t, s) && !theirs(s))
                    .collect()
            }
            None => last_harvest_game::weapons()
                .into_iter()
                .map(|(id, _)| id)
                .collect(),
        };
        ids.into_iter()
            .map(|id| (id.clone(), id[..1].to_ascii_uppercase() + &id[1..]))
            .collect()
    }
}
