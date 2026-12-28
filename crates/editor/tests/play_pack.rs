//! The night Play pack hands the game: the pack as saved, on what is open, or a word on why there is none.

use std::io::Cursor;

use last_harvest_game::detail::Detail;
use last_harvest_game::{MapSource, Save};
use last_harvest_pack::card::{Kind, write_as};
use last_harvest_pack::{Pak, browser};
use sprite_editor::editor::{Editor, Incoming, Key};
use sprite_editor::{disk, modpack};

#[test]
fn a_night_is_on_the_open_map_or_as_the_open_player_and_only_of_what_is_saved() {
    let dir = std::env::temp_dir().join(format!("lh-play-night-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = disk::open(&dir, Vec::new()).unwrap();
    let mut e = Editor::new(Box::new(store), "");
    e.set_modding();
    assert!(modpack::night(&mut e).is_none());
    assert_eq!(e.said(), Some("Nothing is saved to make a pack of yet"));

    let sheet = vec![255; 24 * 40 * 4];
    let jo = write_as(
        Kind::Player,
        "[jo]\nname Jo",
        "",
        Detail::PLAIN,
        24,
        40,
        5,
        &sheet,
    );
    let yard = MapSource::new("Yard", [40, 30]).to_text().into_bytes();
    e.import_all(
        "x",
        Incoming {
            cards: vec![("jo.player.png".into(), jo.unwrap())],
            maps: vec![("yard.map.txt".into(), yard)],
            ..Default::default()
        },
    );
    e.keep_pack_name("Old Yard");
    let night = |e: &mut Editor| {
        let n = modpack::night(e).unwrap_or_else(|| panic!("{:?}", e.said()));
        let save = Save::parse(&n.picks);
        let (map, player) = (
            save.map.as_str().to_string(),
            save.player.as_str().to_string(),
        );
        (n, map, player)
    };

    e.remote("POST", "/open/MAP_YARD", b"");
    let (n, map, player) = night(&mut e);
    assert_eq!((&map[..], &player[..]), ("yard", ""));
    assert_eq!(n.pack.file, browser::pack_file("Old Yard").1);
    let pack = Pak::read(Cursor::new(&n.pack.bytes[..])).unwrap();
    assert!(pack.get("maps/yard.map.txt").is_some() && pack.get("players/jo.player.png").is_some());

    e.remote("POST", "/open/PLAYER_CARD_JO_FRONT", b"");
    let (_, map, player) = night(&mut e);
    assert_eq!((&map[..], &player[..]), ("", "jo"), "{:?}", e.title());

    e.remote("POST", "/open/MAP_YARD", b"");
    e.remote("POST", "/click?x=3&y=3", b"");
    assert!(e.unsaved(), "{:?}", e.title());
    assert!(modpack::night(&mut e).is_none());
    assert_eq!(e.said(), Some("Save first: Play pack plays what is saved"));
    e.key(Key::Save);
    night(&mut e);
    std::fs::remove_dir_all(&dir).unwrap();
}
