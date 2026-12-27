//! Feedback that makes the night feel alive: particles, damage numbers, falling bodies, shockwaves,
//! light flashes, screen shake and hit-stop. None of it changes the outcome of a run.

use crate::fmath as fm;
use std::f32::consts::TAU;

use super::death::{self, Death, Shed};
use super::effects::{FLARE, Fade, SMOKE as SMOKE_ART, SPARK, Shot};
use crate::art::Art;
use crate::rng::Rng;
use crate::style::Style;

const MAX_PARTICLES: usize = 400;
/// Seconds a muzzle flare shows: a frame or two.
const MUZZLE_CORE: f32 = 0.04;
const MAX_FLARES: usize = 8;
const SMOKE_PUFFS: usize = 3;
/// palette.txt's white, for a flash's core, and its grey, for gun smoke and ash.
const HOT: [f32; 3] = [1.0, 1.0, 1.0];
const SMOKE: [f32; 3] = [
    0x58 as f32 / 255.0,
    0x53 as f32 / 255.0,
    0x4A as f32 / 255.0,
];
/// Clods of dirt a burrower throws each second while it climbs out.
const CLODS_A_SECOND: f32 = 30.0;
/// Specks a body sheds each second while it crumbles, sinks or bleeds.
const SHED_A_SECOND: f32 = 40.0;
const MAX_POPUPS: usize = 40;
const MAX_CORPSES: usize = 60;
const MAX_FLASHES: usize = 4;
const POPUP_TIME: f32 = 0.7;
pub(super) const CORPSE_FALL: f32 = 0.22;
/// Numbers rise from no higher than this, in map pixels, or one over the Harvester would leave the screen.
const POPUP_MOST: f32 = 40.0;
/// How fast a body in the air falls, in map pixels a second each second.
pub(super) const CORPSE_WEIGHT: f32 = 400.0;
const CORPSE_STAY: f32 = 7.0;
const CORPSE_SINK: f32 = 1.2;
/// Trauma lost per second; shake is trauma squared, so small knocks fade fast.
const TRAUMA_DECAY: f32 = 1.6;
/// No new hit-stop for this long after one ends, so a swarm of kills doesn't stutter.
const HITSTOP_REST: f32 = 0.35;

/// The particle colors, from the `[colors]` section of `effects.txt`.
pub fn blood() -> [f32; 3] {
    super::effects::colors()[0]
}

pub fn dark_blood() -> [f32; 3] {
    super::effects::colors()[1]
}

/// Blood in a kind's `own` color, or effects.txt's.
pub fn blood_of(own: Option<[u8; 3]>) -> [f32; 3] {
    own.map_or_else(blood, |c| c.map(|v| v as f32 / 255.0))
}

/// The darker shade of a kind's blood: its own color as much darker as effects.txt's dark_blood is than its blood.
pub fn dark_blood_of(own: Option<[u8; 3]>) -> [f32; 3] {
    if own.is_none() {
        return dark_blood();
    }
    let sum = |c: [f32; 3]| c.iter().sum::<f32>();
    let k = (sum(dark_blood()) / sum(blood()).max(0.01)).min(1.0);
    blood_of(own).map(|v| v * k)
}

/// What to multiply a blood sprite by to draw it in a kind's `own` color: white for effects.txt's.
pub fn blood_tint(art: Art, own: Option<[u8; 3]>) -> [f32; 3] {
    let (Some(_), Some(mean)) = (own, own.and_then(|_| art.mean())) else {
        return [1.0; 3];
    };
    let c = blood_of(own);
    std::array::from_fn(|k| c[k] / mean[k].max(0.02))
}

pub fn dirt() -> [f32; 3] {
    super::effects::colors()[2]
}

pub fn spark() -> [f32; 3] {
    super::effects::colors()[3]
}

pub fn ember() -> [f32; 3] {
    super::effects::colors()[4]
}

pub fn gold() -> [f32; 3] {
    super::effects::colors()[5]
}

pub fn firefly() -> [f32; 3] {
    super::effects::colors()[6]
}

/// The tint of a zombie soaked in fuel, and the color of the spray.
pub fn soak() -> [f32; 3] {
    super::effects::colors()[7]
}

/// A speck in the world, in map pixels with `z` its height above the ground.
#[derive(Clone)]
pub struct Particle {
    pub pos: [f32; 2],
    pub z: f32,
    pub vel: [f32; 2],
    pub vz: f32,
    pub age: f32,
    pub life: f32,
    pub color: [f32; 3],
    /// Width in map pixels; it shrinks to nothing over its life when `shrink` is set.
    pub size: f32,
    pub shrink: bool,
    pub gravity: f32,
    pub drag: f32,
    pub glow: f32,
    /// Blinks and drifts, ignoring gravity.
    pub wander: bool,
    /// How much wider it grows each second, as a fraction of `size`, as smoke spreads.
    pub grow: f32,
    /// A sprite drawn `size` wide in place of a plain square, its frames played over its life.
    pub art: Option<&'static [Art]>,
    /// How opaque it draws over its life.
    pub fade: Fade,
}

impl Particle {
    /// The frame of its sprite showing now.
    pub fn frame(&self) -> Option<Art> {
        let frames = self.art?;
        frames
            .get(
                ((self.age / self.life * frames.len() as f32) as usize)
                    .min(frames.len().saturating_sub(1)),
            )
            .copied()
    }

    /// How opaque its fade draws it now, over its sprite's own alpha.
    pub fn alpha(&self) -> f32 {
        self.fade.at(self.age / self.life)
    }

    pub fn size_now(&self) -> f32 {
        let k = if self.shrink {
            1.0 - self.age / self.life
        } else {
            1.0
        } * (1.0 + self.grow * self.age);
        let blink = if self.wander {
            0.5 + 0.5 * fm::sin(self.age * 3.0 + self.pos[0]).max(0.0)
        } else {
            1.0
        };
        self.size * k * blink
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Hit,
    Crit,
    /// Damage the player took.
    Hurt,
    Heal,
}

/// A number drifting up from where it landed.
#[derive(Clone)]
pub struct Popup {
    pub pos: [f32; 2],
    /// How tall whoever it came from stands, in map pixels.
    pub tall: f32,
    pub value: u32,
    pub tone: Tone,
    pub age: f32,
}

impl Popup {
    /// Height above the ground in map pixels, and how big it is now: a quick pop, then easing up and away.
    pub fn rise(&self) -> (f32, f32) {
        let k = self.age / POPUP_TIME;
        let pop = if k < 0.15 {
            0.6 + k / 0.15 * 0.7
        } else {
            1.3 - (k - 0.15) * 0.5
        };
        (
            self.tall.min(POPUP_MOST) + 2.0 + 14.0 * (1.0 - fm::powi(1.0 - k, 2)),
            pop * if self.tone == Tone::Hit { 1.0 } else { 1.4 },
        )
    }

    pub fn fade(&self) -> f32 {
        (1.0 - (self.age / POPUP_TIME - 0.7) / 0.3).clamp(0.0, 1.0)
    }
}

/// A zombie that has stopped: it topples over, lies there a while, then sinks into the dirt.
#[derive(Clone)]
pub struct Corpse {
    pub art: Art,
    /// Its own dead frames, per facing, and the way the body faces; they tip over in place of `art`.
    pub dead: Option<([Art; 3], [f32; 2])>,
    pub style: Style,
    pub flip: bool,
    pub pos: [f32; 2],
    pub z: f32,
    pub vel: [f32; 2],
    pub vz: f32,
    /// Direction it falls toward, in map space.
    pub fall: [f32; 2],
    pub age: f32,
    pub spin: f32,
    pub death: Death,
    /// Seconds a flung body's first flight takes.
    pub air: f32,
}

impl Corpse {
    /// How far over it has toppled, 0 standing to 1 flat.
    pub fn tipped(&self) -> f32 {
        let k = (self.age / CORPSE_FALL).min(1.0);
        k * k
    }

    /// How far it has sunk into the ground, in map pixels.
    pub fn sunk(&self) -> f32 {
        ((self.age - CORPSE_STAY) / CORPSE_SINK).clamp(0.0, 1.0) * 8.0
    }
}

/// A ring rolling out across the ground from a blast or a level-up.
#[derive(Clone)]
pub struct Ring {
    pub center: [f32; 2],
    pub radius: f32,
    pub age: f32,
    pub life: f32,
    pub color: [f32; 3],
}

impl Ring {
    pub fn now(&self) -> f32 {
        let k = self.age / self.life;
        self.radius * (1.0 - fm::powi(1.0 - k, 3))
    }
}

/// A brief light in the world, in map pixels with a height.
#[derive(Clone)]
pub struct Flash {
    pub pos: [f32; 2],
    pub z: f32,
    pub color: [f32; 3],
    /// Reach in tiles at full strength.
    pub range: f32,
    pub age: f32,
    pub life: f32,
}

impl Flash {
    pub fn strength(&self) -> f32 {
        (1.0 - self.age / self.life).max(0.0)
    }
}

/// A muzzle flare: white-hot rays out of a gun's muzzle for a frame or two, in map pixels with a height.
#[derive(Clone)]
pub struct Flare {
    pub pos: [f32; 2],
    pub z: f32,
    pub dir: [f32; 2],
    /// Its rays' reach, in map pixels.
    pub size: f32,
    pub color: [f32; 3],
    pub age: f32,
    pub life: f32,
    /// A sprite drawn pointing along `dir` in place of the plain rays, its frames played over its life.
    pub art: Option<&'static [Art]>,
}

impl Flare {
    /// The frame of its sprite showing now.
    pub fn frame(&self) -> Option<Art> {
        let frames = self.art?;
        frames
            .get(
                ((self.age / self.life * frames.len() as f32) as usize)
                    .min(frames.len().saturating_sub(1)),
            )
            .copied()
    }

    /// How far its rays reach now, as a fraction of `size`: full, then gone.
    pub fn reach(&self) -> f32 {
        (1.0 - self.age / self.life).clamp(0.0, 1.0).sqrt()
    }
}

/// A line of text across the top screen that slides in and fades out.
#[derive(Clone)]
pub struct Banner {
    pub text: String,
    pub color: [f32; 4],
    pub age: f32,
    pub life: f32,
    /// Huge pixel letters that punch in, for the level-up.
    pub big: bool,
}

/// Money on its way from where it was picked up to the XP bar.
#[derive(Clone)]
pub struct Mote {
    pub pos: [f32; 2],
    pub age: f32,
}

pub const MOTE_TIME: f32 = 0.4;

#[derive(Clone)]
pub struct Juice {
    pub rng: Rng,
    /// What only shows draws from this, so a seed plays the same whatever the effects look like.
    pub fx: Rng,
    pub motes: Vec<Mote>,
    pub particles: Vec<Particle>,
    /// Dirt thrown by burrowers, with its own random numbers. Kept apart: which `particles` are left steers `rng`.
    pub flung: Vec<Particle>,
    soil: Rng,
    pub popups: Vec<Popup>,
    pub corpses: Vec<Corpse>,
    pub rings: Vec<Ring>,
    pub flashes: Vec<Flash>,
    pub flares: Vec<Flare>,
    pub banner: Option<Banner>,
    /// 0 to 1; the camera shakes by its square.
    pub trauma: f32,
    /// Camera recoil from firing, in radians of pitch, springing back.
    pub kick: f32,
    /// Extra field of view in degrees, springing back.
    pub punch: f32,
    pub hitstop: f32,
    rest: f32,
    /// Seconds of the red flash over the top screen after a hit.
    pub hurt: f32,
    /// Real time, which drives the shake noise.
    pub clock: f32,
    /// Damage dealt to zombies so far, as the numbers show it.
    pub dealt: f32,
    pub tally: super::tally::Tally,
    /// The seconds and burn multiplier the hits dealt now soak a zombie with.
    pub soak: [f32; 2],
    /// Hit-stop never freezes the world, which several players share.
    pub still: bool,
}

impl Juice {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Rng::new(seed ^ 0x5EED_1E55),
            fx: Rng::new(seed ^ 0xF1A5_4E55),
            motes: Vec::new(),
            particles: Vec::new(),
            flung: Vec::new(),
            soil: Rng::new(seed ^ 0xD127_4E55),
            popups: Vec::new(),
            corpses: Vec::new(),
            rings: Vec::new(),
            flashes: Vec::new(),
            flares: Vec::new(),
            banner: None,
            trauma: 0.0,
            kick: 0.0,
            punch: 0.0,
            hitstop: 0.0,
            rest: 0.0,
            hurt: 0.0,
            clock: 0.0,
            dealt: 0.0,
            tally: Default::default(),
            soak: [0.0; 2],
            still: false,
        }
    }

    /// Springs, shake and hit-stop run on real time, even while the world is frozen.
    pub fn tick_real(&mut self, dt: f32) {
        self.clock += dt;
        self.tick_feel(dt);
        for m in &mut self.motes {
            m.age += dt;
        }
        self.motes.retain(|m| m.age < MOTE_TIME);
        if let Some(b) = &mut self.banner {
            b.age += dt;
            if b.age > b.life {
                self.banner = None;
            }
        }
    }

    /// Everything that moves with the world, on world time.
    pub fn tick(&mut self, dt: f32) {
        for p in self.particles.iter_mut().chain(&mut self.flung) {
            p.age += dt;
            if p.wander {
                let a = fm::sin(p.age * 0.7 + p.pos[1] * 0.05) * TAU;
                p.vel = [
                    p.vel[0] * 0.98 + fm::cos(a) * 6.0 * dt,
                    p.vel[1] * 0.98 + fm::sin(a) * 6.0 * dt,
                ];
                p.z += fm::sin(p.age * 1.3) * 4.0 * dt;
            } else {
                p.vz -= p.gravity * dt;
                p.z += p.vz * dt;
                if p.z < 0.0 {
                    p.z = 0.0;
                    p.vz = -p.vz * 0.3;
                    p.vel = [p.vel[0] * 0.5, p.vel[1] * 0.5];
                }
            }
            let drag = (1.0 - p.drag * dt).max(0.0);
            p.vel = [p.vel[0] * drag, p.vel[1] * drag];
            p.pos = [p.pos[0] + p.vel[0] * dt, p.pos[1] + p.vel[1] * dt];
        }
        self.particles.retain(|p| p.age < p.life);
        self.flung.retain(|p| p.age < p.life);
        for p in &mut self.popups {
            p.age += dt;
        }
        self.popups.retain(|p| p.age < POPUP_TIME);
        for c in &mut self.corpses {
            c.age += dt;
            if c.z > 0.0 || c.vz > 0.0 {
                c.vz -= CORPSE_WEIGHT * dt;
                c.z = (c.z + c.vz * dt).max(0.0);
                c.pos = [c.pos[0] + c.vel[0] * dt, c.pos[1] + c.vel[1] * dt];
                c.spin += dt * 12.0;
                if c.z == 0.0 {
                    let bounces = c.death == Death::Flung && c.vz < -60.0;
                    c.vz = if bounces { -c.vz * 0.3 } else { 0.0 };
                }
            } else {
                let drag = (1.0 - 10.0 * dt).max(0.0);
                c.vel = [c.vel[0] * drag, c.vel[1] * drag];
                c.pos = [c.pos[0] + c.vel[0] * dt, c.pos[1] + c.vel[1] * dt];
            }
        }
        self.shed(dt);
        self.corpses
            .retain(|c| c.age < death::gone_after(c.death).unwrap_or(CORPSE_STAY + CORPSE_SINK));
        for r in &mut self.rings {
            r.age += dt;
        }
        self.rings.retain(|r| r.age < r.life);
        for f in &mut self.flashes {
            f.age += dt;
        }
        self.flashes.retain(|f| f.age < f.life);
        for f in &mut self.flares {
            f.age += dt;
        }
        self.flares.retain(|f| f.age < f.life);
    }

    /// The camera's springs, shake, red flash and hit-stop wind down.
    pub fn tick_feel(&mut self, dt: f32) {
        self.trauma = (self.trauma - TRAUMA_DECAY * dt).max(0.0);
        self.kick *= (1.0 - 18.0 * dt).max(0.0);
        self.punch *= (1.0 - 10.0 * dt).max(0.0);
        self.hurt = (self.hurt - dt).max(0.0);
        if self.hitstop > 0.0 {
            self.hitstop -= dt;
        } else {
            self.rest = (self.rest - dt).max(0.0);
        }
    }

    /// What one player's camera feels: trauma, kick, punch, hit-stop, its rest and the red flash.
    pub fn feel(&self) -> [f32; 6] {
        [
            self.trauma,
            self.kick,
            self.punch,
            self.hitstop,
            self.rest,
            self.hurt,
        ]
    }

    pub fn set_feel(&mut self, [trauma, kick, punch, hitstop, rest, hurt]: [f32; 6]) {
        (
            self.trauma,
            self.kick,
            self.punch,
            self.hitstop,
            self.rest,
            self.hurt,
        ) = (trauma, kick, punch, hitstop, rest, hurt);
    }

    pub fn frozen(&self) -> bool {
        self.hitstop > 0.0
    }

    /// Freezes the world for `secs`, unless it was frozen a moment ago.
    pub fn stop(&mut self, secs: f32) {
        if self.rest <= 0.0 && self.hitstop <= 0.0 && !self.still {
            self.hitstop = secs;
            self.rest = HITSTOP_REST;
        }
    }

    pub fn shake(&mut self, amount: f32) {
        self.trauma = (self.trauma + amount).min(1.0);
    }

    /// Camera offset in tiles for the current trauma: right, up, and a roll in radians.
    pub fn shake_offset(&self) -> [f32; 3] {
        let s = self.trauma * self.trauma;
        let t = self.clock * 31.0;
        let n = |k: f32| fm::sin(t * k) * 0.6 + fm::sin(t * k * 2.3 + 1.7) * 0.4;
        [n(1.0) * 0.25 * s, n(1.37) * 0.18 * s, n(0.71) * 0.06 * s]
    }

    pub fn particle(&mut self, p: Particle) {
        if self.particles.len() >= MAX_PARTICLES {
            self.particles.swap_remove(0);
        }
        self.particles.push(p);
    }

    /// `n` clods of dirt heaved up around `at`, as something breaks out of the ground.
    pub fn clods(&mut self, at: [f32; 2], n: usize) {
        for _ in 0..n {
            let a = self.soil.range(0.0, TAU);
            let (out, v) = (self.soil.range(3.0, 7.0), self.soil.range(12.0, 42.0));
            let shade = self.soil.range(0.35, 0.8);
            let p = Particle {
                fade: Fade::OPAQUE,
                pos: [at[0] + fm::cos(a) * out, at[1] + fm::sin(a) * out],
                z: 1.0,
                vel: [fm::cos(a) * v, fm::sin(a) * v],
                vz: self.soil.range(55.0, 120.0),
                age: 0.0,
                life: self.soil.range(0.6, 1.0),
                color: dirt().map(|c| (c * shade).min(1.0)),
                size: self.soil.range(1.2, 2.8),
                shrink: false,
                gravity: 260.0,
                drag: 0.8,
                glow: 0.0,
                wander: false,
                grow: 0.0,
                art: None,
            };
            self.fling(p);
        }
    }

    fn fling(&mut self, p: Particle) {
        if self.flung.len() >= MAX_PARTICLES {
            self.flung.swap_remove(0);
        }
        self.flung.push(p);
    }

    /// What the bodies going down lose over `dt` seconds: ash, clods or blood.
    fn shed(&mut self, dt: f32) {
        for i in 0..self.corpses.len() {
            let c = &self.corpses[i];
            let Some(what) = death::shed(c.death, c.age) else {
                continue;
            };
            let (pos, w, h) = (c.pos, c.art.w(), c.art.h());
            if self.soil.range(0.0, 1.0) >= dt * SHED_A_SECOND {
                continue;
            }
            let (height, color, size, life, gravity) = match what {
                Shed::Clods => (1.0, dirt(), 2.0, 0.6, 260.0),
                Shed::Ash(up) => (up * h, SMOKE, 1.8, 1.3, 70.0),
                Shed::Blood => (h * 0.5, dark_blood(), 1.5, 0.6, 260.0),
            };
            let shade = self.soil.range(0.45, 1.0);
            let a = self.soil.range(0.0, TAU);
            let v = self.soil.range(3.0, 14.0);
            let p = Particle {
                fade: Fade::OPAQUE,
                pos: [
                    pos[0] + self.soil.range(-0.3, 0.3) * w,
                    pos[1] + self.soil.range(-1.0, 1.0),
                ],
                z: height,
                vel: [fm::cos(a) * v, fm::sin(a) * v],
                vz: self.soil.range(4.0, 28.0) * if what == Shed::Clods { 2.2 } else { 1.0 },
                age: 0.0,
                life: life * self.soil.range(0.7, 1.3),
                color: color.map(|c| c * shade),
                size: size * self.soil.range(0.7, 1.3),
                shrink: false,
                gravity,
                drag: 1.5,
                glow: 0.0,
                wander: false,
                grow: 0.0,
                art: None,
            };
            self.fling(p);
        }
    }

    /// The clods something throws over `dt` seconds of climbing out of the ground at `at`.
    pub fn dig(&mut self, at: [f32; 2], dt: f32) {
        if self.soil.range(0.0, 1.0) < dt * CLODS_A_SECOND {
            self.clods(at, 1);
        }
    }

    /// `n` specks thrown out from `at` at `height`, spraying around `dir` (any way when zero) by up to `spread` radians.
    #[allow(clippy::too_many_arguments)]
    pub fn burst(
        &mut self,
        at: [f32; 2],
        height: f32,
        n: usize,
        dir: [f32; 2],
        spread: f32,
        speed: [f32; 2],
        color: [f32; 3],
        size: f32,
        life: f32,
        glow: f32,
    ) {
        let base = if dir == [0.0, 0.0] {
            None
        } else {
            Some(fm::atan2(dir[1], dir[0]))
        };
        for _ in 0..n {
            let a = match base {
                Some(b) => b + self.fx.range(-spread, spread),
                None => self.fx.range(0.0, TAU),
            };
            let v = self.fx.range(speed[0], speed[1]);
            let shade = self.fx.range(0.8, 1.15);
            let vz = self.fx.range(20.0, 70.0) * speed[1] / 80.0;
            let life = life * self.fx.range(0.7, 1.3);
            let size = size * self.fx.range(0.7, 1.3);
            self.particle(Particle {
                fade: Fade::OPAQUE,
                pos: at,
                z: height,
                vel: [fm::cos(a) * v, fm::sin(a) * v],
                vz,
                age: 0.0,
                life,
                color: color.map(|c| (c * shade).min(1.0)),
                size,
                shrink: glow > 0.0,
                gravity: 260.0,
                drag: 2.0,
                glow,
                wander: false,
                grow: 0.0,
                art: None,
            });
        }
    }

    /// A gunshot at its muzzle, `at` and `height` above the ground, firing along `dir`: a white-hot flare for a frame
    /// or two, sparks thrown forward that slow and fade, and a puff of smoke, all in `shot`'s style.
    pub fn muzzle(&mut self, at: [f32; 2], height: f32, dir: [f32; 2], shot: &Shot) {
        if self.flares.len() >= MAX_FLARES {
            self.flares.remove(0);
        }
        self.flares.push(Flare {
            pos: at,
            z: height,
            dir,
            size: shot.core,
            color: shot.color,
            age: 0.0,
            life: MUZZLE_CORE,
            art: shot.sprites[FLARE],
        });
        self.sparks(at, height, dir, 0.3, [140.0, 280.0], shot.sparks, shot);
        let base = fm::atan2(dir[1], dir[0]);
        for _ in 0..SMOKE_PUFFS {
            let a = base + self.fx.range(-0.5, 0.5);
            let v = self.fx.range(8.0, 22.0);
            let life = self.fx.range(0.45, 0.7);
            let vz = self.fx.range(6.0, 14.0);
            let pos = [at[0] + dir[0] * 3.0, at[1] + dir[1] * 3.0];
            self.particle(Particle {
                fade: shot.fade,
                pos,
                z: height,
                vel: [fm::cos(a) * v, fm::sin(a) * v],
                vz,
                age: 0.0,
                life,
                color: SMOKE,
                size: shot.size * 0.8,
                shrink: shot.sprites[SMOKE_ART].is_none(),
                gravity: -8.0,
                drag: 2.5,
                glow: 0.0,
                wander: false,
                grow: 2.5,
                art: shot.sprites[SMOKE_ART],
            });
        }
    }

    /// Where a bullet in `shot`'s style hits, `at` and `height` above the ground: a small spray of sparks back
    /// along `back`, toward where it came from.
    pub fn impact(&mut self, at: [f32; 2], height: f32, back: [f32; 2], shot: &Shot) {
        if shot.impact == 0 {
            return;
        }
        self.particle(Particle {
            fade: Fade::OPAQUE,
            pos: at,
            z: height,
            vel: [0.0; 2],
            vz: 0.0,
            age: 0.0,
            life: MUZZLE_CORE,
            color: HOT,
            size: shot.core * 0.45,
            shrink: true,
            gravity: 0.0,
            drag: 0.0,
            glow: 1.0,
            wander: false,
            grow: 0.0,
            art: shot.sprites[SPARK],
        });
        self.sparks(at, height, back, 1.0, [50.0, 140.0], shot.impact, shot);
    }

    /// `n` sparks a flying shot in `shot`'s style sheds at `at`, drifting back along `back` and hanging as they fall.
    pub fn trail(&mut self, at: [f32; 2], height: f32, back: [f32; 2], n: u32, shot: &Shot) {
        let base = fm::atan2(back[1], back[0]);
        for _ in 0..n {
            let a = base + self.fx.range(-0.7, 0.7);
            let v = self.fx.range(8.0, 30.0);
            let life = self.fx.range(0.25, 0.55);
            let size = shot.size * self.fx.range(0.5, 0.9);
            let vz = self.fx.range(-4.0, 10.0);
            self.particle(Particle {
                fade: Fade::OPAQUE,
                pos: at,
                z: height,
                vel: [fm::cos(a) * v, fm::sin(a) * v],
                vz,
                age: 0.0,
                life,
                color: shot.color,
                size,
                shrink: shot.sprites[SPARK].is_none(),
                gravity: 40.0,
                drag: 3.0,
                glow: 1.0,
                wander: false,
                grow: 0.0,
                art: shot.sprites[SPARK],
            });
        }
    }

    /// `n` sparks from `at` along `dir`, within `spread` radians of it, that slow hard and fade as they fall.
    #[allow(clippy::too_many_arguments)]
    fn sparks(
        &mut self,
        at: [f32; 2],
        height: f32,
        dir: [f32; 2],
        spread: f32,
        speed: [f32; 2],
        n: u32,
        shot: &Shot,
    ) {
        let base = fm::atan2(dir[1], dir[0]);
        for _ in 0..n {
            let a = base + self.fx.range(-spread, spread);
            let v = self.fx.range(speed[0], speed[1]);
            let life = self.fx.range(0.12, 0.28);
            let size = shot.size * self.fx.range(0.6, 1.0);
            let vz = self.fx.range(-10.0, 30.0);
            self.particle(Particle {
                fade: Fade::OPAQUE,
                pos: at,
                z: height,
                vel: [fm::cos(a) * v, fm::sin(a) * v],
                vz,
                age: 0.0,
                life,
                color: shot.color,
                size,
                shrink: shot.sprites[SPARK].is_none(),
                gravity: 120.0,
                drag: 9.0,
                glow: 1.0,
                wander: false,
                grow: 0.0,
                art: shot.sprites[SPARK],
            });
        }
    }

    /// Shows `amount` over the head of whoever stands `tall` at `pos`.
    pub fn popup(&mut self, pos: [f32; 2], tall: f32, amount: f32, tone: Tone) {
        if matches!(tone, Tone::Hit | Tone::Crit) {
            self.dealt += amount;
            self.tally.add(amount);
        }
        if self.popups.len() >= MAX_POPUPS {
            self.popups.remove(0);
        }
        let jitter = [self.fx.range(-4.0, 4.0), self.fx.range(-2.0, 2.0)];
        self.popups.push(Popup {
            pos: [pos[0] + jitter[0], pos[1] + jitter[1]],
            tall,
            value: amount.round().max(1.0) as u32,
            tone,
            age: 0.0,
        });
    }

    pub fn corpse(&mut self, c: Corpse) {
        if self.corpses.len() >= MAX_CORPSES {
            self.corpses.remove(0);
        }
        self.corpses.push(c);
    }

    pub fn ring(&mut self, center: [f32; 2], radius: f32, life: f32, color: [f32; 3]) {
        self.rings.push(Ring {
            center,
            radius,
            age: 0.0,
            life,
            color,
        });
    }

    pub fn flash(&mut self, pos: [f32; 2], z: f32, color: [f32; 3], range: f32, life: f32) {
        if self.flashes.len() >= MAX_FLASHES {
            let weakest = self
                .flashes
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.strength().total_cmp(&b.1.strength()))
                .map(|(i, _)| i)
                .unwrap();
            self.flashes.swap_remove(weakest);
        }
        self.flashes.push(Flash {
            pos,
            z,
            color,
            range,
            age: 0.0,
            life,
        });
    }

    pub fn banner(&mut self, text: impl Into<String>, color: [f32; 4], life: f32) {
        self.banner = Some(Banner {
            text: text.into(),
            color,
            age: 0.0,
            life,
            big: false,
        });
    }

    pub fn shout(&mut self, text: impl Into<String>, color: [f32; 4], life: f32) {
        self.banner = Some(Banner {
            text: text.into(),
            color,
            age: 0.0,
            life,
            big: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_stop_rests_before_it_can_freeze_again() {
        let mut j = Juice::new(1);
        j.stop(0.05);
        assert!(j.frozen());
        j.tick_real(0.06);
        assert!(!j.frozen());
        j.stop(0.05);
        assert!(!j.frozen());
        j.tick_real(HITSTOP_REST);
        j.stop(0.05);
        assert!(j.frozen());
    }

    #[test]
    fn effects_draw_from_their_own_generator_so_a_seed_plays_the_same() {
        let (mut a, mut b) = (Juice::new(1), Juice::new(1));
        a.burst(
            [0.0; 2],
            4.0,
            30,
            [1.0, 0.0],
            0.5,
            [40.0, 80.0],
            [1.0; 3],
            1.0,
            0.3,
            1.0,
        );
        a.popup([0.0; 2], 16.0, 12.0, Tone::Hit);
        assert_eq!(
            a.rng.next_u32(),
            b.rng.next_u32(),
            "the game's generator didn't move"
        );
    }

    #[test]
    fn a_muzzle_flash_is_a_brief_core_sparks_that_slow_and_smoke_that_rises() {
        let shot = Shot {
            color: [0.9, 0.8, 0.5],
            length: 12.0,
            size: 1.4,
            sparks: 6,
            impact: 3,
            trail: 0,
            core: 5.0,
            sprites: [None; 4],
            fade: Fade::OPAQUE,
        };
        let mut j = Juice::new(1);
        j.muzzle([0.0; 2], 10.0, [1.0, 0.0], &shot);
        assert_eq!((j.particles.len(), j.flares.len()), (6 + SMOKE_PUFFS, 1));
        let fast = |j: &Juice| {
            j.particles
                .iter()
                .filter(|p| p.glow > 0.0 && p.vel != [0.0; 2])
                .map(|p| p.vel[0])
                .fold(0.0, f32::max)
        };
        assert!(
            j.particles
                .iter()
                .filter(|p| p.vel[0] > 50.0)
                .all(|p| p.vel[0] > 0.0),
            "sparks fly forward"
        );
        let start = fast(&j);
        j.tick(0.05);
        assert!(fast(&j) < start * 0.7, "and slow hard");
        assert!(j.flares.is_empty(), "the flare lasts a frame or two");
        let smoke: Vec<&Particle> = j.particles.iter().filter(|p| p.color == SMOKE).collect();
        assert!(
            smoke.len() == SMOKE_PUFFS
                && smoke
                    .iter()
                    .all(|p| p.z > 10.0 && p.size_now() > p.size * 0.9),
            "smoke rises and spreads"
        );
        let mut j = Juice::new(1);
        j.impact([0.0; 2], 6.0, [-1.0, 0.0], &shot);
        assert_eq!(j.particles.len(), 1 + 3);
        j.impact([0.0; 2], 6.0, [-1.0, 0.0], &Shot { impact: 0, ..shot });
        assert_eq!(
            j.particles.len(),
            4,
            "a style with no impact sparks throws none"
        );
    }

    #[test]
    fn a_number_rises_from_over_the_head_it_came_from() {
        let mut a = Juice::new(1);
        for tall in [16.0, 24.0, 30.0] {
            a.popup([0.0; 2], tall, 12.0, Tone::Hit);
            assert!(a.popups.last().unwrap().rise().0 > tall);
        }
        a.popup([0.0; 2], 60.0, 12.0, Tone::Hit);
        assert!(a.popups.last().unwrap().rise().0 < 45.0, "still on screen");
    }

    #[test]
    fn a_shots_smoke_fades_as_it_drifts_and_its_sparks_stay_opaque() {
        let shot = super::super::effects::effects()
            .named("pistol_shot")
            .and_then(|e| e.shot)
            .unwrap();
        assert!(
            shot.fade != Fade::OPAQUE,
            "the game's guns fade their smoke"
        );
        let mut j = Juice::new(1);
        j.muzzle([0.0; 2], 10.0, [1.0, 0.0], &shot);
        let smoke = |j: &Juice| {
            j.particles
                .iter()
                .filter(|p| p.color == SMOKE)
                .map(Particle::alpha)
                .fold(0.0, f32::max)
        };
        let first = smoke(&j);
        let life = j
            .particles
            .iter()
            .filter(|p| p.color == SMOKE)
            .map(|p| p.life)
            .fold(f32::MAX, f32::min);
        j.tick(life * 0.6);
        let later = smoke(&j);
        assert!(
            first < 1.0 && later < first,
            "smoke fades: {first} then {later}"
        );
        assert!(
            j.particles
                .iter()
                .filter(|p| p.color != SMOKE)
                .all(|p| p.alpha() == 1.0),
            "sparks stay opaque"
        );
    }

    #[test]
    fn a_sprite_spark_plays_its_frames_over_its_life() {
        let frames: &'static [Art] = &[Art(1), Art(2), Art(3)];
        let shot = Shot {
            color: [1.0; 3],
            length: 12.0,
            size: 1.4,
            sparks: 4,
            impact: 0,
            trail: 0,
            core: 3.0,
            sprites: [None, Some(frames), None, Some(frames)],
            fade: Fade::OPAQUE,
        };
        let mut j = Juice::new(1);
        j.muzzle([0.0; 2], 10.0, [1.0, 0.0], &shot);
        let sparks: Vec<&Particle> = j.particles.iter().filter(|p| p.art.is_some()).collect();
        assert_eq!((sparks.len(), j.flares[0].frame()), (4, Some(Art(1))));
        assert!(
            sparks
                .iter()
                .all(|p| p.frame() == Some(Art(1)) && !p.shrink),
            "its frames shrink it, not the size"
        );
        assert!(
            j.particles
                .iter()
                .filter(|p| p.color == SMOKE)
                .all(|p| p.art.is_none()),
            "smoke with no sprite stays a square"
        );
        let p = &mut j.particles[0];
        p.age = p.life * 0.99;
        assert_eq!(p.frame(), Some(Art(3)));
    }

    #[test]
    fn particles_fall_bounce_and_expire() {
        let mut j = Juice::new(1);
        j.burst(
            [0.0, 0.0],
            10.0,
            20,
            [1.0, 0.0],
            0.5,
            [40.0, 80.0],
            [0.62, 0.08, 0.06],
            2.0,
            0.5,
            0.0,
        );
        assert_eq!(j.particles.len(), 20);
        for _ in 0..20 {
            j.tick(1.0 / 60.0);
        }
        assert!(j.particles.iter().all(|p| p.z >= 0.0 && p.pos[0] > 0.0));
        j.tick(1.0);
        assert!(j.particles.is_empty());
    }

    #[test]
    fn a_corpse_topples_lies_still_then_sinks_away() {
        let mut j = Juice::new(1);
        j.corpse(Corpse {
            art: Art(0),
            dead: None,
            style: Style::default(),
            flip: false,
            pos: [0.0; 2],
            z: 0.0,
            vel: [0.0; 2],
            vz: 0.0,
            fall: [1.0, 0.0],
            age: 0.0,
            spin: 0.0,
            death: Death::Topple,
            air: 0.0,
        });
        j.tick(CORPSE_FALL);
        assert_eq!(j.corpses[0].tipped(), 1.0);
        assert_eq!(j.corpses[0].sunk(), 0.0);
        j.tick(CORPSE_STAY);
        assert!(j.corpses[0].sunk() > 0.0);
        j.tick(CORPSE_SINK);
        assert!(j.corpses.is_empty());
    }
}
