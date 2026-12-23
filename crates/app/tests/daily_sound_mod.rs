//! A mod of sounds and texts can't change the daily night, so its runs still post, as do those with the
//! build's own content.

mod common;

use last_harvest::pak;
use last_harvest::platform::{self, Call, Hooks, Recorder};
use last_harvest_game::{Game, Input, Scene, data};
use last_harvest_pack as pack;

const DT: f32 = 1.0 / 60.0;

#[test]
fn a_daily_run_with_only_a_sound_mod_and_the_builds_content_is_posted() {
    let dir = common::isolate("daily-sound-mod");
    let loud = vec![
        (
            pack::MANIFEST.to_string(),
            pack::mod_manifest("loud").into_bytes(),
        ),
        ("sounds/shot.ogg".to_string(), b"a".to_vec()),
        ("notes.md".to_string(), b"read by nothing".to_vec()),
    ];
    std::fs::write(dir.join("mods/loud.pak"), common::bytes(&loud)).unwrap();
    // Content that comes with the build changes the night for everyone who has it.
    let content = vec![
        (
            pack::MANIFEST.to_string(),
            pack::mod_manifest("extra").into_bytes(),
        ),
        (pack::TUNING.to_string(), b"[player]\nhp 1\n".to_vec()),
    ];
    let path = dir.join("content.pak");
    std::fs::write(&path, common::bytes(&content)).unwrap();
    // SAFETY: this file is its own process with one test, and nothing else reads the environment yet.
    unsafe { std::env::set_var("LAST_HARVEST_CONTENT", &path) };
    pak::install(Some(common::read(&common::base())), None).unwrap();
    assert_eq!(data::load_report().mods, ["loud.pak"]);
    assert!(data::load_report().layer.is_some());
    // A store build carries its content, so content the environment names there is the player's own change.
    let store = cfg!(feature = "store");
    assert_eq!(data::load_report().changed_by_player, store);
    if store {
        return std::fs::remove_dir_all(dir).unwrap();
    }

    let seen = Recorder::new();
    let mut hooks = Hooks::new(Box::new(seen.clone()), None);
    let mut game = Game::new(1);
    platform::serve(&mut game, &mut hooks, DT);
    game.open(Scene::Daily);
    let posted = (0..60 * 120).any(|_| {
        game.update(&Input::default(), DT);
        platform::serve(&mut game, &mut hooks, DT);
        let calls = seen.calls();
        calls.iter().any(|c| matches!(c, Call::SubmitDaily(..)))
    });
    assert!(posted);
    std::fs::remove_dir_all(dir).unwrap();
}
