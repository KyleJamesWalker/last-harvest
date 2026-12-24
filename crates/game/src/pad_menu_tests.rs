use crate::controls::{Controls, Scope};
use crate::menu::Page;
use crate::tests::texts;
use crate::{Buttons, Game, Input, InputTracker, PadFamily, RawInput, Save, Scene, State, pad};

const DT: f32 = 1.0 / 60.0;
/// The face buttons by where they sit on a pad, as the platforms read them.
const RIGHT: Buttons = Buttons::A;
const BOTTOM: Buttons = Buttons::B;
const TOP: Buttons = Buttons::X;

const FAMILIES: [PadFamily; 3] = [PadFamily::Nintendo, PadFamily::Xbox, PadFamily::PlayStation];

/// Where a pad confirms and goes back in menus.
fn confirm_and_back(family: PadFamily) -> [Buttons; 2] {
    match family {
        PadFamily::Nintendo | PadFamily::Keyboard => [RIGHT, BOTTOM],
        PadFamily::Xbox | PadFamily::PlayStation => [BOTTOM, RIGHT],
    }
}

/// A game played on pads, one a seat.
struct Player {
    game: Game,
    pads: Vec<(PadFamily, InputTracker)>,
}

impl Player {
    fn new(families: &[PadFamily]) -> Self {
        let mut game = Game::new(3);
        game.load(Save {
            how_to_seen: true,
            ..Save::default()
        });
        game.set_players(families.len());
        for (seat, &f) in families.iter().enumerate() {
            game.set_seat_family(seat, f);
        }
        Self {
            game,
            pads: families
                .iter()
                .map(|&f| (f, InputTracker::default()))
                .collect(),
        }
    }

    /// One step with each pad's buttons, by where they sit, held.
    fn hold(&mut self, held: &[Buttons]) {
        let inputs: Vec<Input> = self
            .pads
            .iter_mut()
            .enumerate()
            .map(|(i, (family, t))| {
                t.frame(RawInput {
                    held: family.mark(held.get(i).copied().unwrap_or_default()),
                    ..RawInput::default()
                })
            })
            .collect();
        self.game.update_all(&inputs, DT);
    }

    /// Presses `b` on player 1's pad and lets it go.
    fn tap(&mut self, b: Buttons) {
        self.hold(&[b]);
        self.hold(&[]);
    }

    fn deal(&mut self) {
        let State::Harvest(h) = &mut self.game.state else {
            panic!("a run is on")
        };
        h.deal_cards_with_rerolls(1);
    }

    fn scope(&self) -> Scope {
        self.game.scope()
    }

    /// Runs on until the cards are gone, or gives up after two seconds.
    fn picked(&mut self, held: Buttons) -> bool {
        (0..120).any(|_| {
            self.hold(&[held]);
            self.scope() == Scope::Run
        })
    }
}

fn screen(game: &mut Game) -> String {
    let f = game.draw_at(1.0);
    [texts(&f.top), texts(&f.bottom)].concat().join("\n")
}

#[test]
fn each_family_confirms_and_goes_back_with_its_own_button_and_the_hints_say_so() {
    for (family, back, run) in [
        (PadFamily::Nintendo, "B: Back", "A / B"),
        (PadFamily::Xbox, "B: Back", "B / A"),
        (PadFamily::PlayStation, "Circle: Back", "Circle / Cross"),
    ] {
        let [confirm, leave] = confirm_and_back(family);
        let mut p = Player::new(&[family]);
        p.tap(leave);
        assert_eq!(
            p.game.page,
            Page::Main,
            "{family:?}: back does nothing here"
        );
        p.tap(confirm);
        assert_eq!(p.game.page, Page::Setup, "{family:?} confirms");
        let shown = screen(&mut p.game);
        assert!(shown.contains(back), "{family:?}: {shown}");
        assert_eq!(pad::hint("{A} / {B}"), run, "a run's jobs stay put");
        p.tap(leave);
        assert_eq!(p.game.page, Page::Main, "{family:?} goes back");
    }
    pad::set_active(PadFamily::Keyboard);
    assert_eq!(pad::menu_hint("{A} {B}"), "E R");
    assert_eq!(pad::card_hint("{X}"), "F");
    pad::set_active(PadFamily::Nintendo);
}

#[test]
fn a_run_records_the_same_buttons_whatever_the_pad() {
    let night = |family: PadFamily| {
        let [confirm, back] = confirm_and_back(family);
        let mut p = Player::new(&[family]);
        p.game.record_replays(Vec::new());
        p.game.open(Scene::Harvest);
        for held in [
            Buttons::UP,
            Buttons::UP | RIGHT,
            BOTTOM,
            Buttons::NONE,
            Buttons::START,
            Buttons::NONE,
            confirm,
            Buttons::NONE,
            Buttons::LEFT,
            Buttons::START,
            Buttons::NONE,
            back,
            Buttons::NONE,
            RIGHT,
        ] {
            for _ in 0..20 {
                p.hold(&[held]);
            }
        }
        assert_eq!(p.scope(), Scope::Run, "{family:?} is out of the menu");
        p.game.end_replays().pop().expect("a replay")
    };
    let own = night(PadFamily::Nintendo);
    assert!(night(PadFamily::Xbox) == own);
    assert!(night(PadFamily::PlayStation) == own);
}

#[test]
fn a_button_held_as_the_cards_come_up_or_the_run_pauses_waits_for_a_fresh_press() {
    for family in FAMILIES {
        let [confirm, back] = confirm_and_back(family);
        let pick = if family == PadFamily::Nintendo {
            TOP
        } else {
            confirm
        };
        for held in [RIGHT, BOTTOM, TOP] {
            let mut p = Player::new(&[family]);
            p.game.open(Scene::Harvest);
            p.hold(&[held]);
            p.deal();
            assert!(!p.picked(held), "{family:?}: {held:?} was only held");
            assert_eq!(p.scope(), Scope::Cards);
            p.hold(&[]);
            assert!(p.picked(pick), "{family:?} picks once pressed");
        }
        for held in [RIGHT, BOTTOM] {
            let mut p = Player::new(&[family]);
            p.game.open(Scene::Harvest);
            p.hold(&[held]);
            p.hold(&[held | Buttons::START]);
            for _ in 0..30 {
                p.hold(&[held]);
                assert_eq!(p.scope(), Scope::Menu, "{family:?}: {held:?} was only held");
            }
            p.hold(&[]);
            p.tap(back);
            assert_eq!(p.scope(), Scope::Run, "{family:?} resumes");
        }
    }
}

#[test]
fn the_cards_name_the_button_that_picks() {
    for (family, name) in [
        (PadFamily::Nintendo, "Up / Down and X"),
        (PadFamily::Xbox, "Up / Down and A"),
        (PadFamily::PlayStation, "Up / Down and Cross"),
    ] {
        let mut p = Player::new(&[family]);
        p.game.open(Scene::Harvest);
        p.deal();
        let shown = screen(&mut p.game);
        assert!(shown.contains(name), "{family:?}: {shown}");
    }
    pad::set_active(PadFamily::Nintendo);
}

#[test]
fn a_players_own_table_decides_once_either_job_has_moved() {
    let mut swapped = Controls::default();
    swapped.bind(Buttons::A, BOTTOM);
    for family in FAMILIES {
        let mut p = Player::new(&[family]);
        p.game.save.controls = swapped;
        p.tap(BOTTOM);
        assert_eq!(p.game.page, Page::Setup, "{family:?}: swapped only once");
        let own = pad::menu_hint("{A}");
        assert_eq!(own, family.label(BOTTOM), "{family:?}");
        p.tap(RIGHT);
        assert_eq!(p.game.page, Page::Main, "{family:?}");
    }
    let mut moved = Controls::default();
    moved.bind(Buttons::A, Buttons::L1);
    let mut p = Player::new(&[PadFamily::Xbox]);
    p.game.save.controls = moved;
    p.tap(Buttons::L1);
    assert_eq!(p.game.page, Page::Setup);
    assert_eq!(pad::menu_hint("{A} {B} {L1}"), "LB A B");
    p.tap(BOTTOM);
    assert_eq!(p.game.page, Page::Main);
    let mut other = Controls::default();
    other.bind(Buttons::X, Buttons::R2);
    let mut p = Player::new(&[PadFamily::Xbox]);
    p.game.save.controls = other;
    p.tap(BOTTOM);
    assert_eq!(
        p.game.page,
        Page::Setup,
        "another job's move changes nothing"
    );
    pad::set_controls(Controls::default());
    pad::set_active(PadFamily::Nintendo);
}

#[test]
fn what_a_button_sends_and_what_the_hints_call_it_agree_under_every_table() {
    for (game, pad) in crate::controls::BINDABLE
        .into_iter()
        .flat_map(|g| crate::controls::BINDABLE.map(|p| (g, p)))
    {
        let mut c = Controls::default();
        c.bind(game, pad);
        for scope in [Scope::Run, Scope::Menu] {
            for b in [Buttons::A, Buttons::B] {
                let named = c.named(b, scope);
                let sent = if [RIGHT, BOTTOM].contains(&named) {
                    c.sends(named, scope)
                } else {
                    c.apply(named)
                };
                assert_eq!(sent, b, "{game:?} on {pad:?}, {scope:?}");
            }
        }
    }
}

#[test]
fn the_controls_page_binds_the_button_pressed_where_it_sits() {
    let mut p = Player::new(&[PadFamily::Xbox]);
    p.game.page = Page::Settings;
    p.game.setting = p
        .game
        .settings_list()
        .iter()
        .position(|&s| s == crate::menu::Setting::Controls)
        .expect("Settings has Controls");
    p.tap(BOTTOM);
    assert!(screen(&mut p.game).contains("A: change"));
    p.tap(BOTTOM);
    p.tap(BOTTOM);
    assert_eq!(
        p.game.save.controls.physical(Buttons::Y),
        BOTTOM,
        "the first row turns left"
    );
    pad::set_controls(Controls::default());
    pad::set_active(PadFamily::Nintendo);
}

#[test]
fn the_controls_page_waits_for_the_player_who_opened_it() {
    let pads = [PadFamily::Nintendo, PadFamily::Xbox, PadFamily::PlayStation];
    for seat in 0..pads.len() {
        let mut p = Player::new(&pads);
        p.game.set_phone(Some([1600.0, 1200.0]));
        p.game.open(Scene::Harvest);
        p.game
            .set_view_rects(vec![[0.0, 0.0, 800.0, 600.0]; pads.len()]);
        let tap = |p: &mut Player, who: usize, b: Buttons| {
            let mut held = [Buttons::NONE; 3];
            held[who] = b;
            p.hold(&held);
            p.hold(&[]);
        };
        let [confirm, _] = confirm_and_back(pads[seat]);
        for b in [Buttons::START, Buttons::DOWN, confirm] {
            tap(&mut p, seat, b);
        }
        assert_eq!((p.game.page, p.game.menu_view()), (Page::Settings, seat));
        p.game.setting = p
            .game
            .settings_list()
            .iter()
            .position(|&s| s == crate::menu::Setting::Controls)
            .expect("Settings has Controls");
        tap(&mut p, seat, confirm);
        tap(&mut p, seat, confirm);
        for other in (0..pads.len()).filter(|&o| o != seat) {
            tap(&mut p, other, Buttons::R1);
        }
        assert!(
            p.game.save.controls.is_default(),
            "player {}'s page leaves the others' presses alone",
            seat + 1
        );
        tap(&mut p, seat, BOTTOM);
        assert_eq!(
            p.game.save.controls.physical(Buttons::Y),
            BOTTOM,
            "player {}'s press is the one bound",
            seat + 1
        );
    }
    pad::set_controls(Controls::default());
    pad::set_active(PadFamily::Nintendo);
}

#[test]
fn the_on_screen_keys_type_and_delete_with_the_menu_buttons() {
    for family in FAMILIES {
        let [confirm, back] = confirm_and_back(family);
        let mut p = Player::new(&[family]);
        p.game.set_online(true);
        p.game.page = Page::Join;
        let empty = screen(&mut p.game);
        p.tap(confirm);
        assert_ne!(screen(&mut p.game), empty, "{family:?} types");
        p.tap(back);
        assert_eq!(screen(&mut p.game), empty, "{family:?} deletes");
        p.tap(back);
        assert_eq!(p.game.page, Page::Online, "{family:?} leaves");
    }
    pad::set_active(PadFamily::Nintendo);
}

#[test]
fn the_buttons_follow_the_pad_when_the_player_changes_pads() {
    let mut p = Player::new(&[PadFamily::Nintendo]);
    p.tap(RIGHT);
    assert_eq!(p.game.page, Page::Setup);
    p.pads[0].0 = PadFamily::Xbox;
    p.game.set_pad_family(PadFamily::Xbox);
    p.tap(RIGHT);
    assert_eq!(
        p.game.page,
        Page::Main,
        "the Xbox pad's right button leaves"
    );
    let both = Buttons::EAST | Buttons::A;
    p.game.update(
        &Input {
            held: both,
            pressed: both,
            ..Input::default()
        },
        DT,
    );
    assert_eq!(
        p.game.input.pressed,
        Buttons::A | Buttons::B,
        "a key beside the pad keeps its own job"
    );
    pad::set_active(PadFamily::Nintendo);
}

#[test]
fn each_player_of_a_shared_screen_has_their_own_pads_buttons_and_names() {
    let pads = [PadFamily::Nintendo, PadFamily::Xbox, PadFamily::PlayStation];
    let mut p = Player::new(&pads);
    p.game.set_button_labels([(Buttons::B, "Glyph")]);
    p.game.set_phone(Some([1600.0, 1200.0]));
    p.game.open(Scene::Harvest);
    p.game
        .set_view_rects(vec![[0.0, 0.0, 800.0, 600.0]; pads.len()]);
    let idle = Buttons::NONE;
    p.hold(&[idle, idle, Buttons::START]);
    p.hold(&[]);
    assert_eq!((p.scope(), p.game.menu_view()), (Scope::Menu, 2));
    let f = p.game.draw_at(1.0);
    let third = texts(&f.views[1]).join("\n");
    assert!(third.contains("Options or Circle: resume"), "{third}");
    p.hold(&[idle, idle, BOTTOM]);
    assert_eq!(p.scope(), Scope::Run, "Cross takes Resume");
    p.hold(&[]);
    p.hold(&[idle, Buttons::START, idle]);
    p.hold(&[]);
    let f = p.game.draw_at(1.0);
    let second = texts(&f.views[0]).join("\n");
    assert!(second.contains("Menu or B: resume"), "{second}");
    p.hold(&[idle, RIGHT, idle]);
    assert_eq!(p.scope(), Scope::Run, "B resumes");
    assert_eq!(pad::active(), PadFamily::Nintendo, "player 1's names stay");
    assert_eq!(pad::menu_hint("{B}"), "Glyph");
    p.game.set_button_labels([]);
}

#[test]
fn pads_read_by_name_already_confirm_with_the_bottom_button() {
    pad::set_by_name(true);
    pad::set_active(PadFamily::Xbox);
    assert_eq!(pad::menu_hint("{A} {B}"), "A B");
    assert_eq!(pad::card_hint("{X}"), "X");
    pad::set_active(PadFamily::PlayStation);
    assert_eq!(pad::menu_hint("{A} {B}"), "Cross Circle");
    pad::set_by_name(false);
    pad::set_active(PadFamily::Nintendo);
}

#[test]
fn the_platforms_labels_follow_the_button_a_menu_reads() {
    pad::set_active(PadFamily::Xbox);
    pad::set_platform_labels([(RIGHT, "Glyph right"), (BOTTOM, "Glyph bottom")]);
    assert_eq!(pad::menu_hint("{A} {B}"), "Glyph bottom Glyph right");
    assert_eq!(pad::card_hint("{X}"), "Glyph bottom");
    assert_eq!(pad::hint("{A} {B}"), "Glyph right Glyph bottom");
    pad::set_platform_labels([]);
    pad::set_active(PadFamily::Nintendo);
}
