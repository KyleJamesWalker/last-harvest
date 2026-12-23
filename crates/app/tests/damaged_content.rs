//! Damaged content from a host is refused or plays; it never panics. `LAST_HARVEST_FUZZ` sets how many to try.

mod common;

use last_harvest::{pak, samples::Bank};
use last_harvest_game::{Frame, Input, built_in_table, data, replay};
use last_harvest_pack as pack;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn pick<'a>(&mut self, of: &[&'a str]) -> &'a str {
        of[self.below(of.len())]
    }
}

fn wav() -> Vec<u8> {
    let mut out = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    out.extend(48_000u32.to_le_bytes());
    out.extend(96_000u32.to_le_bytes());
    out.extend(b"\x02\0\x10\0data\x80\0\0\0");
    out.extend([9; 128]);
    out
}

fn whole() -> common::Files {
    let table = |file: &str| built_in_table(file).unwrap().as_bytes().to_vec();
    vec![
        (
            pack::MANIFEST.into(),
            pack::mod_manifest("shared").into_bytes(),
        ),
        (
            "enemies/test.enemy.png".into(),
            common::enemy("test", "kill-test"),
        ),
        ("props/test.prop.png".into(), common::prop("test_box")),
        ("maps/field.map.txt".into(), common::map("Field")),
        ("farms/test_farm.txt".into(), table("farm.txt")),
        ("powerups.txt".into(), table("powerups.txt")),
        ("enemies.txt".into(), table("enemies.txt")),
        ("effects.txt".into(), table("effects.txt")),
        ("ground.txt".into(), table("ground.txt")),
        ("props.txt".into(), table("props.txt")),
        ("tuning.txt".into(), table("tuning.txt")),
        ("strings.txt".into(), table("strings.txt")),
        ("sprites/CAR_H/stand.txt".into(), b"prop 4\n".to_vec()),
        ("sounds/shot.wav".into(), wav()),
    ]
}

/// Changes words, lines or bytes of `bytes`.
fn damage(bytes: &mut Vec<u8>, rng: &mut Rng) {
    if let Ok(text) = std::str::from_utf8(bytes)
        && rng.below(8) > 0
    {
        let mut lines: Vec<String> = text.lines().map(String::from).collect();
        let at = rng.below(lines.len());
        match rng.below(8) {
            0 => drop(lines.remove(at)),
            1 => lines.insert(at, lines[at].clone()),
            2 => {
                let other = rng.below(lines.len());
                lines.swap(at, other);
            }
            _ => {
                let mut words: Vec<&str> = lines[at].split(' ').collect();
                let word = rng.below(words.len());
                words[word] = rng.pick(&[
                    "0",
                    "-1",
                    "1e30",
                    "-1e30",
                    "nan",
                    "inf",
                    "0.0001",
                    "255",
                    "65536",
                    "4294967295",
                    "99999999999999999999",
                    "",
                    "none",
                    "\u{e9}\u{1F33E}",
                    "WHITE",
                    "pistol",
                ]);
                lines[at] = words.join(" ");
            }
        }
        *bytes = (lines.join("\n") + "\n").into_bytes();
        return;
    }
    let at = rng.below(bytes.len());
    match rng.below(3) {
        0 => bytes[at] ^= 1 << rng.below(8),
        1 => bytes[at] = rng.below(256) as u8,
        _ => bytes.truncate(at.max(1)),
    }
}

#[test]
fn damaged_content_is_refused_or_plays_and_never_panics() {
    common::isolate("damaged-content");
    pak::install(Some(common::read(&common::base())), None).expect("the pack installs");
    let own = data::fingerprint();
    let tries = std::env::var("LAST_HARVEST_FUZZ").map_or(60, |n| n.parse().unwrap());
    let mut rng = Rng(0x5EED_F00D);
    let bank = Bank::default();
    let mut played = 0;
    for i in 0..tries {
        let mut files = whole();
        for _ in 0..=rng.below(3) {
            let at = rng.below(files.len());
            damage(&mut files[at].1, &mut rng);
        }
        let bytes = common::bytes(&files);
        if pak::share_any(&bytes).is_err() {
            assert!(!data::is_shared(), "try {i}");
            continue;
        }
        played += 1;
        bank.over(&data::shared_sounds().unwrap(), 48_000.0);
        let map = if rng.below(2) == 0 { "field" } else { "" };
        let mut h = replay::Setup {
            map: map.into(),
            start_t: 300.0,
            bots: 2,
            ..replay::Setup::night(i as u64 + 1)
        }
        .build();
        for tick in 0..90 {
            h.update(&Input::default(), 1.0 / 60.0, &mut Vec::new());
            if tick % 30 == 0 {
                h.draw(&mut Frame::default(), false);
            }
        }
        drop(h);
        data::drop_shared();
        assert_eq!(data::fingerprint(), own, "try {i}");
    }
    assert!(played > tries / 10, "{played} of {tries} still played");
}
