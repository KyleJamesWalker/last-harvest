//! A daily night played with a mod that may change it keeps its score on the device and says why.

mod common;

use last_harvest::pak;
use last_harvest::platform::{self, Call, Hooks, Recorder};
use last_harvest_game::{Game, Input, Scene, data};
use last_harvest_pack as pack;

const DT: f32 = 1.0 / 60.0;

#[test]
fn a_daily_run_with_a_mod_that_changes_it_is_kept_but_not_posted() {
    let dir = common::isolate("daily-mods");
    let frail = vec![
        (
            pack::MANIFEST.to_string(),
            pack::mod_manifest("frail").into_bytes(),
        ),
        (pack::TUNING.to_string(), b"[player]\nhp 1\n".to_vec()),
    ];
    std::fs::write(dir.join("mods/frail.pak"), common::bytes(&frail)).unwrap();
    pak::install(Some(common::read(&common::base())), None).unwrap();
    assert!(data::load_report().changed_by_player);

    let seen = Recorder::new();
    let mut hooks = Hooks::new(Box::new(seen.clone()), None);
    let mut game = Game::new(1);
    platform::serve(&mut game, &mut hooks, DT);
    game.open(Scene::Daily);
    let ended = (0..60 * 120).any(|_| {
        game.update(&Input::default(), DT);
        platform::serve(&mut game, &mut hooks, DT);
        game.daily_best().is_some()
    });
    assert!(ended, "the run ends and is the day's best here");
    platform::serve(&mut game, &mut hooks, DT);
    let calls = seen.calls();
    assert!(calls.iter().any(|c| matches!(c, Call::FetchDaily(_))));
    assert!(
        !calls.iter().any(|c| matches!(c, Call::SubmitDaily(..))),
        "{calls:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
