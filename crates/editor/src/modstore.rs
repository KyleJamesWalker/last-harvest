//! The mod editor's store: the rules for a player's own cards, props, maps, data files, sounds and changes to the
//! game's sprites, over whatever a build keeps them in.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use last_harvest_pack::browser::{
    MAP_KEY, PACK_MANIFEST_KEY, PACK_NAME_KEY, PACK_PART_KEY, PROP_KEY, TABLE_KEY, card_key,
    is_editor_key,
};
use last_harvest_sound::Pcm;

use crate::history::Commit;
use crate::sprite::{self, CardKind, Sprite};
use crate::store::own::Keyed;
use crate::store::{Store, cards, own, props};

/// File names with their bytes.
pub type Files = Vec<(String, Vec<u8>)>;

/// Keeps a player's work: text by key as `Keyed` says, and the sounds beside it.
pub trait Keep: Keyed {
    /// Keeps a file of the sound pages: `take/<id>.flac` and `.txt`, `recipe/<name>` or `sound/<file>`.
    fn put_kit(&self, key: &str, bytes: &[u8]) -> Result<(), String>;
    fn drop_kit(&self, key: &str) -> Result<(), String>;
    /// Keeps the enemy card `id`'s own death sound.
    fn put_sound(&self, id: &str, file: &str, bytes: &[u8]) -> Result<(), String>;
    fn drop_sound(&self, id: &str) -> Result<(), String>;
    /// Drops every card's sound and every file of the sound pages.
    fn clear_sounds(&self) -> Result<(), String>;
    /// Whether something given to it is still being written.
    fn writing(&self) -> bool {
        false
    }
    /// Whether the last write of `key`, or of any key under one that ends in `/`, failed.
    fn unkept(&self, _key: &str) -> bool {
        false
    }
    /// `pcm` as Ogg, or none when it comes later through `Store::swap_ogg` with the same `save`.
    fn ogg(&self, name: &str, pcm: &Pcm, save: u32) -> Result<Option<Vec<u8>>, String>;
}

/// The sounds a `Keep` held when it was opened.
#[derive(Default)]
pub struct Kept {
    /// Enemy cards' own death sounds by id, as file name and bytes.
    pub sounds: HashMap<String, (String, Vec<u8>)>,
    /// The sound pages' files by their keys.
    pub kit: BTreeMap<String, Vec<u8>>,
}

pub struct ModStore<K> {
    keep: K,
    sounds: RefCell<HashMap<String, (String, Vec<u8>)>>,
    kit: RefCell<BTreeMap<String, Vec<u8>>>,
    /// The sound files of the installed game data.
    games: Files,
    /// How many sounds have been saved, and each one's latest save, so an Ogg of an older save is dropped.
    saves: RefCell<(u32, HashMap<String, u32>)>,
}

fn stem(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |(s, _)| s)
}

/// The kind and id of the card the part `name` belongs to.
fn card_of(name: &str) -> Option<(CardKind, String)> {
    Some((sprite::card_kind(name)?, sprite::card_id(name)?))
}

impl<K: Keep> ModStore<K> {
    /// `games` holds the game data's sounds, which play but can't be edited.
    pub fn new(keep: K, kept: Kept, games: Files) -> Self {
        Self {
            keep,
            sounds: RefCell::new(kept.sounds),
            kit: RefCell::new(kept.kit),
            games,
            saves: RefCell::default(),
        }
    }

    fn get(&self, kind: CardKind, id: &str) -> Option<Vec<u8>> {
        cards::from_text(&self.keep.get(&card_key(kind, id))?)
    }

    fn put(&self, kind: CardKind, id: &str, bytes: &[u8]) -> Result<(), String> {
        self.keep.set(&card_key(kind, id), &cards::to_text(bytes))
    }

    fn ids(&self, kind: CardKind) -> Vec<String> {
        self.keyed(&card_key(kind, ""))
    }

    /// The ids kept under keys starting `prefix`, sorted.
    fn keyed(&self, prefix: &str) -> Vec<String> {
        let mut ids: Vec<String> = self
            .keep
            .keys()
            .iter()
            .filter_map(|k| k.strip_prefix(prefix).map(str::to_string))
            .collect();
        ids.sort();
        ids
    }

    /// Keeps a data file the mod changes; one the same as the game's own is dropped, so Export leaves it out.
    fn put_table(&self, file: &str, text: &str) -> Result<(), String> {
        let key = format!("{TABLE_KEY}{file}");
        if last_harvest_game::farm_of_file(file).is_none()
            && last_harvest_game::built_in_table(file) == Some(text)
        {
            return self.keep.remove(&key);
        }
        self.keep.set(&key, text)
    }

    /// Keeps a sound file from a pack in place of the one of its name, `beside` the others it came with.
    fn put_sound_file(
        &self,
        file: &str,
        bytes: &[u8],
        beside: &[(String, Vec<u8>)],
    ) -> Result<(), String> {
        let (name, ext) = file.rsplit_once('.').unwrap_or((file, ""));
        if !last_harvest_sound::valid_id(name) {
            return Err("a sound's name is lowercase letters, digits, - and _".into());
        }
        let key = format!("sound/{file}");
        if self.kit_get(&key).is_some_and(|kept| kept == bytes) {
            return Ok(());
        }
        self.kit_put(&key, bytes)?;
        self.saves.borrow_mut().1.remove(name);
        self.kit_drop(&format!("recipe/{name}"))?;
        let other = format!("{name}.{}", if ext == "ogg" { "wav" } else { "ogg" });
        if beside.iter().any(|(f, _)| *f == other) {
            return Ok(());
        }
        self.kit_drop(&format!("sound/{other}"))
    }

    fn kit_put(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        self.keep.put_kit(key, bytes)?;
        self.kit
            .borrow_mut()
            .insert(key.to_string(), bytes.to_vec());
        Ok(())
    }

    fn kit_drop(&self, key: &str) -> Result<(), String> {
        if self.kit.borrow().contains_key(key) {
            self.keep.drop_kit(key)?;
            self.kit.borrow_mut().remove(key);
        }
        Ok(())
    }

    fn kit_get(&self, key: &str) -> Option<Vec<u8>> {
        self.kit.borrow().get(key).cloned()
    }

    /// The names after `prefix` among the kit's keys, with `suffix` cut off.
    fn kit_names(&self, prefix: &str, suffix: &str) -> Vec<String> {
        self.kit
            .borrow()
            .keys()
            .filter_map(|key| key.strip_prefix(prefix)?.strip_suffix(suffix))
            .map(str::to_string)
            .collect()
    }
}

impl<K: Keep> Store for ModStore<K> {
    fn writing(&self) -> bool {
        self.keep.writing()
    }

    fn unkept(&self, key: &str) -> bool {
        self.keep.unkept(key)
    }

    fn names(&self) -> Vec<(String, bool)> {
        let mut names: Vec<(String, bool)> = [CardKind::Enemy, CardKind::Player]
            .into_iter()
            .flat_map(|k| cards::listing(k, self.ids(k)))
            .collect();
        names.extend(
            self.keyed(PROP_KEY)
                .iter()
                .map(|id| (props::name(id), true)),
        );
        names.extend(own::names(&self.keep));
        names
    }

    fn read(&self, name: &str, file: &str) -> Option<Vec<u8>> {
        if own::frames(name).is_some() {
            return own::read(&self.keep, name, file);
        }
        if let Some(id) = props::id(name) {
            return props::file(&self.prop_bytes(&id)?, file);
        }
        let (kind, id) = card_of(name)?;
        cards::file(&self.get(kind, &id)?, name, file)
    }

    fn load(&self, name: &str) -> Option<Sprite> {
        match own::frames(name) {
            Some(_) => own::load(&self.keep, name),
            None => Sprite::load_from(name, |file| self.read(name, file)),
        }
    }

    fn save(&self, sprite: &Sprite) -> Result<(), String> {
        if own::frames(&sprite.name).is_some() {
            return own::save(&self.keep, sprite);
        }
        if let Some(id) = props::id(&sprite.name) {
            return self.put_prop(&id, &props::from_sprite(sprite)?);
        }
        let (kind, id) =
            card_of(&sprite.name).ok_or("the mod editor keeps cards, props and maps only")?;
        let bytes = cards::with_part(self.get(kind, &id).as_deref(), sprite)?;
        self.put(kind, &id, &bytes)
    }

    fn stand(&self, name: &str) -> Option<String> {
        if own::frames(name).is_some() {
            return own::stand(&self.keep, name);
        }
        match props::id(name) {
            Some(id) => props::stand(&self.prop_bytes(&id)?),
            None => Some("figure".into()),
        }
    }

    fn save_stand(&self, name: &str, how: &str) -> Result<(), String> {
        if own::frames(name).is_some() {
            return own::save_stand(&self.keep, name, how);
        }
        let Some(id) = props::id(name) else {
            return Ok(());
        };
        let bytes = self.prop_bytes(&id).ok_or("save the prop first")?;
        self.put_prop(&id, &props::with_stand(&bytes, how)?)
    }

    fn prop_bytes(&self, id: &str) -> Option<Vec<u8>> {
        cards::from_text(&self.keep.get(&format!("{PROP_KEY}{id}"))?)
    }

    fn put_prop(&self, id: &str, bytes: &[u8]) -> Result<(), String> {
        last_harvest_pack::prop::read(id, bytes)?;
        self.keep
            .set(&format!("{PROP_KEY}{id}"), &cards::to_text(bytes))
    }

    fn history(&self, _name: &str) -> Option<(Vec<Commit>, bool)> {
        None
    }

    fn version(&self, _id: &str, _name: &str, _file: &str) -> Option<Vec<u8>> {
        None
    }

    /// A card's own death sound comes out of its PNG and is kept beside it.
    fn import_card(&self, file: &str, bytes: &[u8]) -> Result<String, String> {
        use last_harvest_pack::card;
        let (kind, id) = cards::identify(file, bytes)?;
        let names = sprite::card_names_of(kind, &id).ok_or_else(|| {
            format!("its id [{id}] needs to be letters, digits and _ to open here")
        })?;
        self.put(kind, &id, &card::with_sound(bytes, None)?)?;
        if let Some((ext, sound)) = card::sound(bytes)
            .ok()
            .flatten()
            .filter(|_| kind == CardKind::Enemy)
        {
            self.set_card_sound(&id, &format!("kill-{id}.{ext}"), sound)?;
        }
        Ok(names[0].clone())
    }

    fn card_bytes(&self, name: &str) -> Option<Vec<u8>> {
        let (kind, id) = card_of(name)?;
        self.get(kind, &id)
    }

    fn all_cards(&self) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        for kind in [CardKind::Enemy, CardKind::Player] {
            let mut ids = self.ids(kind);
            ids.sort();
            out.extend(ids.into_iter().filter_map(|id| {
                Some((format!("{id}{}", kind.extension()), self.get(kind, &id)?))
            }));
        }
        out
    }

    fn card_sound(&self, id: &str) -> Option<(String, Vec<u8>)> {
        self.sounds.borrow().get(id).cloned()
    }

    fn set_card_sound(&self, id: &str, file: &str, bytes: &[u8]) -> Result<(), String> {
        self.keep.put_sound(id, file, bytes)?;
        self.sounds
            .borrow_mut()
            .insert(id.to_string(), (file.to_string(), bytes.to_vec()));
        Ok(())
    }

    fn remove_card_sound(&self, id: &str) -> Result<(), String> {
        self.keep.drop_sound(id)?;
        self.sounds.borrow_mut().remove(id);
        Ok(())
    }

    fn sound_groups(&self) -> Vec<String> {
        let sounds = self.sounds.borrow();
        let kit = self.kit_names("sound/", "");
        crate::store::sound_groups(
            self.games
                .iter()
                .map(|(n, _)| n)
                .chain(sounds.values().map(|(file, _)| file))
                .chain(&kit),
        )
    }

    /// Every card's own death sound, then every sound made on the sound pages, for Export all.
    fn all_sounds(&self) -> Vec<(String, Vec<u8>)> {
        let mut ids = self.ids(CardKind::Enemy);
        ids.sort();
        let mut out: Vec<(String, Vec<u8>)> =
            ids.iter().filter_map(|id| self.card_sound(id)).collect();
        let cards: Vec<String> = out.iter().map(|(f, _)| stem(f).to_string()).collect();
        for file in self.kit_names("sound/", "") {
            if !cards.iter().any(|c| c == stem(&file))
                && let Some(bytes) = self.kit_get(&format!("sound/{file}"))
            {
                out.push((file, bytes));
            }
        }
        out
    }

    fn sound_files(&self) -> Vec<String> {
        let mut out = self.kit_names("sound/", "");
        let own: Vec<String> = out.iter().map(|f| stem(f).to_string()).collect();
        let games = self.games.iter().map(|(n, _)| n);
        out.extend(games.filter(|n| !own.iter().any(|o| o == stem(n))).cloned());
        out.sort();
        out
    }

    fn read_sound(&self, file: &str) -> Option<Vec<u8>> {
        self.kit_get(&format!("sound/{file}")).or_else(|| {
            let (_, bytes) = self.games.iter().find(|(n, _)| n == file)?;
            Some(bytes.clone())
        })
    }

    fn pack_name(&self) -> String {
        self.keep.get(PACK_NAME_KEY).unwrap_or_default()
    }

    fn keep_pack_name(&self, name: &str) -> Result<(), String> {
        if name.trim().is_empty() {
            self.keep.remove(PACK_NAME_KEY)
        } else {
            self.keep.set(PACK_NAME_KEY, name)
        }
    }

    fn pack_manifest(&self) -> Option<String> {
        self.keep.get(PACK_MANIFEST_KEY)
    }

    fn keep_pack_manifest(&self, text: &str) -> Result<(), String> {
        self.keep.set(PACK_MANIFEST_KEY, text)
    }

    fn pack_part(&self, file: &str) -> Option<String> {
        self.keep.get(&format!("{PACK_PART_KEY}{file}"))
    }

    fn keep_pack_part(&self, file: &str, text: Option<&str>) -> Result<(), String> {
        let key = format!("{PACK_PART_KEY}{file}");
        match text {
            Some(t) => self.keep.set(&key, t),
            None => self.keep.remove(&key),
        }
    }

    fn import_sounds(&self, files: &[(String, Vec<u8>)]) -> Vec<Result<(), String>> {
        let ids = self.ids(CardKind::Enemy);
        let mut given: Vec<&str> = Vec::new();
        let mut take = |file: &str, bytes: &[u8]| {
            let (name, ext) = file.rsplit_once('.').unwrap_or((file, ""));
            if !matches!(ext, "ogg" | "wav")
                || last_harvest_pack::card::sound_kind(bytes) != Some(ext)
            {
                return Err("it isn't the Ogg or WAV its name says".into());
            }
            if self.games.iter().any(|(_, own)| own == bytes) {
                return Err("it's the game's own sound".into());
            }
            let card = name.strip_prefix("kill-");
            match card.and_then(|id| ids.iter().find(|i| *i == id)) {
                Some(id) if given.contains(&id.as_str()) => {
                    Err(format!("the card {id} has one death sound"))
                }
                Some(id) => {
                    self.set_card_sound(id, file, bytes)?;
                    given.push(id);
                    Ok(())
                }
                None => self.put_sound_file(file, bytes, files),
            }
        };
        files.iter().map(|(f, b)| take(f, b)).collect()
    }

    fn plays_only(&self, name: &str) -> bool {
        let kit = self.kit.borrow();
        let kept = kit.contains_key(&format!("recipe/{name}"))
            || kit
                .keys()
                .filter_map(|k| k.strip_prefix("sound/"))
                .any(|f| stem(f) == name);
        !kept && self.games.iter().any(|(f, _)| stem(f) == name)
    }

    fn save_sound(&self, name: &str, recipe: &str, pcm: &Pcm) -> Result<String, String> {
        if !last_harvest_sound::valid_id(name) {
            return Err("a sound's name is lowercase letters, digits, - and _".into());
        }
        let save = {
            let (n, latest) = &mut *self.saves.borrow_mut();
            *n += 1;
            latest.insert(name.to_string(), *n);
            *n
        };
        let (made, old) = match self.keep.ogg(name, pcm, save)? {
            Some(ogg) => {
                self.kit_put(&format!("sound/{name}.ogg"), &ogg)?;
                ("ogg", "wav")
            }
            None => {
                let wav = last_harvest_sound::wav(pcm);
                self.kit_put(&format!("sound/{name}.wav"), &wav)?;
                ("wav", "ogg")
            }
        };
        self.kit_drop(&format!("sound/{name}.{old}"))?;
        self.kit_put(&format!("recipe/{name}"), recipe.as_bytes())?;
        Ok(format!("{name}.{made}"))
    }

    fn swap_ogg(&self, name: &str, save: u32, ogg: &[u8]) -> bool {
        let wav = format!("sound/{name}.wav");
        let latest = self.saves.borrow().1.get(name) == Some(&save);
        latest
            && self.kit_get(&wav).is_some()
            && self.kit_put(&format!("sound/{name}.ogg"), ogg).is_ok()
            && self.kit_drop(&wav).is_ok()
    }

    fn delete_sound(&self, name: &str) -> Result<(), String> {
        let keys = [
            format!("sound/{name}.wav"),
            format!("sound/{name}.ogg"),
            format!("recipe/{name}"),
        ];
        if keys.iter().all(|k| self.kit_get(k).is_none()) {
            return Err("it's the game's own sound".into());
        }
        keys.iter().try_for_each(|k| self.kit_drop(k))
    }

    fn recipe_names(&self) -> Vec<String> {
        self.kit_names("recipe/", "")
    }

    fn recipe(&self, name: &str) -> Option<String> {
        self.kit_get(&format!("recipe/{name}"))
            .and_then(|b| String::from_utf8(b).ok())
    }

    fn take_ids(&self) -> Vec<String> {
        self.kit_names("take/", ".flac")
    }

    fn read_take(&self, id: &str) -> Option<Vec<u8>> {
        self.kit_get(&format!("take/{id}.flac"))
    }

    fn take_meta(&self, id: &str) -> Option<String> {
        self.kit_get(&format!("take/{id}.txt"))
            .and_then(|b| String::from_utf8(b).ok())
    }

    fn save_take(&self, id: &str, flac: Option<&[u8]>, meta: &str) -> Result<(), String> {
        if !last_harvest_sound::valid_id(id) {
            return Err("a take's name is lowercase letters, digits, - and _".into());
        }
        match flac {
            Some(bytes) => self.kit_put(&format!("take/{id}.flac"), bytes)?,
            None if self.read_take(id).is_none() => return Err(format!("there's no take {id}")),
            None => {}
        }
        self.kit_put(&format!("take/{id}.txt"), meta.as_bytes())
    }

    fn delete_take(&self, id: &str) -> Result<(), String> {
        self.kit_drop(&format!("take/{id}.flac"))?;
        self.kit_drop(&format!("take/{id}.txt"))
    }

    fn delete_card(&self, name: &str) -> Result<(), String> {
        let (kind, id) = card_of(name).ok_or("not a card")?;
        self.keep.remove(&card_key(kind, &id))?;
        if kind == CardKind::Enemy {
            self.remove_card_sound(&id)?;
        }
        Ok(())
    }

    fn clear_all(&self) -> Result<(), String> {
        for key in self.keep.keys().iter().filter(|k| is_editor_key(k)) {
            self.keep.remove(key)?;
        }
        self.keep.clear_sounds()?;
        self.sounds.borrow_mut().clear();
        self.kit.borrow_mut().clear();
        Ok(())
    }

    fn sprite_files(&self) -> Vec<(String, Vec<u8>)> {
        own::files(&self.keep)
    }

    fn import_sprites(&self, files: &[(String, Vec<u8>)]) -> Result<Vec<String>, String> {
        own::import(&self.keep, files)
    }

    fn delete_change(&self, name: &str) -> Result<(), String> {
        own::delete(&self.keep, name)
    }

    fn delete_prop(&self, id: &str) -> Result<(), String> {
        self.keep.remove(&format!("{PROP_KEY}{id}"))
    }

    fn delete_map(&self, id: &str) -> Result<(), String> {
        self.keep.remove(&format!("{MAP_KEY}{id}"))
    }

    fn map_ids(&self) -> Vec<String> {
        self.keyed(MAP_KEY)
    }

    fn farm_ids(&self) -> Vec<String> {
        let files = self.keyed(&format!("{TABLE_KEY}{}", last_harvest_game::FARM_DIR));
        crate::store::farm_ids(
            files
                .into_iter()
                .map(|f| format!("{}{f}", last_harvest_game::FARM_DIR)),
        )
    }

    fn delete_table(&self, file: &str) -> Result<(), String> {
        if last_harvest_game::farm_of_file(file).is_none() {
            return Err(format!("{file} isn't a farm's"));
        }
        self.keep.remove(&format!("{TABLE_KEY}{file}"))
    }

    fn read_map(&self, id: &str) -> Option<String> {
        self.keep.get(&format!("{MAP_KEY}{id}"))
    }

    fn save_map(&self, id: &str, text: &str) -> Result<(), String> {
        self.keep.set(&format!("{MAP_KEY}{id}"), text)
    }

    fn read_table(&self, file: &str) -> Option<String> {
        if last_harvest_game::farm_of_file(file).is_some() {
            return self.keep.get(&format!("{TABLE_KEY}{file}"));
        }
        let built_in = last_harvest_game::built_in_table(file)?;
        Some(
            self.keep
                .get(&format!("{TABLE_KEY}{file}"))
                .unwrap_or_else(|| built_in.to_string()),
        )
    }

    fn save_table(&self, file: &str, text: &str) -> Result<(), String> {
        last_harvest_game::check_table(file, text)?;
        last_harvest_game::check_effect_names_beside(file, text, |f| self.read_table(f))?;
        self.put_table(file, text)
    }

    fn save_tables(&self, files: &[(String, String)]) -> Vec<Result<(), String>> {
        let mut checked: Vec<Result<(), String>> = files
            .iter()
            .map(|(file, text)| last_harvest_game::check_table(file, text))
            .collect();
        // One left out changes what the rest are read beside.
        loop {
            let beside = |f: &str| {
                let brought = files.iter().zip(&checked);
                let text = brought
                    .filter(|(_, c)| c.is_ok())
                    .find(|((n, _), _)| n == f);
                text.map(|((_, t), _)| t.clone())
                    .or_else(|| self.read_table(f))
            };
            let bad = files
                .iter()
                .zip(&checked)
                .enumerate()
                .find_map(|(i, (f, c))| {
                    c.as_ref().ok()?;
                    let e =
                        last_harvest_game::check_effect_names_beside(&f.0, &f.1, beside).err()?;
                    Some((i, e))
                });
            let Some((i, e)) = bad else { break };
            checked[i] = Err(e);
        }
        files
            .iter()
            .zip(checked)
            .map(|((file, text), c)| c.and_then(|()| self.put_table(file, text)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;
    use crate::editor::{Editor, Key};

    /// How a browser's writes are going, which it only knows later.
    #[derive(Default)]
    struct Writes {
        under_way: Cell<bool>,
        failed: RefCell<Vec<String>>,
    }

    /// Keeps text as the browser does, and hands an Ogg over later.
    #[derive(Default)]
    pub struct Mem(RefCell<BTreeMap<String, String>>, Rc<Writes>);

    impl Keyed for Mem {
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

    impl Keep for Mem {
        fn put_kit(&self, _: &str, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn drop_kit(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn put_sound(&self, _: &str, _: &str, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn drop_sound(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn clear_sounds(&self) -> Result<(), String> {
            Ok(())
        }
        fn writing(&self) -> bool {
            self.1.under_way.get()
        }
        fn unkept(&self, key: &str) -> bool {
            let failed = self.1.failed.borrow();
            failed
                .iter()
                .any(|k| k == key || key.ends_with('/') && k.starts_with(key))
        }
        fn ogg(&self, _: &str, _: &Pcm, _: u32) -> Result<Option<Vec<u8>>, String> {
            Ok(None)
        }
    }

    /// Data for a build without the art, installed once for every test in the process.
    fn plain_data() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        if !cfg!(feature = "tileset") {
            ONCE.call_once(|| drop(crate::modpack::install_data(None).unwrap()));
        }
    }

    #[test]
    fn a_save_is_told_of_once_written_and_a_page_whose_write_failed_stays_unsaved() {
        plain_data();
        let mem = Mem::default();
        let writes = mem.1.clone();
        let mut e = Editor::new(
            Box::new(ModStore::new(mem, Kept::default(), Files::new())),
            "",
        );
        e.set_modding();
        let shows = |e: &Editor, words: &str| {
            let mut c = last_harvest_game::Canvas::default();
            e.draw(&mut c);
            c.shapes.iter().any(|s| {
                matches!(s, last_harvest_game::Shape::Text { text, .. } if text.contains(words))
            })
        };
        let pages = [
            ("MAP_YARD", "last-harvest-map:yard"),
            ("PROP_POST", "last-harvest-prop:post"),
            ("BITER", "last-harvest-card:biter"),
        ];
        for (name, key) in pages {
            writes.under_way.set(true);
            e.key(Key::Char('n'));
            e.set_text(name);
            e.key(Key::Enter);
            e.key(Key::Save);
            e.tick(10.0);
            assert!(!e.unsaved(), "{name}: {:?}", e.said());
            assert!(e.title().contains(" *"), "{name}");
            assert!(shows(&e, "Saving...") && !shows(&e, "Saved"), "{name}");
            writes.under_way.set(false);
            e.tick(0.1);
            assert!(!e.title().contains(" *") && shows(&e, "Saved"), "{name}");

            writes.failed.borrow_mut().push(key.into());
            e.tick(0.1);
            assert!(e.unsaved() && e.title().contains(" *"), "{name}");
            writes.failed.borrow_mut().clear();
            e.key(Key::Save);
            e.tick(0.1);
            assert!(!e.unsaved(), "{name}: {:?}", e.said());
        }
        writes.failed.borrow_mut().push(pages[0].1.into());
        e.tick(0.1);
        assert!(!e.unsaved(), "another page's failure");
        e.key(Key::Char('/'));
        e.set_text("MAP_YARD");
        e.key(Key::Enter);
        e.tick(0.1);
        assert!(
            e.title().starts_with("MAP_YARD *"),
            "shown when it opens again"
        );
    }

    fn games() -> Files {
        vec![("caw.ogg".into(), b"the game's".to_vec())]
    }

    fn follows_the_rules(s: &dyn Store) {
        let pcm = Pcm::mono(8000, vec![0.2; 4000]);
        assert!(s.plays_only("caw") && !s.plays_only("mine"));
        assert!(s.delete_sound("caw").is_err());
        assert!(s.all_sounds().is_empty(), "a pack never holds the game's");
        let first = s.save_sound("caw", "take a", &pcm).unwrap();
        assert_ne!(s.read_sound(&first).unwrap(), b"the game's");
        assert!(!s.plays_only("caw") && s.recipe("caw").as_deref() == Some("take a"));
        s.save_sound("caw", "take a", &pcm).unwrap();
        assert!(!s.swap_ogg("caw", 1, b"old"), "saved over since");
        if first.ends_with(".wav") {
            assert!(s.swap_ogg("caw", 2, b"new"));
        }
        assert_eq!(s.all_sounds().len(), 1);
        assert_eq!(s.all_sounds()[0].0, "caw.ogg");
        s.delete_sound("caw").unwrap();
        assert!(s.plays_only("caw") && s.recipe_names().is_empty());

        assert!(s.save_take("a-001", None, "tags x").is_err());
        s.save_take("a-001", Some(b"flac"), "tags x").unwrap();
        s.save_take("a-001", None, "tags y").unwrap();
        assert_eq!(s.take_ids(), ["a-001"]);
        assert_eq!(s.take_meta("a-001").as_deref(), Some("tags y"));

        s.keep_pack_name("Old Yard").unwrap();
        s.save_map("Yard", "map").unwrap();
        s.save_map("yard", "other").unwrap();
        assert_eq!(s.map_ids(), ["Yard", "yard"]);
        s.set_card_sound("ghoul", "kill-ghoul.ogg", b"moan")
            .unwrap();
        assert_eq!(s.card_sound("ghoul").unwrap().0, "kill-ghoul.ogg");

        let own = last_harvest_game::built_in_table("tuning.txt").unwrap();
        let mine = format!("{own}\n# mine\n");
        s.save_table("tuning.txt", &mine).unwrap();
        assert_eq!(s.read_table("tuning.txt").as_deref(), Some(&mine[..]));
        s.save_table("tuning.txt", own).unwrap();
        assert_eq!(s.read_table("tuning.txt").as_deref(), Some(own));

        s.save_stand("HOUSE", "figure").unwrap();
        assert_eq!(s.sprite_files().len(), 1);
        assert!(
            s.load("HOUSE").unwrap().frames[0]
                .px
                .iter()
                .all(|p| p[3] == 0)
        );
        s.delete_change("HOUSE").unwrap();
        assert!(s.sprite_files().is_empty());
    }

    #[test]
    fn a_browser_and_a_disk_keep_work_by_the_same_rules() {
        plain_data();
        follows_the_rules(&ModStore::new(Mem::default(), Kept::default(), games()));
        let dir = std::env::temp_dir().join(format!("lh-modstore-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // A process another test starts holds the lock too, until it runs.
        let open = || {
            let mut tries = (0..200).map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(10));
                crate::disk::open(&dir, games())
            });
            let free =
                |r: &Result<_, String>| !r.as_ref().is_err_and(|e| e.contains("already open"));
            tries.find(free).unwrap().unwrap()
        };
        let store = open();
        follows_the_rules(&store);
        store
            .save_sound("own", "take a", &Pcm::mono(8000, vec![0.2; 4000]))
            .unwrap();
        assert!(
            crate::disk::open(&dir, games()).is_err_and(|e| e.contains("already open")),
            "two editors would save over each other"
        );
        drop(store);

        std::fs::write(dir.join("last-harvest-map%3a%59ard.part"), "torn").unwrap();
        let store = open();
        assert_eq!(store.pack_name(), "Old Yard");
        assert_eq!(store.map_ids(), ["Yard", "yard"]);
        assert_eq!(store.read_map("Yard").as_deref(), Some("map"));
        assert_eq!(store.card_sound("ghoul").unwrap().1, b"moan");
        assert_eq!(store.take_meta("a-001").as_deref(), Some("tags y"));
        assert_eq!(store.all_sounds()[0].0, "own.ogg");
        store.clear_all().unwrap();
        drop(store);
        let store = open();
        assert!(store.map_ids().is_empty() && store.take_ids().is_empty());
        assert!(store.all_sounds().is_empty() && store.card_sound("ghoul").is_none());
        drop(store);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
