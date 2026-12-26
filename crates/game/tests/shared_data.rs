//! Plays with a host's data in place of the game's own and goes back, in a process of its own: installing reads the
//! game's data once and for good.

use last_harvest_game::data::{self, Card, Data, FarmFile, MapFile};
use last_harvest_game::{
    Frame, Input, built_in_table, farm_ids, kill_sounds, player_looks, replay, weapon_levels,
    weapons,
};

fn card(name: &str, text: &str, shade: u8) -> Card {
    Card {
        detail: last_harvest_game::detail::Detail::HALF,
        worn: String::new(),
        name: name.into(),
        text: text.into(),
        frame: [16, 16],
        sheet: vec![shade; 16 * 3 * 16 * 5 * 4],
    }
}

fn hash(text: &str) -> u64 {
    replay::fingerprint([text.as_bytes()])
}

/// Everything the game reads its rules, words and pictures through, and a night played and drawn with them.
fn everything() -> Vec<(&'static str, u64)> {
    let setup = replay::Setup {
        map: "field".into(),
        start_t: 200.0,
        bots: 1,
        ..replay::Setup::night(7)
    };
    let mut h = setup.build();
    let mut drawn = String::new();
    for tick in 0..240 {
        h.update(&Input::default(), 1.0 / 60.0, &mut Vec::new());
        if tick % 60 == 0 {
            let mut f = Frame::default();
            h.draw(&mut f, false);
            drawn += &format!("{f:?}");
        }
    }
    vec![
        ("data", data::fingerprint().unwrap()),
        ("atlas", replay::fingerprint([&*data::atlas()])),
        ("zombies", hash(&kill_sounds().collect::<String>())),
        ("weapons", hash(&format!("{:?}", weapons()))),
        ("pistol", {
            let levels = weapon_levels(&data::powerups(), "pistol").unwrap();
            hash(&format!("{:?}", levels.stats))
        }),
        (
            "players",
            hash(
                &player_looks()
                    .iter()
                    .map(|l| l.id.as_str())
                    .collect::<String>(),
            ),
        ),
        (
            "maps",
            hash(
                &data::maps()
                    .iter()
                    .map(|m| m.id.as_str())
                    .collect::<String>(),
            ),
        ),
        ("farms", hash(&farm_ids().concat())),
        ("night", hash(&h.summary())),
        ("drawn", hash(&drawn)),
    ]
}

fn map(file: &str, code: char) -> MapFile {
    let rows: String = (0..24)
        .map(|_| format!("{}\n", code.to_string().repeat(32)))
        .collect();
    MapFile {
        file: file.into(),
        text: format!("name Field\nsize 32 24\nspawn 16 12\nhome 16 11\nground\n{rows}props\n"),
    }
}

/// The game's own data: a card and a map of the player's.
fn own() -> Data {
    Data {
        cards: vec![card(
            "mine.enemy.png",
            "[mine]\nname Mine\nsound kill-mine\n",
            200,
        )],
        maps: vec![map("field.map.txt", '.')],
        ..Data::default()
    }
}

/// A host's: more of everything, before the player's own.
fn shared() -> Data {
    let mine = own();
    let table = |file: &str, more: &str| Some(format!("{}\n{more}", built_in_table(file).unwrap()));
    Data {
        cards: vec![card(
            "test_a.enemy.png",
            "[test_a]\nname Test A\nsound kill-test_a\nchance 1\n",
            255,
        )]
        .into_iter()
        .chain(mine.cards)
        .collect(),
        players: vec![card("test_p.player.png", "[test_p]\nname Test P\n", 255)],
        powerups: table(
            "powerups.txt",
            "[test_w]\nname Test W\nkind weapon\nicon WHITE\ndoes blade\n",
        ),
        ground: table("ground.txt", "[x]\nname Ash\nart DIRT_TUFTS\ncell open\n"),
        farms: vec![FarmFile {
            id: "test_f".into(),
            farm: built_in_table("farm.txt").map(String::from),
            ground: None,
        }],
        tuning: Some("[player]\nhp 150\n".into()),
        strings: Some("[menu]\nonline Test words\n".into()),
        maps: vec![map("test_m.map.txt", 'x'), map("field.map.txt", 'x')],
        ..Data::default()
    }
}

#[test]
fn a_hosts_data_plays_in_place_of_the_games_own_and_leaves_no_trace() {
    assert_eq!(data::install(own()).unwrap(), Vec::<String>::new());
    assert!(data::install(own()).is_err(), "the game's own goes in once");
    let before = everything();
    assert_eq!(data::set_number(), 0);

    for round in 1..=3 {
        let expected = data::print_of(&shared());
        assert_eq!(
            data::share(shared(), Vec::new(), None).unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(data::fingerprint(), Some(expected), "as the host's");
        assert_eq!((data::is_shared(), data::set_number()), (true, round));
        assert!(kill_sounds().any(|s| s == "kill-test_a"));
        assert!(player_looks().iter().any(|l| l.id == "test_p"));
        assert!(weapon_levels(&data::powerups(), "test_w").is_ok());
        assert_eq!(farm_ids(), ["test_f"]);
        assert_eq!(data::maps().len(), 2);
        let with = everything();
        for (own, theirs) in before.iter().zip(&with).filter(|(o, _)| o.0 != "pistol") {
            assert_ne!(own, theirs, "round {round}");
        }

        data::drop_shared();
        assert_eq!((data::is_shared(), data::set_number()), (false, 0));
        assert!(!kill_sounds().any(|s| s == "kill-test_a"));
        assert!(weapon_levels(&data::powerups(), "test_w").is_err());
        assert_eq!(everything(), before, "round {round}");
    }

    let bad = Data {
        atlas: Some(vec![0; 4].into()),
        ..shared()
    };
    assert!(data::share(bad, Vec::new(), None).is_err());
    assert!(!data::is_shared(), "a set that won't go in leaves the own");
    assert_eq!(everything(), before);
    assert_eq!(data::problems(), None, "a host's problems aren't kept");
}
