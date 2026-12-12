//! A mod pack's strings.txt changes one of the game's lines and adds a language.

mod common;

use last_harvest::pak;
use last_harvest_game::{Difficulty, Game, Save, data};
use last_harvest_pack::{self as pack};

#[test]
fn a_mod_changes_a_line_and_adds_a_language_beside_its_own_difficulty_and_card() {
    let dir = common::isolate("mod-strings");
    let strings = "language fr Français\n\n[menu]\nplay.en Start the night\nplay.fr Jouer\n";
    let files = vec![
        (
            pack::MANIFEST.to_string(),
            pack::mod_manifest("words").into_bytes(),
        ),
        (pack::STRINGS.into(), strings.as_bytes().to_vec()),
        (
            pack::TUNING.into(),
            b"[nightmare]\nname Nightmare\nname.fr Cauchemar\nblurb Only for the brave\nkit hard\n"
                .to_vec(),
        ),
        (
            format!("{}wisp.enemy.png", pack::ENEMY_CARDS),
            common::enemy("wisp", "kill"),
        ),
    ];
    std::fs::write(dir.join("mods").join("words.pak"), common::bytes(&files)).unwrap();
    let base = common::read(&common::base());
    pak::install(Some(base), None).expect("the mod installs");
    let report = data::load_report();
    assert_eq!(report.mods, ["words.pak"], "{:?}", report.problems);

    let menu = |save: &str| {
        let mut game = Game::new(1);
        game.load(Save::parse(save));
        format!("{:?}", game.draw().bottom.shapes)
    };
    assert!(menu("").contains("Start the night"));
    let spanish = menu("language=es");
    assert!(
        spanish.contains("Start the night"),
        "the old line's Spanish goes"
    );
    assert!(spanish.contains("Ajustes"), "the rest stays");
    let french = menu("language=fr");
    assert!(french.contains("Jouer"));
    assert!(french.contains("Settings"), "what it lacks is in English");
    let nightmare = Difficulty::from_key("nightmare").expect("the mod's difficulty");
    assert_eq!(nightmare.name(), "Cauchemar", "in the language last drawn");
    menu("language=es");
    assert_eq!(nightmare.name(), "Nightmare", "it has no Spanish");
    let codes: Vec<&str> = last_harvest_game::languages()
        .iter()
        .map(|(code, _)| code.as_str())
        .collect();
    assert_eq!(codes, ["en", "es", "fr"]);
}
