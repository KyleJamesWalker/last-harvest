//! A host's content goes under a guest's own mods, makes the host's rules exactly, and leaves nothing behind.

mod common;

use last_harvest::pak;
use last_harvest_game::{Save, data, powerup_id};
use last_harvest_pack as pack;

const HAT: &[u8] = b"[test_hat]\nname Test hat\nkind passive\nicon WHITE\narmor 1\n";

fn content() -> Vec<u8> {
    common::bytes(&vec![
        (
            pack::MANIFEST.into(),
            pack::mod_manifest("shared").into_bytes(),
        ),
        (
            "enemies/test_stalk.enemy.png".into(),
            common::enemy("test_stalk", "test-stalk"),
        ),
        ("props/test_box.prop.png".into(), common::prop("test_box")),
        ("maps/test.map.txt".into(), common::map("Test field")),
        ("add/powerups.txt".into(), HAT.to_vec()),
        ("sounds/test-stalk.wav".into(), vec![1; 64]),
        ("sounds/shot.ogg".into(), vec![2; 64]),
    ])
}

fn install(name: &str) -> last_harvest::samples::Files {
    let dir = common::isolate(name);
    let files = vec![
        (
            pack::MANIFEST.to_string(),
            pack::mod_manifest("t").into_bytes(),
        ),
        (pack::TUNING.to_string(), b"[player]\nspeed 61\n".to_vec()),
        ("sounds/shot.ogg".to_string(), vec![3; 64]),
    ];
    std::fs::write(dir.join("mods").join("t.pak"), common::bytes(&files)).unwrap();
    let mut base = common::base();
    base.push(("sounds/boom.ogg".into(), vec![4; 64]));
    pak::install(Some(common::read(&base)), None).expect("the packs install")
}

/// Run by the test below in a process of its own, since a process installs its data once.
#[test]
#[ignore = "the host's side of the test below"]
fn host() {
    let path = common::temp_dir("shared-content").join("content.pak");
    std::fs::write(&path, content()).unwrap();
    // SAFETY: this test is its own process, and nothing else reads the environment yet.
    unsafe { std::env::set_var("LAST_HARVEST_CONTENT", &path) };
    install("shared-content-host");
    let layer = data::load_report().layer.as_ref().expect("it has content");
    assert_eq!(layer.hash, pak::hash_of(&content()));
    assert_ne!(Some(layer.base), data::fingerprint());
    println!("\nprints {} {}", layer.base, data::fingerprint().unwrap());
}

#[test]
fn a_guest_plays_with_the_hosts_rules_and_then_its_own() {
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "host", "--ignored", "--nocapture"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    let prints = said.lines().find_map(|l| l.strip_prefix("prints "));
    let prints: Vec<u64> = prints
        .unwrap_or_else(|| panic!("{said}{}", String::from_utf8_lossy(&out.stderr)))
        .split(' ')
        .map(|n| n.parse().unwrap())
        .collect();

    let own_sounds = install("shared-content-guest");
    let own = (data::fingerprint(), data::atlas().to_vec());
    assert!(data::load_report().layer.is_none());
    assert_eq!(own.0, Some(prints[0]), "the same game without the content");

    let content = content();
    assert!(pak::share(&content, prints[1] + 1).is_err());
    assert!(!data::is_shared(), "refused, it plays with its own");
    assert!(pak::share(&content[..content.len() / 2], prints[1]).is_err());

    for _ in 0..2 {
        pak::share(&content, prints[1]).expect("the content reads");
        let sounds = data::shared_sounds().unwrap();
        assert_eq!(data::fingerprint(), Some(prints[1]));
        assert!(data::powerups().contains("[test_hat]"));
        assert!(data::maps().iter().any(|m| m.name == "Test field"));
        let named = |name: &str| sounds.iter().find(|s| s.0 == name).map(|s| s.1[0]);
        assert_eq!(named("test-stalk.wav"), Some(1));
        assert_eq!(named("shot.ogg"), Some(3), "the player's mod stays on top");
        assert_eq!(named("boom.ogg"), None, "the game has its own already");
        let mut save = Save::parse("nights=2\nfound=rifle\n");
        let hat = index("test_hat").expect("the content's powerup");
        let found = |s: &mut Save| s.records_mut(Default::default()).unwrap().found |= 1 << hat;
        found(&mut save);
        let night = save.to_text();
        data::drop_shared();
        let home = Save::parse(&night);
        assert_ne!(home, save, "a save read again is written again");
        assert_eq!(
            home.to_text(),
            night,
            "what it found with the host stays in the save"
        );
        assert_eq!(index("test_hat"), None);
        assert!(data::shared_sounds().is_none());
        assert_eq!((data::fingerprint(), data::atlas().to_vec()), own);
        assert!(!data::powerups().contains("[test_hat]"));
        assert!(data::maps().is_empty());
    }
    assert_eq!(own_sounds.len(), 2);
    let home = std::env::temp_dir().join(format!("lh-shared-content-guest-{}", std::process::id()));
    let written: Vec<_> = walk(&home);
    assert_eq!(written, [home.join("mods").join("t.pak")]);
}

fn index(powerup: &str) -> Option<usize> {
    (0..64).find(|i| powerup_id(*i) == Some(powerup))
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    entries
        .flat_map(|p| if p.is_dir() { walk(&p) } else { vec![p] })
        .collect()
}
