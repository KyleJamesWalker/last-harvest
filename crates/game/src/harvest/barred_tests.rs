//! Ground nobody walks onto, such as deep water, from every side: who it stops, what crosses it, and what never ends
//! up on it.

use super::map::MapSource;
use super::player::ME;
use super::*;

const DT: f32 = 1.0 / 60.0;

fn at(x: f32, y: f32) -> [f32; 2] {
    [x * TILE, y * TILE]
}

/// An open field 40 by 30 tiles with a river down columns 20 to 22, bridged at row 25 if `bridge`, and the player west
/// of it.
fn river(bridge: bool) -> Harvest {
    let mut h = Harvest::calm_on(3, &MapSource::new("River", [40, 30])).unwrap();
    h.birds.clear();
    h.map
        .bar(|x, y| (20..23).contains(&x) && !(bridge && y == 25));
    h.map.home = at(5.5, 15.5);
    h.me_mut().pos = at(17.5, 15.5);
    h.me_mut().kit.weapons.clear();
    h
}

fn walker(pos: [f32; 2]) -> Zombie {
    Zombie::new(Kind::common(), pos, 1000.0, 1.0, 0.0)
}

fn mole() -> Kind {
    tests::skinny_but(|e| e.burrow = 2.0)
}

fn heart(kind: DropKind, pos: [f32; 2]) -> Drop {
    Drop {
        kind,
        pos,
        z: 0.0,
        vz: 0.0,
        vel: [0.0; 2],
        age: 0.0,
        pulled: None,
        to: ME,
        dog: None,
        hearts: 1,
    }
}

#[test]
fn it_stops_walkers_and_knockback_but_not_shots() {
    let mut h = river(false);
    let half = crate::tuning::tuning().player_half();
    let mut p = h.me().pos;
    for _ in 0..200 {
        p = h.map.slide(p, [2.0, 0.0], half);
    }
    assert!(p[0] < 20.0 * TILE && p[0] > 19.0 * TILE, "{p:?}");
    assert!(!h.map.cover_at(21.0 * TILE, 15.5 * TILE));
    assert!(clear_shot(&h.map, h.me().pos, at(30.5, 15.5)));

    let mut z = walker(at(18.5, 10.5));
    z.push = [900.0, 0.0];
    h.zombies.push(z);
    for _ in 0..60 {
        h.move_zombies(DT, &mut Vec::new());
        assert!(!h.map.barred_at(h.zombies[0].pos), "pushed in");
    }
}

#[test]
fn the_dead_walk_round_by_the_bridge() {
    let mut h = river(true);
    h.zombies.push(walker(at(26.5, 15.5)));
    let mut lowest = 0.0f32;
    for _ in 0..60 * 60 {
        h.move_zombies(DT, &mut Vec::new());
        let p = h.zombies[0].pos;
        assert!(!h.map.barred_at(p));
        lowest = lowest.max(p[1]);
        if len(sub(p, h.me().pos)) < TILE {
            break;
        }
    }
    assert!(lowest > 25.0 * TILE, "over the bridge: {lowest}");
    assert!(len(sub(h.zombies[0].pos, h.me().pos)) < 2.0 * TILE);
}

#[test]
fn nothing_rises_on_it_or_past_it() {
    let mut h = river(false);
    assert!(h.rises_at(at(10.5, 10.5)));
    assert!(!h.rises_at(at(21.5, 10.5)), "on it");
    assert!(!h.rises_at(at(30.5, 10.5)), "cut off by it");
    for _ in 0..200 {
        if let Some(p) = h.ring_spot(ME, None) {
            assert!(p[0] < 20.0 * TILE, "{p:?}");
        }
    }
    assert!(river(true).rises_at(at(30.5, 10.5)), "the bridge joins it");
}

#[test]
fn a_burrower_tunnels_under_it_and_comes_up_on_land() {
    let mut h = river(false);
    h.me_mut().pos = at(18.5, 15.5);
    h.burrowed
        .push(Zombie::new(mole(), at(28.5, 15.5), 1000.0, 0.0, 0.0));
    let mut under = false;
    for _ in 0..60 * 30 {
        h.move_zombies(DT, &mut Vec::new());
        h.tunnel(DT, &mut Vec::new());
        let Some(z) = h.burrowed.first() else { break };
        under |= h.map.barred_at(z.pos);
        assert!(z.rise == 0.0 || !h.map.barred_at(z.pos), "up in the water");
    }
    assert!(under, "it went under");
    assert_eq!(h.zombies.len(), 1, "and came up");
    assert!(h.zombies[0].pos[0] < 20.0 * TILE);
}

#[test]
fn one_still_under_it_never_surfaces_when_the_night_ends() {
    let mut h = river(false);
    for x in [21.5, 12.5] {
        h.burrowed
            .push(Zombie::new(mole(), at(x, 15.5), 1000.0, 0.0, 0.0));
    }
    h.unearth();
    assert_eq!((h.zombies.len(), h.burrowed.len()), (1, 0));
    assert!(!h.map.barred_at(h.zombies[0].pos));
}

#[test]
fn hearts_and_chests_come_ashore_on_the_players_side() {
    let mut h = river(false);
    h.me_mut().pos = at(4.5, 4.5);
    let kinds = [DropKind::Money(1), DropKind::Health, DropKind::Chest];
    for (k, kind) in kinds.into_iter().enumerate() {
        h.drops.push(heart(kind, at(22.5, 10.5 + k as f32)));
    }
    h.drops.push(heart(DropKind::Chest, at(30.5, 10.5)));
    h.drops.push(heart(DropKind::Chest, at(12.5, 10.5)));
    let mut secs = 0;
    while h.drops.iter().any(|d| h.map.stranded(d.pos)) && secs < 600 {
        (0..60).for_each(|_| h.collect(DT, &mut Vec::new()));
        secs += 1;
    }
    assert_eq!(h.drops.len(), 5);
    for d in &h.drops {
        assert!(
            d.pos[0] <= 20.0 * TILE && !h.map.stranded(d.pos),
            "{:?}",
            d.pos
        );
    }
    assert_eq!(h.drops[4].pos, at(12.5, 10.5), "one on land stays put");
}

#[test]
fn a_broken_prop_or_barrel_on_it_never_opens_it() {
    let mut h = river(false);
    let p = at(21.5, 10.5);
    h.map.open(p[0], p[1]);
    assert!(h.map.solid_at(p[0], p[1]) && !h.map.cover_at(p[0], p[1]));
    let half = crate::tuning::tuning().player_half();
    assert!(h.map.hits(p[0], p[1], half));
}

#[test]
fn without_any_every_cell_counts_as_joined() {
    let h = Harvest::calm_on(3, &MapSource::new("Dry", [40, 30])).unwrap();
    assert!(!h.map.has_barred() && h.map.joined(at(1.5, 1.5)));
    assert!(!h.map.stranded(at(0.5, 0.5)));
    assert_eq!(h.map.ashore(at(5.5, 5.5)), None);
}
