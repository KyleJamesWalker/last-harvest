//! Play stats reach the metrics hook through the shells' `serve` only once the player shares them.

use last_harvest::platform::{self, Field, Hooks, Recorder};
use last_harvest_game::sandbox::{self, Plan};
use last_harvest_game::{Ask, CardCount, Consent, Fall, Game, Note, Run, Save, Told};

#[test]
fn a_night_sends_its_end_and_one_pick_per_powerup_it_ended_with() {
    let night = sandbox::night(&Plan {
        until: Some(40.0),
        ..Plan::new(sandbox::parse_build("pistol:3,knife:2").unwrap())
    });
    let seen = Recorder::new();
    let mut backend = seen.clone();
    let mut t = last_harvest::metrics::Telemetry::new(None);
    t.frame(
        Consent::Yes,
        &[Ask::RunEnded(night.run, Box::new(night.told.clone()))],
        &mut backend,
        0.0,
    );
    t.frame(
        Consent::Yes,
        &[],
        &mut backend,
        last_harvest::metrics::FLUSH_EVERY,
    );
    let got = seen.delivered();
    let end = got.iter().find(|e| e.name == "run_end").unwrap();
    assert_eq!(
        end.field("kills"),
        Some(&Field::Number(night.run.kills.into()))
    );
    assert_eq!(
        end.field("build"),
        Some(&Field::Text("pistol:3 knife:2".into()))
    );
    assert_eq!(night.run.secs, 40);
    assert!(
        got.iter()
            .filter(|e| e.name == "run_end" || e.name == "build_pick")
            .all(|e| e.field("secs") == Some(&Field::Number(60.0))),
        "a night's length goes out to the nearest minute: {got:?}"
    );
    let picks: Vec<_> = got
        .iter()
        .filter(|e| e.name == "build_pick")
        .map(|e| (e.field("powerup").cloned(), e.field("level").cloned()))
        .collect();
    assert_eq!(
        picks,
        [
            (Some(Field::Text("pistol".into())), Some(Field::Number(3.0))),
            (Some(Field::Text("knife".into())), Some(Field::Number(2.0))),
        ]
    );
    let run = end.field("run_id").cloned().expect("a run id");
    assert!(
        got.iter()
            .filter(|e| ["build_pick", "death", "card"].contains(&e.name.as_str()))
            .all(|e| e.field("run_id") == Some(&run)),
        "a night's reports share its run id"
    );
    let text = |k: &str| match end.field(k) {
        Some(Field::Text(t)) => t.clone(),
        other => panic!("{k}: {other:?}"),
    };
    assert_eq!(
        [text("character"), text("map"), text("night")],
        ["farmer", "farm", "normal"]
    );
    let damage = |e: &&platform::Event| match e.field("damage") {
        Some(Field::Number(n)) => *n,
        other => panic!("damage: {other:?}"),
    };
    let dealt: f64 = got
        .iter()
        .filter(|e| e.name == "build_pick")
        .map(|e| damage(&e))
        .sum();
    assert!(dealt > 0.0, "the weapons' damage goes with them");

    t.frame(
        Consent::Yes,
        &[Ask::RunEnded(night.run, Box::new(night.told.clone()))],
        &mut backend,
        0.0,
    );
    t.frame(
        Consent::Yes,
        &[],
        &mut backend,
        last_harvest::metrics::FLUSH_EVERY,
    );
    let ends: Vec<_> = seen
        .delivered()
        .into_iter()
        .filter(|e| e.name == "run_end")
        .map(|e| e.field("run_id").cloned())
        .collect();
    assert_eq!(ends.len(), 2);
    assert_ne!(ends[0], ends[1], "each night gets its own");
}

#[test]
fn a_death_and_the_cards_go_out_one_report_each() {
    let run = Run {
        secs: 200,
        ..Run::default()
    };
    let told = Told {
        character: "farmer".into(),
        map: "farm".into(),
        night: "couch",
        players: 2,
        falls: vec![Fall {
            by: "walker".into(),
            secs: 95,
        }],
        cards: vec![CardCount {
            powerup: "crows".into(),
            offered: 3,
            taken: 1,
            first_at: 4,
        }],
        ..Told::default()
    };
    let sent = last_harvest::metrics::night(&run, &told);
    let of = |name: &str| sent.iter().find(|e| e.name == name).expect(name);
    let (text, n) = (
        |t: &str| Some(Field::Text(t.into())),
        |v: f64| Some(Field::Number(v)),
    );
    let (death, card) = (of("death"), of("card"));
    assert_eq!(death.field("killer").cloned(), text("walker"));
    assert_eq!(
        death.field("secs").cloned(),
        n(120.0),
        "to the nearest minute"
    );
    assert_eq!(card.field("powerup").cloned(), text("crows"));
    assert_eq!(
        ["offered", "taken", "level"].map(|k| card.field(k).cloned()),
        [n(3.0), n(1.0), n(4.0)]
    );
    assert_eq!(of("run_end").field("players").cloned(), n(2.0));
}

#[test]
fn a_note_goes_out_with_its_night_but_not_that_nights_id() {
    let seen = Recorder::new();
    let mut backend = seen.clone();
    let mut t = last_harvest::metrics::Telemetry::new(None);
    let note = Note {
        text: "Too many crows".into(),
        tags: vec!["fun", "bug"],
        told: Told {
            character: "farmer".into(),
            ..Told::default()
        },
        ..Note::default()
    };
    t.frame(
        Consent::Yes,
        &[Ask::Note(Box::new(note))],
        &mut backend,
        0.0,
    );
    let got = seen.delivered();
    let sent = got.iter().find(|e| e.name == "note").expect("the note");
    assert_eq!(
        sent.field("note"),
        Some(&Field::Text("Too many crows".into()))
    );
    assert_eq!(sent.field("tags"), Some(&Field::Text("fun,bug".into())));
    assert!(sent.field("run_id").is_none());
}

fn played(metrics: Consent) -> Game {
    let mut game = Game::new(1);
    let mut save = Save {
        metrics,
        ..Save::default()
    };
    save.records_mut(last_harvest_game::Difficulty::NORMAL)
        .unwrap()
        .nights = 1;
    game.load(save);
    game
}

#[test]
fn serve_sends_nothing_until_the_player_shares_and_then_their_install() {
    let seen = Recorder::new();
    let mut hooks = Hooks::new(Box::new(seen.clone()), None);
    let mut game = played(Consent::Unasked);
    for _ in 0..3 {
        platform::serve(&mut game, &mut hooks, 60.0);
    }
    assert!(
        seen.delivered().is_empty() && seen.calls().len() == 1,
        "the achievement alone: {:?}",
        seen.calls()
    );

    let mut game = played(Consent::Yes);
    for _ in 0..3 {
        platform::serve(&mut game, &mut hooks, 60.0);
    }
    let names: Vec<String> = seen.delivered().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["install", "launch"]);
}
