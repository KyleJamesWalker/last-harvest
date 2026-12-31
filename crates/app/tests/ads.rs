//! A platform with ads: one between runs once a few have ended, standing the game still until it closes, and none for a
//! player who paid to remove them.

use last_harvest::platform::{self, Ad, AdState, Call, Hooks, Recorder};
use last_harvest_game::{Buttons, Consent, Game, Input, Save};

fn frame(game: &mut Game, hooks: &mut Hooks, pressed: Buttons) {
    let input = Input {
        pressed,
        ..Default::default()
    };
    game.update(&input, 1.0 / 30.0);
    platform::serve(game, hooks, 1.0 / 30.0);
}

fn ads(seen: &Recorder) -> Vec<Ad> {
    let shown = |c| match c {
        Call::ShowAd(ad) => Some(ad),
        _ => None,
    };
    seen.calls().into_iter().filter_map(shown).collect()
}

/// Plays a run to its end, resting when asked to rise, and leaves its last screen for a new one.
fn lose(game: &mut Game, hooks: &mut Hooks) {
    let runs = game.save().runs().count();
    for i in 0..60_000 {
        if game.save().runs().count() > runs {
            break;
        }
        let press = if i % 30 == 0 { Buttons::X } else { Buttons::B };
        frame(game, hooks, if i % 15 == 0 { press } else { Buttons::NONE });
    }
    assert!(
        game.save().runs().count() > runs,
        "the run ended: {}",
        game.summary()
    );
    for _ in 0..300 {
        frame(game, hooks, Buttons::NONE);
    }
    frame(game, hooks, Buttons::A);
    frame(game, hooks, Buttons::NONE);
}

fn play(removed: bool) -> (Game, Hooks, Recorder) {
    let seen = Recorder::new();
    seen.set_ads(Some(AdState {
        removed,
        reward: false,
        between: true,
    }));
    let mut hooks = Hooks::new(Box::new(seen.clone()), None);
    let mut game = Game::new(1);
    game.load(Save {
        metrics: Consent::No,
        how_to_seen: true,
        ad_runs: 2,
        ..Save::default()
    });
    frame(&mut game, &mut hooks, Buttons::NONE);
    frame(&mut game, &mut hooks, Buttons::A);
    frame(&mut game, &mut hooks, Buttons::A);
    assert!(game.in_run(), "{}", game.summary());
    (game, hooks, seen)
}

#[test]
fn an_ad_shows_after_every_second_run_past_the_first_two_and_the_night_waits_for_it() {
    let (mut game, mut hooks, seen) = play(false);
    lose(&mut game, &mut hooks);
    assert_eq!((game.save().ad_runs, ads(&seen)), (3, vec![]));
    lose(&mut game, &mut hooks);
    assert_eq!((game.save().ad_runs, ads(&seen)), (4, vec![Ad::Between]));
    let waiting = game.summary();
    for _ in 0..60 {
        frame(&mut game, &mut hooks, Buttons::NONE);
    }
    assert_eq!(game.summary(), waiting, "the new night waits under the ad");
    seen.close_ad(false);
    for _ in 0..90 {
        frame(&mut game, &mut hooks, Buttons::NONE);
    }
    assert_ne!(game.summary(), waiting);
}

#[test]
fn a_player_who_paid_sees_no_ads() {
    let (mut game, mut hooks, seen) = play(true);
    lose(&mut game, &mut hooks);
    lose(&mut game, &mut hooks);
    assert_eq!((game.save().ad_runs, ads(&seen)), (2, vec![]));
}
