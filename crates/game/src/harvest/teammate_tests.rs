use super::super::map::MapSource;
use super::super::{Drop, Kind, Zombie};
use super::*;

const DT: f32 = 1.0 / 60.0;
const MIDDLE: [f32; 2] = [20.5 * TILE, 20.5 * TILE];

/// A quiet open farm with the teammate in seat 0 and another player standing `gap` to its east.
fn pair(gap: f32) -> Harvest {
    let mut h = Harvest::calm_on(3, &MapSource::new("Open", [40, 40]))
        .unwrap()
        .with_players(2);
    h.birds.clear();
    h.players[ME].pos = MIDDLE;
    h.players[ME].view_yaw = 0.0;
    h.players[1].pos = [MIDDLE[0] + gap, MIDDLE[1]];
    for p in &mut h.players {
        p.kit.weapons.clear();
    }
    h
}

/// Plays `secs` with the teammate in seat 0 and the other player standing still: the rules it used, in order.
fn play(h: &mut Harvest, t: &mut Teammate, secs: f32) -> Vec<Rule> {
    let mut rules = Vec::new();
    let mut sounds = Vec::new();
    for _ in 0..(secs / DT) as u32 {
        let (input, rule) = t.play(h, DT);
        if rules.last() != Some(&rule) {
            rules.push(rule);
        }
        h.update(&input, DT, &mut sounds);
        sounds.clear();
    }
    rules
}

fn apart(h: &Harvest) -> f32 {
    len(sub(h.players[ME].pos, h.players[1].pos))
}

pub(super) fn health_at(pos: [f32; 2]) -> Drop {
    Drop {
        kind: DropKind::Health,
        pos,
        z: 0.0,
        vz: 0.0,
        vel: [0.0; 2],
        age: 1.0,
        pulled: None,
        to: ME,
        dog: None,
        hearts: 1,
    }
}

pub(super) fn zombie_at(pos: [f32; 2]) -> Zombie {
    let mut z = Zombie::new(Kind::common(), pos, 1000.0, 1.0, 0.0);
    z.id = 1;
    z
}

#[test]
fn a_teammate_far_from_the_others_walks_back_to_them() {
    let mut h = pair(12.0 * TILE);
    let mut t = Teammate::new(1);
    let rules = play(&mut h, &mut t, 6.0);
    assert_eq!(rules.first(), Some(&Rule::Regroup));
    assert!(
        apart(&h) < LEASH,
        "back beside them: {} px apart",
        apart(&h)
    );
}

#[test]
fn a_teammate_beside_the_others_roams_on_its_own() {
    let mut h = pair(2.0 * TILE);
    let mut t = Teammate::new(1);
    let rules = play(&mut h, &mut t, 0.5);
    assert_eq!(rules, vec![Rule::Roam]);
}

#[test]
fn a_teammate_turns_on_a_zombie_at_another_players_side() {
    let mut h = pair(5.0 * TILE);
    let z = [h.players[1].pos[0], h.players[1].pos[1] + 2.0 * TILE];
    h.zombies.push(zombie_at(z));
    let mut t = Teammate::new(1);
    let (input, rule) = t.play(&h, DT);
    assert_eq!(rule, Rule::Defend);
    assert!(
        input.look > 0.0,
        "turns toward the zombie, south-east of it"
    );
}

#[test]
fn a_teammate_leaves_a_health_drop_to_a_more_hurt_player() {
    let mut h = pair(5.0 * TILE);
    let full = h.players[ME].kit.max_hp();
    h.players[ME].hp = full * 0.5;
    h.players[1].hp = full * 0.25;
    let at = [MIDDLE[0] + 2.5 * TILE, MIDDLE[1]];
    h.drops.push(health_at(at));
    let mut t = Teammate::new(1);
    let (_, rule) = t.play(&h, DT);
    assert_eq!(rule, Rule::Yield);
    play(&mut h, &mut t, 1.0);
    assert!(
        len(sub(h.players[ME].pos, at)) > h.players[ME].kit.magnet(),
        "it keeps out of the drop's reach"
    );
    assert_eq!(h.players[ME].hp, full * 0.5, "and doesn't take it");
}

#[test]
fn a_hurt_teammate_takes_a_health_drop_nobody_needs_more() {
    let mut h = pair(3.0 * TILE);
    let full = h.players[ME].kit.max_hp();
    h.players[ME].hp = full * 0.25;
    h.drops.push(health_at([MIDDLE[0], MIDDLE[1] - 7.0 * TILE]));
    let mut t = Teammate::new(1);
    let rules = play(&mut h, &mut t, 6.0);
    assert_eq!(rules.first(), Some(&Rule::Heal));
    assert!(h.players[ME].hp > full * 0.25, "it picked the drop up");
}

#[test]
fn a_teammate_at_full_health_leaves_a_drop_to_anyone_hurt() {
    let mut h = pair(10.0 * TILE);
    let full = h.players[ME].kit.max_hp();
    h.players[1].hp = full * 0.9;
    h.drops.push(health_at([MIDDLE[0] + 2.0 * TILE, MIDDLE[1]]));
    let mut t = Teammate::new(1);
    assert_eq!(t.play(&h, DT).1, Rule::Yield);
}

#[test]
fn at_dawn_a_teammate_waits_for_one_far_behind_then_heads_home() {
    let mut h = pair(-12.0 * TILE);
    h.map.home = [MIDDLE[0] + 10.0 * TILE, MIDDLE[1]];
    h.t = dawn();
    let mut t = Teammate::new(1);
    assert_eq!(t.play(&h, DT).1, Rule::Wait);
    h.players[1].pos = [MIDDLE[0] - 2.0 * TILE, MIDDLE[1]];
    let before = len(sub(h.map.home, h.players[ME].pos));
    let rules = play(&mut h, &mut t, 2.0);
    assert_eq!(rules.first(), Some(&Rule::Home));
    assert!(len(sub(h.map.home, h.players[ME].pos)) < before - 40.0);
}

#[test]
fn at_dawn_a_teammate_stops_waiting_after_a_while() {
    let mut h = pair(-12.0 * TILE);
    h.map.home = [MIDDLE[0] + 10.0 * TILE, MIDDLE[1]];
    h.t = dawn();
    let mut t = Teammate::new(1);
    let mut rules = Vec::new();
    for _ in 0..((DAWN_WAIT + 1.0) / DT) as u32 {
        rules.push(t.play(&h, DT).1);
        h.t += DT;
    }
    assert_eq!(rules.first(), Some(&Rule::Wait));
    assert_eq!(rules.last(), Some(&Rule::Home));
}

#[test]
fn a_teammate_steps_to_the_card_it_drew_and_takes_it_with_x() {
    let mut h = pair(2.0 * TILE);
    h.xp = h.next_xp;
    h.level_up(&mut Vec::new(), &mut super::super::Flow::default());
    let mut t = Teammate::new(5);
    let mut presses = Vec::new();
    let mut sounds = Vec::new();
    for _ in 0..(6.0 / DT) as u32 {
        let (input, rule) = t.play(&h, DT);
        if rule == Rule::Cards && input.pressed != Buttons::NONE {
            presses.push(input.pressed);
        }
        h.update(&input, DT, &mut sounds);
        if t.tally.cards > 0 && matches!(h.phase, Phase::Playing) {
            break;
        }
    }
    assert!(
        matches!(h.phase, Phase::Playing),
        "it picked a card and play went on"
    );
    assert_eq!(presses.last(), Some(&Buttons::X));
    assert!(
        presses[..presses.len() - 1]
            .iter()
            .all(|&b| b == Buttons::DOWN)
    );
    assert_eq!(t.tally.cards, 1);
}

#[test]
fn the_same_seed_and_night_give_the_same_buttons() {
    let run = |seed: u64| {
        let mut h = Harvest::sized(9, [48, 36]).with_players(2);
        let mut t = Teammate::new(seed);
        let mut other = Teammate::new(seed + 100);
        let mut sounds = Vec::new();
        let mut inputs = Vec::new();
        for _ in 0..(40.0 / DT) as u32 {
            let (input, _) = t.play(&h, DT);
            let (theirs, _) = other.step(&h, 1, DT);
            h.steer(1, theirs);
            inputs.push(InputKey::of(&input));
            h.update(&input, DT, &mut sounds);
            sounds.clear();
        }
        (inputs, t.tally)
    };
    let (a, tally) = run(1);
    assert_eq!(a, run(1).0);
    assert!(tally.secs.iter().sum::<f32>() > 39.0);
}

/// An input's buttons and turn, for comparing runs.
#[derive(Debug, PartialEq)]
struct InputKey(u32, u32, i32);

impl InputKey {
    fn of(i: &Input) -> Self {
        InputKey(i.held.0, i.pressed.0, (i.look * 1000.0) as i32)
    }
}

#[test]
fn a_fallen_teammate_counts_the_fall_once() {
    let mut h = pair(2.0 * TILE);
    let mut t = Teammate::new(1);
    t.play(&h, DT);
    h.players[ME].down = Some(0.0);
    t.play(&h, DT);
    t.play(&h, DT);
    assert_eq!(t.tally.falls, 1);
}

#[test]
fn a_teammate_fighting_beside_a_hurt_player_still_leaves_them_the_health_drop() {
    let mut h = pair(4.0 * TILE);
    let full = h.players[ME].kit.max_hp();
    h.players[ME].hp = full * 0.5;
    h.players[1].hp = full * 0.25;
    h.zombies
        .push(zombie_at([MIDDLE[0] + 4.0 * TILE, MIDDLE[1] + 2.0 * TILE]));
    h.drops.push(health_at([MIDDLE[0] + 1.5 * TILE, MIDDLE[1]]));
    let mut t = Teammate::new(1);
    assert_eq!(t.play(&h, DT).1, Rule::Yield);
}

/// How a local bot kept with a human over a night: share of the time within `LEASH`, and its rule tally.
struct Kept {
    near: f32,
    secs: f32,
    /// Tiles apart, sorted, one per counted tick; and the longest stretch beyond the leash, in seconds.
    gaps: Vec<f32>,
    longest_out: f32,
    grenades: u32,
    levels: u32,
    tally: Tally,
    kills: u32,
    home: bool,
}

/// A night on a generated farm with an undying human in seat 0 who stands, or walks a loop round the spawn, and a
/// local bot in seat 1 with a view of its own.
fn kept(seed: u64, walking: bool, secs: f32) -> Kept {
    kept_by(seed, walking, secs, None)
}

fn kept_by(
    seed: u64,
    walking: bool,
    secs: f32,
    brain: Option<super::super::player::Brain>,
) -> Kept {
    let mut h = Harvest::new(seed).with_bots(1).with_views(2);
    if let Some(b) = brain {
        h.bots[0].1 = b;
    }
    h.undying = true;
    let centre = h.players[ME].pos;
    let (mut near, mut total) = (0.0, 0.0);
    let (mut gaps, mut out, mut longest_out) = (Vec::new(), 0.0f32, 0.0f32);
    let levels0: u32 = h.players[1].kit.weapons.iter().map(|w| w.level).sum();
    let mut sounds = Vec::new();
    let mut flip = false;
    // A whole night runs on into the morning to see the bot home.
    let end = if secs >= dawn() { dawn() + 90.0 } else { secs };
    for _ in 0..(end * 3.0 / DT) as u32 {
        if matches!(h.phase, Phase::Over { .. }) || h.t >= end {
            break;
        }
        flip = !flip;
        let me = &h.players[ME];
        let input = match h.phase {
            Phase::LevelUp { .. } if flip => Input {
                held: Buttons::X,
                pressed: Buttons::X,
                ..Input::default()
            },
            Phase::Playing if walking && h.t < secs => {
                let a = h.t * 0.08;
                let at = [
                    centre[0] + fm::cos(a) * 8.0 * TILE,
                    centre[1] + fm::sin(a) * 8.0 * TILE,
                ];
                toward(me.pos, me.view_yaw, at, 0.0)
            }
            _ => Input::default(),
        };
        if matches!(h.phase, Phase::Playing) && h.t < secs.min(dawn()) && h.players[1].alive() {
            total += DT;
            let gap = len(sub(h.players[1].pos, h.players[ME].pos));
            gaps.push(gap / TILE);
            if gap < LEASH {
                near += DT;
                out = 0.0;
            } else {
                out += DT;
                longest_out = longest_out.max(out);
            }
        }
        h.update(&input, DT, &mut sounds);
        sounds.clear();
    }
    let t = match h.bots.first() {
        Some((_, super::super::player::Brain::Mate(t))) => t.as_ref().clone(),
        _ => Teammate::new(0),
    };
    gaps.sort_by(f32::total_cmp);
    let levels: u32 = h.players[1].kit.weapons.iter().map(|w| w.level).sum();
    Kept {
        near,
        secs: total,
        gaps,
        longest_out,
        grenades: t.tally.grenades,
        levels: levels - levels0,
        tally: t.tally.clone(),
        kills: h.kills_for_test(1),
        home: matches!(h.phase, Phase::Over { won: true, .. }),
    }
}

#[test]
#[ignore = "a measurement: cargo test --release -- --ignored --nocapture local_bot_report"]
fn local_bot_report() {
    for (walker, walking) in [(false, false), (false, true), (true, false), (true, true)] {
        for seed in 1..=4 {
            let brain = walker.then(|| {
                super::super::player::Brain::Walker(super::super::sandbox::Bot::new(
                    super::super::sandbox::Walk::Avoid,
                    0.25,
                    0.0,
                    12.0,
                ))
            });
            let k = kept_by(seed, walking, dawn(), brain);
            let rules: Vec<String> = Rule::ALL
                .iter()
                .zip(k.tally.secs)
                .filter(|(_, s)| *s > 0.5)
                .map(|(r, s)| format!("{}={:.0}", r.name(), s))
                .collect();
            let q = |f: f32| {
                k.gaps
                    .get((k.gaps.len() as f32 * f) as usize)
                    .copied()
                    .unwrap_or(0.0)
            };
            println!(
                "walker={walker} walking={walking} seed={seed} near={:.0}% of {:.0}s median={:.1} p90={:.1} longest_out={:.0}s grenades={} levels+{} kills={} falls={} home={} {}",
                100.0 * k.near / k.secs.max(1.0),
                k.secs,
                q(0.5),
                q(0.9),
                k.longest_out,
                k.grenades,
                k.levels,
                k.kills,
                k.tally.falls,
                k.home,
                rules.join(" ")
            );
        }
    }
}

#[test]
fn a_local_bot_keeps_with_a_human_standing_and_fights_beside_them() {
    let k = kept(2, false, 60.0);
    assert!(k.near > 0.9 * k.secs, "{} of {} s near", k.near, k.secs);
    assert!(k.tally.secs[5] > 5.0, "defended: {:?}", k.tally.secs);
}

#[test]
fn a_local_bot_keeps_with_a_human_walking_a_loop() {
    let k = kept(3, true, 60.0);
    assert!(k.near > 0.9 * k.secs, "{} of {} s near", k.near, k.secs);
    assert!(k.longest_out < 5.0, "{} s off the leash", k.longest_out);
}
