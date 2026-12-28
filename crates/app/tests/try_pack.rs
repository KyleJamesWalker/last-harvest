//! `--try`: the night an editor asks for plays its pack alone, and nothing of the player's is touched.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use last_harvest::{pak, trial};
use last_harvest_game::detail::Detail;
use last_harvest_game::replay::Replay;
use last_harvest_game::{Buttons, Game, Input, Save, data};
use last_harvest_pack::{self as pack, card};

type Tree = BTreeMap<String, Vec<u8>>;

const OWN: &str = "music=3\nhow_to_seen=1\nplayer=ann\nmap=home\nmods_off=yard\nrecord.normal=kills:77 nights:2\n";

fn tree(dir: &Path) -> Tree {
    let mut out = Tree::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        if path.is_dir() {
            out.extend(tree(&path));
        } else {
            out.insert(
                path.display().to_string(),
                std::fs::read(&path).unwrap_or_default(),
            );
        }
    }
    out
}

fn manifest(id: &str) -> (String, Vec<u8>) {
    (
        pack::MANIFEST.to_string(),
        pack::mod_manifest(id).into_bytes(),
    )
}

fn player(id: &str, extra: &str) -> Vec<u8> {
    let text = format!("[{id}]\nname {id}\n{extra}");
    let sheet = vec![255; 48 * 80 * 4];
    card::write_as(
        card::Kind::Player,
        &text,
        "",
        Detail::HALF,
        48,
        80,
        5,
        &sheet,
    )
    .unwrap()
}

/// A folder as Play pack leaves it.
fn left(dir: &Path, pack: &common::Files, picks: &str) {
    std::fs::create_dir_all(dir.join(trial::MODS)).unwrap();
    std::fs::write(dir.join(trial::MODS).join("yard.pak"), common::bytes(pack)).unwrap();
    std::fs::write(dir.join(trial::SAVE), picks).unwrap();
}

#[test]
fn a_tried_pack_plays_its_map_and_locked_player_and_leaves_the_players_files_alone() {
    let home = common::isolate("try-player");
    std::fs::write(home.join("save.txt"), OWN).unwrap();
    std::fs::write(home.join("maps/home.map.txt"), common::map("Home")).unwrap();
    std::fs::write(
        home.join("mods/other.pak"),
        common::bytes(&vec![manifest("other")]),
    )
    .unwrap();
    let base = home.join("game_data.pak");
    std::fs::write(&base, common::bytes(&common::base())).unwrap();
    let before = tree(&home);

    // The game itself, on a pack it refuses, so it opens no window.
    let bad = common::temp_dir("try-refused");
    let tuning = (pack::TUNING.to_string(), b"[nonsense\n".to_vec());
    left(&bad, &vec![manifest("yard"), tuning], "map=yard\n");
    let run = Command::new(env!("CARGO_BIN_EXE_last-harvest"))
        .arg("--try")
        .arg(&bad)
        .env("LAST_HARVEST_PAK", &base)
        .env("LAST_HARVEST_SAVE", home.join("save.txt"))
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(1));
    let why = std::fs::read_to_string(bad.join(trial::PROBLEMS)).unwrap();
    assert!(why.starts_with("yard.pak: tuning.txt"), "{why}");
    assert_eq!(tree(&home), before);
    std::fs::remove_dir_all(&bad).unwrap();

    let dir = common::temp_dir("try-good");
    let files = vec![
        manifest("yard"),
        ("maps/yard.map.txt".into(), common::map("Yard")),
        (
            "players/jo.player.png".into(),
            player("jo", "unlock dawns 9\n"),
        ),
        ("players/bad.player.png".into(), b"nope".to_vec()),
    ];
    left(&dir, &files, "map=yard\nplayer=jo\n");
    trial::set_up(dir.clone(), &home.join("save.txt"));
    trial::report(pak::install(Some(common::read(&common::base())), None)).expect("it loads");
    assert_eq!(data::load_report().mods, ["yard.pak"]);
    let said = std::fs::read_to_string(dir.join(trial::PROBLEMS)).unwrap();
    assert!(
        said.starts_with("bad.player.png: ") && said.lines().count() == 1,
        "{said}"
    );
    assert_eq!(last_harvest::player_home().as_deref(), Some(&*dir));

    let mut game = Game::new(1);
    game.record_replays(Vec::new());
    let picks = Save::parse(&std::fs::read_to_string(dir.join(trial::SAVE)).unwrap());
    trial::start(&mut game, &picks);
    for _ in 0..120 {
        game.update(&Input::default(), 1.0 / 60.0);
    }
    assert!(game.in_run());
    let save = game.save();
    assert_eq!((save.music, save.mods_off.keys().count()), (3, 0));
    assert!(last_harvest_game::Difficulty::all().all(|d| save.records(d).kills == 0));
    let night = Replay::read(&game.end_replays()[0]).unwrap().setup;
    assert_eq!((&night.map[..], &night.look[..]), ("yard", "jo"));

    // Again from the title, as after dying: still the pack's map and player.
    game.open(last_harvest_game::Scene::Title);
    for pressed in [Buttons::A, Buttons::A] {
        game.update(
            &Input {
                pressed,
                ..Input::default()
            },
            1.0 / 60.0,
        );
    }
    assert!(
        game.in_run(),
        "nothing is locked and no page stands in the way"
    );
    assert_eq!(tree(&home), before);
    for d in [home, dir] {
        std::fs::remove_dir_all(d).unwrap();
    }
}
