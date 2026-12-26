//! A pack's planted charge through whole nights, in a process of its own: installing reads the game's data once.

use std::sync::Once;

use last_harvest_game::data::{self, Data};
use last_harvest_game::online::{NetSim, net_sim};
use last_harvest_game::replay::{self, Replay};
use last_harvest_game::sandbox::{self, Night, Plan, Walk};

const CHARGE: &str = "
[charge]
name      Charge
kind      weapon
icon      WHITE
does      mine
max       4
cooldown  2 1.8 1.6 1.4
damage    60 70 80 90
area      40 44 48 52
range     18
count     2 3 4 5
duration  12
arm       0.4
";

fn plan(build: &str) -> Plan {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let own = last_harvest_game::built_in_table("powerups.txt").unwrap();
        let notes = data::install(Data {
            powerups: Some(format!("{own}{CHARGE}")),
            ..Data::default()
        })
        .unwrap();
        assert_eq!(notes, Vec::<String>::new());
    });
    Plan {
        walk: Walk::Avoid,
        until: Some(120.0),
        ..Plan::new(sandbox::parse_build(build).unwrap())
    }
}

fn blown(n: &Night) -> (u32, f32) {
    n.lines
        .iter()
        .find(|l| l.id == "charge")
        .map_or((0, 0.0), |l| (l.kills, l.useful))
}

#[test]
fn a_night_of_mines_kills_and_replays_the_same_for_one_player_and_for_two() {
    for players in [1, 2] {
        let n = sandbox::night(&Plan {
            players,
            record: Some(vec![("game".into(), "test".into())]),
            ..plan("charge:4")
        });
        let (kills, useful) = blown(&n);
        assert!(kills > 10 && useful > 0.0, "{players}: {kills} {useful}");
        let r = Replay::read(n.replay.as_ref().unwrap()).unwrap();
        let out = replay::play(&r, &mut replay::Nothing);
        assert_eq!(out.drift, None, "{players} players");
        assert_eq!((out.kills, out.level), (n.kills, n.level));
    }
}

#[test]
fn a_client_of_a_night_of_mines_keeps_close_to_the_host() {
    let r = net_sim(
        &Plan {
            until: Some(40.0),
            ..plan("charge:4")
        },
        NetSim {
            loss: 0.1,
            latency_ms: 60,
            jitter_ms: 20,
        },
    );
    assert_eq!(r.undecodable, 0);
    assert!(r.events_in_order && r.events_delivered > 0);
}
