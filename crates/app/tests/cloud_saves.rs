//! The save syncs through the platform's cloud-saves hook: fetched at launch, merged when it arrives, stored after.

use last_harvest::cloud::{CloudSave, NAME};
use last_harvest::platform::{Call, CloudFile, CloudSaves, Recorder};
use last_harvest_game::{Buttons, Difficulty, Game, Input, Records, Run, Save};

fn run(secs: u32) -> Run {
    Run {
        secs,
        kills: 7,
        level: 3,
        won: false,
        broke: false,
        difficulty: Difficulty::NORMAL,
        dps: 40,
        kit: Default::default(),
    }
}

fn with_records(mut save: Save, d: Difficulty, r: Records) -> Save {
    *save.records_mut(d).unwrap() = r;
    save
}

/// This device's save: its own settings, and some progress on normal and hard.
fn local() -> Save {
    let mut save = Save {
        music: 2,
        effects: 3,
        how_to_seen: true,
        mods_off: last_harvest_game::ModsOff::parse("this_device"),
        ..Save::default()
    };
    save = with_records(
        save,
        Difficulty::NORMAL,
        Records {
            kills: 100,
            nights: 5,
            found: 0b01,
            ..Records::default()
        },
    );
    save = with_records(
        save,
        Difficulty::HARD,
        Records {
            best: 300,
            nights: 1,
            ..Records::default()
        },
    );
    save.record(run(120));
    save
}

/// Launches a game on `save`, fetches and polls once, the way a shell does in its first frame.
fn launch(save: Save, cloud: &mut dyn CloudSaves) -> (Game, CloudSave, bool) {
    let mut game = Game::new(1);
    game.load(save);
    let mut sync = CloudSave::default();
    sync.fetch(cloud);
    let arrived = sync.poll(&mut game, cloud);
    (game, sync, arrived)
}

fn stored(seen: &Recorder) -> Vec<Vec<u8>> {
    seen.calls()
        .into_iter()
        .filter_map(|c| match c {
            Call::Store(name, bytes) => {
                assert_eq!(
                    name, NAME,
                    "only the save goes to the cloud; replays stay local"
                );
                Some(bytes)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn with_no_cloud_copy_the_local_save_stays_and_is_stored() {
    let seen = Recorder::new();
    let mut cloud = seen.clone();
    let (game, sync, arrived) = launch(local(), &mut cloud);
    assert!(arrived);
    assert_eq!(*game.save(), local());
    assert_eq!(stored(&seen), [local().to_text().into_bytes()]);
    sync.store(b"next write", &mut cloud);
    assert_eq!(
        stored(&seen).len(),
        2,
        "every write after the answer is stored"
    );
}

#[test]
fn a_newer_cloud_copy_brings_its_progress_and_leaves_this_devices_settings() {
    let mut newer = with_records(
        Save {
            music: 9,
            effects: 9,
            mods_off: last_harvest_game::ModsOff::parse("other_device"),
            how_to_seen: true,
            ..Save::default()
        },
        Difficulty::NORMAL,
        Records {
            kills: 900,
            nights: 40,
            dawns: 3,
            found: 0b11,
            ..Records::default()
        },
    );
    newer.record(run(600));
    let seen = Recorder::new();
    seen.put_cloud(NAME, newer.to_text().as_bytes());
    let mut cloud = seen.clone();
    let fresh = Save {
        music: 4,
        effects: 5,
        ..Save::default()
    };
    let (game, _, arrived) = launch(fresh.clone(), &mut cloud);
    assert!(arrived);
    let got = game.save();
    assert_eq!(
        got.records(Difficulty::NORMAL),
        newer.records(Difficulty::NORMAL)
    );
    assert_eq!(got.history, newer.history);
    assert!(got.how_to_seen);
    assert_eq!(
        (got.music, got.effects),
        (4, 5),
        "settings stay this device's"
    );
    assert_eq!(
        got.mods_off, fresh.mods_off,
        "and so does the mods-off list"
    );
    assert_eq!(seen.cloud(NAME), Some(got.to_text().into_bytes()));
}

#[test]
fn when_each_copy_holds_progress_the_other_lacks_nothing_is_lost() {
    let mut other = with_records(
        Save::default(),
        Difficulty::NORMAL,
        Records {
            kills: 50,
            nights: 9,
            found: 0b10,
            ..Records::default()
        },
    );
    other = with_records(
        other,
        Difficulty::EASY,
        Records {
            dawns: 2,
            nights: 2,
            ..Records::default()
        },
    );
    other.record(run(120));
    other.record(run(480));
    let seen = Recorder::new();
    seen.put_cloud(NAME, other.to_text().as_bytes());
    let mut cloud = seen.clone();
    let mut game = Game::new(1);
    game.load(local());
    let mut sync = CloudSave::default();
    sync.fetch(&mut cloud);
    sync.store(b"written before the answer", &mut cloud);
    assert!(
        stored(&seen).is_empty(),
        "nothing is stored before the cloud answers"
    );
    assert!(sync.poll(&mut game, &mut cloud));

    let got = game.save();
    assert_eq!(
        got.records(Difficulty::NORMAL),
        Records {
            kills: 100,
            nights: 9,
            found: 0b11,
            best_dps: 40,
            ..Records::default()
        }
    );
    assert_eq!(
        got.records(Difficulty::HARD),
        local().records(Difficulty::HARD)
    );
    assert_eq!(
        got.records(Difficulty::EASY),
        other.records(Difficulty::EASY)
    );
    assert_eq!(got.runs().map(|r| r.secs).collect::<Vec<_>>(), [120, 480]);
    assert_eq!((got.music, got.effects), (local().music, local().effects));
    assert_eq!(stored(&seen), [got.to_text().into_bytes()]);
    assert!(!sync.poll(&mut game, &mut cloud), "it merges once");
}

#[test]
fn progress_from_a_newer_build_stays_in_the_cloud_when_this_build_syncs() {
    let seen = Recorder::new();
    seen.put_cloud(
        NAME,
        b"record.normal=kills:3 fish:12 found:zap_v9\nrun=abyss,lost,2,60,5,1,zap_v9:2\n",
    );
    let mut cloud = seen.clone();
    for _ in 0..2 {
        let (game, _, _) = launch(local(), &mut cloud);
        let text = String::from_utf8(seen.cloud(NAME).unwrap()).unwrap();
        assert_eq!(text, game.save().to_text());
        let record = text
            .lines()
            .find(|l| l.starts_with("record.normal="))
            .unwrap();
        assert!(record.contains("kills:100 ") && record.ends_with(",zap_v9 fish:12"));
        assert_eq!(
            text.matches("run=abyss,lost,2,60,5,1,zap_v9:2\n").count(),
            1
        );
        assert_eq!(game.save().history.iter().flatten().count(), 2);
    }
}

/// A backend whose fetch never answers.
struct Silent(Recorder);

impl CloudSaves for Silent {
    fn fetch(&mut self, name: &str) {
        self.0.fetch(name);
    }
    fn store(&mut self, name: &str, bytes: &[u8]) {
        self.0.store(name, bytes);
    }
    fn poll_cloud(&mut self) -> Option<CloudFile> {
        None
    }
}

#[test]
fn a_fetch_that_never_answers_leaves_the_game_as_it_was_and_the_cloud_untouched() {
    let seen = Recorder::new();
    seen.put_cloud(NAME, b"another device's progress");
    let mut cloud = Silent(seen.clone());
    let (mut game, mut sync, arrived) = launch(local(), &mut cloud);
    assert!(!arrived);
    for _ in 0..600 {
        assert!(!sync.poll(&mut game, &mut cloud));
    }
    assert_eq!(*game.save(), local(), "the game starts on the local save");
    sync.store(local().to_text().as_bytes(), &mut cloud);
    assert_eq!(seen.calls(), [Call::Fetch(NAME.into())]);
    assert_eq!(
        seen.cloud(NAME).as_deref(),
        Some(&b"another device's progress"[..])
    );
}

/// Starts a night late, so standing still ends it soon, and plays it out.
fn play_a_night(game: &mut Game) {
    let press = |b| Input {
        pressed: b,
        ..Input::default()
    };
    game.start_clock(600.0);
    let nights = |g: &Game| g.save().records(Difficulty::default()).nights;
    let before = nights(game);
    for _ in 0..4 {
        game.update(&press(Buttons::A), 1.0 / 60.0);
        game.update(&Input::default(), 1.0 / 60.0);
    }
    for i in 0..60 * 240 {
        let b = if i % 30 == 0 {
            Buttons::A
        } else {
            Buttons::default()
        };
        game.update(&press(b), 1.0 / 60.0);
        if nights(game) > before {
            return;
        }
    }
    panic!("the night never ended");
}

#[test]
fn nights_played_apart_on_two_devices_add_up_through_the_cloud() {
    let fresh = |id: &str| {
        let mut game = Game::new(1);
        game.load(Save {
            how_to_seen: true,
            ..Save::default()
        });
        game.set_device(|| id.into());
        play_a_night(&mut game);
        game.save().clone()
    };
    let (deck, phone) = (fresh("deck"), fresh("phone"));
    let mut cloud = Recorder::new();
    let (_, _, _) = launch(deck.clone(), &mut cloud);
    let (phone, _, _) = launch(phone, &mut cloud);
    let (deck, _, _) = launch(deck, &mut cloud);
    let (again, _, _) = launch(phone.save().clone(), &mut cloud);
    for game in [&phone, &deck, &again] {
        assert_eq!(game.save().records(Difficulty::default()).nights, 2);
    }
}

/// A device with 100 kills meets a cloud copy that was reset and has 7 since.
fn meets_a_reset(cloud: &mut Recorder) -> (Game, CloudSave) {
    let with = |device: &str, reset, kills| {
        let line = |head: &str| format!("{head}=kills:{kills} nights:1\n");
        let text = format!("how_to=seen\nreset={reset}\ndevice={device}\n");
        let share = line(&format!("share.normal.{device}"));
        Save::parse(&(text + &line("record.normal") + &share))
    };
    cloud.store(NAME, with("deck2", 1, 7).to_text().as_bytes());
    let (game, sync, arrived) = launch(with("phone", 0, 100), cloud);
    assert!(!arrived && game.reset_unanswered());
    (game, sync)
}

fn answer(game: &mut Game, with: Buttons) {
    game.update(&Input::default(), 0.02);
    for pressed in [with, Buttons::default()] {
        let input = Input {
            pressed,
            ..Input::default()
        };
        game.update(&input, 0.02);
    }
}

#[test]
fn a_reset_on_another_device_waits_for_an_answer_and_can_be_undone_everywhere() {
    for (with, kills) in [(Buttons::A, 107), (Buttons::X, 7)] {
        let mut cloud = Recorder::new();
        let (mut game, mut sync) = meets_a_reset(&mut cloud);
        let before = stored(&cloud).len();
        answer(&mut game, Buttons::B);
        assert!(game.reset_unanswered(), "B answers nothing");
        assert!(!sync.poll(&mut game, &mut cloud));
        sync.store(b"held", &mut cloud);
        assert_eq!(
            stored(&cloud).len(),
            before,
            "nothing is sent before the answer"
        );
        assert_eq!(game.save().records(Difficulty::NORMAL).kills, 100);

        answer(&mut game, with);
        assert!(sync.poll(&mut game, &mut cloud), "synced once answered");
        assert_eq!(game.save().records(Difficulty::NORMAL).kills, kills);
        let other = Save::parse(
            "reset=1\ndevice=deck2\nrecord.normal=kills:7 nights:1\nshare.normal.deck2=kills:7 nights:1\n",
        );
        let (deck, _, arrived) = launch(other, &mut cloud);
        assert!(arrived, "the device that was reset isn't asked");
        assert_eq!(deck.save().records(Difficulty::NORMAL).kills, kills);
    }
}

#[test]
fn a_device_with_no_progress_takes_a_reset_without_asking() {
    let mut cloud = Recorder::new();
    cloud.store(NAME, b"reset=2\nrecord.normal=kills:3\n");
    let (game, _, arrived) = launch(Save::default(), &mut cloud);
    assert!(arrived && !game.reset_unanswered());
    assert_eq!(
        (
            game.save().reset,
            game.save().records(Difficulty::NORMAL).kills
        ),
        (2, 3)
    );
}

#[test]
fn a_third_device_isnt_asked_about_a_reset_that_was_already_undone() {
    let mut cloud = Recorder::new();
    let (mut phone, mut sync) = meets_a_reset(&mut cloud);
    let laptop = phone.save().clone();
    answer(&mut phone, Buttons::A);
    assert!(sync.poll(&mut phone, &mut cloud));
    let (laptop, _, arrived) = launch(laptop, &mut cloud);
    assert!(arrived && !laptop.reset_unanswered());
    assert_eq!(laptop.save().records(Difficulty::NORMAL).kills, 107);
}
