//! Enemy cards kept in the browser's local storage, and their death sounds in IndexedDB, for the mod editor:
//! nothing leaves the page but what Export hands over.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use last_harvest_sound::Pcm;

use wasm_bindgen::JsValue;
use web_sys::Storage;

use sprite_editor::history::Commit;
use sprite_editor::sprite::{self, CardKind, Sprite};
use sprite_editor::store::{Store, cards, own, props};

use last_harvest_pack::browser::{MAP_KEY, PROP_KEY, TABLE_KEY};

thread_local! {
    /// The sound files of the game data the page installed, by name, with their bytes.
    static PAK_SOUNDS: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
    /// The sound pages' takes, recipes and sounds, by key: `take/<id>.flac` and `.txt`, `recipe/<name>` and
    /// `sound/<file>`. The page reads them from IndexedDB before the editor starts, and each change writes through.
    static KIT: RefCell<BTreeMap<String, Vec<u8>>> = const { RefCell::new(BTreeMap::new()) };
    /// How many saves the page has made, and each sound's latest, so an Ogg encoded from an older save is dropped.
    static SAVES: RefCell<(u32, HashMap<String, u32>)> = RefCell::default();
}

/// Notes the sound files of the game data the page installed, for the weapon page to offer their groups and the
/// sound pages to play and start from.
pub fn set_pak_sounds(sounds: Vec<(String, Vec<u8>)>) {
    PAK_SOUNDS.with(|s| *s.borrow_mut() = sounds);
}

fn kit_put(key: &str, bytes: &[u8]) {
    super::call(
        "putKit",
        &[key.into(), js_sys::Uint8Array::from(bytes).into()],
    );
    KIT.with(|k| k.borrow_mut().insert(key.to_string(), bytes.to_vec()));
}

fn kit_drop(key: &str) {
    if KIT.with(|k| k.borrow_mut().remove(key)).is_some() {
        super::call("dropKit", &[key.into()]);
    }
}

fn kit_get(key: &str) -> Option<Vec<u8>> {
    KIT.with(|k| k.borrow().get(key).cloned())
}

/// The names after `prefix` among the kit's keys, with `suffix` cut off.
fn kit_names(prefix: &str, suffix: &str) -> Vec<String> {
    KIT.with(|k| {
        k.borrow()
            .keys()
            .filter_map(|key| key.strip_prefix(prefix)?.strip_suffix(suffix))
            .map(str::to_string)
            .collect()
    })
}

/// Swaps the WAV a sound was kept as for the Ogg the page encoded from it in save number `save`; false when that
/// WAV has gone or been saved over since.
pub fn kit_ogg(name: &str, save: u32, ogg: &[u8]) -> bool {
    let wav = format!("sound/{name}.wav");
    let latest = SAVES.with(|s| s.borrow().1.get(name) == Some(&save));
    if !latest || kit_get(&wav).is_none() {
        return false;
    }
    kit_put(&format!("sound/{name}.ogg"), ogg);
    kit_drop(&wav);
    true
}

fn key(kind: CardKind, id: &str) -> String {
    last_harvest_pack::browser::card_key(kind, id)
}

pub struct LocalStore {
    storage: Storage,
    /// Enemy cards' own death sounds by id, as file name and bytes: the page reads them from IndexedDB before the
    /// editor starts, and each change writes through to it.
    sounds: RefCell<HashMap<String, (String, Vec<u8>)>>,
}

impl LocalStore {
    pub fn open() -> Result<Self, String> {
        let window = web_sys::window().ok_or("no window")?;
        let storage = window
            .local_storage()
            .ok()
            .flatten()
            .ok_or("this browser keeps no local storage")?;
        let kept = js_sys::Reflect::get(&window, &"lastHarvestSounds".into())
            .ok()
            .filter(js_sys::Array::is_array)
            .map(|v| js_sys::Array::from(&v));
        let field = |v: &JsValue, k: &str| js_sys::Reflect::get(v, &k.into()).ok();
        let sounds = kept
            .into_iter()
            .flat_map(|a: js_sys::Array| a.to_vec())
            .filter_map(|s| {
                Some((
                    field(&s, "id")?.as_string()?,
                    (
                        field(&s, "file")?.as_string()?,
                        js_sys::Uint8Array::new(&field(&s, "bytes")?).to_vec(),
                    ),
                ))
            })
            .collect();
        let kit = js_sys::Reflect::get(&window, &"lastHarvestKit".into())
            .ok()
            .filter(js_sys::Array::is_array)
            .map(|v| js_sys::Array::from(&v));
        KIT.with(|k| {
            let mut k = k.borrow_mut();
            for item in kit.into_iter().flat_map(|a: js_sys::Array| a.to_vec()) {
                if let (Some(key), Some(bytes)) = (
                    field(&item, "key").and_then(|v| v.as_string()),
                    field(&item, "bytes"),
                ) {
                    k.insert(key, js_sys::Uint8Array::new(&bytes).to_vec());
                }
            }
        });
        Ok(Self {
            storage,
            sounds: RefCell::new(sounds),
        })
    }

    fn get(&self, kind: CardKind, id: &str) -> Option<Vec<u8>> {
        cards::from_text(&self.storage.get_item(&key(kind, id)).ok()??)
    }

    fn put(&self, kind: CardKind, id: &str, bytes: &[u8]) -> Result<(), String> {
        self.storage
            .set_item(&key(kind, id), &cards::to_text(bytes))
            .map_err(|_| "the browser's storage for this page is full".into())
    }

    fn ids(&self, kind: CardKind) -> Vec<String> {
        let n = self.storage.length().unwrap_or(0);
        let prefix = key(kind, "");
        (0..n)
            .filter_map(|i| {
                self.storage
                    .key(i)
                    .ok()
                    .flatten()?
                    .strip_prefix(&prefix)
                    .map(str::to_string)
            })
            .collect()
    }

    /// The ids kept under keys starting `prefix`, sorted.
    fn keyed(&self, prefix: &str) -> Vec<String> {
        let n = self.storage.length().unwrap_or(0);
        let mut ids: Vec<String> = (0..n)
            .filter_map(|i| {
                self.storage
                    .key(i)
                    .ok()
                    .flatten()?
                    .strip_prefix(prefix)
                    .map(str::to_string)
            })
            .collect();
        ids.sort();
        ids
    }

    /// The kind and id of the card the part `name` belongs to.
    fn card_of(name: &str) -> Option<(CardKind, String)> {
        Some((sprite::card_kind(name)?, sprite::card_id(name)?))
    }
}

impl own::Keyed for LocalStore {
    fn get(&self, key: &str) -> Option<String> {
        self.storage.get_item(key).ok()?
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.storage
            .set_item(key, value)
            .map_err(|_| "the browser's storage for this page is full".into())
    }

    fn remove(&self, key: &str) {
        let _ = self.storage.remove_item(key);
    }

    fn keys(&self) -> Vec<String> {
        let n = self.storage.length().unwrap_or(0);
        (0..n)
            .filter_map(|i| self.storage.key(i).ok().flatten())
            .collect()
    }
}

impl Store for LocalStore {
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
        names.extend(own::names(self));
        names
    }

    fn read(&self, name: &str, file: &str) -> Option<Vec<u8>> {
        if own::frames(name).is_some() {
            return own::read(self, name, file);
        }
        if let Some(id) = props::id(name) {
            return props::file(&self.prop_bytes(&id)?, file);
        }
        let (kind, id) = Self::card_of(name)?;
        cards::file(&self.get(kind, &id)?, name, file)
    }

    fn load(&self, name: &str) -> Option<Sprite> {
        match own::frames(name) {
            Some(_) => own::load(self, name),
            None => Sprite::load_from(name, |file| self.read(name, file)),
        }
    }

    fn save(&self, sprite: &Sprite) -> Result<(), String> {
        if own::frames(&sprite.name).is_some() {
            return own::save(self, sprite);
        }
        if let Some(id) = props::id(&sprite.name) {
            return self.put_prop(&id, &props::from_sprite(sprite)?);
        }
        let (kind, id) =
            Self::card_of(&sprite.name).ok_or("the mod editor keeps cards, props and maps only")?;
        let bytes = cards::with_part(self.get(kind, &id).as_deref(), sprite)?;
        self.put(kind, &id, &bytes)
    }

    fn stand(&self, name: &str) -> Option<String> {
        if own::frames(name).is_some() {
            return own::stand(self, name);
        }
        match props::id(name) {
            Some(id) => props::stand(&self.prop_bytes(&id)?),
            None => Some("figure".into()),
        }
    }

    fn save_stand(&self, name: &str, how: &str) -> Result<(), String> {
        if own::frames(name).is_some() {
            return own::save_stand(self, name, how);
        }
        let Some(id) = props::id(name) else {
            return Ok(());
        };
        let bytes = self.prop_bytes(&id).ok_or("save the prop first")?;
        self.put_prop(&id, &props::with_stand(&bytes, how)?)
    }

    fn prop_bytes(&self, id: &str) -> Option<Vec<u8>> {
        cards::from_text(&self.storage.get_item(&format!("{PROP_KEY}{id}")).ok()??)
    }

    fn put_prop(&self, id: &str, bytes: &[u8]) -> Result<(), String> {
        last_harvest_pack::prop::read(id, bytes)?;
        self.storage
            .set_item(&format!("{PROP_KEY}{id}"), &cards::to_text(bytes))
            .map_err(|_| "the browser's storage for this page is full".into())
    }

    fn history(&self, _name: &str) -> Option<(Vec<Commit>, bool)> {
        None
    }

    fn version(&self, _id: &str, _name: &str, _file: &str) -> Option<Vec<u8>> {
        None
    }

    /// A card's own death sound comes out of its PNG into IndexedDB, which local storage has no room for.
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
        let (kind, id) = Self::card_of(name)?;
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

    /// IndexedDB writes finish later; one that fails says so on the page through `lastharvest-said`.
    fn set_card_sound(&self, id: &str, file: &str, bytes: &[u8]) -> Result<(), String> {
        super::call(
            "putSound",
            &[
                id.into(),
                file.into(),
                js_sys::Uint8Array::from(bytes).into(),
            ],
        );
        self.sounds
            .borrow_mut()
            .insert(id.to_string(), (file.to_string(), bytes.to_vec()));
        Ok(())
    }

    fn remove_card_sound(&self, id: &str) -> Result<(), String> {
        super::call("dropSound", &[id.into()]);
        self.sounds.borrow_mut().remove(id);
        Ok(())
    }

    fn sound_groups(&self) -> Vec<String> {
        let own: Vec<String> = self
            .sounds
            .borrow()
            .values()
            .map(|(file, _)| file.clone())
            .collect();
        let kit = kit_names("sound/", "");
        PAK_SOUNDS.with(|s| {
            sprite_editor::store::sound_groups(
                s.borrow().iter().map(|(n, _)| n).chain(&own).chain(&kit),
            )
        })
    }

    /// Every card's own death sound, then every sound made on the sound pages, for Export all.
    fn all_sounds(&self) -> Vec<(String, Vec<u8>)> {
        let mut ids = self.ids(CardKind::Enemy);
        ids.sort();
        let mut out: Vec<(String, Vec<u8>)> =
            ids.iter().filter_map(|id| self.card_sound(id)).collect();
        for file in kit_names("sound/", "") {
            let stem = |f: &str| f.rsplit_once('.').map_or(f, |(s, _)| s).to_string();
            if !out.iter().any(|(f, _)| stem(f) == stem(&file))
                && let Some(bytes) = kit_get(&format!("sound/{file}"))
            {
                out.push((file, bytes));
            }
        }
        out
    }

    fn sound_files(&self) -> Vec<String> {
        let mut out = kit_names("sound/", "");
        PAK_SOUNDS.with(|s| out.extend(s.borrow().iter().map(|(n, _)| n.clone())));
        out.sort();
        out.dedup();
        out
    }

    fn read_sound(&self, file: &str) -> Option<Vec<u8>> {
        kit_get(&format!("sound/{file}")).or_else(|| {
            PAK_SOUNDS.with(|s| {
                s.borrow()
                    .iter()
                    .find(|(n, _)| n == file)
                    .map(|(_, b)| b.clone())
            })
        })
    }

    fn plays_only(&self, name: &str) -> bool {
        let stem = |f: &str| f.rsplit_once('.').map_or(f, |(s, _)| s) == name;
        let kept = KIT.with(|k| {
            let k = k.borrow();
            k.contains_key(&format!("recipe/{name}"))
                || k.keys().any(|k| k.strip_prefix("sound/").is_some_and(stem))
        });
        !kept && PAK_SOUNDS.with(|s| s.borrow().iter().any(|(f, _)| stem(f)))
    }

    /// Keeps the sound as a WAV at once, and asks the page for the Ogg, which `kit_ogg` swaps in.
    fn save_sound(&self, name: &str, recipe: &str, pcm: &Pcm) -> Result<String, String> {
        if !last_harvest_sound::valid_id(name) {
            return Err("a sound's name is lowercase letters, digits, - and _".into());
        }
        let wav = last_harvest_sound::wav(pcm);
        kit_drop(&format!("sound/{name}.ogg"));
        kit_put(&format!("sound/{name}.wav"), &wav);
        kit_put(&format!("recipe/{name}"), recipe.as_bytes());
        let save = SAVES.with(|s| {
            let (n, latest) = &mut *s.borrow_mut();
            *n += 1;
            latest.insert(name.to_string(), *n);
            *n
        });
        super::call(
            "oggKit",
            &[
                name.into(),
                js_sys::Uint8Array::from(&wav[..]).into(),
                save.into(),
            ],
        );
        Ok(format!("{name}.wav"))
    }

    fn delete_sound(&self, name: &str) -> Result<(), String> {
        let keys = [
            format!("sound/{name}.wav"),
            format!("sound/{name}.ogg"),
            format!("recipe/{name}"),
        ];
        if keys.iter().all(|k| kit_get(k).is_none()) {
            return Err("it's the game's own sound".into());
        }
        keys.iter().for_each(|k| kit_drop(k));
        Ok(())
    }

    fn recipe_names(&self) -> Vec<String> {
        kit_names("recipe/", "")
    }

    fn recipe(&self, name: &str) -> Option<String> {
        kit_get(&format!("recipe/{name}")).and_then(|b| String::from_utf8(b).ok())
    }

    fn take_ids(&self) -> Vec<String> {
        kit_names("take/", ".flac")
    }

    fn read_take(&self, id: &str) -> Option<Vec<u8>> {
        kit_get(&format!("take/{id}.flac"))
    }

    fn take_meta(&self, id: &str) -> Option<String> {
        kit_get(&format!("take/{id}.txt")).and_then(|b| String::from_utf8(b).ok())
    }

    fn save_take(&self, id: &str, flac: Option<&[u8]>, meta: &str) -> Result<(), String> {
        if !last_harvest_sound::valid_id(id) {
            return Err("a take's name is lowercase letters, digits, - and _".into());
        }
        match flac {
            Some(bytes) => kit_put(&format!("take/{id}.flac"), bytes),
            None if self.read_take(id).is_none() => return Err(format!("there's no take {id}")),
            None => {}
        }
        kit_put(&format!("take/{id}.txt"), meta.as_bytes());
        Ok(())
    }

    fn delete_take(&self, id: &str) -> Result<(), String> {
        kit_drop(&format!("take/{id}.flac"));
        kit_drop(&format!("take/{id}.txt"));
        Ok(())
    }

    fn delete_card(&self, name: &str) -> Result<(), String> {
        let (kind, id) = Self::card_of(name).ok_or("not a card")?;
        self.storage
            .remove_item(&key(kind, &id))
            .map_err(|_| "the browser wouldn't remove it".to_string())?;
        if kind == CardKind::Enemy {
            let _ = self.remove_card_sound(&id);
        }
        Ok(())
    }

    fn clear_all(&self) -> Result<(), String> {
        let n = self.storage.length().unwrap_or(0);
        let keys: Vec<String> = (0..n)
            .filter_map(|i| self.storage.key(i).ok().flatten())
            .filter(|k| last_harvest_pack::browser::is_editor_key(k))
            .collect();
        for key in keys {
            self.storage
                .remove_item(&key)
                .map_err(|_| "the browser wouldn't remove it".to_string())?;
        }
        super::call("clearSounds", &[]);
        self.sounds.borrow_mut().clear();
        KIT.with(|k| k.borrow_mut().clear());
        Ok(())
    }

    fn sprite_files(&self) -> Vec<(String, Vec<u8>)> {
        own::files(self)
    }

    fn import_sprites(&self, files: &[(String, Vec<u8>)]) -> Result<Vec<String>, String> {
        own::import(self, files)
    }

    fn delete_change(&self, name: &str) -> Result<(), String> {
        own::delete(self, name);
        Ok(())
    }

    fn delete_prop(&self, id: &str) -> Result<(), String> {
        self.storage
            .remove_item(&format!("{PROP_KEY}{id}"))
            .map_err(|_| "the browser wouldn't remove it".to_string())
    }

    fn delete_map(&self, id: &str) -> Result<(), String> {
        self.storage
            .remove_item(&format!("{MAP_KEY}{id}"))
            .map_err(|_| "the browser wouldn't remove it".to_string())
    }

    fn map_ids(&self) -> Vec<String> {
        self.keyed(MAP_KEY)
    }

    fn farm_ids(&self) -> Vec<String> {
        let files = self.keyed(&format!("{TABLE_KEY}{}", last_harvest_game::FARM_DIR));
        sprite_editor::store::farm_ids(
            files
                .into_iter()
                .map(|f| format!("{}{f}", last_harvest_game::FARM_DIR)),
        )
    }

    fn delete_table(&self, file: &str) -> Result<(), String> {
        if last_harvest_game::farm_of_file(file).is_none() {
            return Err(format!("{file} isn't a farm's"));
        }
        self.storage
            .remove_item(&format!("{TABLE_KEY}{file}"))
            .map_err(|_| "the browser wouldn't remove it".to_string())
    }

    fn read_map(&self, id: &str) -> Option<String> {
        self.storage.get_item(&format!("{MAP_KEY}{id}")).ok()?
    }

    fn save_map(&self, id: &str, text: &str) -> Result<(), String> {
        self.storage
            .set_item(&format!("{MAP_KEY}{id}"), text)
            .map_err(|_| "the browser's storage for this page is full".into())
    }

    fn read_table(&self, file: &str) -> Option<String> {
        if last_harvest_game::farm_of_file(file).is_some() {
            return self.storage.get_item(&format!("{TABLE_KEY}{file}")).ok()?;
        }
        let built_in = last_harvest_game::built_in_table(file)?;
        Some(
            self.storage
                .get_item(&format!("{TABLE_KEY}{file}"))
                .ok()
                .flatten()
                .unwrap_or_else(|| built_in.to_string()),
        )
    }

    /// Keeps a data file the mod changes; one the same as the game's own is dropped, so Export leaves it out.
    fn save_table(&self, file: &str, text: &str) -> Result<(), String> {
        last_harvest_game::check_table(file, text)?;
        last_harvest_game::check_effect_names_beside(file, text, |f| self.read_table(f))?;
        let key = format!("{TABLE_KEY}{file}");
        if last_harvest_game::farm_of_file(file).is_none()
            && last_harvest_game::built_in_table(file) == Some(text)
        {
            let _ = self.storage.remove_item(&key);
            return Ok(());
        }
        self.storage
            .set_item(&key, text)
            .map_err(|_| "the browser's storage for this page is full".into())
    }
}
