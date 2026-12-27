//! Packs a store keeps as folders load under the mods folder's, and a bad one is left out with its reason.

mod common;

use std::path::Path;

use last_harvest::pak;
use last_harvest::platform::Item;
use last_harvest_game::data;
use last_harvest_pack::{self as pack};

fn lay(dir: &Path, files: &common::Files) {
    for (path, bytes) in files {
        let to = dir.join(path);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, bytes).unwrap();
    }
}

#[test]
fn items_load_from_their_folders_by_number_under_the_players_own_packs() {
    let dir = common::isolate("items");
    let items = common::temp_dir("items-kept");
    let loose = common::temp_dir("items-loose");
    let made = |id: &str, name: &str, shot: &str| -> common::Files {
        vec![
            (
                pack::MANIFEST.into(),
                pack::named_mod_manifest(id, name).into_bytes(),
            ),
            ("sounds/shot.ogg".into(), shot.into()),
            (format!("maps/{id}.map.txt"), common::map(name)),
        ]
    };
    let two = made("oak", "Oak", "two");
    lay(&items.join("two"), &two);
    lay(&items.join("ten"), &made("ash", "Ash", "ten"));
    std::fs::write(items.join("ten/.DS_Store"), "x").unwrap();
    lay(&items.join("off"), &made("elm", "Elm", "off"));
    lay(&items.join("empty"), &vec![("sounds/a.ogg".into(), vec![])]);
    let mut art = made("art", "Art", "art");
    art.push((pack::ATLAS.into(), common::atlas()));
    art[0].1 = pack::manifest().into_bytes();
    lay(&items.join("art"), &art);
    lay(&loose.join("7"), &made("fir", "Fir", "loose"));
    lay(&loose.join("notes"), &made("no", "No", "no"));
    // SAFETY: each test file is its own process, and this runs before anything else reads the environment.
    unsafe { std::env::set_var("LAST_HARVEST_ITEMS", &loose) };
    for (file, files) in [
        ("same.pak", two.clone()),
        ("mine.pak", made("item-2", "Mine", "mine")),
    ] {
        std::fs::write(dir.join("mods").join(file), common::bytes(&files)).unwrap();
    }

    let item = |number: u64, folder: Option<&str>| Item {
        number,
        updated: 1,
        folder: folder.map(|f| items.join(f)),
    };
    let given = vec![
        item(10, Some("ten")),
        item(2, Some("two")),
        item(3, Some("off")),
        item(4, Some("empty")),
        item(5, Some("art")),
        item(6, Some("gone")),
        item(8, None),
    ];
    pak::set_items(given.clone());
    let sounds = pak::install_without(
        Some(common::read(&common::base())),
        None,
        &["item-3".into()],
    )
    .expect("the items install");

    let report = data::load_report();
    let listed: Vec<_> = report
        .packs
        .iter()
        .map(|p| (p.key.as_str(), p.name.as_str(), p.item, p.on))
        .collect();
    assert_eq!(
        listed,
        [
            ("item-2", "Oak", Some(2), true),
            ("item-3", "Elm", Some(3), false),
            ("item-7", "Fir", Some(7), true),
            ("item-10", "Ash", Some(10), true),
            ("pak-item-2", "Mine", None, true),
        ],
        "a pack that is also an item shows once"
    );
    let shot = sounds.iter().find(|(n, _)| n == "shot.ogg").unwrap();
    assert_eq!(shot.1, b"mine", "the player's own packs win");
    for (file, why) in [("item-4", "manifest"), ("item-5", "art"), ("item-6", "")] {
        assert!(
            report
                .problems
                .iter()
                .any(|p| p.starts_with(&format!("{file}: ")) && p.contains(why)),
            "{file}: {:?}",
            report.problems
        );
    }
    assert_eq!(report.problems.len(), 3, "{:?}", report.problems);

    let identity = last_harvest_game::Game::new(1).identity_for_test();
    let named: Vec<&str> = identity.mods.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        named,
        ["Oak (item 2)", "Fir (item 7)", "Ash (item 10)", "mine.pak"],
        "a refusal online names an item by its title"
    );

    assert!(!pak::items_changed(&given));
    let mut later = given.clone();
    later.reverse();
    assert!(!pak::items_changed(&later), "in any order");
    later[0].folder = Some(items.join("two"));
    assert!(pak::items_changed(&later), "one finished downloading");
    let mut updated = given.clone();
    updated[0].updated = 2;
    assert!(pak::items_changed(&updated));
    assert!(pak::items_changed(&given[1..]), "one is gone");
}
