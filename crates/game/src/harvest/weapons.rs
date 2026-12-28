//! What the player carries, and what each weapon does when its cooldown runs out.

use crate::fmath as fm;
use std::f32::consts::{PI, TAU};

use super::juice::{self, Tone};
use super::player::PlayerId;
use super::powerups::{Aim, Does, Kind, Lands, Pattern, Stat, Targets, book};
use super::{
    Barrel, Bullet, Cause, Drop, DropKind, FLASH_TIME, Fetch, Flow, Fx, Grenade, Harvest, ME,
    Rumble, TILE, Thrown, Zombie, len, norm, strike, sub,
};
use crate::art::Art;
use crate::{Sfx, Tier};

/// Seconds a gun stays up after a shot.
const AIM_HOLD: f32 = 0.35;
/// A gun whose cooldown is no longer than this stays up between shots.
const AIM_STEADY: f32 = 0.6;
/// The least cosine between a shot and the player's heading that raises the gun: about 100 degrees either side.
const AIM_AHEAD: f32 = -0.17;
const MAX_PATCHES: usize = 80;
const TACKS_ALONE: f32 = 20.0;
/// Pixels between the rings of a bigger patch's tacks, and between the tacks around each ring.
const TACKS_RING_STEP: f32 = 20.0;
const TACKS_GAP: f32 = 20.0;
const PATCH_TICK: f32 = 0.25;
const BURN_TICK: f32 = 0.3;
pub(super) const BOLT_LIFE: f32 = 0.18;
/// Seconds between a jumper cable arc's hits; under `BOLT_LIFE`, so its bolt never goes out between them.
const ARC_TICK: f32 = 0.15;
/// Seconds between replays of jumper cables' `sound_after` while their current runs.
const HUM: f32 = 0.45;
/// An arcing shot's flight, as a share of the straight run to its target, and its shortest.
const ARC_FLIGHT: f32 = 1.15;
const MIN_FLIGHT: f32 = 0.35;
/// How far behind the player a stake goes in, in pixels.
const STAKE_BACK: f32 = 24.0;
const MINE_BACK: f32 = 14.0;
/// A player's gun height less how far a drone's gun hangs below its feet, in pixels; rounds leave from it.
const DRONE_GUN: f32 = 5.0;

/// A weapon the player carries; `phase` turns the crows around.
#[derive(Clone, Copy, Debug)]
pub(super) struct Armed {
    pub def: usize,
    pub level: u32,
    pub cd: f32,
    pub phase: f32,
    /// Shots left in the burst it is firing.
    pub burst: u32,
}

impl Armed {
    pub fn does(&self) -> Does {
        book().defs[self.def].does.unwrap_or(Does::Pistol)
    }
}

/// The `k`th of a gun's `n` shots at `base`: across `spread` for a fan, all the way round for a ring, or at the
/// random `jitter` (-0.5 to 0.5) of `spread` for a spray.
fn shot_angle(pattern: Pattern, k: u32, n: u32, base: f32, spread: f32, jitter: f32) -> f32 {
    match pattern {
        Pattern::Fan if n > 1 => base + (k as f32 / (n - 1) as f32 - 0.5) * spread,
        Pattern::Fan => base,
        Pattern::Ring => base + k as f32 * TAU / n as f32,
        Pattern::Spray => base + jitter * spread,
        Pattern::Burst => base,
    }
}

/// The most shots one burst fires, and the longest gap between them, in seconds.
const MAX_BURST: u32 = 32;
/// How many times its range's flight a homing shot lasts, to curve onto what it chases.
const HOMING_LIFE: f32 = 1.5;
const MAX_GAP: f32 = 5.0;

/// For a burst, how many shots it fires and how far apart, `quick` scaling the gap as it does the cooldown; None
/// for a pattern that fires its count at once.
fn burst(pattern: Pattern, count: f32, gap: f32, quick: f32) -> Option<(u32, f32)> {
    (pattern == Pattern::Burst).then(|| {
        (
            count.clamp(1.0, MAX_BURST as f32) as u32,
            gap.clamp(0.0, MAX_GAP) * quick,
        )
    })
}

/// The effect a weapon plays: the one its `effect` line names, else its behaviour's own.
fn look(a: Armed, own: super::effects::Effect) -> super::effects::Effect {
    book().defs[a.def]
        .effect
        .as_deref()
        .and_then(|n| super::effects::effects().named(n))
        .unwrap_or(own)
}

/// What a weapon's bullets fly as, when its `bullet` line names an effect.
fn bullet(a: Armed) -> Option<super::effects::Effect> {
    book().defs[a.def]
        .bullet
        .as_deref()
        .and_then(|n| super::effects::effects().named(n))
}

/// A weapon's shot style: its bullet's, else the game's own bullet's.
fn shot_style(a: Armed) -> super::effects::Shot {
    bullet(a)
        .and_then(|e| e.shot)
        .or(super::effects::effects().bullet.shot)
        .expect("the bullet effect is a shot")
}

/// The sound a weapon makes: the one its `sound` line names, else its behaviour's own.
fn sound(a: Armed, own: Sfx) -> Sfx {
    match book().defs[a.def].sound {
        None => own,
        Some(super::powerups::Sound::Cue(s)) => s,
        Some(super::powerups::Sound::Group(g)) => Sfx::group(g, own),
    }
}

/// Counts `rounds` more onto `heard`, true when one of them is the first of `every`.
fn due(every: u32, heard: &mut u32, rounds: u32) -> bool {
    let (every, before) = (every.max(1), *heard);
    *heard = (before + rounds) % every;
    rounds > 0 && (before == 0 || before + rounds > every)
}

/// What weapon `def`'s `sound_hit` plays where its shots hit or land, if it has one.
pub(super) fn hit_sound(def: usize) -> Option<Sfx> {
    book().defs[def].sound_hit.map(after_sound)
}

/// What a weapon's `sound_after` plays: nothing when its group has no clips.
fn after_sound(s: super::powerups::Sound) -> Sfx {
    match s {
        super::powerups::Sound::Cue(s) => s,
        super::powerups::Sound::Group(g) => Sfx::quiet_group(g),
    }
}

/// Everything the passives add up to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Mods {
    pub damage: f32,
    pub cooldown: f32,
    pub speed: f32,
    pub magnet: f32,
    pub area: f32,
    pub reach: f32,
    pub greed: f32,
    pub knockback: f32,
    pub view: f32,
    pub recharge: f32,
    pub blast: f32,
    pub max_hp: f32,
    pub armor: f32,
    pub regen: f32,
    pub crit: f32,
    pub luck: f32,
    pub pierce: f32,
    pub revive: f32,
    pub grenades: f32,
    pub cluster: f32,
    pub drums: f32,
}

impl Mods {
    fn of(passives: &[(usize, u32)]) -> Self {
        let mut m = Mods {
            damage: 1.0,
            cooldown: 1.0,
            speed: 1.0,
            magnet: 1.0,
            area: 1.0,
            reach: 1.0,
            greed: 1.0,
            knockback: 1.0,
            view: 1.0,
            recharge: 1.0,
            blast: 1.0,
            max_hp: 0.0,
            armor: 0.0,
            regen: 0.0,
            crit: 0.0,
            luck: 0.0,
            pierce: 0.0,
            revive: 0.0,
            grenades: 0.0,
            cluster: 0.0,
            drums: 0.0,
        };
        for &(d, level) in passives {
            let def = &book().defs[d];
            let at = |s| def.at(s, level);
            m.damage *= at(Stat::Damage);
            m.cooldown *= at(Stat::Cooldown);
            m.speed *= at(Stat::Speed);
            m.magnet *= at(Stat::Magnet);
            m.area *= at(Stat::Area);
            m.reach *= at(Stat::Reach);
            m.greed *= at(Stat::Greed);
            m.knockback *= at(Stat::Knockback);
            m.view *= at(Stat::View);
            m.recharge *= at(Stat::Recharge);
            m.blast *= at(Stat::Blast);
            m.max_hp += at(Stat::MaxHp);
            m.armor += at(Stat::Armor);
            m.regen += at(Stat::Regen);
            m.crit += at(Stat::Crit);
            m.luck += at(Stat::Luck);
            m.pierce += at(Stat::Pierce);
            m.revive += at(Stat::Revive);
            m.grenades += at(Stat::Grenades);
            m.cluster += at(Stat::Cluster);
            m.drums += at(Stat::Drums);
        }
        m
    }
}

/// The run's weapons and passives, with the passives already added up.
#[derive(Clone, Debug)]
pub(super) struct Kit {
    pub weapons: Vec<Armed>,
    pub passives: Vec<(usize, u32)>,
    /// Fillers taken, each adding its passive stats once more for the rest of the run.
    pub taken: Vec<usize>,
    pub mods: Mods,
    /// The health, speed and magnet the player has before upgrades: their card's, else tuning.txt's.
    pub base: [f32; 3],
    /// Grenades before upgrades, as the difficulty gives.
    pub base_grenades: u32,
}

impl Kit {
    /// The weapons and grenades the file starts a run with at `difficulty`.
    pub fn start(difficulty: Tier) -> Self {
        Self::with_weapons(&book().start[difficulty as usize], difficulty)
    }

    /// A kit carrying these weapons at level 1 and the difficulty's grenades, and nothing else.
    pub fn with_weapons(defs: &[usize], difficulty: Tier) -> Self {
        let weapons = defs
            .iter()
            .map(|&def| Armed {
                def,
                level: 1,
                cd: 0.5,
                phase: 0.0,
                burst: 0,
            })
            .collect();
        let t = crate::tuning::tuning();
        Self {
            weapons,
            passives: Vec::new(),
            taken: Vec::new(),
            mods: Mods::of(&[]),
            base: [t.player_hp, t.player_speed, t.player_magnet],
            base_grenades: book().grenades[difficulty as usize],
        }
    }

    /// A kit carrying exactly these weapons and passives at these levels, one past the top being the breaker's.
    pub fn forced(build: &[(usize, u32)], difficulty: Tier) -> Self {
        let mut kit = Self::with_weapons(&[], difficulty);
        for &(def, level) in build {
            let d = &book().defs[def];
            let level = level.clamp(1, d.max + (d.kind == Kind::Weapon) as u32);
            match d.kind {
                Kind::Weapon => kit.weapons.push(Armed {
                    def,
                    level,
                    cd: 0.5,
                    phase: 0.0,
                    burst: 0,
                }),
                Kind::Passive => kit.passives.push((def, level)),
                Kind::Filler => kit.taken.extend(std::iter::repeat_n(def, level as usize)),
            }
        }
        kit.remod();
        kit
    }

    /// This kit's base and grenades carrying exactly `build`, as `forced` takes it.
    pub fn rebuilt(&self, build: &[(usize, u32)], difficulty: Tier) -> Self {
        let mut kit = Self::forced(build, difficulty);
        (kit.base, kit.base_grenades) = (self.base, self.base_grenades);
        kit.remod();
        kit
    }

    pub fn level(&self, def: usize) -> u32 {
        self.weapons
            .iter()
            .find(|a| a.def == def)
            .map(|a| a.level)
            .or_else(|| self.passives.iter().find(|p| p.0 == def).map(|p| p.1))
            .unwrap_or(0)
    }

    /// Whether a card for `def` can come up: not at its top level, with a slot free if it's new.
    pub fn offerable(&self, def: usize) -> bool {
        let b = book();
        let d = &b.defs[def];
        let level = self.level(def);
        match d.kind {
            Kind::Filler => false,
            _ if level >= d.max => false,
            _ if level > 0 => true,
            Kind::Weapon => self.weapons.len() < b.weapon_slots,
            Kind::Passive => self.passives.len() < b.passive_slots,
        }
    }

    /// The level `by` more takes `def` to: up to its top, or one past it when two land from one below (the level breaker).
    pub fn raised(&self, def: usize, by: u32) -> u32 {
        let d = &book().defs[def];
        let (from, max) = (self.level(def), d.max);
        let past = d.kind != Kind::Filler
            && crate::tuning::tuning().breaker > 0.0
            && by >= 2
            && from + 1 == max;
        if past { max + 1 } else { (from + by).min(max) }
    }

    /// Raises a weapon or passive `by` levels, up to its top; returns the levels it was at and is at now.
    pub fn raise(&mut self, def: usize, by: u32) -> (u32, u32) {
        let d = &book().defs[def];
        let from = self.level(def);
        let to = self.raised(def, by);
        match d.kind {
            Kind::Weapon => match self.weapons.iter_mut().find(|a| a.def == def) {
                Some(a) => a.level = to,
                None => self.weapons.push(Armed {
                    def,
                    level: to,
                    cd: 0.3,
                    phase: 0.0,
                    burst: 0,
                }),
            },
            Kind::Passive => {
                match self.passives.iter_mut().find(|p| p.0 == def) {
                    Some(p) => p.1 = to,
                    None => self.passives.push((def, to)),
                }
                self.remod();
            }
            Kind::Filler => {
                self.taken.push(def);
                self.remod();
            }
        }
        (from, to)
    }

    fn remod(&mut self) {
        let all: Vec<(usize, u32)> = self
            .passives
            .iter()
            .copied()
            .chain(self.taken.iter().map(|&d| (d, 1)))
            .collect();
        self.mods = Mods::of(&all);
    }

    pub fn max_hp(&self) -> f32 {
        self.base[0] + self.mods.max_hp
    }

    pub fn speed(&self) -> f32 {
        self.base[1] * self.mods.speed
    }

    pub fn magnet(&self) -> f32 {
        self.base[2] * self.mods.magnet
    }

    pub fn grenades(&self) -> f32 {
        self.base_grenades as f32 + self.mods.grenades.round()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hazard {
    Tacks,
    Fire,
    Flare,
}

/// Something left on the ground that hurts what stands in it.
#[derive(Clone)]
pub(super) struct Patch {
    pub hazard: Hazard,
    pub pos: [f32; 2],
    pub radius: f32,
    /// Damage a second.
    pub dps: f32,
    pub slow: f32,
    pub age: f32,
    pub life: f32,
    tick: f32,
    by: Option<usize>,
    owner: PlayerId,
}

/// What weapon `by` leaves on the ground lies as: its own `patch`, else `own`.
fn lies_as(by: Option<usize>, own: super::effects::Effect) -> super::effects::Effect {
    by.and_then(|d| book().defs[d].patch.as_deref())
        .and_then(|n| super::effects::effects().named(n))
        .unwrap_or(own)
}

impl Patch {
    /// What its tacks lie as: the weapon's own `patch`, else the game's tacks.
    pub fn look(&self) -> super::effects::Effect {
        lies_as(self.by, super::effects::effects().tacks)
    }

    /// The weapon whose `patch` it lies as, if any, for a client to draw it the same.
    pub fn patch_of(&self) -> Option<usize> {
        self.by.filter(|&d| book().defs[d].patch.is_some())
    }

    pub fn with_patch_of(mut self, by: Option<usize>) -> Self {
        self.by = by;
        self
    }

    /// A patch as a client draws it, doing nothing.
    pub fn shown(hazard: Hazard, pos: [f32; 2], radius: f32, age: f32, life: f32) -> Self {
        Self {
            hazard,
            pos,
            radius,
            dps: 0.0,
            slow: 0.0,
            age,
            life,
            tick: 0.0,
            by: None,
            owner: ME,
        }
    }
}

/// A blade swept around the player: its angle and distance from them run from the first value to the second.
#[derive(Clone)]
pub(super) struct Swing {
    pub art: Art,
    pub fade: super::effects::Fade,
    pub age: f32,
    pub life: f32,
    pub angle: [f32; 2],
    pub reach: [f32; 2],
    /// How it stands in 3D, when not as its art's catalog line says.
    pub stand: Option<crate::art::Stand>,
    /// Brought down overhead onto the ground ahead, rather than thrust or swept flat.
    pub smash: bool,
}

impl Swing {
    /// How opaque its effect's fade draws it now, over its sprite's own alpha.
    pub fn alpha(&self) -> f32 {
        self.fade.at(self.age / self.life)
    }

    pub fn now(&self) -> (f32, f32) {
        let k = (self.age / self.life).min(1.0);
        let k = 1.0 - (1.0 - k) * (1.0 - k);
        (
            self.angle[0] + (self.angle[1] - self.angle[0]) * k,
            self.reach[0] + (self.reach[1] - self.reach[0]) * k,
        )
    }
}

/// A swing's sprite is drawn pointing up, so it turns a quarter past its angle to lead with its top.
pub(super) const SWING_TURN: f32 = std::f32::consts::FRAC_PI_2;

/// How a weapon plays the sprite `name` from the player, for the editor's preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwingShow {
    /// All the way round, as the scythe does, else straight out ahead, as the pitchfork does.
    pub sweep: bool,
    /// Brought down overhead, as the maul does.
    pub smash: bool,
    pub life: f32,
    /// How far out it plays at level 1, in map pixels.
    pub reach: f32,
    pub fade: super::effects::Fade,
}

/// The first weapon whose thrust or sweep plays the catalog sprite `name`, if any does.
pub fn swing_shown(name: &str) -> Option<SwingShow> {
    let first = crate::art::ALL
        .iter()
        .find(|(n, _)| *n == name)?
        .1
        .first()
        .copied()?;
    let fx = super::effects::effects();
    book().defs.iter().find_map(|d| {
        let (own, stat, sweep, smash) = match d.does? {
            Does::Pitchfork => (fx.pitchfork, Stat::Range, false, false),
            Does::Scythe => (fx.scythe, Stat::Area, true, false),
            Does::Maul => (fx.maul, Stat::Range, false, true),
            _ => return None,
        };
        let e = d.effect.as_deref().and_then(|n| fx.named(n)).unwrap_or(own);
        (e.frames.first() == Some(&first)).then(|| SwingShow {
            sweep,
            smash,
            life: e.life,
            reach: d.at(stat, 1) * e.reach,
            fade: e.fade,
        })
    })
}

/// Lightning from one point to the next.
#[derive(Clone)]
pub(super) struct Bolt {
    pub points: Vec<[f32; 2]>,
    pub age: f32,
}

#[derive(Clone)]
pub(super) struct Dog {
    pub def: usize,
    pub slot: usize,
    pub pos: [f32; 2],
    /// The way it last ran; the art faces right.
    pub heading: [f32; 2],
    pub anim: f32,
    cd: f32,
    target: Option<u32>,
    pub vel: [f32; 2],
    /// Where it means to wander, from the player.
    spot: [f32; 2],
    /// Seconds until it picks a new spot.
    rest: f32,
    catching_up: bool,
    /// Seconds into a pounce, while in the air.
    pub leap: Option<f32>,
    /// Off to fetch a heart or bringing one back.
    errand: bool,
    /// Hearts it brought back.
    pub fetched: u32,
}

impl Dog {
    /// A dog as a client draws it, doing nothing.
    pub fn shown(
        def: usize,
        slot: usize,
        pos: [f32; 2],
        heading: [f32; 2],
        anim: f32,
        leap: Option<f32>,
    ) -> Self {
        Self {
            def,
            slot,
            pos,
            heading,
            anim,
            cd: 0.0,
            target: None,
            vel: [0.0; 2],
            spot: [0.0; 2],
            rest: 0.0,
            catching_up: false,
            leap,
            errand: false,
            fetched: 0,
        }
    }

    /// 0 wandering, 1 chasing a target, 2 catching up with its player, 3 in the air, 4 fetching a heart.
    pub fn doing(&self) -> usize {
        if self.leap.is_some() {
            3
        } else if self.errand {
            4
        } else if self.catching_up {
            2
        } else if self.target.is_some() {
            1
        } else {
            0
        }
    }

    pub fn art(&self) -> Art {
        let fx = super::effects::effects();
        self.leap
            .map_or_else(|| fx.dog.looping(self.anim), |t| fx.dog_attack.once(t))
    }

    /// How far off the ground a pounce has it, in pixels.
    pub fn lift(&self) -> f32 {
        let t = crate::tuning::tuning();
        self.leap.map_or(0.0, |a| {
            fm::sin(a / t.dog_leap_time * PI) * t.dog_leap_height
        })
    }
}

#[derive(Clone)]
pub(super) struct Drone {
    pub def: usize,
    pub slot: usize,
    pub pos: [f32; 2],
    /// The way its gun points; the art faces right.
    pub heading: [f32; 2],
    pub anim: f32,
    cd: f32,
    /// Seconds left in the burst it is firing, and until its next round.
    firing: f32,
    next: f32,
    target: Option<u32>,
    pub vel: [f32; 2],
    /// Where it means to hover, from the player.
    spot: [f32; 2],
    rest: f32,
    /// Rounds toward its next sound in this burst.
    heard: u32,
}

impl Drone {
    /// A drone as a client draws it, doing nothing.
    pub fn shown(def: usize, slot: usize, pos: [f32; 2], heading: [f32; 2], anim: f32) -> Self {
        Self {
            def,
            slot,
            pos,
            heading,
            anim,
            cd: 0.0,
            firing: 0.0,
            next: 0.0,
            target: None,
            vel: [0.0; 2],
            spot: [0.0; 2],
            rest: 0.0,
            heard: 0,
        }
    }

    pub fn art(&self) -> Art {
        super::effects::effects().drone.looping(self.anim)
    }

    /// How high it flies, in pixels: its sprite's float, bobbing a little.
    pub fn lift(&self) -> f32 {
        let float = match self.art().stand() {
            Some(crate::art::Stand::Figure { lift } | crate::art::Stand::Slab { lift, .. }) => lift,
            _ => 0.0,
        };
        float + fm::sin(self.anim * 2.3) * 1.5
    }
}

/// A scarecrow drawing zombies in until it bursts.
#[derive(Clone)]
pub(super) struct Decoy {
    pub pos: [f32; 2],
    pub age: f32,
    pub life: f32,
    pub lure: f32,
    blast: f32,
    damage: f32,
    by: Option<usize>,
    owner: PlayerId,
}

impl Decoy {
    #[cfg(test)]
    pub fn luring(pos: [f32; 2], lure: f32) -> Self {
        Self {
            lure,
            ..Self::shown(pos, 0.0, 60.0)
        }
    }

    /// A decoy as a client draws it, doing nothing.
    pub fn shown(pos: [f32; 2], age: f32, life: f32) -> Self {
        Self {
            pos,
            age,
            life,
            lure: 0.0,
            blast: 0.0,
            damage: 0.0,
            by: None,
            owner: ME,
        }
    }
}

/// A jumper cable stake: current arcs from it back to the player who drove it in.
#[derive(Clone)]
pub(super) struct Stake {
    pub pos: [f32; 2],
    pub age: f32,
    pub life: f32,
    pub owner: PlayerId,
}

/// A planted charge, which a zombie sets off once it has armed.
#[derive(Clone)]
pub(super) struct Mine {
    pub pos: [f32; 2],
    pub age: f32,
    pub life: f32,
    /// How near a zombie sets it off.
    trigger: f32,
    /// Its blast's numbers before the passives.
    blast: f32,
    damage: f32,
    pub def: usize,
    owner: PlayerId,
}

impl Mine {
    /// A mine as a client draws it, doing nothing.
    pub fn shown(def: usize, pos: [f32; 2], age: f32, life: f32) -> Self {
        Self {
            pos,
            age,
            life,
            trigger: 0.0,
            blast: 0.0,
            damage: 0.0,
            def,
            owner: ME,
        }
    }

    /// Its weapon's own `patch`, else the game's grenade.
    pub fn art(&self) -> Art {
        lies_as(Some(self.def), super::effects::effects().grenade).looping(self.age)
    }
}

fn in_cone(d: [f32; 2], dir: [f32; 2], half: f32) -> bool {
    let l = len(d);
    l > 1e-3 && (d[0] * dir[0] + d[1] * dir[1]) / l >= fm::cos(half)
}

/// Where a tacks patch draws its sprite: its middle, and a ring around it once it's wider than tacks scatter.
pub(super) fn tack_spots(pos: [f32; 2], radius: f32) -> impl Iterator<Item = [f32; 2]> {
    let rings = if radius > TACKS_ALONE {
        ((radius * 0.85 / TACKS_RING_STEP).round() as usize).max(1)
    } else {
        0
    };
    let turn = pos[0] * 0.37 + pos[1] * 0.71;
    std::iter::once(pos).chain((1..=rings).flat_map(move |r| {
        let out = radius * 0.85 * r as f32 / rings as f32;
        let n = ((TAU * out / TACKS_GAP).round() as usize).max(3);
        (0..n).map(move |k| polar(pos, turn + r as f32 + k as f32 / n as f32 * TAU, out))
    }))
}

fn polar(at: [f32; 2], angle: f32, r: f32) -> [f32; 2] {
    [at[0] + fm::cos(angle) * r, at[1] + fm::sin(angle) * r]
}

/// Sets a zombie burning, or keeps it burning longer and hotter; a soaked one burns its `soak_k` times both.
pub(super) fn ignite(z: &mut Zombie, dps: f32, secs: f32, owner: PlayerId, by: Option<usize>) {
    let k = if z.soak > 0.0 { z.soak_k.max(1.0) } else { 1.0 };
    let (dps, secs) = (dps * k, secs * k);
    z.burn = z.burn.max(secs);
    if dps >= z.burn_dps {
        z.burn_dps = dps;
        z.burn_owner = owner;
        z.burn_by = by;
    }
}

/// Damage with no shove, from fire or tacks.
pub(super) fn singe(z: &mut Zombie, juice: &mut juice::Juice, damage: f32) {
    juice.tally.land(damage, z.hp);
    z.hp -= damage;
    z.cause = if z.burn > 0.0 {
        Cause::Fire
    } else {
        Cause::Shot
    };
    z.flash = FLASH_TIME;
    juice.popup(z.pos, z.tall(), damage, Tone::Hit);
}

impl Harvest {
    /// Damage dealt from now on goes to the acting player's weapon `a`, and soaks as it says.
    fn credit(&mut self, a: Armed) {
        self.juice.tally.credit(self.actor, Some(a.def));
        self.juice.soak = [self.stat(a, Stat::Soak), self.stat(a, Stat::SoakBurn)];
    }

    /// A weapon's stat at its level, with the passives applied.
    fn stat(&self, a: Armed, s: Stat) -> f32 {
        self.stat_of(self.actor, a, s)
    }

    /// A weapon's stat at its level, with player `p`'s passives applied.
    fn stat_of(&self, p: PlayerId, a: Armed, s: Stat) -> f32 {
        let v = book().defs[a.def].at(s, a.level);
        let m = &self.players[p].kit.mods;
        match s {
            Stat::Damage => v * m.damage,
            Stat::Cooldown => v * m.cooldown,
            Stat::Area => v * m.area,
            Stat::Range => v * m.reach,
            Stat::Pierce => v + m.pierce,
            Stat::Knockback => v * m.knockback,
            _ => v,
        }
    }

    pub(super) fn ahead_half(&self) -> f32 {
        crate::tuning::tuning().view_half * self.actor().kit.mods.view
    }

    fn crit(&self) -> f32 {
        crate::tuning::tuning().crit + self.actor().kit.mods.crit
    }

    /// The offset to the nearest zombie within `range`, inside `cone` (a direction and a half-angle) when given.
    fn nearest_in(&self, range: f32, cone: Option<([f32; 2], f32)>) -> Option<[f32; 2]> {
        self.zombies
            .iter()
            .map(|z| sub(z.pos, self.actor().pos))
            .filter(|d| len(*d) < range && cone.is_none_or(|(dir, half)| in_cone(*d, dir, half)))
            .min_by(|a, b| len(*a).total_cmp(&len(*b)))
    }

    /// While X is held, the offset to the nearest barrel within `range` inside the view.
    pub(super) fn barrel_in_view(&self, range: f32) -> Option<[f32; 2]> {
        if !self.targeting_of(self.actor) {
            return None;
        }
        self.barrel_ahead(range)
    }

    /// The offset to the nearest barrel within `range` inside the acting player's view, held X or not.
    pub(super) fn barrel_ahead(&self, range: f32) -> Option<[f32; 2]> {
        self.barrels
            .iter()
            .map(|b| sub(b.center(), self.actor().pos))
            .filter(|d| len(*d) < range && in_cone(*d, self.actor().aim, self.ahead_half()))
            .min_by(|a, b| len(*a).total_cmp(&len(*b)))
    }

    /// The longest reach of the carried weapons that X turns on barrels.
    pub(super) fn barrel_reach(&self) -> Option<f32> {
        let aimed = self.actor().kit.weapons.iter().filter(|a| {
            matches!(
                a.does(),
                Does::Pistol | Does::Shotgun | Does::Rifle | Does::Gun
            )
        });
        aimed.map(|&a| self.stat(a, Stat::Range)).reduce(f32::max)
    }

    pub(super) fn fire(&mut self, dt: f32, sounds: &mut Vec<Sfx>) {
        self.age_bolts(dt);
        for l in &mut self.later {
            l.0 -= dt;
        }
        sounds.extend(self.later.iter().filter(|l| l.0 <= 0.0).map(|l| l.1));
        self.later.retain(|l| l.0 > 0.0);
        for p in 0..self.players.len() {
            if self.players[p].alive() {
                self.actor = p;
                self.fire_kit(dt, sounds);
            }
        }
        self.actor = ME;
    }

    /// The acting player's weapons, crows, dogs and drones take their turn.
    fn fire_kit(&mut self, dt: f32, sounds: &mut Vec<Sfx>) {
        for i in 0..self.actor().kit.weapons.len() {
            let mut a = self.actor().kit.weapons[i];
            a.cd -= dt;
            if a.cd <= 0.0 {
                self.credit(a);
                let fired = self.attack(a, sounds);
                let def = &book().defs[a.def];
                let shots = burst(
                    def.pattern,
                    self.stat(a, Stat::Count),
                    def.at(Stat::Gap, a.level),
                    self.actor().kit.mods.cooldown,
                )
                .filter(|_| matches!(a.does(), Does::Pistol | Does::Gun));
                (a.cd, a.burst) = match (fired, shots) {
                    (true, Some((n, gap))) => {
                        match if a.burst == 0 { n - 1 } else { a.burst - 1 } {
                            0 => (self.stat(a, Stat::Cooldown), 0),
                            left => (a.cd + gap, left),
                        }
                    }
                    (true, None) => (self.stat(a, Stat::Cooldown), 0),
                    (false, _) if a.burst > 0 => (self.stat(a, Stat::Cooldown), 0),
                    (false, _) => (0.0, 0),
                };
                if a.burst == 0
                    && shots.is_some()
                    && let Some(h) = self.actor_mut().heard.get_mut(a.def)
                {
                    *h = 0;
                }
            }
            if a.does() == Does::Crows {
                a.phase = (a.phase + self.stat(a, Stat::Speed).to_radians() * dt).rem_euclid(TAU);
            }
            if a.does() == Does::JumperCables {
                a.phase += dt;
                if a.phase >= ARC_TICK {
                    a.phase = (a.phase - ARC_TICK).min(ARC_TICK);
                    self.juice.tally.credit(self.actor, Some(a.def));
                    self.arcs(a, sounds);
                }
            }
            self.actor_mut().kit.weapons[i] = a;
        }
        self.peck(dt, sounds);
        self.walk_dogs(dt, sounds);
        self.fly_drones(dt, sounds);
        self.juice.tally.by = None;
        self.juice.soak = [0.0; 2];
    }

    /// Plays a weapon's sound for one more round, once every `sound_every`, and queues its `sound_after`.
    fn weapon_sound(&mut self, a: Armed, own: Sfx, sounds: &mut Vec<Sfx>) {
        if self.actor().heard.len() <= a.def {
            self.actor_mut().heard.resize(a.def + 1, 0);
        }
        if due(
            book().defs[a.def].sound_every,
            &mut self.actor_mut().heard[a.def],
            1,
        ) {
            sounds.push(sound(a, own));
            self.follow_sound(a);
        }
    }

    fn follow_sound(&mut self, a: Armed) {
        let def = &book().defs[a.def];
        if let Some(after) = def.sound_after {
            self.later.push((def.sound_delay, after_sound(after)));
        }
    }

    /// Fires a weapon whose cooldown is up; false when there was nothing for it to do.
    fn attack(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        match a.does() {
            Does::Pistol => self.pistol(a, sounds),
            Does::Shotgun => self.spray(a, self.actor().aim, self.ahead_half(), true, sounds),
            Does::Holster => self.spray(
                a,
                [-self.actor().aim[0], -self.actor().aim[1]],
                crate::tuning::tuning().behind_half,
                false,
                sounds,
            ),
            Does::Rifle => self.rifle(a, sounds),
            Does::Lantern => self.beam(a),
            Does::Burner => self.burner(a),
            Does::Sprayer => self.sprayer(a, sounds),
            Does::Pitchfork => self.pitchfork(a, sounds),
            Does::Knife => self.knife(a, sounds),
            Does::Scythe => self.scythe(a, sounds),
            Does::Zapper => self.zap(a, sounds),
            Does::Tacks => self.tacks(a),
            Does::Gas => self.gas(a),
            Does::Scarecrow => self.scarecrow(a),
            Does::Gun => self.gun(a, sounds),
            Does::Blade => self.blade(a, sounds),
            Does::Lob => self.lob(a, sounds),
            Does::Maul => self.maul(a, sounds),
            Does::JumperCables => self.stake(a, sounds),
            Does::Mine => self.plant(a, sounds),
            Does::Crows | Does::Dog | Does::Drone => false,
        }
    }

    fn pistol(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let range = self.stat(a, Stat::Range);
        let target = match self.next_target(a, range) {
            Some(Some(next)) => Some(next),
            Some(None) => self.barrel_in_view(range),
            None => self
                .barrel_in_view(range)
                .or_else(|| self.nearest_in(crate::tuning::tuning().point_blank.min(range), None))
                .or_else(|| self.nearest_in(range, Some((self.actor().aim, self.ahead_half())))),
        };
        let Some(offset) = target else { return false };
        self.mark_shot(a, offset);
        let d = norm(offset);
        let one = book().defs[a.def].pattern == Pattern::Burst;
        let (n, speed) = (
            if one {
                1
            } else {
                self.stat(a, Stat::Count) as u32
            },
            self.stat(a, Stat::Speed),
        );
        let base = fm::atan2(d[1], d[0]);
        let gap = self.stat(a, Stat::Spread).to_radians();
        for k in 0..n {
            let angle = base + (k as f32 - (n - 1) as f32 / 2.0) * gap;
            self.shoot(
                angle,
                speed,
                self.stat(a, Stat::Damage),
                self.stat(a, Stat::Pierce) as u32,
                range / speed,
                self.stat(a, Stat::Knockback),
                bullet(a),
            );
        }
        self.muzzle(a, d, 8.0);
        self.noise = Some(self.actor().pos);
        self.weapon_sound(a, Sfx::Shot, sounds);
        true
    }

    /// A gun as its section shapes it: where it looks for a target, and how its shots spread.
    fn gun(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let def = &book().defs[a.def];
        let (aim, pattern) = (def.aim, def.pattern);
        let range = self.stat(a, Stat::Range);
        let target = match self.next_target(a, range) {
            Some(Some(next)) => Some(next),
            Some(None) => self.barrel_in_view(range),
            None => self
                .barrel_in_view(range)
                .or_else(|| self.aimed_at(aim, range)),
        };
        let Some(offset) = target else { return false };
        self.mark_shot(a, offset);
        let d = norm(offset);
        let n = if pattern == Pattern::Burst {
            1
        } else {
            self.stat(a, Stat::Count).max(1.0) as u32
        };
        let speed = self.stat(a, Stat::Speed);
        let (base, spread) = (
            fm::atan2(d[1], d[0]),
            self.stat(a, Stat::Spread).to_radians(),
        );
        let (damage, pierce, force) = (
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Pierce) as u32,
            self.stat(a, Stat::Knockback),
        );
        let (turn, pop, through, peak) =
            (def.homing.to_radians(), def.explode, def.through, def.arc);
        let life = if turn > 0.0 {
            range / speed * HOMING_LIFE
        } else {
            range / speed
        };
        for k in 0..n {
            let angle = shot_angle(pattern, k, n, base, spread, self.juice.rng.range(-0.5, 0.5));
            self.shoot(angle, speed, damage, pierce, life, force, bullet(a));
            if turn <= 0.0 && pop <= 0.0 && !through && peak <= 0.0 {
                continue;
            }
            let at = if k > 0 && turn > 0.0 && aim == Aim::Random {
                self.aimed_at(aim, range).unwrap_or(offset)
            } else {
                offset
            };
            let target = self.zombie_at(at);
            if let Some(b) = self.bullets.last_mut() {
                let arc = if peak > 0.0 {
                    [peak, (len(at) / speed * ARC_FLIGHT).max(MIN_FLIGHT)]
                } else {
                    [0.0; 2]
                };
                b.steer = super::Steer {
                    turn,
                    target,
                    leg: (b.pos, 0.0, b.vel),
                    pop,
                    through,
                    arc,
                };
            }
        }
        self.muzzle(a, d, 8.0);
        self.noise = Some(self.actor().pos);
        self.weapon_sound(a, Sfx::Shot, sounds);
        true
    }

    /// A gun's muzzle, `out` pixels along `d`: a flare, sparks and smoke in its shot's style over its light, and the
    /// effect its `effect` line names.
    fn muzzle(&mut self, a: Armed, d: [f32; 2], out: f32) {
        let ground = [
            self.actor().pos[0] + d[0] * out,
            self.actor().pos[1] + d[1] * out,
        ];
        if let Some(e) = book().defs[a.def]
            .effect
            .as_deref()
            .and_then(|n| super::effects::effects().named(n))
        {
            self.fx.push(Fx::play(
                e,
                [ground[0], ground[1] - 6.0],
                fm::atan2(d[1], d[0]),
            ));
        }
        self.raise_gun(a, d);
        self.attack_feel(a, ground, 10.0);
        self.juice.muzzle(ground, 10.0, d, &shot_style(a));
    }

    /// Holds a gun up for a moment after a shot along `d`, and on to the next one when that comes soon. A shot behind
    /// the player keeps a raised gun up but never raises one.
    fn raise_gun(&mut self, a: Armed, d: [f32; 2]) {
        let pl = self.actor();
        let ahead = d[0] * pl.aim[0] + d[1] * pl.aim[1] >= AIM_AHEAD;
        if a.does() == Does::Holster || (!ahead && pl.aiming <= 0.0) {
            return;
        }
        let next = self.stat(a, Stat::Cooldown);
        let hold = if next <= AIM_STEADY {
            next + 0.1
        } else {
            AIM_HOLD
        };
        let pl = self.actor_mut();
        pl.aiming = pl.aiming.max(hold);
    }

    /// Plays a weapon's feel from its section, with its flash at `at`, `z` above the ground.
    fn attack_feel(&mut self, a: Armed, at: [f32; 2], z: f32) {
        let f = book().defs[a.def].feel;
        self.feel_for(self.actor, |j| {
            j.kick += f.kick;
            j.punch += f.punch;
            j.shake(f.shake);
        });
        if let Some((color, range, life)) = f.flash {
            self.juice.flash(at, z, color, range, life);
        }
    }

    /// For a burst that `targets each`, after its first shot: where the next goes. None aims as usual; a burst's first
    /// shot also forgets the last.
    fn next_target(&mut self, a: Armed, range: f32) -> Option<Option<[f32; 2]>> {
        let def = &book().defs[a.def];
        if def.pattern != Pattern::Burst || def.targets != Targets::Each {
            return None;
        }
        self.next_target_reaching(a, range, def.outside)
    }

    /// `next_target` with its section's `outside`: the offset to the nearest zombie in `range` and clear line of fire
    /// that the burst hasn't shot yet, in view or within `outside`, whichever way. When every one has been shot, with
    /// `outside` set, the nearest of them again or Some(None) to hold fire; without it, None to aim as usual.
    fn next_target_reaching(
        &mut self,
        a: Armed,
        range: f32,
        outside: Option<f32>,
    ) -> Option<Option<[f32; 2]>> {
        if a.burst == 0 {
            self.actor_mut().burst_shot.retain(|(d, _)| *d != a.def);
            return None;
        }
        let (reach, aim, half) = (
            outside.unwrap_or(range),
            self.actor().aim,
            self.ahead_half(),
        );
        let may = |d: &[f32; 2]| len(*d) < range && (len(*d) < reach || in_cone(*d, aim, half));
        let nearest = |offsets: &mut dyn Iterator<Item = [f32; 2]>| {
            offsets.min_by(|a, b| len(*a).total_cmp(&len(*b)))
        };
        let shot = &self.actor().burst_shot;
        let unshot = nearest(
            &mut self
                .zombies
                .iter()
                .filter(|z| !shot.contains(&(a.def, z.id)))
                .map(|z| sub(z.pos, self.actor().pos))
                .filter(|d| {
                    may(d)
                        && super::clear_shot(
                            &self.map,
                            self.actor().pos,
                            [self.actor().pos[0] + d[0], self.actor().pos[1] + d[1]],
                        )
                }),
        );
        match (unshot, outside) {
            (Some(d), _) => Some(Some(d)),
            (None, None) => None,
            (None, Some(_)) => Some(nearest(
                &mut self
                    .zombies
                    .iter()
                    .map(|z| sub(z.pos, self.actor().pos))
                    .filter(may),
            )),
        }
    }

    /// The id of the zombie at `offset` from the acting player.
    fn zombie_at(&self, offset: [f32; 2]) -> Option<u32> {
        let from = self.actor().pos;
        self.zombies
            .iter()
            .find(|z| sub(z.pos, from) == offset)
            .map(|z| z.id)
    }

    /// Notes the zombie at `offset` as shot in a burst that `targets each`.
    fn mark_shot(&mut self, a: Armed, offset: [f32; 2]) {
        if book().defs[a.def].targets != Targets::Each {
            return;
        }
        if let Some(z) = self
            .zombies
            .iter()
            .find(|z| sub(z.pos, self.players[self.actor].pos) == offset)
        {
            self.players[self.actor].burst_shot.push((a.def, z.id));
        }
    }

    /// Where a gun or blade looks for a target within `range`: the offset to it, if it finds one.
    fn aimed_at(&mut self, aim: Aim, range: f32) -> Option<[f32; 2]> {
        let from = self.actor().pos;
        let in_range = self
            .zombies
            .iter()
            .filter(|z| z.hp > 0.0)
            .map(|z| (sub(z.pos, from), z.hp))
            .filter(|(d, _)| len(*d) < range);
        match aim {
            Aim::Nearest => self.nearest_in(range, None),
            Aim::Strongest => in_range
                .max_by(|a, b| a.1.total_cmp(&b.1).then(len(b.0).total_cmp(&len(a.0))))
                .map(|(d, _)| d),
            Aim::Farthest => in_range
                .max_by(|a, b| len(a.0).total_cmp(&len(b.0)))
                .map(|(d, _)| d),
            Aim::Random => {
                let all: Vec<[f32; 2]> = in_range.map(|(d, _)| d).collect();
                (!all.is_empty()).then(|| all[self.juice.rng.below(all.len())])
            }
            Aim::Ahead => self.nearest_in(range, Some((self.actor().aim, self.ahead_half()))),
            Aim::Behind => self.nearest_in(
                range,
                Some((
                    [-self.actor().aim[0], -self.actor().aim[1]],
                    crate::tuning::tuning().behind_half,
                )),
            ),
            Aim::Around => self.nearest_in(range, None).map(|_| self.actor().aim),
        }
    }

    /// Where a gun or blade looks for a target within `range`: the way to it, if it finds one.
    fn aimed(&mut self, aim: Aim, range: f32) -> Option<[f32; 2]> {
        self.aimed_at(aim, range).map(norm)
    }

    /// A blade as its section shapes it: everything within its area across its spread, toward what its aim finds.
    fn blade(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let reach = self.stat(a, Stat::Area);
        let Some(d) = self.aimed(book().defs[a.def].aim, reach) else {
            return false;
        };
        let half = self.stat(a, Stat::Spread).to_radians() / 2.0;
        let (damage, force, crit) = (
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Knockback),
            self.crit(),
        );
        let mut hits = (0, false);
        for z in &mut self.zombies {
            let to = sub(z.pos, self.players[self.actor].pos);
            if len(to) < reach && (half >= PI || in_cone(to, d, half)) {
                hits.1 |= strike(z, &mut self.juice, damage, norm(to), force, crit);
                hits.0 += 1;
            }
        }
        let swat = look(a, super::effects::effects().slash);
        let out = swat.frames.first().map_or(8.0, |f| f.h() / 2.0);
        let at = [
            self.actor().pos[0] + d[0] * out,
            self.actor().pos[1] - 5.0 + d[1] * out,
        ];
        self.fx
            .push(Fx::play(swat, at, fm::atan2(d[1], d[0]) - PI / 2.0));
        self.attack_feel(
            a,
            [
                self.actor().pos[0] + d[0] * 8.0,
                self.actor().pos[1] + d[1] * 8.0,
            ],
            10.0,
        );
        self.weapon_sound(a, Sfx::Slash, sounds);
        self.thud(hits, sounds);
        true
    }

    /// A fan of pellets at the nearest zombie inside the cone around `dir`, or at a barrel in view when `barrels`
    /// and X is held.
    fn spray(
        &mut self,
        a: Armed,
        dir: [f32; 2],
        half: f32,
        barrels: bool,
        sounds: &mut Vec<Sfx>,
    ) -> bool {
        let range = self.stat(a, Stat::Range);
        let barrel = if barrels {
            self.barrel_in_view(range)
        } else {
            None
        };
        let Some(d) = barrel
            .or_else(|| self.nearest_in(range, Some((dir, half))))
            .map(norm)
        else {
            return false;
        };
        let (pellets, speed) = (
            self.stat(a, Stat::Count).max(2.0) as u32,
            self.stat(a, Stat::Speed),
        );
        let (base, spread) = (
            fm::atan2(d[1], d[0]),
            self.stat(a, Stat::Spread).to_radians(),
        );
        for k in 0..pellets {
            let angle = base + (k as f32 / (pellets - 1) as f32 - 0.5) * spread;
            self.shoot(
                angle,
                speed,
                self.stat(a, Stat::Damage),
                self.stat(a, Stat::Pierce) as u32,
                range / speed * 0.9,
                self.stat(a, Stat::Knockback),
                bullet(a),
            );
        }
        self.muzzle(a, d, 10.0);
        self.noise = Some(self.actor().pos);
        self.weapon_sound(a, Sfx::Blast, sounds);
        true
    }

    /// One heavy round straight along the heading, once something is lined up.
    fn rifle(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let range = self.stat(a, Stat::Range);
        let half = self.stat(a, Stat::Spread).to_radians() / 2.0;
        let barrel = self.barrel_in_view(range);
        if barrel.is_none()
            && self
                .nearest_in(range, Some((self.actor().aim, half)))
                .is_none()
        {
            return false;
        }
        let speed = self.stat(a, Stat::Speed);
        let way = barrel.map_or(self.actor().aim, norm);
        let angle = fm::atan2(way[1], way[0]);
        self.shoot(
            angle,
            speed,
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Pierce) as u32,
            range / speed,
            self.stat(a, Stat::Knockback),
            bullet(a),
        );
        self.muzzle(a, way, 9.0);
        self.noise = Some(self.actor().pos);
        self.weapon_sound(a, Sfx::Blast, sounds);
        true
    }

    /// The lantern flares: everything in its light is burned a little and slowed.
    fn beam(&mut self, a: Armed) -> bool {
        let (range, half) = (self.stat(a, Stat::Range), self.ahead_half());
        let (damage, slow, secs) = (
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Slow),
            self.stat(a, Stat::Duration),
        );
        let crit = self.crit();
        let mut lit = 0;
        for z in &mut self.zombies {
            let d = sub(z.pos, self.players[self.actor].pos);
            if z.rise >= 1.0 && len(d) < range && in_cone(d, self.players[self.actor].aim, half) {
                strike(z, &mut self.juice, damage, norm(d), 0.0, crit);
                z.slow = z.slow.max(secs);
                z.slow_k = z.slow_k.max(slow);
                if lit < 6 {
                    self.juice.burst(
                        z.pos,
                        8.0,
                        2,
                        [0.0; 2],
                        0.0,
                        [10.0, 30.0],
                        juice::ember(),
                        1.0,
                        0.4,
                        1.0,
                    );
                }
                lit += 1;
            }
        }
        if lit > 0 {
            self.actor_mut().beam = 0.25;
        }
        true
    }

    fn burner(&mut self, a: Armed) -> bool {
        let (range, half) = (
            self.stat(a, Stat::Range),
            self.stat(a, Stat::Spread).to_radians() / 2.0,
        );
        if self
            .nearest_in(range, Some((self.actor().aim, half)))
            .is_none()
        {
            return false;
        }
        let (dps, secs) = (self.stat(a, Stat::Damage), self.stat(a, Stat::Duration));
        for z in &mut self.zombies {
            let d = sub(z.pos, self.players[self.actor].pos);
            if z.rise >= 1.0 && len(d) < range && in_cone(d, self.players[self.actor].aim, half) {
                super::wet(z, self.juice.soak);
                ignite(z, dps, secs, self.actor, Some(a.def));
            }
        }
        let nozzle = [
            self.actor().pos[0] + self.actor().aim[0] * 6.0,
            self.actor().pos[1] + self.actor().aim[1] * 6.0,
        ];
        let reach = range * 3.0;
        self.juice.burst(
            nozzle,
            6.0,
            5,
            self.actor().aim,
            half,
            [reach * 0.6, reach],
            juice::ember(),
            1.6,
            0.3,
            1.0,
        );
        self.attack_feel(a, nozzle, 8.0);
        true
    }

    /// Wets everything in a short cone ahead, hurting it a little.
    fn sprayer(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let (range, half) = (
            self.stat(a, Stat::Range),
            self.stat(a, Stat::Spread).to_radians() / 2.0,
        );
        if self
            .nearest_in(range, Some((self.actor().aim, half)))
            .is_none()
        {
            return false;
        }
        let (damage, force, crit) = (
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Knockback),
            self.crit(),
        );
        for z in &mut self.zombies {
            let d = sub(z.pos, self.players[self.actor].pos);
            if z.rise >= 1.0 && len(d) < range && in_cone(d, self.players[self.actor].aim, half) {
                strike(z, &mut self.juice, damage, norm(d), force, crit);
            }
        }
        let nozzle = [
            self.actor().pos[0] + self.actor().aim[0] * 6.0,
            self.actor().pos[1] + self.actor().aim[1] * 6.0,
        ];
        self.juice.burst(
            nozzle,
            6.0,
            6,
            self.actor().aim,
            half,
            [range * 1.5, range * 2.5],
            juice::soak(),
            1.0,
            0.35,
            0.0,
        );
        self.attack_feel(a, nozzle, 8.0);
        self.weapon_sound(a, Sfx::Throw, sounds);
        true
    }

    fn pitchfork(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let range = self.stat(a, Stat::Range);
        if self
            .nearest_in(range + 4.0, Some((self.actor().aim, self.ahead_half())))
            .is_none()
        {
            return false;
        }
        let (count, spread) = (
            self.stat(a, Stat::Count).max(1.0) as u32,
            self.stat(a, Stat::Spread).to_radians(),
        );
        let (width, damage, force, crit) = (
            self.stat(a, Stat::Area) / 2.0 + 3.0,
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Knockback),
            self.crit(),
        );
        let base = fm::atan2(self.actor().aim[1], self.actor().aim[0]);
        let mut hit = vec![false; self.zombies.len()];
        let mut hits = (0, false);
        for k in 0..count {
            let angle = if count == 1 {
                base
            } else {
                base + (k as f32 / (count - 1) as f32 - 0.5) * spread
            };
            let dir = [fm::cos(angle), fm::sin(angle)];
            for (i, z) in self.zombies.iter_mut().enumerate() {
                let d = sub(z.pos, self.players[self.actor].pos);
                let along = d[0] * dir[0] + d[1] * dir[1];
                let across = (d[0] * dir[1] - d[1] * dir[0]).abs();
                if !hit[i] && (0.0..range).contains(&along) && across < width {
                    hit[i] = true;
                    hits.1 |= strike(z, &mut self.juice, damage, dir, force, crit);
                    hits.0 += 1;
                }
            }
            let e = look(a, super::effects::effects().pitchfork);
            self.actor_mut().swings.push(Swing {
                art: e.frames[0],
                fade: e.fade,
                age: 0.0,
                life: e.life,
                angle: [angle; 2],
                reach: [2.0, range * e.reach],
                stand: None,
                smash: false,
            });
        }
        self.attack_feel(
            a,
            [
                self.actor().pos[0] + self.actor().aim[0] * 8.0,
                self.actor().pos[1] + self.actor().aim[1] * 8.0,
            ],
            10.0,
        );
        self.weapon_sound(a, Sfx::Slash, sounds);
        self.thud(hits, sounds);
        true
    }

    /// Smashes the ground ahead: each crack hurts what stands on it and knocks it aside; past its top, each crack
    /// ends in a ring.
    fn maul(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let range = self.stat(a, Stat::Range);
        if self
            .nearest_in(range + 4.0, Some((self.actor().aim, self.ahead_half())))
            .is_none()
        {
            return false;
        }
        let def = &book().defs[a.def];
        let (count, spread) = (
            self.stat(a, Stat::Count).max(1.0) as u32,
            self.stat(a, Stat::Spread).to_radians(),
        );
        let (area, damage, force, crit) = (
            self.stat(a, Stat::Area),
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Knockback),
            self.crit(),
        );
        let ring = if a.level > def.max {
            area * crate::tuning::tuning().maul_shatter / 2.0
        } else {
            0.0
        };
        let fx = super::effects::effects();
        let (smash, crack) = (look(a, fx.maul), fx.ground_crack);
        let step = crack.frames[0].w().max(4.0);
        let base = fm::atan2(self.actor().aim[1], self.actor().aim[0]);
        let mut hit = vec![false; self.zombies.len()];
        let mut hits = (0, false);
        for k in 0..count {
            let angle = if count == 1 {
                base
            } else {
                base + (k as f32 / (count - 1) as f32 - 0.5) * spread
            };
            let dir = [fm::cos(angle), fm::sin(angle)];
            let end = polar(self.actor().pos, angle, range);
            for (i, z) in self.zombies.iter_mut().enumerate() {
                let d = sub(z.pos, self.players[self.actor].pos);
                let along = d[0] * dir[0] + d[1] * dir[1];
                let across = d[0] * dir[1] - d[1] * dir[0];
                let on_crack = (0.0..range).contains(&along) && across.abs() < area / 2.0 + 3.0;
                if !hit[i] && (on_crack || len(sub(z.pos, end)) < ring) {
                    hit[i] = true;
                    let aside = if on_crack {
                        [dir[1] * across.signum(), -dir[0] * across.signum()]
                    } else {
                        norm(sub(z.pos, end))
                    };
                    hits.1 |= strike(z, &mut self.juice, damage, aside, force, crit);
                    hits.0 += 1;
                }
            }
            self.actor_mut().swings.push(Swing {
                art: smash.frames[0],
                fade: smash.fade,
                age: 0.0,
                life: smash.life,
                angle: [angle; 2],
                reach: [2.0, range * smash.reach],
                stand: None,
                smash: true,
            });
            for s in 0..(range / step).ceil() as u32 {
                self.fx.push(Fx::play(
                    crack,
                    polar(self.actor().pos, angle, (s as f32 + 0.5) * step),
                    angle,
                ));
            }
            if ring > 0.0 {
                for s in 0..6 {
                    let out = angle + s as f32 * TAU / 6.0;
                    self.fx
                        .push(Fx::play(crack, polar(end, out, step / 2.0), out));
                }
                self.juice.ring(end, ring, 0.3, [0.85, 0.75, 0.6]);
            }
        }
        let head = polar(self.actor().pos, base, 10.0);
        self.fx
            .push(Fx::play(fx.mound_breaks, [head[0], head[1] - 6.0], 0.0));
        self.attack_feel(a, head, 4.0);
        self.weapon_sound(a, Sfx::Slash, sounds);
        self.thud(hits, sounds);
        true
    }

    fn knife(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let reach = self.stat(a, Stat::Area);
        let Some(d) = self
            .nearest_in(reach, None)
            .map(norm)
            .or_else(|| self.nearest_in(reach + 6.0, None).map(|_| self.actor().aim))
        else {
            return false;
        };
        let (damage, force, crit) = (
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Knockback),
            self.crit(),
        );
        let mut hits = (0, false);
        for z in &mut self.zombies {
            if len(sub(z.pos, self.players[self.actor].pos)) < reach {
                let away = norm(sub(z.pos, self.players[self.actor].pos));
                hits.1 |= strike(z, &mut self.juice, damage, away, force, crit);
                hits.0 += 1;
            }
        }
        let at = [
            self.actor().pos[0] + d[0] * 8.0,
            self.actor().pos[1] - 5.0 + d[1] * 8.0,
        ];
        self.fx.push(Fx::play(
            look(a, super::effects::effects().slash),
            at,
            fm::atan2(d[1], d[0]) - PI / 2.0,
        ));
        self.attack_feel(
            a,
            [
                self.actor().pos[0] + d[0] * 8.0,
                self.actor().pos[1] + d[1] * 8.0,
            ],
            10.0,
        );
        self.weapon_sound(a, Sfx::Slash, sounds);
        self.thud(hits, sounds);
        true
    }

    fn scythe(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let reach = self.stat(a, Stat::Area);
        if self.nearest_in(reach * 1.1, None).is_none() {
            return false;
        }
        let (damage, force, crit) = (
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Knockback),
            self.crit(),
        );
        let mut hits = (0, false);
        for z in &mut self.zombies {
            let d = sub(z.pos, self.players[self.actor].pos);
            if len(d) < reach {
                hits.1 |= strike(z, &mut self.juice, damage, norm(d), force, crit);
                hits.0 += 1;
            }
        }
        let from = self.actor().view_yaw;
        let e = look(a, super::effects::effects().scythe);
        self.actor_mut().swings.push(Swing {
            art: e.frames[0],
            fade: e.fade,
            age: 0.0,
            life: e.life,
            angle: [from, from + TAU],
            reach: [reach * e.reach; 2],
            stand: None,
            smash: false,
        });
        self.juice
            .ring(self.actor().pos, reach, 0.3, [0.85, 0.85, 0.8]);
        self.attack_feel(a, self.actor().pos, 10.0);
        self.weapon_sound(a, Sfx::Slash, sounds);
        self.thud(hits, sounds);
        true
    }

    /// Crows circling the player peck whatever they pass over, each zombie no more often than the cooldown.
    fn peck(&mut self, dt: f32, sounds: &mut Vec<Sfx>) {
        for p in &mut self.actor_mut().pecked {
            p.1 -= dt;
        }
        self.actor_mut().pecked.retain(|p| p.1 > 0.0);
        let crit = self.crit();
        let mut hits = (0, false);
        for a in self.actor().kit.weapons.clone() {
            if a.does() != Does::Crows {
                continue;
            }
            let (damage, cd) = (self.stat(a, Stat::Damage), self.stat(a, Stat::Cooldown));
            self.credit(a);
            for at in self.crow_spots(a) {
                for z in &mut self.zombies {
                    if z.rise >= 1.0
                        && len(sub(z.pos, at)) < crate::tuning::tuning().crow_reach
                        && !self.players[self.actor].pecked.iter().any(|p| p.0 == z.id)
                    {
                        hits.1 |= strike(
                            z,
                            &mut self.juice,
                            damage,
                            norm(sub(z.pos, self.players[self.actor].pos)),
                            20.0 * self.players[self.actor].kit.mods.knockback,
                            crit,
                        );
                        hits.0 += 1;
                        self.players[self.actor].pecked.push((z.id, cd));
                    }
                }
            }
        }
        if hits.0 > 0 && self.hush[4] <= 0.0 && self.juice.rng.below(4) == 0 {
            let (pan, gain) = self.place(self.actor().pos);
            sounds.push(Sfx::Caw {
                pan,
                gain: gain / 2,
            });
            self.hush[4] = 1.5;
        }
        self.thud(hits, sounds);
    }

    /// Where each of a crow weapon's birds is now.
    pub(super) fn crow_spots(&self, a: Armed) -> Vec<[f32; 2]> {
        self.crow_spots_of(self.actor, a)
    }

    fn crow_spots_of(&self, p: PlayerId, a: Armed) -> Vec<[f32; 2]> {
        let (n, r) = (
            self.stat_of(p, a, Stat::Count).max(1.0) as usize,
            self.stat_of(p, a, Stat::Area),
        );
        (0..n)
            .map(|k| polar(self.players[p].pos, a.phase + k as f32 / n as f32 * TAU, r))
            .collect()
    }

    /// Every player's crows, with which way each flies, for drawing.
    pub(super) fn crows(&self) -> Vec<([f32; 2], bool)> {
        let all = self.players.iter().enumerate().flat_map(|(p, pl)| {
            pl.kit
                .weapons
                .iter()
                .filter(|a| a.does() == Does::Crows)
                .map(move |&a| (p, a))
        });
        all.flat_map(|(p, a)| {
            self.crow_spots_of(p, a)
                .into_iter()
                .map(move |at| (at, fm::sin(a.phase) < 0.0))
        })
        .collect()
    }

    /// Lightning from the zapper to the nearest zombie, then on to the next nearest it hasn't touched.
    fn zap(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let range = self.stat(a, Stat::Range);
        let Some(first) = self.nearest_in(range, None) else {
            return false;
        };
        let (count, jump, damage, crit) = (
            self.stat(a, Stat::Count).max(1.0) as usize,
            self.stat(a, Stat::Area),
            self.stat(a, Stat::Damage),
            self.crit(),
        );
        let mut at = [
            self.actor().pos[0] + first[0],
            self.actor().pos[1] + first[1],
        ];
        let mut points = vec![[self.actor().pos[0], self.actor().pos[1] - 10.0]];
        let mut done: Vec<u32> = Vec::new();
        let mut hits = (0, false);
        for _ in 0..count {
            let next = self
                .zombies
                .iter()
                .enumerate()
                .filter(|(_, z)| {
                    !done.contains(&z.id)
                        && len(sub(z.pos, at)) < if done.is_empty() { 2.0 } else { jump }
                })
                .min_by(|a, b| len(sub(a.1.pos, at)).total_cmp(&len(sub(b.1.pos, at))));
            let Some((i, _)) = next else { break };
            let z = &mut self.zombies[i];
            hits.1 |= strike(z, &mut self.juice, damage, norm(sub(z.pos, at)), 15.0, crit);
            hits.0 += 1;
            done.push(z.id);
            at = z.pos;
            points.push([at[0], at[1] - 6.0]);
        }
        self.attack_feel(a, points[1], 10.0);
        self.bolts.push(Bolt { points, age: 0.0 });
        self.weapon_sound(a, Sfx::Zap, sounds);
        self.thud(hits, sounds);
        true
    }

    /// Dogs run down the zombie nearest the player within their leash and bite; with nothing to chase they fetch a
    /// heart or run into a horde if their card says so, else wander near the player.
    fn walk_dogs(&mut self, dt: f32, sounds: &mut Vec<Sfx>) {
        let want: Vec<(usize, usize)> = self
            .actor()
            .kit
            .weapons
            .iter()
            .filter(|a| a.does() == Does::Dog)
            .flat_map(|&a| {
                (0..self.stat(a, Stat::Count).max(1.0) as usize).map(move |s| (a.def, s))
            })
            .collect();
        self.actor_mut()
            .dogs
            .retain(|d| want.contains(&(d.def, d.slot)));
        let actor = self.actor;
        for d in &mut self.drops {
            if d.dog
                .is_some_and(|f| f.player == actor && !want.contains(&(f.def, f.slot)))
            {
                d.dog = None;
            }
        }
        for &(def, slot) in &want {
            if !self
                .actor()
                .dogs
                .iter()
                .any(|d| d.def == def && d.slot == slot)
            {
                let me = self.actor_mut();
                me.dogs.push(Dog {
                    def,
                    slot,
                    pos: me.pos,
                    heading: [1.0, 0.0],
                    anim: 0.0,
                    cd: 0.0,
                    target: None,
                    vel: [0.0; 2],
                    spot: [0.0; 2],
                    rest: 0.0,
                    catching_up: false,
                    leap: None,
                    errand: false,
                    fetched: 0,
                });
            }
        }
        let crit = self.crit();
        let mut hits = (0, false);
        let mut barked = false;
        let mut hordes: Option<Vec<usize>> = None;
        let most = self
            .actor()
            .kit
            .weapons
            .iter()
            .filter(|a| a.does() == Does::Dog)
            .map(|a| book().defs[a.def].charge)
            .fold(0.0, f32::max);
        for i in 0..self.actor().dogs.len() {
            let Some(a) = self
                .actor()
                .kit
                .weapons
                .iter()
                .copied()
                .find(|a| a.def == self.actor().dogs[i].def)
            else {
                continue;
            };
            let (leash, speed, damage, cd, force) = (
                self.stat(a, Stat::Range),
                self.stat(a, Stat::Speed),
                self.stat(a, Stat::Damage),
                self.stat(a, Stat::Cooldown),
                self.stat(a, Stat::Knockback),
            );
            let card = &book().defs[a.def];
            let (chain, fetches, charge) = (card.kill_resets, card.fetches, card.charge);
            let dog = &self.actor().dogs[i];
            let tag = Fetch {
                player: actor,
                def: dog.def,
                slot: dog.slot,
                carried: false,
            };
            let mine = if fetches {
                self.drops
                    .iter()
                    .position(|d| d.dog.is_some_and(|f| f.same(tag)))
            } else {
                None
            };
            let carrying = mine.filter(|&m| self.drops[m].dog.is_some_and(|f| f.carried));
            let reach = leash.max(charge);
            // It goes for nothing it would have to swim to.
            let (wet, dog_at) = (self.map.has_barred(), dog.pos);
            let dry = |to: [f32; 2]| !wet || self.map.dry(dog_at, to);
            let within = |z: &Zombie, r: f32| {
                z.rise >= 1.0 && len(sub(z.pos, self.actor().pos)) < r && dry(z.pos)
            };
            let near_player = |z: &Zombie| within(z, leash);
            let in_reach = |z: &Zombie| within(z, reach);
            let held = if carrying.is_some() {
                None
            } else {
                dog.target
                    .and_then(|id| self.zombies.iter().position(|z| z.id == id && in_reach(z)))
            };
            let mut target = if carrying.is_some() {
                None
            } else {
                held.or_else(|| {
                    self.zombies
                        .iter()
                        .enumerate()
                        .filter(|(_, z)| near_player(z))
                        .min_by(|a, b| {
                            len(sub(a.1.pos, dog.pos)).total_cmp(&len(sub(b.1.pos, dog.pos)))
                        })
                        .map(|(i, _)| i)
                })
            };
            let (player, yaw) = (self.actor().pos, self.actor().view_yaw);
            let magnet = self.actor().kit.magnet();
            let heart = match (fetches, target, carrying) {
                (true, None, None) => mine.or_else(|| {
                    let free = |d: &&Drop| {
                        matches!(d.kind, DropKind::Money(_))
                            && d.pulled.is_none()
                            && d.dog.is_none()
                            && (magnet..reach).contains(&len(sub(d.pos, player)))
                            && dry(d.pos)
                    };
                    self.drops
                        .iter()
                        .enumerate()
                        .filter(|(_, d)| free(d))
                        .min_by(|a, b| {
                            len(sub(a.1.pos, dog.pos)).total_cmp(&len(sub(b.1.pos, dog.pos)))
                        })
                        .map(|(i, _)| i)
                }),
                _ => None,
            };
            if target.is_none() && heart.is_none() && carrying.is_none() && charge > leash {
                let hordes = hordes.get_or_insert_with(|| self.hordes(player, most));
                target = hordes
                    .iter()
                    .copied()
                    .filter(|&z| len(sub(self.zombies[z].pos, player)) < charge)
                    .filter(|&z| dry(self.zombies[z].pos))
                    .min_by(|&a, &b| {
                        len(sub(self.zombies[a].pos, dog.pos))
                            .total_cmp(&len(sub(self.zombies[b].pos, dog.pos)))
                    });
            }
            let errand = carrying
                .map(|_| player)
                .or_else(|| heart.map(|h| self.drops[h].pos));
            let away = len(sub(player, dog.pos));
            // Water between them: it runs round by the way a player would walk.
            let round = if target.is_none() && heart.is_none() && !dry(player) {
                self.way_round(dog_at, player)
            } else {
                None
            };
            let goal = target.map(|t| self.zombies[t].pos);
            let dog = &mut self.players[self.actor].dogs[i];
            dog.cd -= dt;
            dog.rest -= dt;
            dog.target = target.map(|t| self.zombies[t].id);
            dog.errand = errand.is_some();
            if let Some(m) = mine
                && heart != Some(m)
                && carrying.is_none()
            {
                self.drops[m].dog = None;
            }
            if let Some(h) = heart {
                self.drops[h].dog = Some(tag);
            }
            let tune = crate::tuning::tuning();
            let landed = dog.leap.is_some_and(|age| age + dt >= tune.dog_leap_time);
            if let Some(age) = dog.leap {
                if let (Some(g), Some(_)) = (goal, held) {
                    let (to, left) = (sub(g, dog.pos), (tune.dog_leap_time - age).max(dt));
                    let (n, pace) = (norm(to), (len(to) - tune.dog_reach * 0.5).max(0.0) / left);
                    dog.vel = [n[0] * pace, n[1] * pace];
                }
                dog.pos = self.map.skirt(dog.pos, [dog.vel[0] * dt, dog.vel[1] * dt]);
                dog.leap = (!landed).then_some(age + dt);
                if !landed {
                    continue;
                }
            }
            dog.catching_up = target.is_none()
                && errand.is_none()
                && (away > crate::tuning::tuning().dog_stray
                    || (dog.catching_up && away > crate::tuning::tuning().dog_stray / 2.0));
            if dog.rest <= 0.0 {
                let rng = &mut self.juice.rng;
                dog.spot = polar(
                    [0.0; 2],
                    yaw + rng.range(-0.55, 0.55) * PI,
                    rng.range(14.0, 32.0),
                );
                dog.rest = rng.range(1.5, 4.0);
            }
            let (to, pace, stop) = match (goal, errand) {
                (Some(g), _) => (
                    sub(g, dog.pos),
                    speed,
                    crate::tuning::tuning().dog_reach * 0.6,
                ),
                (None, Some(e)) => (sub(e, dog.pos), speed, 0.0),
                (None, None) if dog.catching_up => (sub(player, dog.pos), speed, 0.0),
                (None, None) => (
                    sub([player[0] + dog.spot[0], player[1] + dog.spot[1]], dog.pos),
                    speed * crate::tuning::tuning().dog_trot,
                    3.0,
                ),
            };
            let (n, stop) = round.map_or((norm(to), stop), |d| (d, 0.0));
            if !landed && goal.is_some() && dog.cd <= 0.0 && len(to) < tune.dog_leap {
                let pace = (len(to) - tune.dog_reach * 0.5).max(0.0) / tune.dog_leap_time;
                (dog.vel, dog.heading, dog.leap) = ([n[0] * pace, n[1] * pace], n, Some(0.0));
                continue;
            }
            let want = if len(to) > stop {
                [n[0] * pace, n[1] * pace]
            } else {
                [0.0; 2]
            };
            let k = (dt * 8.0).min(1.0);
            dog.vel = [
                dog.vel[0] + (want[0] - dog.vel[0]) * k,
                dog.vel[1] + (want[1] - dog.vel[1]) * k,
            ];
            dog.pos = self.map.skirt(dog.pos, [dog.vel[0] * dt, dog.vel[1] * dt]);
            let moving = len(dog.vel);
            if moving > 5.0 {
                dog.heading = norm(dog.vel);
                dog.anim += dt * (moving / speed * 1.6).min(1.0);
            }
            if let Some(m) = carrying.or(heart) {
                let (mouth, lift, home) = (
                    [
                        dog.pos[0] + dog.heading[0] * 5.0,
                        dog.pos[1] + dog.heading[1] * 2.0,
                    ],
                    dog.lift() + 4.0,
                    len(sub(player, dog.pos)) < magnet,
                );
                let picked =
                    carrying.is_some() || len(sub(self.drops[m].pos, dog.pos)) < tune.dog_reach;
                if carrying.is_some() && home {
                    dog.fetched += 1;
                    let side = if self.juice.rng.below(2) == 0 {
                        1.0
                    } else {
                        -1.0
                    };
                    let d = &mut self.drops[m];
                    (d.dog, d.to) = (None, actor);
                    d.catch(norm(sub(player, d.pos)), side);
                } else if picked {
                    let d = &mut self.drops[m];
                    (d.pos, d.z, d.vz, d.vel, d.dog) = (
                        mouth,
                        lift,
                        0.0,
                        [0.0; 2],
                        Some(Fetch {
                            carried: true,
                            ..tag
                        }),
                    );
                }
            }
            if let Some(t) = target
                && len(to) < crate::tuning::tuning().dog_reach
                && dog.cd <= 0.0
            {
                dog.cd = cd;
                self.credit(a);
                let alive = self.zombies[t].hp > 0.0;
                hits.1 |= strike(
                    &mut self.zombies[t],
                    &mut self.juice,
                    damage,
                    n,
                    force,
                    crit,
                );
                if chain && alive && self.zombies[t].hp <= 0.0 {
                    let dog = &mut self.players[self.actor].dogs[i];
                    (dog.cd, dog.target) = (0.0, None);
                }
                hits.0 += 1;
                barked |= self.juice.rng.below(5) == 0;
            }
        }
        if barked && self.hush[4] <= 0.0 {
            sounds.push(Sfx::Bark);
            self.hush[4] = 1.0;
        }
        self.thud(hits, sounds);
    }

    /// The risen zombies within `reach` of `from` that stand in a horde: `dog_horde` others within `dog_horde_spread`.
    fn hordes(&self, from: [f32; 2], reach: f32) -> Vec<usize> {
        let t = crate::tuning::tuning();
        let (want, spread) = (t.dog_horde.max(1.0) as usize, t.dog_horde_spread);
        let near: Vec<usize> = (0..self.zombies.len())
            .filter(|&i| self.zombies[i].rise >= 1.0 && len(sub(self.zombies[i].pos, from)) < reach)
            .collect();
        near.iter()
            .copied()
            .filter(|&i| {
                near.iter()
                    .filter(|&&j| {
                        j != i && len(sub(self.zombies[i].pos, self.zombies[j].pos)) < spread
                    })
                    .take(want)
                    .count()
                    >= want
            })
            .collect()
    }

    /// The way from `at` toward player spot `to` round what a player can't walk through; none with no way.
    fn way_round(&mut self, at: [f32; 2], to: [f32; 2]) -> Option<[f32; 2]> {
        let (actor, cell) = (self.actor, to.map(|v| (v / TILE) as usize));
        let known = |w: &(usize, [usize; 2], Vec<u16>)| (w.0, w.1) == (actor, cell);
        if !self.ways_round.iter().any(known) {
            self.ways_round.retain(|w| w.0 != actor);
            let steps = self.map.reach(to);
            self.ways_round.push((actor, cell, steps));
        }
        let steps = &self.ways_round.iter().find(|w| known(w))?.2;
        self.map.downhill(steps, at)
    }

    /// The player is down: dogs bolt and drones fly off, straight away from them, and bite or fire at nothing.
    pub(super) fn scatter(&mut self, dt: f32) {
        let k = (dt * 4.0).min(1.0);
        let away = |pos: [f32; 2], from: [f32; 2], ahead: [f32; 2]| {
            if len(sub(pos, from)) > 0.1 {
                norm(sub(pos, from))
            } else {
                ahead
            }
        };
        let actor = self.actor;
        for d in self
            .drops
            .iter_mut()
            .filter(|d| d.dog.is_some_and(|f| f.player == actor))
        {
            d.dog = None;
        }
        for i in 0..self.actor().dogs.len() {
            let Some(a) = self
                .actor()
                .kit
                .weapons
                .iter()
                .copied()
                .find(|a| a.def == self.actor().dogs[i].def)
            else {
                continue;
            };
            let speed = self.stat(a, Stat::Speed);
            let from = self.actor().pos;
            let dog = &mut self.players[actor].dogs[i];
            let n = away(dog.pos, from, dog.heading);
            (dog.leap, dog.errand) = (None, false);
            dog.vel = [
                dog.vel[0] + (n[0] * speed - dog.vel[0]) * k,
                dog.vel[1] + (n[1] * speed - dog.vel[1]) * k,
            ];
            dog.pos = self.map.skirt(dog.pos, [dog.vel[0] * dt, dog.vel[1] * dt]);
            if len(dog.vel) > 5.0 {
                dog.heading = norm(dog.vel);
                dog.anim += dt * (len(dog.vel) / speed * 1.6).min(1.0);
            }
        }
        for i in 0..self.actor().drones.len() {
            let Some(a) = self
                .actor()
                .kit
                .weapons
                .iter()
                .copied()
                .find(|a| a.def == self.actor().drones[i].def)
            else {
                continue;
            };
            let speed = self.stat(a, Stat::Speed);
            let from = self.actor().pos;
            let drone = &mut self.actor_mut().drones[i];
            let n = away(drone.pos, from, drone.heading);
            drone.firing = 0.0;
            drone.anim += dt;
            drone.vel = [
                drone.vel[0] + (n[0] * speed - drone.vel[0]) * k,
                drone.vel[1] + (n[1] * speed - drone.vel[1]) * k,
            ];
            drone.pos = [
                drone.pos[0] + drone.vel[0] * dt,
                drone.pos[1] + drone.vel[1] * dt,
            ];
            if len(drone.vel) > 5.0 {
                drone.heading = norm(drone.vel);
            }
        }
    }

    /// Drones fly out to the zombie nearest them within their reach of the player, hover off it and fire a burst,
    /// a round every gap; with nothing to shoot they hover near the player.
    fn fly_drones(&mut self, dt: f32, sounds: &mut Vec<Sfx>) {
        let want: Vec<(usize, usize)> = self
            .actor()
            .kit
            .weapons
            .iter()
            .filter(|a| a.does() == Does::Drone)
            .flat_map(|&a| {
                (0..self.stat(a, Stat::Count).max(1.0) as usize).map(move |s| (a.def, s))
            })
            .collect();
        self.actor_mut()
            .drones
            .retain(|d| want.contains(&(d.def, d.slot)));
        for (def, slot) in want {
            if !self
                .actor()
                .drones
                .iter()
                .any(|d| d.def == def && d.slot == slot)
            {
                let anim = slot as f32 * 0.7;
                let me = self.actor_mut();
                me.drones.push(Drone {
                    def,
                    slot,
                    pos: me.pos,
                    heading: [1.0, 0.0],
                    anim,
                    cd: 0.0,
                    firing: 0.0,
                    next: 0.0,
                    target: None,
                    vel: [0.0; 2],
                    spot: [0.0; 2],
                    rest: 0.0,
                    heard: 0,
                });
            }
        }
        let tune = crate::tuning::tuning();
        for i in 0..self.actor().drones.len() {
            let Some(a) = self
                .actor()
                .kit
                .weapons
                .iter()
                .copied()
                .find(|a| a.def == self.actor().drones[i].def)
            else {
                continue;
            };
            let (leash, speed, burst, gap, cooldown) = (
                self.stat(a, Stat::Range),
                self.stat(a, Stat::Speed),
                self.stat(a, Stat::Duration),
                self.stat(a, Stat::Gap).max(0.02),
                self.stat(a, Stat::Cooldown),
            );
            let drone = &self.actor().drones[i];
            let near_player =
                |z: &Zombie| z.rise >= 1.0 && len(sub(z.pos, self.actor().pos)) < leash;
            let held = drone.target.and_then(|id| {
                self.zombies
                    .iter()
                    .position(|z| z.id == id && near_player(z))
            });
            let target = held.or_else(|| {
                self.zombies
                    .iter()
                    .enumerate()
                    .filter(|(_, z)| near_player(z))
                    .min_by(|a, b| {
                        len(sub(a.1.pos, drone.pos)).total_cmp(&len(sub(b.1.pos, drone.pos)))
                    })
                    .map(|(i, _)| i)
            });
            let (player, yaw) = (self.actor().pos, self.actor().view_yaw);
            let goal = target.map(|t| self.zombies[t].pos);
            let drone = &mut self.players[self.actor].drones[i];
            drone.target = target.map(|t| self.zombies[t].id);
            drone.rest -= dt;
            drone.anim += dt;
            if drone.rest <= 0.0 {
                let rng = &mut self.juice.rng;
                drone.spot = polar(
                    [0.0; 2],
                    yaw + rng.range(-0.6, 0.6) * PI,
                    rng.range(18.0, 34.0),
                );
                drone.rest = rng.range(1.5, 3.5);
            }
            let hover = match goal {
                Some(g) => {
                    let off = sub(drone.pos, g);
                    let off = if len(off) > 0.1 {
                        norm(off)
                    } else {
                        [-drone.heading[0], -drone.heading[1]]
                    };
                    [
                        g[0] + off[0] * tune.drone_hold,
                        g[1] + off[1] * tune.drone_hold,
                    ]
                }
                None => [player[0] + drone.spot[0], player[1] + drone.spot[1]],
            };
            let to = sub(hover, drone.pos);
            let pace = if goal.is_some() { speed } else { speed * 0.6 };
            let n = norm(to);
            let pace = (len(to) / 12.0).min(1.0) * pace;
            let want = if len(to) > 2.0 {
                [n[0] * pace, n[1] * pace]
            } else {
                [0.0; 2]
            };
            let k = (dt * 4.0).min(1.0);
            drone.vel = [
                drone.vel[0] + (want[0] - drone.vel[0]) * k,
                drone.vel[1] + (want[1] - drone.vel[1]) * k,
            ];
            drone.pos = [
                drone.pos[0] + drone.vel[0] * dt,
                drone.pos[1] + drone.vel[1] * dt,
            ];
            let aim = goal.map(|g| sub(g, drone.pos));
            if let Some(d) = aim.filter(|d| len(*d) > 0.1) {
                drone.heading = norm(d);
            } else if len(drone.vel) > 5.0 {
                drone.heading = norm(drone.vel);
            }
            drone.cd -= dt;
            let in_reach = aim.is_some_and(|d| len(d) < tune.drone_reach);
            if drone.firing <= 0.0 {
                if drone.cd > 0.0 || !in_reach {
                    continue;
                }
                (drone.firing, drone.next, drone.heard) = (burst, 0.0, 0);
            }
            drone.firing -= dt;
            drone.next -= dt;
            if drone.firing <= 0.0 {
                drone.cd = cooldown;
            }
            let mut rounds = 0;
            if in_reach {
                while drone.next <= 0.0 {
                    drone.next += gap;
                    rounds += 1;
                }
            } else {
                drone.next = drone.next.max(0.0);
            }
            let (from, heading) = (drone.pos, drone.heading);
            let lift = [
                drone.lift() - DRONE_GUN,
                tune.drone_hold / tune.drone_bullet,
            ];
            let (damage, pierce, force, spread) = (
                self.stat(a, Stat::Damage),
                self.stat(a, Stat::Pierce) as u32,
                self.stat(a, Stat::Knockback),
                self.stat(a, Stat::Spread).to_radians(),
            );
            for _ in 0..rounds {
                let angle =
                    fm::atan2(heading[1], heading[0]) + self.juice.rng.range(-0.5, 0.5) * spread;
                self.credit(a);
                self.shoot_from(
                    [from[0], from[1] - 6.0],
                    angle,
                    tune.drone_bullet,
                    damage,
                    pierce,
                    tune.drone_reach * 1.2 / tune.drone_bullet,
                    force,
                    bullet(a),
                    lift,
                );
            }
            let heard = due(
                book().defs[a.def].sound_every,
                &mut self.actor_mut().drones[i].heard,
                rounds,
            );
            if heard && self.hush[7] <= 0.0 {
                sounds.push(sound(a, Sfx::Shot));
                self.follow_sound(a);
                self.hush[7] = 0.08;
            }
            if rounds > 0 {
                self.noise = Some(from);
            }
        }
    }

    fn tacks(&mut self, a: Armed) -> bool {
        let n = self.stat(a, Stat::Count).max(1.0) as u32;
        let behind = [
            self.actor().pos[0] - self.actor().aim[0] * 10.0,
            self.actor().pos[1] - self.actor().aim[1] * 10.0,
        ];
        for _ in 0..n {
            let at = polar(
                behind,
                self.juice.rng.range(0.0, TAU),
                self.juice.rng.range(0.0, 6.0),
            );
            self.lay(
                Hazard::Tacks,
                at,
                self.stat(a, Stat::Area),
                self.stat(a, Stat::Damage),
                self.stat(a, Stat::Duration),
                self.stat(a, Stat::Slow),
            );
        }
        true
    }

    /// Burning fuel where the player walks; nothing while standing still.
    fn gas(&mut self, a: Armed) -> bool {
        if self.actor().walk <= 0.0 {
            return false;
        }
        let at = [
            self.actor().pos[0] - self.actor().aim[0] * 4.0,
            self.actor().pos[1] - self.actor().aim[1] * 4.0,
        ];
        self.lay(
            Hazard::Fire,
            at,
            self.stat(a, Stat::Area),
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Duration),
            0.0,
        );
        true
    }

    fn scarecrow(&mut self, a: Armed) -> bool {
        if self.decoys.iter().any(|d| d.owner == self.actor) {
            return false;
        }
        let at = [
            self.actor().pos[0] - self.actor().aim[0] * 12.0,
            self.actor().pos[1] - self.actor().aim[1] * 12.0,
        ];
        if self
            .map
            .hits(at[0], at[1], crate::tuning::tuning().zombie_half())
        {
            return false;
        }
        let (lure, blast, damage, life) = (
            self.stat(a, Stat::Range),
            self.stat(a, Stat::Area),
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Duration),
        );
        self.decoys.push(Decoy {
            pos: at,
            age: 0.0,
            life,
            lure,
            blast,
            damage,
            by: self.juice.tally.by,
            owner: self.juice.tally.owner,
        });
        self.juice.burst(
            at,
            0.0,
            8,
            [0.0; 2],
            0.0,
            [15.0, 40.0],
            juice::dirt(),
            1.4,
            0.5,
            0.0,
        );
        true
    }

    /// Open ground `back` behind the acting player, or nearer when that is blocked.
    fn ground_behind(&self, back: f32) -> [f32; 2] {
        let (pos, aim) = (self.actor().pos, self.actor().aim);
        let half = crate::tuning::tuning().zombie_half();
        [back, back / 2.0]
            .iter()
            .map(|&b| [pos[0] - aim[0] * b, pos[1] - aim[1] * b])
            .find(|p| !self.map.hits(p[0], p[1], half))
            .unwrap_or(pos)
    }

    /// Plants a mine behind the player, taking up the oldest of that weapon's past the most it may have.
    fn plant(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let me = self.actor;
        let at = self.ground_behind(MINE_BACK);
        let most = self.stat(a, Stat::Count).max(1.0) as usize;
        let mine = |m: &Mine| (m.owner, m.def) == (me, a.def);
        while self.mines.iter().filter(|m| mine(m)).count() >= most {
            let Some(i) = self.mines.iter().position(mine) else {
                break;
            };
            self.mines.remove(i);
        }
        let def = &book().defs[a.def];
        self.mines.push(Mine {
            pos: at,
            age: 0.0,
            life: self.stat(a, Stat::Duration),
            trigger: self.stat(a, Stat::Range),
            blast: def.at(Stat::Area, a.level),
            damage: def.at(Stat::Damage, a.level),
            def: a.def,
            owner: me,
        });
        self.puff(at);
        self.attack_feel(a, at, 4.0);
        self.weapon_sound(a, Sfx::Throw, sounds);
        true
    }

    /// The dirt thrown up where something is planted, or goes.
    fn puff(&mut self, at: [f32; 2]) {
        self.juice.burst(
            at,
            0.0,
            6,
            [0.0; 2],
            0.0,
            [15.0, 40.0],
            juice::dirt(),
            1.2,
            0.4,
            0.0,
        );
    }

    /// Drives a stake in behind the player, pulling the oldest of theirs past the most they may have.
    fn stake(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let me = self.actor;
        let at = self.ground_behind(STAKE_BACK);
        let most = self.stat(a, Stat::Count).max(1.0) as usize;
        while self.stakes.iter().filter(|s| s.owner == me).count() >= most {
            let Some(i) = self.stakes.iter().position(|s| s.owner == me) else {
                break;
            };
            self.stakes.remove(i);
        }
        self.stakes.push(Stake {
            pos: at,
            age: 0.0,
            life: self.stat(a, Stat::Duration),
            owner: me,
        });
        self.puff(at);
        self.attack_feel(a, at, 6.0);
        self.weapon_sound(a, Sfx::Zap, sounds);
        true
    }

    /// Current from the acting player to each of their stakes within range, and with `teammate` to the nearest
    /// living teammate within it: every zombie on a line takes one tick's damage.
    fn arcs(&mut self, a: Armed, sounds: &mut Vec<Sfx>) {
        let (me, from, range) = (self.actor, self.actor().pos, self.stat(a, Stat::Range));
        let within = |q: [f32; 2]| len(sub(q, from)) <= range;
        let mut ends: Vec<([f32; 2], f32)> = self
            .stakes
            .iter()
            .filter(|s| s.owner == me && within(s.pos))
            .map(|s| (s.pos, 9.0))
            .collect();
        if book().defs[a.def].teammate {
            let mate = self
                .players
                .iter()
                .enumerate()
                .filter(|(p, pl)| *p != me && pl.alive() && pl.lead.is_none() && within(pl.pos))
                .map(|(_, pl)| pl.pos)
                .min_by(|x, y| len(sub(*x, from)).total_cmp(&len(sub(*y, from))));
            ends.extend(mate.map(|q| (q, 6.0)));
        }
        if ends.is_empty() {
            return;
        }
        if let Some(hum) = book().defs[a.def].sound_after
            && (self.t / HUM).floor() != ((self.t - ARC_TICK) / HUM).floor()
        {
            sounds.push(after_sound(hum));
        }
        let (width, damage, crit) = (
            self.stat(a, Stat::Area) / 2.0 + 3.0,
            self.stat(a, Stat::Damage) * ARC_TICK,
            self.crit(),
        );
        let mut hit = vec![false; self.zombies.len()];
        let mut hits = (0, false);
        for (end, top) in ends {
            let d = sub(end, from);
            let l = len(d);
            if l > 1e-3 {
                let dir = [d[0] / l, d[1] / l];
                for (i, z) in self.zombies.iter_mut().enumerate() {
                    let r = sub(z.pos, from);
                    let along = r[0] * dir[0] + r[1] * dir[1];
                    let across = r[0] * dir[1] - r[1] * dir[0];
                    if !hit[i] && (-2.0..=l + 2.0).contains(&along) && across.abs() < width {
                        hit[i] = true;
                        let side = if across < 0.0 {
                            [-dir[1], dir[0]]
                        } else {
                            [dir[1], -dir[0]]
                        };
                        hits.1 |= strike(z, &mut self.juice, damage, side, 0.0, crit);
                        hits.0 += 1;
                    }
                }
            }
            self.bolts.push(Bolt {
                points: vec![[from[0], from[1] - 6.0], [end[0], end[1] - top]],
                age: 0.0,
            });
        }
        self.thud(hits, sounds);
    }

    /// A zombie in a crowd within `range`: the best of a few picked at random, by how many stand near it.
    fn crowd(&mut self, range: f32) -> Option<[f32; 2]> {
        let near: Vec<[f32; 2]> = self
            .zombies
            .iter()
            .filter(|z| z.rise >= 1.0 && len(sub(z.pos, self.actor().pos)) < range)
            .map(|z| z.pos)
            .collect();
        if near.is_empty() {
            return None;
        }
        let tries: Vec<[f32; 2]> = (0..6)
            .map(|_| near[self.juice.rng.below(near.len())])
            .collect();
        tries
            .into_iter()
            .max_by_key(|p| near.iter().filter(|q| len(sub(**q, *p)) < 30.0).count())
    }

    /// Throws a lob weapon's `count` at crowds within its range.
    fn lob(&mut self, a: Armed, sounds: &mut Vec<Sfx>) -> bool {
        let range = self.stat(a, Stat::Range);
        let (damage, radius, life, slow) = (
            self.stat(a, Stat::Damage),
            self.stat(a, Stat::Area),
            self.stat(a, Stat::Duration),
            self.stat(a, Stat::Slow),
        );
        let mut thrown = false;
        for _ in 0..self.stat(a, Stat::Count).max(1.0) as u32 {
            let Some(to) = self.crowd(range) else { break };
            let to = if book().defs[a.def].lands == Lands::Blast {
                self.clear_of_thrower(to, radius)
            } else {
                to
            };
            self.thrown.push(Grenade {
                from: self.actor().pos,
                to,
                t: 0.0,
                kind: Thrown::Lob {
                    def: a.def,
                    damage,
                    radius,
                    life,
                    slow,
                },
                by: Some(a.def),
                owner: self.actor,
            });
            thrown = true;
        }
        if thrown {
            self.weapon_sound(a, Sfx::Throw, sounds);
        }
        thrown
    }

    /// Where a lobbed blast aimed at `to` lands: moved out along the throw until the thrower stands clear of its hurt.
    fn clear_of_thrower(&self, to: [f32; 2], radius: f32) -> [f32; 2] {
        let from = self.actor().pos;
        let t = crate::tuning::tuning();
        let safe = radius * self.actor().kit.mods.blast * t.blast_near + t.blast_clear;
        let d = sub(to, from);
        if len(d) >= safe {
            return to;
        }
        let way = if len(d) > 0.01 {
            norm(d)
        } else {
            self.actor().aim
        };
        [from[0] + way[0] * safe, from[1] + way[1] * safe]
    }

    /// What a thrown thing does where it lands.
    pub(super) fn land(&mut self, g: &Grenade, sounds: &mut Vec<Sfx>) {
        match g.kind {
            Thrown::Grenade => {
                self.explode(
                    g.to,
                    crate::tuning::tuning().grenade_radius,
                    crate::tuning::tuning().grenade_damage,
                    sounds,
                );
                for _ in 0..self.actor().kit.mods.cluster.round() as u32 {
                    let to = polar(
                        g.to,
                        self.juice.rng.range(0.0, TAU),
                        self.juice.rng.range(16.0, 34.0),
                    );
                    self.thrown.push(Grenade {
                        from: g.to,
                        to,
                        t: crate::tuning::tuning().grenade_flight * 0.45,
                        kind: Thrown::Bomblet,
                        by: g.by,
                        owner: g.owner,
                    });
                }
            }
            Thrown::Bomblet => self.explode(
                g.to,
                crate::tuning::tuning().bomblet_radius,
                crate::tuning::tuning().bomblet_damage,
                sounds,
            ),
            Thrown::Lob {
                def,
                damage,
                radius,
                life,
                slow,
            } => {
                let before = sounds.len();
                match book().defs[def].lands {
                    // A blast adds the area and damage passives itself, so it takes the numbers from before them.
                    Lands::Blast => self.explode(
                        g.to,
                        radius / self.actor().kit.mods.area,
                        damage / self.actor().kit.mods.damage,
                        sounds,
                    ),
                    Lands::Fire => self.lay(Hazard::Fire, g.to, radius, damage, life, 0.0),
                    Lands::Pool => self.pool(g.to, damage, radius, life, sounds),
                    Lands::Flare => {
                        self.lay(Hazard::Flare, g.to, radius, damage, life, 0.0);
                        self.juice.ring(g.to, radius, 0.6, [1.0, 0.3, 0.2]);
                    }
                    Lands::Tacks => self.lay(Hazard::Tacks, g.to, radius, damage, life, slow),
                }
                self.own_blast(def, g.to, before, sounds);
            }
        }
    }

    /// Plays weapon `def`'s own `sound_hit` at `at`, in place of the booms heard since `before`, and its `effect`.
    fn own_blast(&mut self, def: usize, at: [f32; 2], before: usize, sounds: &mut Vec<Sfx>) {
        if let Some(s) = hit_sound(def) {
            let rest: Vec<Sfx> = sounds
                .drain(before..)
                .filter(|s| !matches!(s, Sfx::Boom { .. }))
                .collect();
            sounds.extend(rest);
            sounds.push(s);
        }
        if let Some(e) = book().defs[def]
            .effect
            .as_deref()
            .and_then(|n| super::effects::effects().named(n))
        {
            self.fx.push(Fx::play(e, at, 0.0));
        }
    }

    fn pool(&mut self, at: [f32; 2], dps: f32, radius: f32, life: f32, sounds: &mut Vec<Sfx>) {
        // A pool is a ring of fires, so it reads as one in both views.
        self.lay(Hazard::Fire, at, radius * 0.5, dps, life, 0.0);
        let n = (radius / 6.0) as usize;
        for k in 0..n {
            let at = polar(at, k as f32 / n as f32 * TAU, radius * 0.6);
            let life = life * self.juice.rng.range(0.8, 1.0);
            self.lay(Hazard::Fire, at, radius * 0.5, dps, life, 0.0);
        }
        self.juice.flash(at, 6.0, [1.8, 0.9, 0.3], 6.0, 0.3);
        self.juice.burst(
            at,
            4.0,
            14,
            [0.0; 2],
            0.0,
            [30.0, 90.0],
            juice::ember(),
            1.4,
            0.5,
            1.0,
        );
        let (pan, gain) = self.place(at);
        sounds.push(Sfx::Boom {
            pan,
            gain: gain / 2,
        });
    }

    fn lay(&mut self, hazard: Hazard, pos: [f32; 2], radius: f32, dps: f32, life: f32, slow: f32) {
        if self.patches.len() >= MAX_PATCHES {
            self.patches.remove(0);
        }
        self.patches.push(Patch {
            hazard,
            pos,
            radius,
            dps,
            slow,
            age: 0.0,
            life,
            tick: 0.0,
            by: self.juice.tally.by,
            owner: self.juice.tally.owner,
        });
    }

    /// Fire, tacks and flares hurt what's in them a few times a second; burning and slowed zombies wear off.
    pub(super) fn hazards(&mut self, dt: f32) {
        for p in &mut self.patches {
            p.age += dt;
            p.tick += dt;
            if p.tick < PATCH_TICK {
                continue;
            }
            p.tick -= PATCH_TICK;
            self.juice.tally.credit(p.owner, p.by);
            for z in &mut self.zombies {
                if z.rise < 1.0 || len(sub(z.pos, p.pos)) > p.radius {
                    continue;
                }
                match p.hazard {
                    Hazard::Tacks => {
                        singe(z, &mut self.juice, p.dps * PATCH_TICK);
                        z.slow = z.slow.max(0.5);
                        z.slow_k = z.slow_k.max(p.slow);
                    }
                    Hazard::Fire | Hazard::Flare => {
                        ignite(z, p.dps, crate::tuning::tuning().fire_burn, p.owner, p.by)
                    }
                }
            }
            match p.hazard {
                Hazard::Fire => self.juice.burst(
                    p.pos,
                    4.0,
                    1,
                    [0.0; 2],
                    0.0,
                    [5.0, 20.0],
                    juice::ember(),
                    1.2,
                    0.6,
                    1.0,
                ),
                Hazard::Flare => {
                    let flicker = self.juice.rng.range(0.8, 1.2);
                    self.juice
                        .flash(p.pos, 6.0, [2.0 * flicker, 0.5, 0.35], p.radius / 6.0, 0.3);
                    self.juice.burst(
                        p.pos,
                        6.0,
                        2,
                        [0.0; 2],
                        0.0,
                        [10.0, 30.0],
                        [1.0, 0.35, 0.25],
                        1.2,
                        0.5,
                        1.0,
                    );
                }
                Hazard::Tacks => {}
            }
        }
        self.juice.tally.by = None;
        self.patches.retain(|p| p.age < p.life);
        let mut spreading = Vec::new();
        for z in &mut self.zombies {
            z.slow = (z.slow - dt).max(0.0);
            if z.slow <= 0.0 {
                z.slow_k = 0.0;
            }
            z.soak = (z.soak - dt).max(0.0);
            if z.soak <= 0.0 {
                z.soak_k = 0.0;
            }
            if z.burn <= 0.0 {
                z.burn_dps = 0.0;
                continue;
            }
            z.burn -= dt;
            z.burn_tick += dt;
            if z.burn_tick >= BURN_TICK {
                z.burn_tick -= BURN_TICK;
                self.juice.tally.credit(z.burn_owner, z.burn_by);
                singe(z, &mut self.juice, z.burn_dps * BURN_TICK);
                self.juice.burst(
                    z.pos,
                    8.0,
                    1,
                    [0.0; 2],
                    0.0,
                    [5.0, 15.0],
                    juice::ember(),
                    1.2,
                    0.5,
                    1.0,
                );
                if z.soak > 0.0 {
                    spreading.push((
                        z.pos,
                        z.burn_dps / z.soak_k.max(1.0),
                        z.burn_owner,
                        z.burn_by,
                    ));
                }
            }
        }
        self.spread_fire(&spreading);
        for p in &mut self.players {
            for s in &mut p.swings {
                s.age += dt;
            }
            p.swings.retain(|s| s.age < s.life);
            p.beam = (p.beam - dt).max(0.0);
        }
    }

    /// Bolts age before anything fires, so one fired this tick is still new when the tick is sent to clients.
    pub(super) fn age_bolts(&mut self, dt: f32) {
        for b in &mut self.bolts {
            b.age += dt;
        }
        self.bolts.retain(|b| b.age < BOLT_LIFE);
    }

    /// Each soaked zombie not yet burning catches from the first of `from` within `[weapons] soak_spread`.
    fn spread_fire(&mut self, from: &[([f32; 2], f32, PlayerId, Option<usize>)]) {
        let reach = crate::tuning::tuning().soak_spread;
        if from.is_empty() || reach <= 0.0 {
            return;
        }
        for z in self
            .zombies
            .iter_mut()
            .filter(|z| z.soak > 0.0 && z.burn <= 0.0 && z.rise >= 1.0)
        {
            if let Some(&(_, dps, owner, by)) = from.iter().find(|f| len(sub(z.pos, f.0)) < reach) {
                ignite(z, dps, crate::tuning::tuning().fire_burn, owner, by);
            }
        }
    }

    /// Scarecrows age, and burst when their time is up; stakes age, and go when theirs is.
    pub(super) fn decoys(&mut self, dt: f32, sounds: &mut Vec<Sfx>) {
        for s in &mut self.stakes {
            s.age += dt;
        }
        self.stakes.retain(|s| s.age < s.life);
        for d in &mut self.decoys {
            d.age += dt;
        }
        while let Some(i) = self.decoys.iter().position(|d| d.age >= d.life) {
            let d = self.decoys.swap_remove(i);
            self.lights.burst();
            self.juice.tally.credit(d.owner, d.by);
            self.actor = d.owner;
            self.explode(
                d.pos,
                d.blast,
                d.damage / (self.actor().kit.mods.damage * self.actor().kit.mods.blast),
                sounds,
            );
            self.actor = ME;
        }
    }

    /// Mines age, and go when their time is up; an armed one blows up when a zombie comes within its trigger, or
    /// within its blast when that is smaller.
    pub(super) fn mines(&mut self, dt: f32, sounds: &mut Vec<Sfx>, flow: &mut Flow) {
        for m in &mut self.mines {
            m.age += dt;
        }
        let set_off = |h: &Self, m: &Mine| {
            let mods = h.players[m.owner].kit.mods;
            let near = m.trigger.min(m.blast * mods.blast * mods.area);
            m.age >= book().defs[m.def].arm
                && h.zombies
                    .iter()
                    .any(|z| z.hp > 0.0 && z.rise >= 1.0 && len(sub(z.pos, m.pos)) < near)
        };
        while let Some(i) = self.mines.iter().position(|m| set_off(self, m)) {
            let m = self.mines.remove(i);
            self.juice.tally.credit(m.owner, Some(m.def));
            self.actor = m.owner;
            let before = sounds.len();
            self.explode_near(m.pos, m.blast, m.damage, false, sounds);
            self.own_blast(m.def, m.pos, before, sounds);
            self.actor = ME;
            self.juice.tally.by = None;
            flow.buzz(m.owner, Rumble::Blast);
        }
        let gone: Vec<[f32; 2]> = self
            .mines
            .iter()
            .filter(|m| m.age >= m.life)
            .map(|m| m.pos)
            .collect();
        self.mines.retain(|m| m.age < m.life);
        for at in gone {
            self.puff(at);
        }
    }

    /// Fuel drums bring blown barrels back where they stood, away from the player and the dead.
    pub(super) fn restock(&mut self, dt: f32) {
        let Some(drums) = self
            .players
            .iter()
            .filter(|p| p.alive())
            .map(|p| p.kit.mods.drums)
            .filter(|&d| d > 0.0)
            .reduce(f32::min)
        else {
            return;
        };
        self.drum_t += dt;
        if self.drum_t < drums {
            return;
        }
        self.drum_t = 0.0;
        let free: Vec<[f32; 2]> = self
            .barrel_spots
            .iter()
            .copied()
            .filter(|&p| {
                let c = [p[0] + TILE / 2.0, p[1] + TILE / 2.0];
                !self.barrels.iter().any(|b| b.pos == p)
                    && self.players.iter().all(|q| len(sub(c, q.pos)) > 24.0)
                    && !self.zombies.iter().any(|z| len(sub(z.pos, c)) < 12.0)
            })
            .collect();
        if free.is_empty() {
            return;
        }
        let pos = free[self.juice.rng.below(free.len())];
        self.barrels.push(Barrel {
            pos,
            hp: crate::tuning::tuning().barrel_hp,
            flash: 0.0,
            by: ME,
        });
        self.map.close(pos[0] + TILE / 2.0, pos[1] + TILE / 2.0);
        self.flow_cells.clear();
        self.under_cells.clear();
        self.fx.push(Fx::play(
            super::effects::effects().drum_returns,
            [pos[0] + TILE / 2.0, pos[1] + TILE / 2.0 - 4.0],
            0.0,
        ));
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn shoot(
        &mut self,
        angle: f32,
        speed: f32,
        damage: f32,
        pierce: u32,
        life: f32,
        force: f32,
        look: Option<super::effects::Effect>,
    ) {
        self.shoot_from(
            [self.actor().pos[0], self.actor().pos[1] - 6.0],
            angle,
            speed,
            damage,
            pierce,
            life,
            force,
            look,
            [0.0; 2],
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn shoot_from(
        &mut self,
        pos: [f32; 2],
        angle: f32,
        speed: f32,
        damage: f32,
        pierce: u32,
        life: f32,
        force: f32,
        look: Option<super::effects::Effect>,
        lift: [f32; 2],
    ) {
        let vel = [fm::cos(angle) * speed, fm::sin(angle) * speed];
        self.bullets.push(Bullet {
            pos,
            vel,
            damage,
            pierce,
            life,
            force,
            hit: Vec::new(),
            look,
            age: 0.0,
            by: self.juice.tally.by,
            owner: self.juice.tally.owner,
            soak: self.juice.soak,
            lift,
            steer: Default::default(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::powerups::Sound;
    use super::super::{Choice, Kind as ZKind, Phase};
    use super::*;
    use crate::{Buttons, Input};

    #[test]
    fn a_gun_spreads_its_shots_as_its_pattern_says() {
        let all = |p: Pattern, n: u32| {
            (0..n)
                .map(|k| shot_angle(p, k, n, 1.0, 0.5, 0.25))
                .collect::<Vec<_>>()
        };
        assert_eq!(all(Pattern::Fan, 3), [0.75, 1.0, 1.25]);
        assert_eq!(
            all(Pattern::Fan, 1),
            [1.0],
            "one shot goes straight at the target"
        );
        let ring = all(Pattern::Ring, 4);
        assert!(
            ring.windows(2)
                .all(|w| (w[1] - w[0] - TAU / 4.0).abs() < 1e-6),
            "evenly all the way round"
        );
        assert_eq!(all(Pattern::Spray, 2), [1.125, 1.125]);
    }

    fn armed(h: &mut Harvest, id: &str, level: u32) {
        let def = book().index(id).unwrap();
        h.me_mut().kit.raise(def, level);
    }

    /// A quiet farm with one zombie `at` the given offset, holding the given weapon and nothing else.
    /// Whether a zombie set down at `p` is free to move: clear of every prop's outline and of every solid cell, since
    /// zombies slide cell by cell.
    fn open(h: &Harvest, p: [f32; 2]) -> bool {
        let half = crate::tuning::tuning().zombie_half();
        !h.map.hits(p[0], p[1], half) && !h.map.hits_cells(p[0], p[1], half)
    }

    fn with(id: &str, offset: [f32; 2]) -> Harvest {
        let open_map = super::super::map::MapSource::new("Open", [60, 60]);
        let mut h = Harvest::calm_on(3, &open_map).unwrap();
        h.me_mut().kit.weapons.clear();
        armed(&mut h, id, 1);
        h.me_mut().view_yaw = 0.0;
        h.me_mut().aim = [1.0, 0.0];
        h.players[ME].pos = (0..40)
            .map(|k| [h.players[ME].pos[0] + k as f32 * 16.0, h.players[ME].pos[1]])
            .find(|p| open(&h, [p[0] + offset[0], p[1] + offset[1]]))
            .unwrap();
        h.zombies.push(Zombie::new(
            ZKind::named("big"),
            [h.me().pos[0] + offset[0], h.me().pos[1] + offset[1]],
            500.0,
            1.0,
            0.0,
        ));
        h
    }

    /// Damage done to the first zombie over `secs`, holding it where it stands.
    fn hurt_after(h: &mut Harvest, secs: f32) -> f32 {
        let mut sounds = Vec::new();
        let (start, home) = (h.zombies[0].hp, h.zombies[0].pos);
        for _ in 0..(secs * 60.0) as usize {
            h.fire(1.0 / 60.0, &mut sounds);
            h.move_bullets(1.0 / 60.0, &mut sounds);
            h.hazards(1.0 / 60.0);
            h.decoys(1.0 / 60.0, &mut sounds);
            let mut flow = super::super::Flow::default();
            h.fly(1.0 / 60.0, &mut sounds, &mut flow);
            if let Some(z) = h.zombies.first_mut() {
                z.pos = home;
            }
        }
        start - h.zombies.first().map_or(0.0, |z| z.hp)
    }

    #[test]
    fn a_lobbed_blast_at_a_zombie_underfoot_lands_clear_of_its_thrower() {
        let mut h = with("stump_charge", [12.0, 0.0]);
        let hp = h.me().hp;
        let hurt = hurt_after(&mut h, 8.0);
        assert!(
            hurt > 0.0 && h.me().hp == hp,
            "the zombie lost {hurt}, the thrower {}",
            hp - h.me().hp
        );
    }

    #[test]
    fn the_molotov_lands_a_ring_of_fires_and_the_flare_gun_a_ringed_flare() {
        let fx = super::super::effects::effects();
        for (id, art, fires, flares, rings, booms) in [
            ("molotov", fx.molotov, 4, 0, 0, 1),
            ("flare", fx.flare, 0, 1, 1, 0),
        ] {
            let mut h = with(id, [60.0, 0.0]);
            let (radius, dps) = {
                let a = h.me().kit.weapons[0];
                (h.stat(a, Stat::Area), h.stat(a, Stat::Damage))
            };
            let mut sounds = Vec::new();
            for _ in 0..600 {
                if !h.thrown.is_empty() {
                    break;
                }
                h.fire(1.0 / 60.0, &mut sounds);
            }
            assert_eq!(sounds, [Sfx::Throw], "{id}");
            assert_eq!(h.thrown.len(), 1, "{id}");
            assert_eq!(h.thrown[0].art(), art.looping(0.0), "{id} flies as its own");
            let (to, rings_before) = (h.thrown[0].to, h.juice.rings.len());
            sounds.clear();
            let mut flow = super::super::Flow::default();
            while !h.thrown.is_empty() {
                h.fly(1.0 / 60.0, &mut sounds, &mut flow);
            }
            let laid = |hz: Hazard| h.patches.iter().filter(|p| p.hazard == hz).count();
            assert_eq!(
                (laid(Hazard::Fire), laid(Hazard::Flare)),
                (fires, flares),
                "{id}"
            );
            assert!(h.patches.iter().all(|p| p.dps == dps), "{id}");
            let (pan, gain) = h.place(to);
            assert_eq!(
                sounds
                    .iter()
                    .filter(|s| **s
                        == Sfx::Boom {
                            pan,
                            gain: gain / 2
                        })
                    .count(),
                booms,
                "{id}: {sounds:?}"
            );
            assert_eq!(h.juice.rings.len() - rings_before, rings, "{id}");
            let sizes: Vec<f32> = h.patches.iter().map(|p| p.radius).collect();
            let size = if flares > 0 { radius } else { radius * 0.5 };
            assert!(sizes.iter().all(|r| *r == size), "{id}: {sizes:?}");
        }
    }

    #[test]
    fn every_weapon_in_the_file_hurts_a_zombie_where_its_zone_says() {
        for d in book().defs.iter().filter(|d| d.kind == Kind::Weapon) {
            let offset = match d.zone {
                _ if d.does == Some(Does::Gas) => [-4.0, 0.0],
                Some(super::super::powerups::Zone::Behind) => [-20.0, 0.0],
                _ => [20.0, 0.0],
            };
            let mut h = with(&d.id, offset);
            h.me_mut().walk = 0.5;
            let hurt = hurt_after(&mut h, 15.0);
            assert!(hurt > 0.0, "{} did nothing to a zombie at {offset:?}", d.id);
        }
    }

    #[test]
    fn every_weapon_in_the_file_is_credited_with_all_the_damage_it_deals() {
        for (def, d) in book()
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.kind == Kind::Weapon)
        {
            let offset = match d.zone {
                _ if d.does == Some(Does::Gas) => [-4.0, 0.0],
                Some(super::super::powerups::Zone::Behind) => [-20.0, 0.0],
                _ => [20.0, 0.0],
            };
            let mut h = with(&d.id, offset);
            h.barrels.clear();
            h.me_mut().walk = 0.5;
            let hurt = hurt_after(&mut h, 15.0);
            let rows = h.juice.tally.rows(ME);
            assert_eq!(rows.len(), 1, "{}: {rows:?}", d.id);
            assert_eq!(rows[0].by, Some(def), "{}", d.id);
            assert!(
                (rows[0].damage - hurt).abs() < 0.01 * hurt,
                "{}: credited {} of {hurt}",
                d.id,
                rows[0].damage
            );
        }
    }

    #[test]
    fn strongest_farthest_and_random_aims_pick_as_they_say_and_random_follows_the_seed() {
        let field = || {
            let mut h = with("rifle", [30.0, 0.0]);
            let me = h.me().pos;
            for (k, (off, hp)) in [
                ([60.0, 20.0], 900.0),
                ([-90.0, 0.0], 100.0),
                ([0.0, 400.0], 5000.0),
            ]
            .into_iter()
            .enumerate()
            {
                let mut z = Zombie::new(
                    ZKind::named("big"),
                    [me[0] + off[0], me[1] + off[1]],
                    hp,
                    1.0,
                    0.0,
                );
                z.id = 90 + k as u32;
                h.zombies.push(z);
            }
            h
        };
        let mut h = field();
        assert_eq!(
            h.aimed_at(Aim::Strongest, 200.0),
            Some([60.0, 20.0]),
            "the most health in range, not the stronger one out of it"
        );
        assert_eq!(h.aimed_at(Aim::Farthest, 200.0), Some([-90.0, 0.0]));
        let picks = |h: &mut Harvest| {
            (0..12)
                .map(|_| h.aimed_at(Aim::Random, 200.0).unwrap())
                .collect::<Vec<_>>()
        };
        let mut again = field();
        let seen = picks(&mut h);
        assert_eq!(seen, picks(&mut again), "the same seed picks the same");
        assert!(
            seen.iter().all(|d| len(*d) < 200.0) && seen.iter().any(|d| *d != seen[0]),
            "{seen:?}"
        );
        h.zombies.clear();
        assert_eq!(h.aimed_at(Aim::Random, 200.0), None);
    }

    #[test]
    fn a_homing_shot_curves_onto_its_target_finds_another_when_it_falls_and_pops_on_its_neighbours()
    {
        let mut h = with("pistol", [0.0, 80.0]);
        h.barrels.clear();
        let me = h.me().pos;
        let mut near = Zombie::new(
            ZKind::named("big"),
            [me[0] + 8.0, me[1] + 84.0],
            500.0,
            1.0,
            0.0,
        );
        near.id = 41;
        h.zombies.push(near);
        let (first, steer) = (
            h.zombies[0].id,
            super::super::Steer {
                turn: 4.0,
                target: Some(h.zombies[0].id),
                leg: ([0.0; 2], 0.0, [0.0; 2]),
                pop: 14.0,
                through: false,
                arc: [0.0; 2],
            },
        );
        h.juice.tally.credit(ME, book().index("pistol"));
        h.shoot(0.0, 110.0, 10.0, 0, 3.0, 0.0, None);
        h.juice.tally.by = None;
        h.bullets[0].steer = steer;
        h.zombies[0].hp = 0.0;
        let mut sounds = Vec::new();
        for _ in 0..240 {
            if h.bullets.is_empty() {
                break;
            }
            h.move_bullets(1.0 / 60.0, &mut sounds);
        }
        assert!(
            h.bullets.is_empty(),
            "it found the other zombie, though it was fired straight past"
        );
        let hurt: Vec<f32> = h
            .zombies
            .iter()
            .filter(|z| z.id != first)
            .map(|z| 500.0 - z.hp)
            .collect();
        assert!(hurt.iter().all(|&d| d > 0.0), "its pop caught {hurt:?}");
        assert_eq!(
            h.juice.tally.rows(ME)[0].by,
            book().index("pistol"),
            "the pop is its gun's"
        );
    }

    /// Seconds `id` at `level` takes to kill a zombie of `kind` with `hp` standing 150 px ahead behind a wall of 12
    /// skinnies that stands back up as it falls, everything held in place; and the wall's kills meanwhile.
    fn kill_behind_a_wall(id: &str, level: u32, kind: &str, hp: f32) -> (Option<f32>, u32) {
        let mut h = with(id, [150.0, 0.0]);
        h.barrels.clear();
        let start = h.me().pos;
        h.players[ME].pos = (0..400)
            .map(|k| {
                [
                    start[0] + (k % 20) as f32 * 16.0,
                    start[1] + (k / 20) as f32 * 16.0,
                ]
            })
            .find(|p| {
                (-1..=1).all(|dy| {
                    super::super::clear_shot(
                        &h.map,
                        [p[0], p[1] + dy as f32 * 12.0],
                        [p[0] + 160.0, p[1] + dy as f32 * 12.0],
                    )
                })
            })
            .unwrap();
        h.zombies[0].pos = [h.me().pos[0] + 150.0, h.me().pos[1]];
        h.me_mut().kit.weapons[0].level = level;
        let kind = if kind == "harvester" {
            ZKind(super::super::roster().harvester as u8)
        } else {
            ZKind::named(kind)
        };
        h.zombies[0] = Zombie::new(kind, h.zombies[0].pos, hp, 0.0, 0.0);
        h.zombies[0].boss = kind.0 as usize == super::super::roster().harvester;
        h.zombies[0].id = 1;
        let me = h.me().pos;
        let wall: Vec<[f32; 2]> = (0..12)
            .map(|k| {
                [
                    me[0] + 60.0 + (k % 4) as f32 * 18.0,
                    me[1] + (k / 4) as f32 * 10.0 - 10.0,
                ]
            })
            .collect();
        for (k, &at) in wall.iter().enumerate() {
            let mut z = Zombie::new(ZKind::named("skinny"), at, 20.0, 0.0, 0.0);
            z.id = 100 + k as u32;
            h.zombies.push(z);
        }
        let (homes, mut walled, mut sounds) = (
            h.zombies.iter().map(|z| z.pos).collect::<Vec<_>>(),
            0,
            Vec::new(),
        );
        for tick in 0..60 * 60 {
            h.fire(1.0 / 60.0, &mut sounds);
            h.move_bullets(1.0 / 60.0, &mut sounds);
            if h.zombies[0].hp <= 0.0 {
                return (Some(tick as f32 / 60.0), walled);
            }
            for (z, &home) in h.zombies.iter_mut().zip(&homes).skip(1) {
                if z.hp <= 0.0 {
                    walled += 1;
                    z.hp = 20.0;
                }
                z.pos = home;
            }
            h.zombies[0].pos = homes[0];
        }
        (None, walled)
    }

    #[test]
    #[ignore = "numbers for a PR, for cargo test --release -- --ignored --nocapture"]
    fn time_to_kill_a_big_and_the_harvester_behind_a_wall() {
        for id in ["varmint_rifle", "rifle", "shotgun", "pistol", "knife"] {
            for level in [1, 4, 8] {
                let big = kill_behind_a_wall(id, level, "big", 400.0);
                let boss = kill_behind_a_wall(id, level, "harvester", 2500.0);
                eprintln!(
                    "{id}:{level}  big 400hp {:?} s ({} wall kills)  harvester 2500hp {:?} s ({} wall kills)",
                    big.0, big.1, boss.0, boss.1
                );
            }
        }
    }

    #[test]
    fn a_shot_that_goes_through_passes_the_wall_to_the_strongest() {
        let (killed, walled) = kill_behind_a_wall("varmint_rifle", 8, "big", 400.0);
        assert!(
            killed.is_some() && walled == 0,
            "{killed:?} with {walled} of the wall killed on the way"
        );
    }

    #[test]
    fn a_burst_that_targets_each_credits_every_hit_once_to_its_gun() {
        let mut h = with("pistol", [30.0, 0.0]);
        h.barrels.clear();
        h.me_mut().kit.weapons[0].level = 8;
        let base = h.zombies[0].pos;
        for k in 1..6u32 {
            let mut z = Zombie::new(
                ZKind::named("big"),
                [base[0] + k as f32 * 6.0, base[1] + (k as f32 - 3.0) * 8.0],
                500.0,
                1.0,
                0.0,
            );
            z.id = 50 + k;
            h.zombies.push(z);
        }
        let start: Vec<(u32, f32)> = h.zombies.iter().map(|z| (z.id, z.hp)).collect();
        let homes: Vec<[f32; 2]> = h.zombies.iter().map(|z| z.pos).collect();
        let mut sounds = Vec::new();
        for _ in 0..240 {
            h.fire(1.0 / 60.0, &mut sounds);
            h.move_bullets(1.0 / 60.0, &mut sounds);
            for (z, &home) in h.zombies.iter_mut().zip(&homes) {
                z.pos = home;
            }
        }
        let hurt: f32 = start
            .iter()
            .map(|&(id, hp)| hp - h.zombies.iter().find(|z| z.id == id).map_or(0.0, |z| z.hp))
            .sum();
        assert!(
            h.zombies.iter().filter(|z| z.hp < 500.0).count() > 1,
            "the burst spread over several zombies"
        );
        let rows = h.juice.tally.rows(ME);
        assert_eq!(
            (rows.len(), rows[0].by),
            (1, Some(book().index("pistol").unwrap())),
            "{rows:?}"
        );
        assert!(
            (rows[0].damage - hurt).abs() < 0.01 * hurt,
            "every hit once: credited {} of {hurt}",
            rows[0].damage
        );
    }

    #[test]
    fn each_gun_fires_its_own_style_with_a_muzzle_flash_sparks_and_smoke() {
        let mut styles = Vec::new();
        for id in ["pistol", "shotgun", "rifle"] {
            let mut h = with(id, [30.0, 0.0]);
            let shot = shot_style(h.me().kit.weapons[0]);
            styles.push(shot);
            for _ in 0..180 {
                if !h.bullets.is_empty() {
                    break;
                }
                h.fire(1.0 / 60.0, &mut Vec::new());
            }
            assert!(!h.bullets.is_empty(), "{id} fired");
            let bright = h.juice.particles.iter().filter(|p| p.glow > 0.0).count();
            assert_eq!(
                (bright, h.juice.flares.len(), h.fx.len()),
                (shot.sparks as usize, 1, 0),
                "{id}: a flare and its sparks, no muzzle sprite"
            );
            assert!(
                h.juice.particles.iter().any(|p| p.glow == 0.0),
                "{id} puffs smoke"
            );
            assert!(!h.juice.flashes.is_empty(), "{id} still lights the ground");
            assert!(
                h.bullets
                    .iter()
                    .all(|b| b.look.and_then(|e| e.shot) == Some(shot)),
                "{id}'s bullets fly in its style"
            );
        }
        let [pistol, shotgun, rifle] = [styles[0], styles[1], styles[2]];
        assert!(
            shotgun.length < pistol.length && pistol.length < rifle.length,
            "pellets are short, the rifle's round long"
        );
    }

    #[test]
    fn a_fast_gun_stays_up_between_shots_and_a_slow_one_comes_down() {
        for (id, level, steady) in [("pistol", 8, true), ("shotgun", 5, false)] {
            let mut h = with(id, [30.0, 0.0]);
            h.me_mut().aim = [1.0, 0.0];
            h.me_mut().kit.weapons[0].level = level;
            h.zombies[0].hp = 1e6;
            let (mut up, mut shots) = (Vec::new(), 0);
            for _ in 0..240 {
                let before = h.bullets.len();
                h.fire(1.0 / 60.0, &mut Vec::new());
                shots += (h.bullets.len() > before) as u32;
                up.push(h.me().aiming > 0.0);
                h.walk(ME, &Input::default(), 1.0 / 60.0);
                h.me_mut().aim = [1.0, 0.0];
            }
            let first = up.iter().position(|u| *u).unwrap();
            assert!(shots > 3, "{id}: {shots} shots");
            assert_eq!(up[first..].iter().all(|u| *u), steady, "{id}");
        }
        let mut h = with("holster", [-30.0, 0.0]);
        h.me_mut().aim = [1.0, 0.0];
        for _ in 0..240 {
            h.fire(1.0 / 60.0, &mut Vec::new());
        }
        assert!(!h.bullets.is_empty() && h.me().aiming == 0.0);
    }

    /// When each bullet left over `secs` of firing, with how it was flying.
    fn shots(h: &mut Harvest, secs: f32) -> Vec<(f32, [f32; 2])> {
        let (mut out, mut sounds, dt) = (Vec::new(), Vec::new(), 1.0 / 120.0);
        for k in 0..(secs / dt) as usize {
            let before = h.bullets.len();
            h.fire(dt, &mut sounds);
            out.extend(h.bullets[before..].iter().map(|b| (k as f32 * dt, b.vel)));
        }
        out
    }

    #[test]
    fn the_pistol_empties_its_clip_in_a_burst_then_waits_its_cooldown() {
        let mut h = with("pistol", [40.0, 0.0]);
        h.me_mut().kit.weapons[0].level = 8;
        h.me_mut().kit.weapons[0].cd = 0.0;
        let a = h.me().kit.weapons[0];
        let (n, gap, cooldown) = (
            h.stat(a, Stat::Count) as usize,
            h.stat(a, Stat::Gap),
            h.stat(a, Stat::Cooldown),
        );
        let t: Vec<f32> = shots(&mut h, (n - 1) as f32 * gap + cooldown + 0.02)
            .iter()
            .map(|s| s.0)
            .collect();
        assert_eq!(t.len(), n + 1, "one burst of {n}, then the next: {t:?}");
        assert!(
            t.windows(2)
                .take(n - 1)
                .all(|w| (w[1] - w[0] - gap).abs() < 0.01),
            "{gap}s apart: {t:?}"
        );
        assert!(
            (t[n] - t[n - 1] - cooldown).abs() < 0.01,
            "then the cooldown: {t:?}"
        );
    }

    #[test]
    fn each_shot_of_a_burst_aims_again_so_turning_mid_burst_moves_the_next() {
        let mut h = with("pistol", [100.0, 0.0]);
        h.zombies.push(Zombie::new(
            ZKind::named("big"),
            [h.me().pos[0] - 100.0, h.me().pos[1]],
            500.0,
            1.0,
            0.0,
        ));
        h.me_mut().kit.weapons[0].level = 8;
        h.me_mut().kit.weapons[0].cd = 0.0;
        let first = shots(&mut h, 0.01);
        assert!(
            first.len() == 1 && first[0].1[0] > 0.0,
            "the first shot goes ahead: {first:?}"
        );
        h.me_mut().aim = [-1.0, 0.0];
        let next = shots(&mut h, 0.1);
        assert!(
            !next.is_empty() && next.iter().all(|s| s.1[0] < 0.0 && s.1[1].abs() < 1e-3),
            "the next go where the player now looks, straight: {next:?}"
        );
    }

    /// A level-8 pistol on a quiet farm with `n` zombies spread evenly all the way round it, each with a clear shot.
    fn ringed(n: usize) -> (Harvest, Vec<[f32; 2]>) {
        placed((0..n).map(|k| k as f32 * TAU / n as f32))
    }

    /// As `ringed`, the zombies spread across the view ahead.
    fn fanned(n: usize) -> (Harvest, Vec<[f32; 2]>) {
        let half = crate::tuning::tuning().view_half * 0.8;
        placed((0..n).map(|k| (2.0 * k as f32 / (n - 1) as f32 - 1.0) * half))
    }

    /// A level-8 pistol facing east, with a zombie 90 pixels or a little more away along each angle.
    fn placed(angles: impl Iterator<Item = f32>) -> (Harvest, Vec<[f32; 2]>) {
        let mut h = with("pistol", [100.0, 0.0]);
        h.zombies.clear();
        h.me_mut().kit.weapons[0].level = 8;
        h.me_mut().kit.weapons[0].cd = 0.0;
        let ways: Vec<[f32; 2]> = angles.map(|a| [fm::cos(a), fm::sin(a)]).collect();
        let spot = |h: &Harvest, from: [f32; 2], way: [f32; 2]| {
            (0..12)
                .map(|r| 90.0 + r as f32 * 4.0)
                .map(|r| [from[0] + way[0] * r, from[1] + way[1] * r])
                .find(|&p| open(h, p) && super::super::clear_shot(&h.map, from, p))
        };
        // The first spot east of the spawn with room all round, wherever the farm's props fall.
        let start = h.me().pos;
        h.me_mut().pos = (0..60)
            .flat_map(|j: i32| {
                (0..40).map(move |i| {
                    [
                        start[0] + i as f32 * 16.0,
                        start[1] + ((j + 1) / 2 * if j % 2 == 0 { 1 } else { -1 }) as f32 * 16.0,
                    ]
                })
            })
            .find(|&p| open(&h, p) && ways.iter().all(|&w| spot(&h, p, w).is_some()))
            .expect("room all round");
        for (k, &way) in ways.iter().enumerate() {
            let at = spot(&h, h.me().pos, way).expect("room all round");
            let mut z = Zombie::new(ZKind::named("big"), at, 500.0, 1.0, 0.0);
            z.id = k as u32 + 1;
            h.zombies.push(z);
        }
        (h, ways)
    }

    /// Which of `ways` each shot flew along.
    fn aimed_at(shots: &[(f32, [f32; 2])], ways: &[[f32; 2]]) -> Vec<usize> {
        shots
            .iter()
            .map(|(_, v)| {
                (0..ways.len())
                    .max_by(|&a, &b| {
                        (ways[a][0] * v[0] + ways[a][1] * v[1])
                            .total_cmp(&(ways[b][0] * v[0] + ways[b][1] * v[1]))
                    })
                    .unwrap()
            })
            .collect()
    }

    #[test]
    fn a_level_eight_burst_shoots_a_different_zombie_in_view_with_each_shot() {
        let (h, _) = ringed(1);
        let n = h.stat(h.me().kit.weapons[0], Stat::Count) as usize;
        assert!(n >= 3, "a burst of several");
        let (mut h, ways) = fanned(n);
        let gap = h.stat(h.me().kit.weapons[0], Stat::Gap);
        let fired = shots(&mut h, (n - 1) as f32 * gap + 0.02);
        let mut hit = aimed_at(&fired, &ways);
        assert_eq!(hit.len(), n);
        assert!(
            fired[n - 1].0 - fired[0].0 < 0.3,
            "fast enough to read as one draw: {fired:?}"
        );
        hit.sort();
        assert_eq!(
            hit,
            (0..n).collect::<Vec<_>>(),
            "a different zombie each shot, across the view"
        );
    }

    #[test]
    fn a_burst_shoots_a_zombie_again_only_once_every_one_in_range_has_been_shot() {
        let (mut h, ways) = fanned(3);
        let a = h.me().kit.weapons[0];
        let (n, gap) = (h.stat(a, Stat::Count) as usize, h.stat(a, Stat::Gap));
        assert!(n > 3, "more shots than zombies");
        let fired = shots(&mut h, (n - 1) as f32 * gap + 0.02);
        let hit = aimed_at(&fired, &ways);
        assert_eq!(hit.len(), n, "every shot still fires");
        let mut first: Vec<usize> = hit[..3].to_vec();
        first.sort();
        assert_eq!(
            first,
            [0, 1, 2],
            "each of the three before any again: {hit:?}"
        );
    }

    /// Where each of a burst's later shots would go with `outside`, from a burst's first shot straight ahead.
    fn follow_ups(h: &mut Harvest, outside: Option<f32>) -> Vec<Option<[f32; 2]>> {
        let mut a = h.me().kit.weapons[0];
        let range = h.stat(a, Stat::Range);
        assert_eq!(
            h.next_target_reaching(a, range, outside),
            None,
            "the first shot aims as usual"
        );
        let first = h
            .nearest_in(range, Some((h.me().aim, h.ahead_half())))
            .unwrap();
        h.mark_shot(a, first);
        (1..h.stat(a, Stat::Count) as u32)
            .map(|k| {
                a.burst = k;
                let next = h.next_target_reaching(a, range, outside).flatten();
                if let Some(d) = next {
                    h.mark_shot(a, d);
                }
                next
            })
            .collect()
    }

    #[test]
    fn a_bursts_outside_reach_keeps_its_later_shots_in_view_and_left_out_reaches_all_round() {
        assert_eq!(
            book().defs[book().index("pistol").unwrap()].outside,
            Some(0.0),
            "the pistol keeps its later shots in view"
        );
        let (mut h, ways) = ringed(8);
        let (aim, half) = (h.me().aim, h.ahead_half());
        let all = follow_ups(&mut h, None);
        assert!(all.iter().all(Option::is_some), "{all:?}");
        assert!(
            all.iter().flatten().any(|d| !in_cone(*d, aim, half)),
            "left out, the later shots go all the way round: {all:?}"
        );
        let mut hit = aimed_at(
            &all.iter().map(|d| (0.0, d.unwrap())).collect::<Vec<_>>(),
            &ways,
        );
        hit.sort();
        hit.dedup();
        assert_eq!(hit.len(), all.len(), "a different zombie each: {all:?}");
        for outside in [0.0, 40.0] {
            let (mut h, _) = ringed(8);
            let (aim, half) = (h.me().aim, h.ahead_half());
            let near = follow_ups(&mut h, Some(outside));
            assert!(
                near.iter().flatten().all(|d| in_cone(*d, aim, half)),
                "outside {outside}: only in view {near:?}"
            );
            assert!(
                near.iter().all(Option::is_some),
                "outside {outside}: it keeps shooting what's in view"
            );
        }
    }

    #[test]
    fn the_pistol_at_level_one_fires_one_shot_each_cooldown_as_before() {
        let mut h = with("pistol", [40.0, 0.0]);
        h.me_mut().kit.weapons[0].cd = 0.0;
        let a = h.me().kit.weapons[0];
        assert_eq!(
            (
                h.stat(a, Stat::Count),
                h.stat(a, Stat::Cooldown),
                h.stat(a, Stat::Damage)
            ),
            (1.0, 0.6, 12.0)
        );
        let t: Vec<f32> = shots(&mut h, 1.3).iter().map(|s| s.0).collect();
        assert_eq!(t.len(), 3, "{t:?}");
        assert!(
            (t[1] - t[0] - 0.6).abs() < 0.01 && (t[2] - t[1] - 0.6).abs() < 0.01,
            "{t:?}"
        );
    }

    #[test]
    fn a_fan_ring_or_spray_still_fires_its_count_at_once() {
        for pattern in [Pattern::Fan, Pattern::Ring, Pattern::Spray] {
            assert_eq!(burst(pattern, 5.0, 0.1, 1.0), None, "{pattern:?}");
        }
        assert_eq!(burst(Pattern::Burst, 6.0, 0.07, 1.0), Some((6, 0.07)));
        assert_eq!(
            burst(Pattern::Burst, 1e9, 1e9, 1.0),
            Some((MAX_BURST, MAX_GAP)),
            "a mod's burst is bounded"
        );
        assert_eq!(burst(Pattern::Burst, -3.0, -1.0, 1.0), Some((1, 0.0)));
        assert_eq!(
            burst(Pattern::Burst, 3.0, 0.1, 0.5),
            Some((3, 0.05)),
            "quick hands shortens the gap too"
        );
    }

    #[test]
    fn ahead_weapons_hold_fire_at_what_is_behind() {
        for id in ["shotgun", "rifle", "pitchfork", "burner"] {
            let mut h = with(id, [-20.0, 0.0]);
            assert_eq!(hurt_after(&mut h, 3.0), 0.0, "{id}");
        }
        let mut h = with("holster", [20.0, 0.0]);
        assert_eq!(
            hurt_after(&mut h, 3.0),
            0.0,
            "the holster only fires behind"
        );
    }

    #[test]
    fn holding_x_turns_aimed_weapons_on_a_barrel_in_view() {
        for id in ["pistol", "shotgun", "rifle"] {
            let mut h = with(id, [30.0, 0.0]);
            h.barrels.clear();
            h.barrels.push(super::super::Barrel {
                pos: [h.me().pos[0] + 60.0, h.me().pos[1] - 40.0],
                hp: 1.0,
                flash: 0.0,
                by: ME,
            });
            let toward = |h: &Harvest| h.bullets.last().map(|b| b.vel[1] < -1.0).unwrap();
            h.me_mut().kit.weapons[0].cd = 0.0;
            h.fire(1.0 / 60.0, &mut Vec::new());
            assert!(!toward(&h), "{id}: without X it shoots the zombie");
            h.targeting = true;
            h.bullets.clear();
            h.me_mut().kit.weapons[0].cd = 0.0;
            h.fire(1.0 / 60.0, &mut Vec::new());
            assert!(toward(&h), "{id}: with X it goes for the barrel");
            h.barrels[0].pos = [h.me().pos[0] - 60.0, h.me().pos[1]];
            assert!(h.barrel_in_view(200.0).is_none(), "not one behind");
        }
    }

    #[test]
    fn the_pistol_shoots_only_what_is_ahead() {
        let mut h = with("pistol", [120.0, 0.0]);
        h.zombies.push(Zombie::new(
            ZKind::named("big"),
            [h.me().pos[0] - 90.0, h.me().pos[1]],
            500.0,
            1.0,
            0.0,
        ));
        h.me_mut().kit.weapons[0].cd = 0.0;
        h.fire(1.0 / 60.0, &mut Vec::new());
        assert!(
            h.bullets[0].vel[0] > 0.0,
            "it shot ahead, not at the closer one behind"
        );
        h.zombies.remove(0);
        for behind in [90.0, 12.0] {
            h.bullets.clear();
            h.zombies[0].pos = [h.me().pos[0] - behind, h.me().pos[1]];
            h.me_mut().kit.weapons[0].cd = 0.0;
            h.fire(1.0 / 60.0, &mut Vec::new());
            assert!(h.bullets.is_empty(), "never back, even {behind} away");
        }
    }

    #[test]
    fn passives_add_up_and_scale_weapons() {
        let mut h = with("knife", [10.0, 0.0]);
        let knife = h.me().kit.weapons[0];
        let before = h.stat(knife, Stat::Damage);
        armed(&mut h, "hollow_points", 2);
        assert!((h.stat(knife, Stat::Damage) - before * 1.2).abs() < 1e-3);
        armed(&mut h, "canned_peaches", 1);
        assert_eq!(h.me().kit.max_hp(), 120.0);
    }

    #[test]
    fn slots_and_top_levels_limit_the_cards() {
        let b = book();
        let mut h = Harvest::new(1).with_progress(super::super::Progress {
            everything: true,
            ..Default::default()
        });
        h.me_mut().kit.weapons.clear();
        for d in b
            .defs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.kind == Kind::Weapon)
            .map(|(i, _)| i)
            .take(b.weapon_slots)
        {
            h.me_mut().kit.raise(d, 1);
        }
        assert_eq!(h.me().kit.weapons.len(), b.weapon_slots);
        for _ in 0..50 {
            for c in h.roll_choices(&[]) {
                let d = &b.defs[c.up];
                assert!(
                    d.kind != Kind::Weapon || h.me().kit.level(c.up) > 0,
                    "{} offered with no weapon slot free",
                    d.id
                );
            }
        }
        let pistol = b.index("pistol").unwrap();
        h.me_mut().kit.raise(pistol, 99);
        assert_eq!(h.me().kit.level(pistol), b.defs[pistol].max);
        assert!(!h.me().kit.offerable(pistol));
    }

    #[test]
    fn a_rare_card_one_below_the_top_breaks_one_past_it() {
        let b = book();
        let pistol = b.index("pistol").unwrap();
        let d = &b.defs[pistol];
        let mut h = Harvest::new(1);
        let held = h.me().kit.level(pistol);
        h.me_mut().kit.raise(pistol, d.max - 2 - held);
        assert_eq!(
            h.me().kit.raised(pistol, 2),
            d.max,
            "two below the top, a rare card stops at it"
        );
        h.me_mut().kit.raise(pistol, 1);
        assert_eq!(
            h.me().kit.raised(pistol, 1),
            d.max,
            "a plain card stops at the top"
        );
        assert_eq!(h.me_mut().kit.raise(pistol, 2), (d.max - 1, d.max + 1));
        assert!(!h.me().kit.offerable(pistol));
        let (top, past) = (|s| d.at(s, d.max), |s| d.at(s, d.max + 1));
        assert!(
            past(Stat::Count) > top(Stat::Count)
                && past(Stat::Damage) > top(Stat::Damage)
                && past(Stat::Cooldown) < top(Stat::Cooldown)
        );
    }

    #[test]
    fn a_level_breaker_marks_the_run_for_the_breaker_unlocks() {
        let b = book();
        let pistol = b.index("pistol").unwrap();
        let mut h = Harvest::new(1);
        let held = h.me().kit.level(pistol);
        h.me_mut().kit.raise(pistol, b.defs[pistol].max - 1 - held);
        assert!(!h.finish(false).broke);
        h.pick(super::super::Choice {
            up: pistol,
            rare: true,
            found: false,
        });
        let run = h.finish(true);
        assert!(run.broke && run.won);
        assert_eq!((h.progress.breakers, h.progress.breaker_dawns), (1, 1));
    }

    #[test]
    fn the_maul_cracks_the_ground_in_a_line_and_knocks_what_stands_on_it_aside() {
        let mut h = with("maul", [20.0, 3.0]);
        h.zombies.push(Zombie::new(
            ZKind::named("big"),
            [h.me().pos[0] - 20.0, h.me().pos[1]],
            500.0,
            1.0,
            0.0,
        ));
        let a = h.me().kit.weapons[0];
        let hp = [h.zombies[0].hp, h.zombies[1].hp];
        assert!(h.maul(a, &mut Vec::new()));
        assert!(h.zombies[0].hp < hp[0], "the zombie on the crack is hurt");
        assert_eq!(h.zombies[1].hp, hp[1], "the one behind is not");
        assert!(
            h.zombies[0].push[1] > 0.0 && h.zombies[0].push[0].abs() < 1e-3,
            "it is knocked aside, off the crack: {:?}",
            h.zombies[0].push
        );
        assert!(h.fx.len() >= 3, "the crack runs along the ground");
    }

    #[test]
    fn past_its_top_the_maul_ends_each_crack_in_a_ring() {
        let b = book();
        let maul = b.index("maul").unwrap();
        let d = &b.defs[maul];
        let mut h = with("maul", [20.0, 0.0]);
        let held = h.me().kit.level(maul);
        h.me_mut().kit.raise(maul, d.max - 1 - held);
        let range = d.at(Stat::Range, d.max) * h.me().kit.mods.reach;
        h.zombies.push(Zombie::new(
            ZKind::named("big"),
            [h.me().pos[0] + range + 4.0, h.me().pos[1] + 9.0],
            500.0,
            1.0,
            0.0,
        ));
        let past_end = h.zombies[1].hp;
        assert!(h.maul(h.me().kit.weapons[0], &mut Vec::new()));
        assert_eq!(
            h.zombies[1].hp, past_end,
            "at the top, nothing past the crack's end is hurt"
        );
        h.me_mut().kit.raise(maul, 2);
        assert!(h.me().kit.weapons[0].level > d.max);
        assert!(h.maul(h.me().kit.weapons[0], &mut Vec::new()));
        assert!(
            h.zombies[1].hp < past_end,
            "past the top, the ring at the end catches it"
        );
    }

    #[test]
    fn a_drone_flies_out_to_a_zombie_hovers_off_it_and_fires_bursts() {
        let t = crate::tuning::tuning();
        let mut h = with("drone", [100.0, 0.0]);
        h.barrels.clear();
        let hurt = hurt_after(&mut h, 6.0);
        assert!(hurt > 0.0, "its rounds hit");
        let d = &h.me().drones[0];
        let off = len(sub(d.pos, h.zombies[0].pos));
        assert!(
            (off - t.drone_hold).abs() < 8.0,
            "it hovers its hold off the zombie, {off}"
        );
        assert!(d.lift() > 8.0, "in the air");
        let rows = h.juice.tally.rows(ME);
        assert_eq!(rows[0].by, book().index("drone"));
    }

    #[test]
    fn a_sound_every_three_rounds_plays_on_the_first_of_each_three() {
        let mut heard = 0;
        let played: Vec<bool> = [1, 1, 1, 1, 2, 2, 0, 3]
            .iter()
            .map(|&r| due(3, &mut heard, r))
            .collect();
        assert_eq!(played, [true, false, false, true, false, true, false, true]);
        let mut heard = 0;
        assert!(
            (0..5).all(|_| due(1, &mut heard, 1)),
            "every round when it is 1"
        );
    }

    #[test]
    fn the_rifle_works_its_bolt_a_beat_after_each_shot() {
        let mut h = with("rifle", [60.0, 0.0]);
        h.me_mut().kit.weapons[0].cd = 0.0;
        let def = &book().defs[h.me().kit.weapons[0].def];
        let (Some(Sound::Group(rifle)), Some(Sound::Group(bolt))) = (def.sound, def.sound_after)
        else {
            panic!("the rifle names its groups")
        };
        let mut heard = Vec::new();
        for k in 0..60 {
            let mut sounds = Vec::new();
            h.fire(1.0 / 60.0, &mut sounds);
            heard.extend(sounds.into_iter().map(|s| (k, s)));
        }
        assert_eq!(
            heard.iter().map(|h| h.1).collect::<Vec<_>>(),
            [Sfx::group(rifle, Sfx::Blast), Sfx::quiet_group(bolt)],
            "the shot, then the bolt"
        );
        assert!(
            ((heard[1].0 - heard[0].0) as f32 / 60.0 - def.sound_delay).abs() < 0.03,
            "{heard:?}"
        );
    }

    #[test]
    fn an_arcing_shot_flies_over_what_it_passes_and_comes_down_on_its_target() {
        let mut h = with("bottle_rockets", [120.0, 0.0]);
        let target = h.zombies[0].pos;
        let mut under = Zombie::new(
            ZKind::named("big"),
            [h.me().pos[0] + 50.0, target[1]],
            500.0,
            1.0,
            0.0,
        );
        under.rise = 1.0;
        h.zombies.push(under);
        h.me_mut().kit.weapons[0].cd = 0.0;
        h.fire(1.0 / 60.0, &mut Vec::new());
        let b = h.bullets.pop().expect("a rocket");
        let [peak, flight] = b.steer.arc;
        assert!(peak > 0.0 && flight > 0.0, "it arcs");
        assert!(
            (b.climb(flight / 2.0) - peak).abs() < 0.5 && b.climb(flight) < 0.5,
            "up to its peak halfway, down at the end"
        );
        h.bullets = vec![b];
        for _ in 0..(flight * 0.5 * 60.0) as usize {
            h.move_bullets(1.0 / 60.0, &mut Vec::new());
        }
        assert_eq!(
            h.zombies[1].hp, 500.0,
            "the zombie it passed over is untouched"
        );
    }

    #[test]
    fn a_bigger_patch_lays_more_rings_of_tacks_so_none_of_it_is_bare() {
        for radius in [26.0, 40.0, 60.0, 90.0] {
            let spots: Vec<[f32; 2]> = tack_spots([0.0; 2], radius).collect();
            assert!(
                spots.iter().all(|s| len(*s) <= radius),
                "{radius}: every tack inside the patch"
            );
            for k in 0..64 {
                let a = k as f32 / 64.0 * TAU;
                for out in [radius * 0.3, radius * 0.6, radius * 0.9] {
                    let p = [fm::cos(a) * out, fm::sin(a) * out];
                    let near = spots
                        .iter()
                        .map(|s| len(sub(*s, p)))
                        .fold(f32::MAX, f32::min);
                    assert!(
                        near < 16.0,
                        "{radius}: {p:?} is {near} px from the nearest tack"
                    );
                }
            }
        }
    }

    #[test]
    fn a_weapons_own_hit_sound_plays_in_place_of_the_thud() {
        let mut h = with("varmint_rifle", [60.0, 0.0]);
        h.me_mut().kit.weapons[0].cd = 0.0;
        let Some(hit) = hit_sound(h.me().kit.weapons[0].def) else {
            panic!("the varmint rifle names its hit")
        };
        let mut heard = Vec::new();
        for _ in 0..60 {
            h.fire(1.0 / 60.0, &mut heard);
            h.move_bullets(1.0 / 60.0, &mut heard);
        }
        assert!(heard.contains(&hit), "{heard:?}");
        assert!(
            !heard.iter().any(|s| matches!(s, Sfx::Thud(_))),
            "no thud: {heard:?}"
        );
    }

    #[test]
    fn a_drone_plays_its_own_sound_group() {
        let mut h = with("drone", [100.0, 0.0]);
        h.barrels.clear();
        let Some(Sound::Group(drone)) = book().defs[h.me().kit.weapons[0].def].sound else {
            panic!("the drone names its group")
        };
        let mut sounds = Vec::new();
        for _ in 0..360 {
            h.fire(1.0 / 60.0, &mut sounds);
        }
        assert!(sounds.contains(&Sfx::group(drone, Sfx::Shot)), "{sounds:?}");
    }

    #[test]
    fn a_drone_holds_fire_out_of_reach_and_drifts_near_the_player_with_nothing_to_shoot() {
        let mut h = with("drone", [400.0, 0.0]);
        let hurt = hurt_after(&mut h, 4.0);
        assert_eq!(hurt, 0.0, "a zombie past its range is left alone");
        assert!(
            len(sub(h.me().drones[0].pos, h.me().pos)) < 50.0,
            "it stays by the player"
        );
        assert!(h.bullets.is_empty());
    }

    #[test]
    fn a_filler_with_a_passive_stat_stacks_each_time_it_is_taken() {
        let b = book();
        let spare = b.index("pocket_change").unwrap();
        let mut h = Harvest::new(1);
        h.me_mut().kit.passives.clear();
        h.me_mut().kit.raise(spare, 1);
        h.me_mut().kit.raise(spare, 1);
        assert!(
            (h.me().kit.mods.damage - 1.03 * 1.03).abs() < 1e-5,
            "{}",
            h.me().kit.mods.damage
        );
        assert!(
            !h.me().kit.offerable(spare),
            "a filler still only comes up when nothing else can"
        );
    }

    #[test]
    fn with_everything_taken_the_cards_offer_fillers() {
        let b = book();
        let mut h = Harvest::new(1);
        h.me_mut().kit.weapons.clear();
        h.me_mut().kit.passives.clear();
        for (i, d) in b.defs.iter().enumerate().filter(|(_, d)| {
            d.unlock == super::super::powerups::Unlock::Start && d.kind != Kind::Filler
        }) {
            h.me_mut().kit.raise(i, d.max);
        }
        let choices = h.roll_choices(&[]);
        assert!(choices.iter().all(|c| b.defs[c.up].kind == Kind::Filler));
        h.me_mut().hp = 10.0;
        let snack = choices
            .iter()
            .position(|c| b.defs[c.up].id == "snack")
            .unwrap();
        h.phase = Phase::LevelUp {
            choices,
            selected: snack,
            t: 1.0,
            picked: None,
        };
        h.update(
            &Input {
                pressed: Buttons::X,
                ..Default::default()
            },
            0.016,
            &mut Vec::new(),
        );
        assert!(h.me().hp > 10.0);
        let _ = Choice {
            up: 0,
            rare: false,
            found: false,
        };
    }

    #[test]
    fn locked_powerups_stay_off_the_cards() {
        let b = book();
        let mut h = Harvest::new(1);
        for _ in 0..100 {
            for c in h.roll_choices(&[]) {
                assert_eq!(
                    b.defs[c.up].unlock,
                    super::super::powerups::Unlock::Start,
                    "{}",
                    b.defs[c.up].id
                );
            }
        }
    }

    #[test]
    fn fuel_drums_bring_a_blown_barrel_back() {
        let mut h = Harvest::new(6);
        armed(&mut h, "fuel_drums", 1);
        let spot = h.barrels[0].pos;
        let c = h.barrels.swap_remove(0).center();
        h.map.open(c[0], c[1]);
        h.zombies.clear();
        h.me_mut().pos = [spot[0] + 200.0, spot[1]];
        let others: Vec<[f32; 2]> = h.barrels.iter().map(|b| b.pos).collect();
        h.barrel_spots.retain(|p| !others.contains(p));
        h.restock(h.me().kit.mods.drums + 0.1);
        assert!(h.barrels.iter().any(|b| b.pos == spot));
        assert!(h.map.solid_at(c[0], c[1]));
    }

    #[test]
    fn a_scarecrow_draws_zombies_then_bursts() {
        let mut h = with("scarecrow", [-40.0, 0.0]);
        h.me_mut().kit.weapons[0].cd = 0.0;
        h.fire(0.016, &mut Vec::new());
        assert_eq!(h.decoys.len(), 1);
        let decoy = h.decoys[0].pos;
        let z = h.zombies[0].pos;
        let before = len(sub(z, decoy));
        h.move_zombies(0.2, &mut Vec::new());
        assert!(len(sub(h.zombies[0].pos, decoy)) < before);
        let life = h.decoys[0].life;
        h.decoys(life, &mut Vec::new());
        assert!(h.decoys.is_empty());
    }

    /// A farm with a mine of `blast` pixels and 50 damage planted behind the player and a zombie `off` from it.
    fn mined(blast: f32, trigger: f32, off: f32) -> Harvest {
        let mut h = with("stump_charge", [-40.0, 0.0]);
        let a = h.me().kit.weapons[0];
        assert!(h.plant(a, &mut Vec::new()));
        assert!((len(sub(h.mines[0].pos, h.me().pos)) - MINE_BACK).abs() < 0.1);
        let m = &mut h.mines[0];
        (m.life, m.trigger, m.blast, m.damage) = (5.0, trigger, blast, 50.0);
        h.zombies[0].pos = [m.pos[0] - off, m.pos[1]];
        h
    }

    fn mine_after(h: &mut Harvest, secs: f32) -> Vec<Sfx> {
        let mut sounds = Vec::new();
        for _ in 0..(secs * 60.0).round() as usize {
            h.mines(1.0 / 60.0, &mut sounds, &mut super::super::Flow::default());
        }
        sounds
    }

    #[test]
    fn a_mine_arms_then_blows_up_under_a_zombie_in_its_trigger_and_never_hurts_its_player() {
        let mut h = mined(30.0, 12.0, 6.0);
        let (hp, me) = (h.zombies[0].hp, h.me().hp);
        h.players[ME].pos = h.mines[0].pos;
        assert!(mine_after(&mut h, 0.5).is_empty() && h.mines.len() == 1);
        assert_eq!(h.zombies[0].hp, hp, "it is still arming");
        assert!(!mine_after(&mut h, 0.2).is_empty(), "it booms");
        assert!(h.mines.is_empty() && h.zombies[0].hp < hp);
        assert_eq!(h.me().hp, me, "the player stood on it");
        let def = book().index("stump_charge").unwrap();
        assert!(
            h.juice.tally.rows(ME).iter().any(|r| r.by == Some(def)),
            "its weapon gets the damage"
        );
    }

    #[test]
    fn only_a_living_risen_zombie_within_reach_sets_a_mine_off() {
        let mut h = mined(30.0, 12.0, 14.0);
        mine_after(&mut h, 1.0);
        assert_eq!(h.mines.len(), 1, "past the trigger");
        h.zombies[0].pos = h.mines[0].pos;
        h.zombies[0].rise = 0.5;
        mine_after(&mut h, 0.5);
        assert_eq!(h.mines.len(), 1, "still climbing out");
        (h.zombies[0].rise, h.zombies[0].hp) = (1.0, 0.0);
        mine_after(&mut h, 0.5);
        assert_eq!(h.mines.len(), 1, "dead");
        h.zombies[0].hp = 100.0;
        h.zombies[0].leader = true;
        mine_after(&mut h, 0.1);
        assert!(h.mines.is_empty(), "a player leading the dead sets it off");

        let mut h = mined(10.0, 40.0, 20.0);
        mine_after(&mut h, 1.0);
        assert_eq!(h.mines.len(), 1, "its blast would not reach");
        h.me_mut().kit.mods.blast = 3.0;
        let hp = h.zombies[0].hp;
        mine_after(&mut h, 0.1);
        assert!(
            h.mines.is_empty() && h.zombies[0].hp < hp - 50.0,
            "Bigger blast reaches further and hurts more"
        );
    }

    #[test]
    fn mines_keep_to_their_count_oldest_first_and_go_quietly_when_their_time_is_up() {
        let mut h = mined(30.0, 12.0, 100.0);
        let a = h.me().kit.weapons[0];
        let first = h.mines[0].pos;
        h.players[ME].pos[0] += 4.0;
        assert!(h.plant(a, &mut Vec::new()));
        assert_eq!(h.mines.len(), 1, "level 1 stands one");
        assert!(h.mines[0].pos != first, "the older one went");
        h.mines[0].life = 1.0;
        let hp = h.zombies[0].hp;
        h.zombies[0].pos = [h.mines[0].pos[0] - 100.0, h.mines[0].pos[1]];
        assert!(mine_after(&mut h, 1.1).is_empty(), "no boom");
        assert!(h.mines.is_empty());
        assert_eq!(h.zombies[0].hp, hp);
    }

    #[test]
    fn jumper_cables_drive_stakes_behind_and_arc_to_them_hurting_only_what_stands_on_the_line() {
        let mut h = with("jumper_cables", [-20.0, 0.0]);
        h.zombies.push(Zombie::new(
            ZKind::named("big"),
            [h.me().pos[0] - 12.0, h.me().pos[1] + 30.0],
            500.0,
            1.0,
            0.0,
        ));
        let off = h.zombies[1].hp;
        let hurt = hurt_after(&mut h, 1.0);
        assert_eq!(h.stakes.len(), 1);
        assert!(
            len(sub(h.stakes[0].pos, h.me().pos)) > 20.0,
            "the stake goes in past the zombie behind"
        );
        assert!(hurt > 0.0, "the arc hurt the zombie between");
        assert_eq!(h.zombies[1].hp, off, "nothing off the line");
        assert!(!h.bolts.is_empty(), "the arc draws as a bolt");
    }

    #[test]
    fn jumper_cables_keep_their_count_of_stakes_and_each_goes_when_its_life_is_up() {
        for (level, most) in [(1, 1), (4, 2)] {
            let mut h = with("jumper_cables", [-20.0, 0.0]);
            h.me_mut().kit.weapons[0].level = level;
            for _ in 0..4 {
                h.me_mut().kit.weapons[0].cd = 0.0;
                h.fire(0.016, &mut Vec::new());
                h.players[ME].pos[0] += 4.0;
            }
            assert_eq!(h.stakes.len(), most, "level {level}");
            let life = h.stakes[0].life;
            h.decoys(life, &mut Vec::new());
            assert!(h.stakes.is_empty());
        }
    }

    #[test]
    fn jumper_cables_arc_to_the_nearest_living_teammate_in_range_and_never_hurt_them() {
        let def = book().index("jumper_cables").unwrap();
        assert!(
            book().defs[def].teammate,
            "the jumper cables reach a teammate"
        );
        let range = book().defs[def].at(Stat::Range, 1);
        let between = |gap: f32, down: bool| {
            let mut h = Harvest::calm_on(3, &super::super::map::MapSource::new("Open", [60, 60]))
                .unwrap()
                .with_players(2);
            for player in &mut h.players {
                player.kit.weapons.clear();
            }
            h.players[ME].kit.raise(def, 1);
            h.players[ME].kit.weapons[0].cd = 100.0;
            let at = h.players[ME].pos;
            h.players[1].pos = [at[0] + gap, at[1]];
            if down {
                h.players[1].down = Some(0.0);
            }
            h.zombies.push(Zombie::new(
                ZKind::named("big"),
                [at[0] + gap / 2.0, at[1]],
                500.0,
                1.0,
                0.0,
            ));
            let mate = h.players[1].hp;
            let hurt = hurt_after(&mut h, 1.0);
            assert!(h.stakes.is_empty());
            assert_eq!(h.players[1].hp, mate, "no friendly fire");
            hurt
        };
        assert!(
            between(range * 0.8, false) > 0.0,
            "the arc to a teammate hurts the zombie between them"
        );
        assert_eq!(between(range * 1.3, false), 0.0, "out of range");
        assert_eq!(between(range * 0.8, true), 0.0, "a downed teammate");
    }

    #[test]
    fn each_player_can_keep_a_scarecrow_standing() {
        let mut h = with("scarecrow", [-40.0, 0.0]).with_players(2);
        let def = book().index("scarecrow").unwrap();
        h.players[1].kit.weapons.clear();
        h.players[1].kit.raise(def, 1);
        h.players[1].pos = h.players[ME].pos;
        h.players[1].aim = [0.0, 1.0];
        h.players[1].view_yaw = 0.0;
        for p in &mut h.players {
            p.kit.weapons[0].cd = 0.0;
        }
        h.fire(0.016, &mut Vec::new());
        assert_eq!(h.decoys.len(), 2);
        assert_ne!(h.decoys[0].owner, h.decoys[1].owner);
        for p in &mut h.players {
            p.kit.weapons[0].cd = 0.0;
        }
        h.fire(0.016, &mut Vec::new());
        assert_eq!(h.decoys.len(), 2);
        let z = h.zombies[0].pos;
        h.decoys[0].lure = 1000.0;
        h.decoys[1].lure = 1000.0;
        let near = h
            .decoys
            .iter()
            .map(|d| len(sub(d.pos, z)))
            .fold(f32::MAX, f32::min);
        h.move_zombies(0.2, &mut Vec::new());
        let after = h
            .decoys
            .iter()
            .map(|d| len(sub(d.pos, h.zombies[0].pos)))
            .fold(f32::MAX, f32::min);
        assert!(after < near);
    }

    #[test]
    fn once_the_player_is_down_dogs_and_drones_make_off() {
        let mut h = with("dog", [0.0, 0.0]);
        h.zombies.clear();
        armed(&mut h, "drone", 1);
        h.walk_dogs(1.0 / 60.0, &mut Vec::new());
        h.fly_drones(1.0 / 60.0, &mut Vec::new());
        let at = |h: &Harvest| {
            (
                len(sub(h.me().dogs[0].pos, h.me().pos)),
                len(sub(h.me().drones[0].pos, h.me().pos)),
            )
        };
        let before = at(&h);
        for _ in 0..60 * 3 {
            h.scatter(1.0 / 60.0);
        }
        let after = at(&h);
        assert!(
            after.0 > before.0 + 60.0 && after.1 > before.1 + 60.0,
            "{before:?} -> {after:?}"
        );
    }

    #[test]
    fn an_idle_dog_wanders_near_the_player_and_catches_up_when_left() {
        let mut h = with("dog", [0.0, 0.0]);
        h.zombies.clear();
        let mut spots = Vec::new();
        for k in 0..60 * 20 {
            h.walk_dogs(1.0 / 60.0, &mut Vec::new());
            let d = &h.me().dogs[0];
            assert!(
                len(sub(d.pos, h.me().pos)) < crate::tuning::tuning().dog_stray + 4.0,
                "it stays close"
            );
            if k % 60 == 0 {
                spots.push(d.pos);
            }
        }
        let roamed = spots
            .iter()
            .map(|a| spots.iter().map(|b| len(sub(*a, *b))).fold(0.0, f32::max))
            .fold(0.0, f32::max);
        assert!(
            roamed > 12.0,
            "it moved about while the player stood still, {roamed} px at most"
        );
        h.me_mut().pos[0] += 120.0;
        for _ in 0..60 * 3 {
            h.walk_dogs(1.0 / 60.0, &mut Vec::new());
        }
        assert!(
            len(sub(h.me().dogs[0].pos, h.me().pos)) < crate::tuning::tuning().dog_stray,
            "it ran to catch up"
        );
    }

    #[test]
    fn a_dog_runs_round_ground_that_blocks_and_leaves_what_is_across_it() {
        let mut h = with("dog", [60.0, 0.0]);
        let at = |x: f32, y: f32| [x * TILE, y * TILE];
        h.map.bar(|x, y| (20..23).contains(&x) && y != 25);
        h.map.home = at(5.5, 15.5);
        h.me_mut().pos = at(17.5, 15.5);
        h.walk_dogs(1.0 / 60.0, &mut Vec::new());
        h.me_mut().dogs[0].pos = at(19.0, 15.5);
        h.me_mut().dogs[0].leap = None;
        h.zombies[0].pos = at(24.0, 15.5);
        for _ in 0..60 {
            h.walk_dogs(1.0 / 60.0, &mut Vec::new());
            let d = &h.me().dogs[0];
            assert!(d.target.is_none() && !h.map.barred_at(d.pos));
        }
        h.zombies.clear();
        h.me_mut().pos = at(26.5, 15.5);
        for _ in 0..60 * 20 {
            h.walk_dogs(1.0 / 60.0, &mut Vec::new());
            assert!(!h.map.barred_at(h.me().dogs[0].pos), "it swam");
        }
        let d = h.me().dogs[0].pos;
        assert!(d[0] > 23.0 * TILE, "it got across by the bridge: {d:?}");
    }

    #[test]
    fn a_dog_pounces_on_a_zombie_within_leaping_reach_and_lands_to_bite() {
        let t = crate::tuning::tuning();
        let mut h = with("dog", [t.dog_leap - 6.0, 0.0]);
        let hp = h.zombies[0].hp;
        h.walk_dogs(1.0 / 60.0, &mut Vec::new());
        assert!(
            h.me().dogs[0].leap.is_some(),
            "its bite is ready, so it pounces at once"
        );
        let mut top = 0.0f32;
        while h.me().dogs[0].leap.is_some() {
            h.walk_dogs(1.0 / 60.0, &mut Vec::new());
            top = top.max(h.me().dogs[0].lift());
        }
        assert!(
            (top - t.dog_leap_height).abs() < 0.5,
            "it rises the pounce's height, {top}"
        );
        assert!(
            len(sub(h.me().dogs[0].pos, h.zombies[0].pos)) < t.dog_reach,
            "and lands within biting reach"
        );
        h.walk_dogs(1.0 / 60.0, &mut Vec::new());
        assert!(h.zombies[0].hp < hp, "then bites");
        let (cd, first) = (h.me().dogs[0].cd, h.zombies[0].hp);
        for _ in 0..(cd * 60.0) as usize + 2 {
            h.walk_dogs(1.0 / 60.0, &mut Vec::new());
            h.zombies[0].pos = h.me().dogs[0].pos;
        }
        assert!(
            h.me().dogs[0].leap.is_some() || h.zombies[0].hp < first,
            "right beside it, the next bite is a pounce too"
        );
    }

    #[test]
    fn a_dogs_killing_bite_is_ready_again_at_once_and_any_other_waits_its_cooldown() {
        let t = crate::tuning::tuning();
        assert!(
            book().defs[book().index("dog").unwrap()].kill_resets,
            "the farm dog chains its kills"
        );
        for (hp, ready) in [(1.0, true), (500.0, false)] {
            let mut h = with("dog", [t.dog_reach * 0.5, 0.0]);
            h.zombies[0].hp = hp;
            for _ in 0..120 {
                h.walk_dogs(1.0 / 60.0, &mut Vec::new());
                h.zombies[0].pos = [h.me().pos[0] + t.dog_reach * 0.5, h.me().pos[1]];
                if h.zombies[0].hp < hp {
                    break;
                }
            }
            assert!(h.zombies[0].hp < hp, "it bit");
            let d = &h.me().dogs[0];
            assert_eq!(
                (d.cd <= 0.0, d.target.is_none()),
                (ready, ready),
                "a bite on {hp} hp"
            );
        }
    }

    #[test]
    fn a_dog_brings_a_heart_past_the_magnet_back_to_its_own_player() {
        let card = &book().defs[book().index("dog").unwrap()];
        assert!(card.fetches, "the farm dog fetches");
        let mut h = Harvest::calm_on(3, &super::super::map::MapSource::new("Open", [60, 60]))
            .unwrap()
            .with_players(2);
        let def = book().index("dog").unwrap();
        h.players[1].kit.weapons.clear();
        h.players[1].kit.raise(def, 1);
        h.players[ME].pos = [h.players[1].pos[0], h.players[1].pos[1] + 300.0];
        let (magnet, at) = (
            h.players[1].kit.magnet(),
            [h.players[1].pos[0] + 60.0, h.players[1].pos[1]],
        );
        assert!(magnet < 60.0, "the heart lies past the magnet, {magnet}");
        h.drops.push(Drop {
            kind: DropKind::Money(1),
            pos: at,
            z: 0.0,
            vz: 0.0,
            vel: [0.0; 2],
            age: 0.0,
            pulled: None,
            to: ME,
            dog: None,
            hearts: 1,
        });
        let mut sounds = Vec::new();
        let mut carried = false;
        for _ in 0..60 * 6 {
            h.actor = 1;
            h.walk_dogs(1.0 / 60.0, &mut sounds);
            h.actor = ME;
            h.collect(1.0 / 60.0, &mut sounds);
            carried |= h
                .drops
                .first()
                .is_some_and(|d| d.dog.is_some_and(|f| f.carried) && len(sub(d.pos, at)) > 4.0);
            if h.drops.is_empty() {
                break;
            }
        }
        assert!(carried, "the dog carried it");
        assert!(h.drops.is_empty(), "it was delivered");
        assert_eq!(
            (
                h.juice.tally.book(1).hearts,
                h.juice.tally.book(ME).hearts,
                h.players[1].dogs[0].fetched
            ),
            (1, 0, 1),
            "to the dog's own player"
        );
    }

    #[test]
    fn a_dog_runs_into_a_horde_past_its_leash_but_not_at_a_lone_zombie_and_comes_back() {
        let t = crate::tuning::tuning();
        let card = &book().defs[book().index("dog").unwrap()];
        let out = (card.charge + card.at(Stat::Range, 1)) / 2.0;
        assert!(
            card.charge > card.at(Stat::Range, 1),
            "the farm dog charges past its leash"
        );
        let run = |h: &mut Harvest, secs: f32| {
            let home: Vec<[f32; 2]> = h.zombies.iter().map(|z| z.pos).collect();
            let mut far = 0.0f32;
            for _ in 0..(secs * 60.0) as usize {
                h.walk_dogs(1.0 / 60.0, &mut Vec::new());
                h.zombies
                    .iter_mut()
                    .zip(&home)
                    .for_each(|(z, p)| z.pos = *p);
                far = far.max(len(sub(h.me().dogs[0].pos, h.me().pos)));
            }
            far
        };
        let mut lone = with("dog", [out, 0.0]);
        run(&mut lone, 4.0);
        assert_eq!(
            lone.zombies[0].hp, 500.0,
            "a lone zombie past the leash is left alone"
        );
        let mut h = with("dog", [out, 0.0]);
        let c = h.zombies[0].pos;
        for k in 0..t.dog_horde as usize {
            let a = k as f32 * TAU / t.dog_horde;
            h.zombies.push(Zombie::new(
                ZKind::named("big"),
                [c[0] + fm::cos(a) * 8.0, c[1] + fm::sin(a) * 8.0],
                500.0,
                1.0,
                0.0,
            ));
        }
        let far = run(&mut h, 4.0);
        assert!(
            far > card.at(Stat::Range, 1),
            "it ran past its leash, {far}"
        );
        assert!(
            h.zombies.iter().any(|z| z.hp < 500.0),
            "and bit into the horde"
        );
        h.zombies.clear();
        run(&mut h, 4.0);
        assert!(
            len(sub(h.me().dogs[0].pos, h.me().pos)) < t.dog_stray,
            "then came back"
        );
    }

    #[test]
    fn a_pounce_follows_a_zombie_that_walks_on_and_still_bites() {
        let t = crate::tuning::tuning();
        let mut h = with("dog", [t.dog_leap - 4.0, 0.0]);
        let hp = h.zombies[0].hp;
        h.walk_dogs(1.0 / 60.0, &mut Vec::new());
        assert!(h.me().dogs[0].leap.is_some(), "it pounces");
        while h.me().dogs[0].leap.is_some() {
            h.zombies[0].pos[0] += 32.0 / 60.0;
            h.zombies[0].pos[1] += 12.0 / 60.0;
            h.walk_dogs(1.0 / 60.0, &mut Vec::new());
        }
        assert!(
            h.zombies[0].hp < hp,
            "it lands on the zombie where it has walked to, and bites"
        );
    }

    #[test]
    fn a_met_unlock_turns_up_as_a_find_only_with_room_and_stays_once_taken() {
        let b = book();
        let scythe = b.index("scythe").unwrap();
        let mut h = Harvest::new(1).with_progress(super::super::Progress {
            kills: 100,
            ..Default::default()
        });
        let mut seen = 0;
        for _ in 0..200 {
            for c in h.roll_choices(&[]).iter().filter(|c| c.found) {
                assert_eq!(c.up, scythe, "only what has met its unlock");
                seen += 1;
            }
        }
        assert!(seen > 10, "it turns up now and then, {seen} times in 200");
        let full = h.me().kit.weapons.len();
        for id in ["rifle", "lantern", "burner", "pitchfork", "crows", "zapper"]
            .iter()
            .take(b.weapon_slots - full)
        {
            armed(&mut h, id, 1);
        }
        assert!(
            (0..200).all(|_| h.roll_choices(&[]).iter().all(|c| !c.found)),
            "no free weapon slot, no weapon find"
        );
        h.me_mut().kit.weapons.pop();
        let choices = loop {
            let c = h.roll_choices(&[]);
            if c.iter().any(|c| c.found) {
                break c;
            }
        };
        let at = choices.iter().position(|c| c.found).unwrap();
        h.phase = Phase::LevelUp {
            choices,
            selected: at,
            t: 1.0,
            picked: None,
        };
        let flow = h.update(
            &Input {
                pressed: Buttons::X,
                ..Default::default()
            },
            0.016,
            &mut Vec::new(),
        );
        assert_eq!(flow.found, 1 << scythe, "the game keeps it right away");
        assert!(h.progress.owns(scythe) && h.me().kit.level(scythe) == 1);
        assert!(
            (0..50).all(|_| h.roll_choices(&[]).iter().all(|c| !c.found)),
            "nothing else is waiting"
        );
    }

    #[test]
    fn a_run_finds_two_powerups_at_most() {
        let b = book();
        let mut h = Harvest::new(3).with_progress(super::super::Progress {
            kills: 9999,
            best: 9999,
            best_level: 99,
            nights: 99,
            dawns: 99,
            ..Default::default()
        });
        h.t = 900.0;
        h.newly = vec![b.index("scythe").unwrap(); b.finds];
        for _ in 0..100 {
            h.chest = true;
            assert!(
                h.roll_choices(&[]).iter().all(|c| !c.found),
                "not even from a chest"
            );
        }
        h.newly.pop();
        h.chest = true;
        assert!(h.roll_choices(&[]).iter().any(|c| c.found));
    }

    #[test]
    fn a_chest_always_holds_a_find_when_one_is_waiting() {
        let mut h = Harvest::new(2).with_progress(super::super::Progress {
            kills: 100,
            ..Default::default()
        });
        for _ in 0..20 {
            h.chest = true;
            assert!(h.roll_choices(&[]).iter().any(|c| c.found));
        }
        let mut h = Harvest::new(2);
        h.chest = true;
        assert!(
            h.roll_choices(&[]).iter().all(|c| !c.found),
            "with nothing waiting it's a plain level-up"
        );
    }
    #[test]
    fn a_soaked_zombie_burns_hotter_and_longer_and_never_compounds() {
        let mut z = Zombie::new(ZKind::named("big"), [0.0; 2], 500.0, 1.0, 0.0);
        z.soak = 3.0;
        z.soak_k = 2.0;
        ignite(&mut z, 10.0, 2.0, 1, Some(7));
        assert_eq!((z.burn_dps, z.burn), (20.0, 4.0));
        ignite(&mut z, 10.0, 2.0, 1, Some(7));
        assert_eq!(
            (z.burn_dps, z.burn),
            (20.0, 4.0),
            "lighting it again keeps the same fire"
        );
        assert_eq!(
            (z.burn_owner, z.burn_by),
            (1, Some(7)),
            "the burn is the lighter's"
        );
        let mut dry = Zombie::new(ZKind::named("big"), [0.0; 2], 500.0, 1.0, 0.0);
        ignite(&mut dry, 10.0, 2.0, 1, Some(7));
        assert_eq!((dry.burn_dps, dry.burn), (10.0, 2.0));
    }

    #[test]
    fn the_kerosene_sprayer_soaks_what_is_ahead_and_it_dries_off() {
        let mut h = with("kerosene", [20.0, 0.0]);
        let mut sounds = Vec::new();
        for _ in 0..60 {
            h.fire(1.0 / 60.0, &mut sounds);
        }
        let def = &book().defs[book().index("kerosene").unwrap()];
        let z = &h.zombies[0];
        assert_eq!(
            (z.soak, z.soak_k),
            (def.at(Stat::Soak, 1), def.at(Stat::SoakBurn, 1))
        );
        assert!(z.burn <= 0.0, "the spray never lights it");
        h.me_mut().kit.weapons.clear();
        for _ in 0..(def.at(Stat::Soak, 1) * 60.0) as usize + 2 {
            h.hazards(1.0 / 60.0);
        }
        assert_eq!((h.zombies[0].soak, h.zombies[0].soak_k), (0.0, 0.0));
    }

    #[test]
    fn a_burner_with_soak_soaks_what_it_lights_and_burns_it_hotter() {
        let mut h = with("burner", [20.0, 0.0]);
        let a = h.me().kit.weapons[0];
        h.juice.soak = [3.0, 2.0];
        assert!(h.burner(a));
        let (dps, secs) = (h.stat(a, Stat::Damage), h.stat(a, Stat::Duration));
        let z = &h.zombies[0];
        assert_eq!((z.soak, z.soak_k), (3.0, 2.0));
        assert_eq!((z.burn_dps, z.burn), (dps * 2.0, secs * 2.0));
    }

    #[test]
    fn a_bullet_soaks_what_it_hits_as_its_weapon_did_when_fired() {
        let mut h = with("pistol", [20.0, 0.0]);
        h.me_mut().kit.weapons.clear();
        h.juice.soak = [3.0, 2.5];
        h.shoot(0.0, 200.0, 1.0, 0, 1.0, 0.0, None);
        h.juice.soak = [0.0; 2];
        let mut sounds = Vec::new();
        for _ in 0..30 {
            h.move_bullets(1.0 / 60.0, &mut sounds);
        }
        assert_eq!((h.zombies[0].soak, h.zombies[0].soak_k), (3.0, 2.5));
    }

    #[test]
    fn fire_runs_through_a_soaked_crowd_and_a_blast_lights_it() {
        let mut h = with("pistol", [20.0, 0.0]);
        h.me_mut().kit.weapons.clear();
        let base = h.zombies[0].pos;
        for k in 1..4 {
            let mut z = Zombie::new(
                ZKind::named("big"),
                [base[0] + k as f32 * 10.0, base[1]],
                500.0,
                1.0,
                0.0,
            );
            z.id = 10 + k;
            h.zombies.push(z);
        }
        let dry = h.zombies.len() - 1;
        for z in &mut h.zombies[..dry] {
            (z.soak, z.soak_k) = (30.0, 2.0);
        }
        ignite(&mut h.zombies[0], 10.0, 5.0, ME, None);
        for _ in 0..120 {
            h.hazards(1.0 / 60.0);
        }
        assert!(
            h.zombies[..dry].iter().all(|z| z.burn > 0.0),
            "each soaked one caught from its neighbour"
        );
        assert!(h.zombies[dry].burn <= 0.0, "a dry one doesn't");
        assert!(
            (h.zombies[1].burn_dps - 20.0).abs() < 1e-4,
            "a caught fire burns at the first's own heat: {}",
            h.zombies[1].burn_dps
        );

        let mut h = with("pistol", [20.0, 0.0]);
        h.me_mut().kit.weapons.clear();
        (h.zombies[0].soak, h.zombies[0].soak_k) = (30.0, 2.0);
        let mut sounds = Vec::new();
        h.explode(h.zombies[0].pos, 20.0, 1.0, &mut sounds);
        assert!(h.zombies[0].burn > 0.0, "a blast lights a soaked zombie");
    }

    #[test]
    fn one_player_soaks_and_another_lights_and_the_fire_is_the_lighters() {
        let burned = |soak: bool| {
            let mut h = with("burner", [20.0, 0.0]).with_players(2);
            let (pos, aim) = (h.me().pos, h.me().aim);
            h.me_mut().kit.weapons.clear();
            if soak {
                armed(&mut h, "kerosene", 1);
            }
            let burner = book().index("burner").unwrap();
            let p1 = &mut h.players[1];
            (p1.pos, p1.aim, p1.view_yaw) = (pos, aim, 0.0);
            p1.kit.weapons.clear();
            p1.kit.raise(burner, 1);
            let hurt = hurt_after(&mut h, 6.0);
            assert!(
                h.juice.tally.rows(ME).iter().all(|r| r.by != Some(burner)),
                "none of the fire is the soaker's"
            );
            let lit = h
                .juice
                .tally
                .rows(1)
                .iter()
                .find(|r| r.by == Some(burner))
                .map_or(0.0, |r| r.damage);
            (hurt, lit)
        };
        let ((_, alone), (_, soaked)) = (burned(false), burned(true));
        assert!(
            soaked > alone * 1.4,
            "soaked, the burner dealt {soaked} against {alone} alone"
        );
    }
}
