//! The game on the device and macOS: two windows, one per screen, and the hardware beside them. The loop is
//! `App::tick` on each redraw of the top window, which runs `Game::update` (`crates/game/src/lib.rs`), and so
//! `Harvest::update` during a run, then draws both screens.

#[path = "debug.rs"]
mod debug;
#[cfg(target_os = "linux")]
#[path = "device.rs"]
mod device;
#[path = "export.rs"]
mod export;
#[path = "gfx.rs"]
mod gfx;
#[cfg(pads)]
#[path = "pads.rs"]
mod pads;
#[path = "persist.rs"]
mod persist;

use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use last_harvest::platform::Platform;
use last_harvest::{VERSION, clock, log, output, pak, samples, trial};
use last_harvest_game::{
    Buttons, Capture, Game, InputTracker, MAX_TOUCHES, RangeSetup, RawInput, SCREEN_H, SCREEN_W,
    Scene, System, pad, photo,
};
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, WindowId};

const QUIT_HOLD: f32 = 1.0;
/// The press that wakes the device arrives after resume and must not suspend it again.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const WAKE_GRACE: Duration = Duration::from_secs(2);
const STATS_WINDOW: Duration = Duration::from_secs(1);
const LID_FRAME: Duration = Duration::from_secs(1);
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const LID_SLEEP: Duration = Duration::from_secs(5 * 60);

/// Frame timing over the last window, plus sensors read once per window.
#[derive(Default)]
struct Stats {
    frames: u32,
    total_ms: f32,
    worst_ms: f32,
    /// CPU time in the game update, building the frame, and rendering it.
    work_ms: [f32; 3],
    since: Option<Instant>,
}

struct App {
    game: Game,
    tracker: InputTracker,
    ticker: clock::Ticker,
    gfx: Option<gfx::Gfx>,
    audio: output::Output,
    #[cfg(target_os = "linux")]
    device: Option<device::Device>,
    #[cfg(pads)]
    pads: pads::Pads,
    #[cfg(pads)]
    seats: last_harvest::controllers::Seats,
    /// Players 2 onward's presses, by seat.
    #[cfg(pads)]
    trackers: Vec<InputTracker>,
    keys: Buttons,
    lid_key: bool,
    #[cfg(target_os = "linux")]
    lid_shut: Option<Instant>,
    /// The button Esc pressed, released with it.
    esc: Buttons,
    cursor: Option<[f32; 2]>,
    mouse_down: bool,
    /// The pointer is captured for mouse-look; its buttons throw, and its motion waits in `mouse_dx`.
    mouse_look: bool,
    mouse_dx: f32,
    mouse_dy: f32,
    mouse_held: Buttons,
    focused: bool,
    /// The window fills the screen, as far as the game last set or saw.
    full: bool,
    wheel: f32,
    /// The window and pixel the mouse last moved over, and whether a drag that orbits the range's camera is on.
    drag_cursor: Option<(WindowId, [f32; 2])>,
    orbit_drag: bool,
    orbit: [f32; 2],
    touches: Vec<(u64, [f32; 2])>,
    home_held: f32,
    last: Instant,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    woke: Instant,
    debug: Option<std::sync::mpsc::Receiver<debug::Command>>,
    injector: debug::Injector,
    drops: last_harvest::dropped::Drops,
    publish: last_harvest::publish::Desk,
    saver: persist::Saver,
    separate: Option<last_harvest::separate::Separate>,
    stats: Stats,
    system: System,
    /// The window or GL failed, so the exit is a failure.
    failed: bool,
    /// A window per screen, as on the device or with `LAST_HARVEST_WINDOWS=2`; else one window, played as on a phone.
    two: bool,
    online: last_harvest::online::Online,
    platform: last_harvest::platform::Hooks,
}

impl App {
    fn new(sounds: samples::Files, range: Option<RangeSetup>, platform: Box<dyn Platform>) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64);
        last_harvest::use_device_language();
        let mut game = Game::new(seed);
        game.set_restarts(trial::folder().is_none());
        let (mut saver, save) = persist::Saver::load();
        let mut platform =
            last_harvest::platform::Hooks::new(platform, last_harvest::player_home());
        let trying = trial::folder().is_some();
        saver.fetch(platform.backend.as_mut());
        if !trying {
            game.record_replays(last_harvest::replays::info());
        }
        if std::env::var_os("LAST_HARVEST_UNLOCK_ALL").is_some() {
            game.unlock_everything();
        }
        if let Ok(kit) = std::env::var("LAST_HARVEST_KIT") {
            game.start_with(&kit);
        }
        if let Some(secs) = std::env::var("LAST_HARVEST_CLOCK")
            .ok()
            .and_then(|s| s.parse().ok())
        {
            game.start_clock(secs);
        }
        game.endless_grenades(std::env::var("LAST_HARVEST_GRENADES").is_ok_and(|v| v == "endless"));
        if let Some(n) = std::env::var("LAST_HARVEST_BOTS")
            .ok()
            .and_then(|s| s.parse().ok())
        {
            game.add_bots(n);
        }
        game.set_range(range.unwrap_or_default());
        game.set_split(
            std::env::var("LAST_HARVEST_SPLIT")
                .ok()
                .and_then(|v| last_harvest::split_views(&v))
                .unwrap_or(1),
        );
        if trying {
            trial::start(&mut game, &save);
        } else {
            game.load(save);
        }
        if !trying
            && let Some(scene) = std::env::var("LAST_HARVEST_START")
                .ok()
                .and_then(|s| Scene::from_name(&s))
        {
            game.open(scene);
        }
        #[cfg(target_os = "linux")]
        let device = device::Device::open();
        #[cfg(target_os = "linux")]
        game.set_backlights(device.is_some());
        #[cfg(not(target_os = "linux"))]
        game.set_backlights(false);
        #[cfg(target_os = "linux")]
        let on_device = device.is_some();
        #[cfg(not(target_os = "linux"))]
        let on_device = false;
        let two = on_device || std::env::var("LAST_HARVEST_WINDOWS").is_ok_and(|v| v == "2");
        game.set_mouse(!on_device);
        game.set_windowed(!two && !gfx::gaming_mode());
        game.set_quit(true);
        game.set_captures(!trying);
        game.set_keyboard(!on_device);
        game.set_touch(std::env::var("LAST_HARVEST_TOUCH").map_or(true, |v| v != "off"));
        last_harvest::online::set_up(&mut game);
        #[cfg(pads)]
        let pads = pads::Pads::open();
        #[cfg(pads)]
        if let Some(family) = pads.first_family() {
            game.set_pad_family(family);
        }
        Self {
            game,
            tracker: InputTracker::default(),
            ticker: clock::Ticker::default(),
            gfx: None,
            audio: output::Output::new(sounds),
            #[cfg(target_os = "linux")]
            device,
            #[cfg(pads)]
            pads,
            #[cfg(pads)]
            seats: Default::default(),
            #[cfg(pads)]
            trackers: Vec::new(),
            keys: Buttons::NONE,
            lid_key: false,
            #[cfg(target_os = "linux")]
            lid_shut: None,
            esc: Buttons::NONE,
            cursor: None,
            mouse_down: false,
            mouse_look: false,
            mouse_dx: 0.0,
            mouse_dy: 0.0,
            mouse_held: Buttons::NONE,
            focused: true,
            full: false,
            wheel: 0.0,
            drag_cursor: None,
            orbit_drag: false,
            orbit: [0.0; 2],
            touches: Vec::new(),
            home_held: 0.0,
            drops: Default::default(),
            publish: last_harvest::publish::Desk::new(persist::dir()),
            last: Instant::now(),
            woke: Instant::now(),
            debug: debug::listen(),
            injector: debug::Injector::default(),
            saver,
            separate: last_harvest::separate::Separate::here(),
            stats: Stats::default(),
            system: System::default(),
            failed: false,
            two,
            online: Default::default(),
            platform,
        }
    }

    fn raw_input(&self) -> RawInput {
        #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
        let mut raw = RawInput {
            held: self.keys,
            touch: self
                .touches
                .first()
                .map(|&(_, p)| p)
                .or(self.cursor.filter(|_| self.mouse_down)),
            lid_closed: self.lid_key,
            orbit: self.orbit,
            ..Default::default()
        };
        for (slot, &(_, p)) in raw.touches.iter_mut().zip(&self.touches) {
            *slot = Some(p);
        }
        if self.touches.is_empty() {
            raw.touches[0] = raw.touch;
        }
        #[cfg(target_os = "linux")]
        if let Some(dev) = &self.device {
            raw.held |= dev.held();
            raw.stick = dev.stick();
            raw.lid_closed |= dev.lid_closed();
        }
        raw
    }

    /// Folds one frame into the stats and refreshes the system report once per window.
    fn measure(&mut self, frame: Duration) {
        let ms = frame.as_secs_f32() * 1000.0;
        let s = &mut self.stats;
        s.frames += 1;
        s.total_ms += ms;
        s.worst_ms = s.worst_ms.max(ms);
        let since = *s.since.get_or_insert_with(Instant::now);
        if since.elapsed() < STATS_WINDOW {
            return;
        }
        self.system.fps = s.frames as f32 / since.elapsed().as_secs_f32();
        self.system.frame_ms = s.total_ms / s.frames as f32;
        self.system.worst_ms = s.worst_ms;
        let [u, d, r] = s.work_ms.map(|ms| ms / s.frames as f32);
        *s = Stats {
            since: Some(Instant::now()),
            ..Default::default()
        };
        if self.debug.is_some() {
            let sys = &self.system;
            log!(
                "perf: fps={:.1} ms={:.1} worst={:.1} update={u:.1} build={d:.1} render={r:.1} {}",
                sys.fps,
                sys.frame_ms,
                sys.worst_ms,
                self.game.summary()
            );
        }
        #[cfg(target_os = "linux")]
        if let Some(dev) = &self.device {
            self.system.soc_c = dev.temperature("soc-thermal");
            self.system.gpu_c = dev.temperature("gpu-thermal");
            self.system.battery = dev.battery();
        }
    }

    #[cfg(target_os = "linux")]
    fn suspend(&mut self, wake_after: Option<u32>) {
        self.saver
            .update(self.game.save(), true, self.platform.backend.as_mut());
        if let Some(dev) = &mut self.device {
            dev.suspend(wake_after);
            log!("resumed");
        }
        self.last = Instant::now();
        self.woke = self.last;
        self.stats = Stats::default();
    }

    fn tick(&mut self, el: &ActiveEventLoop) {
        if stop::requested() && !el.exiting() {
            log!("stopping: asked to by a signal");
            return el.exit();
        }
        let now = Instant::now();
        let frame = now - self.last;
        let dt = frame.as_secs_f32().min(0.05);
        self.last = now;
        self.measure(frame);
        let mut shot = None;
        let mut photo = false;
        for cmd in self
            .debug
            .iter()
            .flat_map(|rx| rx.try_iter())
            .collect::<Vec<_>>()
        {
            match cmd {
                debug::Command::Press(b, secs) => self.injector.press(b, secs),
                debug::Command::Touch(keys) => self.injector.touch(keys),
                debug::Command::Scene(name) => match Scene::from_name(&name) {
                    Some(scene) => self.game.open(scene),
                    None => log!("debug: unknown scene {name}"),
                },
                debug::Command::Shot(path) => shot = Some(path),
                debug::Command::State => log!(
                    "debug: state\n{}",
                    self.game
                        .debug_state()
                        .unwrap_or_else(|| "not in a harvest".into())
                ),
                #[cfg(target_os = "linux")]
                debug::Command::Sleep(secs) => return self.suspend(Some(secs)),
                #[cfg(not(target_os = "linux"))]
                debug::Command::Sleep(secs) => log!("debug: sleep {secs} needs the device"),
                debug::Command::Panic => panic!("debug: panic requested"),
                debug::Command::Pad(family) => self.game.set_pad_family(family),
                debug::Command::Orbit(dx, wheel) => {
                    self.orbit = [self.orbit[0] + dx, self.orbit[1] + wheel]
                }
            }
        }
        if let Some(line) = self.game.bench_report(|work| {
            let t = Instant::now();
            work();
            t.elapsed().as_secs_f64()
        }) {
            eprintln!("{line}");
        }
        self.follow_fullscreen();
        self.capture_mouse();
        let mut raw = self.raw_input();
        raw.held |= self.mouse_held;
        raw.yaw = std::mem::take(&mut self.mouse_dx) * self.game.mouse_turn();
        raw.pitch = std::mem::take(&mut self.mouse_dy) * self.game.mouse_turn();
        raw.wheel = std::mem::take(&mut self.wheel);
        raw.hover = self.cursor.filter(|_| !self.mouse_down && !self.mouse_look);
        // Gaming Mode sends the touchscreen's taps as clicks.
        raw.mouse = self.touches.is_empty() && !gfx::gaming_mode();
        self.orbit = [0.0; 2];
        #[cfg(not(pads))]
        let others = Vec::new();
        #[cfg(pads)]
        let others = {
            let pads = self.pads.read();
            self.seats.update(&pads, !self.two && self.game.at_title());
            self.seats.name_buttons(&pads, &mut self.game);
            self.game.set_players(self.seats.players());
            let seated = self.seats.inputs(&pads);
            let (held, stick, look) = seated[0];
            raw.held |= held;
            raw.stick = stick;
            raw.look = look;
            last_harvest::seated_others(&seated, &mut self.trackers)
        };
        let (held, touch) = self.injector.frame(dt);
        raw.held |= held;
        if let Some(t) = touch {
            raw.touch = t;
            raw.touches[0] = t;
        }
        let input = self.tracker.frame(raw);
        self.home_held = if input.held.contains(Buttons::HOME) {
            self.home_held + dt
        } else {
            0.0
        };
        if self.home_held >= QUIT_HOLD || self.game.quit_asked() || self.game.restart_asked() {
            return el.exit();
        }
        #[cfg(target_os = "linux")]
        if input.pressed.contains(Buttons::POWER)
            && self.woke.elapsed() > WAKE_GRACE
            && self.device.is_some()
        {
            return self.suspend(None);
        }
        #[cfg(target_os = "linux")]
        if self.device.is_some() {
            if !input.lid_closed {
                self.lid_shut = None;
            } else if self.lid_shut.get_or_insert_with(Instant::now).elapsed() >= LID_SLEEP {
                self.lid_shut = None;
                log!("lid: closed {}s, suspending", LID_SLEEP.as_secs());
                return self.suspend(None);
            }
        }
        #[cfg(target_os = "linux")]
        if let Some(dev) = &self.device {
            self.system.headphones = dev.headphones();
        }
        self.game.set_system(self.system);
        if !self.two
            && let Some(g) = &self.gfx
        {
            let size = g.top.window.inner_size();
            self.game
                .set_phone(Some([size.width as f32, size.height as f32]));
        }
        let started = Instant::now();
        self.online.pump(&mut self.game, dt);
        for inputs in self
            .ticker
            .frame_all(frame, std::iter::once(input).chain(others).collect())
        {
            self.game.update_all(&inputs, clock::STEP);
        }
        let synced = self
            .saver
            .sync(&mut self.game, self.platform.backend.as_mut());
        if synced && let Some(separate) = &mut self.separate {
            separate.offer(
                &mut self.game,
                self.platform.backend.account_name().as_deref(),
            );
        }
        if let Some(copied) = self.game.take_progress_answer() {
            self.saver
                .update(self.game.save(), true, self.platform.backend.as_mut());
            if let Some(separate) = &mut self.separate
                && self.saver.holds(self.game.save())
            {
                separate.answered(copied);
            }
        }
        self.drops.advance(&mut self.game);
        self.publish
            .turn(&mut self.game, self.platform.backend.as_mut());
        last_harvest::platform::serve(&mut self.game, &mut self.platform, dt);
        persist::keep_replays(self.game.take_replays());
        if self.game.take_replays_request() {
            self.game.set_saved_replays(persist::saved_replays());
        }
        self.online.send(&mut self.game);
        #[cfg(pads)]
        self.pads
            .rumble(&self.seats, |seat| self.game.rumble_for(seat));
        self.stats.work_ms[0] += started.elapsed().as_secs_f32() * 1000.0;
        self.saver
            .update(self.game.save(), false, self.platform.backend.as_mut());
        let sounds = self.game.take_sounds();
        if let Some(audio) = self.audio.playing(Instant::now()) {
            let outputs = self.game.outputs();
            audio.follow_data();
            audio.set_volumes(outputs.music, outputs.effects);
            audio.set_dread(outputs.dread);
            audio.set_map(self.game.map_id());
            audio.set_dawn(outputs.dawn);
            audio.set_beds(outputs.screens_on[0]);
            sounds.into_iter().for_each(|s| audio.play(s));
        }
        #[cfg(target_os = "linux")]
        if let Some(dev) = &mut self.device {
            dev.apply(&self.game.outputs());
        }
        if let Some(gfx) = &mut self.gfx {
            let started = Instant::now();
            let size = gfx.top.window.inner_size();
            let views =
                last_harvest::lay_out_views(&mut self.game, !self.two, [size.width, size.height]);
            let frame = self.game.draw_at(self.ticker.alpha());
            if let Some(capture) = self.game.take_screenshot()
                && shot.is_none()
            {
                photo = capture == Capture::Photo;
                shot = persist::next_screenshot(if photo { "photo" } else { "shot" });
            }
            self.stats.work_ms[1] += started.elapsed().as_secs_f32() * 1000.0;
            let started = Instant::now();
            let rendered = gfx.render(&frame, (views > 1).then_some(views), shot.is_some());
            self.stats.work_ms[2] += started.elapsed().as_secs_f32() * 1000.0;
            match rendered {
                Ok(Some(mut img)) => {
                    if photo && views > 1 {
                        let rects =
                            last_harvest_render::split::split(views, [size.width, size.height]);
                        img.top = rects.get(self.game.menu_view()).copied().unwrap_or(img.top);
                    }
                    let path = shot.unwrap();
                    std::thread::spawn(move || {
                        if photo {
                            save_photo(&path, &img)
                        } else {
                            save_shot(&path, img.width, &img.rgba)
                        }
                    });
                }
                Ok(None) => {}
                Err(e) => {
                    log!("render: {e}");
                    self.failed = true;
                    el.exit();
                }
            }
        }
    }

    /// Switches the window as Settings asks.
    fn follow_fullscreen(&mut self) {
        let want = self.game.fullscreen();
        let Some(g) = &self.gfx else { return };
        if want == self.full || self.two || gfx::gaming_mode() {
            return;
        }
        let full = winit::window::Fullscreen::Borderless(None);
        g.top.window.set_fullscreen(want.then_some(full));
        self.full = want;
    }

    /// Captures the pointer while the run wants mouse-look and the one window has focus, and lets it go otherwise.
    fn capture_mouse(&mut self) {
        let want = !self.two && self.focused && self.game.mouse_look();
        if want == self.mouse_look {
            return;
        }
        let Some(g) = &self.gfx else { return };
        let window = &g.top.window;
        if want {
            if let Err(e) = window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
            {
                log!("mouse: no capture: {e}");
            }
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
        }
        window.set_cursor_visible(!want);
        (
            self.mouse_look,
            self.mouse_dx,
            self.mouse_dy,
            self.mouse_held,
            self.mouse_down,
        ) = (want, 0.0, 0.0, Buttons::NONE, false);
    }

    /// Whether a pointer on window `id` touches the game: the bottom screen's window, or the one window.
    fn is_bottom(&self, id: WindowId) -> bool {
        self.gfx.as_ref().is_some_and(|g| {
            g.bottom
                .as_ref()
                .map_or(g.top.window.id(), |b| b.window.id())
                == id
        })
    }

    /// Converts window pixels to screen pixels, as both screens are 1024x768 whatever the window's size; the one
    /// window keeps its own pixels, which the game lays out as on a phone.
    fn to_screen(&self, id: WindowId, p: PhysicalPosition<f64>) -> [f32; 2] {
        if self.gfx.as_ref().is_some_and(|g| g.bottom.is_none()) {
            return [p.x as f32, p.y as f32];
        }
        let size = self.gfx.as_ref().map_or(PhysicalSize::new(1, 1), |g| {
            let bottom = g.bottom.as_ref().filter(|b| b.window.id() == id);
            bottom.map_or(g.top.window.inner_size(), |b| b.window.inner_size())
        });
        [
            p.x as f32 / size.width.max(1) as f32 * SCREEN_W,
            p.y as f32 / size.height.max(1) as f32 * SCREEN_H,
        ]
    }
}

fn save_shot(path: &Path, width: u32, rgba: &[u8]) {
    match debug::save_png(path, width, rgba.len() as u32 / 4 / width.max(1), rgba) {
        Ok(()) => log!("debug: saved {}", path.display()),
        Err(e) => log!("debug: shot failed: {e}"),
    }
}

/// Photo mode's capture: the top screen as `photo-NNNN.png`, and its middle square as `photo-NNNN-square.png`.
fn save_photo(path: &Path, img: &last_harvest::shot::Shot) {
    let (top, full) = photo::crop(&img.rgba, img.width, img.top);
    save_shot(path, top[2], &full);
    let (square, pixels) = photo::crop(&img.rgba, img.width, photo::square(top));
    let stem = path
        .file_stem()
        .map_or_else(Default::default, |s| s.to_string_lossy().into_owned());
    save_shot(
        &path.with_file_name(format!("{stem}-square.png")),
        square[2],
        &pixels,
    );
}

/// Starts the game again as this one was started.
fn restart() {
    let again = std::env::current_exe().and_then(|exe| {
        std::process::Command::new(exe)
            .args(std::env::args_os().skip(1))
            .spawn()
    });
    if let Err(e) = again {
        log!("restart: {e}");
    }
}

fn key_button(code: KeyCode) -> Option<Buttons> {
    last_harvest_game::key_button(&format!("{code:?}"))
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        match gfx::Gfx::new(el, self.two) {
            Ok(g) => self.gfx = Some(g),
            Err(e) => {
                log!("gfx: {e}");
                self.failed = true;
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::DroppedFile(path) => self.drops.take(path),
            WindowEvent::Resized(size) => {
                if let Some(g) = &self.gfx {
                    g.resize(id, size);
                    // The window's own buttons switch it too.
                    let full = g.top.window.fullscreen().is_some();
                    if full != self.full && !self.two && !gfx::gaming_mode() {
                        self.full = full;
                        self.game.set_fullscreen(full);
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                let down = event.state == ElementState::Pressed;
                match code {
                    KeyCode::Escape if down && !event.repeat => {
                        self.esc = self.game.escape();
                        self.keys.set(self.esc, true);
                    }
                    KeyCode::Escape if !down => self.keys.set(self.esc, false),
                    KeyCode::Escape => {}
                    _ if self.game.wants_text()
                        && !matches!(
                            code,
                            KeyCode::ArrowUp
                                | KeyCode::ArrowDown
                                | KeyCode::ArrowLeft
                                | KeyCode::ArrowRight
                        )
                        && event.text.as_deref().is_some_and(|t| !t.is_empty()) =>
                    {
                        if down && let Some(text) = event.text.as_deref() {
                            self.game.typed(text);
                        }
                    }
                    KeyCode::KeyC if down && !event.repeat => self.lid_key = !self.lid_key,
                    _ => {
                        if let Some(b) = key_button(code) {
                            self.keys.set(b, down);
                            #[cfg(pads)]
                            if down {
                                self.game
                                    .set_pad_family(last_harvest_game::PadFamily::Keyboard);
                            }
                        }
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = [position.x as f32, position.y as f32];
                if let Some((_, was)) = self
                    .drag_cursor
                    .filter(|&(w, _)| self.orbit_drag && w == id)
                {
                    self.orbit[0] += p[0] - was[0];
                }
                self.drag_cursor = Some((id, p));
                if self.is_bottom(id) {
                    self.cursor = Some(self.to_screen(id, position));
                }
            }
            WindowEvent::CursorLeft { .. } if self.is_bottom(id) => self.cursor = None,
            WindowEvent::MouseWheel { delta, .. } => {
                let steps = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                self.orbit[1] += steps;
                self.wheel += steps;
            }
            // A left press on the game's window is a touch, which throws, so only the right button drags the orbit there.
            WindowEvent::Focused(on) => {
                self.focused = on;
                // macOS never sends the release of a key let go in another app.
                if !on {
                    (self.keys, self.mouse_held) = (Buttons::NONE, Buttons::NONE);
                }
            }
            WindowEvent::MouseInput { state, button, .. } if self.mouse_look => {
                let down = state == ElementState::Pressed;
                // Gaming Mode sends the touchscreen's taps as clicks, which must not name keys to a player on the pad.
                if down
                    && !(gfx::gaming_mode()
                        && pad::active() != last_harvest_game::PadFamily::Keyboard)
                {
                    self.game.mouse_used();
                }
                match button {
                    MouseButton::Left => self.mouse_held.set(Buttons::R1, down),
                    MouseButton::Right => self.mouse_held.set(Buttons::L2, down),
                    _ => {}
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                if button == MouseButton::Right
                    || (button == MouseButton::Left && !self.is_bottom(id))
                {
                    self.orbit_drag = down;
                }
                if button == MouseButton::Left {
                    self.mouse_down = down;
                }
            }
            // There is one touch panel, so a touch on either window is a bottom-screen touch.
            WindowEvent::Touch(t) => {
                let p = self.to_screen(id, t.location);
                let finger = self.touches.iter().position(|&(i, _)| i == t.id);
                match (t.phase, finger) {
                    (TouchPhase::Started, None) if self.touches.len() < MAX_TOUCHES => {
                        self.touches.push((t.id, p))
                    }
                    (TouchPhase::Moved, Some(f)) => self.touches[f].1 = p,
                    (TouchPhase::Ended | TouchPhase::Cancelled, Some(f)) => {
                        self.touches.remove(f);
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested
                if self.gfx.as_ref().is_some_and(|g| g.top.window.id() == id) =>
            {
                self.tick(el)
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event
            && self.mouse_look
        {
            self.mouse_dx += delta.0 as f32;
            self.mouse_dy += delta.1 as f32;
        }
    }

    /// Saves and restores the device, then exits without running the GL and Wayland teardown.
    fn exiting(&mut self, _el: &ActiveEventLoop) {
        self.saver
            .update(self.game.save(), true, self.platform.backend.as_mut());
        persist::keep_replays(self.game.end_replays());
        self.platform.exiting();
        #[cfg(target_os = "linux")]
        drop(self.device.take());
        if self.game.restart_asked() {
            restart();
        }
        std::process::exit(if self.failed { 1 } else { 0 });
    }

    /// Draws every vsync, or once a second with the lid closed, which still reads the lid and the keys.
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let Some(g) = &self.gfx else { return };
        if self.game.outputs().screens_on[0] || self.last.elapsed() >= LID_FRAME {
            el.set_control_flow(ControlFlow::Wait);
            g.top.window.request_redraw();
        } else {
            el.set_control_flow(ControlFlow::WaitUntil(self.last + LID_FRAME));
        }
    }
}

const USAGE: &str = "\
usage: last-harvest [--version | --help]
       last-harvest --export-replay FILE --out OUT.mp4 [options]
       last-harvest --try FOLDER

Runs the game in two windows, reading data/game_data.pak beside the binary.

  --version  print the release this binary was built for
  --help     print this
  --export-replay FILE
             write a replay to an MP4 through ffmpeg; --export-replay alone lists its options
  --try FOLDER
             play a night on the one pack in FOLDER/mods, on the map and as the player FOLDER/save.txt names, with
             nothing locked; writes only in FOLDER, and what the pack got wrong in its problems.txt

Environment:
  LAST_HARVEST_PAK         the data pack, instead of data/game_data.pak
  LAST_HARVEST_ENEMIES     the folder of enemy cards (data/enemies)
  LAST_HARVEST_PLAYERS     the folder of player cards (data/players)
  LAST_HARVEST_MODS        the folder of mod packs (data/mods)
  LAST_HARVEST_MAPS        the folder of maps (data/maps)
  LAST_HARVEST_PROPS       the folder of players' props (data/props)
  LAST_HARVEST_SOUNDS      a folder of recorded sounds, over the pack's
  LAST_HARVEST_ITEMS       a folder of packs left unzipped, each in a folder named by a number
  LAST_HARVEST_SAVE        the save file (save.txt beside the binary); replays/ and screenshots/ go in its folder
  LAST_HARVEST_TOP         the output for the top screen, such as DSI-2
  LAST_HARVEST_START       a scene to open at launch, by debug scene name
  LAST_HARVEST_RANGE       the range scene's weapon, such as rifle:3, or a file of its section
  LAST_HARVEST_DEBUG       remote control on /tmp/last-harvest.ctl
  LAST_HARVEST_LOG_INPUT   log every gamepad event
  LAST_HARVEST_UNLOCK_ALL  offer every powerup and open every player
  LAST_HARVEST_KIT         powerups every run starts with, such as scythe:3,crows
  LAST_HARVEST_CLOCK       seconds into the night every run starts
  LAST_HARVEST_BOTS        scripted co-op teammates every run starts with beside you, 1 to 3
  LAST_HARVEST_SPLIT       2 to 4: at least that many split-screen views, LAST_HARVEST_BOTS's players in the unseated ones

A store build keeps its data/, save and the rest in your user data folder, not beside the binary.
";

/// Runs the desktop and device game with `platform` as its backend, from the command line to exit.
pub fn run(mut platform: Box<dyn Platform>) {
    match std::env::args().nth(1).as_deref() {
        Some("--version") => return println!("{VERSION}"),
        Some("--help" | "-h") => return print!("{USAGE}"),
        Some("--export-replay") => {
            let args: Vec<String> = std::env::args().skip(1).collect();
            pak::set_items(platform.items());
            if let Err(e) = export::run(&args) {
                eprintln!("last-harvest: {e}");
                std::process::exit(2);
            }
            return;
        }
        Some("--try") => {
            let Some(dir) = std::env::args_os().nth(2) else {
                eprint!("last-harvest: --try needs a folder\n\n{USAGE}");
                std::process::exit(2);
            };
            trial::set_up(dir.into(), &persist::save_path());
            platform = Box::new(last_harvest::platform::NoOp);
        }
        Some(arg) => {
            eprint!("last-harvest: unknown argument {arg}\n\n{USAGE}");
            std::process::exit(2);
        }
        None => {}
    }
    pak::set_items(platform.items());
    if let Err(e) = play(platform) {
        log!("error: {e}");
        std::process::exit(1);
    }
}

/// SIGTERM and SIGINT, as `killall` and Ctrl-C send, ask the loop to quit the way Home does.
#[cfg(unix)]
mod stop {
    use std::sync::atomic::{AtomicBool, Ordering};

    static STOP: AtomicBool = AtomicBool::new(false);

    extern "C" fn on_signal(_: libc::c_int) {
        STOP.store(true, Ordering::Relaxed);
    }

    pub fn install() {
        for signal in [libc::SIGTERM, libc::SIGINT] {
            // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
            unsafe { libc::signal(signal, on_signal as *const () as libc::sighandler_t) };
        }
    }

    pub fn requested() -> bool {
        STOP.load(Ordering::Relaxed)
    }
}

#[cfg(not(unix))]
mod stop {
    pub fn install() {}

    pub fn requested() -> bool {
        false
    }
}

fn play(platform: Box<dyn Platform>) -> Result<(), Box<dyn std::error::Error>> {
    persist::install_crash_log();
    if let Some(dir) = last_harvest::player_home() {
        last_harvest::metrics::install_crash_hook(dir);
    }
    stop::install();
    log!(
        "last-harvest {VERSION}, started at unix {}",
        log::unix_now()
    );
    let range = pak::range_setup();
    let sounds = trial::report(pak::load_without(&persist::mods_off()))?;
    let event_loop = EventLoop::new()?;
    event_loop.run_app(&mut App::new(sounds, range, platform))?;
    Ok(())
}
