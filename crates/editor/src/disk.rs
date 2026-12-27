//! The mod editor's work in a folder: one file per key, each written whole or not at all.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};

use last_harvest_sound::Pcm;

use crate::modstore::{Files, Keep, Kept, ModStore};
use crate::store::own::Keyed;

const KIT: &str = "kit:";
const SOUND: &str = "card-sound:";
const PART: &str = ".part";
const LOCK: &str = "in-use";

pub struct Disk {
    dir: PathBuf,
    text: RefCell<BTreeMap<String, String>>,
    /// Held while the editor runs.
    _lock: File,
}

/// Opens the work kept in `dir`, making the folder if need be. A file that won't read stops it, so nothing is
/// saved over work it couldn't show.
pub fn open(dir: &Path, games: Files) -> Result<ModStore<Disk>, String> {
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    fs::create_dir_all(dir).map_err(|e| at(dir, e))?;
    let lock = dir.join(LOCK);
    let lock = File::create(&lock).map_err(|e| at(&lock, e))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Err("the mod editor is already open".into()),
        Err(TryLockError::Error(e)) => return Err(at(dir, e)),
    }
    let (mut text, mut kept) = (BTreeMap::new(), Kept::default());
    for entry in fs::read_dir(dir).map_err(|e| at(dir, e))? {
        let path = entry.map_err(|e| at(dir, e))?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Some(key) = key_of(&name) else { continue };
        let bytes = fs::read(&path).map_err(|e| at(&path, e))?;
        if let Some(k) = key.strip_prefix(KIT) {
            kept.kit.insert(k.to_string(), bytes);
        } else if let Some((id, file)) = key.strip_prefix(SOUND).and_then(|k| k.split_once('/')) {
            kept.sounds
                .insert(id.to_string(), (file.to_string(), bytes));
        } else {
            let value =
                String::from_utf8(bytes).map_err(|_| format!("{}: not text", path.display()))?;
            text.insert(key, value);
        }
    }
    let disk = Disk {
        dir: dir.to_path_buf(),
        text: RefCell::new(text),
        _lock: lock,
    };
    Ok(ModStore::new(disk, kept, games))
}

/// A file name for `key` that no other key shares, even where a disk ignores case.
fn name_of(key: &str) -> String {
    let mut out = String::new();
    for b in key.bytes() {
        match b {
            b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(b as char),
            _ => out += &format!("%{b:02x}"),
        }
    }
    out
}

/// The key a file is named for; none for any other file.
fn key_of(name: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = name.as_bytes();
    while let [b, tail @ ..] = rest {
        rest = tail;
        if *b != b'%' {
            bytes.push(*b);
            continue;
        }
        let hex = std::str::from_utf8(rest.get(..2)?).ok()?;
        bytes.push(u8::from_str_radix(hex, 16).ok()?);
        rest = &rest[2..];
    }
    let key = String::from_utf8(bytes).ok()?;
    let ours = [KIT, SOUND, "last-harvest-"]
        .iter()
        .any(|p| key.starts_with(p));
    (ours && !key.ends_with(PART) && name_of(&key) == name).then_some(key)
}

impl Disk {
    fn write(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.dir.join(name_of(key));
        let part = self.dir.join(format!("{}{PART}", name_of(key)));
        let write = || {
            let mut f = File::create(&part)?;
            f.write_all(bytes)?;
            f.sync_all()?;
            fs::rename(&part, &path)
        };
        write().map_err(|e| format!("{}: {e}", path.display()))
    }

    fn erase(&self, key: &str) -> Result<(), String> {
        let path = self.dir.join(name_of(key));
        match fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("{}: {e}", path.display()))
            }
            _ => Ok(()),
        }
    }

    /// Erases every file whose key starts `prefix`, but for the one named `but`.
    fn erase_all(&self, prefix: &str, but: Option<&str>) -> Result<(), String> {
        let found = fs::read_dir(&self.dir).map_err(|e| format!("{}: {e}", self.dir.display()))?;
        found
            .flatten()
            .filter_map(|e| key_of(&e.file_name().to_string_lossy()))
            .filter(|k| k.starts_with(prefix) && Some(&k[..]) != but)
            .try_for_each(|k| self.erase(&k))
    }
}

impl Keyed for Disk {
    fn get(&self, key: &str) -> Option<String> {
        self.text.borrow().get(key).cloned()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.write(key, value.as_bytes())?;
        self.text.borrow_mut().insert(key.into(), value.into());
        Ok(())
    }

    fn remove(&self, key: &str) -> Result<(), String> {
        self.erase(key)?;
        self.text.borrow_mut().remove(key);
        Ok(())
    }

    fn keys(&self) -> Vec<String> {
        self.text.borrow().keys().cloned().collect()
    }
}

impl Keep for Disk {
    fn put_kit(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        self.write(&format!("{KIT}{key}"), bytes)
    }

    fn drop_kit(&self, key: &str) -> Result<(), String> {
        self.erase(&format!("{KIT}{key}"))
    }

    fn put_sound(&self, id: &str, file: &str, bytes: &[u8]) -> Result<(), String> {
        let key = format!("{SOUND}{id}/{file}");
        self.write(&key, bytes)?;
        self.erase_all(&format!("{SOUND}{id}/"), Some(&key))
    }

    fn drop_sound(&self, id: &str) -> Result<(), String> {
        self.erase_all(&format!("{SOUND}{id}/"), None)
    }

    fn clear_sounds(&self) -> Result<(), String> {
        self.erase_all(KIT, None)?;
        self.erase_all(SOUND, None)
    }

    fn ogg(&self, _name: &str, pcm: &Pcm, _save: u32) -> Result<Option<Vec<u8>>, String> {
        last_harvest_sound::ogg(pcm, 0.5).map(Some)
    }
}
