//! Credits in a build that names its own crates, in a process of its own: the list is set once.

use last_harvest_game::{Buttons, Game, Input, Shape, credit_crates};

fn press(game: &mut Game, b: Buttons) {
    let input = Input {
        pressed: b,
        held: b,
        ..Input::default()
    };
    game.update(&input, 1.0 / 60.0);
    game.update(&Input::default(), 1.0 / 60.0);
}

fn words(game: &Game) -> String {
    let f = game.draw();
    f.top
        .shapes
        .iter()
        .chain(&f.bottom.shapes)
        .filter_map(|s| match s {
            Shape::Text { text, .. } => Some(format!("{text} ")),
            _ => None,
        })
        .collect()
}

#[test]
fn a_build_that_lists_its_own_crates_credits_those_and_the_licenses_beside_it() {
    credit_crates("# made for the test\nMIT OR Apache-2.0: apple-tree, plough\nZlib: silo\n");
    let mut game = Game::new(1);
    for _ in 0..4 {
        press(&mut game, Buttons::DOWN);
    }
    press(&mut game, Buttons::A);
    let mut shown = String::new();
    for _ in 0..40 {
        shown += &words(&game);
        press(&mut game, Buttons::RIGHT);
    }
    for word in [
        "Open-source software",
        "MIT OR Apache-2.0",
        "apple-tree, plough",
        "silo",
        "THIRD_PARTY_LICENSES.txt",
        "installed in",
    ] {
        assert!(shown.contains(word), "{word}: {shown}");
    }
    for gone in ["winit", "web downloads", "made for the test"] {
        assert!(!shown.contains(gone), "{gone}: {shown}");
    }
}
