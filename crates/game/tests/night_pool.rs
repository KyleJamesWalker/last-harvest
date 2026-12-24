//! A pack's night pool, in a process of its own: installing reads the game's data once.

use std::collections::BTreeSet;

use last_harvest_game::data::{self, Data};
use last_harvest_game::replay::{self, Replay};
use last_harvest_game::sandbox::{self, Pick, Plan, Walk};

#[test]
fn a_night_dealt_from_its_pool_keeps_to_it_and_replays_the_same() {
    data::install(Data {
        tuning: Some("[levelup]\nnight_pool 3\n".into()),
        ..Data::default()
    })
    .unwrap();
    let build = sandbox::parse_build("pistol,knife").unwrap();
    let mut every = BTreeSet::new();
    for seed in 1..=6 {
        // Two nights can draw the same pool.
        if seed > 2 && every.len() > 3 {
            break;
        }
        let n = sandbox::night(&Plan {
            seed,
            pick: Pick::Random,
            walk: Walk::Avoid,
            until: Some(90.0),
            record: Some(vec![("game".into(), "test".into())]),
            ..Plan::new(build.clone())
        });
        let held: BTreeSet<usize> = build
            .iter()
            .map(|&(d, _)| d)
            .chain(n.took.iter().map(|t| t.up))
            .collect();
        assert!(
            n.took.len() >= 3 && held.len() <= 3,
            "seed {seed} took {} cards from {} powerups",
            n.took.len(),
            held.len()
        );
        every.extend(held);
        let r = Replay::read(n.replay.as_ref().unwrap()).unwrap();
        let out = replay::play(&r, &mut replay::Nothing);
        assert_eq!(out.drift, None, "seed {seed}");
        assert_eq!((out.kills, out.level), (n.kills, n.level), "seed {seed}");
    }
    assert!(every.len() > 3, "each seed draws its own pool: {every:?}");
}
