//! The game on an iPhone or iPad. The app in `crates/app/ios` owns the window, the OpenGL ES context, touches and
//! gamepads, and calls these functions, which `LastHarvest.h` declares, from its main thread. The game shows as
//! `Game::set_phone` lays it out. The pack is a file in the app, and screenshots go where the Files app shows them.

use std::cell::RefCell;
use std::ffi::{CStr, c_char, c_void};
use std::path::PathBuf;
use std::time::Instant;

use last_harvest_game::{Buttons, Capture, Game, InputTracker, PadFamily, RawInput, System, photo};
use last_harvest_pack::Pak;
use last_harvest_render::{Profile, Renderer};

use crate::controllers::{Pad, Seats};
use crate::phone::{Fingers, SaveFile, keep_replays};
use crate::shot::{self, Shot};
use crate::{audio, log, pak, samples};

const STICK_DEAD: f32 = 0.15;

struct App {
    game: Game,
    platform: crate::platform::Hooks,
    tracker: InputTracker,
    ticker: crate::clock::Ticker,
    gl: Option<(glow::Context, Renderer)>,
    sounds: samples::Files,
    audio: Option<audio::Audio>,
    fingers: Fingers,
    /// This frame's gamepads, and what each held last frame.
    pads: Vec<Pad>,
    held: Vec<(usize, Buttons)>,
    seats: Seats,
    /// Players 2 onward's press trackers.
    trackers: Vec<InputTracker>,
    last: Instant,
    save: SaveFile,
    replay_dir: PathBuf,
    shots: PathBuf,
    online: crate::online::Online,
    stats: Stats,
}

/// The frame-rate overlay's numbers, gathered over a second.
struct Stats {
    frames: u32,
    total_ms: f32,
    worst_ms: f32,
    since: Instant,
    system: System,
}

impl Stats {
    fn frame(&mut self, ms: f32) -> System {
        self.frames += 1;
        self.total_ms += ms;
        self.worst_ms = self.worst_ms.max(ms);
        let secs = self.since.elapsed().as_secs_f32();
        if secs >= 1.0 {
            self.system = System {
                fps: self.frames as f32 / secs,
                frame_ms: self.total_ms / self.frames as f32,
                worst_ms: self.worst_ms,
                ..self.system
            };
            (self.frames, self.total_ms, self.worst_ms, self.since) = (0, 0.0, 0.0, Instant::now());
        }
        self.system
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with_borrow_mut(|app| app.as_mut().map(f))
}

/// # Safety
/// `s` is null or a C string.
unsafe fn string(s: *const c_char) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned()
}

impl App {
    fn new(pack: PathBuf, home: PathBuf, shots: PathBuf, language: &str) -> Result<Self, String> {
        crate::user_folder::keep_files_in(home.clone());
        crate::metrics::install_crash_hook(home.clone());
        let save_path = home.join("save.txt");
        let off = std::fs::read_to_string(&save_path)
            .map(|t| last_harvest_game::mods_off_in(&t))
            .unwrap_or_default();
        let sounds = match Pak::open(&pack) {
            Ok(pack) => pak::install_without(Some(pack), None, &off)?,
            Err(e) => {
                log!("data: {}: {e}", pack.display());
                let missing = format!("Reinstall the game: its data is missing ({e}).");
                pak::install_without(None, Some(missing), &off)?
            }
        };
        if !language.is_empty() {
            last_harvest_game::set_device_language(language);
        }
        let (save, saved) = SaveFile::load(Some(save_path));
        let mut game = Game::new(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |d| d.as_nanos() as u64),
        );
        game.load(saved);
        game.record_replays(crate::replays::info());
        game.set_backlights(false);
        game.set_frame_caps(true);
        game.set_captures(true);
        crate::online::set_up(&mut game);
        Ok(Self {
            game,
            platform: crate::platform::Hooks::new(crate::platform::backend(), Some(home.clone())),
            tracker: InputTracker::default(),
            ticker: Default::default(),
            gl: None,
            sounds,
            audio: None,
            fingers: Fingers::default(),
            pads: Vec::new(),
            held: Vec::new(),
            seats: Seats::default(),
            trackers: Vec::new(),
            last: Instant::now(),
            save,
            replay_dir: home.join("replays"),
            shots,
            online: Default::default(),
            stats: Stats {
                frames: 0,
                total_ms: 0.0,
                worst_ms: 0.0,
                since: Instant::now(),
                system: System::default(),
            },
        })
    }

    fn pause(&mut self) {
        self.audio = None;
        self.fingers = Fingers::default();
        self.pads.clear();
        self.held.clear();
        self.save.update(self.game.save(), 0.0, true);
        self.platform.exiting();
    }

    fn resume(&mut self) {
        self.last = Instant::now();
        if self.audio.is_none() {
            self.audio = audio::Audio::open(&self.sounds)
                .inspect_err(|e| log!("audio disabled: {e}"))
                .ok();
        }
    }

    fn frame(&mut self, w: u32, h: u32) {
        let now = Instant::now();
        let frame = now.duration_since(self.last);
        self.last = now;
        let dt = frame.as_secs_f32().min(0.05);
        let pads = std::mem::take(&mut self.pads);
        self.held = pads.iter().map(|p| (p.id, p.held)).collect();
        self.seats.update(&pads, self.game.at_title());
        self.seats.name_buttons(&pads, &mut self.game);
        self.game.set_players(self.seats.players());
        let seated = self.seats.inputs(&pads);
        let others = crate::seated_others(&seated, &mut self.trackers);
        let (held, stick, look) = seated[0];
        let touches = self.fingers.frame(|p| p);
        let input = self.tracker.frame(RawInput {
            held,
            stick,
            look,
            touch: touches.iter().flatten().next().copied(),
            touches,
            ..Default::default()
        });
        self.game
            .set_system(self.stats.frame(frame.as_secs_f32() * 1000.0));
        self.game.set_phone(Some([w as f32, h as f32]));
        self.online.pump(&mut self.game, dt);
        let inputs = std::iter::once(input).chain(others).collect();
        for inputs in self.ticker.frame_all(frame, inputs) {
            self.game.update_all(&inputs, crate::clock::STEP);
        }
        self.online.send(&mut self.game);
        crate::platform::serve(&mut self.game, &mut self.platform, dt);
        keep_replays(Some(&self.replay_dir), self.game.take_replays());
        if self.game.take_replays_request() {
            let saved = crate::replays::saved(&self.replay_dir);
            self.game.set_saved_replays(saved);
        }
        let sounds = self.game.take_sounds();
        if let Some(audio) = &self.audio {
            let outputs = self.game.outputs();
            audio.follow_data();
            audio.set_volumes(outputs.music, outputs.effects);
            audio.set_dread(outputs.dread);
            audio.set_dawn(outputs.dawn);
            audio.set_map(self.game.map_id());
            audio.set_beds(outputs.screens_on[0]);
            sounds.into_iter().for_each(|s| audio.play(s));
        }
        self.draw(w, h);
        self.save.update(self.game.save(), dt, false);
    }

    fn draw(&mut self, w: u32, h: u32) {
        let views = crate::lay_out_views(&mut self.game, true, [w, h]);
        let frame = self.game.draw_at(self.ticker.alpha());
        let capture = self.game.take_screenshot();
        let Some((gl, renderer)) = &mut self.gl else {
            return;
        };
        let size = [w as i32, h as i32];
        let top = if views > 1 {
            crate::draw_split(renderer, gl, &crate::frame_views(&frame, views), size);
            last_harvest_render::split::split(views, [w, h])
                .get(self.game.menu_view())
                .copied()
        } else if let Some(phone) = &frame.phone {
            crate::draw_phone(renderer, gl, &frame, phone, size);
            phone.top.map(|r| r.map(|v| v.round().max(0.0) as u32))
        } else {
            None
        };
        if let Some(capture) = capture {
            let img = Shot {
                top: top.unwrap_or([0, 0, w, h]),
                ..shot::read_back(gl, w, h)
            };
            save_shot(self.shots.clone(), capture, img);
        }
    }
}

/// Saves a screenshot, or a photo with its middle square, into `dir` off the main thread.
fn save_shot(dir: PathBuf, capture: Capture, img: Shot) {
    std::thread::spawn(move || {
        let stamp = log::unix_now();
        let save = |name: String, width: u32, rgba: &[u8]| {
            let written = std::fs::create_dir_all(&dir)
                .map_err(|e| e.to_string())
                .and_then(|()| shot::png(width, rgba).map_err(|e| e.to_string()))
                .and_then(|png| std::fs::write(dir.join(&name), png).map_err(|e| e.to_string()));
            match written {
                Ok(()) => log!("screenshot: {name}"),
                Err(e) => log!("screenshot: {name}: {e}"),
            }
        };
        match capture {
            Capture::Photo => {
                let (top, full) = photo::crop(&img.rgba, img.width, img.top);
                let (square, pixels) = photo::crop(&img.rgba, img.width, photo::square(top));
                save(format!("photo-{stamp}.png"), top[2], &full);
                save(format!("photo-{stamp}-square.png"), square[2], &pixels);
            }
            Capture::Screens => save(format!("shot-{stamp}.png"), img.width, &img.rgba),
        }
    });
}

/// # Safety
/// Each argument is null or a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lh_start(
    pack: *const c_char,
    home: *const c_char,
    shots: *const c_char,
    language: *const c_char,
) -> bool {
    let [pack, home, shots, language] = [pack, home, shots, language].map(|s| unsafe { string(s) });
    match App::new(pack.into(), home.into(), shots.into(), &language) {
        Ok(app) => {
            APP.set(Some(app));
            true
        }
        Err(e) => {
            log!("last-harvest: {e}");
            false
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn lh_gl_start() -> bool {
    let gl = unsafe {
        glow::Context::from_loader_function_cstr(|s| {
            libc::dlsym(libc::RTLD_DEFAULT, s.as_ptr()) as *const c_void
        })
    };
    let made = Renderer::new(&gl, Profile::Gles).inspect_err(|e| log!("gl: {e}"));
    with(|app| {
        app.gl = made.ok().map(|r| (gl, r));
        app.gl.is_some()
    })
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub extern "C" fn lh_touch(phase: i32, finger: i32, x: f32, y: f32) {
    with(|app| match phase {
        0 => app.fingers.down(finger, [x, y]),
        1 => app.fingers.moved(finger, [x, y]),
        _ => app.fingers.up(finger),
    });
}

/// # Safety
/// `name` is null or a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lh_pad(
    id: u32,
    name: *const c_char,
    held: u32,
    x: f32,
    y: f32,
    look: f32,
) {
    let name = unsafe { string(name) };
    let dead = |v: f32| if v.abs() < STICK_DEAD { 0.0 } else { v };
    let (id, held, stick, look) = (id as usize, Buttons(held), [dead(x), dead(y)], dead(look));
    with(|app| {
        let before = app
            .held
            .iter()
            .find(|(i, _)| *i == id)
            .map_or(Buttons::NONE, |(_, b)| *b);
        app.pads.push(Pad {
            id,
            held,
            stick,
            look,
            family: PadFamily::detect(None, &name),
            used: held.0 & !before.0 != 0 || stick != [0.0; 2] || look != 0.0,
        });
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn lh_frame(width: i32, height: i32) {
    if width > 0 && height > 0 {
        with(|app| app.frame(width as u32, height as u32));
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn lh_frame_rate() -> u32 {
    with(|app| app.game.frame_cap().fps()).unwrap_or(60)
}

#[unsafe(no_mangle)]
pub extern "C" fn lh_rumbling() -> bool {
    with(|app| app.game.outputs().rumble).unwrap_or(false)
}

#[unsafe(no_mangle)]
pub extern "C" fn lh_pause() {
    with(App::pause);
}

#[unsafe(no_mangle)]
pub extern "C" fn lh_resume() {
    with(App::resume);
}
