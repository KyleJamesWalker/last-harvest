//! The mod editor's work in the browser: text in local storage, sounds in IndexedDB. Nothing leaves the page but
//! what Export hands over.

use last_harvest_sound::Pcm;
use sprite_editor::modstore::{Files, Keep, Kept, ModStore};
use sprite_editor::store::own::Keyed;
use wasm_bindgen::JsValue;
use web_sys::Storage;

/// IndexedDB writes finish later; one that fails says so on the page through `lastharvest-said`.
pub struct Browser(Storage);

/// Opens the store on what the page read from IndexedDB before the editor started.
pub fn open(games: Files) -> Result<ModStore<Browser>, String> {
    let window = web_sys::window().ok_or("no window")?;
    let storage = window
        .local_storage()
        .ok()
        .flatten()
        .ok_or("this browser keeps no local storage")?;
    let list = |name: &str| {
        js_sys::Reflect::get(&window, &name.into())
            .ok()
            .filter(js_sys::Array::is_array)
            .map(|v| js_sys::Array::from(&v).to_vec())
            .unwrap_or_default()
    };
    let field = |v: &JsValue, k: &str| js_sys::Reflect::get(v, &k.into()).ok();
    let text = |v: &JsValue, k: &str| field(v, k)?.as_string();
    let bytes = |v: &JsValue| Some(js_sys::Uint8Array::new(&field(v, "bytes")?).to_vec());
    let kept = Kept {
        sounds: list("lastHarvestSounds")
            .iter()
            .filter_map(|s| Some((text(s, "id")?, (text(s, "file")?, bytes(s)?))))
            .collect(),
        kit: list("lastHarvestKit")
            .iter()
            .filter_map(|s| Some((text(s, "key")?, bytes(s)?)))
            .collect(),
    };
    Ok(ModStore::new(Browser(storage), kept, games))
}

fn array(bytes: &[u8]) -> JsValue {
    js_sys::Uint8Array::from(bytes).into()
}

impl Keyed for Browser {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get_item(key).ok()?
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.0
            .set_item(key, value)
            .map_err(|_| "the browser's storage for this page is full".into())
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        self.0
            .remove_item(key)
            .map_err(|_| "the browser wouldn't remove it".into())
    }

    fn keys(&self) -> Vec<String> {
        let n = self.0.length().unwrap_or(0);
        (0..n)
            .filter_map(|i| self.0.key(i).ok().flatten())
            .collect()
    }
}

impl Keep for Browser {
    fn put_kit(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        super::call("putKit", &[key.into(), array(bytes)]);
        Ok(())
    }

    fn drop_kit(&self, key: &str) -> Result<(), String> {
        super::call("dropKit", &[key.into()]);
        Ok(())
    }

    fn put_sound(&self, id: &str, file: &str, bytes: &[u8]) -> Result<(), String> {
        super::call("putSound", &[id.into(), file.into(), array(bytes)]);
        Ok(())
    }

    fn drop_sound(&self, id: &str) -> Result<(), String> {
        super::call("dropSound", &[id.into()]);
        Ok(())
    }

    fn clear_sounds(&self) -> Result<(), String> {
        super::call("clearSounds", &[]);
        Ok(())
    }

    /// The page encodes it and hands it back with `lastharvest-ogg`.
    fn ogg(&self, name: &str, pcm: &Pcm, save: u32) -> Result<Option<Vec<u8>>, String> {
        let wav = last_harvest_sound::wav(pcm);
        super::call("oggKit", &[name.into(), array(&wav), save.into()]);
        Ok(None)
    }
}
