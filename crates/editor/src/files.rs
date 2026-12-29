//! A list of files over the window, for a gamepad, which can't work the system's own file window.

use std::path::{Path, PathBuf};

use last_harvest_game::{Align, Canvas, text_width};

const ROW: f32 = 34.0;
const SHADE: [f32; 4] = [0.0, 0.0, 0.0, 0.6];
const PANEL: [f32; 4] = [0.07, 0.07, 0.09, 1.0];
const LINE: [f32; 4] = [0.16, 0.16, 0.2, 1.0];
const BUTTON: [f32; 4] = [0.24, 0.24, 0.29, 1.0];
const TEXT: [f32; 4] = [0.92, 0.92, 0.95, 1.0];
const HOT: [f32; 4] = [0.95, 0.75, 0.3, 1.0];
const CANCEL: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum For {
    Import,
    Sound,
    Palette,
}

impl For {
    pub fn kinds(self) -> &'static [&'static str] {
        match self {
            For::Import => &["pak", "png", "txt"],
            For::Sound => &["ogg", "wav"],
            For::Palette => &["hex", "txt"],
        }
    }
}

struct Row {
    label: String,
    path: PathBuf,
    folder: bool,
    /// Picks every picture in the folder instead of `path`.
    all: bool,
}

pub struct Files {
    pub wanted: For,
    pub dir: PathBuf,
    rows: Vec<Row>,
    /// Rows scrolled past.
    top: f32,
}

#[derive(Debug, PartialEq)]
pub enum Hit {
    Picked(PathBuf),
    /// Every picture in the folder.
    All(Vec<PathBuf>),
    Closed,
    Stays,
}

/// The player's downloads, or the nearest folder there is.
pub fn downloads() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_default();
    let dir = home.join("Downloads");
    if dir.is_dir() { dir } else { home }
}

/// A name for `file` in `dir` that no file there has.
pub fn unused(dir: &Path, file: &str) -> PathBuf {
    let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
    (1..)
        .map(|n| match n {
            1 => dir.join(file),
            n => dir.join(format!("{stem}-{n}.{ext}")),
        })
        .find(|p| !p.exists())
        .unwrap()
}

fn panel([w, h]: [f32; 2]) -> [f32; 4] {
    let wide = (w - 40.0).min(760.0);
    [(w - wide) / 2.0, 64.0, wide, h - 84.0]
}

fn shown(size: [f32; 2]) -> usize {
    ((panel(size)[3] - ROW - 16.0) / ROW) as usize
}

impl Files {
    pub fn open(wanted: For, dir: PathBuf) -> Self {
        let mut files = Self {
            wanted,
            dir,
            rows: Vec::new(),
            top: 0.0,
        };
        files.list();
        files
    }

    fn list(&mut self) {
        self.top = 0.0;
        self.rows = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let label = e.file_name().to_string_lossy().into_owned();
                let path = e.path();
                let folder = path.is_dir();
                let ext = path.extension().unwrap_or_default().to_string_lossy();
                let kind = self.wanted.kinds().contains(&&ext.to_lowercase()[..]);
                (!label.starts_with('.') && (folder || kind)).then_some(Row {
                    label,
                    path,
                    folder,
                    all: false,
                })
            })
            .collect();
        self.rows
            .sort_by_key(|r| (!r.folder, r.label.to_lowercase()));
        let pictures = self.pictures().len();
        if self.wanted == For::Import && pictures > 1 {
            let all = Row {
                label: format!("Import all {pictures} pictures here"),
                path: self.dir.clone(),
                folder: false,
                all: true,
            };
            self.rows.insert(0, all);
        }
        if let Some(up) = self.dir.parent() {
            let up = Row {
                label: "Up a folder".into(),
                path: up.to_path_buf(),
                folder: true,
                all: false,
            };
            self.rows.insert(0, up);
        }
    }

    fn pictures(&self) -> Vec<PathBuf> {
        let png = |r: &&Row| {
            let ext = r.path.extension().unwrap_or_default();
            !r.folder && ext.eq_ignore_ascii_case("png")
        };
        self.rows
            .iter()
            .filter(png)
            .map(|r| r.path.clone())
            .collect()
    }

    pub fn scroll(&mut self, size: [f32; 2], dy: f32) {
        let most = self.rows.len().saturating_sub(shown(size)) as f32;
        self.top = (self.top - dy).clamp(0.0, most);
    }

    pub fn press(&mut self, size: [f32; 2], [px, py]: [f32; 2]) -> Hit {
        let [x, y, w, h] = panel(size);
        if !(x..x + w).contains(&px) || !(y..y + h).contains(&py) {
            return Hit::Stays;
        }
        if py < y + ROW + 8.0 {
            return if px > x + w - CANCEL - 8.0 {
                Hit::Closed
            } else {
                Hit::Stays
            };
        }
        let at = ((py - y - ROW - 8.0) / ROW) as usize;
        let row = self.rows.get(self.top as usize + at);
        match row.filter(|_| at < shown(size)) {
            Some(r) if r.folder => {
                self.dir = r.path.clone();
                self.list();
                Hit::Stays
            }
            Some(r) if r.all => Hit::All(self.pictures()),
            Some(r) => Hit::Picked(r.path.clone()),
            None => Hit::Stays,
        }
    }

    pub fn draw(&self, c: &mut Canvas, size: [f32; 2]) {
        let [x, y, w, h] = panel(size);
        c.rect(0.0, 0.0, size[0], size[1], SHADE);
        c.rect(x, y, w, h, PANEL);
        let mut line = |text: String, y: f32, wide: f32, color| {
            let fit = (18.0 * wide / text_width(&text, 18.0)).min(18.0);
            c.label(
                text,
                x + 16.0,
                y + (ROW - fit) / 2.0 - 1.0,
                fit,
                color,
                Align::Left,
            );
        };
        line(
            self.dir.display().to_string(),
            y + 4.0,
            w - CANCEL - 40.0,
            HOT,
        );
        let rows = self.rows.iter().skip(self.top as usize).take(shown(size));
        let places: Vec<f32> = (0..rows.len())
            .map(|k| y + 8.0 + ROW * (k + 1) as f32)
            .collect();
        for (r, at) in rows.zip(&places) {
            let label = if r.folder {
                format!("> {}", r.label)
            } else {
                r.label.clone()
            };
            line(label, *at, w - 32.0, TEXT);
        }
        for at in places {
            c.rect(x + 8.0, at, w - 16.0, 1.0, LINE);
        }
        let left = x + w - CANCEL - 4.0;
        c.rect(left, y + 4.0, CANCEL, ROW - 4.0, BUTTON);
        c.label(
            "Cancel",
            left + CANCEL / 2.0,
            y + 9.0,
            18.0,
            TEXT,
            Align::Center,
        );
        if self.rows.len() > shown(size) {
            let all = self.rows.len() as f32;
            let room = h - ROW - 16.0;
            let tall = room * shown(size) as f32 / all;
            c.rect(
                x + w - 6.0,
                y + ROW + 8.0 + room * self.top / all,
                4.0,
                tall,
                BUTTON,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f32; 2] = [1280.0, 800.0];

    fn click(f: &mut Files, label: &str) -> Hit {
        let k = f.rows.iter().position(|r| r.label == label).unwrap();
        let shows = shown(SIZE);
        f.scroll(SIZE, f.rows.len() as f32);
        f.scroll(SIZE, -(k.saturating_sub(shows - 1) as f32));
        let [x, y, ..] = panel(SIZE);
        let at = k - f.top as usize;
        f.press(SIZE, [x + 50.0, y + 8.0 + ROW * (at as f32 + 1.5)])
    }

    #[test]
    fn a_pad_walks_the_folders_and_sees_only_files_it_can_open() {
        let dir = std::env::temp_dir().join(format!("lh-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("packs")).unwrap();
        for f in ["a.PNG", "b.exe", ".c.png", "packs/yard.pak"] {
            std::fs::write(dir.join(f), "").unwrap();
        }
        for k in 0..60 {
            std::fs::write(dir.join(format!("z{k:02}.txt")), "").unwrap();
        }
        let mut f = Files::open(For::Import, dir.clone());
        let first: Vec<_> = f.rows.iter().take(3).map(|r| &r.label[..]).collect();
        assert_eq!(first, ["Up a folder", "packs", "a.PNG"]);
        assert_eq!(f.rows.len(), 63);
        assert_eq!(click(&mut f, "z59.txt"), Hit::Picked(dir.join("z59.txt")));
        assert_eq!(click(&mut f, "packs"), Hit::Stays);
        std::fs::write(dir.join("packs/b.png"), "").unwrap();
        std::fs::write(dir.join("packs/c.png"), "").unwrap();
        f.list();
        assert_eq!(
            click(&mut f, "Import all 2 pictures here"),
            Hit::All(vec![dir.join("packs/b.png"), dir.join("packs/c.png")])
        );
        assert_eq!(
            click(&mut f, "yard.pak"),
            Hit::Picked(dir.join("packs/yard.pak"))
        );
        assert_eq!(click(&mut f, "Up a folder"), Hit::Stays);
        assert_eq!(f.dir, dir);
        let [x, y, w, _] = panel(SIZE);
        assert_eq!(f.press(SIZE, [x + w - 50.0, y + 10.0]), Hit::Closed);
        assert_eq!(f.press(SIZE, [2.0, 2.0]), Hit::Stays);

        assert_eq!(unused(&dir, "new.png"), dir.join("new.png"));
        assert_eq!(unused(&dir, "a.PNG"), dir.join("a-2.PNG"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
