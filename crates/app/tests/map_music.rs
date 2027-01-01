//! A pack's music for a map plays on that map's nights, and a host keeps it out of what it shares.

mod common;

use last_harvest::{audio::Offline, pak};
use last_harvest_game::data;
use last_harvest_pack as pack;

const RATE: f32 = 48_000.0;

fn tone(dir: &std::path::Path, hz: u32) -> Option<Vec<u8>> {
    let file = dir.join(format!("{hz}.ogg"));
    let made = std::process::Command::new("sox")
        .args(["-n", "-r", "48000", "-c", "2"])
        .arg(&file)
        .args(["synth", "1", "sine", &hz.to_string()])
        .status()
        .is_ok_and(|s| s.success());
    made.then(|| std::fs::read(&file).unwrap())
}

/// The pitch of a second of a calm night on `map`, once the last night's music has gone.
fn pitch(out: &mut Offline, map: &str, dawn: bool) -> f32 {
    let mut heard = Vec::new();
    out.set_map(map);
    out.render(&[], 0.3, dawn, 10 * RATE as usize, &mut heard);
    heard.clear();
    out.render(&[], 0.3, dawn, RATE as usize, &mut heard);
    let left: Vec<f32> = heard.chunks(2).map(|f| f[0]).collect();
    assert!(left.iter().any(|s| s.abs() > 0.01), "{map} has music");
    left.windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count() as f32
}

fn named(id: &str) -> (String, Vec<u8>) {
    (pack::MANIFEST.into(), pack::mod_manifest(id).into_bytes())
}

#[test]
fn a_maps_music_plays_on_its_nights_and_stays_with_the_host() {
    let dir = common::isolate("map-music");
    let tones: Option<Vec<_>> = [200, 300, 400, 500]
        .iter()
        .map(|hz| tone(&dir, *hz))
        .collect();
    let Some([game, dawn, pond, hill]) = tones.and_then(|t| <[_; 4]>::try_from(t).ok()) else {
        eprintln!("sox isn't installed; skipping");
        return;
    };
    let content = |sounds: &[(&str, &Vec<u8>)]| {
        let mut files = vec![
            named("shared"),
            ("maps/pond.map.txt".into(), common::map("Pond")),
        ];
        files.extend(sounds.iter().map(|(n, b)| (n.to_string(), b.to_vec())));
        pack::sort_by_name(&mut files);
        common::bytes(&files)
    };
    let shot = ("sounds/shot.ogg", &game);
    let path = dir.join("content.pak");
    std::fs::write(&path, content(&[("sounds/music.pond.ogg", &pond), shot])).unwrap();
    // SAFETY: this test is its own process, and nothing else reads the environment yet.
    unsafe { std::env::set_var("LAST_HARVEST_CONTENT", &path) };
    let hills = dir.join("mods").join("hill.pak");
    let files = vec![named("hill"), ("sounds/music.hill.ogg".into(), hill)];
    std::fs::write(&hills, common::bytes(&files)).unwrap();
    let mut base = common::base();
    base.push(("sounds/music.ogg".into(), game.clone()));
    base.push(("sounds/music-dawn.ogg".into(), dawn));
    let sounds = pak::install(Some(common::read(&base)), None).expect("the packs install");

    let held: Vec<&str> = sounds.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(held, ["music-dawn.ogg", "music.ogg", "shot.ogg"]);
    let layer = data::load_report().layer.as_ref().expect("it has content");
    assert_eq!(*layer.bytes, *content(&[shot]), "all but the song");

    let mut out = Offline::new(&sounds, RATE, 1.0, 1.0);
    for (map, dawn, hz) in [
        ("", false, 200.0),
        ("pond", false, 400.0),
        ("pond", true, 300.0),
        ("hill", false, 500.0),
        ("moor", false, 200.0),
        ("pond", false, 400.0),
        ("", false, 200.0),
    ] {
        let heard = pitch(&mut out, map, dawn);
        assert!((heard - hz).abs() < 3.0, "{map} plays {heard}, not {hz}");
    }
    std::fs::remove_file(&hills).unwrap();
    let heard = pitch(&mut out, "hill", false);
    assert!((heard - 200.0).abs() < 3.0, "its pack gone, the game's own");
    assert_eq!(data::problems(), None);
}
