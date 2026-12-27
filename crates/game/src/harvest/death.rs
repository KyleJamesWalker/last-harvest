//! How a dead zombie goes down: the pieces of its picture at each moment. Only looks; the night's rules never read it.

use std::f32::consts::{PI, TAU};

use super::juice::Corpse;
use super::powerups::Does;
use crate::fmath as fm;
use crate::sets::PerSet;

/// How a body leaves its feet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Death {
    /// Tips over whole, the way it was hit.
    #[default]
    Topple,
    /// Drops to its knees, sways, then keels over.
    Knees,
    /// Thrown off its feet, bounces and slides.
    Flung,
    /// Cut at the waist: the top flies off and the legs stand a moment.
    Split,
    /// Chars where it stands and crumbles from the head down.
    Ash,
    /// Dragged back under the field.
    Soil,
}

impl Death {
    pub const ALL: [Self; 6] = [
        Self::Topple,
        Self::Knees,
        Self::Flung,
        Self::Split,
        Self::Ash,
        Self::Soil,
    ];

    pub fn name(self) -> &'static str {
        ["topple", "knees", "flung", "split", "ash", "soil"][self as usize]
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.name() == text)
    }
}

/// What put a zombie down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cause {
    /// A bullet, a blow, or anything else.
    #[default]
    Shot,
    Cut,
    Blast,
    Fire,
}

impl Cause {
    pub const ALL: [Self; CAUSES.len()] = [Self::Shot, Self::Cut, Self::Blast, Self::Fire];

    /// The cause a host counts as `n`; an unknown one is a shot.
    pub(super) fn from_wire(n: u8) -> Self {
        Self::ALL.get(n as usize).copied().unwrap_or_default()
    }

    /// What a hit from a powerup that `does` this counts as, before any blast or fire of its own.
    pub fn of(does: Option<Does>) -> Self {
        match does {
            Some(Does::Knife | Does::Scythe | Does::Blade) => Self::Cut,
            _ => Self::Shot,
        }
    }
}

/// What each cause's line in `[deaths]` is called, by `Cause`.
pub const CAUSES: [&str; 4] = ["shot", "cut", "blast", "fire"];

pub type Deaths = [Death; CAUSES.len()];

/// Reads the `[deaths]` section of `effects.txt` over `base`. Errors name the line.
pub fn parse(text: &str, base: Deaths) -> Result<Deaths, String> {
    let mut out = base;
    let mut inside = false;
    for (i, raw) in text.lines().enumerate() {
        let n = i + 1;
        let line = raw.split('#').next().unwrap_or("").trim();
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            inside = name == "deaths";
            continue;
        }
        if !inside || line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(k, v)| (k, v.trim()));
        let k = CAUSES
            .iter()
            .position(|c| *c == key)
            .ok_or_else(|| format!("{n}: {key} isn't a cause; there's {}", CAUSES.join(", ")))?;
        out[k] = Death::parse(value).ok_or_else(|| {
            let all = Death::ALL.map(Death::name).join(", ");
            format!("{n}: {key} is one of {all}, not {value:?}")
        })?;
    }
    Ok(out)
}

/// How a zombie put down by `cause` goes with `text` as `effects.txt`; the game's own way where that can't be read.
pub fn death_in(text: &str, cause: Cause) -> Death {
    parse(text, built_in()).unwrap_or_else(|_| built_in())[cause as usize]
}

/// The deaths in the game's own effects.txt, without reading the game's data.
pub fn built_in() -> Deaths {
    parse(
        include_str!("../../effects.txt"),
        [Death::Topple; CAUSES.len()],
    )
    .unwrap_or_else(|e| panic!("effects.txt:{e}"))
}

/// How a zombie put down by `cause` goes.
pub fn of(cause: Cause) -> Death {
    static D: PerSet<Deaths> = PerSet::new();
    D.get_or_init(|| {
        parse(&crate::data::effects(), built_in()).unwrap_or_else(|e| panic!("effects.txt:{e}"))
    })[cause as usize]
}

/// A piece of a body's picture and where it is, along its fall and up from the ground, in map pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// The rows and columns of the picture it shows, as fractions from the top and from the left.
    pub rows: [f32; 2],
    pub cols: [f32; 2],
    /// The point it turns about, as a fraction of the picture's height up from the feet, and where that is.
    pub pivot: f32,
    pub at: [f32; 2],
    /// How far over it has turned, 0 upright.
    pub tip: f32,
    pub shade: f32,
}

const WHOLE: Part = Part {
    rows: [0.0, 1.0],
    cols: [0.0, 1.0],
    pivot: 0.0,
    at: [0.0; 2],
    tip: 0.0,
    shade: LIT,
};

/// How bright a body draws; it leaves the light as it goes down.
const LIT: f32 = 0.8;
/// Slumped short of flat, or the low camera would see the body edge-on.
const LYING: f32 = 1.2;
/// How far off the ground a lying body's middle rests.
const REST: f32 = 1.0;
/// Longer in the air than this, a flung body goes right over.
const FLIP: f32 = 0.55;

const KNEEL: [f32; 4] = [0.14, 0.42, 0.66, 0.84];
const CUT_FLIGHT: f32 = 0.42;
const CUT_STAND: [f32; 2] = [0.55, 0.8];
/// The columns ash crumbles in, by how long after the first each starts.
const ASH_LAG: [f32; 4] = [0.1, 0.0, 0.18, 0.06];
const ASH_CHAR: f32 = 0.35;
const ASH_FALL: f32 = 0.8;
const ASH_END: f32 = ASH_CHAR + 0.18 + ASH_FALL;
const SOIL: [f32; 2] = [0.1, 1.1];

/// `t`'s place between `a` and `b`, 0 to 1.
fn along(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

fn smooth(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}

/// How high the middle of a piece `half` its length each way sits with its low end on the ground, turned by `tip`.
fn lying(half: f32, tip: f32) -> f32 {
    half * fm::cos(tip).abs() + REST
}

/// The seconds a style plays before its body is gone, or None for one that lies there a while.
pub fn gone_after(death: Death) -> Option<f32> {
    match death {
        Death::Ash => Some(ASH_END),
        Death::Soil => Some(SOIL[1]),
        _ => None,
    }
}

/// How far down an ash body has crumbled in the column `lag` behind the first, 0 to 1.
fn crumbled(age: f32, lag: f32) -> f32 {
    along(age, ASH_CHAR + lag, ASH_CHAR + lag + ASH_FALL)
}

/// What a body sheds over a tick: ash from this height, as a fraction of its own, or clods, or blood from its waist.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shed {
    Ash(f32),
    Clods,
    Blood,
}

pub fn shed(death: Death, age: f32) -> Option<Shed> {
    match death {
        Death::Ash if age > ASH_CHAR => Some(Shed::Ash(1.0 - crumbled(age, 0.08))),
        Death::Soil if age > SOIL[0] => Some(Shed::Clods),
        Death::Split if age < CUT_STAND[0] => Some(Shed::Blood),
        _ => None,
    }
}

/// The pieces a body `h` map pixels tall draws in now, none of them once it has crumbled away.
pub fn parts(c: &Corpse, h: f32) -> impl Iterator<Item = Part> {
    let t = c.age;
    let down = c.z - c.sunk();
    let mut out = [None; 4];
    match c.death {
        Death::Topple => {
            out[0] = Some(Part {
                at: [0.0, down],
                tip: if c.z > 0.0 {
                    c.spin
                } else {
                    c.tipped() * LYING
                },
                ..WHOLE
            })
        }
        Death::Knees => {
            let [knelt, sway, face, still] = KNEEL;
            let drop = along(t, 0.0, knelt);
            let over = along(t, sway, face);
            let bounce = fm::sin(along(t, face, still) * PI) * 0.12;
            let rock = fm::sin(along(t, knelt, sway) * TAU) * 0.07;
            let tip = over * over * LYING - bounce + rock;
            // Its shins go under the ground, and come back out along it as it falls.
            let shins = 0.3 * h * drop * drop * (1.0 - over * over);
            out[0] = Some(Part {
                at: [0.0, down - shins * fm::cos(tip)],
                tip,
                ..WHOLE
            });
        }
        Death::Flung => {
            let k = if c.air > 0.0 {
                along(t, 0.0, c.air)
            } else {
                1.0
            };
            let turns = if c.air > FLIP { TAU } else { 0.0 };
            let settle =
                (1.0 - along(t, c.air, c.air + 0.35)) * fm::sin((t - c.air).max(0.0) * 22.0);
            let tip = k * (LYING + turns) + settle * 0.15;
            out[0] = Some(Part {
                pivot: 0.5,
                at: [0.0, down + lying(h * 0.5, tip)],
                tip,
                ..WHOLE
            });
        }
        Death::Split => {
            let k = along(t, 0.0, CUT_FLIGHT);
            let slide = 1.0 - along(t, CUT_FLIGHT, CUT_FLIGHT + 0.3);
            let tip = k * LYING;
            let rise = 0.5 * h * (1.0 - k * k) + 40.0 * k * (1.0 - k);
            let far = 20.0 * k + 5.0 * (1.0 - slide * slide);
            out[0] = Some(Part {
                rows: [0.0, 0.5],
                pivot: 0.75,
                at: [far, down + rise + lying(h * 0.25, tip)],
                tip,
                ..WHOLE
            });
            let [stand, fall] = CUT_STAND;
            let over = along(t, stand, fall);
            let rock = fm::sin(t * 14.0) * 0.09 * along(t, 0.0, 0.15) * (1.0 - over);
            out[1] = Some(Part {
                rows: [0.5, 1.0],
                at: [0.0, down],
                tip: rock + over * over * LYING,
                ..WHOLE
            });
        }
        Death::Ash => {
            let burnt = along(t, 0.0, ASH_CHAR);
            let whole = Part {
                at: [fm::sin(t * 60.0) * 0.4 * (1.0 - burnt), down],
                tip: -0.12 * smooth(burnt),
                shade: LIT + (0.13 - LIT) * burnt,
                ..WHOLE
            };
            if t < ASH_CHAR {
                out[0] = Some(whole);
            } else {
                for (i, lag) in ASH_LAG.into_iter().enumerate() {
                    let k = crumbled(t, lag);
                    if k < 1.0 {
                        out[i] = Some(Part {
                            rows: [k, 1.0],
                            cols: [i as f32 / 4.0, (i + 1) as f32 / 4.0],
                            ..whole
                        });
                    }
                }
            }
        }
        Death::Soil => {
            let k = along(t, SOIL[0], SOIL[1]);
            out[0] = Some(Part {
                at: [0.0, down - h * 1.05 * smooth(k)],
                tip: 0.3 * smooth(along(t, 0.0, 0.3)) + fm::sin(t * 17.0) * 0.1 * (1.0 - k),
                ..WHOLE
            });
        }
    }
    out.into_iter().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::Art;
    use crate::style::Style;

    fn body(death: Death, age: f32) -> Corpse {
        Corpse {
            art: Art(0),
            dead: None,
            style: Style::default(),
            flip: false,
            pos: [0.0; 2],
            z: 0.0,
            vel: [0.0; 2],
            vz: 0.0,
            fall: [1.0, 0.0],
            age,
            spin: 0.0,
            death,
            air: 0.4,
        }
    }

    #[test]
    fn every_style_reads_back_by_its_name_and_a_file_changes_only_what_it_sets() {
        for d in Death::ALL {
            assert_eq!(Death::parse(d.name()), Some(d));
        }
        let mine = parse("[deaths]\nfire soil # sunk\n[slash]\nart SLASH", built_in()).unwrap();
        assert_eq!(mine[Cause::Fire as usize], Death::Soil);
        assert_eq!(mine[..3], built_in()[..3]);
        for bad in [
            "[deaths]\nfire",
            "[deaths]\nfire melt",
            "[deaths]\nwater ash",
        ] {
            assert!(parse(bad, built_in()).unwrap_err().starts_with("2: "));
        }
    }

    #[test]
    fn a_kill_goes_down_by_what_dealt_it() {
        use super::super::{Harvest, Kind, Zombie, powerups::book, strike, weapons};
        let mut h = Harvest::calm(7);
        let at = [h.me().pos[0] + 20.0, h.me().pos[1]];
        let fresh = || Zombie::new(Kind(0), at, 100.0, 1.0, 0.0);
        let by = |id: &str| book().defs.iter().position(|d| d.id == id);
        for (id, cause) in [
            ("pistol", Cause::Shot),
            ("maul", Cause::Shot),
            ("dog", Cause::Shot),
            ("knife", Cause::Cut),
            ("scythe", Cause::Cut),
            ("grain_shovel", Cause::Cut),
        ] {
            assert!(by(id).is_some(), "{id}");
            h.juice.tally.by = by(id);
            let mut z = fresh();
            z.fling = 90.0;
            strike(&mut z, &mut h.juice, 1.0, [1.0, 0.0], 0.0, 0.0);
            assert_eq!((z.cause, z.fling), (cause, 0.0), "{id}");
        }
        h.juice.tally.by = by("knife");
        h.zombies.push(fresh());
        h.explode(at, 30.0, 1.0, &mut Vec::new());
        assert_eq!(h.zombies[0].cause, Cause::Blast, "whoever threw it");
        assert!(h.zombies[0].fling > 0.0);
        let mut z = fresh();
        weapons::singe(&mut z, &mut h.juice, 1.0);
        assert_eq!(z.cause, Cause::Shot, "tacks");
        weapons::ignite(&mut z, 1.0, 1.0, crate::harvest::ME, None);
        weapons::singe(&mut z, &mut h.juice, 1.0);
        assert_eq!(z.cause, Cause::Fire);
        h.zombies = vec![z];
        h.zombies[0].hp = 0.0;
        h.reap(&mut Vec::new(), &mut Default::default());
        assert_eq!(h.juice.corpses[0].death, of(Cause::Fire));
    }

    #[test]
    fn every_body_starts_on_its_feet_and_ends_lying_down_or_gone() {
        let tall = 20.0;
        for d in Death::ALL {
            let top = |age| {
                parts(&body(d, age), tall)
                    .map(|p| {
                        let up = (1.0 - p.rows[0] - p.pivot) * tall;
                        p.at[1] + up * fm::cos(p.tip)
                    })
                    .fold(0.0, f32::max)
            };
            assert!(
                (top(0.0) - tall).abs() < 1.5,
                "{d:?} starts at {}",
                top(0.0)
            );
            let end = gone_after(d).unwrap_or(3.0);
            assert!(top(end) < tall * 0.45, "{d:?} ends at {}", top(end));
        }
    }

    #[test]
    fn a_split_body_is_all_there_and_ash_only_shrinks() {
        let rows: f32 = parts(&body(Death::Split, 0.2), 20.0)
            .map(|p| p.rows[1] - p.rows[0])
            .sum();
        assert_eq!(rows, 1.0);
        let left = |age| -> f32 {
            parts(&body(Death::Ash, age), 20.0)
                .map(|p| (p.rows[1] - p.rows[0]) * (p.cols[1] - p.cols[0]))
                .sum()
        };
        let all: Vec<f32> = (0..=15).map(|i| left(i as f32 * 0.1)).collect();
        assert!(all.windows(2).all(|w| w[1] <= w[0]), "{all:?}");
        assert_eq!((all[0], all[15]), (1.0, 0.0));
    }
}
