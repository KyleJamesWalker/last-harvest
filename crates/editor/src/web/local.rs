//! Enemy cards kept in the browser's local storage, and their death sounds in IndexedDB, for the mod editor:
//! nothing leaves the page but what Export hands over.

use std::cell::RefCell;
use std::collections::HashMap;

use wasm_bindgen::JsValue;
use web_sys::Storage;

use sprite_editor::history::Commit;
use sprite_editor::sprite::{self, CardKind, Sprite};
use sprite_editor::store::{Store, cards, own, props};

use last_harvest_pack::browser::{MAP_KEY, PROP_KEY, TABLE_KEY};

thread_local! {
    /// The sound files of the game data the page installed, by name.
    static PAK_SOUNDS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Notes the sound files of the game data the page installed, for the weapon page to offer their groups.
pub fn set_pak_sounds(names: Vec<String>) {
    PAK_SOUNDS.with(|s| *s.borrow_mut() = names);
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
        PAK_SOUNDS.with(|s| sprite_editor::store::sound_groups(s.borrow().iter().chain(&own)))
    }

    fn all_sounds(&self) -> Vec<(String, Vec<u8>)> {
        let mut ids = self.ids(CardKind::Enemy);
        ids.sort();
        ids.iter().filter_map(|id| self.card_sound(id)).collect()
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
