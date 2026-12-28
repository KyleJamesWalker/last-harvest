//! A finished pack opened in the mod editor and exported again, in a process of its own: a pack's `ground.txt` sets the
//! ground every map in the process paints.

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use last_harvest_game::detail::Detail;
use last_harvest_game::{MapSource, built_in_table};
use last_harvest_pack::card::{Kind, write_as};
use last_harvest_pack::{MANIFEST, Pak, prop};
use sprite_editor::editor::{Editor, Key};
use sprite_editor::{disk, modpack};

type Files = BTreeMap<String, Vec<u8>>;

const GAMES_SHOT: &[u8] = b"OggS the game's own shot";

fn table(file: &str) -> &'static str {
    built_in_table(file).unwrap()
}

fn map(name: &str, code: u8) -> Vec<u8> {
    let mut src = MapSource::new(name, [40, 30]);
    src.ground[45] = code;
    format!("# drawn by hand\n{}", src.to_text()).into_bytes()
}

fn enemy(id: &str) -> Vec<u8> {
    let sheet = vec![255; 24 * 40 * 4];
    let text = format!("[{id}]");
    write_as(Kind::Enemy, &text, "", Detail::PLAIN, 24, 40, 5, &sheet).unwrap()
}

/// A pack with something of every kind the editor keeps.
fn whole_pack() -> Files {
    let player = write_as(
        Kind::Player,
        "[jo]\nname Jo",
        "",
        Detail::PLAIN,
        24,
        40,
        5,
        &[255; 24 * 40 * 4],
    );
    let crate_prop = prop::write("[crate]\nframes 1\n", 16, 16, &[255; 16 * 16 * 4]);
    let more = |file: &str, text: &str| format!("{}\n{text}", table(file)).into_bytes();
    [
        (
            MANIFEST,
            b"id = \"pier\" # short\nname = \"Night Pier\"\nversion = \"0.1\"\nformat = 1\n"
                .to_vec(),
        ),
        ("enemies/bat.enemy.png", enemy("bat")),
        ("players/jo.player.png", player.unwrap()),
        ("props/crate.prop.png", crate_prop.unwrap()),
        (
            "ground.txt",
            more("ground.txt", "[d]\nname Sand\nart DIRT\n"),
        ),
        (
            "effects.txt",
            more("effects.txt", "[test_shot]\nlength 9\n"),
        ),
        (
            "powerups.txt",
            more(
                "powerups.txt",
                "[test_gun]\nkind weapon\nicon WHITE\ndoes gun\nbullet test_shot\n",
            ),
        ),
        ("maps/beach.map.txt", map("Beach", b'd')),
        ("maps/cane.map.txt", map("Cane", b'K')),
        ("farms/kd.txt", table("farm.txt").as_bytes().to_vec()),
        (
            "farms/kd.ground.txt",
            b"[K]\nname Cane\nart SOIL\ncell field\n".to_vec(),
        ),
        ("sprites/HOUSE/stand.txt", b"figure\n".to_vec()),
        ("sounds/music.ogg", b"OggS music".to_vec()),
        ("sounds/ambience.ogg", b"OggS waves".to_vec()),
        ("sounds/shot.ogg", b"OggS shot".to_vec()),
        ("sounds/shot-2.wav", b"RIFF....WAVE shot".to_vec()),
        ("sounds/shot-3.ogg", b"OggS another".to_vec()),
        ("sounds/shot-3.wav", b"RIFF....WAVE another".to_vec()),
        ("sounds/kill-bat.ogg", b"OggS bat".to_vec()),
        ("sounds/kill-bat-2.ogg", b"OggS bat again".to_vec()),
    ]
    .into_iter()
    .map(|(path, bytes)| (path.to_string(), bytes))
    .collect()
}

fn pak(files: &Files) -> Vec<u8> {
    let files: Vec<(String, Vec<u8>)> = files.clone().into_iter().collect();
    let mut out = Cursor::new(Vec::new());
    last_harvest_pack::write(&mut out, &files).unwrap();
    out.into_inner()
}

fn unpacked(bytes: &[u8]) -> Files {
    let mut pak = Pak::read(Cursor::new(bytes)).unwrap();
    assert_eq!(pak.check_mod(), Ok(()));
    let paths: Vec<String> = pak.paths().into_iter().map(String::from).collect();
    paths
        .into_iter()
        .map(|p| (p.clone(), pak.take(&p).unwrap()))
        .collect()
}

fn same(got: &Files, want: &Files) {
    let names = |f: &Files| f.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(got), names(want));
    for (path, bytes) in want {
        assert!(got[path] == *bytes, "{path} changed");
    }
}

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lh-round-trip-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn editor(dir: &Path) -> Editor {
    let games = vec![("shot.ogg".to_string(), GAMES_SHOT.to_vec())];
    let mut e = Editor::new(Box::new(disk::open(dir, games).unwrap()), "");
    e.set_modding();
    e
}

fn said(e: &Editor) -> String {
    e.said().unwrap_or_default().to_string()
}

fn export(e: &mut Editor) -> (String, Files) {
    let pack = modpack::export_all(e).expect("something is kept");
    (pack.file, unpacked(&pack.bytes))
}

#[test]
fn a_pack_opened_and_exported_loses_nothing() {
    if !cfg!(feature = "tileset") {
        modpack::install_data(None).unwrap();
    }
    comes_back_whole();
    waits_whole_on_unsaved_changes();
    joins_the_work_already_open();
    added_sections_and_changed_words_go_out_alone();
    says_what_it_leaves_out();
    opens_a_map_on_its_farms_ground();
}

fn comes_back_whole() {
    let (dir, pack) = (folder("whole"), whole_pack());
    let mut e = editor(&dir);
    for _ in 0..2 {
        modpack::import(&mut e, "night-pier.pak", &pak(&pack));
        assert!(
            !said(&e).to_lowercase().contains("left out"),
            "{}",
            said(&e)
        );
        let (file, back) = export(&mut e);
        assert_eq!(file, "pier.pak");
        same(&back, &pack);
    }
    drop(e);
    same(&export(&mut editor(&dir)).1, &pack);

    std::fs::remove_dir_all(dir).unwrap();
}

fn draw_on_a_prop(e: &mut Editor, name: &str) {
    e.key(Key::Char('n'));
    e.set_text(name);
    e.key(Key::Enter);
    assert!(e.unsaved(), "a new prop starts unsaved");
}

fn waits_whole_on_unsaved_changes() {
    let pack = whole_pack();
    for (choice, kept) in [('s', true), ('d', true), ('\0', false)] {
        let dir = folder("held");
        let mut e = editor(&dir);
        draw_on_a_prop(&mut e, "PROP_SIGN");
        modpack::import(&mut e, "night-pier.pak", &pak(&pack));
        assert!(e.unsaved() && e.pack_name().is_empty(), "nothing yet");
        e.key(match choice {
            '\0' => Key::Escape,
            c => Key::Char(c),
        });
        if !kept {
            assert!(e.unsaved() && e.pack_name().is_empty());
            assert!(modpack::export_all(&mut e).is_none(), "nothing came in");
        } else {
            // Work saved here first isn't the pack's, so it doesn't take the pack's name.
            let own = choice == 's';
            assert_eq!(e.pack_name(), if own { "" } else { "Night Pier" });
            let mut back = export(&mut e).1;
            assert_eq!(back.remove("props/sign.prop.png").is_some(), own);
            if own {
                back.insert(MANIFEST.into(), pack[MANIFEST].clone());
            }
            same(&back, &pack);
        }
        drop(e);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

fn joins_the_work_already_open() {
    let dir = folder("joined");
    let mut e = editor(&dir);
    modpack::import(&mut e, "night-pier.pak", &pak(&whole_pack()));
    // Each table alone names an effect that only the other pack's, or its own, has.
    let swap = |file: &str| {
        let text = String::from_utf8(whole_pack()[file].clone()).unwrap();
        text.replace("test_", "other_").into_bytes()
    };
    let other: Files = [
        (
            MANIFEST,
            last_harvest_pack::mod_manifest("other").into_bytes(),
        ),
        ("effects.txt", swap("effects.txt")),
        ("powerups.txt", swap("powerups.txt")),
        ("add/ground.txt", b"[S]\nname Salt\nart DIRT\n".to_vec()),
        ("maps/salt.map.txt", map("Salt", b'S')),
        ("sounds/music.wav", b"RIFF....WAVE tune".to_vec()),
    ]
    .into_iter()
    .map(|(p, b)| (p.to_string(), b))
    .collect();
    modpack::import(&mut e, "other.pak", &pak(&other));
    assert_eq!(
        said(&e),
        "Imported 3 data files, 1 map and 1 sound from other.pak, replacing your effects.txt, powerups.txt"
    );
    assert!(e.title().contains("MAP_SALT"), "{}", e.title());
    let (file, back) = export(&mut e);
    assert_eq!(file, "pier.pak", "the work keeps its own name");
    let ground = std::str::from_utf8(&back["ground.txt"]).unwrap();
    assert!(ground.contains("[d]") && ground.contains("[S]"));
    assert_eq!(back["effects.txt"], other["effects.txt"]);
    assert_eq!(back["sounds/music.wav"], other["sounds/music.wav"]);
    assert!(!back.contains_key("sounds/music.ogg"), "one tune, not two");
    assert!(back.contains_key("maps/beach.map.txt") && back.contains_key("maps/salt.map.txt"));

    e.keep_pack_name("Mine");
    let (file, back) = export(&mut e);
    let manifest = std::str::from_utf8(&back[MANIFEST]).unwrap();
    assert_eq!(file, "mine.pak");
    assert!(manifest.contains("id = \"mine\"") && manifest.contains("version = \"0.1\""));
    drop(e);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A pack that only adds to the game's files and changes some of its words.
fn adding_pack() -> Files {
    let mut pack = whole_pack();
    pack.retain(|p, _| p == MANIFEST || p == "maps/beach.map.txt" || p.starts_with("props/"));
    for (path, text) in [
        (
            "add/ground.txt",
            "# the pier's\n[d]\nname Sand # soft\nart DIRT\n\n[g]\nname Loose dirt\nart DIRT\n",
        ),
        ("add/effects.txt", "[test_shot]\nlength 9\n"),
        (
            "add/powerups.txt",
            "[test_gun]\nkind weapon\nicon WHITE\ndoes gun\nbullet test_shot\n",
        ),
        (
            "strings.txt",
            "# short\n[menu]\nplay.en Fish\n\n[player]\nfarmer.en Fisher\nfarmer.es Pescador\n",
        ),
    ] {
        pack.insert(path.into(), text.into());
    }
    pack
}

/// The data files the game reads with `files` as its one mod.
fn loaded(files: &Files) -> BTreeMap<&'static str, String> {
    let mut game = Pak::from_files(Vec::new());
    game.overlay(Pak::read(Cursor::new(pak(files))).unwrap())
        .unwrap();
    last_harvest_game::TABLES
        .into_iter()
        .map(|f| {
            let text = game.get(f).map(|b| String::from_utf8(b.to_vec()).unwrap());
            let text = text.unwrap_or_else(|| table(f).to_string());
            let whole = (f == "strings.txt").then(|| last_harvest_game::whole_strings(&text));
            (f, whole.map_or(text, Result::unwrap))
        })
        .collect()
}

/// Opens a data page and sets one of its lines.
fn set(e: &mut Editor, page: &str, line: usize, value: &str) {
    e.remote("POST", &format!("/open/{page}"), b"");
    assert!(e.title().contains(page), "{}", e.title());
    e.remote("POST", "/press", format!("DataEdit({line})").as_bytes());
    e.set_text(value);
    e.key(Key::Enter);
    e.key(Key::Save);
    assert!(!e.unsaved(), "{}", said(e));
}

fn added_sections_and_changed_words_go_out_alone() {
    let (dir, pack) = (folder("adding"), adding_pack());
    let mut e = editor(&dir);
    for _ in 0..2 {
        modpack::import(&mut e, "pier.pak", &pak(&pack));
        assert!(said(&e).starts_with("Imported"), "{}", said(&e));
        same(&export(&mut e).1, &pack);
    }
    drop(e);
    let mut e = editor(&dir);
    let whole = loaded(&pack);
    let kept = |e: &Editor, f: &str| e.changed_table(f).unwrap_or_else(|| table(f).into());
    for (file, text) in &whole {
        assert_eq!(kept(&e, file), *text, "{file} is whole to edit");
    }

    set(&mut e, "DATA_EFFECTS_TEST_SHOT", 0, "7");
    let mut want = pack.clone();
    want.insert("add/effects.txt".into(), "[test_shot]\nlength 7\n".into());
    let back = export(&mut e).1;
    same(&back, &want);
    assert_eq!(loaded(&back)["effects.txt"], kept(&e, "effects.txt"));

    set(&mut e, "DATA_STRINGS_MENU", 2, "Fishing");
    let back = export(&mut e).1;
    let words = std::str::from_utf8(&back["strings.txt"]).unwrap();
    assert!(words.contains("language es ") && words.contains("play.en Fish\n"));
    assert!(words.contains("farmer.es Pescador\n") && words.lines().count() < 12);
    assert_eq!(loaded(&back)["strings.txt"], kept(&e, "strings.txt"));

    let one = |id: &str, path: &str, text: &str| {
        let manifest = last_harvest_pack::mod_manifest(id).into_bytes();
        let files = [(MANIFEST, manifest), (path, text.into())];
        pak(&files.map(|(p, b)| (p.to_string(), b)).into())
    };
    let salt = one("salt", "add/ground.txt", "[S]\nname Salt\nart DIRT\n");
    modpack::import(&mut e, "salt.pak", &salt);
    assert_eq!(said(&e), "Imported ground.txt from salt.pak");
    let back = export(&mut e).1;
    let ground = String::from_utf8(back["add/ground.txt"].clone()).unwrap();
    let was = String::from_utf8(pack["add/ground.txt"].clone()).unwrap();
    assert_eq!(ground, format!("{was}\n[S]\nname Salt\nart DIRT\n"));
    assert_eq!(loaded(&back)["ground.txt"], kept(&e, "ground.txt"));

    let games = last_harvest_game::built_in_table("effects.txt").unwrap();
    let first = games.lines().find_map(|l| l.strip_prefix('[')).unwrap();
    let page = format!("DATA_EFFECTS_{}", first[..first.len() - 1].to_uppercase());
    set(&mut e, &page, 0, "9");
    let back = export(&mut e).1;
    assert!(
        !back.contains_key("add/effects.txt"),
        "a game section changed"
    );
    assert_eq!(loaded(&back)["effects.txt"], kept(&e, "effects.txt"));
    assert!(back.contains_key("add/powerups.txt"));

    let ground = kept(&e, "ground.txt").replace("[d]\nname Sand # soft\nart DIRT\n", "");
    modpack::import(&mut e, "less.pak", &one("less", "ground.txt", &ground));
    let back = export(&mut e).1;
    assert_eq!(back["ground.txt"], ground.into_bytes(), "a section is gone");
    assert!(!back.contains_key("add/ground.txt"));
    drop(e);
    std::fs::remove_dir_all(dir).unwrap();
}

fn says_what_it_leaves_out() {
    let dir = folder("left-out");
    let mut e = editor(&dir);
    let bad = |id: &str, extra: &[(&str, &[u8])]| {
        let mut files = Files::new();
        files.insert(
            MANIFEST.into(),
            last_harvest_pack::mod_manifest(id).into_bytes(),
        );
        files.extend(extra.iter().map(|(p, b)| (p.to_string(), b.to_vec())));
        pak(&files)
    };
    modpack::import(&mut e, "torn.pak", b"PK torn");
    assert!(said(&e).starts_with("torn.pak: "), "{}", said(&e));
    modpack::import(
        &mut e,
        "game_data.pak",
        &bad("game_data", &[("sounds/shot.ogg", GAMES_SHOT)]),
    );
    assert!(said(&e).contains("the game's own data"), "{}", said(&e));
    modpack::import(
        &mut e,
        "odd.pak",
        &bad(
            "odd",
            &[
                ("README.md", b"hello"),
                ("sounds/shot.ogg", GAMES_SHOT),
                ("sounds/Loud Bang.ogg", b"OggS bang"),
                ("sounds/hum.ogg", b"not a sound"),
                ("sounds/mine.ogg", b"OggS mine"),
                ("maps/yard.map.txt", &map("Yard", b'?')),
            ],
        ),
    );
    let said = said(&e);
    assert!(said.starts_with("Left out 5: README.md, "), "{said}");
    assert!(said.ends_with("Imported mine.ogg from odd.pak"), "{said}");
    let back = export(&mut e).1;
    assert_eq!(
        back.keys().collect::<Vec<_>>(),
        [MANIFEST, "sounds/mine.ogg"]
    );
    drop(e);
    std::fs::remove_dir_all(dir).unwrap();
}

fn opens_a_map_on_its_farms_ground() {
    let dir = folder("farm");
    let mut e = editor(&dir);
    let mut pack = whole_pack();
    pack.retain(|p, _| p == MANIFEST || p.starts_with("farms/") || p == "maps/cane.map.txt");
    modpack::import(&mut e, "cane.pak", &pak(&pack));
    assert!(e.title().contains("MAP_CANE"), "{}", e.title());
    assert_eq!(e.map_source().unwrap().ground[45], b'K');
    assert!(
        last_harvest_game::map_ground().iter().any(|g| g.0 == b'K'),
        "it paints with the farm's ground"
    );
    drop(e);
    std::fs::remove_dir_all(dir).unwrap();
}
