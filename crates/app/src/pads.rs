//! Gamepads on the desktop, through gilrs. Face buttons map by position, as the RG DS lays them out, and
//! `PadFamily::mark` tells the game which pads confirm with the bottom one in menus.

use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
use gilrs::{Axis, Button, EventType, Gilrs};
use last_harvest::controllers::{Motors, Pad, Seats, doubled_by_steam};
use last_harvest::log;
use last_harvest_game::{Buttons, PadFamily};

const STICK_DEAD: f32 = 0.15;

const PAD: [(Button, Buttons); 14] = [
    (Button::East, Buttons::A),
    (Button::South, Buttons::B),
    (Button::North, Buttons::X),
    (Button::West, Buttons::Y),
    (Button::LeftTrigger, Buttons::L1),
    (Button::RightTrigger, Buttons::R1),
    (Button::LeftTrigger2, Buttons::L2),
    (Button::RightTrigger2, Buttons::R2),
    (Button::Select, Buttons::SELECT),
    (Button::Start, Buttons::START),
    (Button::DPadUp, Buttons::UP),
    (Button::DPadDown, Buttons::DOWN),
    (Button::DPadLeft, Buttons::LEFT),
    (Button::DPadRight, Buttons::RIGHT),
];

pub struct Pads {
    gilrs: Option<Gilrs>,
    /// The pads as `read` last found them.
    last: Vec<Pad>,
    motors: Motors,
    /// Each force-feedback pad's buzz, by gilrs id, made the first time it buzzes.
    effects: Vec<(usize, Effect)>,
    /// `SDL_GAMECONTROLLER_IGNORE_DEVICES`, as Steam sets it.
    ignore: String,
    /// The pads, by USB id, that Steam's virtual pad plays for.
    doubled: Vec<(u16, u16)>,
}

impl Pads {
    pub fn open() -> Self {
        let gilrs = Gilrs::new().inspect_err(|e| log!("gamepads off: {e}")).ok();
        for (_, pad) in gilrs.iter().flat_map(|g| g.gamepads()) {
            log!(
                "gamepad: {} {:04x?} ({:?})",
                pad.name(),
                usb_id(&pad),
                family(&pad)
            );
        }
        let ignore = std::env::var("SDL_GAMECONTROLLER_IGNORE_DEVICES").unwrap_or_default();
        let mut pads = Self {
            gilrs,
            ignore,
            doubled: Vec::new(),
            last: Vec::new(),
            motors: Motors::default(),
            effects: Vec::new(),
        };
        pads.skip_doubled();
        pads
    }

    /// The labels of a pad already connected, to name buttons by before any is pressed.
    pub fn first_family(&self) -> Option<PadFamily> {
        let g = self.gilrs.as_ref()?;
        g.gamepads()
            .find(|(_, pad)| !self.doubled.contains(&usb_id(pad)))
            .map(|(_, pad)| family(&pad))
    }

    fn skip_doubled(&mut self) {
        let here: Vec<_> = self
            .gilrs
            .iter()
            .flat_map(|g| g.gamepads())
            .map(|(_, pad)| usb_id(&pad))
            .collect();
        let doubled = doubled_by_steam(&self.ignore, &here);
        if doubled != self.doubled {
            log!("gamepad: Steam's virtual pad plays for {doubled:04x?}");
            self.doubled = doubled;
        }
    }

    /// Runs each pad's motor, where it has one, while the player it plays as is `buzzing`, by seat from 0.
    pub fn rumble(&mut self, seats: &Seats, buzzing: impl Fn(usize) -> bool) {
        for (id, on) in self.motors.changes(seats, &self.last, 0, buzzing) {
            self.motor(id, on);
        }
    }

    fn motor(&mut self, id: usize, on: bool) {
        let Some(g) = &mut self.gilrs else { return };
        if on && !self.effects.iter().any(|(e, _)| *e == id) {
            let Some(pad) = g
                .gamepads()
                .find(|(p, pad)| usize::from(*p) == id && pad.is_ff_supported())
                .map(|(p, _)| p)
            else {
                return;
            };
            let strong = BaseEffect {
                kind: BaseEffectType::Strong { magnitude: 48_000 },
                scheduling: Replay {
                    play_for: Ticks::from_ms(1000),
                    ..Default::default()
                },
                envelope: Default::default(),
            };
            match EffectBuilder::new()
                .add_effect(strong)
                .gamepads(&[pad])
                .finish(g)
            {
                Ok(effect) => self.effects.push((id, effect)),
                Err(e) => return log!("rumble: {e}"),
            }
        }
        let Some((_, effect)) = self.effects.iter().find(|(e, _)| *e == id) else {
            return;
        };
        if let Err(e) = if on { effect.play() } else { effect.stop() } {
            log!("rumble: {e}");
        }
    }

    /// Each connected pad by its gilrs id, `used` if it pressed a button or pushed a stick since the last read.
    pub fn read(&mut self) -> Vec<Pad> {
        let mut used = Vec::new();
        let mut changed = false;
        let Some(g) = &mut self.gilrs else {
            return Vec::new();
        };
        while let Some(event) = g.next_event() {
            let doubled = self.doubled.contains(&usb_id(&g.gamepad(event.id)));
            match event.event {
                EventType::Connected => {
                    changed = true;
                    log!(
                        "gamepad: {} {:04x?} connected ({:?})",
                        g.gamepad(event.id).name(),
                        usb_id(&g.gamepad(event.id)),
                        family(&g.gamepad(event.id))
                    );
                }
                EventType::Disconnected => {
                    changed = true;
                    log!("gamepad: {} disconnected", g.gamepad(event.id).name());
                    self.effects.retain(|(id, _)| *id != usize::from(event.id));
                }
                _ if doubled => {}
                EventType::ButtonPressed(..) => used.push(event.id),
                EventType::AxisChanged(_, v, _) if v.abs() >= STICK_DEAD => used.push(event.id),
                _ => {}
            }
        }
        if changed {
            self.skip_doubled();
        }
        let Some(g) = &self.gilrs else {
            return Vec::new();
        };
        let live = |v: f32| if v.abs() >= STICK_DEAD { v } else { 0.0 };
        let pads = g
            .gamepads()
            .filter(|(_, pad)| !self.doubled.contains(&usb_id(pad)))
            .map(|(id, pad)| {
                let held = PAD
                    .iter()
                    .filter(|(b, _)| pad.is_pressed(*b))
                    .fold(Buttons::NONE, |held, &(_, to)| held | to);
                // gilrs reads up as positive; the game, like SDL and the browser, reads down as positive.
                let stick = [
                    live(pad.value(Axis::LeftStickX)),
                    live(-pad.value(Axis::LeftStickY)),
                ];
                let family = family(&pad);
                Pad {
                    id: usize::from(id),
                    held: family.mark(held),
                    stick,
                    look: live(pad.value(Axis::RightStickX)),
                    family,
                    used: used.contains(&id),
                }
            })
            .collect::<Vec<Pad>>();
        self.last.clone_from(&pads);
        pads
    }
}

fn usb_id(pad: &gilrs::Gamepad) -> (u16, u16) {
    (
        pad.vendor_id().unwrap_or_default(),
        pad.product_id().unwrap_or_default(),
    )
}

fn family(pad: &gilrs::Gamepad) -> PadFamily {
    PadFamily::detect(pad.vendor_id(), pad.name())
}
