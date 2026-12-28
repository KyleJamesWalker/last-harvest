//! The mod editor's window around the panes: its toolbar, the game's folders and the files it opens and saves.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::files::{self, Files, For, Hit};
use crate::play::Play;
use crate::remote::Reply;
use last_harvest_game::{Align, Canvas, text_width};
use sprite_editor::editor::{Editor, Key};
use sprite_editor::modstore::ModStore;
use sprite_editor::{disk, modpack};

pub const HEIGHT: f32 = 44.0;

const TEXT: [f32; 4] = [0.92, 0.92, 0.95, 1.0];
const DIM: [f32; 4] = [0.6, 0.6, 0.66, 1.0];
const HOT: [f32; 4] = [0.95, 0.75, 0.3, 1.0];
const BACK: [f32; 4] = [0.07, 0.07, 0.09, 1.0];
const FIELD: [f32; 4] = [0.04, 0.04, 0.05, 1.0];
const BUTTON: [f32; 4] = [0.24, 0.24, 0.29, 1.0];
const NAME_MAX: usize = 32;
const EXPORTED: &str = "exported.txt";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Import,
    Folder,
    Export,
    Name,
    ExportAll,
    PlayPack,
    Sound,
    Delete,
    NewPack,
    Palette,
    Search,
}

const BAR: [(Act, &str); 11] = [
    (Act::Search, "Search"),
    (Act::Import, "Import"),
    (Act::Folder, "Import folder"),
    (Act::Export, "Export"),
    (Act::Sound, "Death sound"),
    (Act::Delete, "Delete"),
    (Act::Palette, "Palette"),
    (Act::NewPack, "New pack"),
    (Act::Name, ""),
    (Act::ExportAll, "Export all"),
    (Act::PlayPack, "Play pack"),
];

pub struct Desk {
    /// Where the game looks for mod packs.
    mods: PathBuf,
    work: PathBuf,
    name: String,
    typing: bool,
    /// The window was asked to close over unsaved changes; asking again closes it.
    closing: bool,
    /// The list of files a pad picks from, while it's up.
    files: Option<Files>,
    /// Files and folders dropped on the window since the last frame.
    dropped: Vec<PathBuf>,
    /// The folder a pad last picked from.
    last: Option<PathBuf>,
    play: Play,
    /// Out of sight, so it starts no game.
    hidden: bool,
}

/// The folder holding the program, or its app bundle on macOS.
fn home() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = exe.parent().unwrap_or(Path::new("."));
    let bundle = dir
        .ancestors()
        .nth(2)
        .filter(|_| dir.ends_with("Contents/MacOS"));
    bundle.and_then(Path::parent).unwrap_or(dir).to_path_buf()
}

fn folder(var: &str, beside: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(|| home().join(beside), PathBuf::from)
}

/// Opens the player's work and installs the game's data for the previews; also returns a word on how that went.
pub fn open(hidden: bool) -> Result<(Desk, ModStore<disk::Disk>, Option<String>), String> {
    let pak = folder("LAST_HARVEST_PAK", "data/game_data.pak");
    let found = std::fs::read(&pak).ok();
    let missing = found.is_none().then(|| {
        format!(
            "No game data at {}: previews show a plain floor",
            pak.display()
        )
    });
    let (note, sounds) = modpack::install_data(found)?;
    let work = folder("LAST_HARVEST_EDITOR", "editor");
    let store = disk::open(&work, sounds)?;
    let desk = Desk {
        mods: folder("LAST_HARVEST_MODS", "data/mods"),
        play: Play::new(&work),
        work,
        name: String::new(),
        typing: false,
        closing: false,
        files: None,
        dropped: Vec::new(),
        last: None,
        hidden,
    };
    Ok((desk, store, note.or(missing)))
}

/// Shows why the editor can't start, as a program without a terminal has nowhere else to say it.
pub fn refuse(why: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Last Harvest mod editor")
        .set_description(why)
        .show();
}

/// Each button with its left edge and width in a bar `w` wide.
fn layout(w: f32) -> (f32, Vec<(Act, &'static str, f32, f32)>) {
    let field = 150.0;
    let gaps = 8.0 * (BAR.len() + 1) as f32;
    let wide = |size: f32| -> f32 {
        BAR.iter()
            .map(|(a, l)| {
                if *a == Act::Name {
                    field
                } else {
                    text_width(l, size) + size
                }
            })
            .sum::<f32>()
            + gaps
    };
    let mut size = 18.0;
    while size > 9.0 && wide(size) > w {
        size -= 0.5;
    }
    let mut x = 8.0;
    let places = BAR
        .iter()
        .map(|&(act, label)| {
            let wide = if act == Act::Name {
                field
            } else {
                text_width(label, size) + size
            };
            x += wide + 8.0;
            (act, label, x - wide - 8.0, wide)
        })
        .collect();
    (size, places)
}

fn reply(status: u16, text: String) -> Reply {
    (status, "text/plain; charset=utf-8", text.into_bytes(), None)
}

fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    let mut f = std::fs::File::create(&part)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    std::fs::rename(&part, path)
}

impl Desk {
    pub fn start(&mut self, editor: &Editor) {
        self.name = editor.pack_name();
    }

    pub fn canvas(&self, w: f32) -> Canvas {
        let mut c = Canvas {
            clear: BACK,
            size: Some([w, HEIGHT]),
            ..Default::default()
        };
        let (size, places) = layout(w);
        let y = (HEIGHT - size) / 2.0 - 1.0;
        for (act, label, x, wide) in places {
            if act == Act::Name {
                c.rect(
                    x,
                    6.0,
                    wide,
                    HEIGHT - 12.0,
                    if self.typing { HOT } else { BUTTON },
                );
                c.rect(x + 2.0, 8.0, wide - 4.0, HEIGHT - 16.0, FIELD);
                let (text, color) = match (&self.name[..], self.typing) {
                    ("", false) => ("Pack name".into(), DIM),
                    (name, true) => (format!("{name}_"), TEXT),
                    (name, false) => (name.to_string(), TEXT),
                };
                let fit = (size * (wide - 16.0) / text_width(&text, size)).min(size);
                c.label(
                    text,
                    x + 8.0,
                    (HEIGHT - fit) / 2.0 - 1.0,
                    fit,
                    color,
                    Align::Left,
                );
            } else {
                c.rect(x, 6.0, wide, HEIGHT - 12.0, BUTTON);
                let hot = matches!(act, Act::ExportAll | Act::PlayPack);
                let color = if hot { HOT } else { TEXT };
                c.label(label, x + wide / 2.0, y, size, color, Align::Center);
            }
        }
        c
    }

    /// A press at `x` in a bar `w` wide, by a pad or the mouse.
    pub fn press(&mut self, editor: &mut Editor, w: f32, x: f32, pad: bool) {
        self.stop_typing(editor);
        let hit = layout(w)
            .1
            .into_iter()
            .find(|&(_, _, at, wide)| (at..at + wide).contains(&x));
        if let Some((act, ..)) = hit {
            self.act(editor, act, pad);
        }
    }

    /// A local agent's requests, the toolbar's first: `GET /bar` lists it, `POST /bar` presses the button the body
    /// names and `POST /bar/name` names the pack.
    pub fn remote(&mut self, editor: &mut Editor, method: &str, path: &str, body: &[u8]) -> Reply {
        if !path.starts_with("/bar") {
            if path.starts_with("/import") || path.starts_with("/export") {
                self.stop_typing(editor);
            }
            return editor.remote(method, path, body);
        }
        let body = std::str::from_utf8(body).unwrap_or_default().trim();
        match (method, path) {
            ("GET", "/bar") => {}
            ("POST", "/bar/name") => {
                self.typing = true;
                self.name.clear();
                self.type_text(body);
                self.stop_typing(editor);
            }
            ("POST", "/bar") => {
                let found = BAR
                    .iter()
                    .find(|(_, label)| !label.is_empty() && *label == body);
                let Some(&(act, _)) = found else {
                    return reply(404, format!("no toolbar button {body:?}"));
                };
                self.stop_typing(editor);
                // As a pad's press: a system file window would wait for a person.
                self.act(editor, act, true);
            }
            _ => return reply(404, "no such request".into()),
        }
        let labels: Vec<_> = BAR.iter().map(|b| b.1).filter(|l| !l.is_empty()).collect();
        let said = editor.said().unwrap_or_default();
        reply(
            200,
            format!(
                "pack: {}\nbuttons: {}\nsaid: {said}\n",
                self.name,
                labels.join(", ")
            ),
        )
    }

    fn act(&mut self, editor: &mut Editor, act: Act, pad: bool) {
        match act {
            Act::Name => self.typing = true,
            Act::Search => editor.key(Key::Char('/')),
            Act::Delete => editor.delete_card(),
            Act::NewPack => editor.new_pack(),
            Act::ExportAll => self.export_all(editor),
            Act::PlayPack => self.play_pack(editor),
            Act::Export => {
                if let Some((file, bytes)) = modpack::export(editor)
                    && let Some(to) = if pad {
                        Some(files::unused(&files::downloads(), &file))
                    } else {
                        rfd::FileDialog::new().set_file_name(&file).save_file()
                    }
                {
                    let said = match write_whole(&to, &bytes) {
                        Ok(()) => format!("Saved {}", to.display()),
                        Err(e) => format!("{}: {e}", to.display()),
                    };
                    editor.say(said);
                }
            }
            Act::Import | Act::Folder if pad => self.list(For::Import),
            Act::Sound if pad => self.list(For::Sound),
            Act::Palette if pad => self.list(For::Palette),
            Act::Import => {
                let asked = rfd::FileDialog::new()
                    .add_filter("Packs, cards, props, maps", For::Import.kinds())
                    .pick_files();
                self.bring(editor, &asked.unwrap_or_default());
            }
            Act::Folder => {
                let asked = rfd::FileDialog::new().pick_folder();
                self.bring(editor, &Vec::from_iter(asked));
            }
            Act::Sound => {
                let asked = rfd::FileDialog::new().add_filter("Sounds", For::Sound.kinds());
                if let Some(path) = asked.pick_file() {
                    self.picked(editor, For::Sound, &path);
                }
            }
            Act::Palette => {
                let asked = rfd::FileDialog::new().add_filter("Palettes", For::Palette.kinds());
                if let Some(path) = asked.pick_file() {
                    self.picked(editor, For::Palette, &path);
                }
            }
        }
    }

    fn list(&mut self, wanted: For) {
        let dir = self.last.clone().filter(|d| d.is_dir());
        self.files = Some(Files::open(wanted, dir.unwrap_or_else(files::downloads)));
    }

    /// The list of files, which takes every press and key while it's up.
    pub fn files(&mut self) -> Option<&mut Files> {
        self.files.as_mut()
    }

    pub fn close_files(&mut self) {
        self.files = None;
    }

    pub fn press_files(&mut self, editor: &mut Editor, size: [f32; 2], p: [f32; 2]) {
        let Some(files) = &mut self.files else { return };
        let (hit, wanted) = (files.press(size, p), files.wanted);
        self.last = Some(files.dir.clone());
        if hit != Hit::Stays {
            self.files = None;
        }
        match hit {
            Hit::Picked(path) => self.picked(editor, wanted, &path),
            Hit::All(paths) => self.bring(editor, &paths),
            Hit::Closed | Hit::Stays => {}
        }
    }

    fn picked(&mut self, editor: &mut Editor, wanted: For, path: &Path) {
        match wanted {
            For::Import => self.bring(editor, &[path.to_path_buf()]),
            For::Sound => with_file(editor, path, |editor, name, bytes| {
                editor.attach_sound(name, bytes);
            }),
            For::Palette => with_file(editor, path, |editor, name, bytes| {
                let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
                editor.use_palette(stem, &String::from_utf8_lossy(bytes));
            }),
        }
    }

    /// Notes a file or folder dropped on the window, for the next frame to take in with the rest of its drop.
    pub fn dropped(&mut self, path: PathBuf) {
        self.dropped.push(path);
    }

    /// Takes in files and folders dropped or picked together.
    fn bring(&mut self, editor: &mut Editor, paths: &[PathBuf]) {
        let mut found = Vec::new();
        for path in paths {
            if path.is_dir() {
                walk(path, 0, &mut found);
            } else {
                found.push(path.clone());
            }
        }
        if let ([dir], true) = (paths, found.is_empty()) {
            return editor.say(format!(
                "No pictures, cards, props, maps or packs in {}",
                dir.display()
            ));
        }
        let (mut files, mut unread) = (Vec::new(), None);
        for path in found {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let ext = path.extension().unwrap_or_default().to_ascii_lowercase();
            match std::fs::read(&path) {
                Ok(bytes) if ["ogg", "wav", "flac"].iter().any(|e| ext == *e) => {
                    editor.import_sound(&name, &bytes);
                }
                Ok(bytes) => files.push((name.into_owned(), bytes)),
                Err(e) => unread = Some(format!("{name}: {e}")),
            }
        }
        modpack::import_files(editor, files);
        if let Some(why) = unread {
            editor.say(why);
        }
    }

    /// Whether the pack's name is being typed, which takes every key.
    pub fn typing(&self) -> bool {
        self.typing
    }

    /// What is being typed in the window, if anything.
    pub fn text<'a>(&'a self, editor: &'a Editor) -> Option<&'a str> {
        if self.files.is_some() {
            None
        } else if self.typing {
            Some(&self.name)
        } else {
            editor.text()
        }
    }

    /// Whether the editor's own line is being typed, which has a cursor to move.
    pub fn cursor(&self, editor: &Editor) -> Option<usize> {
        editor
            .cursor()
            .filter(|_| self.files.is_none() && !self.typing)
    }

    pub fn type_text(&mut self, text: &str) {
        let more = text.chars().filter(|c| !c.is_control());
        let room = NAME_MAX.saturating_sub(self.name.chars().count());
        self.name.extend(more.take(room));
    }

    pub fn type_key(&mut self, editor: &mut Editor, key: Key) {
        match key {
            Key::Backspace | Key::Delete => {
                self.name.pop();
            }
            Key::Enter | Key::Escape => self.stop_typing(editor),
            _ => {}
        }
    }

    pub fn stop_typing(&mut self, editor: &mut Editor) {
        if std::mem::take(&mut self.typing) {
            editor.keep_pack_name(&self.name);
            self.name = editor.pack_name();
        }
    }

    fn play_pack(&mut self, editor: &mut Editor) {
        if self.hidden {
            return editor.say(crate::native::NO_GAME);
        }
        if let Some(why) = self.play.missing() {
            return editor.say(why);
        }
        if let Some(night) = modpack::night(editor)
            && let Err(e) = self.play.start(&night)
        {
            editor.say(e);
        }
    }

    /// Closes the game Play pack started, as the window closes.
    pub fn stop_playing(&mut self) {
        self.play.stop();
    }

    /// Carries out what New pack's dialog asked, and passes on what the game says of the pack it plays.
    pub fn frame(&mut self, editor: &mut Editor) {
        if !self.dropped.is_empty() {
            let dropped = std::mem::take(&mut self.dropped);
            self.bring(editor, &dropped);
        }
        if let Some(word) = self.play.word() {
            editor.say(word);
        }
        if std::mem::take(&mut editor.export_all_asked) {
            self.export_all(editor);
        }
        if std::mem::take(&mut editor.named) {
            self.start(editor);
        }
        if std::mem::take(&mut editor.cleared) {
            self.name.clear();
            let _ = std::fs::remove_file(self.work.join(EXPORTED));
        }
    }

    /// Whether the window may close: over unsaved changes only when asked twice.
    pub fn may_close(&mut self, editor: &mut Editor) -> bool {
        self.stop_typing(editor);
        if !editor.unsaved() || std::mem::replace(&mut self.closing, true) {
            return true;
        }
        editor.say("Not saved yet: Save first, or close again to drop the changes");
        false
    }

    /// The player went on editing, so the next close asks again.
    pub fn stay(&mut self) {
        self.closing = false;
    }

    /// Puts everything in the game's mods folder, over an earlier export but never over another pack.
    fn export_all(&mut self, editor: &mut Editor) {
        let Some(pack) = modpack::export_all(editor) else {
            return;
        };
        let list = self.work.join(EXPORTED);
        let mut ours = std::fs::read_to_string(&list).unwrap_or_default();
        let to = self.mods.join(&pack.file);
        let known = ours.lines().any(|l| l == pack.file);
        if to.exists() && !known {
            return editor.say(format!(
                "The game already has another pack in {}: give this one its own name",
                pack.file
            ));
        }
        let mut put = || {
            std::fs::create_dir_all(&self.mods)?;
            if !known {
                ours += &format!("{}\n", pack.file);
                write_whole(&list, ours.as_bytes())?;
            }
            write_whole(&to, &pack.bytes)
        };
        let said = match put() {
            Ok(()) => format!(
                "Exported {} as {}: turn it on in the game's Settings > Mod packs",
                pack.holds, pack.file
            ),
            Err(e) => format!("{}: {e}", to.display()),
        };
        editor.say(said);
    }
}

/// Every picture, card, prop, map and pack in `dir` and the folders in it, by name.
fn walk(dir: &Path, deep: usize, found: &mut Vec<PathBuf>) {
    const DEEPEST: usize = 4;
    const MOST: usize = 2000;
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut paths: Vec<PathBuf> = entries.map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let low = name.to_ascii_lowercase();
        let wanted = [".png", ".pak", last_harvest_game::MAP_EXTENSION];
        if low.starts_with('.') || found.len() >= MOST {
            continue;
        }
        if path.is_dir() {
            if deep < DEEPEST {
                walk(&path, deep + 1, found);
            }
        } else if wanted.iter().any(|end| low.ends_with(end)) {
            found.push(path);
        }
    }
}

fn with_file(editor: &mut Editor, path: &Path, f: impl FnOnce(&mut Editor, &str, &[u8])) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match std::fs::read(path) {
        Ok(bytes) => f(editor, &name, &bytes),
        Err(e) => editor.say(format!("{name}: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sprite_editor::editor::Incoming;

    #[test]
    fn every_button_fits_the_bar_on_a_small_and_a_large_window() {
        for w in [900.0, 1280.0, 2560.0] {
            let (size, places) = layout(w);
            let end = places.last().map(|p| p.2 + p.3).unwrap();
            assert!(end <= w, "{end} of {w}");
            assert!(size >= 13.0, "{size} at {w}");
            assert!(places.windows(2).all(|p| p[0].2 + p[0].3 < p[1].2));
        }
    }

    #[test]
    fn export_all_goes_to_the_mods_folder_over_its_own_pack_but_not_anothers() {
        let dir = std::env::temp_dir().join(format!("lh-desk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut desk = Desk {
            mods: dir.join("mods"),
            work: dir.join("work"),
            name: String::new(),
            typing: true,
            closing: false,
            files: None,
            dropped: Vec::new(),
            last: None,
            play: Play::new(&dir.join("work")),
            hidden: false,
        };
        let store = disk::open(&desk.work, Vec::new()).unwrap();
        let mut e = Editor::new(Box::new(store), "");
        e.set_modding();
        desk.type_text("Old Yard");
        desk.type_key(&mut e, Key::Enter);
        assert_eq!(e.pack_name(), "Old Yard");
        let to = desk
            .mods
            .join(last_harvest_pack::browser::pack_file("Old Yard").1);
        desk.export_all(&mut e);
        assert!(!to.exists(), "nothing to export");

        let own = last_harvest_game::built_in_table("tuning.txt").unwrap();
        let mine = format!("{own}\n# mine\n");
        let text = |t: &str| vec![("tuning.txt".to_string(), t.as_bytes().to_vec())];
        let what = Incoming {
            tables: text(&mine),
            ..Default::default()
        };
        e.import_all("x", what);
        std::fs::create_dir_all(&desk.mods).unwrap();
        std::fs::write(&to, "another's").unwrap();
        desk.export_all(&mut e);
        assert_eq!(std::fs::read(&to).unwrap(), b"another's");
        std::fs::remove_file(&to).unwrap();
        for _ in 0..2 {
            desk.export_all(&mut e);
            let bytes = std::fs::read(&to).unwrap();
            let back = modpack::incoming(&bytes, |_| None).unwrap();
            assert_eq!(back.tables, text(&mine));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_dropped_folder_comes_in_with_the_files_beside_it() {
        let dir = std::env::temp_dir().join(format!("lh-desk-drop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut desk = Desk {
            mods: dir.join("mods"),
            work: dir.join("work"),
            name: String::new(),
            typing: false,
            closing: false,
            files: None,
            dropped: Vec::new(),
            last: None,
            play: Play::new(&dir.join("work")),
            hidden: false,
        };
        let store = disk::open(&desk.work, Vec::new()).unwrap();
        let mut e = Editor::new(Box::new(store), "");
        e.set_modding();
        let mut f = sprite_editor::sprite::Frame::blank(16, 16);
        f.px.fill([9, 9, 9, 255]);
        let png = sprite_editor::sprite::encode_png(&f);
        let sign = last_harvest_pack::prop::write("[sign]", 16, 16, &[255; 1024]).unwrap();
        std::fs::create_dir_all(dir.join("art/more")).unwrap();
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        for (file, bytes) in [
            ("art/a.PNG", &png[..]),
            ("art/notes.txt", b"hello"),
            ("art/.hidden.png", &png),
            ("art/more/b.png", &png),
            ("art/sign.prop.png", &sign),
            ("c.png", &png),
        ] {
            std::fs::write(dir.join(file), bytes).unwrap();
        }
        desk.dropped(dir.join("empty"));
        desk.frame(&mut e);
        assert!(e.said().unwrap().starts_with("No pictures"));
        desk.dropped(dir.join("art"));
        desk.dropped(dir.join("c.png"));
        desk.frame(&mut e);
        let list = String::from_utf8(e.remote("GET", "/pictures", b"").2).unwrap();
        let files: Vec<_> = list
            .lines()
            .map(|l| l.split('\t').nth(1).unwrap())
            .collect();
        assert_eq!(files, ["a.PNG", "b.png", "c.png"]);
        let said = e.said().unwrap();
        assert!(said.starts_with("Imported PROP_SIGN. 3 pictures"), "{said}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_agent_names_the_pack_and_presses_the_bar_but_no_button_it_lacks() {
        let dir = std::env::temp_dir().join(format!("lh-desk-agent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut desk = Desk {
            mods: dir.join("mods"),
            work: dir.join("work"),
            name: "Before".into(),
            typing: false,
            closing: false,
            files: None,
            dropped: Vec::new(),
            last: None,
            play: Play::new(&dir.join("work")),
            hidden: false,
        };
        let store = disk::open(&desk.work, Vec::new()).unwrap();
        let mut e = Editor::new(Box::new(store), "");
        e.set_modding();
        let named = desk.remote(&mut e, "POST", "/bar/name", b"Old Yard\n");
        assert_eq!((named.0, e.pack_name()), (200, "Old Yard".to_string()));
        let own = last_harvest_game::built_in_table("tuning.txt").unwrap();
        let mine = vec![("tuning.txt".to_string(), format!("{own}\n#").into_bytes())];
        let what = Incoming {
            tables: mine,
            ..Default::default()
        };
        e.import_all("x", what);
        let pressed = desk.remote(&mut e, "POST", "/bar", b"Export all");
        let said = String::from_utf8(pressed.2).unwrap();
        assert!(pressed.0 == 200 && said.contains("Export"), "{said}");
        assert_eq!(std::fs::read_dir(&desk.mods).unwrap().count(), 1);
        let bar = String::from_utf8(desk.remote(&mut e, "GET", "/bar", b"").2).unwrap();
        assert!(bar.contains("Export all, Play pack\n"), "{bar}");
        let pressed = desk.remote(&mut e, "POST", "/bar", b"Play pack");
        let said = String::from_utf8(pressed.2).unwrap();
        assert!(said.contains("The game isn't beside the editor"), "{said}");
        desk.hidden = true;
        let pressed = desk.remote(&mut e, "POST", "/bar", b"Play pack");
        let said = String::from_utf8(pressed.2).unwrap();
        assert!(said.contains(crate::native::NO_GAME), "{said}");
        assert_eq!(desk.remote(&mut e, "POST", "/bar", b"").0, 404);
        assert_eq!(desk.remote(&mut e, "POST", "/bar", b"Quit").0, 404);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_agent_gets_the_pack_under_the_name_being_typed_and_nothing_is_written() {
        let dir = std::env::temp_dir().join(format!("lh-desk-door-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut desk = Desk {
            mods: dir.join("mods"),
            work: dir.join("work"),
            name: "Old Yard".into(),
            typing: true,
            closing: false,
            files: None,
            dropped: Vec::new(),
            last: None,
            play: Play::new(&dir.join("work")),
            hidden: false,
        };
        let store = disk::open(&desk.work, Vec::new()).unwrap();
        let mut e = Editor::new(Box::new(store), "");
        e.set_modding();
        let own = last_harvest_game::built_in_table("tuning.txt").unwrap();
        let files = vec![("tuning.txt".to_string(), format!("{own}\n#").into_bytes())];
        let pack = modpack::pack_of("other.pak", files).unwrap();
        let took = desk.remote(&mut e, "POST", "/import?name=other.pak", &pack);
        assert_eq!(took.0, 200, "{}", String::from_utf8_lossy(&took.2));
        let gave = desk.remote(&mut e, "GET", "/export/all", b"");
        let file = last_harvest_pack::browser::pack_file("Old Yard").1;
        assert_eq!((gave.0, gave.3), (200, Some(file)));
        assert!(!desk.mods.exists() && !desk.work.join(EXPORTED).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
