//! The mod editor's work in the browser, in IndexedDB, which only answers later: the page reads it all before the
//! editor starts, and writes each change through. Nothing leaves the page but what Export hands over.

use std::cell::RefCell;
use std::collections::BTreeMap;

use last_harvest_sound::Pcm;
use sprite_editor::modstore::{Files, Keep, Kept, ModStore};
use sprite_editor::store::own::Keyed;
use wasm_bindgen::JsValue;

/// The text kept, by key. One that couldn't be written stays here, so Export all still has it; the page says so
/// through `lastharvest-unkept`.
pub struct Browser(RefCell<BTreeMap<String, String>>);

/// Opens the store on what the page read before the editor started.
pub fn open(games: Files) -> Result<ModStore<Browser>, String> {
    let window = web_sys::window().ok_or("no window")?;
    if super::ask("writing", &[]).as_bool().is_none() {
        return Err("This page is from an older version of the editor: reload it".into());
    }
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
    let work = list("lastHarvestWork")
        .iter()
        .filter_map(|w| Some((text(w, "key")?, text(w, "text")?)))
        .collect();
    Ok(ModStore::new(Browser(RefCell::new(work)), kept, games))
}

fn array(bytes: &[u8]) -> JsValue {
    js_sys::Uint8Array::from(bytes).into()
}

/// Has the page write `fields` under `key`, or drop the key when there are none.
fn keep(key: String, fields: &[(&str, JsValue)]) {
    let value = js_sys::Object::new();
    for (k, v) in fields {
        let _ = js_sys::Reflect::set(&value, &(*k).into(), v);
    }
    match fields {
        [] => super::call("keep", &[key.into()]),
        _ => super::call("keep", &[key.into(), value.into()]),
    }
}

impl Keyed for Browser {
    fn get(&self, key: &str) -> Option<String> {
        self.0.borrow().get(key).cloned()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.0.borrow_mut().insert(key.into(), value.into());
        keep(
            format!("work:{key}"),
            &[("key", key.into()), ("text", value.into())],
        );
        Ok(())
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        if self.0.borrow_mut().remove(key).is_some() {
            keep(format!("work:{key}"), &[]);
        }
        Ok(())
    }

    fn keys(&self) -> Vec<String> {
        self.0.borrow().keys().cloned().collect()
    }
}

impl Keep for Browser {
    fn put_kit(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        keep(
            format!("kit:{key}"),
            &[("key", key.into()), ("bytes", array(bytes))],
        );
        Ok(())
    }

    fn drop_kit(&self, key: &str) -> Result<(), String> {
        keep(format!("kit:{key}"), &[]);
        Ok(())
    }

    fn put_sound(&self, id: &str, file: &str, bytes: &[u8]) -> Result<(), String> {
        let fields = [
            ("id", id.into()),
            ("file", file.into()),
            ("bytes", array(bytes)),
        ];
        keep(format!("sound:{id}"), &fields);
        Ok(())
    }

    fn drop_sound(&self, id: &str) -> Result<(), String> {
        keep(format!("sound:{id}"), &[]);
        Ok(())
    }

    fn clear_sounds(&self) -> Result<(), String> {
        super::call("clearSounds", &[]);
        Ok(())
    }

    fn writing(&self) -> bool {
        super::ask("writing", &[]).is_truthy()
    }

    fn unkept(&self, key: &str) -> bool {
        super::ask("unkept", &[key.into()]).is_truthy()
    }

    /// The page encodes it and hands it back with `lastharvest-ogg`.
    fn ogg(&self, name: &str, pcm: &Pcm, save: u32) -> Result<Option<Vec<u8>>, String> {
        let wav = last_harvest_sound::wav(pcm);
        super::call("oggKit", &[name.into(), array(&wav), save.into()]);
        Ok(None)
    }
}
