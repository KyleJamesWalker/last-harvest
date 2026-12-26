//! Play's page with locked player cards, in a process of its own: installing reads the game's data once.

use std::sync::{Mutex, MutexGuard, Once, PoisonError};

use last_harvest_game::data::{self, Card, Data};
use last_harvest_game::{Buttons, Difficulty, Frame, Game, Input, Language, Save, Shape};

/// Held by each test, as the language is the process's.
static ONE: Mutex<()> = Mutex::new(());

fn card(name: &str, text: &str) -> Card {
    Card {
        detail: last_harvest_game::detail::Detail::HALF,
        worn: String::new(),
        name: name.into(),
        text: text.into(),
        frame: [16, 16],
        sheet: vec![255; 16 * 3 * 16 * 5 * 4],
    }
}

fn set_up() -> MutexGuard<'static, ()> {
    static INSTALL: Once = Once::new();
    let held = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    INSTALL.call_once(|| {
        let notes = data::install(Data {
            players: vec![
                card(
                    "jo.player.png",
                    "[jo]\nname Jo\nabout Up with the sun.\nunlock dawns 2\n",
                ),
                card(
                    "kd.player.png",
                    "[kd]\nname Kuldeep\nabout Never late.\nunlock nights 5\n",
                ),
            ],
            ..Data::default()
        })
        .unwrap();
        assert_eq!(notes, Vec::<String>::new());
    });
    held
}

/// A game on Play's page, its save changed by `with`.
fn play_page(players: usize, with: impl FnOnce(&mut Save)) -> Game {
    let mut save = Save {
        how_to_seen: true,
        language: Language::new("en"),
        ..Save::default()
    };
    with(&mut save);
    let mut game = Game::new(5);
    game.load(save);
    game.set_players(players);
    press(&mut game, 0, Buttons::A);
    game
}

fn step(game: &mut Game, seat: usize, input: Input) {
    let mut all = vec![Input::default(); 4];
    all[seat] = input;
    game.update_all(&all, 1.0 / 60.0);
}

fn press(game: &mut Game, seat: usize, b: Buttons) {
    step(
        game,
        seat,
        Input {
            pressed: b,
            held: b,
            ..Input::default()
        },
    );
}

fn tap(game: &mut Game, at: [f32; 2]) {
    step(
        game,
        0,
        Input {
            touch: Some(at),
            touch_started: true,
            ..Input::default()
        },
    );
    step(game, 0, Input::default());
}

/// Up from Start, past Difficulty and Map, to player 1's row.
fn to_player_row(game: &mut Game) {
    for _ in 0..3 {
        press(game, 0, Buttons::UP);
    }
}

fn screens(f: &Frame) -> [Vec<&Shape>; 2] {
    [&f.top, &f.bottom].map(|c| c.shapes.iter().collect())
}

fn says(shapes: &[&Shape], words: &str) -> bool {
    let all: Vec<&str> = shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    all.join(" ").contains(words)
}

fn silhouettes(shapes: &[&Shape]) -> usize {
    shapes
        .iter()
        .filter(
            |s| matches!(s, Shape::Art { color, .. } if color[..3] == [0.0; 3] && color[3] == 1.0),
        )
        .count()
}

#[test]
fn a_locked_card_shows_as_a_silhouette_with_its_condition_and_cant_start_a_night() {
    let _one = set_up();
    for (language, how) in [
        ("en", "Locked: Survive until dawn 2 times"),
        ("es", "Bloqueado: Sobrevive hasta el alba 2 veces"),
    ] {
        let mut game = play_page(1, |s| s.language = Language::new(language));
        to_player_row(&mut game);
        press(&mut game, 0, Buttons::RIGHT);
        let f = game.draw();
        for shapes in screens(&f) {
            assert!(says(&shapes, "Jo") && says(&shapes, how), "{language}");
            assert!(!says(&shapes, "Up with the sun."), "{language}");
            assert_eq!(silhouettes(&shapes), 1, "{language}");
        }
        assert_eq!(game.save().player.as_str(), "", "the save keeps its own");
        press(&mut game, 0, Buttons::START);
        assert!(!game.in_run(), "{language}: Start is refused");
        press(&mut game, 0, Buttons::LEFT);
        assert_eq!(silhouettes(&screens(&game.draw())[1]), 0);
        press(&mut game, 0, Buttons::START);
        assert!(game.in_run(), "{language}: the farmer plays");
    }
}

#[test]
fn a_condition_counts_every_difficultys_records_together() {
    let _one = set_up();
    let mut game = play_page(1, |s| {
        s.difficulty = Difficulty::EASY;
        for d in [Difficulty::NORMAL, Difficulty::HARD] {
            s.records_mut(d).unwrap().dawns = 1;
        }
    });
    to_player_row(&mut game);
    press(&mut game, 0, Buttons::RIGHT);
    assert_eq!(game.save().player.as_str(), "jo");
    assert_eq!(silhouettes(&screens(&game.draw())[1]), 0);
    press(&mut game, 0, Buttons::START);
    assert!(game.in_run());
}

#[test]
fn a_save_that_names_a_locked_card_plays_the_farmer_and_keeps_the_choice() {
    let _one = set_up();
    let mut game = play_page(1, |s| s.player = Save::parse("player=jo").player);
    assert!(!says(&screens(&game.draw())[1], "Jo"));
    to_player_row(&mut game);
    press(&mut game, 0, Buttons::RIGHT);
    assert!(says(&screens(&game.draw())[1], "Jo"));
    press(&mut game, 0, Buttons::LEFT);
    game.record_replays(Vec::new());
    press(&mut game, 0, Buttons::START);
    assert!(game.in_run());
    for _ in 0..60 {
        step(&mut game, 0, Input::default());
    }
    let raw = game.end_replays().pop().expect("a replay");
    let setup = last_harvest_game::replay::Replay::read(&raw).unwrap().setup;
    assert_eq!(setup.look, "", "the night is the farmer's");
    assert_eq!(game.save().player.as_str(), "jo", "the choice is kept");
}

#[test]
fn a_tap_on_a_locked_seat_holds_start_and_every_seat_count_shows_the_condition() {
    let _one = set_up();
    for seats in 1..=4 {
        let mut game = play_page(seats, |_| {});
        let last = [900.0, 76.0 + (seats as f32 - 0.5) * 304.0 / seats as f32];
        for _ in 0..3 {
            tap(&mut game, last);
            if silhouettes(&screens(&game.draw())[1]) == 1 {
                break;
            }
        }
        let f = game.draw();
        for shapes in screens(&f) {
            assert_eq!(silhouettes(&shapes), 1, "{seats} seats");
            assert!(
                says(&shapes, "Survive until dawn 2 times") || says(&shapes, "Play 5 nights"),
                "{seats} seats"
            );
        }
        tap(&mut game, [600.0, 670.0]);
        assert!(!game.in_run(), "{seats} seats: Start is refused");
        for _ in 0..3 {
            tap(&mut game, last);
            if silhouettes(&screens(&game.draw())[1]) == 0 {
                break;
            }
        }
        tap(&mut game, [600.0, 670.0]);
        assert!(game.in_run(), "{seats} seats");
    }
}

#[test]
fn teammates_are_never_dressed_in_a_locked_card() {
    let _one = set_up();
    let game = play_page(3, |s| {
        s.records_mut(Difficulty::NORMAL).unwrap().nights = 5;
    });
    let shapes = game.draw();
    let shapes = &screens(&shapes)[1];
    assert!(says(shapes, "Kuldeep") && !says(shapes, "Jo"));
    assert_eq!(silhouettes(shapes), 0);
}

#[test]
fn unlock_everything_opens_every_card() {
    let _one = set_up();
    let mut game = play_page(1, |s| s.player = Save::parse("player=jo").player);
    game.unlock_everything();
    let shapes = game.draw();
    assert!(says(&screens(&shapes)[1], "Jo"));
    assert_eq!(silhouettes(&screens(&shapes)[1]), 0);
    press(&mut game, 0, Buttons::START);
    assert!(game.in_run());
}

#[test]
fn the_end_of_the_night_that_opens_a_card_says_so_once() {
    let _one = set_up();
    for (nights, news) in [(4, true), (3, false), (5, false)] {
        let mut game = play_page(1, |s| {
            s.difficulty = Difficulty::HARD;
            s.records_mut(Difficulty::NORMAL).unwrap().nights = nights;
        });
        game.start_clock(420.0);
        press(&mut game, 0, Buttons::START);
        assert!(game.in_run());
        let played = |g: &Game| {
            g.save()
                .clone()
                .records_mut(Difficulty::HARD)
                .unwrap()
                .nights
        };
        for k in 0..60 * 300 {
            let b = if k % 30 == 0 {
                Buttons::X
            } else {
                Buttons::NONE
            };
            press(&mut game, 0, b);
            if played(&game) == 1 {
                break;
            }
        }
        assert_eq!(played(&game), 1, "the night ended");
        for _ in 0..300 {
            step(&mut game, 0, Input::default());
        }
        let f = game.draw();
        let told = screens(&f)
            .iter()
            .any(|s| says(s, "You can now play as Kuldeep"));
        assert_eq!(told, news, "after {nights} nights");
    }
}
