//! The game in a web page: the keyboard and gamepads for its buttons, the pointer for touch, and the save in the
//! browser's storage. By default it plays on one screen, as on a phone: the canvas fills the window and the game lays
//! out the screens and its on-screen controls. With `?screens=2`, both screens share the canvas, top above bottom as
//! on the device, and the pointer on the bottom half is the touch.

use std::cell::RefCell;
use std::rc::Rc;

use crate::clock;
use crate::controllers::{Motors, Pad, Seats};
use last_harvest_game::{
    Buttons, Game, InputTracker, MAX_TOUCHES, PadFamily, RangeSetup, RawInput, SCREEN_H, SCREEN_W,
    Save, Scene, System,
};
use last_harvest_pack::Pak;
use last_harvest_render::{Profile, Renderer};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{
    AddEventListenerOptions, Document, Element, Event, EventTarget, Gamepad, GamepadButton,
    HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, Storage, WebGl2RenderingContext,
    WheelEvent,
};

use crate::{audio, pak, samples};

const SAVE_KEY: &str = "last-harvest-save";
/// Where an editor's Try it leaves the weapon for a page opened with `?range`.
const RANGE_KEY: &str = "last-harvest-range";
/// Each kept replay, gzipped and in Base64, under this prefix and its file name.
const REPLAY_KEY: &str = "last-harvest-replay:";
/// Local storage holds a few megabytes for the whole site.
const REPLAYS_KEPT: usize = 5;
const STATS_MS: f64 = 1000.0;
const STICK_DEAD: f32 = 0.15;
/// The standard gamepad layout's buttons, by index. Face buttons map by position, as the RG DS lays them out.
const PAD: [(u32, Buttons); 14] = [
    (1, Buttons::A),
    (0, Buttons::B),
    (3, Buttons::X),
    (2, Buttons::Y),
    (4, Buttons::L1),
    (5, Buttons::R1),
    (6, Buttons::L2),
    (7, Buttons::R2),
    (8, Buttons::SELECT),
    (9, Buttons::START),
    (12, Buttons::UP),
    (13, Buttons::DOWN),
    (14, Buttons::LEFT),
    (15, Buttons::RIGHT),
];

/// A pointer down on the bottom screen, in its pixels; on a phone, anywhere on the canvas, in its pixels.
struct Touch {
    id: i32,
    at: [f32; 2],
    /// A frame has seen it; a click can lift before the next frame, and must still count as a tap.
    seen: bool,
    lifted: bool,
    mouse: bool,
}

struct Web {
    game: Game,
    platform: crate::platform::Hooks,
    /// The page was hidden or closed and has drawn no frame since, so its exit is already sent.
    left: bool,
    tracker: InputTracker,
    ticker: clock::Ticker,
    gl: glow::Context,
    renderer: Renderer,
    canvas: HtmlCanvasElement,
    document: Document,
    overlay: HtmlElement,
    /// A pack is being tried, and its night waits for the first click or key.
    night_due: bool,
    /// Held until the first click or key, when the browser lets the page play sound.
    sounds: Option<samples::Files>,
    audio: Option<audio::Audio>,
    keys: Buttons,
    /// Keys pressed since the last frame, which holds each for at least one frame however quickly it lifts.
    struck: Buttons,
    lid_key: bool,
    /// By slot, which a finger keeps until it lifts.
    touches: [Option<Touch>; MAX_TOUCHES],
    phone: bool,
    /// The canvas holds the pointer lock for mouse-look; its buttons throw, and its motion waits in `mouse_dx`.
    locked: bool,
    mouse_dx: f32,
    mouse_dy: f32,
    mouse_held: Buttons,
    /// Where the mouse points with no button down.
    hover: Option<[f32; 2]>,
    wheel: f32,
    storage: Option<Storage>,
    saved: Save,
    /// The last write was refused and has been warned of.
    refused: bool,
    /// The browser has taken the GL context away.
    lost: bool,
    /// A gamepad without the standard layout has been logged.
    odd_pad: bool,
    /// The pads, by index, with a button down or a stick pushed last frame.
    pad_busy: Vec<usize>,
    online: crate::online::Online,
    seats: Seats,
    motors: Motors,
    /// Pads may join and the run split: one screen without a touch screen.
    splits: bool,
    /// Players 2 onward's presses, by seat.
    trackers: Vec<InputTracker>,
    last: f64,
    stats: (u32, f64, f64),
    system: System,
}

fn now() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map_or(0.0, |p| p.now())
}

fn key_button(code: &str) -> Option<Buttons> {
    last_harvest_game::key_button(code)
}

/// Each standard-layout pad by its index, `used` as it first has a button down or a stick pushed, which `busy` keeps
/// by index; the first pad without the standard layout is logged once, and `warned` remembers that.
fn gamepads(warned: &mut bool, busy: &mut Vec<usize>) -> Vec<Pad> {
    let mut out = Vec::new();
    let Some(pads) = web_sys::window().and_then(|w| w.navigator().get_gamepads().ok()) else {
        return out;
    };
    for pad in pads.iter().filter_map(|p| p.dyn_into::<Gamepad>().ok()) {
        if js_sys::Reflect::get(&pad, &"mapping".into())
            .ok()
            .and_then(|m| m.as_string())
            .as_deref()
            != Some("standard")
        {
            if !std::mem::replace(warned, true) {
                web_sys::console::warn_1(
                    &format!(
                        "gamepad: {} has no standard layout, so it is ignored",
                        pad.id()
                    )
                    .into(),
                );
            }
            continue;
        }
        let buttons = pad.buttons();
        let axes = pad.axes();
        let live = |i: u32| {
            Some(axes.get(i).as_f64().unwrap_or(0.0) as f32)
                .filter(|v| v.abs() >= STICK_DEAD)
                .unwrap_or(0.0)
        };
        let mut state = Pad {
            id: pad.index() as usize,
            stick: [live(0), live(1)],
            look: live(2),
            family: PadFamily::detect(None, &pad.id()),
            ..Default::default()
        };
        for (i, b) in PAD {
            if buttons
                .get(i)
                .dyn_into::<GamepadButton>()
                .is_ok_and(|b| b.pressed())
            {
                state.held |= b;
            }
        }
        if state.held != Buttons::NONE || state.stick != [0.0; 2] || state.look != 0.0 {
            state.used = !busy.contains(&state.id);
            if state.used {
                busy.push(state.id);
            }
        } else {
            busy.retain(|&id| id != state.id);
        }
        state.held = state.family.mark(state.held);
        out.push(state);
    }
    out
}

/// Starts or stops the gamepad at `index` buzzing, where the browser gives it a vibration actuator.
fn vibrate(index: usize, on: bool) {
    let Some(pads) = web_sys::window().and_then(|w| w.navigator().get_gamepads().ok()) else {
        return;
    };
    let Some(actuator) = field(&pads.get(index as u32), "vibrationActuator") else {
        return;
    };
    let call = |name: &str, args: &js_sys::Array| {
        if let Some(f) = field(&actuator, name).and_then(|f| f.dyn_into::<js_sys::Function>().ok())
        {
            let _ = f.apply(&actuator, args);
        }
    };
    if !on {
        return call("reset", &js_sys::Array::new());
    }
    let effect = js_sys::Object::new();
    for (k, v) in [
        ("duration", 2000.0),
        ("strongMagnitude", 0.8),
        ("weakMagnitude", 0.4),
    ] {
        let _ = js_sys::Reflect::set(&effect, &k.into(), &v.into());
    }
    call(
        "playEffect",
        &js_sys::Array::of2(&"dual-rumble".into(), &effect),
    );
}

impl Web {
    /// Sizes the canvas's pixels to the space the page gives it, up to the screens' own 1024 across.
    fn fit(&mut self) {
        let dpr = web_sys::window().map_or(1.0, |w| w.device_pixel_ratio());
        if self.phone {
            let [cw, ch] = [
                self.canvas.client_width().max(4) as f64 * dpr,
                self.canvas.client_height().max(4) as f64 * dpr,
            ];
            let k = (2560.0 / cw.max(ch)).min(1.0);
            let [w, h] = [(cw * k).round() as u32, (ch * k).round() as u32];
            if self.canvas.width() != w || self.canvas.height() != h {
                self.canvas.set_width(w);
                self.canvas.set_height(h);
            }
            return;
        }
        let w = ((self.canvas.client_width() as f64 * dpr).round() as u32)
            .clamp(4, SCREEN_W as u32)
            & !3;
        if self.canvas.width() != w {
            self.canvas.set_width(w);
            self.canvas.set_height(w * 3 / 2);
        }
    }

    /// Bottom-screen pixels for a pointer, or None on the top screen; on a phone, canvas pixels.
    fn to_screen(&self, e: &PointerEvent) -> Option<[f32; 2]> {
        let [w, h] = [
            self.canvas.client_width().max(1) as f32,
            self.canvas.client_height().max(2) as f32,
        ];
        if self.phone {
            return Some([
                e.offset_x() as f32 / w * self.canvas.width() as f32,
                e.offset_y() as f32 / h * self.canvas.height() as f32,
            ]);
        }
        let y = e.offset_y() as f32 / h * 2.0 - 1.0;
        (y >= 0.0).then(|| {
            [
                (e.offset_x() as f32 / w).clamp(0.0, 1.0) * SCREEN_W,
                y.min(1.0) * SCREEN_H,
            ]
        })
    }

    /// The first click or key: the page may now play sound.
    fn begin(&mut self) {
        let Some(sounds) = self.sounds.take() else {
            return;
        };
        self.overlay.set_hidden(!self.lost);
        if std::mem::take(&mut self.night_due) {
            self.game.open(Scene::Harvest);
        }
        self.audio = audio::Audio::open(&sounds)
            .inspect_err(|e| web_sys::console::warn_1(&format!("audio disabled: {e}").into()))
            .ok();
    }

    /// The browser took the GL context: nothing draws until it gives it back, so the game waits behind a note.
    fn context_lost(&mut self, e: &Event) {
        e.prevent_default();
        self.lost = true;
        if let Ok(label) = element::<HtmlElement>(&self.document, "start-label") {
            label.set_inner_text("Reload to continue");
        }
        if let Some(p) = self
            .overlay
            .query_selector("p")
            .ok()
            .flatten()
            .and_then(|p| p.dyn_into::<HtmlElement>().ok())
        {
            p.set_inner_text(
                "The browser took the graphics away from the game. Reload the page to carry on.",
            );
        }
        self.overlay.set_hidden(false);
    }

    /// The context is back but empty, so everything the renderer uploaded goes up again.
    fn context_restored(&mut self) {
        match Renderer::new(&self.gl, Profile::Gles) {
            Ok(renderer) => {
                self.renderer = renderer;
                self.lost = false;
                self.overlay.set_hidden(true);
            }
            Err(e) => web_sys::console::error_1(&format!("graphics: {e}").into()),
        }
    }

    /// Left and right buttons, while the pointer is locked: a quick throw and grenade aim.
    fn mouse_buttons(&mut self, e: &PointerEvent) {
        self.mouse_held.set(Buttons::R1, e.buttons() & 1 != 0);
        self.mouse_held.set(Buttons::L2, e.buttons() & 2 != 0);
    }

    /// The browser took or gave the pointer lock; losing it in play, as Esc does, pauses the run.
    fn lock_changed(&mut self) {
        let canvas: &Element = self.canvas.as_ref();
        self.locked = self
            .document
            .pointer_lock_element()
            .is_some_and(|el| &el == canvas);
        if !self.locked {
            self.mouse_held = Buttons::NONE;
            (self.mouse_dx, self.mouse_dy) = (0.0, 0.0);
            if self.game.mouse_look() {
                self.struck |= Buttons::START;
            }
        }
    }

    fn down(&mut self, e: &PointerEvent) {
        self.begin();
        // In an iframe, as on itch.io, the keys only come once the page has the focus.
        let _ = self.canvas.focus();
        if e.pointer_type() == "mouse" {
            self.game.mouse_used();
        }
        if e.pointer_type() == "mouse" && (self.locked || self.game.mouse_look()) {
            if self.locked {
                self.mouse_buttons(e);
            } else {
                self.canvas.request_pointer_lock();
            }
            e.prevent_default();
            return;
        }
        if e.pointer_type() == "mouse" && e.button() != 0 {
            return;
        }
        if let Some(p) = self.to_screen(e)
            && let Some(slot) = self.touches.iter_mut().find(|t| t.is_none())
        {
            let _ = self.canvas.set_pointer_capture(e.pointer_id());
            *slot = Some(Touch {
                id: e.pointer_id(),
                at: p,
                seen: false,
                lifted: false,
                mouse: e.pointer_type() == "mouse",
            });
            e.prevent_default();
        }
    }

    fn moved(&mut self, e: &PointerEvent) {
        if self.locked {
            self.mouse_dx += e.movement_x() as f32;
            self.mouse_dy += e.movement_y() as f32;
            self.mouse_buttons(e);
            return;
        }
        let p = if self.phone {
            self.to_screen(e)
        } else {
            let [w, h] = [
                self.canvas.client_width().max(1) as f32,
                self.canvas.client_height().max(2) as f32,
            ];
            Some([
                (e.offset_x() as f32 / w).clamp(0.0, 1.0) * SCREEN_W,
                (e.offset_y() as f32 / h * 2.0 - 1.0).clamp(0.0, 1.0) * SCREEN_H,
            ])
        };
        if e.pointer_type() == "mouse" {
            self.hover = p.filter(|_| e.buttons() == 0);
        }
        if let (Some(p), Some(t)) = (
            p,
            self.touches
                .iter_mut()
                .flatten()
                .find(|t| t.id == e.pointer_id() && !t.lifted),
        ) {
            t.at = p;
        }
    }

    fn up(&mut self, e: &PointerEvent) {
        if self.locked {
            self.mouse_buttons(e);
            return;
        }
        for slot in &mut self.touches {
            if let Some(t) = slot {
                t.lifted |= t.id == e.pointer_id();
                if t.lifted && t.seen {
                    *slot = None;
                }
            }
        }
    }

    fn key(&mut self, e: &KeyboardEvent, down: bool) {
        if e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        if down {
            self.begin();
        }
        let code = e.code();
        let key = e.key();
        if self.game.wants_text() && !code.starts_with("Arrow") && code != "Escape" {
            if down {
                match key.as_str() {
                    "Backspace" => self.game.typed("\u{8}"),
                    "Enter" => self.game.typed("\r"),
                    k if k.chars().count() == 1 => self.game.typed(k),
                    _ => return,
                }
            }
            e.prevent_default();
            return;
        }
        if code == "KeyC" {
            if down && !e.repeat() {
                self.lid_key = !self.lid_key;
            }
        } else if let Some(b) = key_button(&code) {
            self.keys.set(b, down);
            if down {
                self.struck |= b;
                self.game.set_pad_family(PadFamily::Keyboard);
            }
        } else {
            return;
        }
        e.prevent_default();
    }

    fn measure(&mut self, frame_ms: f64) {
        let (frames, total, since) = &mut self.stats;
        *frames += 1;
        *total += frame_ms;
        let t = now();
        if t - *since >= STATS_MS {
            self.system.fps = *frames as f32 * 1000.0 / (t - *since) as f32;
            self.system.frame_ms = (*total / *frames as f64) as f32;
            self.stats = (0, 0.0, t);
        }
    }

    fn persist(&mut self) {
        let save = self.game.save();
        if *save == self.saved {
            return;
        }
        let Some(s) = &self.storage else {
            self.saved = save.clone();
            return;
        };
        if s.set_item(SAVE_KEY, &save.to_text()).is_ok() {
            self.saved = save.clone();
            self.refused = false;
        } else if !std::mem::replace(&mut self.refused, true) {
            web_sys::console::warn_1(
                &"save: the browser's storage refused it; trying again each frame".into(),
            );
        }
    }

    /// The kept replays' storage keys, oldest first.
    fn replay_keys(&self) -> Vec<String> {
        let Some(s) = &self.storage else {
            return Vec::new();
        };
        let mut keys: Vec<String> = (0..s.length().unwrap_or(0))
            .filter_map(|i| s.key(i).ok().flatten())
            .filter(|k| k.starts_with(REPLAY_KEY))
            .collect();
        keys.sort();
        keys
    }

    /// Keeps each finished replay in local storage, dropping the oldest past `REPLAYS_KEPT` or when storage is full.
    fn keep_replays(&mut self, raws: Vec<Vec<u8>>) {
        let unix = (js_sys::Date::now() / 1000.0) as u64;
        for raw in raws {
            let mut keys = self.replay_keys();
            let Some(s) = &self.storage else { return };
            let key = (0..100)
                .map(|n| {
                    format!(
                        "{REPLAY_KEY}night-{unix:010}-{n:02}.{}",
                        crate::replays::EXTENSION
                    )
                })
                .find(|k| !keys.contains(k))
                .unwrap_or_default();
            let text = last_harvest_pack::browser::to_text(&crate::replays::pack(&raw));
            while keys.len() >= REPLAYS_KEPT {
                let _ = s.remove_item(&keys.remove(0));
            }
            while s.set_item(&key, &text).is_err() {
                if keys.is_empty() {
                    web_sys::console::warn_1(&"replay: the browser's storage is full, so this night's replay wasn't kept".into());
                    break;
                }
                let _ = s.remove_item(&keys.remove(0));
            }
        }
    }

    /// The kept replays, newest first, as file names and their own bytes.
    fn saved_replays(&self) -> Vec<(String, Vec<u8>)> {
        let Some(s) = &self.storage else {
            return Vec::new();
        };
        let read = |k: &String| {
            let bytes = last_harvest_pack::browser::from_text(&s.get_item(k).ok()??)?;
            Some((
                k.strip_prefix(REPLAY_KEY)?.to_string(),
                crate::replays::unpack(&bytes).ok()?,
            ))
        };
        self.replay_keys().iter().rev().filter_map(read).collect()
    }

    fn frame(&mut self) {
        if self.lost {
            self.last = now();
            return;
        }
        let t = now();
        let frame_ms = t - self.last;
        self.last = t;
        self.measure(frame_ms);
        self.fit();
        let pads = gamepads(&mut self.odd_pad, &mut self.pad_busy);
        self.seats
            .update(&pads, self.splits && self.game.at_title());
        self.game.set_players(self.seats.players());
        let seated = self.seats.inputs(&pads);
        let others = crate::seated_others(&seated, &mut self.trackers);
        let (pad, stick, look) = seated[0];
        self.seats.name_buttons(&pads, &mut self.game);
        if self.locked && !self.game.mouse_look() {
            self.document.exit_pointer_lock();
        }
        let yaw = std::mem::take(&mut self.mouse_dx) * self.game.mouse_turn();
        let pitch = std::mem::take(&mut self.mouse_dy) * self.game.mouse_turn();
        let (hover, wheel) = (
            self.hover.filter(|_| !self.locked),
            std::mem::take(&mut self.wheel),
        );
        let mut raw = RawInput {
            yaw,
            pitch,
            hover,
            wheel,
            held: self.keys | std::mem::take(&mut self.struck) | pad | self.mouse_held,
            stick,
            look,
            touch: self.touches.iter().flatten().next().map(|t| t.at),
            mouse: self.touches.iter().flatten().all(|t| t.mouse),
            lid_closed: self.lid_key,
            ..Default::default()
        };
        for (out, slot) in raw.touches.iter_mut().zip(&mut self.touches) {
            if let Some(t) = slot {
                *out = Some(t.at);
                t.seen = true;
                if t.lifted {
                    *slot = None;
                }
            }
        }
        self.game.set_phone(
            self.phone
                .then(|| [self.canvas.width() as f32, self.canvas.height() as f32]),
        );
        let input = self.tracker.frame(raw);
        self.game.set_system(self.system);
        self.online.pump(&mut self.game, (frame_ms / 1000.0) as f32);
        for inputs in self.ticker.frame_all(
            std::time::Duration::from_secs_f64(frame_ms.max(0.0) / 1000.0),
            std::iter::once(input).chain(others).collect(),
        ) {
            self.game.update_all(&inputs, clock::STEP);
        }
        self.online.send(&mut self.game);
        self.left = false;
        // The first frame after the page was hidden spans all the time away, which isn't play.
        crate::platform::serve(
            &mut self.game,
            &mut self.platform,
            (frame_ms / 1000.0).min(1.0) as f32,
        );
        let done = self.game.take_replays();
        if !done.is_empty() {
            self.keep_replays(done);
        }
        if self.game.take_replays_request() {
            let saved = self.saved_replays();
            self.game.set_saved_replays(saved);
        }
        for (index, on) in self
            .motors
            .changes(&self.seats, &pads, 0, |seat| self.game.rumble_for(seat))
        {
            vibrate(index, on);
        }
        self.persist();
        let sounds = self.game.take_sounds();
        if let Some(audio) = &self.audio {
            let outputs = self.game.outputs();
            audio.follow_data();
            audio.set_volumes(outputs.music, outputs.effects);
            audio.set_dread(outputs.dread);
            audio.set_map(self.game.map_id());
            audio.set_dawn(outputs.dawn);
            audio.set_beds(outputs.screens_on[0]);
            sounds.into_iter().for_each(|s| audio.play(s));
        }
        let n = crate::lay_out_views(
            &mut self.game,
            self.splits && self.phone,
            [self.canvas.width(), self.canvas.height()],
        );
        let frame = self.game.draw_at(self.ticker.alpha());
        if n > 1 {
            crate::draw_split(
                &mut self.renderer,
                &self.gl,
                &crate::frame_views(&frame, n),
                [self.canvas.width() as i32, self.canvas.height() as i32],
            );
            return;
        }
        if let Some(phone) = &frame.phone {
            crate::draw_phone(
                &mut self.renderer,
                &self.gl,
                &frame,
                phone,
                [self.canvas.width() as i32, self.canvas.height() as i32],
            );
            return;
        }
        let (w, h) = (self.canvas.width() as i32, self.canvas.height() as i32 / 2);
        self.renderer.draw(&self.gl, &frame.top, [0, h, w, h]);
        self.renderer.draw(&self.gl, &frame.bottom, [0, 0, w, h]);
    }

    /// Sends the exit once each time the page goes away; closing it fires both `visibilitychange` and `pagehide`.
    fn leave(&mut self) {
        if !std::mem::replace(&mut self.left, true) {
            self.platform.leaving();
        }
    }

    /// A hidden page draws no frames, so the music and ambience fade out until it shows again.
    fn hidden(&mut self) {
        if self.document.hidden() {
            self.leave();
        }
        if let Some(audio) = &self.audio
            && self.document.hidden()
        {
            audio.set_dread(0.0);
            audio.set_beds(false);
        }
    }
}

type Frame = Closure<dyn FnMut()>;

/// Calls `f` with the page's state on each `kind` event at `target`.
fn listen<E: JsCast + 'static>(
    target: &EventTarget,
    kind: &str,
    web: &Rc<RefCell<Web>>,
    f: impl Fn(&mut Web, &E) + 'static,
) {
    let web = web.clone();
    let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        if let Ok(mut w) = web.try_borrow_mut() {
            f(&mut w, e.unchecked_ref());
        }
    });
    let opts = AddEventListenerOptions::new();
    opts.set_passive(false);
    target
        .add_event_listener_with_callback_and_add_event_listener_options(
            kind,
            cb.as_ref().unchecked_ref(),
            &opts,
        )
        .expect("listening");
    cb.forget();
}

fn element<T: JsCast>(document: &Document, id: &str) -> Result<T, String> {
    document
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into().ok())
        .ok_or(format!("#{id} missing from the page"))
}

fn start(
    pak: Pak,
    mods: Vec<(String, Pak)>,
    problems: Vec<String>,
    range: Option<RangeSetup>,
    night: Option<String>,
) -> Result<(), String> {
    let trying = night.is_some();
    let off = web_sys::window()
        .filter(|_| !trying)
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(SAVE_KEY).ok().flatten())
        .map(|t| last_harvest_game::mods_off_in(&t))
        .unwrap_or_default();
    // The renderer uploads the sprite atlas as it starts, so the data goes in first.
    let sounds = pak::install_with(pak, mods, problems, &off)?;
    let window = web_sys::window().ok_or("no window")?;
    let document = window.document().ok_or("no document")?;
    let canvas: HtmlCanvasElement = element(&document, "screens")?;
    let overlay: HtmlElement = element(&document, "start")?;
    let options = js_sys::Object::new();
    for (k, v) in [("antialias", true), ("alpha", false), ("depth", true)] {
        js_sys::Reflect::set(&options, &k.into(), &v.into()).map_err(|e| format!("{e:?}"))?;
    }
    let context = canvas
        .get_context_with_context_options("webgl2", &options)
        .ok()
        .flatten()
        .ok_or("this browser has no WebGL2")?;
    let gl = glow::Context::from_webgl2_context(
        context
            .dyn_into::<WebGl2RenderingContext>()
            .map_err(|_| "not a WebGL2 context")?,
    );
    let renderer = Renderer::new(&gl, Profile::Gles)?;
    let storage = window.local_storage().ok().flatten();
    if storage.is_none() {
        web_sys::console::warn_1(
            &"save: the browser gives this page no storage, so progress won't be kept".into(),
        );
    }
    let saved = storage
        .as_ref()
        .and_then(|s| s.get_item(SAVE_KEY).ok().flatten())
        .map(|t| Save::parse(&t))
        .unwrap_or_default();
    let (storage, saved) = match night {
        Some(picks) => (None, saved.for_trial(&Save::parse(&picks))),
        None => (storage, saved),
    };
    if let Some(locale) = window.navigator().language() {
        last_harvest_game::set_device_language(&locale);
    }
    let mut game = Game::new(js_sys::Date::now() as u64);
    game.load(saved.clone());
    game.set_mouse(
        web_sys::window()
            .and_then(|w| w.match_media("(any-pointer: fine)").ok().flatten())
            .is_some_and(|m| m.matches()),
    );
    game.set_backlights(false);
    if trying {
        game.unlock_everything();
    } else {
        game.record_replays(crate::replays::info());
    }
    if let Some(setup) = range {
        game.set_range(setup);
        game.open(Scene::Range);
    }
    let search = window.location().search().unwrap_or_default();
    let phone = !search.contains("screens=2");
    let splits = window.navigator().max_touch_points() == 0;
    let split = search
        .split(['?', '&'])
        .find_map(|kv| kv.strip_prefix("split="))
        .and_then(crate::split_views)
        .filter(|_| splits);
    game.set_split(split.unwrap_or(1));
    game.set_online(true);
    game.set_identity(crate::VERSION, 0);
    let param = |key: &str| {
        search
            .split(['?', '&'])
            .find_map(|kv| kv.strip_prefix(key))
            .map(|v| {
                js_sys::decode_uri_component(v)
                    .ok()
                    .and_then(|s| s.as_string())
                    .unwrap_or_default()
            })
    };
    if let Some(relay) = param("relay=") {
        game.set_relay(&relay);
    }
    game.set_secure_page(window.location().protocol().is_ok_and(|p| p == "https:"));
    if let Some(code) = param("host=") {
        game.host_online(Some(code.as_str()).filter(|c| !c.is_empty()));
    } else if let Some(code) = param("join=") {
        game.join_online(&code);
    }
    show_screens(&canvas, &overlay, phone);
    let web = Rc::new(RefCell::new(Web {
        game,
        platform: crate::platform::Hooks::new(
            if trying {
                Box::new(crate::platform::NoOp)
            } else {
                crate::platform::backend()
            },
            None,
        ),
        night_due: trying,
        left: false,
        tracker: InputTracker::default(),
        ticker: clock::Ticker::default(),
        gl,
        renderer,
        canvas: canvas.clone(),
        document: document.clone(),
        overlay: overlay.clone(),
        sounds: Some(sounds),
        audio: None,
        keys: Buttons::NONE,
        struck: Buttons::NONE,
        lid_key: false,
        touches: Default::default(),
        phone,
        locked: false,
        mouse_dx: 0.0,
        mouse_dy: 0.0,
        mouse_held: Buttons::NONE,
        hover: None,
        wheel: 0.0,
        storage,
        saved,
        refused: false,
        lost: false,
        odd_pad: false,
        pad_busy: Vec::new(),
        online: Default::default(),
        seats: Seats::default(),
        motors: Motors::default(),
        splits,
        trackers: Vec::new(),
        last: now(),
        stats: (0, 0.0, now()),
        system: System::default(),
    }));

    listen(&overlay, "pointerdown", &web, |w, e: &PointerEvent| {
        let target = e.target().and_then(|t| t.dyn_into::<Element>().ok());
        if target
            .as_ref()
            .is_some_and(|t| t.closest("[data-mods]").ok().flatten().is_some())
        {
            return;
        }
        e.prevent_default();
        w.begin();
        let _ = w.canvas.focus();
    });
    listen(&canvas, "pointerdown", &web, |w, e: &PointerEvent| {
        w.down(e)
    });
    listen(&canvas, "pointermove", &web, |w, e: &PointerEvent| {
        w.moved(e)
    });
    for kind in ["pointerup", "pointercancel"] {
        listen(&canvas, kind, &web, |w, e: &PointerEvent| w.up(e));
    }
    listen(&canvas, "contextmenu", &web, |_, e: &Event| {
        e.prevent_default()
    });
    listen(&document, "pointerlockchange", &web, |w, _: &Event| {
        w.lock_changed()
    });
    listen(&canvas, "wheel", &web, |w, e: &WheelEvent| {
        let lines = if e.delta_mode() == WheelEvent::DOM_DELTA_PIXEL {
            e.delta_y() / 40.0
        } else {
            e.delta_y()
        };
        w.wheel -= lines as f32;
        e.prevent_default();
    });
    listen(&canvas, "webglcontextlost", &web, |w, e: &Event| {
        w.context_lost(e)
    });
    listen(&canvas, "webglcontextrestored", &web, |w, _: &Event| {
        w.context_restored()
    });
    listen(&window, "keydown", &web, |w, e: &KeyboardEvent| {
        w.key(e, true)
    });
    listen(&window, "keyup", &web, |w, e: &KeyboardEvent| {
        w.key(e, false)
    });
    // A key let go while the page had no focus would otherwise stay down.
    listen(&window, "blur", &web, |w, _: &Event| w.keys = Buttons::NONE);
    listen(&document, "visibilitychange", &web, |w, _: &Event| {
        w.hidden()
    });
    listen(&window, "pagehide", &web, |w, _: &Event| {
        let raws = w.game.end_replays();
        w.keep_replays(raws);
        w.leave();
    });

    let tick: Rc<RefCell<Option<Frame>>> = Rc::new(RefCell::new(None));
    let next = tick.clone();
    *tick.borrow_mut() = Some(Closure::new(move || {
        if let Ok(mut w) = web.try_borrow_mut() {
            w.frame();
        }
        if let (Some(window), Some(cb)) = (web_sys::window(), next.borrow().as_ref()) {
            let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));
    let _ = window.request_animation_frame(
        tick.borrow()
            .as_ref()
            .ok_or("no frame callback")?
            .as_ref()
            .unchecked_ref(),
    );
    Ok(())
}

/// Sizes the canvas and the start overlay for one screen, filling the window, or two stacked as the page's style
/// sets them.
fn show_screens(canvas: &HtmlCanvasElement, overlay: &HtmlElement, one: bool) {
    for el in [canvas.unchecked_ref::<HtmlElement>(), overlay] {
        let style = el.style();
        if one {
            let _ = style.set_property("width", "100vw");
            let _ = style.set_property("height", "100vh");
            let _ = style.set_property("height", "100dvh");
        } else {
            let _ = style.remove_property("width");
            let _ = style.remove_property("height");
        }
    }
}

/// Shows a failure on the page, where a player can see it.
fn fail(text: &str) {
    web_sys::console::error_1(&text.into());
    if let Some(body) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.body())
    {
        let note = body
            .owner_document()
            .and_then(|d| d.create_element("pre").ok());
        if let Some(note) = note.and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
            note.set_class_name("failure");
            note.set_inner_text(text);
            let _ = body.prepend_with_node_1(&note);
        }
    }
}

/// A field of a plain object the page hands over.
fn field(v: &JsValue, k: &str) -> Option<JsValue> {
    js_sys::Reflect::get(v, &k.into())
        .ok()
        .filter(|v| !v.is_undefined())
}

/// Everything in the browser's local storage, by key.
fn local_entries() -> Vec<(String, String)> {
    let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
    let Some(storage) = storage else {
        return Vec::new();
    };
    (0..storage.length().unwrap_or(0))
        .filter_map(|i| storage.key(i).ok().flatten())
        .filter_map(|k| Some((k.clone(), storage.get_item(&k).ok()??)))
        .collect()
}

/// The card editor's saved work on this site as one mod pack: `moved`, what the page read of it from IndexedDB, and
/// what is in local storage still. With it go the sounds the page read: the death sounds of its enemy cards and those
/// made on its sound pages. None when there is no work.
fn editor_mod(
    sounds: &js_sys::Array,
    moved: Option<js_sys::Array>,
    problems: &mut Vec<String>,
) -> Option<Pak> {
    use last_harvest_pack::browser;
    let text = |w: &JsValue, k: &str| field(w, k)?.as_string();
    let moved = moved.map(|all| {
        let pairs = all.iter();
        pairs
            .filter_map(|w| Some((text(&w, "key")?, text(&w, "text")?)))
            .collect()
    });
    let work = browser::work(moved, local_entries());
    let name = work.iter().find(|(k, _)| k == browser::PACK_NAME_KEY);
    let name = name.map(|(_, n)| n.clone());
    let mut files = browser::editor_files(work, problems);
    let made: Vec<(String, Vec<u8>)> = sounds
        .iter()
        .filter_map(|s| {
            let file = field(&s, "key")?.as_string()?;
            let file = file.strip_prefix("sound/")?;
            let bytes = js_sys::Uint8Array::new(&field(&s, "bytes")?).to_vec();
            Some((format!("{}{file}", last_harvest_pack::SOUNDS), bytes))
        })
        .collect();
    if files.is_empty() && made.is_empty() {
        return None;
    }
    let name = name
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "Card editor work".into());
    files.push((
        last_harvest_pack::MANIFEST.into(),
        last_harvest_pack::named_mod_manifest(browser::EDITOR_PACK_ID, &name).into_bytes(),
    ));
    for s in sounds.iter() {
        let (Some(id), Some(file), Some(bytes)) = (
            field(&s, "id").and_then(|v| v.as_string()),
            field(&s, "file").and_then(|v| v.as_string()),
            field(&s, "bytes"),
        ) else {
            continue;
        };
        let card = format!(
            "{}{id}{}",
            last_harvest_pack::ENEMY_CARDS,
            last_harvest_pack::card::Kind::Enemy.extension()
        );
        if files.iter().any(|(p, _)| *p == card) {
            files.push((
                format!("{}{file}", last_harvest_pack::SOUNDS),
                js_sys::Uint8Array::new(&bytes).to_vec(),
            ));
        }
    }
    // As Export all packs them: a card's own death sound wins over one of the same name.
    let stem = |path: &str| path.rsplit_once('.').map_or(path, |(s, _)| s).to_string();
    let own: Vec<String> = files.iter().map(|(p, _)| stem(p)).collect();
    files.extend(made.into_iter().filter(|(p, _)| !own.contains(&stem(p))));
    match pak::read_mod(Ok(Pak::from_files(files))) {
        Ok(p) => Some(p),
        Err(e) => {
            problems.push(format!("the card editor's work: {e}"));
            None
        }
    }
}

/// The name the card editor's work goes by among the mods.
const EDITOR_MOD: &str = "card editor";

/// Starts the game on the page's canvas with the bytes of `game_data.pak`, which the page fetches, the mod packs
/// the player added, as `{name, bytes}`, and the card editor's sounds, as `{id, file, bytes}` for a card's own and
/// `{key, bytes}` for one made on its sound pages; the card editor's saved work goes over the added packs. With
/// `night`, a save's text naming a map and player, it plays that night on `mods` alone and keeps nothing. Returns what
/// was left out, and why. `work` is that saved work as `{key, text}`, once the card editor has it in IndexedDB.
#[wasm_bindgen]
pub fn run(
    pak: Vec<u8>,
    mods: js_sys::Array,
    sounds: js_sys::Array,
    night: Option<String>,
    work: Option<js_sys::Array>,
) -> Result<Vec<String>, String> {
    std::panic::set_hook(Box::new(|info| {
        fail(&pak::guarded_words(info).unwrap_or_else(|| info.to_string()));
    }));
    let base = Pak::read(std::io::Cursor::new(pak)).map_err(|e| format!("game_data.pak: {e}"))?;
    let mut problems = Vec::new();
    let mut packs = Vec::new();
    for m in mods.iter() {
        let (Some(name), Some(bytes)) = (
            field(&m, "name").and_then(|v| v.as_string()),
            field(&m, "bytes"),
        ) else {
            continue;
        };
        match pak::read_mod(Pak::read(std::io::Cursor::new(
            js_sys::Uint8Array::new(&bytes).to_vec(),
        ))) {
            Ok(p) => packs.push((name, p)),
            Err(e) if night.is_some() => return Err(e),
            Err(e) => problems.push(format!("{name}: {e}")),
        }
    }
    if night.is_none()
        && let Some(p) = editor_mod(&sounds, work, &mut problems)
    {
        packs.push((EDITOR_MOD.into(), p));
    }
    let range = night
        .is_none()
        .then(|| range_asked(&mut problems))
        .flatten();
    start(base, packs, problems, range, night)?;
    Ok(last_harvest_game::data::load_report().problems.clone())
}

/// The weapon an editor's Try it left, when the page was opened with `?range`; its section goes over the powerups.
fn range_asked(problems: &mut Vec<String>) -> Option<RangeSetup> {
    let window = web_sys::window()?;
    if !window
        .location()
        .search()
        .unwrap_or_default()
        .contains("range")
    {
        return None;
    }
    let text = window
        .local_storage()
        .ok()
        .flatten()?
        .get_item(RANGE_KEY)
        .ok()
        .flatten()?;
    match RangeSetup::read(&text) {
        Ok(setup) => {
            pak::try_setup(&setup);
            Some(setup)
        }
        Err(e) => {
            problems.push(format!("the weapon tried: {e}"));
            None
        }
    }
}
