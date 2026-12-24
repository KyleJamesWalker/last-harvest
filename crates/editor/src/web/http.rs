//! The sprite store of the `sprite-server` that served the page.

use last_harvest_sound::Pcm;
use sprite_editor::history::Commit;
use sprite_editor::sprite::{Sprite, bundle};
use sprite_editor::store::Store;
use web_sys::XmlHttpRequest;

pub struct HttpStore;

/// Sends a request and waits for the answer: the editor reads and saves in step with its edits, and on a local
/// network that takes milliseconds.
fn request(method: &str, url: &str, body: Option<&[u8]>) -> Result<(u16, Vec<u8>), String> {
    let x = XmlHttpRequest::new().map_err(|e| format!("{e:?}"))?;
    x.open_with_async(method, url, false)
        .map_err(|e| format!("{e:?}"))?;
    // A synchronous request can't ask for bytes, so it takes each byte as one character.
    x.override_mime_type("text/plain; charset=x-user-defined")
        .map_err(|e| format!("{e:?}"))?;
    x.send_with_opt_u8_array(body)
        .map_err(|_| "the sprite server isn't answering".to_string())?;
    let text = x
        .response_text()
        .map_err(|e| format!("{e:?}"))?
        .unwrap_or_default();
    Ok((
        x.status().unwrap_or(0),
        text.chars().map(|c| c as u32 as u8).collect(),
    ))
}

fn get(url: &str) -> Option<Vec<u8>> {
    request("GET", url, None)
        .ok()
        .filter(|(status, _)| *status == 200)
        .map(|(_, b)| b)
}

fn put(url: &str, body: &[u8]) -> Result<(), String> {
    match request("PUT", url, Some(body))? {
        (200, _) => Ok(()),
        (status, b) => Err(format!("{status} {}", String::from_utf8_lossy(&b))),
    }
}

fn utf8(b: Vec<u8>) -> String {
    String::from_utf8_lossy(&b).into_owned()
}

fn lines(url: &str) -> Vec<String> {
    get(url)
        .map(utf8)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn delete(url: &str) -> Result<(), String> {
    match request("DELETE", url, None)? {
        (200, _) => Ok(()),
        (status, b) => Err(format!("{status} {}", String::from_utf8_lossy(&b))),
    }
}

impl Store for HttpStore {
    fn names(&self) -> Vec<(String, bool)> {
        let text = get("api/names").map(utf8).unwrap_or_default();
        text.lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(n, saved)| (n.to_string(), saved == "1"))
            .collect()
    }

    fn read(&self, name: &str, file: &str) -> Option<Vec<u8>> {
        get(&format!("api/file/{name}/{file}"))
    }

    fn save(&self, sprite: &Sprite) -> Result<(), String> {
        put(
            &format!("api/sprite/{}", sprite.name),
            &bundle(&sprite.files()),
        )
    }

    fn stand(&self, name: &str) -> Option<String> {
        get(&format!("api/stand/{name}")).map(utf8)
    }

    fn save_stand(&self, name: &str, how: &str) -> Result<(), String> {
        put(&format!("api/stand/{name}"), how.as_bytes())
    }

    fn history(&self, name: &str) -> Option<(Vec<Commit>, bool)> {
        let text = utf8(get(&format!("api/history/{name}"))?);
        let (changed, log) = text.split_once('\n').unwrap_or((&text, ""));
        Some((Commit::parse(log), changed == "1"))
    }

    fn version(&self, id: &str, name: &str, file: &str) -> Option<Vec<u8>> {
        get(&format!("api/version/{id}/{name}/{file}"))
    }

    fn lospec(&self, name: &str) -> Result<String, String> {
        match request("GET", &format!("api/lospec/{name}"), None)? {
            (200, b) => Ok(utf8(b)),
            (_, b) => Err(utf8(b)),
        }
    }

    fn map_ids(&self) -> Vec<String> {
        get("api/maps")
            .map(utf8)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn read_map(&self, id: &str) -> Option<String> {
        get(&format!("api/map/{id}")).map(utf8)
    }

    fn save_map(&self, id: &str, text: &str) -> Result<(), String> {
        put(&format!("api/map/{id}"), text.as_bytes())
    }

    fn read_table(&self, file: &str) -> Option<String> {
        get(&format!("api/table/{file}")).map(utf8)
    }

    fn save_table(&self, file: &str, text: &str) -> Result<(), String> {
        put(&format!("api/table/{file}"), text.as_bytes())
    }

    fn sound_groups(&self) -> Vec<String> {
        get("api/sounds")
            .map(utf8)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn sound_files(&self) -> Vec<String> {
        lines("api/sound-files")
    }

    fn read_sound(&self, file: &str) -> Option<Vec<u8>> {
        get(&format!("api/sound-file/{file}"))
    }

    /// The server encodes the Ogg, which the browser can't do in step with the editor.
    fn save_sound(&self, name: &str, recipe: &str, pcm: &Pcm) -> Result<String, String> {
        let body = bundle(&[
            ("recipe.txt".into(), recipe.as_bytes().to_vec()),
            ("sound.wav".into(), last_harvest_sound::wav(pcm)),
        ]);
        match request("PUT", &format!("api/sound/{name}"), Some(&body))? {
            (200, file) => Ok(utf8(file)),
            (status, b) => Err(format!("{status} {}", utf8(b))),
        }
    }

    fn delete_sound(&self, name: &str) -> Result<(), String> {
        delete(&format!("api/sound/{name}"))
    }

    fn recipe_names(&self) -> Vec<String> {
        lines("api/recipes")
    }

    fn recipe(&self, name: &str) -> Option<String> {
        get(&format!("api/recipe/{name}")).map(utf8)
    }

    fn take_ids(&self) -> Vec<String> {
        lines("api/takes")
    }

    fn read_take(&self, id: &str) -> Option<Vec<u8>> {
        get(&format!("api/take/{id}.flac"))
    }

    fn take_meta(&self, id: &str) -> Option<String> {
        get(&format!("api/take/{id}.txt")).map(utf8)
    }

    fn save_take(&self, id: &str, flac: Option<&[u8]>, meta: &str) -> Result<(), String> {
        let mut files = vec![("take.txt".to_string(), meta.as_bytes().to_vec())];
        files.extend(flac.map(|b| ("take.flac".to_string(), b.to_vec())));
        put(&format!("api/take/{id}"), &bundle(&files))
    }

    fn delete_take(&self, id: &str) -> Result<(), String> {
        delete(&format!("api/take/{id}"))
    }

    fn farm_ids(&self) -> Vec<String> {
        get("api/farms")
            .map(utf8)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn delete_table(&self, file: &str) -> Result<(), String> {
        match request("DELETE", &format!("api/table/{file}"), None)? {
            (200, _) => Ok(()),
            (status, b) => Err(format!("{status} {}", String::from_utf8_lossy(&b))),
        }
    }
}
