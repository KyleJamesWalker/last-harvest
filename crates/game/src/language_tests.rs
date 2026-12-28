use crate::menu::{self, Page};
use crate::netplay_tests::Pair;
use crate::save::{LookId, TextSize};
use crate::tests::{
    in_photo_mode, on_the_night_in_photos, overlapping, press, recorded_night_with, screens_at,
    text_outside, texts, watching,
};
use crate::{
    Buttons, Canvas, Dropped, Fate, Game, Input, Inside, Run, Save, Scene, Shape, State, data,
    hardware, harvest,
};

const DT: f32 = 1.0 / 60.0;

/// Every screen and mode a player reads, beyond `screens_at`'s pages.
fn every_screen(text: TextSize) -> Vec<(String, Canvas)> {
    let mut out = screens_at(text);
    let sized = |game: &mut Game| {
        game.load(Save {
            text,
            how_to_seen: true,
            ..game.save().clone()
        })
    };
    let mut shot = |game: &mut Game, name: &str| {
        game.update(&Input::default(), DT);
        let f = game.draw();
        out.push((format!("{name} top"), f.top));
        out.push((format!("{name} bottom"), f.bottom));
        for (i, v) in f.views.into_iter().enumerate() {
            out.push((format!("{name} view {}", i + 2), v));
        }
    };

    let mut game = Game::new(1);
    sized(&mut game);
    (game.backlights, game.frame_caps, game.can_quit) = (true, true, true);
    game.set_windowed(true);
    game.set_mouse(true);
    game.set_keyboard(true);
    game.set_metrics_offered(true);
    game.set_folder("");
    game.set_online(true);
    game.set_players(3);
    game.save.metrics = crate::save::Consent::No;
    game.packs = vec![
        data::FoundPack {
            file: "a.pak".into(),
            key: "autumn".into(),
            name: "Autumn".into(),
            item: None,
            on: true,
        },
        data::FoundPack {
            file: "b.pak".into(),
            key: "b".into(),
            name: "Bees".into(),
            item: Some(u64::MAX),
            on: false,
        },
    ];
    shot(&mut game, "full title");
    game.page = Page::Mods;
    shot(&mut game, "mods");
    game.packs[1].on = true;
    shot(&mut game, "mods as they are");
    game.set_items_offered(true);
    game.set_items_changed(true);
    game.set_edits_packs(true);
    game.set_restarts(true);
    game.mod_row = 3;
    shot(&mut game, "mods from a store");
    game.set_items_offered(false);
    game.set_items_changed(false);
    game.set_edits_packs(false);
    game.mod_row = 0;
    game.page = Page::Settings;
    for row in 0..game.settings_list().len() {
        game.setting = row;
        shot(&mut game, &format!("setting {row}"));
    }
    game.save.one_screen = true;
    game.save.controls.bind(Buttons::X, Buttons::R1);
    game.reset_armed = 2.0;
    shot(&mut game, "armed");
    for row in 0..=crate::controls::ACTIONS.len() {
        game.rebind = Some(menu::Rebind::default());
        for _ in 0..row {
            press(&mut game, Buttons::DOWN);
        }
        shot(&mut game, &format!("control {row}"));
        press(&mut game, Buttons::A);
        shot(&mut game, &format!("control {row} pressed"));
        press(&mut game, Buttons::L2);
        shot(&mut game, &format!("control {row} bound"));
        press(&mut game, Buttons::L2);
    }
    game.rebind = None;
    for page in [Page::Main, Page::HowTo, Page::Setup, Page::Stats] {
        game.page = page;
        shot(&mut game, &format!("one screen {page:?}"));
    }
    game.set_metrics_on_by_default(true);
    game.page = Page::Share;
    shot(&mut game, "play stats notice");
    game.set_metrics_on_by_default(false);
    game.separate = Some(("W".repeat(32), Save::default()));
    game.page = Page::Separate;
    shot(&mut game, "separate save");
    game.separate = None;
    game.reset_elsewhere = Some(Save::default());
    game.page = Page::ResetElsewhere;
    shot(&mut game, "reset elsewhere");
    game.reset_elsewhere = None;
    game.page = Page::Main;
    let every = [
        Inside::Enemies,
        Inside::Players,
        Inside::Props,
        Inside::Maps,
        Inside::Farms,
        Inside::Sprites,
        Inside::Sounds,
        Inside::Tables,
    ];
    for fate in [
        Fate::New,
        Fate::Replaces("WW ".repeat(12)),
        Fate::Already,
        Fate::Refused("WW ".repeat(60)),
    ] {
        let name = format!("dropped {fate:?}");
        game.offer_dropped(Dropped {
            file: "WW ".repeat(12),
            name: "WW ".repeat(8),
            inside: every.map(|i| (i, 88)).to_vec(),
            fate,
        });
        shot(&mut game, &name);
        game.drops = Default::default();
        game.page = Page::Main;
    }
    game.dropped_added(&"WW ".repeat(8), None);
    game.page = Page::Dropped;
    shot(&mut game, "dropped added");
    game.drops = Default::default();
    game.set_publishes(true);
    game.page = Page::Mods;
    game.draw();
    game.open_publish();
    shot(&mut game, "publish none");
    for published in [false, true] {
        game.set_own_packs(vec![crate::OwnPack {
            file: "WW ".repeat(12),
            words: crate::PackWords {
                title: "WW ".repeat(20),
                about: "WW ".repeat(66),
                ..Default::default()
            },
            published,
        }]);
        for row in 0..8 {
            shot(&mut game, &format!("publish {published} {row}"));
            press(&mut game, Buttons::DOWN);
        }
    }
    for row in 1..=2 {
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::A);
        shot(&mut game, &format!("publish typing {row}"));
        press(&mut game, Buttons::START);
    }
    for sending in [
        crate::Sending::Checking,
        crate::Sending::On(Some(100)),
        crate::Sending::Hidden,
        crate::Sending::Done,
        crate::Sending::Failed("WW ".repeat(60)),
    ] {
        let name = format!("publish {sending:?}");
        game.set_sending(sending);
        shot(&mut game, &name);
    }
    game.publish = Default::default();
    game.set_publishes(false);
    game.reset_shown = 2.0;
    game.page = Page::Main;
    game.save.one_screen = false;
    shot(&mut game, "reset");
    game.page = Page::Enemies;
    for i in 0..harvest::roster().enemies.len() {
        game.enemy = i;
        game.save.enemies_off = u64::from(i == 1) << i;
        shot(&mut game, &format!("enemy {i}"));
    }
    game.save.enemies_off = 0;
    game.page = Page::Setup;
    for i in 0..6 {
        press(&mut game, Buttons::DOWN);
        press(&mut game, Buttons::RIGHT);
        shot(&mut game, &format!("setup {i}"));
    }
    let difficulty = game.save.difficulty;
    let run = |won| Run {
        won,
        difficulty,
        ..Run::default()
    };
    let runs = [run(true), run(false)];
    for i in 0..10 {
        game.save.record(runs[i % 2]);
    }
    game.save.player = LookId::default();
    game.page = Page::History;
    shot(&mut game, "history");
    game.page = Page::Credits;
    for i in 0..3 {
        shot(&mut game, &format!("credits {i}"));
        press(&mut game, Buttons::RIGHT);
    }
    game.page = Page::Daily;
    shot(&mut game, "daily without a clock");
    game.set_clock(86_400 * 20_000);
    shot(&mut game, "daily locked");
    game.unlock_everything();
    shot(&mut game, "daily");
    let today = game.today.unwrap();
    game.set_daily_board(&today.key(), Vec::new());
    game.daily_ended(today.0, &run(false));
    shot(&mut game, "daily played");
    game.daily_ended(today.0, &run(true));
    game.set_daily_board(
        &today.key(),
        vec![("ana".into(), game.daily_best().unwrap().packed())],
    );
    shot(&mut game, "daily board");
    game.page = Page::Online;
    shot(&mut game, "online");
    game.set_lan(Some(5));
    game.set_nearby(vec!["192.168.1.7:12525".into()]);
    shot(&mut game, "online lan");
    game.page = Page::Join;
    shot(&mut game, "join");
    press(&mut game, Buttons::Y);
    shot(&mut game, "join nearby");
    game.page = Page::Relay;
    shot(&mut game, "relay");
    game.host_lan(Some("ACDEF"));
    shot(&mut game, "lobby");
    game.leave_online(true);
    shot(&mut game, "closed");
    game.state = State::Hardware(hardware::Hardware::default());
    game.system.battery = Some(crate::system::Battery {
        percent: 50,
        charging: true,
    });
    shot(&mut game, "hardware");
    game.paused = true;
    game.volume_shown = 1.0;
    game.save.fps = true;
    shot(&mut game, "paused hardware");

    let mut pair = Pair::started();
    for (i, g) in pair.games.iter_mut().enumerate() {
        sized(g);
        shot(g, &format!("online run {i}"));
    }
    pair.press(0, Buttons::START);
    for (i, g) in pair.games.iter_mut().enumerate() {
        shot(g, &format!("online paused {i}"));
    }
    pair.press(0, Buttons::START);
    if let State::Harvest(h) = &mut pair.games[0].state {
        h.fall_for_test(1);
    }
    pair.idle(0.5);
    shot(&mut pair.games[0], "teammate down");
    pair.idle(harvest::TURNED_FOR_TEST + 0.2);
    for (i, g) in pair.games.iter_mut().enumerate() {
        shot(g, &format!("leading {i}"));
    }
    if let State::Harvest(h) = &mut pair.games[0].state {
        h.fell_leader_for_test(1);
    }
    pair.idle(0.3);
    shot(&mut pair.games[1], "rising again");

    let mut game = Game::new(4);
    game.set_players(2);
    sized(&mut game);
    game.open(Scene::Harvest);
    game.set_view_rects(vec![[0.0, 0.0, 640.0, 720.0], [640.0, 0.0, 640.0, 720.0]]);
    shot(&mut game, "split");
    press(&mut game, Buttons::START);
    shot(&mut game, "split paused");
    press(&mut game, Buttons::START);
    if let State::Harvest(h) = &mut game.state {
        h.end_for_test(true, 30.0);
    }
    shot(&mut game, "split over");

    for one_screen in [false, true] {
        let name = if one_screen { "one screen" } else { "two" };
        for t in [0.0, 180.0, 420.0, 598.0] {
            let mut game = Game::new(1);
            sized(&mut game);
            game.save.one_screen = one_screen;
            game.start_clock(t);
            game.start_with("pistol,hollow_points:5,maul:2");
            game.open(Scene::Harvest);
            for i in 0..3 {
                for _ in 0..60 {
                    game.update(&Input::default(), DT);
                }
                shot(&mut game, &format!("{name} run from {t} at {i}"));
            }
            press(&mut game, Buttons::START);
            shot(&mut game, &format!("{name} run from {t} paused"));
            press(&mut game, Buttons::START);
            if let State::Harvest(h) = &mut game.state {
                h.deal_cards_with_rerolls(2);
            }
            shot(&mut game, &format!("{name} run from {t} cards"));
            press(&mut game, Buttons::Y);
            shot(&mut game, &format!("{name} run from {t} favoring"));
            press(&mut game, Buttons::Y);
            press(&mut game, Buttons::L1);
            shot(&mut game, &format!("{name} run from {t} banishing"));
        }
        let mut game = in_photo_mode(true);
        sized(&mut game);
        game.save.one_screen = one_screen;
        for i in 0..8 {
            shot(&mut game, &format!("{name} photo {i}"));
            press(&mut game, Buttons::R2);
            shot(&mut game, &format!("{name} photo {i} changed"));
            press(&mut game, Buttons::L2);
        }
        for captures in [true, false] {
            let mut game = on_the_night_in_photos(captures);
            sized(&mut game);
            game.save.one_screen = one_screen;
            shot(&mut game, &format!("{name} reel {captures}"));
        }
    }

    for touch_grenades in [false, true] {
        let mut game = in_photo_mode(true);
        game.set_phone(Some([2400.0, 1080.0]));
        game.set_touch(true);
        game.save.touch_grenades = touch_grenades;
        for i in 0..8 {
            shot(&mut game, &format!("phone {touch_grenades} photo {i}"));
            press(&mut game, Buttons::L2);
        }
        let mut game = Game::new(1);
        game.set_phone(Some([2400.0, 1080.0]));
        game.set_touch(true);
        sized(&mut game);
        game.save.touch_grenades = touch_grenades;
        for page in [Page::Main, Page::HowTo, Page::Settings] {
            game.page = page;
            shot(&mut game, &format!("phone {touch_grenades} {page:?}"));
        }
    }

    let mut game = watching(recorded_night_with(300, 1));
    sized(&mut game);
    shot(&mut game, "replay");
    press(&mut game, Buttons::A);
    shot(&mut game, "replay paused");
    press(&mut game, Buttons::A);
    for _ in 0..400 {
        game.update(&Input::default(), DT);
    }
    shot(&mut game, "replay ended");
    press(&mut game, Buttons::B);
    shot(&mut game, "replays");
    let (_, _, raw) = harvest::last_stand(true);
    let mut game = watching(raw);
    sized(&mut game);
    shot(&mut game, "replay with photos");
    press(&mut game, Buttons::X);
    shot(&mut game, "replay photo mode");
    out
}

/// Every screen at both text sizes, in the language of `locale`.
fn every_screen_in(locale: &str) -> Vec<(String, Canvas)> {
    crate::set_device_language(locale);
    let out = [TextSize::Normal, TextSize::Large]
        .into_iter()
        .flat_map(|text| {
            let named = move |(name, c)| (format!("{text:?} {name}"), c);
            every_screen(text).into_iter().map(named)
        })
        .collect();
    crate::set_device_language("");
    out
}

#[test]
fn every_screen_plays_in_spanish_and_fits() {
    let (en, es) = (every_screen_in("en"), every_screen_in("es"));
    let left = left_in_english(&en, &es);
    assert!(left.is_empty(), "still in English: {left:#?}");
    let bad = misfits(&en, &es);
    assert!(bad.is_empty(), "{bad:#?}");
    let unfilled: Vec<_> = en
        .iter()
        .chain(&es)
        .flat_map(|(name, c)| texts(c).into_iter().map(move |t| (name, t)))
        .filter(|(_, t)| t.contains('{'))
        .collect();
    assert!(unfilled.is_empty(), "no such button: {unfilled:#?}");
}

#[test]
fn split_views_on_a_1280x800_screen_draw_no_letter_under_9_pixels() {
    for (n, h) in [(2, 800.0), (4, 400.0)] {
        let mut game = Game::new(4);
        game.set_players(n);
        game.set_phone(Some([1280.0, 800.0]));
        game.start_with("pistol,hollow_points:5,maul:2");
        game.start_clock(420.0);
        game.open(Scene::Harvest);
        game.set_view_rects(vec![[0.0, 0.0, 640.0, h]; n]);
        let look = |game: &mut Game, name: &str| {
            let f = game.draw_at(1.0);
            for c in std::iter::once(&f.top).chain(&f.views) {
                let px = 640.0 / c.size.unwrap()[0];
                for s in &c.shapes {
                    if let Shape::Text { text, size, .. } = s {
                        let cap = size * px * crate::comfort::CAP;
                        assert!(cap > 8.95, "{n} players, {name}: {text:?} is {cap} px");
                    }
                }
            }
        };
        for _ in 0..180 {
            game.update_all(&vec![Input::default(); n], DT);
        }
        look(&mut game, "run");
        press(&mut game, Buttons::START);
        look(&mut game, "paused");
        press(&mut game, Buttons::START);
        if let State::Harvest(h) = &mut game.state {
            h.deal_cards_with_rerolls(2);
        }
        look(&mut game, "cards");
        if let State::Harvest(h) = &mut game.state {
            h.end_for_test(false, 30.0);
        }
        look(&mut game, "over");
    }
}

type Screens = [(String, Canvas)];

/// What a Spanish screen says as its English one does.
fn left_in_english(en: &Screens, es: &Screens) -> std::collections::BTreeSet<String> {
    // Names, and words the languages share.
    const SAME: &[&str] = &[
        "1. ana",
        "60 fps",
        "Auto",
        "Autumn",
        "Bees",
        "Enter",
        "Molotov",
        "Normal",
        "SoC --  GPU --",
        "Start",
        "Tab",
        "a.pak   id autumn",
        "b.pak",
        "lh-relay.vps.pocketsquirrel.com",
    ];
    let mut left = std::collections::BTreeSet::new();
    for ((name, a), (other, b)) in en.iter().zip(es) {
        assert_eq!(name, other);
        // The credits name people, works and licenses; the hardware test is for developers.
        if name.to_lowercase().contains("credits") || name.contains("hardware") {
            continue;
        }
        let english = texts(a);
        for text in texts(b) {
            let word = text
                .split(|c: char| !c.is_alphabetic())
                .any(|w| w.len() > 2);
            if word
                && english.contains(&text)
                && !text.ends_with("UTC")
                && !SAME.contains(&text.as_str())
            {
                left.insert(text);
            }
        }
    }
    left
}

/// Where a Spanish label leaves the screen, runs over another or is cut short, and the English ones don't.
fn misfits(en: &Screens, es: &Screens) -> Vec<String> {
    let screens = |found: Vec<String>| found.into_iter().collect::<std::collections::BTreeSet<_>>();
    let was = screens(text_outside(en).into_iter().map(|f| f.0).collect());
    let mut bad: Vec<String> = text_outside(es)
        .into_iter()
        .filter(|(name, _)| !was.contains(name))
        .map(|(name, text)| format!("{name}: {text:?} leaves the screen"))
        .collect();
    let was = screens(overlapping(en).into_iter().map(|f| f.0).collect());
    bad.extend(
        overlapping(es)
            .into_iter()
            .filter(|(name, ..)| !was.contains(name))
            // The cards' keys lie over the dimmed kit, whose labels are its levels.
            .filter(|(name, a, _)| {
                let cards = ["cards", "favoring", "banishing"];
                !(cards.iter().any(|c| name.contains(c)) && a.parse::<u32>().is_ok())
            })
            .map(|(name, a, b)| format!("{name}: {a:?} over {b:?}")),
    );
    for ((name, a), (_, b)) in en.iter().zip(es) {
        let cut = |c: &Canvas| texts(c).iter().filter(|t| t.ends_with("...")).count();
        if cut(b) > cut(a) {
            let short: Vec<_> = texts(b)
                .into_iter()
                .filter(|t| t.ends_with("..."))
                .collect();
            bad.push(format!("{name}: cut short {short:?}"));
        }
    }
    bad
}

#[test]
fn the_language_changes_no_replay_and_only_its_own_line_of_a_save() {
    let night = || recorded_night_with(300, 1);
    let en = night();
    crate::set_device_language("es");
    assert!(en == night(), "the same night records the same bytes");
    crate::set_device_language("");
    let last = |locale| {
        crate::set_device_language(locale);
        harvest::last_stand(true).2
    };
    assert!(last("en") == last("es"), "to its end, with its photos");
    crate::set_device_language("");

    let mut game = Game::new(1);
    let was = game.save().to_text();
    assert!(!was.contains("language"), "unset until chosen");
    let list = game.settings_list();
    let row = list.iter().position(|s| *s == menu::Setting::Language);
    (game.page, game.setting) = (Page::Settings, row.unwrap());
    press(&mut game, Buttons::RIGHT);
    assert!(texts(&game.draw().bottom).contains(&"Idioma".to_string()));
    let text = game.save().to_text();
    assert_eq!(text.replace("language=es\n", ""), was);
    let chosen = Save::parse(&text);
    assert_eq!(
        Save::default().with_progress_of(&chosen).language,
        None,
        "a cloud copy brings progress, not this device's language"
    );
    let mut back = Game::new(1);
    back.load(chosen);
    assert!(texts(&back.draw().bottom).contains(&"Jugar".to_string()));
    press(&mut game, Buttons::RIGHT);
    assert!(texts(&game.draw().bottom).contains(&"Language".to_string()));
}

#[test]
fn an_online_night_is_the_same_whatever_language_each_player_reads() {
    let night = |client: Option<&str>| {
        let mut pair = Pair::started();
        if let Some(code) = client {
            let save = format!("{}language={code}\n", pair.games[1].save().to_text());
            pair.games[1].save.language = Save::parse(&save).language;
        }
        let mut spots = Vec::new();
        for i in 0..8 {
            let b = [Buttons::UP, Buttons::LEFT, Buttons::A, Buttons::DOWN][i % 4];
            pair.press(i % 2, b);
            if i == 4
                && let State::Harvest(h) = &mut pair.games[0].state
            {
                h.deal_cards_with_rerolls(2);
            }
            pair.idle(0.4);
            spots.push(format!(
                "{:?}",
                pair.games.each_ref().map(Game::player_spots)
            ));
        }
        let hosts = match &pair.games[0].state {
            State::Harvest(h) => harvest::checksum_for_test(h),
            _ => panic!("the host left the night"),
        };
        (spots, hosts, texts(&pair.games[1].draw().top))
    };
    let (en, es) = (night(None), night(Some("es")));
    assert_eq!((en.0, en.1), (es.0, es.1));
    assert_ne!(en.2, es.2, "the client reads Spanish");
}
