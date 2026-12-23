//! The Enemies page tells the game's own kinds from the cards a player added, and gives each kind's real share.

mod common;

use last_harvest::pak;
use last_harvest_game::{Buttons, Game, Input, Save, Shape, data};
use last_harvest_pack::{self as pack, card};

fn mole(id: &str) -> Vec<u8> {
    let text = format!("[{id}]\nname {id}\nsound kill\nafter 3\nchance 0.43\n");
    card::write(&text, 48, 80, &[255; 48 * 80 * 4]).unwrap()
}

fn texts(shapes: &[Shape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|s| match s {
            Shape::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect()
}

fn press(game: &mut Game, b: Buttons) {
    let down = Input {
        held: b,
        pressed: b,
        ..Input::default()
    };
    game.update(&down, 0.016);
    game.update(&Input::default(), 0.016);
}

#[test]
fn only_a_card_the_player_added_says_so() {
    let dir = common::isolate("enemy-origins");
    let mut base = common::base();
    for id in ["mole", "swapped", "loose"] {
        base.push((format!("{}{id}.enemy.png", pack::ENEMY_CARDS), mole(id)));
    }
    let added = vec![
        (
            pack::MANIFEST.to_string(),
            pack::mod_manifest("more").into_bytes(),
        ),
        (
            format!("{}swapped.enemy.png", pack::ENEMY_CARDS),
            mole("swapped"),
        ),
        (format!("{}rat.enemy.png", pack::ENEMY_CARDS), mole("rat")),
    ];
    std::fs::write(dir.join("mods/more.pak"), common::bytes(&added)).unwrap();
    std::fs::write(dir.join("enemies/loose.enemy.png"), mole("loose")).unwrap();
    pak::install(Some(common::read(&base)), None).expect("the pack installs");
    assert_eq!(data::problems(), None, "{:?}", data::load_report().problems);

    let mut game = Game::new(1);
    game.load(Save {
        how_to_seen: true,
        ..Save::default()
    });
    for _ in 0..2 {
        press(&mut game, Buttons::DOWN);
    }
    press(&mut game, Buttons::A);
    for _ in 0..13 {
        press(&mut game, Buttons::DOWN);
    }
    press(&mut game, Buttons::A);
    let mut seen = Vec::new();
    for _ in 0..7 {
        let top = texts(&game.draw().top.shapes);
        assert!(
            top.iter().any(|t| t == "Spawn mix through the night"),
            "{top:?}"
        );
        let name = ["mole", "swapped", "loose", "rat"]
            .into_iter()
            .find(|n| top.iter().any(|t| t == n));
        let labelled = top.iter().any(|t| t == "From an enemy card");
        assert!(!labelled || name.is_some(), "{top:?}");
        // A dev build's version is a commit hash, which may hold any digits.
        assert!(
            !top.iter()
                .any(|t| t.contains("43") && !t.starts_with("Version ")),
            "{top:?}"
        );
        if let Some(n) = name {
            seen.push((n, labelled));
        }
        let share = match name {
            Some("mole") => "8% of zombies, from minute 3",
            Some(_) => "0% of zombies",
            None => "% of zombies",
        };
        assert!(top.iter().any(|t| t.contains(share)), "{top:?}");
        press(&mut game, Buttons::DOWN);
    }
    seen.sort_unstable();
    assert_eq!(
        seen,
        [
            ("loose", true),
            ("mole", false),
            ("rat", true),
            ("swapped", true)
        ]
    );
}
