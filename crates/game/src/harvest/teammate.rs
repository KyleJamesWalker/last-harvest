//! A scripted co-op teammate: it plays one seat from the run as that seat's device sees it, a client's picture of
//! the night or the host's own, and answers with that seat's buttons alone, so it can stand in for a player online.
//! Its rules, in order: pick its level-up card; lead the dead once turned; at dawn, wait for a teammate far behind
//! and head home; fight what is on a teammate near it; leave a health drop to a teammate who needs it more, and take
//! one when hurt; keep near the others; else walk away from the zombies its map shows. The same picture and seed give
//! the same buttons.

use crate::fmath as fm;
use std::f32::consts::{PI, TAU};

use super::map::TILE;
use super::online::Drift;
use super::player::{ME, PlayerId};
use super::{DropKind, Harvest, Phase, dawn, len, sub};
use crate::rng::Rng;
use crate::{Buttons, Input};

/// A teammate further than this has wandered off, and one nearer than `CLOSE` is beside it again.
const LEASH: f32 = 6.0 * TILE;
const CLOSE: f32 = 3.0 * TILE;
/// Teammates within this reach get help, against zombies within `THREAT` of them.
const ASSIST: f32 = 10.0 * TILE;
const THREAT: f32 = 3.5 * TILE;
/// How near the zombie it fights it walks.
const ENGAGE: f32 = 2.5 * TILE;
/// A health drop this near a teammate more hurt than this one is theirs.
const HEAL_CLAIM: f32 = 6.0 * TILE;
/// Hurt below this share of its health, it goes for a free health drop within `HEAL_REACH`.
const HURT: f32 = 0.75;
const HEAL_REACH: f32 = 10.0 * TILE;
/// Room it leaves past its magnet's reach around a drop that is a teammate's.
const YIELD_ROOM: f32 = TILE;
/// At dawn it waits for a teammate this far behind, for at most `DAWN_WAIT` seconds over the morning.
const DAWN_GAP: f32 = 8.0 * TILE;
const DAWN_WAIT: f32 = 20.0;
/// Seconds between grenades at the soonest and latest, and the crowd ahead worth one.
const THROW_EVERY: [f32; 2] = [8.0, 14.0];
const THROW_CROWD: usize = 3;
const THROW_REACH: [f32; 2] = [2.0 * TILE, 8.0 * TILE];
const THROW_CONE: f32 = 0.6;
/// Seconds it looks at the level-up cards before it starts picking, between presses while the host's answer is on its
/// way, and before it presses X again for a pick the host hasn't shown.
const CARDS_LOOK: [f32; 2] = [1.0, 2.0];
const CARDS_PRESS: f32 = 0.4;
const CARDS_RETRY: f32 = 1.5;

/// Which rule chose the buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rule {
    /// Fallen with no leader to steer, or the night is over or held.
    Idle,
    /// Turned: steering a leader of the dead, or picking where the next one rises.
    Lead,
    Cards,
    /// Dawn: on the way home, or waiting for a teammate far behind.
    Home,
    Wait,
    /// Fighting a zombie on a teammate.
    Defend,
    /// Going for a health drop, or keeping off one a teammate needs more.
    Heal,
    Yield,
    Regroup,
    Roam,
}

impl Rule {
    pub const ALL: [Rule; 10] = [
        Rule::Idle,
        Rule::Lead,
        Rule::Cards,
        Rule::Home,
        Rule::Wait,
        Rule::Defend,
        Rule::Heal,
        Rule::Yield,
        Rule::Regroup,
        Rule::Roam,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Rule::Idle => "idle",
            Rule::Lead => "lead",
            Rule::Cards => "cards",
            Rule::Home => "home",
            Rule::Wait => "wait",
            Rule::Defend => "defend",
            Rule::Heal => "heal",
            Rule::Yield => "yield",
            Rule::Regroup => "regroup",
            Rule::Roam => "roam",
        }
    }
}

/// What the teammate did over the night, as its own seat saw it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    /// Seconds each rule steered, by `Rule::ALL`'s order.
    pub secs: [f32; 10],
    pub falls: u32,
    pub grenades: u32,
    pub cards: u32,
}

/// One scripted teammate, from its seed.
#[derive(Clone)]
pub struct Teammate {
    rng: Rng,
    regrouping: bool,
    /// The avoiding walk's last turn.
    veer: f32,
    next_throw: f32,
    /// The quick throw's R1 is down, to come up next step.
    throwing: bool,
    cards: Option<Cards>,
    /// Walking steps to the cell it last headed for round something in the way.
    route: Option<((usize, usize), Vec<u16>)>,
    waited: f32,
    standing: bool,
    pub tally: Tally,
}

impl Teammate {
    pub fn new(seed: u64) -> Self {
        let mut rng = Rng::new(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x7EA3);
        let next_throw = rng.range(THROW_EVERY[0], THROW_EVERY[1]);
        Self {
            rng,
            regrouping: false,
            veer: 0.0,
            next_throw,
            throwing: false,
            cards: None,
            route: None,
            waited: 0.0,
            standing: true,
            tally: Tally::default(),
        }
    }

    /// This device's first seat's buttons for the next `dt` seconds, and the rule that chose them.
    pub(crate) fn play(&mut self, h: &Harvest, dt: f32) -> (Input, Rule) {
        self.step(h, ME, dt)
    }

    /// Seat `p`'s buttons for the next `dt` seconds, and the rule that chose them.
    pub(crate) fn step(&mut self, h: &Harvest, p: PlayerId, dt: f32) -> (Input, Rule) {
        let alive = h.players[p].alive();
        if self.standing && !alive {
            self.tally.falls += 1;
        }
        self.standing = alive;
        let (input, rule) = self.choose(h, p, dt);
        if let Some(slot) = Rule::ALL.iter().position(|&r| r == rule) {
            self.tally.secs[slot] += dt;
        }
        (input, rule)
    }

    fn choose(&mut self, h: &Harvest, p: PlayerId, dt: f32) -> (Input, Rule) {
        if self.throwing {
            self.throwing = false;
            return (Input::default(), Rule::Roam);
        }
        if let Phase::LevelUp {
            selected, picked, ..
        } = h.phase
        {
            return (self.pick(selected, picked.is_none(), dt), Rule::Cards);
        }
        self.cards = None;
        if !matches!(h.phase, Phase::Playing) || h.menu.is_some() {
            return (Input::default(), Rule::Idle);
        }
        if let Some(input) = h.lead_bot(p) {
            return (input, Rule::Lead);
        }
        let me = &h.players[p];
        if !me.alive() {
            return (Input::default(), Rule::Idle);
        }
        let mates: Vec<PlayerId> = (0..h.players.len())
            .filter(|&q| q != p && h.players[q].alive() && !h.players[q].left)
            .collect();
        let (mut input, rule) = self.rules(h, p, &mates, dt);
        if self.throw(h, p, dt) {
            input.pressed |= Buttons::R1;
            input.held |= Buttons::R1;
        }
        (input, rule)
    }

    fn rules(&mut self, h: &Harvest, p: PlayerId, mates: &[PlayerId], dt: f32) -> (Input, Rule) {
        let me = &h.players[p];
        let share = |q: PlayerId| h.hp_share(q);
        if h.t >= dawn() {
            let home = h.map.home;
            let mine = len(sub(home, me.pos));
            let behind = mates.iter().any(|&q| {
                let them = h.players[q].pos;
                len(sub(them, me.pos)) > DAWN_GAP && len(sub(home, them)) > mine
            });
            if behind && self.waited < DAWN_WAIT {
                self.waited += dt;
                return (Input::default(), Rule::Wait);
            }
            return (self.walk_to(h, p, home, 0.0), Rule::Home);
        }
        let mine = share(p);
        let anyone_hurt = mates.iter().any(|&q| share(q) < 1.0);
        let heals: Vec<([f32; 2], bool)> =
            h.drops
                .iter()
                .filter(|d| matches!(d.kind, DropKind::Health))
                .map(|d| {
                    let theirs = mates.iter().any(|&q| {
                        share(q) < mine && len(sub(h.players[q].pos, d.pos)) < HEAL_CLAIM
                    }) || (mine >= 1.0 && anyone_hurt);
                    (d.pos, theirs)
                })
                .collect();
        let room = me.kit.magnet() + YIELD_ROOM;
        // Off the leash it walks back through a drop rather than dither between leaving it and regrouping.
        if let Some(&(at, _)) = heals
            .iter()
            .filter(|(at, theirs)| *theirs && !self.regrouping && len(sub(*at, me.pos)) < room)
            .min_by(|a, b| len(sub(a.0, me.pos)).total_cmp(&len(sub(b.0, me.pos))))
        {
            let away = [2.0 * me.pos[0] - at[0], 2.0 * me.pos[1] - at[1]];
            return (toward(me.pos, me.view_yaw, away, 0.0), Rule::Yield);
        }
        let threat = mates
            .iter()
            .filter(|&&q| len(sub(h.players[q].pos, me.pos)) < ASSIST)
            .flat_map(|&q| {
                let them = h.players[q].pos;
                h.zombies
                    .iter()
                    .filter(move |z| z.rise >= 1.0 && len(sub(z.pos, them)) < THREAT)
                    .map(|z| z.pos)
            })
            .min_by(|a, b| len(sub(*a, me.pos)).total_cmp(&len(sub(*b, me.pos))));
        if let Some(z) = threat {
            return (self.walk_to(h, p, z, ENGAGE), Rule::Defend);
        }
        if mine < HURT
            && let Some(&(at, _)) = heals
                .iter()
                .filter(|(at, theirs)| !theirs && len(sub(*at, me.pos)) < HEAL_REACH)
                .min_by(|a, b| len(sub(a.0, me.pos)).total_cmp(&len(sub(b.0, me.pos))))
        {
            return (self.walk_to(h, p, at, 0.0), Rule::Heal);
        }
        let nearest = mates
            .iter()
            .map(|&q| h.players[q].pos)
            .min_by(|a, b| len(sub(*a, me.pos)).total_cmp(&len(sub(*b, me.pos))));
        if let Some(them) = nearest {
            let d = len(sub(them, me.pos));
            self.regrouping = if self.regrouping {
                d > CLOSE
            } else {
                d > LEASH
            };
            if self.regrouping {
                return (self.walk_to(h, p, them, CLOSE * 0.5), Rule::Regroup);
            }
        }
        self.veer = super::sandbox::avoid(h, p, self.veer);
        let look = match nearest.filter(|them| len(sub(*them, me.pos)) > CLOSE) {
            Some(them) => 0.5 * (self.veer + toward(me.pos, me.view_yaw, them, 0.0).look),
            None => self.veer,
        };
        let input = Input {
            held: Buttons::UP,
            look,
            ..Input::default()
        };
        (input, Rule::Roam)
    }

    /// Walks seat `p` to within `stop` of `to`: straight with the way clear, else cell by cell round what's between.
    fn walk_to(&mut self, h: &Harvest, p: PlayerId, to: [f32; 2], stop: f32) -> Input {
        let me = &h.players[p];
        if len(sub(to, me.pos)) <= stop || clear(h, me.pos, to) {
            return toward(me.pos, me.view_yaw, to, stop);
        }
        let cell = ((to[0] / TILE) as usize, (to[1] / TILE) as usize);
        if self.route.as_ref().is_none_or(|r| r.0 != cell) {
            self.route = Some((cell, h.map.reach(to)));
        }
        let steps = self.route.as_ref().map_or(&[][..], |r| &r.1[..]);
        let (x, y) = ((me.pos[0] / TILE) as i32, (me.pos[1] / TILE) as i32);
        let walkable = |x: i32, y: i32| {
            (x >= 0 && y >= 0 && (x as usize) < h.map.w)
                .then(|| steps.get(y as usize * h.map.w + x as usize))
                .flatten()
                .is_some_and(|&d| d < u16::MAX)
        };
        if !walkable(x, y) {
            // Standing in part of a cell that's solid, it first steps onto the nearest open cell it can walk straight to.
            let centre = |x: i32, y: i32| [(x as f32 + 0.5) * TILE, (y as f32 + 0.5) * TILE];
            let back = (-1..=1)
                .flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy)))
                .filter(|&(x, y)| walkable(x, y))
                .map(|(x, y)| centre(x, y))
                .filter(|&at| clear(h, me.pos, at))
                .min_by(|a, b| len(sub(*a, me.pos)).total_cmp(&len(sub(*b, me.pos))));
            if let Some(at) = back {
                return toward(me.pos, me.view_yaw, at, 0.0);
            }
        }
        match h.map.downhill(steps, me.pos) {
            Some(d) => toward(
                me.pos,
                me.view_yaw,
                [me.pos[0] + d[0] * TILE, me.pos[1] + d[1] * TILE],
                0.0,
            ),
            None => toward(me.pos, me.view_yaw, to, stop),
        }
    }

    /// Whether to lob a quick grenade now: its timer is up, one is ready, and a crowd stands ahead.
    fn throw(&mut self, h: &Harvest, p: PlayerId, dt: f32) -> bool {
        self.next_throw -= dt;
        let me = &h.players[p];
        if self.next_throw > 0.0 || me.grenades < 1.0 {
            return false;
        }
        let ahead = h
            .zombies
            .iter()
            .filter(|z| {
                let d = sub(z.pos, me.pos);
                let r = len(d);
                let off = (fm::atan2(d[1], d[0]) - me.view_yaw + PI).rem_euclid(TAU) - PI;
                (THROW_REACH[0]..THROW_REACH[1]).contains(&r) && off.abs() < THROW_CONE
            })
            .count();
        if ahead < THROW_CROWD {
            return false;
        }
        self.next_throw = self.rng.range(THROW_EVERY[0], THROW_EVERY[1]);
        self.throwing = true;
        self.tally.grenades += 1;
        true
    }

    /// Looks at the cards a moment, then steps to the card it drew lots for and takes it with X.
    fn pick(&mut self, selected: usize, open: bool, dt: f32) -> Input {
        if !open {
            return Input::default();
        }
        let rng = &mut self.rng;
        let c = self.cards.get_or_insert_with(|| Cards {
            looked: -rng.range(CARDS_LOOK[0], CARDS_LOOK[1]),
            want: rng.below(3),
            wait: 0.0,
            took: false,
        });
        c.looked += dt;
        c.wait -= dt;
        if c.looked < 0.0 || c.wait > 0.0 {
            return Input::default();
        }
        let b = if selected == c.want {
            self.tally.cards += !c.took as u32;
            (c.took, c.wait) = (true, CARDS_RETRY);
            Buttons::X
        } else {
            c.wait = CARDS_PRESS;
            Buttons::DOWN
        };
        Input {
            held: b,
            pressed: b,
            ..Input::default()
        }
    }
}

/// The level-up on show, as the teammate works through it.
#[derive(Clone, Copy, Debug)]
struct Cards {
    /// Seconds it has looked, from below zero while it reads them.
    looked: f32,
    /// The card it drew lots for, and seconds until its next press.
    want: usize,
    wait: f32,
    /// It pressed X, and waits on the host to show the card taken.
    took: bool,
}

/// One seat's night, as its own device saw it.
#[derive(Clone, Debug, Default)]
pub struct SeatReport {
    /// This device hosted the night.
    pub host: bool,
    /// The seat, over every device.
    pub seat: usize,
    /// Seconds into the night.
    pub secs: f32,
    /// Once the night is over: whether the players made it home.
    pub won: Option<bool>,
    pub kills: u32,
    pub hearts: u32,
    /// Seconds spent leading the dead, and the bites their swarm landed.
    pub led: f32,
    pub bites: u32,
    /// How far the client's predictions of its own player strayed from where the host put it for the same input;
    /// zero on the host.
    pub prediction: Drift,
}

impl Harvest {
    /// This device's first seat's night so far, with how far its predictions strayed.
    pub(crate) fn seat_report(&self, prediction: Drift) -> SeatReport {
        let book = self.juice.tally.book(ME);
        SeatReport {
            host: self.is_host(),
            seat: self.local_seats().first().copied().unwrap_or(ME),
            secs: self.t,
            won: match self.phase {
                Phase::Over { won, .. } => Some(won),
                _ => None,
            },
            kills: self.own_kills(),
            hearts: book.hearts,
            led: book.led,
            bites: book.bites,
            prediction,
        }
    }
}

/// Whether a player could walk the straight line from `from` to `to` without touching anything solid.
fn clear(h: &Harvest, from: [f32; 2], to: [f32; 2]) -> bool {
    let half = crate::tuning::tuning().player_half();
    let d = sub(to, from);
    let n = (len(d) / (TILE * 0.25)).ceil().max(1.0) as u32;
    (1..=n).all(|i| {
        let k = i as f32 / n as f32;
        !h.map.hits(from[0] + d[0] * k, from[1] + d[1] * k, half)
    })
}

/// Walks a player at `from` facing `yaw` to within `stop` of `to`: turning on the spot when it faces well away,
/// else walking as it turns, and once there turning to face it.
fn toward(from: [f32; 2], yaw: f32, to: [f32; 2], stop: f32) -> Input {
    let d = sub(to, from);
    let off = (fm::atan2(d[1], d[0]) - yaw + PI).rem_euclid(TAU) - PI;
    let walk = off.abs() < 1.0 && len(d) > stop;
    Input {
        held: if walk { Buttons::UP } else { Buttons::NONE },
        look: (off * 3.0).clamp(-1.0, 1.0),
        ..Input::default()
    }
}

#[cfg(test)]
impl Harvest {
    /// Clears the farm of zombies and drops for good and stands each player at its spot.
    pub(crate) fn stage_for_test(&mut self, spots: &[[f32; 2]]) {
        self.calm = true;
        self.zombies.clear();
        self.burrowed.clear();
        self.tells.clear();
        self.drops.clear();
        for (pl, &at) in self.players.iter_mut().zip(spots) {
            pl.pos = at;
        }
    }

    pub(crate) fn hurt_for_test(&mut self, p: PlayerId, share: f32) {
        self.players[p].hp = self.players[p].kit.max_hp() * share;
    }

    pub(crate) fn health_for_test(&mut self, at: [f32; 2]) {
        self.drops.push(tests::health_at(at));
    }

    pub(crate) fn zombie_for_test(&mut self, at: [f32; 2]) {
        self.zombies.push(tests::zombie_at(at));
    }

    pub(crate) fn dawn_for_test(&mut self) {
        self.t = dawn();
    }

    pub(crate) fn kills_for_test(&self, p: PlayerId) -> u32 {
        self.juice.tally.sum(p).0
    }

    pub(crate) fn spawn_for_test(&self) -> [f32; 2] {
        self.map.spawn
    }
}

#[cfg(test)]
#[path = "teammate_tests.rs"]
mod tests;
