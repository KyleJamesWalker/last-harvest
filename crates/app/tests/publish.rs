//! A pack of the player's own goes to a stand-in store as a folder, and its item is kept, so sending it again brings
//! that up to date; one that holds the game's own files never leaves.

mod common;

use std::path::Path;
use std::time::Duration;

use last_harvest::platform::{Audience, Platform, Published, Recorder, Unpublished};
use last_harvest::publish::Desk;
use last_harvest_game::{Audience as Seen, License, PackWords, Sending};
use last_harvest_pack::{self as pack, Pak};

/// Steps until the desk has nothing more to say by itself: the pack is with the store, or it failed.
fn settle(desk: &mut Desk, store: &mut dyn Platform) -> Sending {
    for _ in 0..1000 {
        match desk.step(store) {
            None | Some(Sending::Checking) => std::thread::sleep(Duration::from_millis(5)),
            Some(other) => return other,
        }
    }
    panic!("it never settled");
}

fn mods(dir: &Path, name: &str, files: &common::Files) {
    std::fs::write(dir.join("mods").join(name), common::bytes(files)).unwrap();
}

fn packed(id: &str, files: common::Files) -> common::Files {
    let manifest = pack::named_mod_manifest(id, id).into_bytes();
    let mut all = vec![(pack::MANIFEST.into(), manifest)];
    all.extend(files);
    all
}

#[test]
fn a_pack_becomes_one_item_and_stays_it_and_the_games_own_files_stay_home() {
    let dir = common::isolate("publish");
    let home = common::temp_dir("publish-home");
    let mut base = common::base();
    base.push(("sounds/shot.ogg".into(), b"OggS the game's own".to_vec()));
    let game_data = home.join("game_data.pak");
    std::fs::write(&game_data, common::bytes(&base)).unwrap();
    // SAFETY: each test file is its own process, and this runs before anything else reads the environment.
    unsafe { std::env::set_var("LAST_HARVEST_PAK", &game_data) };

    let oak = packed(
        "oak",
        vec![
            ("enemies/oak.enemy.png".into(), common::enemy("oak", "")),
            ("props/log.prop.png".into(), common::prop("log")),
            ("maps/oak.map.txt".into(), common::map("Oak")),
            ("notes to self.txt".into(), b"private".to_vec()),
        ],
    );
    mods(&dir, "oak.pak", &oak);
    let taken = vec![("sounds/zap.ogg".into(), b"OggS the game's own".to_vec())];
    mods(&dir, "taken.pak", &packed("taken", taken));
    mods(&dir, "empty.pak", &packed("empty", Vec::new()));

    let log = Recorder::new();
    log.set_publishes(true);
    let mut store = log.clone();
    let mut desk = Desk::new(home.clone());
    let words = PackWords {
        title: "Oak".into(),
        about: "Old trees.".into(),
        ..PackWords::default()
    };

    for (file, why) in [
        ("taken.pak", "one of the game's own files"),
        ("empty.pak", "nothing in it"),
        ("gone.pak", "no longer"),
    ] {
        desk.send(file.into(), words.clone());
        let end = settle(&mut desk, &mut store);
        assert!(
            matches!(&end, Sending::Failed(e) if e.contains(why)),
            "{file}: {end:?}"
        );
    }
    assert!(log.calls().is_empty(), "nothing reached the store");

    desk.send("oak.pak".into(), words.clone());
    assert_eq!(settle(&mut desk, &mut store), Sending::On(None));
    assert_eq!(desk.step(&mut store), None, "nothing changed");
    log.set_sent(40);
    assert_eq!(desk.step(&mut store), Some(Sending::On(Some(40))));
    let sent = Pak::read_folder(&home.join("publishing")).unwrap();
    assert_eq!(
        sent.paths(),
        [
            "enemies/oak.enemy.png",
            pack::MANIFEST,
            "maps/oak.map.txt",
            "props/log.prop.png"
        ],
        "only what the game reads"
    );
    let done = Published {
        number: 77,
        unsigned: true,
    };
    let draft = log.finish_draft(Ok(done.clone())).unwrap();
    assert_eq!(draft.title.as_deref(), Some("Oak"));
    assert_eq!(
        draft.about.as_deref(),
        Some("Old trees.\n\nLicense: CC BY 4.0")
    );
    assert_eq!(draft.audience, Some(Audience::Everyone));
    assert_eq!(draft.mature, Some(false));
    assert_eq!(draft.tags, ["Zombies", "Props", "Maps"]);
    let picture = std::fs::metadata(draft.picture.as_ref().unwrap()).unwrap();
    assert!((1..1 << 20).contains(&picture.len()));
    let first = draft.print;
    assert_eq!(desk.step(&mut store), Some(Sending::Hidden));
    assert_eq!(desk.step(&mut store), None);
    assert!(!home.join("publishing").exists(), "its copy is gone");

    let friends = PackWords {
        audience: Seen::Friends,
        ..words.clone()
    };
    desk.send("oak.pak".into(), friends.clone());
    settle(&mut desk, &mut store);
    let lost = Unpublished {
        why: "Its item is gone.".into(),
        gone: true,
    };
    let draft = log.finish_draft(Err(lost)).unwrap();
    assert_eq!(
        draft.ledger.number(),
        Some(77),
        "an update of the same item"
    );
    assert_eq!(draft.print, first);
    assert_eq!(
        (draft.title, draft.about, draft.picture),
        (None, None, None)
    );
    assert_eq!(draft.audience, Some(Audience::Friends));
    assert_eq!(
        settle(&mut desk, &mut store),
        Sending::Failed("Its item is gone.".into())
    );

    desk.send("oak.pak".into(), friends);
    settle(&mut desk, &mut store);
    // The store made the item, then the upload failed.
    let mut draft = log
        .finish_draft(Err(Unpublished {
            why: "No connection.".into(),
            gone: false,
        }))
        .unwrap();
    assert_eq!(
        draft.ledger.number(),
        None,
        "a new item, as the old is gone"
    );
    draft.ledger.begin().unwrap();
    assert!(draft.ledger.begun().is_some());
    draft.ledger.keep(78).unwrap();
    settle(&mut desk, &mut store);

    desk.send("oak.pak".into(), words.clone());
    settle(&mut desk, &mut store);
    let draft = log.finish_draft(Ok(done)).unwrap();
    assert_eq!(
        draft.audience,
        Some(Audience::Everyone),
        "an item never filled in needs every word"
    );
    settle(&mut desk, &mut store);

    let given = PackWords {
        license: License::Cc0,
        ..words.clone()
    };
    desk.send("oak.pak".into(), given);
    settle(&mut desk, &mut store);
    let done = Published {
        number: 77,
        unsigned: false,
    };
    let draft = log.finish_draft(Ok(done)).unwrap();
    assert_eq!(
        (draft.title, draft.about.as_deref()),
        (None, Some("Old trees.\n\nLicense: CC0")),
        "a new license alone changes what the page says"
    );
    settle(&mut desk, &mut store);

    std::fs::write(home.join("published.txt"), "[oak]\nitem seven\n").unwrap();
    desk.send("oak.pak".into(), PackWords::default());
    let end = settle(&mut desk, &mut store);
    assert!(
        matches!(&end, Sending::Failed(e) if e.contains("line 2")),
        "a damaged ledger must not make a second item: {end:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
    std::fs::remove_dir_all(home).unwrap();
}
