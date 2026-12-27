//! The kinds of zombie, read from `enemies.txt` and from enemy cards.

use super::Look;
use crate::art::{self, ATLAS_H, ATLAS_W, Art};
use crate::data::Card;
use crate::detail::Detail;
use crate::sets::PerSet;
use crate::strings::{Words, language_line};
use crate::style::{Depth, FIGURE_DEPTH, Style};

#[derive(Clone)]
pub struct Enemy {
    pub id: String,
    pub name: Words,
    /// A sentence on what to expect of it, for the Enemies page; empty when it has none.
    pub about: Words,
    pub look: Look,
    pub hp: f32,
    pub speed: f32,
    pub damage: f32,
    pub xp: u32,
    /// Divides knockback.
    pub mass: f32,
    pub gibs: u32,
    pub sound: String,
    pub after: f32,
    pub chance: f32,
    pub per_minute: f32,
    /// Times its speed within tuning.txt's charge reach of the player; 1 for none.
    pub charge: f32,
    /// How near it stops to spit at the player, in pixels; 0 for a biter that closes in.
    pub ranged: f32,
    /// The effects.txt section its shot plays.
    pub shot: String,
    /// How fast its shot flies, in pixels a second, and the seconds between two; 0 for tuning.txt's.
    pub shot_speed: f32,
    pub shot_every: f32,
    /// Seconds above ground before it digs back under; 0 for one that never burrows.
    pub burrow: f32,
    /// The share of its bite it lands while still climbing out of the ground; 0 for harmless until it's out.
    pub rise_bite: f32,
    /// Its own blood color, else effects.txt's.
    pub blood: Option<[u8; 3]>,
    pub heavy: bool,
    /// It came from an enemy card rather than `enemies.txt`.
    pub from_card: bool,
    /// The game's own pack brought it, not a mod or a card the player added.
    pub built_in: bool,
}

impl Enemy {
    /// Whether it can arrive `minutes` into the night, given a roll from 0 to 1.
    pub fn arrives(&self, minutes: f32, roll: f32) -> bool {
        minutes >= self.after && roll < self.chance + self.per_minute * minutes
    }
}

/// A kind's part in a night, by `Roster::arrivals`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrivals {
    pub from: f32,
    pub least: f32,
    pub most: f32,
}

pub struct Roster {
    pub enemies: Vec<Enemy>,
    pub leader: usize,
    pub harvester: usize,
}

/// The most kinds a roster holds, so a save can keep the ones turned off as bits.
const MAX_KINDS: usize = 64;
/// The most frames a walk cycle can have.
pub const MAX_WALK: usize = 8;
/// The most frames the player's own walk can have, the standing one included.
pub const MAX_PLAYER_WALK: usize = 2 * MAX_WALK;
/// What a sprite of each facing's attack frames is called, after its zombie's name.
pub const ATTACK_PARTS: [&str; 3] = ["ATKFRONT", "ATKSIDE", "ATKBACK"];
/// The most pixels a side of a card's frame can be.
pub const MAX_FRAME: u32 = 64;
/// A card frame's most texture pixels a side, so a detailed card still fits the atlas's card rows.
pub const MAX_TEXTURE_FRAME: u32 = 128;

/// A card frame's most texture pixels a side at this detail.
pub fn card_frame_most(detail: Detail) -> u32 {
    (MAX_FRAME * detail.texels as u32).min(MAX_TEXTURE_FRAME)
}

/// Whether a card can be drawn at this detail: finer than 2, its frames would be too small.
pub fn card_takes(detail: Detail) -> bool {
    detail.is_old() || detail.texels <= 4
}
const PAD: u16 = 1;
/// The farthest a ranged kind spits from, in pixels, and the longest a burrower stays up, in seconds.
pub const RANGED_MAX: f32 = 160.0;
pub const BURROW_MAX: f32 = 60.0;
/// The effects.txt section a ranged kind's shot plays when it names none.
pub const SPIT: &str = "spit";
/// The slowest and fastest a kind's own shot flies, in pixels a second, and the least and most seconds between two.
pub const SHOT_SPEED: [f32; 2] = [20.0, 300.0];
pub const SHOT_EVERY: [f32; 2] = [0.5, 30.0];

/// `v` held to `range`, or 0 for the game's own.
fn bounded(v: f32, [least, most]: [f32; 2]) -> f32 {
    if v == 0.0 { 0.0 } else { v.clamp(least, most) }
}
/// The longest `about` can be, so it fits the menus in a few lines.
pub const ABOUT_MAX: usize = 80;

/// An `about` line's text, checked: 1 to `ABOUT_MAX` of the characters the game's font draws.
pub(super) fn about(text: &str) -> Result<String, String> {
    if text.is_empty() {
        return Err("about needs a sentence after it".into());
    }
    font_line("about", text, ABOUT_MAX)
}

/// A line of text `key` sets, checked: at most `max` of the characters the game's font draws, without the `#` that
/// would start a comment when it's written back.
pub(super) fn font_line(key: &str, text: &str, max: usize) -> Result<String, String> {
    if let Some(c) = text
        .chars()
        .find(|&c| !crate::font::drawable(c) || c == '#')
    {
        return Err(format!(
            "{key} uses Latin letters, digits, spaces and plain punctuation, not {c:?}"
        ));
    }
    match text.chars().count() {
        n if n > max => Err(format!("{key} is at most {max} characters, not {n}")),
        _ => Ok(text.to_string()),
    }
}

impl Roster {
    pub fn index(&self, id: &str) -> Option<usize> {
        self.enemies.iter().position(|e| e.id == id)
    }

    /// The kind that arrives `minutes` into the night for a roll from 0 to 1: the first whose chance is above it,
    /// skipping kinds in the `off` mask, else the last kind left on. With every kind off, none are skipped.
    pub fn pick(&self, minutes: f32, roll: f32, off: u64) -> usize {
        let off = if self.all_off(off) { 0 } else { off };
        let on = |i: &usize| off & 1 << i == 0;
        let all = 0..self.enemies.len();
        all.clone()
            .filter(on)
            .find(|&i| self.enemies[i].arrives(minutes, roll))
            .or_else(|| all.rev().find(on))
            .unwrap_or(self.common())
    }

    pub fn all_off(&self, off: u64) -> bool {
        (0..self.enemies.len()).all(|i| off & 1 << i != 0)
    }

    /// The share of spawns each kind takes `minutes` into the night, by `pick`'s rule: each kind left on takes the
    /// rolls between the highest chance above it and its own, and the last kind on takes every roll the rest miss.
    pub fn shares(&self, minutes: f32, off: u64) -> Vec<f32> {
        let off = if self.all_off(off) { 0 } else { off };
        let mut out = vec![0.0; self.enemies.len()];
        let mut covered = 0.0f32;
        for (i, e) in self
            .enemies
            .iter()
            .enumerate()
            .filter(|(i, _)| off & 1 << i == 0)
        {
            let chance = if minutes >= e.after {
                (e.chance + e.per_minute * minutes).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if chance > covered {
                out[i] = chance - covered;
                covered = chance;
            }
        }
        let last = (0..self.enemies.len())
            .rev()
            .find(|i| off & 1 << i == 0)
            .unwrap_or(self.common());
        out[last] += 1.0 - covered;
        out
    }

    /// When kind `i` starts to arrive over a night of `night` minutes and its least and most share of spawns from
    /// then on, or None when it never does.
    pub fn arrivals(&self, i: usize, night: f32, off: u64) -> Option<Arrivals> {
        const STEPS: usize = 120;
        let mut minutes: Vec<f32> = (0..=STEPS)
            .map(|k| k as f32 * night / STEPS as f32)
            .chain(self.enemies.iter().map(|e| e.after).filter(|&m| m < night))
            .collect();
        minutes.sort_by(f32::total_cmp);
        let shares: Vec<(f32, f32)> = minutes
            .into_iter()
            .map(|m| (m, self.shares(m, off)[i]))
            .skip_while(|&(_, s)| s <= 0.0)
            .collect();
        let &(from, first) = shares.first()?;
        let (least, most) = shares
            .iter()
            .fold((first, first), |(l, m), &(_, s)| (l.min(s), m.max(s)));
        Some(Arrivals { from, least, most })
    }

    /// The last kind, which the list ends on for every roll the others miss.
    pub fn common(&self) -> usize {
        self.enemies.len() - 1
    }

    /// Adds the cards' kinds: one sharing an id takes that kind's place, and a new one goes just before the last
    /// kind, so the list still ends on the file's own.
    fn with(mut self, cards: &[Entry]) -> Self {
        let mut leader = self.enemies[self.leader].id.clone();
        let mut harvester = self.enemies[self.harvester].id.clone();
        for card in cards {
            let e = Enemy {
                from_card: true,
                ..card.enemy.clone()
            };
            if card.leader {
                leader = e.id.clone();
            }
            if card.harvester {
                harvester = e.id.clone();
            }
            match self.index(&e.id) {
                Some(i) => self.enemies[i] = e,
                None => self.enemies.insert(self.common(), e),
            }
        }
        self.leader = self.index(&leader).unwrap_or(0);
        self.harvester = self.index(&harvester).unwrap_or(0);
        self
    }
}

/// The kinds a save turns off, read from comma-separated ids as a mask by place in the roster.
pub fn off_from_ids(text: &str) -> u64 {
    text.split(',')
        .filter_map(|id| roster().index(id.trim()))
        .fold(0, |m, i| m | 1 << i)
}

pub fn off_ids(off: u64) -> String {
    let r = roster();
    (0..r.enemies.len())
        .filter(|i| off & 1 << i != 0)
        .map(|i| r.enemies[i].id.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

static CARDS: PerSet<Vec<Entry>> = PerSet::new();

/// The zombies in the shipped file, with the installed cards.
pub fn roster() -> &'static Roster {
    static ROSTER: PerSet<Roster> = PerSet::new();
    ROSTER.get_or_init(|| {
        let base = parse(&crate::data::enemies()).unwrap_or_else(|e| panic!("enemies.txt:{e}"));
        base.with(CARDS.get().map_or(&[], Vec::as_slice))
    })
}

pub fn kind_ids() -> Vec<String> {
    roster().enemies.iter().map(|e| e.id.clone()).collect()
}

fn frames<const N: usize>(name: &str) -> Result<[Art; N], String> {
    let (_, frames) = art::ALL
        .iter()
        .find(|(n, _)| *n == name)
        .ok_or_else(|| format!(" no sprite called {name}"))?;
    <[Art; N]>::try_from(*frames)
        .map_err(|_| format!(" {name} has {} frames, not {N}", frames.len()))
}

fn look(prefix: &str) -> Result<Look, String> {
    let walk = |facing: &str| {
        let name = format!("{prefix}_{facing}");
        let (_, frames) = art::ALL
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| format!(" no sprite called {name}"))?;
        if !(1..=MAX_WALK).contains(&frames.len()) {
            return Err(format!(
                " {name} has {} frames, but a walk has 1 to {MAX_WALK}",
                frames.len()
            ));
        }
        Ok(frames.to_vec())
    };
    Ok(Look {
        walk: [walk("FRONT")?, walk("SIDE")?, walk("BACK")?],
        flash: frames(&format!("{prefix}_FLASH"))?,
        hurt: frames(&format!("{prefix}_HURT"))?,
        dead: frames(&format!("{prefix}_DEAD")).ok(),
        blink: Default::default(),
        aim: Default::default(),
        attack: match ATTACK_PARTS.map(walk) {
            [Ok(front), Ok(side), Ok(back)] => [front, side, back],
            _ => Default::default(),
        },
        style: Style::default(),
    })
}

/// How many frames the editor should let a sprite have, when the game needs a set number or range: a hurt,
/// dead or zombie's flash sprite holds one per facing, a walk and an attack have 1 to `MAX_WALK`, the player's walk
/// up to `MAX_PLAYER_WALK`, and their flash and shooting sprites one per facing or per walking frame.
pub fn frame_limits(name: &str) -> Option<(usize, usize)> {
    let (prefix, part) = name.rsplit_once('_')?;
    let zombie = || {
        entries(&crate::data::enemies())
            .ok()?
            .into_iter()
            .find(|e| e.look.as_ref().is_some_and(|(_, p)| p == prefix))
    };
    match part {
        "FLASH" | "SHOOT" if prefix == "PLAYER" => Some((3, 3 * MAX_PLAYER_WALK)),
        "FLASH" | "HURT" | "DEAD" if prefix == "PLAYER" || zombie().is_some() => Some((3, 3)),
        "FRONT" | "SIDE" | "BACK" if prefix == "PLAYER" => Some((1, MAX_PLAYER_WALK)),
        "FRONT" | "SIDE" | "BACK" if zombie().is_some() => Some((1, MAX_WALK)),
        p if ATTACK_PARTS.contains(&p) && zombie().is_some() => Some((1, MAX_WALK)),
        _ => None,
    }
}

/// One `[id]` section: the kind, the line and name of its `look`, and whether it leads hordes or dresses the Harvester.
#[derive(Clone)]
struct Entry {
    enemy: Enemy,
    look: Option<(usize, String)>,
    leader: bool,
    harvester: bool,
    /// Walk frames per facing on a card's sheet.
    walk: usize,
    /// Attack frames per facing on a card's sheet, 0 for none.
    attack: usize,
    /// The card's file name, empty for a kind in `enemies.txt`.
    card: String,
}

fn entries(text: &str) -> Result<Vec<Entry>, String> {
    let mut entries: Vec<Entry> = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(id) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if entries.iter().any(|e| e.enemy.id == id) {
                return Err(format!("{n}: [{id}] appears twice"));
            }
            let blank = Look {
                walk: std::array::from_fn(|_| vec![art::WHITE; 3]),
                flash: [art::WHITE; 3],
                hurt: [art::WHITE; 3],
                dead: None,
                blink: Default::default(),
                aim: Default::default(),
                attack: Default::default(),
                style: Style::default(),
            };
            let enemy = Enemy {
                id: id.to_string(),
                name: id.into(),
                about: Words::default(),
                look: blank,
                hp: 10.0,
                speed: 20.0,
                damage: 10.0,
                xp: 1,
                mass: 1.0,
                gibs: 9,
                sound: format!("kill-{id}"),
                after: 0.0,
                chance: 1.0,
                per_minute: 0.0,
                charge: 1.0,
                ranged: 0.0,
                shot: SPIT.into(),
                shot_speed: 0.0,
                shot_every: 0.0,
                burrow: 0.0,
                rise_bite: 1.0,
                blood: None,
                heavy: false,
                from_card: false,
                built_in: true,
            };
            entries.push(Entry {
                enemy,
                look: None,
                leader: false,
                harvester: false,
                walk: 3,
                attack: 0,
                card: String::new(),
            });
            continue;
        }
        let Some(entry) = entries.last_mut() else {
            return Err(format!("{n}: expected an [enemy] first"));
        };
        let e = &mut entry.enemy;
        let (key, rest) = line
            .split_once(char::is_whitespace)
            .map(|(k, r)| (k, r.trim()))
            .unwrap_or((line, ""));
        let (word, code) = language_line(key);
        let number = || {
            rest.parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0)
                .ok_or_else(|| format!("{n}: {key} is a number, not {rest:?}"))
        };
        match key {
            _ if word == "name" => e.name.set(code, rest.to_string()),
            _ if word == "about" => {
                let text = about(rest).map_err(|err| format!("{n}: {err}"))?;
                e.about.set(code, text);
            }
            "look" => entry.look = Some((n, rest.to_string())),
            "hp" => e.hp = number()?,
            "speed" => e.speed = number()?,
            "damage" => e.damage = number()?,
            "xp" => e.xp = number()? as u32,
            "mass" => e.mass = number()?.max(0.1),
            "gibs" => e.gibs = number()? as u32,
            "sound" => e.sound = rest.to_string(),
            "after" => e.after = number()?,
            "chance" => e.chance = number()?,
            "per_minute" => e.per_minute = number()?,
            "charge" => e.charge = number()?.clamp(0.1, 10.0),
            "ranged" => e.ranged = number()?.min(RANGED_MAX),
            "shot" if super::effects::is_name(rest) => e.shot = rest.to_string(),
            "shot" => {
                return Err(format!(
                    "{n}: shot names an effects.txt section, such as {SPIT}"
                ));
            }
            "shot_speed" => e.shot_speed = bounded(number()?, SHOT_SPEED),
            "shot_every" => e.shot_every = bounded(number()?, SHOT_EVERY),
            "burrow" => e.burrow = number()?.min(BURROW_MAX),
            "rise_bite" => e.rise_bite = number()?,
            "depth" | "outline" => {
                let read = e.look.style.read(key, rest).unwrap_or(Ok(()));
                read.map_err(|err| format!("{n}: {err}"))?;
            }
            "blood" => {
                e.blood = Some(
                    crate::paint::hex(rest)
                        .filter(|_| rest.bytes().all(|b| b.is_ascii_hexdigit()))
                        .ok_or_else(|| {
                            format!("{n}: blood is a color as RRGGBB, such as 7AA062, not {rest:?}")
                        })?,
                )
            }
            "walk" | "attack" => {
                let frames = rest
                    .parse()
                    .ok()
                    .filter(|n| (1..=MAX_WALK).contains(n))
                    .ok_or_else(|| format!("{n}: {key} is 1 to {MAX_WALK} frames, not {rest:?}"))?;
                if key == "walk" {
                    entry.walk = frames;
                } else {
                    entry.attack = frames;
                }
            }
            "heavy" if rest.is_empty() => e.heavy = true,
            "leader" if rest.is_empty() => entry.leader = true,
            "harvester" if rest.is_empty() => entry.harvester = true,
            _ => return Err(format!("{n}: [{}] has no setting {key:?}", e.id)),
        }
    }
    Ok(entries)
}

/// Reads the enemy file; an error names the line.
pub fn parse(text: &str) -> Result<Roster, String> {
    let entries = entries(text)?;
    if entries.is_empty() || entries.len() > MAX_KINDS {
        return Err(format!(
            " {} enemies, but there can be 1 to {MAX_KINDS}",
            entries.len()
        ));
    }
    let leader = entries.iter().position(|e| e.leader).unwrap_or(0);
    let harvester = entries.iter().position(|e| e.harvester).unwrap_or(0);
    let mut enemies = Vec::new();
    for Entry {
        mut enemy,
        look: at,
        ..
    } in entries
    {
        let (n, prefix) = at.ok_or_else(|| format!(" [{}] has no look", enemy.id))?;
        enemy.look = Look {
            style: enemy.look.style,
            ..look(&prefix).map_err(|err| format!("{n}:{err}"))?
        };
        enemies.push(enemy);
    }
    Ok(Roster {
        leader,
        harvester,
        enemies,
    })
}

/// One card's kind, from its text: a single `enemies.txt` section whose sprites come from the card's sheet.
fn card_entry(text: &str) -> Result<Entry, String> {
    let mut entries = entries(text).map_err(|e| format!("line {e}"))?;
    match (entries.len(), entries.first().and_then(|e| e.look.as_ref())) {
        (1, None) => Ok(entries.remove(0)),
        (1, Some(_)) => Err("a card's sprites come from its sheet, so it has no look".into()),
        (n, _) => Err(format!("a card holds one enemy, not {n}")),
    }
}

/// How a night's spawns split between the kinds: the file's own with these cards added.
pub struct SpawnMix {
    /// Each kind's id and name, in roster order.
    pub kinds: Vec<(String, String)>,
    /// The kinds in the file that a card replaces, by id.
    pub replaced: Vec<String>,
    /// Each kind's share of spawns at each of the minutes asked for, minute by minute.
    pub shares: Vec<Vec<f32>>,
}

/// The spawn mix through the night with `cards` added to the enemy file, at each of `minutes`. Horde leaders
/// and kinds a player turns off aren't counted.
pub fn spawn_mix(cards: &[&str], minutes: &[f32]) -> Result<SpawnMix, String> {
    let base = parse(&crate::data::enemies()).map_err(|e| format!("enemies.txt:{e}"))?;
    let entries = cards
        .iter()
        .map(|t| card_entry(t))
        .collect::<Result<Vec<_>, _>>()?;
    let replaced = entries
        .iter()
        .map(|e| e.enemy.id.clone())
        .filter(|id| base.index(id).is_some())
        .collect();
    let r = base.with(&entries);
    Ok(SpawnMix {
        kinds: r
            .enemies
            .iter()
            .map(|e| (e.id.clone(), e.name.show().to_string()))
            .collect(),
        replaced,
        shares: minutes.iter().map(|&m| r.shares(m, 0)).collect(),
    })
}

/// A card's settings as the game reads them, defaults filled in, for an editor to show.
pub struct CardFields {
    pub id: String,
    pub name: Words,
    /// Empty when the card has no `about`.
    pub about: Words,
    /// Every number a card sets, by key, in `NUMBERS` order.
    pub numbers: Vec<(&'static str, f32)>,
    pub sound: String,
    /// The effects.txt section its shot plays.
    pub shot: String,
    /// Its own blood color, or None for effects.txt's.
    pub blood: Option<[u8; 3]>,
    /// Its style in the 3D view.
    pub style: Style,
    /// Every flag a card sets, by key, in `FLAGS` order.
    pub flags: Vec<(&'static str, bool)>,
    /// Walk frames per facing.
    pub walk: usize,
    /// Attack frames per facing, 0 for none.
    pub attack: usize,
}

impl CardFields {
    /// How many frames across the card's sheet is: its longest row.
    pub fn cols(&self) -> usize {
        self.walk.max(self.attack).max(3)
    }
}

pub const NUMBERS: [&str; 15] = [
    "hp",
    "speed",
    "damage",
    "xp",
    "mass",
    "gibs",
    "after",
    "chance",
    "per_minute",
    "charge",
    "ranged",
    "burrow",
    "rise_bite",
    "shot_speed",
    "shot_every",
];
pub const FLAGS: [&str; 3] = ["heavy", "leader", "harvester"];

/// Reads a card's text as the game would, or says why it can't.
pub fn card_fields(text: &str) -> Result<CardFields, String> {
    let entry = card_entry(text)?;
    let e = &entry.enemy;
    let numbers = [
        e.hp,
        e.speed,
        e.damage,
        e.xp as f32,
        e.mass,
        e.gibs as f32,
        e.after,
        e.chance,
        e.per_minute,
        e.charge,
        e.ranged,
        e.burrow,
        e.rise_bite,
        e.shot_speed,
        e.shot_every,
    ];
    Ok(CardFields {
        id: e.id.clone(),
        name: e.name.clone(),
        about: e.about.clone(),
        numbers: NUMBERS.into_iter().zip(numbers).collect(),
        sound: e.sound.clone(),
        shot: e.shot.clone(),
        blood: e.blood,
        style: e.look.style,
        flags: FLAGS
            .into_iter()
            .zip([e.heavy, entry.leader, entry.harvester])
            .collect(),
        walk: entry.walk,
        attack: entry.attack,
    })
}

/// A card's text with `key` set to `value`, or a flag set when `value` is empty, or the key removed when None.
/// Other lines, comments among them, stay as they were.
pub fn set_card_field(text: &str, key: &str, value: Option<&str>) -> String {
    let line = value.map(|v| {
        if v.is_empty() {
            key.to_string()
        } else {
            format!("{key:<11} {v}")
        }
    });
    let mut out: Vec<String> = Vec::new();
    let mut placed = false;
    for raw in text.lines() {
        let words = raw.split('#').next().unwrap_or("").trim();
        if words.split_whitespace().next() == Some(key) {
            if let Some(l) = line.as_ref().filter(|_| !placed) {
                out.push(l.clone());
            }
            placed = true;
        } else {
            out.push(raw.to_string());
        }
    }
    if let Some(l) = line.filter(|_| !placed) {
        while out.last().is_some_and(|l| l.trim().is_empty()) {
            out.pop();
        }
        out.push(l);
    }
    out.join("\n") + "\n"
}

/// Where a card's frames go in the texture: shelves below the packed sprites, carrying on from `cursor`.
pub(super) fn place(cursor: &mut [u16; 3], [w, h]: [u16; 2]) -> Option<[u16; 2]> {
    let [x, y, shelf] = cursor;
    if *x + w + PAD > ATLAS_W as u16 {
        (*x, *y, *shelf) = (PAD, *y + *shelf + PAD, 0);
    }
    if *y + h > ATLAS_H as u16 {
        return None;
    }
    let at = [*x, *y];
    *x += w + PAD;
    *shelf = (*shelf).max(h);
    Some(at)
}

/// Draws each enemy and player card's frames into the free rows of `atlas` and keeps its kind for the roster and
/// its look for the player; `base` is the enemy file the enemy cards join, `effects` the effects.txt their shots are
/// in, and `built_in` names the ones that come with the game. Returns a line for each card left out.
pub(crate) fn install_cards(
    cards: &[Card],
    players: &[Card],
    props: &[Card],
    sprites: &[crate::data::SpriteFiles],
    (base, effects, built_in): (&str, &str, &[String]),
    atlas: &mut [u8],
) -> Vec<String> {
    let mut cursor = start();
    let (mut notes, mut rects, mut details, mut kept, mut tops) =
        pack(cards, base, effects, atlas, &mut cursor);
    let packed = super::players::pack(players, atlas, &mut cursor, art::RECTS.len() + rects.len());
    notes.extend(packed.notes);
    rects.extend(packed.rects);
    details.extend(packed.detail);
    art::set_added_worn(packed.worn);
    tops.extend(packed.tops);
    let (more, prop_rects, prop_details, named, solids, prop_tops) =
        super::props::pack(props, atlas, &mut cursor, art::RECTS.len() + rects.len());
    art::set_added_solids(solids);
    tops.extend(prop_tops);
    art::set_added_tops(&tops);
    notes.extend(more);
    details.extend(prop_details);
    rects.extend(prop_rects);
    super::props::set_props(named);
    let (more, over_rects, over_details, over) =
        super::overrides::pack(sprites, atlas, &mut cursor, art::RECTS.len() + rects.len());
    notes.extend(more);
    rects.extend(over_rects);
    details.extend(over_details);
    art::set_over(over);
    art::set_added(rects, details);
    for entry in &mut kept {
        entry.enemy.built_in = built_in.contains(&entry.card);
    }
    CARDS.set(kept);
    super::players::install(packed.looks);
    notes
}

/// Where the first card's frames go: the start of the free rows below the packed sprites.
pub(super) fn start() -> [u16; 3] {
    [PAD, art::free_top() + PAD, 0]
}

/// How many rows a card's sheet has, five, six with a dead row or nine with attack rows, if its frames are a size the
/// game draws.
pub(super) fn rows(card: &Card, cols: u32) -> Option<u32> {
    let [fw, fh] = card.frame;
    let row = fw * cols * 4;
    let most = card_frame_most(card.detail);
    let fits = card_takes(card.detail) && (1..=most).contains(&fw) && (1..=most).contains(&fh);
    let down = fh + strip_rows(card);
    [5, 6, 9]
        .into_iter()
        .find(|rows| fits && card.sheet.len() == (row * down * rows) as usize)
}

/// How many of a card's pixels tall each of its Top strips is; 0 for a card without.
fn strip_rows(card: &Card) -> u32 {
    if Depth::painted_in(&card.text) {
        FIGURE_DEPTH * card.detail.texels as u32
    } else {
        0
    }
}

/// Draws the Top strips a card's rows have, each the row's own or, for an attack row without one, its walking row's.
/// Returns each row's place in `rects`, which the caller numbers, or None when there's no room.
pub(super) fn draw_strips(
    card: &Card,
    (cols, rows): (u32, u32),
    cursor: &mut [u16; 3],
    atlas: &mut [u8],
    rects: &mut Vec<[u16; 4]>,
) -> Option<Vec<Option<usize>>> {
    let ([fw, fh], tall) = (card.frame, strip_rows(card));
    let mut at: Vec<Option<usize>> = Vec::new();
    for row in 0..rows {
        let pixel = |px: u32, py: u32| {
            let i = ((rows * fh + row * tall + py) * fw * cols + px) as usize * 4;
            &card.sheet[i..i + 4]
        };
        if !(0..tall).any(|py| (0..fw).any(|px| pixel(px, py)[3] >= 128)) {
            at.push(if row >= 6 { at[row as usize - 6] } else { None });
            continue;
        }
        let [x, y] = place(cursor, [fw as u16, tall as u16])?;
        for py in 0..tall {
            for px in 0..fw {
                let p = pixel(px, py);
                let d = (((y as u32 + py) * ATLAS_W + x as u32 + px) * 4) as usize;
                atlas[d..d + 4].copy_from_slice(&if p[3] >= 128 {
                    [p[0], p[1], p[2], 255]
                } else {
                    [0; 4]
                });
            }
        }
        at.push(Some(rects.len()));
        rects.push([x, y, fw as u16, tall as u16]);
    }
    Some(at)
}

/// Whether a card draws its own dead frames: a sixth row with something in it.
pub(super) fn has_dead(card: &Card, cols: u32) -> bool {
    rows(card, cols).is_some_and(|r| r >= 6) && (0..3).any(|col| !blank(card, cols, col, 5))
}

fn blank(card: &Card, cols: u32, col: u32, row: u32) -> bool {
    let [fw, fh] = card.frame;
    (0..fh).all(|py| {
        (0..fw).all(|px| {
            card.sheet[(((row * fh + py) * fw * cols + col * fw + px) * 4 + 3) as usize] < 128
        })
    })
}

/// A flash pixel drawn from a standing one: the figure's shape in one pale colour.
pub fn flash_pixel(p: [u8; 4]) -> [u8; 4] {
    if p[3] >= 128 {
        [234, 201, 218, 255]
    } else {
        [0; 4]
    }
}

/// A hurt pixel drawn from a standing one: the outline stays and the rest goes from dark to bright red by how
/// light it was, the built-in figures' ramp.
pub fn hurt_pixel(p: [u8; 4]) -> [u8; 4] {
    if p[3] < 128 {
        return [0; 4];
    }
    let light = (p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000;
    if light < OUTLINE {
        return [p[0], p[1], p[2], 255];
    }
    let t = (light - OUTLINE) as f32 / (255 - OUTLINE) as f32;
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    [mix(117, 194), mix(33, 71), mix(14, 35), 255]
}

/// Pixels darker than this are outline, which a hurt frame keeps.
const OUTLINE: u32 = 40;

/// Copies the cell at `col` and `row` of a sheet `cols` frames wide into the atlas at `at`, with nearly clear
/// pixels made clear so they don't show as faint squares. A blank flash or hurt cell is drawn from that facing's
/// first walking frame instead, a blank dead cell beside drawn ones as the hurt frame, and a blank attack or shooting
/// cell as the walking frame in column `stands_in` itself.
pub(super) fn draw_cell(
    card: &Card,
    cols: u32,
    (col, row): (u32, u32),
    stands_in: u32,
    [x, y]: [u16; 2],
    atlas: &mut [u8],
) {
    let [fw, fh] = card.frame;
    let at = |col: u32, row: u32, px: u32, py: u32| {
        (((row * fh + py) * fw * cols + col * fw + px) * 4) as usize
    };
    let pixel = |col, row, px, py| -> [u8; 4] {
        card.sheet[at(col, row, px, py)..][..4].try_into().unwrap()
    };
    let blank = row >= 3 && blank(card, cols, col, row);
    for py in 0..fh {
        for px in 0..fw {
            let d = (((y as u32 + py) * ATLAS_W + x as u32 + px) * 4) as usize;
            let solid = match (blank, row) {
                (true, 3) => flash_pixel(pixel(0, col, px, py)),
                (true, 4 | 5) => hurt_pixel(pixel(0, col, px, py)),
                _ => {
                    let p = if blank {
                        pixel(stands_in, row - 6, px, py)
                    } else {
                        pixel(col, row, px, py)
                    };
                    if p[3] >= 128 {
                        [p[0], p[1], p[2], 255]
                    } else {
                        [0; 4]
                    }
                }
            };
            atlas[d..d + 4].copy_from_slice(&solid);
        }
    }
}

/// A line for each card left out, the rects drawn with their details, the cards' kinds, and frames with their Top
/// strips.
type Kinds = (
    Vec<String>,
    Vec<[u16; 4]>,
    Vec<Detail>,
    Vec<Entry>,
    Vec<(Art, Art)>,
);

/// The cards' kinds with their sprites drawn into `atlas` from `cursor` on.
fn pack(
    cards: &[Card],
    base: &str,
    effects: &str,
    atlas: &mut [u8],
    cursor: &mut [u16; 3],
) -> Kinds {
    let mut ids: Vec<String> = entries(base)
        .map(|es| es.into_iter().map(|e| e.enemy.id).collect())
        .unwrap_or_default();
    let (mut notes, mut rects, mut details, mut kept, mut tops) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for card in cards {
        let whole = card_entry(&card.text).and_then(|e| {
            super::effects::has(effects, &e.enemy.shot)
                .map_err(|why| format!("shot {}: {why}", e.enemy.shot))?;
            Ok(e)
        });
        let mut entry = match whole {
            Ok(e) => e,
            Err(e) => {
                notes.push(format!("{}: {e}", card.name));
                continue;
            }
        };
        let [fw, fh] = card.frame;
        let (walk, attack) = (entry.walk, entry.attack);
        let cols = walk.max(attack).max(3) as u32;
        let Some(rows) = rows(card, cols).filter(|&r| (r == 9) == (attack > 0)) else {
            let down = if attack > 0 { "nine" } else { "five or six" };
            notes.push(format!(
                "{}: frames are 1 to {MAX_FRAME} game pixels, {cols} across and {down} down",
                card.name
            ));
            continue;
        };
        // Each walking row's frames, then a flash, a hurt and maybe a dead frame per facing, then each attack row's, by
        // column and row.
        let dead = has_dead(card, cols);
        let cells: Vec<(u32, u32)> = (0..rows)
            .filter(|&row| row != 5 || dead)
            .flat_map(|row| {
                let across = match row {
                    0..3 => walk,
                    3..6 => 3,
                    _ => attack,
                };
                (0..across as u32).map(move |col| (col, row))
            })
            .collect();
        let new = !ids.contains(&entry.enemy.id);
        if new && ids.len() >= MAX_KINDS {
            notes.push(format!(
                "{}: there can be only {MAX_KINDS} kinds",
                card.name
            ));
            continue;
        }
        let mut try_cursor = *cursor;
        let spots: Option<Vec<[u16; 2]>> = cells
            .iter()
            .map(|_| place(&mut try_cursor, [fw as u16, fh as u16]))
            .collect();
        let mut strips = Vec::new();
        let size = (cols, rows);
        let strip_of = draw_strips(card, size, &mut try_cursor, atlas, &mut strips);
        let (Some(spots), Some(strip_of)) = (spots, strip_of) else {
            notes.push(format!("{}: no room left in the sprite texture", card.name));
            continue;
        };
        *cursor = try_cursor;
        let first = art::RECTS.len() + rects.len();
        for (&cell, at) in cells.iter().zip(spots) {
            draw_cell(card, cols, cell, 0, at, atlas);
            rects.push([at[0], at[1], fw as u16, fh as u16]);
            details.push(card.detail);
        }
        let at = |k: usize| Art((first + k) as u16);
        details.extend(strips.iter().map(|_| card.detail));
        rects.extend(strips);
        tops.extend(
            cells.iter().enumerate().filter_map(|(k, &(_, row))| {
                Some((at(k), at(cells.len() + strip_of[row as usize]?)))
            }),
        );
        let still = 3 * walk;
        let swing = still + if dead { 9 } else { 6 };
        entry.enemy.look = Look {
            walk: std::array::from_fn(|f| (f * walk..(f + 1) * walk).map(at).collect()),
            flash: [at(still), at(still + 1), at(still + 2)],
            hurt: [at(still + 3), at(still + 4), at(still + 5)],
            dead: dead.then(|| [at(still + 6), at(still + 7), at(still + 8)]),
            blink: Default::default(),
            aim: Default::default(),
            attack: std::array::from_fn(|f| {
                (swing + f * attack..swing + (f + 1) * attack)
                    .map(at)
                    .collect()
            }),
            style: entry.enemy.look.style.whole(),
        };
        if new {
            ids.push(entry.enemy.id.clone());
        }
        entry.card = card.name.clone();
        kept.push(entry);
    }
    (notes, rects, details, kept, tops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Outline;

    #[test]
    fn the_shipped_file_parses() {
        let r = roster();
        assert_eq!(
            r.enemies.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["big", "kid", "skinny"]
        );
        let big = &r.enemies[r.index("big").unwrap()];
        assert!(big.heavy && r.leader == 0 && r.harvester == 0);
        assert_eq!(big.look.walk[0], art::BIG_FRONT.to_vec());
        assert_eq!(big.sound, "kill-big");
        assert_eq!(r.common(), r.index("skinny").unwrap());
        assert!(
            r.enemies.iter().all(|e| !e.about.base().is_empty()),
            "every kind says what to expect of it"
        );
    }

    #[test]
    fn style_lines_read_on_a_card_and_in_the_file_over_the_sprites_own() {
        let fields = |line: &str| card_fields(&format!("[ghoul]\n{line}\n"));
        assert_eq!(fields("").unwrap().style, Style::default());
        let half = fields("outline thin").unwrap().style;
        assert_eq!((half.depth, half.outline), (None, Some(Outline::Thin)));
        assert_eq!(fields("depth black").unwrap().style.depth(), Depth::Black);
        assert!(
            fields("outline thick")
                .err()
                .unwrap()
                .starts_with("line 2: outline is none")
        );
        let file = |line: &str| parse(&format!("[big]\nlook BIG\n{line}\n")).unwrap();
        for (line, of) in [
            ("", art::BIG_FRONT[0].style().outline()),
            ("outline full", Outline::Full),
            ("outline none", Outline::None),
        ] {
            let look = &file(line).enemies[0].look;
            assert_eq!(look.style_of(look.hurt[1]).outline(), of, "{line:?}");
        }
    }

    #[test]
    fn about_is_a_short_line_of_the_fonts_characters() {
        let f = card_fields("[ghoul]\nabout   Fast, and it never stops.  # comment\n").unwrap();
        assert_eq!(f.about, "Fast, and it never stops.");
        assert_eq!(
            card_fields("[ghoul]").unwrap().about,
            "",
            "an old card without one still reads"
        );
        let err = |text: &str| card_fields(text).err().expect("an error");
        assert!(err("[a]\nabout").contains("needs a sentence"));
        assert!(
            err("[a]\nabout Fast \u{2014} and hungry").contains("plain punctuation"),
            "the font draws ASCII only"
        );
        assert!(err("[a]\nabout tab\there").contains("plain punctuation"));
        let long = format!("[a]\nabout {}", "x".repeat(ABOUT_MAX + 1));
        assert!(err(&long).starts_with("line 2: about is at most"));
        assert_eq!(
            card_fields(&format!("[a]\nabout {}", "x".repeat(ABOUT_MAX)))
                .unwrap()
                .about
                .base()
                .len(),
            ABOUT_MAX
        );
        let text = set_card_field("[a]\nname A\nhp 3\n", "about", Some("Quiet."));
        assert_eq!(card_fields(&text).unwrap().about, "Quiet.");
        assert_eq!(set_card_field(&text, "about", None), "[a]\nname A\nhp 3\n");
    }

    #[test]
    fn any_about_either_reads_within_its_limits_or_says_why() {
        let mut rng = crate::rng::Rng::new(7);
        let pool: Vec<char> = (' '..='~')
            .chain(['\u{e9}', '\u{2014}', '\t', '\u{7f}', '\u{1f9df}'])
            .collect();
        for _ in 0..2000 {
            let n = rng.below(ABOUT_MAX + 20);
            let text: String = (0..n).map(|_| pool[rng.below(pool.len())]).collect();
            let reads = [
                card_fields(&format!("[a]\nabout {text}")).map(|f| f.about),
                super::super::players::player_fields(&format!("[jo]\nabout {text}"))
                    .map(|f| f.about),
            ];
            for about in reads.into_iter().flatten() {
                let about = about.base();
                assert!(
                    !about.is_empty()
                        && about.chars().count() <= ABOUT_MAX
                        && about.chars().all(crate::font::drawable),
                    "{about:?}"
                );
            }
        }
    }

    #[test]
    fn spawn_rolls_match_the_old_odds() {
        let r = roster();
        let id = |minutes: f32, roll: f32| r.enemies[r.pick(minutes, roll, 0)].id.as_str();
        assert_eq!(
            id(0.5, 0.0),
            "skinny",
            "nothing but skinnies in the first minute"
        );
        assert_eq!(id(1.5, 0.0), "kid");
        assert_eq!(id(1.5, 0.35), "skinny");
        assert_eq!(
            id(5.0, 0.10),
            "big",
            "bigs take rolls under 0.06 plus 0.01 a minute after two minutes"
        );
        assert_eq!(id(5.0, 0.11), "kid");
    }

    #[test]
    fn kinds_turned_off_never_arrive() {
        let r = roster();
        let bit = |id: &str| 1u64 << r.index(id).unwrap();
        let id = |off: u64, roll: f32| r.enemies[r.pick(5.0, roll, off)].id.as_str();
        assert_eq!(
            id(bit("big"), 0.0),
            "kid",
            "the roll a big would take goes to the next kind"
        );
        assert_eq!(
            id(bit("skinny"), 0.9),
            "kid",
            "a roll every chance misses goes to the last kind left on"
        );
        assert_eq!(
            id(bit("big") | bit("kid") | bit("skinny"), 0.9),
            "skinny",
            "with every kind off, none are skipped"
        );
        assert_eq!(off_from_ids("kid, nope,big"), bit("kid") | bit("big"));
        assert_eq!(off_ids(bit("kid") | bit("big")), "big,kid");
    }

    /// A card whose sheet is opaque all over.
    fn card(text: &str, frame: [u32; 2]) -> Card {
        let [w, h] = frame;
        let sheet = (0..w * 3 * h * 5)
            .flat_map(|i| [(i % 251) as u8, 40, 90, 255])
            .collect();
        Card {
            detail: Detail::HALF,
            worn: String::new(),
            name: "test.png".into(),
            text: text.into(),
            frame,
            sheet,
        }
    }

    #[test]
    fn a_painted_cards_rows_take_their_strips_and_an_attack_without_one_its_walks() {
        for (texels, grid) in [(1, 1), (2, 1), (4, 1), (2, 2), (4, 2)] {
            let detail = Detail::of(texels, grid).unwrap();
            let (d, side) = (texels as usize, 2 * texels as usize);
            let line = side * 3 * 4;
            let mut c = card(
                "[ghoul]\nname Ghoul\nattack 1\ndepth tops",
                [side as u32; 2],
            );
            c.detail = detail;
            c.sheet = vec![255; 9 * side * line];
            let strips = c.sheet.len();
            c.sheet.extend(vec![0; 9 * 3 * d * line]);
            let base = include_str!("../../enemies.txt");
            let packed = |c: &Card| {
                let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
                let all = pack(std::slice::from_ref(c), base, "", &mut atlas, &mut start());
                (all, atlas)
            };
            let ((notes, _, _, _, tops), _) = packed(&c);
            assert!(notes.is_empty() && tops.is_empty(), "{notes:?}");
            // The side walk's strip, its middle row red.
            let at = strips + (3 * d + d) * line;
            c.sheet[at..at + 4].copy_from_slice(&[200, 0, 0, 255]);
            let ((_, rects, details, kept, tops), atlas) = packed(&c);
            let look = &kept[0].enemy.look;
            let of = |a: Art| tops.iter().find(|t| t.0 == a).map(|t| t.1);
            let strip = of(look.walk[1][0]).unwrap();
            assert_eq!(of(look.walk[1][2]), Some(strip), "every frame of the row");
            assert_eq!(of(look.attack[1][0]), Some(strip));
            for a in [
                look.walk[0][0],
                look.hurt[1],
                look.flash[1],
                look.attack[0][0],
            ] {
                assert_eq!(of(a), None);
            }
            let i = strip.0 as usize - art::RECTS.len();
            let [x, y, w, h] = rects[i];
            assert_eq!((w as usize, h as usize, details[i]), (side, 3 * d, detail));
            let i = (((y as u32 + d as u32) * ATLAS_W + x as u32) * 4) as usize;
            assert_eq!(atlas[i..i + 8], [200, 0, 0, 255, 0, 0, 0, 0]);
            c.sheet.truncate(strips);
            assert_eq!(packed(&c).0.0.len(), 1, "painted, but without its strips");
        }
    }

    #[test]
    fn a_card_adds_a_kind_before_the_last_and_draws_its_frames() {
        let base = include_str!("../../enemies.txt");
        let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let (notes, rects, _, kept, _) = pack(
            &[card("[ghoul]\nname Ghoul\nhp 40\nleader", [12, 20])],
            base,
            "",
            &mut atlas,
            &mut start(),
        );
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(
            rects.len(),
            15,
            "three walking frames a facing, then a flash and a hurt frame each"
        );
        assert!(
            rects
                .iter()
                .all(|r| r[1] > art::free_top() && r[2..] == [12, 20]),
            "below the packed sprites"
        );
        let [x, y, ..] = rects[0].map(u32::from);
        assert_eq!(
            atlas[((y * ATLAS_W + x) * 4 + 3) as usize],
            255,
            "its pixels are drawn in"
        );
        let r = parse(base).unwrap().with(&kept);
        assert_eq!(
            r.enemies.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["big", "kid", "ghoul", "skinny"]
        );
        assert_eq!(r.enemies[2].hp, 40.0);
        assert!(r.enemies[2].from_card && !r.enemies[0].from_card);
        assert_eq!(r.enemies[2].look.walk[0][0], Art(art::RECTS.len() as u16));
        assert_eq!((r.leader, r.harvester), (2, 0), "a card can lead hordes");
        assert_eq!(r.enemies[r.common()].id, "skinny");
    }

    #[test]
    fn blank_flash_and_hurt_cells_are_drawn_from_the_first_walking_frame() {
        let base = include_str!("../../enemies.txt");
        let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let mut c = card("[ghoul]\nname Ghoul", [4, 4]);
        let row_bytes = 4 * 3 * 4 * 4;
        c.sheet[3 * row_bytes..].fill(0);
        c.sheet[..4].copy_from_slice(&[0, 0, 0, 255]);
        c.sheet[4..8].copy_from_slice(&[255, 255, 255, 255]);
        let (_, rects, _, _, _) = pack(&[c], base, "", &mut atlas, &mut start());
        let px = |r: [u16; 4], dx: u32| {
            let i = (((r[1] as u32) * ATLAS_W + r[0] as u32 + dx) * 4) as usize;
            <[u8; 4]>::try_from(&atlas[i..i + 4]).unwrap()
        };
        assert_eq!(
            px(rects[9], 0),
            flash_pixel([0, 0, 0, 255]),
            "flash is the shape in one colour"
        );
        assert_eq!(px(rects[12], 0), [0, 0, 0, 255], "hurt keeps the outline");
        assert_eq!(
            px(rects[12], 1),
            [194, 71, 35, 255],
            "and turns white the built-ins' brightest red"
        );
    }

    #[test]
    fn a_sixth_row_gives_dead_frames_only_when_drawn() {
        let base = include_str!("../../enemies.txt");
        let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let mut c = card("[ghoul]\nname Ghoul", [4, 4]);
        c.sheet.extend(std::iter::repeat_n(255, 3 * 4 * 4 * 4));
        let (notes, rects, _, kept, _) = pack(&[c], base, "", &mut atlas, &mut start());
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(rects.len(), 18);
        assert_eq!(
            kept[0].enemy.look.dead.map(|d| d[0]),
            Some(Art((art::RECTS.len() + 15) as u16))
        );
        let mut c = card("[ghoul]\nname Ghoul", [4, 4]);
        c.sheet.extend(std::iter::repeat_n(0, 3 * 4 * 4 * 4));
        let (_, rects, _, kept, _) = pack(&[c], base, "", &mut atlas, &mut start());
        assert_eq!(
            (rects.len(), kept[0].enemy.look.dead),
            (15, None),
            "a blank dead row tips the hurt frame as before"
        );
    }

    #[test]
    fn a_drawn_hurt_cell_is_kept() {
        let base = include_str!("../../enemies.txt");
        let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let c = card("[ghoul]\nname Ghoul", [4, 4]);
        let first = (4 * 4 * 3 * 4 * 4) as usize;
        let want: [u8; 4] = c.sheet[first..first + 4].try_into().unwrap();
        let (_, rects, _, _, _) = pack(&[c], base, "", &mut atlas, &mut start());
        let i = (((rects[12][1] as u32) * ATLAS_W + rects[12][0] as u32) * 4) as usize;
        assert_eq!(atlas[i..i + 4], want);
    }

    #[test]
    fn a_card_walks_as_many_frames_as_it_says() {
        let base = include_str!("../../enemies.txt");
        let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let [w, h] = [8u32, 8];
        let sheet = vec![255u8; (w * 5 * h * 5 * 4) as usize];
        let card = Card {
            detail: Detail::HALF,
            worn: String::new(),
            name: "long.enemy.png".into(),
            text: "[long]\nwalk 5".into(),
            frame: [w, h],
            sheet,
        };
        let (notes, rects, _, kept, _) = pack(&[card], base, "", &mut atlas, &mut start());
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(rects.len(), 5 * 3 + 6);
        let look = &kept[0].enemy.look;
        assert!(look.walk.iter().all(|w| w.len() == 5));
        assert_eq!(
            look.flash[0],
            Art((art::RECTS.len() + 15) as u16),
            "the stills follow the walking frames"
        );
        assert!(
            parse(&format!("{base}\n[x]\nlook SKINNY\nwalk 9")).is_err(),
            "a walk is at most {MAX_WALK}"
        );
    }

    #[test]
    fn a_card_with_an_attack_line_draws_its_three_attack_rows() {
        let base = include_str!("../../enemies.txt");
        let [w, h] = [8u32, 8];
        let row = (w * 5 * h * 4) as usize;
        let mut sheet = vec![255u8; row * 9];
        sheet[row * 5..row * 6].fill(0);
        sheet[..4].copy_from_slice(&[9, 8, 7, 255]);
        sheet[row * 6..row * 7].fill(0);
        let card = |text: &str, rows: usize| Card {
            detail: Detail::HALF,
            worn: String::new(),
            name: "x.enemy.png".into(),
            text: text.into(),
            frame: [w, h],
            sheet: sheet[..row * rows].to_vec(),
        };
        let packed = |c: Card| {
            let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
            let (notes, rects, _, kept, _) = pack(&[c], base, "", &mut atlas, &mut start());
            (notes, rects, kept, atlas)
        };
        let (notes, rects, kept, atlas) = packed(card("[x]\nattack 5", 9));
        assert!(notes.is_empty(), "{notes:?}");
        assert_eq!(rects.len(), 9 + 6 + 15, "a blank dead row packs nothing");
        let look = &kept[0].enemy.look;
        assert!(look.dead.is_none() && look.attack.iter().all(|a| a.len() == 5));
        let first = look.attack[0][0].0 as usize - art::RECTS.len();
        assert_eq!(first, 15);
        let [x, y, ..] = rects[first].map(u32::from);
        let i = ((y * ATLAS_W + x) * 4) as usize;
        assert_eq!(
            atlas[i..i + 4],
            [9, 8, 7, 255],
            "a blank one stands as the walk does"
        );
        assert!(packed(card("[x]\nwalk 5\nattack 5", 5)).0[0].contains("nine down"));
        assert!(packed(card("[x]\nwalk 5", 9)).0[0].contains("five or six down"));
        let old = packed(card("[x]\nwalk 5", 5)).2;
        assert!(old[0].enemy.look.attack.iter().all(Vec::is_empty));
        assert!(card_fields("[x]\nattack 9").is_err() && card_fields("[x]\nattack 0").is_err());
        assert_eq!(frame_limits("KID_ATKSIDE"), Some((1, MAX_WALK)));
    }

    #[test]
    fn frame_limits_hold_stills_to_three_and_walks_to_a_range() {
        assert_eq!(frame_limits("PLAYER_FRONT"), Some((1, MAX_PLAYER_WALK)));
        assert_eq!(frame_limits("PLAYER_FLASH"), Some((3, 3 * MAX_PLAYER_WALK)));
        assert_eq!(frame_limits("PLAYER_SHOOT"), Some((3, 3 * MAX_PLAYER_WALK)));
        assert_eq!(frame_limits("PLAYER_HURT"), Some((3, 3)));
        assert_eq!(frame_limits("KID_HURT"), Some((3, 3)));
        assert_eq!(frame_limits("BIG_SIDE"), Some((1, MAX_WALK)));
        assert_eq!(frame_limits("BARREL"), None);
        assert_eq!(frame_limits("SKINNY_TOP"), None);
    }

    #[test]
    fn a_card_with_a_known_id_replaces_that_kind() {
        let base = include_str!("../../enemies.txt");
        let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let (_, _, _, kept, _) = pack(
            &[card("[kid]\nname Imp\nspeed 50", [16, 16])],
            base,
            "",
            &mut atlas,
            &mut start(),
        );
        let r = parse(base).unwrap().with(&kept);
        assert_eq!(r.enemies.len(), 3);
        assert_eq!(
            (r.enemies[1].name.base(), r.enemies[1].speed),
            ("Imp", 50.0)
        );
    }

    #[test]
    fn bad_cards_are_left_out_with_a_reason() {
        let base = include_str!("../../enemies.txt");
        let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let mut short = card("[a]", [16, 16]);
        short.sheet.truncate(100);
        let cards = [
            card("[a]\nlook SKINNY", [16, 16]),
            card("[a]\n[b]", [16, 16]),
            card("[a]\nwings 2", [16, 16]),
            short,
            card("[a]", [64, 64]),
        ];
        let (notes, rects, _, kept, _) = pack(&cards, base, "", &mut atlas, &mut start());
        assert_eq!(kept.len(), 1, "{notes:?}");
        assert_eq!(
            rects.len(),
            15,
            "three walking frames a facing, then a flash and a hurt frame each"
        );
        for (note, why) in notes
            .iter()
            .zip(["no look", "one enemy", "wings", "3 across"])
        {
            assert!(
                note.starts_with("test.png: ") && note.contains(why),
                "{note}"
            );
        }
        let many: Vec<Card> = (0..120)
            .map(|i| card(&format!("[c{i}]"), [64, 64]))
            .collect();
        let (notes, ..) = pack(&many, base, "", &mut atlas, &mut start());
        assert!(
            notes.last().unwrap().contains("no room"),
            "a full texture turns cards away"
        );
    }

    #[test]
    fn a_card_reads_with_defaults_and_rewrites_one_setting_at_a_time() {
        let text = "# my ghoul\n[ghoul]\nname Ghoul\nhp 40\nheavy\n";
        let f = card_fields(text).unwrap();
        assert_eq!(
            (f.id.as_str(), f.name.base(), f.sound.as_str()),
            ("ghoul", "Ghoul", "kill-ghoul")
        );
        assert_eq!(f.numbers[0], ("hp", 40.0));
        assert_eq!(
            f.numbers[1],
            ("speed", 20.0),
            "unset numbers read as the game's defaults"
        );
        assert_eq!(f.flags[0], ("heavy", true));
        let text = set_card_field(text, "hp", Some("55"));
        let text = set_card_field(&text, "speed", Some("30"));
        let text = set_card_field(&text, "heavy", None);
        let text = set_card_field(&text, "leader", Some(""));
        assert_eq!(
            text,
            "# my ghoul\n[ghoul]\nname Ghoul\nhp          55\nspeed       30\nleader\n"
        );
        let f = card_fields(&text).unwrap();
        assert_eq!(
            (f.numbers[0].1, f.numbers[1].1, f.flags[0].1, f.flags[1].1),
            (55.0, 30.0, false, true)
        );
        assert!(card_fields("[a]\nlook SKINNY").is_err());
    }

    #[test]
    fn ranged_and_burrow_read_bounded_and_default_off() {
        let f = card_fields("[spitter]\nranged 80\nburrow 4\n").unwrap();
        assert_eq!(
            (f.numbers[10], f.numbers[11]),
            (("ranged", 80.0), ("burrow", 4.0))
        );
        let f = card_fields("[spitter]\nranged 9999\nburrow 1e9\n").unwrap();
        assert_eq!(
            (f.numbers[10].1, f.numbers[11].1),
            (RANGED_MAX, BURROW_MAX),
            "untrusted cards are held to the limits"
        );
        assert!(card_fields("[spitter]\nranged -1").is_err());
        assert!(card_fields("[spitter]\nburrow NaN").is_err());
        assert!(
            roster()
                .enemies
                .iter()
                .all(|e| e.ranged == 0.0 && e.burrow == 0.0),
            "the game's own kinds bite and walk"
        );
        let text = set_card_field("[spitter]\n", "ranged", Some("60"));
        assert_eq!(text, "[spitter]\nranged      60\n");
    }

    #[test]
    fn a_shots_name_speed_and_time_read_bounded_and_default_to_the_games() {
        let f = card_fields("[spitter]\n").unwrap();
        assert_eq!(f.shot, SPIT);
        assert_eq!(f.numbers[13..], [("shot_speed", 0.0), ("shot_every", 0.0)]);
        let f = card_fields("[spitter]\nshot thorn_2\nshot_speed 90\nshot_every 1.5\n").unwrap();
        assert_eq!(f.shot, "thorn_2");
        assert_eq!(f.numbers[13..], [("shot_speed", 90.0), ("shot_every", 1.5)]);
        for (text, held) in [("0.01", 0), ("9999", 1)] {
            let f = card_fields(&format!("[a]\nshot_speed {text}\nshot_every {text}\n")).unwrap();
            assert_eq!(
                [f.numbers[13].1, f.numbers[14].1],
                [SHOT_SPEED[held], SHOT_EVERY[held]]
            );
        }
        for bad in [
            "shot",
            "shot Thorn",
            "shot a b",
            "shot_speed -1",
            "shot_every x",
        ] {
            assert!(card_fields(&format!("[a]\n{bad}\n")).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_card_bleeds_its_own_color_and_old_cards_the_games() {
        assert_eq!(
            card_fields("[ghost]\n").unwrap().blood,
            None,
            "a card without one bleeds effects.txt's"
        );
        assert_eq!(
            card_fields("[ghost]\nblood E0e0D8\n").unwrap().blood,
            Some([0xE0, 0xE0, 0xD8])
        );
        for bad in [
            "blood",
            "blood 7AA06",
            "blood 7AA0622",
            "blood GGGGGG",
            "blood 0.5 0.5 0.5",
        ] {
            assert!(
                card_fields(&format!("[ghost]\n{bad}"))
                    .err()
                    .is_some_and(|e| e.contains("RRGGBB")),
                "{bad}"
            );
        }
        assert!(
            roster().enemies.iter().all(|e| e.blood.is_none()),
            "the game's own kinds bleed effects.txt's"
        );
        let text = set_card_field("[slime]\n", "blood", Some("7AA062"));
        assert_eq!(text, "[slime]\nblood       7AA062\n");
        assert_eq!(
            card_fields(&set_card_field(&text, "blood", None))
                .unwrap()
                .blood,
            None
        );
    }

    #[test]
    fn shares_follow_the_spawn_rule() {
        let r = roster();
        let at = |m: f32| r.shares(m, 0);
        let close = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-5);
        assert!(
            close(&at(0.5), &[0.0, 0.0, 1.0]),
            "only skinnies in the first minute"
        );
        assert!(close(&at(1.5), &[0.0, 0.35, 0.65]));
        assert!(
            close(&at(5.0), &[0.11, 0.24, 0.65]),
            "bigs take 0.06 + 0.01 a minute out of the little zombies' share"
        );
        for m in [0.0, 3.0, 9.9] {
            assert!((at(m).iter().sum::<f32>() - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn shares_with_kinds_off_match_what_pick_does() {
        let r = roster();
        for off in [0b001, 0b010, 0b100, 0b011, 0b110] {
            for minutes in [0.5, 3.0, 8.0] {
                let shares = r.shares(minutes, off);
                let mut counted = vec![0.0f32; r.enemies.len()];
                for k in 0..1000 {
                    counted[r.pick(minutes, (k as f32 + 0.5) / 1000.0, off)] += 0.001;
                }
                for (s, c) in shares.iter().zip(&counted) {
                    assert!(
                        (s - c).abs() < 0.002,
                        "off {off:b} at {minutes}: {shares:?} vs {counted:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn arrivals_give_the_shares_a_kind_really_takes_from_its_first_minute() {
        let text = include_str!("../../enemies.txt").replace(
            "[skinny]",
            "[mole]\nlook SKINNY\nafter 3\nchance 0.43\n\n[rat]\nlook SKINNY\nchance 0.2\nafter 4\n\n[skinny]",
        );
        let r = parse(&text).unwrap();
        let close = |i: usize, off: u64, want: [f32; 3]| {
            let a = r.arrivals(i, 10.0, off).expect("it arrives");
            for (got, want) in [a.from, a.least, a.most].iter().zip(want) {
                assert!((got - want).abs() < 1e-4, "{i}: {a:?}");
            }
        };
        close(0, 0, [2.0, 0.08, 0.16]);
        close(1, 0, [1.0, 0.19, 0.35]);
        close(2, 0, [3.0, 0.08, 0.08]);
        assert_eq!(
            r.arrivals(3, 10.0, 0),
            None,
            "the kinds above take its rolls"
        );
        close(4, 0, [0.0, 0.57, 1.0]);
        close(2, 0b10, [3.0, 0.27, 0.34]);
        assert_eq!(r.arrivals(2, 10.0, 0b100), None, "turned off");
    }

    #[test]
    fn a_card_with_chance_one_takes_the_last_kinds_share() {
        let mix = spawn_mix(&["[ghoul]\nname Ghoul"], &[0.0, 5.0]).unwrap();
        let ids: Vec<&str> = mix.kinds.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(ids, ["big", "kid", "ghoul", "skinny"]);
        assert_eq!(mix.shares[0][3], 0.0, "skinny never spawns");
        assert!(mix.replaced.is_empty());
        let mix = spawn_mix(&["[kid]\nchance 0.1"], &[5.0]).unwrap();
        assert_eq!(mix.replaced, ["kid"]);
        assert!(
            (mix.shares[0][1] - 0.0).abs() < 1e-5,
            "a little zombie below the bigs' chance is crowded out"
        );
        assert!(spawn_mix(&["[a]\nwings 2"], &[0.0]).is_err());
    }

    #[test]
    fn errors_name_the_line() {
        let err = |text: &str| parse(text).err().expect("an error");
        assert!(err("hp 3").starts_with("1:"));
        assert!(err("[a]\nlook SKINNY\nhp lots").starts_with("3:"));
        assert!(
            err("[a]\nlook SKINNY\nspeed inf").starts_with("3: speed"),
            "a number must be finite"
        );
        assert!(err("[a]\nlook NOPE").contains("NOPE"));
        assert!(err("[a]\nhp 3").contains("no look"));
        assert!(err("[a]\nlook SKINNY\n[a]").contains("twice"));
        assert!(err("[a]\nlook SKINNY\nwings 2").contains("wings"));
    }
}
