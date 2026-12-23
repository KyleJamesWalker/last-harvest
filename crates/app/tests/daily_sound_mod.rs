//! A mod of sounds and texts can't change the daily night, so its runs still post.

mod common;

use last_harvest::pak;
use last_harvest::platform::{self, Call, Hooks, Recorder};
use last_harvest_game::{Game, Input, Scene, data};
use last_harvest_pack as pack;

const DT: f32 = 1.0 / 60.0;

#[test]
fn a_daily_run_with_only_a_sound_mod_is_posted() {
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
    // The base is the build's own, so its rules don't count as the player's.
    let mut base = common::base();
    let tuning = base.iter_mut().find(|(n, _)| n == pack::TUNING).unwrap();
    let text = String::from_utf8(tuning.1.clone()).unwrap();
    assert!(text.contains("\nhp 100 "));
    tuning.1 = text.replacen("\nhp 100 ", "\nhp 1 ", 1).into_bytes();
    pak::install(Some(common::read(&base)), None).unwrap();
    assert_eq!(data::load_report().mods, ["loud.pak"]);
    assert!(!data::load_report().changed_by_player);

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
