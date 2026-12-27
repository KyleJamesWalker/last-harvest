//! The Stats page with mods loaded, in a process of its own: the report of what loaded is set once.

use last_harvest_game::data::{self, LoadReport};
use last_harvest_game::{Align, Buttons, Game, Input, Language, Save, Shape, TextSize, languages};

fn press(game: &mut Game, b: Buttons) {
    let input = Input {
        pressed: b,
        held: b,
        ..Input::default()
    };
    game.update(&input, 1.0 / 60.0);
    game.update(&Input::default(), 1.0 / 60.0);
}

/// The face of an unchosen button's board, 0x443830.
const BUTTON: [f32; 4] = [68.0 / 255.0, 56.0 / 255.0, 48.0 / 255.0, 1.0];

/// A label's text and its estimated box: left, top, right and bottom.
type Label = (String, [f32; 4]);

/// The page's labels outside its buttons, and the buttons.
fn stats(code: &str, text: TextSize, window: [f32; 2]) -> (Vec<Label>, Vec<[f32; 4]>) {
    let mut game = Game::new(1);
    game.load(Save {
        text,
        language: Language::new(code),
        ..Save::default()
    });
    game.set_phone(Some(window));
    game.set_touch(false);
    for _ in 0..3 {
        press(&mut game, Buttons::DOWN);
    }
    press(&mut game, Buttons::A);
    let f = game.draw();
    assert!(f.phone.unwrap().bottom.is_some(), "the page shows");
    let buttons: Vec<[f32; 4]> = f
        .bottom
        .shapes
        .iter()
        .filter_map(|s| match *s {
            Shape::Rect { x, y, w, h, color } if h > 40.0 && color == BUTTON => {
                Some([x, y, x + w, y + h])
            }
            _ => None,
        })
        .collect();
    let labels = f
        .bottom
        .shapes
        .iter()
        .filter_map(|s| {
            let Shape::Text {
                text,
                x,
                y,
                size,
                align,
                ..
            } = s
            else {
                return None;
            };
            let w = text.chars().count() as f32 * 0.56 * size;
            let left = match align {
                Align::Left => *x,
                Align::Center => x - w / 2.0,
                Align::Right => x - w,
            };
            let on_button = matches!(align, Align::Center)
                && buttons
                    .iter()
                    .any(|b| *x == (b[0] + b[2]) / 2.0 && *y > b[1]);
            (!on_button).then(|| (text.clone(), [left, *y, left + w, y + size]))
        })
        .collect();
    (labels, buttons)
}

#[test]
fn every_stats_line_stays_clear_of_the_buttons_and_the_other_lines() {
    data::report(LoadReport {
        cards: 12,
        mods: vec!["autumn.pak".into(), "bees.pak".into()],
        version: "v0.2.0".into(),
        ..LoadReport::default()
    });
    let mut bad = Vec::new();
    for (code, _) in languages() {
        for text in [TextSize::Normal, TextSize::Large] {
            for window in [[640.0, 480.0], [720.0, 720.0], [1280.0, 720.0]] {
                let what = format!("{code} {text:?} {window:?}");
                let (labels, buttons) = stats(code, text, window);
                assert_eq!(buttons.len(), 3, "{what}: Replays, Back and History");
                assert_eq!(
                    labels.len(),
                    2 + 10 * 2 + 1,
                    "{what}: the title, the version, ten rows and the mods' names: {labels:?}"
                );
                let foot = buttons.iter().map(|b| b[1]).fold(f32::MAX, f32::min);
                for (i, (a, p)) in labels.iter().enumerate() {
                    if p[3] > foot {
                        bad.push(format!("{what}: {a:?} ends at {}, past {foot}", p[3]));
                    }
                    // The line's leading, which holds no letters.
                    let lead = |b: &[f32; 4]| (b[3] - b[1]) * 0.15;
                    for (b, q) in &labels[i + 1..] {
                        if p[0] < q[2]
                            && q[0] < p[2]
                            && p[1] + lead(p) < q[3] - lead(q)
                            && q[1] + lead(q) < p[3] - lead(p)
                        {
                            bad.push(format!("{what}: {a:?} over {b:?}"));
                        }
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
