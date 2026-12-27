//! Files dropped on the window are checked, asked about on the title and copied into their folders.

mod common;

use last_harvest::dropped::Drops;
use last_harvest::pak;
use last_harvest_game::{Buttons, Game, Input, Save, Shape};
use last_harvest_pack::{self as pack};

struct Title {
    game: Game,
    drops: Drops,
}

impl Title {
    fn press(&mut self, pressed: Buttons) {
        let input = Input {
            pressed,
            ..Default::default()
        };
        self.game.update(&input, 1.0 / 60.0);
        self.drops.advance(&mut self.game);
    }

    fn says(&self) -> String {
        let frame = self.game.draw();
        let shapes = frame.top.shapes.iter().chain(&frame.bottom.shapes);
        let words = shapes.filter_map(|s| match s {
            Shape::Text { text, .. } => Some(text.as_str()),
            _ => None,
        });
        words.collect::<Vec<_>>().join(" ")
    }
}

#[test]
fn a_dropped_file_is_checked_asked_about_and_copied() {
    let dir = common::isolate("dropped");
    let from = common::temp_dir("dropped-from");
    pak::install(Some(common::read(&common::base())), None).expect("the base installs");
    let mut game = Game::new(1);
    game.load(Save::parse("mods_off=thanksgiving\nhow_to_seen=on\n"));
    let mut t = Title {
        game,
        drops: Drops::default(),
    };
    let drop = |t: &mut Title, name: &str, bytes: &[u8]| {
        std::fs::write(from.join(name), bytes).unwrap();
        t.drops.take(from.join(name));
        t.press(Buttons::NONE);
    };
    let holds = |sub: &str| {
        let mut names: Vec<String> = std::fs::read_dir(dir.join(sub))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let thanksgiving = |map: &str| {
        common::bytes(&vec![
            (
                pack::MANIFEST.to_string(),
                pack::named_mod_manifest("thanksgiving", "Turkey Night").into_bytes(),
            ),
            ("maps/ash.map.txt".into(), common::map(map)),
            ("sounds/shot.ogg".into(), b"a".to_vec()),
        ])
    };

    drop(&mut t, "Thanksgiving (1).pak", &thanksgiving("Ash"));
    let said = t.says();
    assert!(
        said.contains("Turkey Night") && said.contains("Maps: 1"),
        "{said}"
    );
    assert!(holds("mods").is_empty(), "nothing is copied before a yes");
    t.press(Buttons::B);
    assert!(holds("mods").is_empty(), "nor after a no");
    drop(&mut t, "Thanksgiving (1).pak", &thanksgiving("Ash"));
    t.press(Buttons::A);
    assert_eq!(holds("mods"), ["thanksgiving.pak"]);
    assert_eq!(
        t.game.save().mods_off.to_text(),
        "",
        "adding it turns it on"
    );
    assert!(t.says().contains("Restart now"), "{}", t.says());

    t.press(Buttons::B);
    assert!(!t.game.restart_asked());
    drop(&mut t, "other name.pak", &thanksgiving("Ash"));
    assert!(t.says().contains("Already in the game"), "{}", t.says());
    t.press(Buttons::A);
    drop(&mut t, "other name.pak", &thanksgiving("Oak"));
    assert!(
        t.says().contains("place of thanksgiving.pak"),
        "{}",
        t.says()
    );
    t.press(Buttons::A);
    assert_eq!(
        holds("mods"),
        ["thanksgiving.pak"],
        "a newer one takes its place"
    );
    let now = std::fs::read(dir.join("mods/thanksgiving.pak")).unwrap();
    assert!(now == thanksgiving("Oak"));
    t.press(Buttons::B);

    for (name, bytes, why) in [
        ("broken.pak", b"not a zip".to_vec(), ""),
        (
            "empty.pak",
            common::bytes(&vec![(
                pack::MANIFEST.into(),
                pack::mod_manifest("e").into_bytes(),
            )]),
            "nothing in it",
        ),
        ("notes.doc", b"hello".to_vec(), "isn't a mod pack"),
        ("Bad Name.map.txt", common::map("Bad"), "lowercase"),
        ("photo.png", b"\x89PNG".to_vec(), "plain picture"),
    ] {
        drop(&mut t, name, &bytes);
        let said = t.says();
        assert!(
            said.contains("can't use this") && said.contains(why),
            "{name}: {said}"
        );
        t.press(Buttons::A);
    }
    assert_eq!(holds("mods").len(), 1);
    assert!(holds("maps").is_empty());

    drop(
        &mut t,
        "grim.enemy (1).png",
        &common::enemy("grim", "groan"),
    );
    t.press(Buttons::A);
    assert_eq!(holds("enemies"), ["grim.enemy.png"]);
    drop(&mut t, "crate.prop.png", &common::prop("crate"));
    t.press(Buttons::A);
    assert_eq!(holds("props"), ["crate.prop.png"]);

    std::fs::write(from.join("elm.map.txt"), common::map("Elm")).unwrap();
    std::fs::write(from.join("fir.map.txt"), common::map("Fir")).unwrap();
    t.press(Buttons::B);
    t.drops.take(from.join("elm.map.txt"));
    t.drops.take(from.join("fir.map.txt"));
    t.press(Buttons::NONE);
    t.press(Buttons::A);
    assert!(t.says().contains("Fir"), "the next is asked about at once");
    t.press(Buttons::A);
    assert_eq!(holds("maps"), ["elm.map.txt", "fir.map.txt"]);
    assert!(t.says().contains("Elm, Fir"), "{}", t.says());
    t.press(Buttons::A);
    assert!(t.game.restart_asked());
}
