//! The powerups the level-up cards offer, read from `powerups.txt`.

use crate::sets::PerSet;

use crate::Tier;
use crate::art::{self, Art};
use crate::strings::{Words, language_line, tr, trf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Weapon,
    Passive,
    Filler,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Ahead,
    Around,
    Behind,
    Far,
}

impl Zone {
    pub fn name(self) -> &'static str {
        match self {
            Zone::Ahead => tr("zone.ahead"),
            Zone::Around => tr("zone.around"),
            Zone::Behind => tr("zone.behind"),
            Zone::Far => tr("zone.far"),
        }
    }
}

/// What a weapon does when its cooldown runs out; each is written in `weapons.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Pistol,
    Shotgun,
    Rifle,
    Lantern,
    Burner,
    Pitchfork,
    Knife,
    Scythe,
    Crows,
    Zapper,
    Dog,
    Tacks,
    Gas,
    Holster,
    Scarecrow,
    /// Smashes the ground ahead, cracking it in a line.
    Maul,
    /// Flies out to a crowd and sprays it with bursts.
    Drone,
    /// Drops stakes behind the player; current arcs from them back to the player and to a teammate.
    JumperCables,
    /// A gun shaped by its section's `aim` and `pattern`.
    Gun,
    /// A blade that cuts everything within its area across its spread, aimed by its section's `aim`.
    Blade,
    /// Throws at a crowd, and lands as its section's `lands` says.
    Lob,
    /// A cone ahead that wets what it reaches, for its `soak` to work on.
    Sprayer,
    /// Plants charges behind the player; each arms, then blows up when a zombie comes near.
    Mine,
}

/// What a lobbed weapon does where it lands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lands {
    /// Blows up, as a grenade does.
    Blast,
    /// A fire.
    Fire,
    /// A ring of fires that burns as one pool, with a flash and a soft boom.
    Pool,
    /// A flare that burns what stands in it.
    Flare,
    /// Tacks that hurt and slow.
    Tacks,
}

/// Where a gun looks for something to shoot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    /// The nearest zombie in range, whichever way.
    Nearest,
    /// The nearest in the cone the player faces.
    Ahead,
    /// The nearest in the cone behind.
    Behind,
    /// Wherever the player faces, once anything is in range.
    Around,
    /// The one in range with the most health left, the nearest of equals.
    Strongest,
    /// The farthest in range.
    Farthest,
    /// Any one in range, picked at random.
    Random,
}

/// Which zombies a burst's shots go to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Targets {
    /// Each shot where its aim finds, again and again.
    Same,
    /// The first where its aim finds, then each the nearest in range and clear line of fire not yet shot in this
    /// burst, all the way round; one is shot again only once every one has been.
    Each,
}

/// How a gun's shots spread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// Evenly across its spread, centred on the target.
    Fan,
    /// Evenly all the way round.
    Ring,
    /// At random across its spread.
    Spray,
    /// One after another, `gap` seconds apart, each aimed as it fires.
    Burst,
}

/// Every weapon behaviour by the name `does` gives it.
const DOES: [(&str, Does); 23] = [
    ("pistol", Does::Pistol),
    ("shotgun", Does::Shotgun),
    ("rifle", Does::Rifle),
    ("lantern", Does::Lantern),
    ("burner", Does::Burner),
    ("pitchfork", Does::Pitchfork),
    ("knife", Does::Knife),
    ("scythe", Does::Scythe),
    ("crows", Does::Crows),
    ("zapper", Does::Zapper),
    ("dog", Does::Dog),
    ("tacks", Does::Tacks),
    ("gas", Does::Gas),
    ("holster", Does::Holster),
    ("scarecrow", Does::Scarecrow),
    ("maul", Does::Maul),
    ("drone", Does::Drone),
    ("jumper_cables", Does::JumperCables),
    ("gun", Does::Gun),
    ("blade", Does::Blade),
    ("lob", Does::Lob),
    ("sprayer", Does::Sprayer),
    ("mine", Does::Mine),
];

/// Names `does` also takes for a lob, with the `lands` and `bullet` each defaults to.
const LOBS: [(&str, Lands, &str); 2] = [
    ("molotov", Lands::Pool, "molotov"),
    ("flare", Lands::Flare, "flare"),
];

impl Does {
    fn from_key(key: &str) -> Option<Does> {
        DOES.iter()
            .find(|(k, _)| *k == key)
            .map(|(_, d)| *d)
            .or_else(|| LOBS.iter().any(|(k, ..)| *k == key).then_some(Does::Lob))
    }
}

/// What lobbed weapons can land as, by the names `lands` gives them.
pub fn weapon_lands() -> [&'static str; 5] {
    LANDS.map(|(k, _)| k)
}

const LANDS: [(&str, Lands); 5] = [
    ("blast", Lands::Blast),
    ("fire", Lands::Fire),
    ("pool", Lands::Pool),
    ("flare", Lands::Flare),
    ("tacks", Lands::Tacks),
];

/// The names a weapon's `does` can give, in the file's order.
pub fn weapon_behaviours() -> [&'static str; 23] {
    DOES.map(|(k, _)| k)
}

/// The names of the sounds with a voice of their own; `sound` can also name any group of clips.
pub fn weapon_sound_names() -> [&'static str; 6] {
    WEAPON_SOUNDS.map(|(k, _)| k)
}

/// The name of the weapons' sound group `group`, as `Sfx::Group` gives it.
pub fn sound_group(group: u8) -> &'static str {
    book().sounds.get(group as usize).map_or("", String::as_str)
}

/// Every sound group the weapons name, so their clips can be loaded.
pub fn sound_groups() -> impl Iterator<Item = &'static str> {
    book().sounds.iter().map(String::as_str)
}

/// Which zombies a burst's shots go to, by the names `targets` gives them.
pub fn weapon_targets() -> [&'static str; 2] {
    ["same", "each"]
}

/// The zones a powerup's `zone` can give, in the card's order.
pub fn powerup_zones() -> [&'static str; 4] {
    ["ahead", "around", "behind", "far"]
}

/// The conditions a powerup's `unlock` can give; each but `start` takes a number after it.
pub fn unlock_conditions() -> [&'static str; 8] {
    [
        "start",
        "kills",
        "night",
        "level",
        "nights",
        "dawns",
        "breakers",
        "breaker_dawns",
    ]
}

/// Where a gun or blade can look, by the names `aim` gives them.
pub fn weapon_aims() -> [&'static str; 7] {
    [
        "nearest",
        "ahead",
        "behind",
        "around",
        "strongest",
        "farthest",
        "random",
    ]
}

/// The patterns a gun's shots can take, by the names `pattern` gives them.
pub fn weapon_patterns() -> [&'static str; 4] {
    ["fan", "ring", "spray", "burst"]
}

/// Each stat a weapon can set, by its key, with its value when the section leaves it out.
pub fn weapon_stats() -> Vec<(&'static str, f32)> {
    Stat::ALL
        .iter()
        .filter(|s| s.for_weapons())
        .map(|s| (s.key(), s.weapon_default()))
        .collect()
}

/// A weapon's numbers as the game reads them from a whole `powerups.txt`.
#[derive(Clone, Debug, PartialEq)]
pub struct WeaponLevels {
    pub max: u32,
    /// Each weapon stat's key, whether the section sets it, and its value at levels 1 to `max`.
    pub stats: Vec<(&'static str, bool, Vec<f32>)>,
}

/// The numbers of the weapon `[id]` in `text` at each level; an error names the line, as the game would.
pub fn weapon_levels(text: &str, id: &str) -> Result<WeaponLevels, String> {
    let book = parse(text)?;
    let def = book
        .defs
        .iter()
        .find(|d| d.id == id && d.kind == Kind::Weapon)
        .ok_or_else(|| format!(" no weapon [{id}]"))?;
    let stats = Stat::ALL
        .iter()
        .filter(|s| s.for_weapons())
        .map(|&s| {
            (
                s.key(),
                def.stats.iter().any(|(t, _)| *t == s),
                (1..=def.max).map(|l| def.at(s, l)).collect(),
            )
        })
        .collect();
    Ok(WeaponLevels {
        max: def.max,
        stats,
    })
}

/// When a powerup can first be found on a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unlock {
    Start,
    /// Zombies killed over every run.
    Kills(u32),
    /// Seconds survived in one night.
    Night(u32),
    /// Level reached in one run.
    Level(u32),
    /// Nights played.
    Nights(u32),
    /// Nights survived to dawn.
    Dawns(u32),
    /// Nights with a level breaker.
    Breakers(u32),
    /// Nights with a level breaker survived to dawn.
    BreakerDawns(u32),
}

/// What the player has done over every run, and the powerups they have found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub kills: u32,
    pub best: u32,
    pub best_level: u32,
    pub nights: u32,
    pub dawns: u32,
    pub breakers: u32,
    pub breaker_dawns: u32,
    /// Powerups taken from a find card, one bit each by their place in the book.
    pub found: u64,
    /// Everything unlocked regardless, for trying powerups out.
    pub everything: bool,
    /// Powerups another player's own, one bit each by their place in the book: never offered, found or counted.
    pub hidden: u64,
}

impl Progress {
    /// This progress with one more run added.
    pub fn after(self, run: Run) -> Progress {
        Progress {
            kills: self.kills.saturating_add(run.kills),
            best: self.best.max(run.secs),
            best_level: self.best_level.max(run.level),
            nights: self.nights + 1,
            dawns: self.dawns + run.won as u32,
            breakers: self.breakers + run.broke as u32,
            breaker_dawns: self.breaker_dawns + (run.broke && run.won) as u32,
            ..self
        }
    }

    /// Whether the cards can offer powerup `i` as an ordinary level.
    pub fn owns(&self, i: usize) -> bool {
        self.hidden & (1 << i) == 0
            && (self.everything
                || book().defs[i].unlock == Unlock::Start
                || self.found & (1 << i) != 0)
    }

    /// Whether powerup `i` has met its condition but not been found yet.
    pub fn findable(&self, i: usize) -> bool {
        self.hidden & (1 << i) == 0
            && !self.owns(i)
            && book().defs[i].kind != Kind::Filler
            && book().defs[i].unlock.met(self)
    }
}

/// The powerups out of the pool of the player with `id`, the farmer's for "": the other players' own.
pub fn hidden_for(id: &str) -> u64 {
    book()
        .defs
        .iter()
        .enumerate()
        .filter(|(_, d)| !d.for_player(id))
        .fold(0, |m, (i, _)| m | 1 << i)
}

/// Each powerup that is one player's own in a `powerups.txt`, by its id and the player's, read without the book
/// so installing can check the players are there.
pub fn owners(text: &str) -> Vec<(String, String)> {
    let mut section = None;
    let mut out = Vec::new();
    for line in text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
    {
        if let Some(id) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = Some(id.to_string());
        } else if let (Some(s), ["player", p]) =
            (&section, &line.split_whitespace().collect::<Vec<_>>()[..])
        {
            out.push((s.clone(), p.to_string()));
        }
    }
    out
}

/// Found powerups as their ids, for the save file.
pub fn found_ids(found: u64) -> String {
    book()
        .defs
        .iter()
        .enumerate()
        .filter(|(i, _)| found & (1 << i) != 0)
        .map(|(_, d)| d.id.as_str())
        .collect::<Vec<_>>()
        .join(",")
}

/// The bits for a list of ids; ones the book no longer has are dropped.
pub fn found_from_ids(ids: &str) -> u64 {
    ids.split(',')
        .filter_map(|id| book().index(id.trim()))
        .fold(0, |m, i| m | 1 << i)
}

/// How one run went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub secs: u32,
    pub kills: u32,
    pub level: u32,
    pub won: bool,
    /// Whether a level breaker took a weapon past its top.
    pub broke: bool,
    pub difficulty: crate::Difficulty,
    /// Damage a second over the whole run.
    pub dps: u32,
    /// The weapons, then the passives, it ended with: each by its place in the book, and its level.
    pub kit: [Option<(u16, u8)>; RUN_KIT],
}

/// Most powerups a run's record keeps.
pub const RUN_KIT: usize = 12;

/// A powerup's id, by its place in the book.
pub fn powerup_id(def: usize) -> Option<&'static str> {
    book().defs.get(def).map(|d| d.id.as_str())
}

/// A powerup's icon, by its place in the book.
#[cfg(test)]
pub fn powerup_icon(def: usize) -> crate::art::Art {
    book().defs[def].icon
}

/// A powerup's place in the book, by its id.
pub fn powerup_index(id: &str) -> Option<usize> {
    book().index(id)
}

impl Unlock {
    /// A condition as a data file writes it; errors name `key`, the line's own word for it.
    pub fn parse(key: &str, text: &str) -> Result<Self, String> {
        let number = |w: &str| {
            w.parse::<u32>()
                .map_err(|_| format!("{w:?} isn't a whole number"))
        };
        let words: Vec<&str> = text.split_whitespace().collect();
        Ok(match words[..] {
            ["start"] => Unlock::Start,
            ["kills", v] => Unlock::Kills(number(v)?),
            ["night", v] => Unlock::Night(number(v)?),
            ["level", v] => Unlock::Level(number(v)?),
            ["nights", v] => Unlock::Nights(number(v)?),
            ["dawns", v] => Unlock::Dawns(number(v)?),
            ["breakers", v] => Unlock::Breakers(number(v)?),
            ["breaker_dawns", v] => Unlock::BreakerDawns(number(v)?),
            _ => {
                return Err(format!(
                    "{key} is start, kills N, night SECONDS, level N, nights N, dawns N, breakers N or breaker_dawns N"
                ));
            }
        })
    }

    /// Its words as a data file writes them.
    pub fn line(self) -> String {
        match self {
            Unlock::Start => "start".into(),
            Unlock::Kills(n) => format!("kills {n}"),
            Unlock::Night(n) => format!("night {n}"),
            Unlock::Level(n) => format!("level {n}"),
            Unlock::Nights(n) => format!("nights {n}"),
            Unlock::Dawns(n) => format!("dawns {n}"),
            Unlock::Breakers(n) => format!("breakers {n}"),
            Unlock::BreakerDawns(n) => format!("breaker_dawns {n}"),
        }
    }

    pub fn met(self, p: &Progress) -> bool {
        p.everything
            || match self {
                Unlock::Start => true,
                Unlock::Kills(n) => p.kills >= n,
                Unlock::Night(s) => p.best >= s,
                Unlock::Level(n) => p.best_level >= n,
                Unlock::Nights(n) => p.nights >= n,
                Unlock::Dawns(n) => p.dawns >= n,
                Unlock::Breakers(n) => p.breakers >= n,
                Unlock::BreakerDawns(n) => p.breaker_dawns >= n,
            }
    }

    /// Roughly how many seconds of play are left before it's met, to rank conditions of different kinds.
    pub fn effort(self, p: &Progress) -> f32 {
        let left =
            |have: u32, need: u32, secs_each: f32| need.saturating_sub(have) as f32 * secs_each;
        match self {
            Unlock::Start => 0.0,
            Unlock::Kills(n) => left(p.kills, n, 1.5),
            Unlock::Night(s) => left(p.best, s, 1.0),
            Unlock::Level(n) => left(p.best_level, n, 40.0),
            Unlock::Nights(n) => left(p.nights, n, 300.0),
            Unlock::Dawns(n) => left(p.dawns, n, 900.0),
            Unlock::Breakers(n) => left(p.breakers, n, 1200.0),
            Unlock::BreakerDawns(n) => left(p.breaker_dawns, n, 1800.0),
        }
    }

    /// What it takes, for the title screen.
    pub fn text(self) -> String {
        match self {
            Unlock::Start => tr("unlock.start").into(),
            Unlock::Kills(1) => tr("unlock.kill").into(),
            Unlock::Kills(n) => trf("unlock.kills", &[&n]),
            Unlock::Night(s) => trf("unlock.night", &[&(s / 60), &format_args!("{:02}", s % 60)]),
            Unlock::Level(n) => trf("unlock.level", &[&n]),
            Unlock::Nights(1) => tr("unlock.play").into(),
            Unlock::Nights(n) => trf("unlock.plays", &[&n]),
            Unlock::Dawns(1) => tr("unlock.dawn").into(),
            Unlock::Dawns(n) => trf("unlock.dawns", &[&n]),
            Unlock::Breakers(1) => tr("unlock.breaker").into(),
            Unlock::Breakers(n) => trf("unlock.breakers", &[&n]),
            Unlock::BreakerDawns(1) => tr("unlock.breaker_dawn").into(),
            Unlock::BreakerDawns(n) => trf("unlock.breaker_dawns", &[&n]),
        }
    }
}

/// A number a powerup's level sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    Cooldown,
    Damage,
    Count,
    Range,
    Area,
    Pierce,
    Speed,
    Duration,
    Spread,
    Knockback,
    Slow,
    Gap,
    MaxHp,
    Heal,
    Magnet,
    Armor,
    Regen,
    Crit,
    Reach,
    Luck,
    Greed,
    Revive,
    View,
    Grenades,
    Recharge,
    Cluster,
    Drums,
    Blast,
    Refill,
    Money,
    Soak,
    SoakBurn,
}

/// How a stat reads on a card.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    Number,
    Seconds,
    Percent,
    Chance,
}

impl Stat {
    const ALL: [Stat; 32] = [
        Stat::Cooldown,
        Stat::Damage,
        Stat::Count,
        Stat::Range,
        Stat::Area,
        Stat::Pierce,
        Stat::Speed,
        Stat::Duration,
        Stat::Spread,
        Stat::Knockback,
        Stat::Slow,
        Stat::Gap,
        Stat::MaxHp,
        Stat::Heal,
        Stat::Magnet,
        Stat::Armor,
        Stat::Regen,
        Stat::Crit,
        Stat::Reach,
        Stat::Luck,
        Stat::Greed,
        Stat::Revive,
        Stat::View,
        Stat::Grenades,
        Stat::Recharge,
        Stat::Cluster,
        Stat::Drums,
        Stat::Blast,
        Stat::Refill,
        Stat::Money,
        Stat::Soak,
        Stat::SoakBurn,
    ];

    fn key(self) -> &'static str {
        match self {
            Stat::Cooldown => "cooldown",
            Stat::Damage => "damage",
            Stat::Count => "count",
            Stat::Range => "range",
            Stat::Area => "area",
            Stat::Pierce => "pierce",
            Stat::Speed => "speed",
            Stat::Duration => "duration",
            Stat::Spread => "spread",
            Stat::Knockback => "knockback",
            Stat::Slow => "slow",
            Stat::Gap => "gap",
            Stat::MaxHp => "max_hp",
            Stat::Heal => "heal",
            Stat::Magnet => "magnet",
            Stat::Armor => "armor",
            Stat::Regen => "regen",
            Stat::Crit => "crit",
            Stat::Reach => "reach",
            Stat::Luck => "luck",
            Stat::Greed => "greed",
            Stat::Revive => "revive",
            Stat::View => "view",
            Stat::Grenades => "grenades",
            Stat::Recharge => "recharge",
            Stat::Cluster => "cluster",
            Stat::Drums => "drums",
            Stat::Blast => "blast",
            Stat::Refill => "refill",
            Stat::Money => "money",
            Stat::Soak => "soak",
            Stat::SoakBurn => "soak_burn",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Stat::Cooldown => tr("stat.every"),
            Stat::Damage => tr("stat.damage"),
            Stat::Count => tr("stat.count"),
            Stat::Range => tr("stat.range"),
            Stat::Area => tr("stat.area"),
            Stat::Pierce => tr("stat.pierce"),
            Stat::Speed => tr("stat.speed"),
            Stat::Duration => tr("stat.lasts"),
            Stat::Spread => tr("stat.spread"),
            Stat::Knockback => tr("stat.knockback"),
            Stat::Slow => tr("stat.slow"),
            Stat::Gap => tr("stat.gap"),
            Stat::MaxHp => tr("stat.max_hp"),
            Stat::Heal => tr("stat.heal"),
            Stat::Magnet => tr("stat.magnet"),
            Stat::Armor => tr("stat.armor"),
            Stat::Regen => tr("stat.regen"),
            Stat::Crit => tr("stat.crit"),
            Stat::Reach => tr("stat.reach"),
            Stat::Luck => tr("stat.luck"),
            Stat::Greed => tr("stat.greed"),
            Stat::Revive => tr("stat.revive"),
            Stat::View => tr("stat.view"),
            Stat::Grenades => tr("stat.grenades"),
            Stat::Recharge => tr("stat.recharge"),
            Stat::Cluster => tr("stat.cluster"),
            Stat::Drums => tr("stat.drums"),
            Stat::Blast => tr("stat.blast"),
            Stat::Refill => tr("stat.refill"),
            Stat::Money => tr("stat.hearts"),
            Stat::Soak => tr("stat.soaks"),
            Stat::SoakBurn => tr("stat.burns"),
        }
    }

    /// Passive stats a percentage scales, which multiply together rather than add.
    pub fn scales(self) -> bool {
        matches!(
            self,
            Stat::Damage
                | Stat::Cooldown
                | Stat::Speed
                | Stat::Magnet
                | Stat::Area
                | Stat::Reach
                | Stat::Greed
                | Stat::Knockback
                | Stat::View
                | Stat::Recharge
                | Stat::Blast
        )
    }

    fn for_weapons(self) -> bool {
        matches!(
            self,
            Stat::Cooldown
                | Stat::Damage
                | Stat::Count
                | Stat::Range
                | Stat::Area
                | Stat::Pierce
                | Stat::Speed
                | Stat::Duration
                | Stat::Spread
                | Stat::Knockback
                | Stat::Slow
                | Stat::Gap
                | Stat::Soak
                | Stat::SoakBurn
        )
    }

    fn for_passives(self) -> bool {
        !matches!(
            self,
            Stat::Count
                | Stat::Range
                | Stat::Duration
                | Stat::Spread
                | Stat::Slow
                | Stat::Gap
                | Stat::Refill
                | Stat::Money
                | Stat::Soak
                | Stat::SoakBurn
        )
    }

    /// A weapon's value for a stat the file leaves out.
    fn weapon_default(self) -> f32 {
        match self {
            Stat::Cooldown | Stat::Count | Stat::Duration => 1.0,
            Stat::Range => 100.0,
            Stat::Area => 20.0,
            Stat::Speed => 200.0,
            Stat::Spread => 30.0,
            Stat::Knockback => 30.0,
            Stat::Gap => 0.1,
            _ => 0.0,
        }
    }

    fn shown(self, kind: Kind) -> Shown {
        match self {
            _ if kind == Kind::Passive && self.scales() => Shown::Percent,
            Stat::Cooldown | Stat::Duration | Stat::Drums | Stat::Gap | Stat::Soak => {
                Shown::Seconds
            }
            Stat::Crit | Stat::Luck | Stat::Slow => Shown::Chance,
            _ => Shown::Number,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Def {
    pub id: String,
    pub name: Words,
    pub kind: Kind,
    pub does: Option<Does>,
    pub zone: Option<Zone>,
    pub icon: Art,
    pub unlock: Unlock,
    pub blurb: Words,
    pub max: u32,
    /// The chance, once its unlock is met, that a level-up offers it as a find.
    pub find: f32,
    /// Minutes into a night before it can turn up as a find.
    pub after: f32,
    /// Only found in the chest a horde's leader drops.
    pub chest: bool,
    /// For a weapon, the `effects.txt` effect it plays in place of its behaviour's own.
    pub effect: Option<String>,
    /// For a weapon that shoots, the effect its bullets fly as.
    pub bullet: Option<String>,
    /// For a weapon that lands tacks or plants mines, the effect they lie as.
    pub patch: Option<String>,
    /// For a weapon, the sound it makes in place of its behaviour's own.
    pub sound: Option<Sound>,
    /// For a weapon, how many rounds go by for each time its sound plays; 1 plays it for every one.
    pub sound_every: u32,
    /// For a weapon, a sound that follows its own, and the seconds it waits.
    pub sound_after: Option<Sound>,
    pub sound_delay: f32,
    /// For a weapon, the sound its shots, pops and throws make where they hit or land, in place of the thud or boom.
    pub sound_hit: Option<Sound>,
    /// For a gun, where it looks and how its shots spread.
    pub aim: Aim,
    pub pattern: Pattern,
    pub targets: Targets,
    /// For a burst that `targets each`, how far its later shots reach a zombie outside the view; None for its range.
    pub outside: Option<f32>,
    /// For a gun, degrees a second its shots turn toward their target, finding another if it falls; 0 flies straight.
    pub homing: f32,
    /// For a gun, the pixels of the blast each shot pops in where it hits or runs out; 0 for none.
    pub explode: f32,
    /// For a gun, pixels its shots climb on the way to their target before they dive onto it; 0 flies level.
    pub arc: f32,
    /// For a gun, its shots pass through every zombie but the one they were fired at while it stands.
    pub through: bool,
    /// For a dog, a bite that kills is ready again at once.
    pub kill_resets: bool,
    /// For a dog, with nothing to bite it brings its player a heart lying beyond their magnet.
    pub fetches: bool,
    /// For a dog, with nothing to bite or fetch it runs into a horde this far from its player; 0 never.
    pub charge: f32,
    /// For jumper cables, an arc also runs to the nearest living teammate within range.
    pub teammate: bool,
    /// For a lob, what it does where it lands.
    pub lands: Lands,
    /// For mines, the seconds each takes to arm.
    pub arm: f32,
    /// For a weapon, how each attack shakes the camera and lights the ground.
    pub feel: Feel,
    /// The player card whose own it is, offered only when that player is picked; None for every player.
    pub player: Option<String>,
    stats: Vec<(Stat, Vec<f32>)>,
}

/// How a weapon's attack feels: the camera's kick back and punch in, screen shake, and a flash of light with its
/// color (above 1 for brighter than white), reach in tiles and seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feel {
    pub kick: f32,
    pub punch: f32,
    pub shake: f32,
    pub flash: Option<([f32; 3], f32, f32)>,
}

/// The sounds with a voice of their own, by the name `sound` gives them; any other name is a group of clips.
pub const WEAPON_SOUNDS: [(&str, crate::Sfx); 6] = [
    ("shot", crate::Sfx::Shot),
    ("blast", crate::Sfx::Blast),
    ("slash", crate::Sfx::Slash),
    ("zap", crate::Sfx::Zap),
    ("bark", crate::Sfx::Bark),
    ("throw", crate::Sfx::Throw),
];

/// The most a gun's `homing` and `explode` can give.
pub const MAX_HOMING: f32 = 1440.0;
pub const MAX_EXPLODE: f32 = 80.0;
pub const MAX_ARC: f32 = 200.0;

/// Seconds a mine takes to arm when `arm` is left out, and the most it can take.
pub const DEFAULT_ARM: f32 = 0.6;
pub const MAX_ARM: f32 = 10.0;

/// The most sound groups one `powerups.txt` can name.
const MAX_GROUPS: usize = 256;

/// A weapon's `sound`: one with a voice of its own, or a group of clips by its place in the book's `sounds`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Cue(crate::Sfx),
    Group(u8),
}

/// Whether `name` can name a sound group: its clips are `NAME.ogg`, `NAME-2.ogg` and on, so it can't end in `-N`.
pub fn valid_sound_group(name: &str) -> bool {
    let variation = name
        .rsplit_once('-')
        .is_some_and(|(_, n)| n.parse::<u32>().is_ok());
    !name.is_empty()
        && name.len() <= 32
        && !variation
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

impl Def {
    /// Whether the player with `id`, the farmer's for "", can be offered it.
    pub fn for_player(&self, id: &str) -> bool {
        self.player.as_deref().is_none_or(|p| p == id)
    }

    /// The value of `stat` at `level`, counting from 1; one past `max` is the level breaker's.
    pub fn at(&self, stat: Stat, level: u32) -> f32 {
        match self.stats.iter().find(|(s, _)| *s == stat) {
            Some((_, v)) if level == self.max + 1 => broken(
                &v[..v.len().min(self.max as usize)],
                crate::tuning::tuning().breaker,
            ),
            Some((_, v)) => v[(level.max(1) as usize - 1).min(v.len() - 1)],
            None if self.kind == Kind::Weapon => stat.weapon_default(),
            None if stat.scales() => 1.0,
            None => 0.0,
        }
    }

    /// The card's zone tag, empty without a zone.
    pub fn zone_tag(&self) -> String {
        let Some(zone) = self.zone else {
            return String::new();
        };
        if self.targets == Targets::Each && self.outside != Some(0.0) && zone != Zone::Around {
            trf("zone.then_round", &[&zone.name()])
        } else {
            zone.name().into()
        }
    }

    /// The card's line for going from level `from` to `to`: the blurb when new, else what changes.
    pub fn change(&self, from: u32, to: u32) -> String {
        if from == 0 || self.kind == Kind::Filler {
            return self.blurb.show().to_string();
        }
        let show = |s: Stat, v: f32| match s.shown(self.kind) {
            Shown::Percent => format!("{:+.0}%", (v - 1.0) * 100.0),
            Shown::Seconds => format!("{}s", trim(v)),
            Shown::Chance => format!("{:.0}%", v * 100.0),
            Shown::Number => trim(v),
        };
        let parts: Vec<String> = self
            .stats
            .iter()
            .filter(|(s, _)| *s != Stat::Heal)
            .filter_map(|&(s, _)| {
                let (a, b) = (self.at(s, from), self.at(s, to));
                (a != b).then(|| format!("{} {} > {}", s.label(), show(s, a), show(s, b)))
            })
            .take(3)
            .collect();
        if parts.is_empty() {
            self.blurb.show().to_string()
        } else {
            parts.join("   ")
        }
    }
}

/// The top value plus `steps` of the last step the levels take, never crossing zero.
fn broken(v: &[f32], steps: f32) -> f32 {
    let top = v[v.len() - 1];
    let step = v
        .windows(2)
        .rev()
        .map(|w| w[1] - w[0])
        .find(|d| *d != 0.0)
        .unwrap_or(0.0);
    let out = top + step * steps;
    if top > 0.0 && out <= 0.0 {
        top * 0.5
    } else {
        out
    }
}

fn trim(v: f32) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[derive(Debug)]
pub struct Book {
    pub weapon_slots: usize,
    pub passive_slots: usize,
    /// What a run carries from the start at each difficulty, by place in the book.
    pub start: [Vec<usize>; 3],
    /// Grenades a run starts with at each difficulty, before a grenade belt.
    pub grenades: [u32; 3],
    /// The most powerups one run can find.
    pub finds: usize,
    /// Money for the first level-up.
    pub first_level: u32,
    pub defs: Vec<Def>,
    /// Icons named for a player's prop that wasn't installed when this was read, each drawn blank.
    missing: Vec<String>,
    /// The sound groups the weapons name, in the order first named.
    pub sounds: Vec<String>,
}

impl Book {
    pub fn index(&self, id: &str) -> Option<usize> {
        self.defs.iter().position(|d| d.id == id)
    }
}

/// The powerups in the shipped file.
pub fn book() -> &'static Book {
    static BOOK: PerSet<Book> = PerSet::new();
    BOOK.get_or_init(|| {
        let book = parse(&crate::data::powerups()).unwrap_or_else(|e| panic!("powerups.txt:{e}"));
        for name in &book.missing {
            crate::data::note(format!("powerups.txt: no prop called {name} for an icon"));
        }
        book
    })
}

/// A sprite by name: the catalog's, else a player's prop's. A prop that isn't installed yet, as when a mod is
/// checked before it loads, stands in as a blank, and `book` reports it.
fn sprite(name: &str) -> Option<Art> {
    let own = art::ALL
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, frames)| frames[0]);
    own.or_else(|| super::props::prop(name).and_then(|p| p.frames.first().copied()))
        .or_else(|| name.starts_with(super::props::PREFIX).then_some(art::WHITE))
}

const DEFAULT_FIND: f32 = 0.25;
/// Seconds a weapon's `sound_after` waits when `sound_delay` is left out.
pub const DEFAULT_SOUND_DELAY: f32 = 0.4;

fn valid_player(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= super::players::ID_MAX
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Reads the powerup file; an error names the line.
pub fn parse(text: &str) -> Result<Book, String> {
    let mut book = Book {
        weapon_slots: 6,
        passive_slots: 6,
        start: Default::default(),
        grenades: [3; 3],
        finds: 2,
        first_level: 5,
        defs: Vec::new(),
        missing: Vec::new(),
        sounds: Vec::new(),
    };
    let mut start: [Option<(usize, Vec<String>)>; 3] = Default::default();
    let mut icons: Vec<Option<String>> = Vec::new();
    let (mut does_said, mut lands_set): (Vec<Option<String>>, Vec<bool>) = Default::default();
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(id) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            if book.index(id).is_some() {
                return Err(format!("{n}: [{id}] appears twice"));
            }
            book.defs.push(Def {
                id: id.to_string(),
                name: id.into(),
                kind: Kind::Passive,
                does: None,
                zone: None,
                icon: art::WHITE,
                unlock: Unlock::Start,
                blurb: Words::default(),
                max: 1,
                find: DEFAULT_FIND,
                after: 0.0,
                chest: false,
                effect: None,
                bullet: None,
                patch: None,
                sound: None,
                sound_every: 1,
                sound_after: None,
                sound_hit: None,
                sound_delay: DEFAULT_SOUND_DELAY,
                aim: Aim::Nearest,
                pattern: Pattern::Fan,
                targets: Targets::Same,
                outside: None,
                homing: 0.0,
                explode: 0.0,
                arc: 0.0,
                through: false,
                kill_resets: false,
                fetches: false,
                charge: 0.0,
                teammate: false,
                lands: Lands::Blast,
                arm: DEFAULT_ARM,
                feel: Feel::default(),
                player: None,
                stats: Vec::new(),
            });
            icons.push(None);
            does_said.push(None);
            lands_set.push(false);
            continue;
        }
        let (key, rest) = line
            .split_once(char::is_whitespace)
            .map(|(k, r)| (k, r.trim()))
            .unwrap_or((line, ""));
        let (word, code) = language_line(key);
        let number = |w: &str| {
            w.parse::<u32>()
                .map_err(|_| format!("{n}: {w:?} isn't a whole number"))
        };
        let Some(def) = book.defs.last_mut() else {
            let words: Vec<&str> = rest.split_whitespace().collect();
            match (key, &words[..]) {
                ("slots", ["weapons", v]) => book.weapon_slots = number(v)? as usize,
                ("slots", ["passives", v]) => book.passive_slots = number(v)? as usize,
                ("start", [d, ids @ ..]) => {
                    let d = Tier::from_key(d).ok_or_else(|| {
                        format!("{n}: start names easy, normal or hard first, not {d:?}")
                    })?;
                    start[d as usize] = Some((n, ids.iter().map(|id| id.to_string()).collect()));
                }
                ("grenades", [v]) => book.grenades = [number(v)?; 3],
                ("grenades", [d, v]) => {
                    let d = Tier::from_key(d).ok_or_else(|| {
                        format!(
                            "{n}: grenades names easy, normal or hard, or just a number, not {d:?}"
                        )
                    })?;
                    book.grenades[d as usize] = number(v)?;
                }
                ("finds", [v]) => book.finds = number(v)? as usize,
                ("first_level", [v]) => book.first_level = number(v)?.max(1),
                _ => {
                    return Err(format!(
                        "{n}: expected slots, start, grenades, finds, first_level or a [powerup]"
                    ));
                }
            }
            continue;
        };
        match key {
            _ if matches!(word, "name" | "blurb") => {
                let words = if word == "name" { &mut def.name } else { &mut def.blurb };
                words.set(code, rest.to_string());
            }
            "icon" => *icons.last_mut().unwrap() = Some(rest.to_string()),
            "max" => def.max = number(rest)?.max(1),
            "find" => def.find = rest.parse::<f32>().ok().filter(|f| (0.0..=1.0).contains(f)).ok_or_else(|| format!("{n}: find is a chance from 0 to 1, not {rest:?}"))?,
            "after" => def.after = rest.parse::<f32>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("{n}: after is minutes into the night, not {rest:?}"))?,
            "chest" if rest.is_empty() => def.chest = true,
            "player" if valid_player(rest) => def.player = Some(rest.to_string()),
            "player" => return Err(format!("{n}: player names a player card's id, 1 to {} of a-z, 0-9 and _", super::players::ID_MAX)),
            "kind" => {
                def.kind = match rest {
                    "weapon" => Kind::Weapon,
                    "passive" => Kind::Passive,
                    "filler" => Kind::Filler,
                    _ => return Err(format!("{n}: kind is weapon, passive or filler, not {rest:?}")),
                }
            }
            "zone" => {
                def.zone = Some(match rest {
                    "ahead" => Zone::Ahead,
                    "around" => Zone::Around,
                    "behind" => Zone::Behind,
                    "far" | "map" => Zone::Far,
                    _ => return Err(format!("{n}: zone is ahead, around, behind or far, not {rest:?}")),
                })
            }
            "effect" | "bullet" | "patch" if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') => {
                *match key {
                    "effect" => &mut def.effect,
                    "bullet" => &mut def.bullet,
                    _ => &mut def.patch,
                } = Some(rest.to_string());
            }
            "effect" | "bullet" | "patch" => return Err(format!("{n}: {key} names an effects.txt section, such as slash")),
            "sound" | "sound_after" | "sound_hit" => {
                let sound = match WEAPON_SOUNDS.iter().find(|(k, _)| *k == rest) {
                    Some((_, s)) => Sound::Cue(*s),
                    None if !valid_sound_group(rest) => return Err(format!("{n}: {key} names a group of clips in lowercase letters, digits, _ and -, such as shot, not {rest:?}")),
                    None => {
                        let at = book.sounds.iter().position(|s| s == rest).unwrap_or(book.sounds.len());
                        if at == MAX_GROUPS {
                            return Err(format!("{n}: no more than {MAX_GROUPS} sound groups"));
                        }
                        if at == book.sounds.len() {
                            book.sounds.push(rest.to_string());
                        }
                        Sound::Group(at as u8)
                    }
                };
                *match key {
                    "sound" => &mut def.sound,
                    "sound_after" => &mut def.sound_after,
                    _ => &mut def.sound_hit,
                } = Some(sound);
            }
            "sound_every" => def.sound_every = rest.parse::<u32>().ok().filter(|v| (1..=100).contains(v)).ok_or_else(|| format!("{n}: sound_every is rounds, 1 to 100, not {rest:?}"))?,
            "sound_delay" => def.sound_delay = rest.parse::<f32>().ok().filter(|v| (0.0..=10.0).contains(v)).ok_or_else(|| format!("{n}: sound_delay is seconds, 0 to 10, not {rest:?}"))?,
            "aim" => {
                def.aim = match rest {
                    "nearest" => Aim::Nearest,
                    "ahead" => Aim::Ahead,
                    "behind" => Aim::Behind,
                    "around" => Aim::Around,
                    "strongest" => Aim::Strongest,
                    "farthest" => Aim::Farthest,
                    "random" => Aim::Random,
                    _ => return Err(format!("{n}: aim is nearest, ahead, behind, around, strongest, farthest or random, not {rest:?}")),
                }
            }
            "targets" => {
                def.targets = match rest {
                    "same" => Targets::Same,
                    "each" => Targets::Each,
                    _ => return Err(format!("{n}: targets is same or each, not {rest:?}")),
                }
            }
            "outside" => def.outside = Some(rest.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(|| format!("{n}: outside is pixels, 0 or more, not {rest:?}"))?),
            "kill_resets" => {
                def.kill_resets = match rest {
                    "1" => true,
                    "0" => false,
                    _ => return Err(format!("{n}: kill_resets is 1 or 0, not {rest:?}")),
                }
            }
            "fetches" => {
                def.fetches = match rest {
                    "1" => true,
                    "0" => false,
                    _ => return Err(format!("{n}: fetches is 1 or 0, not {rest:?}")),
                }
            }
            "homing" => def.homing = rest.parse::<f32>().ok().filter(|v| (0.0..=MAX_HOMING).contains(v)).ok_or_else(|| format!("{n}: homing is degrees a second a shot turns, 0 to {MAX_HOMING}, not {rest:?}"))?,
            "arc" => def.arc = rest.parse::<f32>().ok().filter(|v| (0.0..=MAX_ARC).contains(v)).ok_or_else(|| format!("{n}: arc is the pixels a shot climbs, 0 to {MAX_ARC}, not {rest:?}"))?,
            "explode" => def.explode = rest.parse::<f32>().ok().filter(|v| (0.0..=MAX_EXPLODE).contains(v)).ok_or_else(|| format!("{n}: explode is a blast's pixels, 0 to {MAX_EXPLODE}, not {rest:?}"))?,
            "arm" => def.arm = rest.parse::<f32>().ok().filter(|v| (0.0..=MAX_ARM).contains(v)).ok_or_else(|| format!("{n}: arm is the seconds a mine takes to arm, 0 to {MAX_ARM}, not {rest:?}"))?,
            "through" => {
                def.through = match rest {
                    "1" => true,
                    "0" => false,
                    _ => return Err(format!("{n}: through is 1 or 0, not {rest:?}")),
                }
            }
            "teammate" => {
                def.teammate = match rest {
                    "1" => true,
                    "0" => false,
                    _ => return Err(format!("{n}: teammate is 1 or 0, not {rest:?}")),
                }
            }
            "charge" => def.charge = rest.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0).ok_or_else(|| format!("{n}: charge is pixels, 0 or more, not {rest:?}"))?,
            "lands" => {
                def.lands = LANDS.iter().find(|(k, _)| *k == rest).map(|(_, l)| *l).ok_or_else(|| format!("{n}: lands is blast, fire, pool, flare or tacks, not {rest:?}"))?;
                lands_set[icons.len() - 1] = true;
            }
            "pattern" => {
                def.pattern = match rest {
                    "fan" => Pattern::Fan,
                    "ring" => Pattern::Ring,
                    "spray" => Pattern::Spray,
                    "burst" => Pattern::Burst,
                    _ => return Err(format!("{n}: pattern is fan, ring, spray or burst, not {rest:?}")),
                }
            }
            "kick" | "punch" | "shake" => {
                let v = rest.parse::<f32>().ok().filter(|v| (0.0..=10.0).contains(v)).ok_or_else(|| format!("{n}: {key} takes a number from 0 to 10"))?;
                *match key {
                    "kick" => &mut def.feel.kick,
                    "punch" => &mut def.feel.punch,
                    _ => &mut def.feel.shake,
                } = v;
            }
            "flash" => {
                let v: Vec<f32> = rest.split_whitespace().map(|w| w.parse().ok().filter(|v: &f32| (0.0..=10.0).contains(v))).collect::<Option<_>>().unwrap_or_default();
                let [r, g, b, range, life] = v[..] else { return Err(format!("{n}: flash takes red, green and blue, reach and seconds, such as 1.2 0.85 0.4 3.5 0.07")) };
                def.feel.flash = Some(([r, g, b], range, life));
            }
            "does" => {
                def.does = Some(Does::from_key(rest).ok_or_else(|| format!("{n}: no weapon behaviour called {rest:?}"))?);
                does_said[icons.len() - 1] = Some(rest.to_string());
            }
            "unlock" => def.unlock = Unlock::parse(key, rest).map_err(|e| format!("{n}: {e}"))?,
            _ => {
                let stat = Stat::ALL.iter().copied().find(|s| s.key() == key).ok_or_else(|| format!("{n}: no stat called {key:?}"))?;
                if def.stats.iter().any(|(s, _)| *s == stat) {
                    return Err(format!("{n}: {key} appears twice in [{}]", def.id));
                }
                let values = rest
                    .split_whitespace()
                    .map(|w| match w.strip_suffix('%') {
                        Some(p) => p.parse::<f32>().map(|p| 1.0 + p / 100.0),
                        None => w.parse::<f32>(),
                    })
                    .collect::<Result<Vec<f32>, _>>()
                    .map_err(|_| format!("{n}: {key} needs numbers, one per level"))?;
                if values.is_empty() {
                    return Err(format!("{n}: {key} needs at least one value"));
                }
                if values.iter().any(|v| !v.is_finite()) {
                    return Err(format!("{n}: {key} needs numbers, one per level"));
                }
                def.stats.push((stat, values));
            }
        }
    }
    for (kit, start) in book.start.iter_mut().zip(start) {
        match start {
            Some((n, ids)) => {
                for id in ids {
                    let i = book.defs.iter().position(|d| d.id == id).ok_or_else(|| {
                        format!("{n}: start names {id:?}, which has no [section]")
                    })?;
                    if book.defs[i].kind != Kind::Weapon || book.defs[i].unlock != Unlock::Start {
                        return Err(format!(
                            "{n}: start takes weapons unlocked from the start, and {id} isn't one"
                        ));
                    }
                    if book.defs[i].player.is_some() {
                        return Err(format!(
                            "{n}: start takes weapons every player can carry, and {id} is one player's own; a player card's start can name it"
                        ));
                    }
                    kit.push(i);
                }
            }
            None => kit.extend(
                book.defs
                    .iter()
                    .position(|d| d.kind == Kind::Weapon && d.player.is_none()),
            ),
        }
    }
    if book.defs.len() > 64 {
        return Err(" more than 64 powerups; the save keeps found ones as 64 bits".into());
    }
    for (((def, icon), said), lands_set) in book
        .defs
        .iter_mut()
        .zip(icons)
        .zip(does_said)
        .zip(lands_set)
    {
        let icon = icon.unwrap_or_else(|| format!("ICON_{}", def.id.to_ascii_uppercase()));
        def.icon = sprite(&icon).ok_or_else(|| {
            format!(
                " [{}] has no sprite called {icon}; add it to art.txt",
                def.id
            )
        })?;
        if def.icon == art::WHITE
            && icon.starts_with(super::props::PREFIX)
            && super::props::prop(&icon).is_none()
        {
            book.missing.push(icon);
        }
        let wrong = def.stats.iter().find(|(s, _)| match def.kind {
            Kind::Weapon => !s.for_weapons(),
            Kind::Passive => !s.for_passives(),
            Kind::Filler => {
                !matches!(s, Stat::Heal | Stat::Refill | Stat::Money) && !s.for_passives()
            }
        });
        if let Some((s, _)) = wrong {
            return Err(format!(
                " [{}] is a {:?} and can't have {}",
                def.id,
                def.kind,
                s.key()
            )
            .to_lowercase());
        }
        if def.kind == Kind::Filler && def.player.is_some() {
            return Err(format!(
                " [{}] is a filler, which every player needs, so it can't be one player's own",
                def.id
            ));
        }
        if def.kind == Kind::Weapon {
            def.does = Some(
                def.does
                    .or_else(|| Does::from_key(&def.id))
                    .ok_or_else(|| {
                        format!(" [{}] needs `does` to say which weapon it fires", def.id)
                    })?,
            );
            let said = said.as_deref().unwrap_or(&def.id);
            if let Some(&(_, lands, bullet)) = LOBS.iter().find(|(k, ..)| *k == said) {
                if !lands_set {
                    def.lands = lands;
                }
                def.bullet.get_or_insert_with(|| bullet.to_string());
            }
        }
    }
    if !book.defs.iter().any(|d| d.kind == Kind::Filler) {
        return Err(" no filler; a level-up offers one once there's nothing else to take".into());
    }
    Ok(book)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_reads_and_has_enough_to_choose_from() {
        let b = book();
        let count = |k: Kind| b.defs.iter().filter(|d| d.kind == k).count();
        assert!(count(Kind::Weapon) + count(Kind::Passive) >= 30);
        assert!(
            count(Kind::Filler) >= 3,
            "fillers fill all three cards when nothing else is left"
        );
        let weapons: Vec<&Def> = b.defs.iter().filter(|d| d.kind == Kind::Weapon).collect();
        let start: Vec<&Def> = weapons
            .iter()
            .copied()
            .filter(|d| d.unlock == Unlock::Start)
            .collect();
        assert!(
            start.len() <= b.weapon_slots && start.len() * 2 < weapons.len(),
            "a first run spreads out, the rest unlocked over time"
        );
        for zone in weapons.iter().filter_map(|d| d.zone) {
            assert!(
                start.iter().any(|d| d.zone == Some(zone)),
                "a weapon for {zone:?} from the start"
            );
        }
        let ids = |d: Tier| {
            b.start[d as usize]
                .iter()
                .map(|&i| b.defs[i].id.as_str())
                .collect::<Vec<_>>()
        };
        for d in Tier::ALL {
            assert_eq!(ids(d), ["pistol", "knife"], "{d:?}");
        }
        assert_eq!(b.grenades, [2, 1, 1]);
        assert!(
            b.defs
                .iter()
                .filter(|d| d.kind == Kind::Weapon)
                .all(|d| d.zone.is_some())
        );
    }

    #[test]
    fn checking_a_mod_before_its_props_load_leaves_no_problem_behind() {
        let b = parse("[pp]\nicon PROP_ICON_NOT_YET\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        assert_eq!(
            (b.defs[0].icon, b.missing.as_slice()),
            (art::WHITE, ["PROP_ICON_NOT_YET".to_string()].as_slice())
        );
        assert!(
            !crate::data::noted()
                .iter()
                .any(|n| n.contains("PROP_ICON_NOT_YET")),
            "only the book the game plays with reports it"
        );
    }

    #[test]
    fn a_weapons_levels_read_as_the_game_plays_them() {
        let text = crate::harvest::built_in_table("powerups.txt").unwrap();
        let w = weapon_levels(text, "pistol").unwrap();
        let stat = |k: &str| w.stats.iter().find(|s| s.0 == k).cloned().unwrap();
        assert_eq!(w.max, 8);
        assert_eq!(
            stat("damage"),
            (
                "damage",
                true,
                vec![12.0, 14.0, 14.0, 16.0, 16.0, 16.0, 18.0, 19.0]
            )
        );
        assert_eq!(
            stat("area"),
            ("area", false, vec![20.0; 8]),
            "a stat left out is its default at every level"
        );
        assert!(weapon_levels(text, "nope").is_err() && weapon_levels("[x]\n", "x").is_err());
        assert!(
            weapon_behaviours()
                .iter()
                .all(|k| Does::from_key(k).is_some())
        );
        assert_eq!(
            weapon_stats().iter().map(|s| s.0).collect::<Vec<_>>(),
            w.stats.iter().map(|s| s.0).collect::<Vec<_>>()
        );
    }

    #[test]
    fn the_broken_level_adds_the_last_step_and_never_crosses_zero() {
        assert!((broken(&[0.6, 0.5, 0.5], 2.0) - 0.3).abs() < 1e-6);
        assert_eq!(broken(&[12.0, 14.0, 19.0], 2.0), 29.0);
        assert_eq!(broken(&[150.0], 2.0), 150.0, "one value has no step");
        assert_eq!(
            broken(&[0.1, 0.05], 2.0),
            0.025,
            "a step down past zero halves instead"
        );
    }

    #[test]
    fn levels_read_their_value_and_short_lists_repeat_the_last() {
        let b = parse("[gun]\nkind weapon\ndoes pistol\nicon WHITE\nmax 3\ndamage 1 2 3\n[pp]\nicon WHITE\nmax 2\ndamage +10% +25%\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        let (gun, pp) = (&b.defs[0], &b.defs[1]);
        assert_eq!(
            [1, 2, 3, 9].map(|l| gun.at(Stat::Damage, l)),
            [1.0, 2.0, 3.0, 3.0]
        );
        assert_eq!(
            gun.at(Stat::Range, 1),
            100.0,
            "left out, a weapon stat has its default"
        );
        assert!((pp.at(Stat::Damage, 2) - 1.25).abs() < 1e-6);
        assert_eq!(
            pp.at(Stat::Greed, 1),
            1.0,
            "a percentage left out changes nothing"
        );
        assert_eq!(pp.at(Stat::Armor, 1), 0.0);
        assert_eq!(pp.change(1, 2), "Damage +10% > +25%");
        assert_eq!(gun.change(0, 1), "", "a new card shows its blurb");
    }

    #[test]
    fn a_weapon_can_play_its_own_effect_bullet_and_sound() {
        let b = parse("[cleaver]\nkind weapon\ndoes knife\nicon WHITE\neffect red_slash\nbullet bullet_3d\nsound blast\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        let d = &b.defs[0];
        assert_eq!(
            (d.effect.as_deref(), d.bullet.as_deref(), d.sound),
            (
                Some("red_slash"),
                Some("bullet_3d"),
                Some(Sound::Cue(crate::Sfx::Blast))
            )
        );
        let groups = parse("[a]\nkind weapon\ndoes gun\nicon WHITE\nsound moo\n[b]\nkind weapon\ndoes gun\nicon WHITE\nsound kill-big\n[c]\nkind weapon\ndoes gun\nicon WHITE\nsound moo\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        assert_eq!(
            groups.defs[..3].iter().map(|d| d.sound).collect::<Vec<_>>(),
            [
                Some(Sound::Group(0)),
                Some(Sound::Group(1)),
                Some(Sound::Group(0))
            ]
        );
        assert_eq!(
            groups.sounds,
            ["moo", "kill-big"],
            "any name is a group, each listed once"
        );
        for bad in ["Moo", "moo-2", "a b", "moo.ogg"] {
            assert!(
                parse(&format!("[a]\nicon WHITE\nsound {bad}"))
                    .unwrap_err()
                    .starts_with("3: sound names a group"),
                "{bad}"
            );
        }
        assert!(
            parse("[a]\nicon WHITE\neffect Red")
                .unwrap_err()
                .starts_with("3: effect names")
        );
        let rifle = parse("[r]\nkind weapon\ndoes gun\nicon WHITE\nsound rifle\nsound_after bolt\nsound_delay 0.5\nsound_every 3\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        let r = &rifle.defs[0];
        assert_eq!(
            (r.sound, r.sound_after, r.sound_delay, r.sound_every),
            (Some(Sound::Group(0)), Some(Sound::Group(1)), 0.5, 3)
        );
        assert_eq!(
            rifle.sounds,
            ["rifle", "bolt"],
            "a follow-up's clips load with the rest"
        );
        assert_eq!(
            (
                groups.defs[0].sound_after,
                groups.defs[0].sound_delay,
                groups.defs[0].sound_every
            ),
            (None, DEFAULT_SOUND_DELAY, 1)
        );
        for (line, says) in [
            ("sound_after Bolt", "3: sound_after names a group"),
            ("sound_every 0", "3: sound_every is rounds"),
            ("sound_delay -1", "3: sound_delay is seconds"),
        ] {
            assert!(
                parse(&format!("[a]\nicon WHITE\n{line}"))
                    .unwrap_err()
                    .starts_with(says),
                "{line}"
            );
        }
        let lob = parse("[pot]\nkind weapon\ndoes lob\nlands tacks\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        assert_eq!(
            (lob.defs[0].does, lob.defs[0].lands),
            (Some(Does::Lob), Lands::Tacks)
        );
        let lands: Vec<Lands> = weapon_lands().iter().map(|l| parse(&format!("[g]\nkind weapon\ndoes lob\nlands {l}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).unwrap().defs[0].lands).collect();
        assert_eq!(
            lands,
            [
                Lands::Blast,
                Lands::Fire,
                Lands::Pool,
                Lands::Flare,
                Lands::Tacks
            ]
        );
        let old = parse("[molotov]\nkind weapon\nicon WHITE\n[f]\nkind weapon\ndoes flare\nicon WHITE\n[t]\nkind weapon\ndoes molotov\nlands tacks\nbullet nail\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        assert_eq!(
            old.defs[..3]
                .iter()
                .map(|d| (d.does, d.lands, d.bullet.as_deref()))
                .collect::<Vec<_>>(),
            [
                (Some(Does::Lob), Lands::Pool, Some("molotov")),
                (Some(Does::Lob), Lands::Flare, Some("flare")),
                (Some(Does::Lob), Lands::Tacks, Some("nail")),
            ],
            "does molotov and does flare are lobs with their own defaults, and a section's lines win"
        );
        assert!(
            parse("[a]\nicon WHITE\nlands moon")
                .unwrap_err()
                .starts_with("3: lands is")
        );
        let g = parse("[nova]\nkind weapon\ndoes gun\naim around\npattern ring\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        assert_eq!(
            (g.defs[0].does, g.defs[0].aim, g.defs[0].pattern),
            (Some(Does::Gun), Aim::Around, Pattern::Ring)
        );
        let patterns: Vec<Pattern> = weapon_patterns().iter().map(|p| parse(&format!("[g]\nkind weapon\ndoes gun\npattern {p}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).unwrap().defs[0].pattern).collect();
        assert_eq!(
            patterns,
            [Pattern::Fan, Pattern::Ring, Pattern::Spray, Pattern::Burst]
        );
        let targets: Vec<Targets> = weapon_targets().iter().map(|t| parse(&format!("[g]\nkind weapon\ndoes gun\ntargets {t}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).unwrap().defs[0].targets).collect();
        assert_eq!(
            (targets, g.defs[0].targets),
            (vec![Targets::Same, Targets::Each], Targets::Same),
            "the same when left out"
        );
        assert!(
            parse("[g]\nkind weapon\ntargets all\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")
                .is_err()
        );
        assert!(
            parse("[a]\nicon WHITE\naim up")
                .unwrap_err()
                .starts_with("3: aim is")
        );
        let aims: Vec<Aim> = weapon_aims().iter().map(|a| parse(&format!("[g]\nkind weapon\ndoes gun\naim {a}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).unwrap().defs[0].aim).collect();
        assert_eq!(
            aims,
            [
                Aim::Nearest,
                Aim::Ahead,
                Aim::Behind,
                Aim::Around,
                Aim::Strongest,
                Aim::Farthest,
                Aim::Random
            ]
        );
        let g = parse("[g]\nkind weapon\ndoes gun\nhoming 270\nexplode 18\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        assert_eq!(
            (g.defs[0].homing, g.defs[0].explode, g.defs[0].through),
            (270.0, 18.0, false)
        );
        assert!(parse("[g]\nkind weapon\ndoes gun\nthrough 1\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n").unwrap().defs[0].through);
        assert!(
            parse("[a]\nicon WHITE\nhoming -1")
                .unwrap_err()
                .starts_with("3: homing is")
        );
        assert!(
            parse("[a]\nicon WHITE\nexplode 1000")
                .unwrap_err()
                .starts_with("3: explode is")
        );
        let outside = |v: &str| {
            parse(&format!("[g]\nkind weapon\ndoes gun\noutside {v}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).map(|b| b.defs[0].outside)
        };
        assert_eq!(
            (outside("40"), outside("0"), g.defs[0].outside),
            (Ok(Some(40.0)), Ok(Some(0.0)), None),
            "the whole range when left out"
        );
        let resets = |v: &str| {
            parse(&format!("[d]\nkind weapon\ndoes dog\nkill_resets {v}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).map(|b| b.defs[0].kill_resets)
        };
        assert_eq!(
            (resets("1"), resets("0"), g.defs[0].kill_resets),
            (Ok(true), Ok(false), false),
            "off when left out"
        );
        assert!(
            resets("yes")
                .unwrap_err()
                .starts_with("4: kill_resets is 1 or 0")
        );
        let fetches = |v: &str| {
            parse(&format!("[d]\nkind weapon\ndoes dog\nfetches {v}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).map(|b| b.defs[0].fetches)
        };
        assert_eq!(
            (fetches("1"), fetches("0"), g.defs[0].fetches),
            (Ok(true), Ok(false), false),
            "off when left out"
        );
        assert!(
            fetches("yes")
                .unwrap_err()
                .starts_with("4: fetches is 1 or 0")
        );
        let charge = |v: &str| {
            parse(&format!("[d]\nkind weapon\ndoes dog\ncharge {v}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).map(|b| b.defs[0].charge)
        };
        assert_eq!(
            (charge("160"), charge("0"), g.defs[0].charge),
            (Ok(160.0), Ok(0.0), 0.0),
            "never when left out"
        );
        assert!(charge("-1").unwrap_err().starts_with("4: charge is pixels"));
        let teammate = |v: &str| {
            parse(&format!("[d]\nkind weapon\ndoes jumper_cables\nteammate {v}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).map(|b| b.defs[0].teammate)
        };
        assert_eq!(
            (teammate("1"), teammate("0"), g.defs[0].teammate),
            (Ok(true), Ok(false), false),
            "off when left out"
        );
        assert!(
            teammate("yes")
                .unwrap_err()
                .starts_with("4: teammate is 1 or 0")
        );
        let arm = |v: &str| {
            parse(&format!("[d]\nkind weapon\ndoes mine\narm {v}\nicon WHITE\n[cash]\nkind filler\nicon WHITE\n")).map(|b| (b.defs[0].does, b.defs[0].arm))
        };
        assert_eq!(arm("1.5"), Ok((Some(Does::Mine), 1.5)));
        assert_eq!(arm("0"), Ok((Some(Does::Mine), 0.0)));
        assert_eq!(g.defs[0].arm, DEFAULT_ARM, "when left out");
        for bad in ["-1", "11", "soon"] {
            assert!(arm(bad).unwrap_err().starts_with("4: arm is the seconds"));
        }
        assert!(outside("-1").is_err() && outside("far").is_err());
    }

    #[test]
    fn a_card_names_where_a_burst_that_targets_each_reaches() {
        let tag = |lines: &str| {
            parse(&format!("[w]\nkind weapon\ndoes pistol\npattern burst\nicon WHITE\n{lines}\n[cash]\nkind filler\nicon WHITE\n")).unwrap().defs[0].zone_tag()
        };
        assert_eq!(tag("zone ahead\ntargets each"), "AHEAD, THEN ALL ROUND");
        assert_eq!(
            tag("zone ahead\ntargets each\noutside 40"),
            "AHEAD, THEN ALL ROUND"
        );
        assert_eq!(
            tag("zone ahead\ntargets each\noutside 0"),
            "AHEAD",
            "only what's in view"
        );
        assert_eq!(tag("zone far\ntargets each"), "FAR, THEN ALL ROUND");
        assert_eq!(tag("zone around\ntargets each"), "AROUND");
        assert_eq!(tag("zone behind"), "BEHIND");
        assert_eq!(tag("targets each"), "");
        let pistol = book().defs.iter().find(|d| d.name == "Pistol").unwrap();
        assert_eq!(pistol.zone_tag(), "AHEAD, THEN ALL ROUND");
    }

    #[test]
    fn every_zone_and_unlock_the_editors_offer_reads_and_map_still_reads_as_far() {
        let one = |line: &str| {
            parse(&format!(
                "[w]\nkind weapon\ndoes gun\nicon WHITE\n{line}\n[cash]\nkind filler\nicon WHITE\n"
            ))
            .map(|b| (b.defs[0].zone, b.defs[0].unlock))
        };
        let zones: Vec<Option<Zone>> = powerup_zones()
            .iter()
            .map(|z| one(&format!("zone {z}")).unwrap().0)
            .collect();
        assert_eq!(
            zones,
            [
                Some(Zone::Ahead),
                Some(Zone::Around),
                Some(Zone::Behind),
                Some(Zone::Far)
            ]
        );
        assert_eq!(
            one("zone map").unwrap().0,
            Some(Zone::Far),
            "packs written before far still load"
        );
        assert_eq!(Zone::Far.name(), "FAR");
        for c in unlock_conditions() {
            let line = if c == "start" {
                "unlock start".to_string()
            } else {
                format!("unlock {c} 1")
            };
            assert!(one(&line).is_ok(), "{line}");
        }
        assert_eq!(one("unlock breakers 1").unwrap().1, Unlock::Breakers(1));
        assert_eq!(
            one("unlock breaker_dawns 2").unwrap().1,
            Unlock::BreakerDawns(2)
        );
    }

    #[test]
    fn a_weapon_reads_its_feel_and_the_shipped_ones_keep_theirs() {
        let rifle = &book().defs[book().index("rifle").unwrap()].feel;
        assert_eq!(
            *rifle,
            Feel {
                kick: 0.05,
                punch: 2.0,
                shake: 0.1,
                flash: Some(([1.6, 1.2, 0.7], 5.0, 0.1))
            }
        );
        assert_eq!(
            book().defs[book().index("crows").unwrap()].feel,
            Feel::default(),
            "none when left out"
        );
        assert!(
            parse("[a]\nicon WHITE\nkick lots")
                .unwrap_err()
                .starts_with("3: kick takes")
        );
        assert!(
            parse("[a]\nicon WHITE\nflash 1 1 1")
                .unwrap_err()
                .starts_with("3: flash takes")
        );
        assert!(
            parse("[a]\nicon WHITE\nflash 1 1 1 20 0.1 0.2")
                .unwrap_err()
                .starts_with("3: flash takes"),
            "a number out of range isn't dropped"
        );
    }

    #[test]
    fn a_player_line_keeps_a_powerup_to_that_player() {
        let b = parse("[gun]\nkind weapon\nicon WHITE\ndoes pistol\n[urumi]\nkind weapon\nicon WHITE\ndoes blade\nplayer kd\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        assert_eq!(b.defs[1].player.as_deref(), Some("kd"));
        assert!(
            b.defs[1].for_player("kd") && !b.defs[1].for_player("") && !b.defs[1].for_player("jo")
        );
        assert!(
            b.defs[0].for_player("kd") && b.defs[0].for_player(""),
            "without the line, every player's"
        );
        assert_eq!(
            b.start[0],
            [0],
            "the game's start passes over another's own"
        );
        assert!(
            parse("[a]\nicon WHITE\nplayer Kd")
                .unwrap_err()
                .starts_with("3: player names")
        );
        assert!(
            parse("[cash]\nkind filler\nicon WHITE\nplayer kd")
                .unwrap_err()
                .contains("filler")
        );
        let start = "start normal urumi\n[urumi]\nkind weapon\nicon WHITE\ndoes blade\nplayer kd\n[cash]\nkind filler\nicon WHITE\n";
        assert!(
            parse(start)
                .unwrap_err()
                .starts_with("1: start takes weapons every player")
        );
        assert_eq!(
            owners("[a]\n[urumi]  # hers\nplayer kd\n"),
            [("urumi".to_string(), "kd".to_string())]
        );
    }

    #[test]
    fn a_hidden_powerup_is_never_owned_found_or_counted() {
        let pistol = book().index("pistol").unwrap();
        assert_eq!(hidden_for(""), 0, "the game's own are every player's");
        let p = Progress {
            everything: true,
            hidden: 1 << pistol,
            ..Progress::default()
        };
        assert!(!p.owns(pistol) && !p.findable(pistol));
        let crows = book().index("crows").unwrap();
        assert!(p.owns(crows));
        assert!(
            !Progress {
                kills: u32::MAX,
                hidden: 1 << crows,
                ..Progress::default()
            }
            .findable(crows)
        );
        let (open, all, _) = super::super::unlocked(&p);
        assert_eq!(
            (open, all + 1),
            (
                all,
                super::super::unlocked(&Progress {
                    everything: true,
                    ..Progress::default()
                })
                .1
            )
        );
    }

    #[test]
    fn finds_read_their_chance_minute_and_chest() {
        let b = parse("[a]\nicon WHITE\n[b]\nicon WHITE\nfind 0.1\nafter 3\nchest\n[cash]\nkind filler\nicon WHITE\n").unwrap();
        assert_eq!(
            (b.defs[0].find, b.defs[0].after, b.defs[0].chest),
            (DEFAULT_FIND, 0.0, false)
        );
        assert_eq!(
            (b.defs[1].find, b.defs[1].after, b.defs[1].chest),
            (0.1, 3.0, true)
        );
        assert!(
            parse("[a]\nicon WHITE\nfind 2")
                .unwrap_err()
                .starts_with("3:")
        );
        assert!(
            parse("[a]\nicon WHITE\nchest yes")
                .unwrap_err()
                .starts_with("3:")
        );
        assert_eq!(found_from_ids(&found_ids(0b101)), 0b101);
        assert_eq!(
            found_from_ids("pistol, nope"),
            1,
            "an id the book lost is dropped"
        );
    }

    #[test]
    fn mistakes_name_their_line() {
        for (text, line) in [
            ("[a]\nicon WHITE\ndamgae 3", "3:"),
            ("[a]\nkind gun", "2:"),
            ("slots weapons x", "1:"),
            ("[a]\nicon WHITE\n[a]", "3:"),
            ("[a]\nicon WHITE\nunlock kills", "3:"),
            ("start nope\n[a]\nicon WHITE", "1:"),
            ("start a\n[a]\nicon WHITE", "1:"),
        ] {
            let e = parse(text).err().unwrap();
            assert!(e.starts_with(line), "{text:?}: {e}");
        }
        assert!(
            parse("[laser]\nkind weapon\nicon WHITE")
                .unwrap_err()
                .contains("does")
        );
        assert!(parse("[a]\nicon NOPE").unwrap_err().contains("NOPE"));
        assert!(
            parse("[a]\nkind weapon\ndoes knife\nicon WHITE\narmor 2")
                .unwrap_err()
                .contains("armor")
        );
        assert!(parse("[a]\nicon WHITE").unwrap_err().contains("no filler"));
        assert!(parse("# nothing").unwrap_err().contains("no filler"));
        assert!(
            parse("[a]\nicon WHITE\ndamage +10% inf")
                .unwrap_err()
                .starts_with("3: damage")
        );
        assert!(
            parse("[a]\nicon WHITE\nafter NaN")
                .unwrap_err()
                .starts_with("3: after")
        );
    }

    #[test]
    fn unlocks_follow_progress_over_runs() {
        let p = Progress::default().after(Run {
            secs: 130,
            kills: 120,
            level: 6,
            won: false,
            ..Run::default()
        });
        assert!(Unlock::Kills(100).met(&p) && !Unlock::Kills(250).met(&p));
        assert!(
            Unlock::Night(120).met(&p) && Unlock::Level(5).met(&p) && Unlock::Nights(1).met(&p)
        );
        assert!(!Unlock::Dawns(1).met(&p));
        let p = p.after(Run {
            secs: 600,
            kills: 10,
            level: 3,
            won: true,
            ..Run::default()
        });
        assert_eq!(
            (p.kills, p.best, p.best_level, p.nights, p.dawns),
            (130, 600, 6, 2, 1)
        );
        assert!(Unlock::Dawns(1).met(&Progress {
            everything: true,
            ..Progress::default()
        }));
        let fresh = Progress::default();
        assert!(Unlock::Kills(100).effort(&fresh) < Unlock::Kills(500).effort(&fresh));
        assert!(Unlock::Night(120).effort(&fresh) < Unlock::Dawns(1).effort(&fresh));
    }

    #[test]
    fn unlock_text_counts_one_in_the_singular_and_more_in_the_plural() {
        let said = |u: Unlock| u.text();
        assert_eq!(said(Unlock::Nights(1)), "Play 1 night");
        assert_eq!(said(Unlock::Nights(10)), "Play 10 nights");
        assert_eq!(said(Unlock::Kills(1)), "Kill 1 zombie in all");
        assert_eq!(said(Unlock::Kills(100)), "Kill 100 zombies in all");
        assert_eq!(said(Unlock::Dawns(1)), "Survive until dawn");
        assert_eq!(said(Unlock::Dawns(3)), "Survive until dawn 3 times");
        assert_eq!(said(Unlock::Breakers(1)), "Break a weapon past its top");
        assert_eq!(
            said(Unlock::Breakers(2)),
            "Break a weapon past its top in 2 nights"
        );
        assert_eq!(
            said(Unlock::BreakerDawns(1)),
            "Break a weapon past its top, then survive until dawn"
        );
        assert_eq!(
            said(Unlock::BreakerDawns(2)),
            "Break a weapon past its top and survive until dawn 2 times"
        );
        assert_eq!(said(Unlock::Level(1)), "Reach level 1 in one night");
        assert_eq!(said(Unlock::Night(61)), "Survive 1:01 in one night");
    }

    #[test]
    fn a_level_breaker_counts_and_counts_again_when_the_night_reaches_dawn() {
        let p = Progress::default().after(Run {
            broke: true,
            ..Run::default()
        });
        assert!(Unlock::Breakers(1).met(&p) && !Unlock::BreakerDawns(1).met(&p));
        let p = p.after(Run {
            won: true,
            ..Run::default()
        });
        assert!(!Unlock::BreakerDawns(1).met(&p), "a dawn without a breaker");
        let p = p.after(Run {
            broke: true,
            won: true,
            ..Run::default()
        });
        assert_eq!((p.breakers, p.breaker_dawns, p.dawns), (2, 1, 2));
        assert!(Unlock::BreakerDawns(1).met(&p) && Unlock::Breakers(2).met(&p));
        assert!(
            Unlock::Breakers(1).effort(&Progress::default())
                < Unlock::BreakerDawns(1).effort(&Progress::default())
        );
    }
}
