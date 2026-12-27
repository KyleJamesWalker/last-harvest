//! A gamepad working the mod editor's window: a stick moves a pointer, and the buttons do a mouse's and the keys' jobs.

use gilrs::{Axis, Button, Gilrs};
use last_harvest_game::Canvas;
use sprite_editor::editor::Key;

const DEAD: f32 = 0.15;
/// How far a full stick carries the pointer in a second, in window widths.
const SPEED: f32 = 0.75;
const SCROLL: f32 = 12.0;
/// How long a D-pad direction is held before it repeats, then how often.
const REPEAT: [f32; 2] = [0.35, 0.08];

const BUTTONS: [(Button, u16); 15] = [
    (Button::South, CLICK),
    (Button::RightTrigger2, DRAW),
    (Button::West, RIGHT_CLICK),
    (Button::East, ESCAPE),
    (Button::North, PICK),
    (Button::LeftTrigger2, SHIFT),
    (Button::LeftTrigger, UNDO),
    (Button::RightTrigger, REDO),
    (Button::Start, SAVE),
    (Button::Select, SEARCH),
    (Button::DPadUp, UP),
    (Button::DPadDown, DOWN),
    (Button::DPadLeft, LEFT),
    (Button::DPadRight, RIGHT),
    (Button::RightThumb, SPACE),
];
const CLICK: u16 = 1;
const DRAW: u16 = 1 << 1;
const RIGHT_CLICK: u16 = 1 << 2;
const ESCAPE: u16 = 1 << 3;
const PICK: u16 = 1 << 4;
const SHIFT: u16 = 1 << 5;
const UNDO: u16 = 1 << 6;
const REDO: u16 = 1 << 7;
const SAVE: u16 = 1 << 8;
const SEARCH: u16 = 1 << 9;
const UP: u16 = 1 << 10;
const DOWN: u16 = 1 << 11;
const LEFT: u16 = 1 << 12;
const RIGHT: u16 = 1 << 13;
const SPACE: u16 = 1 << 14;
const ARROWS: [(u16, Key); 4] = [
    (UP, Key::Up),
    (DOWN, Key::Down),
    (LEFT, Key::Left),
    (RIGHT, Key::Right),
];

/// What the pads read this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub stick: [f32; 2],
    pub scroll: f32,
    pub held: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    Move([f32; 2]),
    Press { right: bool },
    Release,
    Scroll(f32),
    Pick(bool),
    Key(Key),
}

#[derive(Default)]
pub struct Hand {
    at: Option<[f32; 2]>,
    held: u16,
    wait: f32,
    /// The pad was used after the mouse, so its pointer shows.
    pub active: bool,
}

impl Hand {
    /// The mouse took over at `at`.
    pub fn yield_to(&mut self, at: [f32; 2]) {
        self.at = Some(at);
        self.active = false;
    }

    pub fn shift(&self) -> bool {
        self.held & SHIFT != 0
    }

    pub fn step(&mut self, now: Reading, dt: f32, size: [f32; 2]) -> Vec<Does> {
        let mut out = Vec::new();
        let was = std::mem::replace(&mut self.held, now.held);
        let down = |b: u16| now.held & b != 0 && was & b == 0;
        let up = |b: u16| now.held & b == 0 && was & b != 0;
        let far = now.stick[0].hypot(now.stick[1]);
        if now.held != was || far > DEAD || now.scroll.abs() > DEAD {
            self.active = true;
        }
        let mut at = self.at.unwrap_or(size.map(|v| v / 2.0));
        if far > DEAD {
            // Squared, so a light push places a single pixel.
            let pace = ((far.min(1.0) - DEAD) / (1.0 - DEAD)).powi(2) * SPEED * size[0] * dt;
            for (k, v) in at.iter_mut().enumerate() {
                *v = (*v + now.stick[k] / far * pace).clamp(0.0, size[k] - 1.0);
            }
            out.push(Does::Move(at));
        } else if self.at.is_none() && self.active {
            out.push(Does::Move(at));
        }
        self.at = Some(at);
        const PRESSES: u16 = CLICK | DRAW | RIGHT_CLICK;
        if was & PRESSES == 0 && now.held & PRESSES != 0 {
            out.push(Does::Press {
                right: now.held & PRESSES == RIGHT_CLICK,
            });
        } else if was & PRESSES != 0 && now.held & PRESSES == 0 {
            out.push(Does::Release);
        }
        if down(PICK) || up(PICK) {
            out.push(Does::Pick(down(PICK)));
        }
        if now.scroll.abs() > DEAD {
            out.push(Does::Scroll(now.scroll * SCROLL * dt));
        }
        let shift = now.held & SHIFT != 0;
        for (b, key, shifted) in [
            (ESCAPE, Key::Escape, Key::Escape),
            (UNDO, Key::Undo, Key::Copy),
            (REDO, Key::Redo, Key::Paste),
            (SAVE, Key::Save, Key::Save),
            (SEARCH, Key::Char('/'), Key::Cut),
            (SPACE, Key::Char(' '), Key::Char(' ')),
        ] {
            if down(b) {
                out.push(Does::Key(if shift { shifted } else { key }));
            }
        }
        self.wait -= dt;
        for (b, key) in ARROWS {
            if down(b) {
                self.wait = REPEAT[0];
                out.push(Does::Key(key));
            } else if now.held & b != 0 && self.wait <= 0.0 {
                self.wait = REPEAT[1];
                out.push(Does::Key(key));
            }
        }
        out
    }

    /// Draws the pointer over a window-sized canvas.
    pub fn draw(&self, c: &mut Canvas) {
        let Some([x, y]) = self.at.filter(|_| self.active) else {
            return;
        };
        for (grow, color) in [(1.5, [0.0, 0.0, 0.0, 1.0]), (0.0, [1.0, 1.0, 1.0, 1.0])] {
            for [dx, dy, w, h] in [
                [-13.0, -1.0, 9.0, 2.0],
                [4.0, -1.0, 9.0, 2.0],
                [-1.0, -13.0, 2.0, 9.0],
                [-1.0, 4.0, 2.0, 9.0],
                [-1.0, -1.0, 2.0, 2.0],
            ] {
                c.rect(
                    x + dx - grow,
                    y + dy - grow,
                    w + 2.0 * grow,
                    h + 2.0 * grow,
                    color,
                );
            }
        }
    }
}

pub struct Pads(Option<Gilrs>);

impl Pads {
    pub fn open() -> Self {
        Self(
            Gilrs::new()
                .inspect_err(|e| eprintln!("gamepads off: {e}"))
                .ok(),
        )
    }

    /// Every pad as one. Steam shows a pad twice, as itself and as its virtual one, so the furthest push counts once.
    pub fn read(&mut self) -> Reading {
        let mut all = Reading::default();
        let Some(g) = &mut self.0 else { return all };
        while g.next_event().is_some() {}
        for (_, pad) in g.gamepads() {
            let x = pad.value(Axis::LeftStickX);
            let y = -pad.value(Axis::LeftStickY);
            if x.hypot(y) > all.stick[0].hypot(all.stick[1]) {
                all.stick = [x, y];
            }
            let scroll = pad.value(Axis::RightStickY);
            if scroll.abs() > all.scroll.abs() {
                all.scroll = scroll;
            }
            for (button, bit) in BUTTONS {
                if pad.is_pressed(button) {
                    all.held |= bit;
                }
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f32; 2] = [1280.0, 800.0];

    fn holding(held: u16) -> Reading {
        Reading {
            held,
            ..Default::default()
        }
    }

    #[test]
    fn a_stick_moves_the_pointer_and_a_button_drags_with_it() {
        let mut h = Hand::default();
        assert!(h.step(Reading::default(), 0.016, SIZE).is_empty() && !h.active);
        let right = Reading {
            stick: [1.0, 0.0],
            held: CLICK,
            ..Default::default()
        };
        let did = h.step(right, 0.1, SIZE);
        assert_eq!(
            did,
            [Does::Move([736.0, 400.0]), Does::Press { right: false }]
        );
        for _ in 0..100 {
            assert!(
                !h.step(right, 0.1, SIZE)
                    .contains(&Does::Press { right: false })
            );
        }
        assert_eq!(h.at, Some([1279.0, 400.0]), "it stays in the window");
        assert_eq!(h.step(holding(CLICK | DRAW), 0.1, SIZE), []);
        assert_eq!(
            h.step(holding(DRAW), 0.1, SIZE),
            [],
            "either button holds it"
        );
        assert_eq!(h.step(holding(0), 0.1, SIZE), [Does::Release]);
        assert_eq!(
            h.step(holding(RIGHT_CLICK), 0.1, SIZE),
            [Does::Press { right: true }]
        );
    }

    #[test]
    fn a_light_push_moves_less_than_a_pixel_a_frame() {
        let mut h = Hand::default();
        let light = Reading {
            stick: [0.3, 0.0],
            ..Default::default()
        };
        let did = h.step(light, 1.0 / 60.0, SIZE);
        assert!(
            matches!(did[0], Does::Move([x, _]) if x > 640.0 && x < 641.0),
            "{did:?}"
        );
    }

    #[test]
    fn the_left_trigger_turns_undo_redo_and_search_into_copy_paste_and_cut() {
        let mut h = Hand::default();
        h.step(holding(0), 0.016, SIZE);
        for (b, alone, shifted) in [
            (UNDO, Key::Undo, Key::Copy),
            (REDO, Key::Redo, Key::Paste),
            (SEARCH, Key::Char('/'), Key::Cut),
        ] {
            assert!(h.step(holding(b), 0.016, SIZE).contains(&Does::Key(alone)));
            h.step(holding(SHIFT), 0.016, SIZE);
            assert_eq!(
                h.step(holding(SHIFT | b), 0.016, SIZE),
                [Does::Key(shifted)]
            );
            h.step(holding(0), 0.016, SIZE);
        }
    }

    #[test]
    fn a_held_direction_repeats_and_the_mouse_takes_over() {
        let mut h = Hand::default();
        let first = h.step(holding(DOWN), 0.016, SIZE);
        assert!(first.contains(&Does::Key(Key::Down)));
        assert_eq!(h.step(holding(DOWN), 0.2, SIZE), []);
        assert_eq!(h.step(holding(DOWN), 0.2, SIZE), [Does::Key(Key::Down)]);
        assert!(h.active);
        h.yield_to([5.0, 6.0]);
        assert!(h.step(holding(DOWN), 0.01, SIZE).is_empty() && !h.active);
        h.step(holding(0), 0.01, SIZE);
        assert_eq!(h.at, Some([5.0, 6.0]), "the pad goes on from the mouse");
    }
}
