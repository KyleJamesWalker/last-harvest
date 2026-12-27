//! Publishing a mod pack of the player's own: it is read and checked on a thread, copied out as the folder the store
//! takes, and handed over. `published.txt` beside the save keeps which item each pack is.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use last_harvest_game::{Audience, Game, License, OwnPack, PackWords, PublishAsk, Sending};
use last_harvest_pack::{self as pack, Pak, card::Kind};
use last_harvest_platform::{self as platform, Draft, Ledger, Platform};

use crate::{log, pak, shot};

const LEDGER: &str = "published.txt";
const SENDING: &str = "publishing";
const LOCK: &str = "publishing.lock";
const PICTURE: &str = "publishing.png";
const PICTURE_SIDE: u32 = 512;
const TITLE_MAX: usize = 60;
const CLOSED: &str = "The store can't take packs now.";

/// The one pack on its way.
pub struct Desk {
    /// The save's folder.
    dir: PathBuf,
    job: Option<Job>,
    sending: Option<Sending>,
    /// The item last published.
    number: Option<u64>,
}

enum Job {
    Checking(Receiver<Result<Ready, String>>),
    Sending(Held, String, Entry),
}

/// A pack that passed, what is known of it once it is up, and the folder it waits in.
struct Ready {
    draft: Draft,
    held: Held,
    key: String,
    entry: Entry,
}

/// The copied folder, this game's alone until it is dropped.
struct Held {
    dir: PathBuf,
    _lock: File,
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.dir.join(SENDING));
        let _ = fs::remove_file(self.dir.join(PICTURE));
    }
}

impl Desk {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            job: None,
            sending: None,
            number: None,
        }
    }

    /// Does what the page asks and tells it how the pack is going; once a frame.
    pub fn turn(&mut self, game: &mut Game, platform: &mut dyn Platform) {
        game.set_publishes(platform.publishes());
        match game.take_publish_ask() {
            Some(PublishAsk::List) => game.set_own_packs(own_packs(&self.dir)),
            Some(PublishAsk::Send(file, words)) => self.send(file, words),
            Some(PublishAsk::See) => {
                if let Some(number) = self.number {
                    platform.open_item(number);
                }
            }
            Some(PublishAsk::Terms) => platform.open_terms(),
            None => {}
        }
        if let Some(sending) = self.step(platform) {
            game.set_sending(sending);
        }
    }

    /// Starts to check the pack in this file of the mods folder.
    pub fn send(&mut self, file: String, words: PackWords) {
        if self.job.is_some() {
            return;
        }
        match check(self.dir.clone(), file, words) {
            Ok(told) => self.job = Some(Job::Checking(told)),
            Err(why) => self.sending = Some(Sending::Failed(why)),
        }
    }

    /// Moves the pack on, and says how it is going if that changed.
    pub fn step(&mut self, platform: &mut dyn Platform) -> Option<Sending> {
        let was = self.sending.take();
        let mut now = was.clone();
        self.job = match self.job.take() {
            Some(Job::Checking(told)) => match told.try_recv() {
                Err(TryRecvError::Empty) => {
                    now = Some(Sending::Checking);
                    Some(Job::Checking(told))
                }
                Err(TryRecvError::Disconnected) => {
                    now = Some(Sending::Failed("Its files can't be read.".into()));
                    None
                }
                Ok(Err(why)) => {
                    now = Some(Sending::Failed(why));
                    None
                }
                Ok(Ok(Ready {
                    draft,
                    held,
                    key,
                    entry,
                })) => {
                    if platform.publish(draft) {
                        now = Some(Sending::On(None));
                        Some(Job::Sending(held, key, entry))
                    } else {
                        now = Some(Sending::Failed(CLOSED.into()));
                        None
                    }
                }
            },
            Some(Job::Sending(held, key, entry)) => match platform.poll_published() {
                None => {
                    now = Some(Sending::On(platform.sent()));
                    Some(Job::Sending(held, key, entry))
                }
                Some(end) => {
                    now = Some(self.ended(key, entry, end));
                    None
                }
            },
            None => None,
        };
        if let Some(Sending::Failed(why)) = &now
            && now != was
        {
            log!("publish: {why}");
        }
        // An end is told once, so that a page the player has left isn't filled again.
        let ended = self.job.is_none();
        self.sending = now.clone().filter(|_| !ended);
        now.filter(|n| ended || Some(n) != was.as_ref())
    }

    fn ended(
        &mut self,
        key: String,
        mut entry: Entry,
        end: Result<platform::Published, platform::Unpublished>,
    ) -> Sending {
        let mut book = Book {
            dir: self.dir.clone(),
            key,
        };
        match end {
            Ok(p) => {
                self.number = Some(p.number);
                entry.item = Some(p.number);
                if let Err(e) = book.write(Some(entry)) {
                    log!("publish: {e}");
                }
                if p.unsigned {
                    Sending::Hidden
                } else {
                    Sending::Done
                }
            }
            Err(no) => {
                if no.gone
                    && let Err(e) = book.write(None)
                {
                    log!("publish: {e}");
                }
                Sending::Failed(no.why)
            }
        }
    }
}

/// The packs in the mods folder with their keys, in name order; one that doesn't read is left out.
fn own() -> Vec<(String, String, Pak)> {
    let found = pak::read_mods(&mut Vec::new());
    let keys = pak::mod_keys(&found);
    (found.into_iter().zip(keys))
        .map(|((file, p), key)| (file, key, p))
        .collect()
}

fn own_packs(dir: &Path) -> Vec<OwnPack> {
    let past = load(dir).unwrap_or_default();
    own()
        .into_iter()
        .map(|(file, key, p)| {
            let past = past.get(&key).cloned().unwrap_or_default();
            let named = || {
                let name = p.name().or(p.id());
                name.unwrap_or(file.strip_suffix(".pak").unwrap_or(&file))
                    .chars()
                    .take(TITLE_MAX)
                    .collect()
            };
            OwnPack {
                words: past.words.unwrap_or_else(|| PackWords {
                    title: named(),
                    ..PackWords::default()
                }),
                published: past.item.is_some(),
                file,
            }
        })
        .collect()
}

fn check(
    dir: PathBuf,
    file: String,
    words: PackWords,
) -> Result<Receiver<Result<Ready, String>>, String> {
    let (tell, told) = channel();
    std::thread::Builder::new()
        .name("publish".into())
        .spawn(move || {
            let _ = tell.send(prepare(dir, &file, words));
        })
        .map_err(|e| e.to_string())?;
    Ok(told)
}

fn prepare(dir: PathBuf, file: &str, words: PackWords) -> Result<Ready, String> {
    let (_, key, p) = own()
        .into_iter()
        .find(|(f, ..)| f == file)
        .ok_or("It's no longer in the mods folder, or doesn't read.")?;
    let p = pak::read_mod(Ok(p))?;
    let tags = tags(&p);
    refuse(&p, &tags)?;
    let was = load(&dir)?.remove(&key).unwrap_or_default();

    let copy = |e: std::io::Error| format!("It can't be copied: {e}");
    fs::create_dir_all(&dir).map_err(copy)?;
    let lock = File::create(dir.join(LOCK)).map_err(copy)?;
    if lock.try_lock().is_err() {
        return Err("Another running game is publishing a pack.".into());
    }
    let folder = dir.join(SENDING);
    match fs::symlink_metadata(&folder) {
        Ok(m) if !m.is_dir() => return Err(format!("{SENDING} beside the save isn't a folder.")),
        Ok(_) => fs::remove_dir_all(&folder).map_err(copy)?,
        Err(_) => {}
    }
    let held = Held {
        dir: dir.clone(),
        _lock: lock,
    };
    let sent = lay(&p, &folder)?;

    let png = picture(&p)?;
    let picture = dir.join(PICTURE);
    fs::write(&picture, &png).map_err(copy)?;
    let picture_print = hex(&png);

    // An item whose upload failed has a number but no words yet, so it needs them all.
    let new = |same: bool| was.item.is_none() || was.words.is_none() || !same;
    let old = was.words.clone().unwrap_or_default();
    let draft = Draft {
        title: new(old.title == words.title).then(|| words.title.clone()),
        about: new((&old.about, old.license) == (&words.about, words.license))
            .then(|| about(&words)),
        audience: new(old.audience == words.audience).then_some(match words.audience {
            Audience::Everyone => platform::Audience::Everyone,
            Audience::Friends => platform::Audience::Friends,
            Audience::OnlyMe => platform::Audience::OnlyMe,
        }),
        mature: new(old.mature == words.mature).then_some(words.mature),
        tags: tags.into_iter().map(String::from).collect(),
        folder,
        picture: new(was.picture.as_ref() == Some(&picture_print)).then_some(picture),
        print: sent,
        ledger: Box::new(Book {
            dir,
            key: key.clone(),
        }),
    };
    let entry = Entry {
        item: None,
        begun: None,
        words: Some(words),
        picture: Some(picture_print),
    };
    Ok(Ready {
        draft,
        held,
        key,
        entry,
    })
}

/// What the item's page says of a pack: the player's words, then its license.
fn about(words: &PackWords) -> String {
    let license = format!("License: {}", words.license.name());
    format!("{}\n\n{license}", words.about).trim().into()
}

/// What a pack holds, as the store's tags.
fn tags(p: &Pak) -> Vec<&'static str> {
    let kinds: [(&str, &[&str]); 6] = [
        ("Zombies", &[pack::ENEMY_CARDS]),
        ("Players", &[pack::PLAYER_CARDS]),
        ("Props", &[pack::PROPS]),
        ("Maps", &[pack::MAPS, pack::FARMS]),
        ("Sounds", &[pack::SOUNDS]),
        ("Art", &[pack::SPRITES]),
    ];
    let paths = p.paths();
    let mut tags: Vec<_> = kinds
        .into_iter()
        .filter(|(_, dirs)| {
            (paths.iter()).any(|path| {
                dirs.iter()
                    .any(|d| path.len() > d.len() && path.starts_with(d))
            })
        })
        .map(|(tag, _)| tag)
        .collect();
    if (paths.iter()).any(|f| f.starts_with(pack::ADD) || last_harvest_game::TABLES.contains(f)) {
        tags.push("Rules");
    }
    tags
}

/// Refuses what may not be handed on: the game's own data, and anything in it that a pack copied whole.
fn refuse(p: &Pak, tags: &[&str]) -> Result<(), String> {
    if p.get(pack::ATLAS).is_some() || p.version().is_some() && p.id().is_none() {
        return Err("It holds the game's own art, which can't be shared.".into());
    }
    if tags.is_empty() {
        return Err("There's nothing in it the game can read.".into());
    }
    let own = pak::own_prints()?;
    for path in p.paths() {
        let bytes = p.get(path).unwrap_or_default();
        if pak::prints(path, bytes).iter().any(|h| own.contains(h)) {
            return Err(format!(
                "{path} is one of the game's own files, which can't be shared."
            ));
        }
    }
    Ok(())
}

/// Writes what the game reads of `p` as a folder, checks that it reads back as the same pack, and returns its print.
fn lay(p: &Pak, folder: &Path) -> Result<String, String> {
    let unread = p.unread();
    let mut paths = p.paths();
    paths.retain(|f| !unread.contains(f));
    let mut all = Vec::new();
    for path in &paths {
        let plain = |part: &str| !part.is_empty() && !part.starts_with('.');
        if !path.split('/').all(plain) || path.contains(['\\', ':']) {
            return Err(format!("{path} isn't a name a store can keep."));
        }
        let bytes = p.get(path).unwrap_or_default();
        let to = folder.join(path);
        fs::create_dir_all(to.parent().unwrap_or(folder))
            .and_then(|()| fs::write(&to, bytes))
            .map_err(|e| format!("It can't be copied: {e}"))?;
        all.extend_from_slice(path.as_bytes());
        all.push(0);
        all.extend_from_slice(&pak::hash_of(bytes));
    }
    let back = pak::read_mod(Pak::read_folder(folder))?;
    if back.paths() != paths || paths.iter().any(|f| back.get(f) != p.get(f)) {
        return Err("Two of its files have the same name.".into());
    }
    Ok(hex(&all))
}

fn hex(bytes: &[u8]) -> String {
    pak::hash_of(bytes).iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// A picture for the store's page: up to four of the pack's own cards and props on a dark board, never the game's art.
fn picture(p: &Pak) -> Result<Vec<u8>, String> {
    let mut p = p.clone();
    let mut figures = Vec::new();
    for (dir, kind) in [
        (pack::ENEMY_CARDS, Some(Kind::Enemy)),
        (pack::PLAYER_CARDS, Some(Kind::Player)),
        (pack::PROPS, None),
    ] {
        for (name, bytes) in p.take_dir(dir) {
            let card = match kind {
                Some(kind) => pack::card::read_as(kind, &name, &bytes),
                None => pack::prop::read(&name, &bytes),
            };
            let Ok(card) = card else { continue };
            let across = match kind {
                Some(_) => card.frame[0] * 3,
                None => {
                    let fields = last_harvest_game::prop_fields(&card.text)?;
                    card.sheet.len() as u32 / 4 / fields.sheet_h(card.frame[1]).max(1)
                }
            };
            figures.push((card.frame, across, card.sheet));
        }
    }
    figures.truncate(4);

    let side = PICTURE_SIDE;
    let mut out = vec![0; (side * side * 4) as usize];
    let mut put = |x: u32, y: u32, c: [u8; 4]| {
        let at = ((y * side + x) * 4) as usize;
        out[at..at + 4].copy_from_slice(&c);
    };
    let (edge, back) = ([70, 52, 36, 255], [28, 24, 26, 255]);
    for y in 0..side {
        for x in 0..side {
            let rim = x.min(y).min(side - 1 - x).min(side - 1 - y) < 16;
            put(x, y, if rim { edge } else { back });
        }
    }
    let cols = if figures.len() > 1 { 2 } else { 1 };
    let rows = figures.len().div_ceil(2).max(1) as u32;
    let (cw, ch) = ((side - 64) / cols, (side - 64) / rows);
    for (i, ([w, h], across, sheet)) in figures.iter().enumerate() {
        let (w, h) = (*w, *h);
        // The most pixels a figure's own pixel covers, or how many of its pixels one covers.
        let up = ((cw - 16) / w).min((ch - 16) / h);
        let down = w.div_ceil(cw - 16).max(h.div_ceil(ch - 16));
        let (dw, dh) = if up > 0 {
            (w * up, h * up)
        } else {
            (w / down, h / down)
        };
        let (col, row) = (i as u32 % cols, i as u32 / cols);
        let (x0, y0) = (32 + col * cw + (cw - dw) / 2, 32 + row * ch + ch - 8 - dh);
        for y in 0..dh {
            for x in 0..dw {
                let (sx, sy) = (x * w / dw, y * h / dh);
                let at = ((sy * across + sx) * 4) as usize;
                if let Some(&[r, g, b, a]) = sheet.get(at..at + 4)
                    && a > 127
                {
                    put(x0 + x, y0 + y, [r, g, b, 255]);
                }
            }
        }
    }
    shot::png(side, &out).map_err(|e| e.to_string())
}

/// What `published.txt` says of one pack.
#[derive(Clone, Debug, Default, PartialEq)]
struct Entry {
    item: Option<u64>,
    /// When an item was asked for, in Unix seconds, until one is known to have come of it.
    begun: Option<u64>,
    words: Option<PackWords>,
    /// The print of the picture last sent.
    picture: Option<String>,
}

const AUDIENCES: [(Audience, &str); 3] = [
    (Audience::Everyone, "everyone"),
    (Audience::Friends, "friends"),
    (Audience::OnlyMe, "only-me"),
];

/// Every pack's entry by its key. A file that can't be read is an error, never an empty one: a pack in it would be
/// published twice.
fn load(dir: &Path) -> Result<BTreeMap<String, Entry>, String> {
    let bad =
        |e: &dyn std::fmt::Display| format!("{} can't be read: {e}", dir.join(LEDGER).display());
    match fs::read_to_string(dir.join(LEDGER)) {
        Ok(text) => parse(&text).map_err(|e| bad(&e)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(bad(&e)),
    }
}

fn parse(text: &str) -> Result<BTreeMap<String, Entry>, String> {
    let mut all = BTreeMap::new();
    let mut at: Option<&mut Entry> = None;
    for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.is_empty()) {
        let bad = || format!("line {}", i + 1);
        if let Some(key) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            at = Some(all.entry(key.to_string()).or_default());
            continue;
        }
        let entry = at.as_deref_mut().ok_or_else(bad)?;
        let (name, value) = line.split_once(' ').unwrap_or((line, ""));
        match name {
            "item" => entry.item = Some(value.parse().map_err(|_| bad())?),
            "begun" => entry.begun = Some(value.parse().map_err(|_| bad())?),
            "picture" => entry.picture = Some(value.into()),
            _ => {
                let words = entry.words.get_or_insert_default();
                match name {
                    "title" => words.title = value.into(),
                    "about" => words.about = value.into(),
                    "audience" => {
                        let found = AUDIENCES.iter().find(|(_, n)| *n == value);
                        words.audience = found.ok_or_else(bad)?.0;
                    }
                    "license" => {
                        let found = License::ALL.into_iter().find(|l| l.name() == value);
                        words.license = found.ok_or_else(bad)?;
                    }
                    "mature" => words.mature = value == "yes",
                    _ => return Err(bad()),
                }
            }
        }
    }
    Ok(all)
}

fn text_of(all: &BTreeMap<String, Entry>) -> String {
    let mut out = String::new();
    for (key, e) in all {
        let mut lines: Vec<(&str, String)> = Vec::new();
        lines.extend(e.item.map(|n| ("item", n.to_string())));
        lines.extend(e.begun.map(|n| ("begun", n.to_string())));
        lines.extend(e.picture.clone().map(|p| ("picture", p)));
        if let Some(w) = &e.words {
            let seen = AUDIENCES.iter().find(|(a, _)| *a == w.audience);
            lines.push(("title", w.title.clone()));
            lines.push(("about", w.about.clone()));
            lines.push(("audience", seen.map_or("only-me", |(_, n)| n).into()));
            lines.push(("license", w.license.name().into()));
            lines.push(("mature", if w.mature { "yes" } else { "no" }.into()));
        }
        let _ = writeln!(out, "[{key}]");
        for (name, value) in lines {
            let _ = writeln!(out, "{name} {value}");
        }
    }
    out
}

/// One pack's place in the ledger, read afresh each time.
struct Book {
    dir: PathBuf,
    key: String,
}

impl Book {
    fn entry(&self) -> Entry {
        load(&self.dir)
            .ok()
            .and_then(|mut all| all.remove(&self.key))
            .unwrap_or_default()
    }

    fn write(&mut self, entry: Option<Entry>) -> Result<(), String> {
        let mut all = load(&self.dir)?;
        match entry {
            Some(e) => all.insert(self.key.clone(), e),
            None => all.remove(&self.key),
        };
        let part = self.dir.join(format!("{LEDGER}.part"));
        File::create(&part)
            .and_then(|mut f| {
                f.write_all(text_of(&all).as_bytes())?;
                f.sync_all()
            })
            .and_then(|()| fs::rename(&part, self.dir.join(LEDGER)))
            .map_err(|e| format!("{LEDGER}: {e}"))
    }
}

impl Ledger for Book {
    fn number(&self) -> Option<u64> {
        self.entry().item
    }

    fn begun(&self) -> Option<SystemTime> {
        UNIX_EPOCH.checked_add(Duration::from_secs(self.entry().begun?))
    }

    fn taken(&self) -> Vec<u64> {
        let all = load(&self.dir).unwrap_or_default();
        let others = all.iter().filter(|(key, _)| **key != self.key);
        others.filter_map(|(_, e)| e.item).collect()
    }

    fn begin(&mut self) -> Result<(), String> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        self.write(Some(Entry {
            begun: Some(now.unwrap_or_default().as_secs()),
            ..Entry::default()
        }))
    }

    fn cancel(&mut self) -> Result<(), String> {
        self.write(None)
    }

    fn keep(&mut self, number: u64) -> Result<(), String> {
        let was = Some(self.entry()).filter(|e| e.item == Some(number));
        self.write(Some(Entry {
            item: Some(number),
            begun: None,
            ..was.unwrap_or_default()
        }))
    }
}
