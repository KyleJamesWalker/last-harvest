//! The game on an Android phone or handheld: a NativeActivity whose one window shows the game as `Game::set_phone`
//! lays it out, with the on-screen controls, which hide while a built-in or attached gamepad is in use. The pack is
//! the APK's `game_data.pak` asset, the save sits in the app's internal storage, and the log goes to logcat under
//! `last-harvest`. Input comes straight from `android-activity`: winit drops a gamepad's hat axes, which is where
//! handhelds such as the Retroid Pocket send their d-pad. On a dual-screen handheld, `MainActivity.java` hands over
//! the second screen's surface and touches, and the game plays on two screens as on the RG DS; it also runs the
//! vibrator, which the NDK can't reach, and the game folder the player chooses in Settings: mods and cards load from
//! it, and screenshots and photos go into it.

use std::io::Cursor;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use android_activity::input::{Axis, InputEvent, KeyAction, Keycode, MotionAction, MotionEvent};
use android_activity::{AndroidApp, InputStatus, MainEvent, PollEvent};
use glutin::config::{Api, Config, ConfigTemplateBuilder, GlConfig};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext,
    PossiblyCurrentGlContext, Version,
};
use glutin::display::{Display, DisplayApiPreference, GlDisplay};
use glutin::surface::{GlSurface, Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface};
use last_harvest_game::{
    Battery, Buttons, Canvas, Capture, Game, InputTracker, MAX_TOUCHES, PadFamily, RawInput,
    SCREEN_H, SCREEN_W, Save, System,
};
use last_harvest_pack::Pak;
use last_harvest_render::{Profile, Renderer};
use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, RawDisplayHandle, RawWindowHandle,
};

use crate::controllers::{Pad, Seats};
use crate::shot::{self, Shot};
use crate::{VERSION, audio, log, pak, samples};

/// Seconds a changed save waits for more changes before it is written.
const SETTLE: f32 = 1.0;
/// How often the frame loop wakes in the background to keep an online room's traffic moving.
const AWAY_POLL: Duration = Duration::from_millis(50);
const STICK_DEAD: f32 = 0.15;
/// How often the attached pads are listed, so an unplugged pad gives up its seat at the title.
const PAD_LIST: Duration = Duration::from_secs(1);
/// `AINPUT_SOURCE_CLASS_JOYSTICK`: a gamepad's sticks and hat, as opposed to a finger.
const JOYSTICK: u32 = 0x10;

/// A gamepad's button, named by position as on an Xbox pad, as the web build maps them. Back backs out as B does.
fn pad_button(key: Keycode) -> Option<Buttons> {
    Some(match key {
        Keycode::DpadUp => Buttons::UP,
        Keycode::DpadDown => Buttons::DOWN,
        Keycode::DpadLeft => Buttons::LEFT,
        Keycode::DpadRight => Buttons::RIGHT,
        Keycode::ButtonA => Buttons::A,
        Keycode::ButtonB | Keycode::Back => Buttons::B,
        Keycode::ButtonX => Buttons::X,
        Keycode::ButtonY => Buttons::Y,
        Keycode::ButtonL1 => Buttons::L1,
        Keycode::ButtonR1 => Buttons::R1,
        Keycode::ButtonL2 => Buttons::L2,
        Keycode::ButtonR2 => Buttons::R2,
        Keycode::ButtonStart => Buttons::START,
        Keycode::ButtonSelect => Buttons::SELECT,
        _ => return None,
    })
}

/// One gamepad's state from Android's events, by its device id.
#[derive(Default)]
struct PadState {
    id: i32,
    /// The labels printed on it; a handheld's own controls keep the RG DS names.
    family: PadFamily,
    keys: Buttons,
    /// Presses no frame has seen yet, held for one frame even when already let go.
    struck: Buttons,
    stick: [f32; 2],
    /// The right stick's sideways push, which turns.
    look: f32,
    hat: [f32; 2],
    used: bool,
}

impl PadState {
    fn take(&mut self) -> Pad {
        let mut held = self.keys | std::mem::take(&mut self.struck);
        let [hx, hy] = self.hat;
        for (on, b) in [
            (hx < -0.5, Buttons::LEFT),
            (hx > 0.5, Buttons::RIGHT),
            (hy < -0.5, Buttons::UP),
            (hy > 0.5, Buttons::DOWN),
        ] {
            if on {
                held |= b;
            }
        }
        Pad {
            id: self.id as u32 as usize,
            held,
            stick: self.stick,
            look: self.look,
            family: self.family,
            used: std::mem::take(&mut self.used),
        }
    }
}

/// The state of the pad with device id `id`, made on its first event.
fn pad_state<'a>(pads: &'a mut Vec<PadState>, android: &AndroidApp, id: i32) -> &'a mut PadState {
    let at = pads.iter().position(|p| p.id == id).unwrap_or_else(|| {
        pads.push(PadState {
            id,
            family: pad_family(android, id),
            ..Default::default()
        });
        pads.len() - 1
    });
    &mut pads[at]
}

/// The labels on pad `id`, from its vendor id and name; a built-in or unknown device keeps the RG DS names.
fn pad_family(android: &AndroidApp, id: i32) -> PadFamily {
    let info = activity(android, "padInfo", |env, a| {
        let s = env
            .call_method(
                a,
                jni::jni_str!("padInfo"),
                jni::jni_sig!("(I)Ljava/lang/String;"),
                &[jni::JValue::Int(id)],
            )?
            .l()?;
        env.cast_local::<jni::objects::JString>(s)?
            .try_to_string(env)
    });
    let info = info.inspect_err(|e| log!("{e}")).unwrap_or_default();
    let mut parts = info.splitn(3, '\t');
    let (built_in, vendor, name) = (
        parts.next() != Some("0"),
        parts.next().and_then(|v| v.parse::<i32>().ok()),
        parts.next().unwrap_or(""),
    );
    let family = if built_in {
        PadFamily::Nintendo
    } else {
        PadFamily::detect(vendor.map(|v| v as u16), name)
    };
    log!("gamepad: {id} {name} ({family:?})");
    family
}

/// The device ids of the gamepads attached now, or None when Java can't say.
fn attached_pads(android: &AndroidApp) -> Option<Vec<i32>> {
    let ids = activity(android, "padIds", |env, a| {
        let arr = env
            .call_method(a, jni::jni_str!("padIds"), jni::jni_sig!("()[I"), &[])?
            .l()?;
        let arr = env.cast_local::<jni::objects::JIntArray>(arr)?;
        let mut ids = vec![0; arr.len(env)?];
        arr.get_region(env, 0, &mut ids)?;
        Ok(ids)
    });
    ids.inspect_err(|e| log!("{e}")).ok()
}

/// The frame-rate overlay's numbers, gathered over a second, and the thermal zones it reads then.
struct Stats {
    frames: u32,
    total_ms: f32,
    worst_ms: f32,
    since: Instant,
    cpu: Vec<PathBuf>,
    gpu: Vec<PathBuf>,
    system: System,
}

/// The hottest of `zones`, in Celsius, or None when Android won't let the app read any.
fn hottest(zones: &[PathBuf]) -> Option<f32> {
    zones
        .iter()
        .filter_map(|z| {
            std::fs::read_to_string(z.join("temp"))
                .ok()?
                .trim()
                .parse::<f32>()
                .ok()
        })
        .map(|m| m / 1000.0)
        .reduce(f32::max)
}

impl Stats {
    fn new() -> Self {
        let mut s = Self {
            frames: 0,
            total_ms: 0.0,
            worst_ms: 0.0,
            since: Instant::now(),
            cpu: Vec::new(),
            gpu: Vec::new(),
            system: System::default(),
        };
        for zone in std::fs::read_dir("/sys/class/thermal")
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
        {
            let kind = std::fs::read_to_string(zone.join("type")).unwrap_or_default();
            let kind = kind.trim();
            if kind.ends_with("-usr") && kind.starts_with("cpu-") {
                s.cpu.push(zone);
            } else if kind.ends_with("-usr") && kind.starts_with("gpu") {
                s.gpu.push(zone);
            }
        }
        if hottest(&s.cpu).is_none() {
            log!("stats: no readable CPU temperature ({} zones)", s.cpu.len());
        }
        s
    }

    fn frame(&mut self, ms: f32) -> System {
        self.frames += 1;
        self.total_ms += ms;
        self.worst_ms = self.worst_ms.max(ms);
        let secs = self.since.elapsed().as_secs_f32();
        if secs >= 1.0 {
            let battery = || {
                let read = |f: &str| {
                    std::fs::read_to_string(format!("/sys/class/power_supply/battery/{f}")).ok()
                };
                let percent = read("capacity")?.trim().parse().ok()?;
                Some(Battery {
                    percent,
                    charging: read("status").is_some_and(|s| s.trim() == "Charging"),
                })
            };
            self.system = System {
                fps: self.frames as f32 / secs,
                frame_ms: self.total_ms / self.frames as f32,
                worst_ms: self.worst_ms,
                soc_c: hottest(&self.cpu),
                gpu_c: hottest(&self.gpu),
                battery: battery(),
                ..self.system
            };
            (self.frames, self.total_ms, self.worst_ms, self.since) = (0, 0.0, 0.0, Instant::now());
        }
        self.system
    }
}

/// A finger by slot, which it keeps until it lifts.
#[derive(Clone, Copy)]
struct Finger {
    id: i32,
    at: [f32; 2],
    /// A frame has seen it; a tap can lift before the next frame, and must still count.
    seen: bool,
    lifted: bool,
}

#[derive(Default)]
struct Fingers([Option<Finger>; MAX_TOUCHES]);

impl Fingers {
    fn down(&mut self, id: i32, at: [f32; 2]) {
        if let Some(slot) = self.0.iter_mut().find(|f| f.is_none()) {
            *slot = Some(Finger {
                id,
                at,
                seen: false,
                lifted: false,
            });
        }
    }

    fn moved(&mut self, id: i32, at: [f32; 2]) {
        if let Some(f) = self
            .0
            .iter_mut()
            .flatten()
            .find(|f| f.id == id && !f.lifted)
        {
            f.at = at;
        }
    }

    fn up(&mut self, id: i32) {
        for slot in &mut self.0 {
            if let Some(f) = slot
                && f.id == id
            {
                f.lifted = true;
                if f.seen {
                    *slot = None;
                }
            }
        }
    }

    /// Each slot's finger for this frame, mapped by `to`, dropping the ones that have lifted once a frame saw them.
    fn frame(&mut self, to: impl Fn([f32; 2]) -> [f32; 2]) -> [Option<[f32; 2]>; MAX_TOUCHES] {
        let mut out = [None; MAX_TOUCHES];
        for (o, slot) in out.iter_mut().zip(&mut self.0) {
            if let Some(f) = slot {
                *o = Some(to(f.at));
                f.seen = true;
                if f.lifted {
                    *slot = None;
                }
            }
        }
        out
    }
}

/// What `MainActivity` hands over from its UI thread: the second screen's window, and touches on it as
/// (phase, id, x, y) with x and y from 0 to 1.
#[derive(Default)]
struct Second {
    window: Option<ndk::native_window::NativeWindow>,
    /// A new window waits to be drawn on.
    fresh: bool,
    /// The frame loop holds an EGL surface on the second window.
    in_use: bool,
    /// The window is going away: the frame loop drops its surface, then clears this, which lets Java go on.
    dropping: bool,
    touches: Vec<(i32, i32, f32, f32)>,
}

static SECOND: Mutex<Option<Second>> = Mutex::new(None);
static DROPPED: Condvar = Condvar::new();

fn second<R>(f: impl FnOnce(&mut Second) -> R) -> R {
    let mut guard = SECOND.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Second::default))
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_theseventhpixel_lastharvest_MainActivity_secondSurface(
    env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
    surface: jni::sys::jobject,
) {
    if surface.is_null() {
        let mut guard = SECOND.lock().unwrap_or_else(|e| e.into_inner());
        let s = guard.get_or_insert_with(Second::default);
        s.window = None;
        s.fresh = false;
        if s.in_use {
            s.dropping = true;
            // Android frees the surface once this returns, so wait for the frame loop to stop drawing on it.
            let _ = DROPPED.wait_timeout_while(guard, Duration::from_secs(2), |s| {
                s.as_ref().is_some_and(|s| s.dropping)
            });
        }
        return;
    }
    let window = unsafe { ndk::native_window::NativeWindow::from_surface(env.cast(), surface) };
    second(|s| {
        s.window = window;
        s.fresh = true;
        s.dropping = false;
    });
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_theseventhpixel_lastharvest_MainActivity_secondTouch(
    _env: *mut jni::sys::JNIEnv,
    _class: jni::sys::jclass,
    phase: i32,
    id: i32,
    x: f32,
    y: f32,
) {
    second(|s| s.touches.push((phase, id, x, y)));
}

/// What `MainActivity.fetchPack` reported: nothing yet, then the pack's arrival or its error.
static PACK: Mutex<Option<Result<(), String>>> = Mutex::new(None);
/// A `fetchPack` is under way: a later start waits for its answer rather than fetching over the same file.
static FETCHING: AtomicBool = AtomicBool::new(false);
/// This process installed the stand-in data that asks for the internet; `data::install` won't take the pack after it.
static WITHOUT_DATA: AtomicBool = AtomicBool::new(false);

#[unsafe(no_mangle)]
extern "system" fn Java_com_theseventhpixel_lastharvest_MainActivity_packReady<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    error: jni::objects::JString<'local>,
) {
    let result = if error.is_null() {
        Ok(())
    } else {
        Err(env
            .with_env(|env| -> jni::errors::Result<String> { error.try_to_string(env) })
            .resolve::<jni::errors::LogErrorAndDefault>())
    };
    *PACK.lock().unwrap_or_else(|e| e.into_inner()) = Some(result);
}

/// The game folder's name `MainActivity.folderChosen` reported, waiting for the frame loop to show it in Settings.
static CHOSEN: Mutex<Option<String>> = Mutex::new(None);

#[unsafe(no_mangle)]
extern "system" fn Java_com_theseventhpixel_lastharvest_MainActivity_folderChosen<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    name: jni::objects::JString<'local>,
) {
    let name = env
        .with_env(|env| -> jni::errors::Result<String> { name.try_to_string(env) })
        .resolve::<jni::errors::LogErrorAndDefault>();
    *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(name);
}

/// Runs `f` on `MainActivity` from the current thread, attaching it to Java; `method` names it in an error.
fn activity<T>(
    android: &AndroidApp,
    method: &str,
    f: impl FnOnce(&mut jni::Env, &jni::objects::JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    let vm = unsafe { jni::JavaVM::from_raw(android.vm_as_ptr().cast()) };
    let done = vm.attach_current_thread(|env| -> jni::errors::Result<T> {
        let activity =
            unsafe { jni::objects::JObject::from_raw(env, android.activity_as_ptr().cast()) };
        f(env, &activity)
    });
    done.map_err(|e| format!("{method}: {e}"))
}

/// The game folder's name as Settings shows it, or "" before the player chooses one.
fn folder_name(android: &AndroidApp) -> String {
    let name = activity(android, "folderName", |env, a| {
        let s = env
            .call_method(
                a,
                jni::jni_str!("folderName"),
                jni::jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        env.cast_local::<jni::objects::JString>(s)?
            .try_to_string(env)
    });
    name.inspect_err(|e| log!("{e}")).unwrap_or_default()
}

/// Shows Android's folder picker for the game folder.
fn pick_folder(android: &AndroidApp) {
    let asked = activity(android, "pickFolder", |env, a| {
        env.call_method(a, jni::jni_str!("pickFolder"), jni::jni_sig!("()V"), &[])
            .map(drop)
    });
    if let Err(e) = asked {
        log!("{e}");
    }
}

/// Saves a screenshot, or a photo with its middle square, into the game folder's screenshots folder off the frame
/// loop's thread. MainActivity asks for a game folder first if there is none.
fn save_shot(android: &AndroidApp, capture: Capture, img: Shot) {
    let android = android.clone();
    std::thread::spawn(move || {
        let encoded = match capture {
            Capture::Photo => {
                let (top, full) = last_harvest_game::photo::crop(&img.rgba, img.width, img.top);
                let (square, pixels) = last_harvest_game::photo::crop(
                    &img.rgba,
                    img.width,
                    last_harvest_game::photo::square(top),
                );
                shot::png(top[2], &full).and_then(|f| Ok((f, Some(shot::png(square[2], &pixels)?))))
            }
            Capture::Screens => shot::png(img.width, &img.rgba).map(|f| (f, None)),
        };
        let (full, square) = match encoded {
            Ok(pngs) => pngs,
            Err(e) => return log!("screenshot: {e}"),
        };
        let kind = if capture == Capture::Photo {
            "photo"
        } else {
            "shot"
        };
        let saved = activity(&android, "saveShot", |env, a| {
            let kind = env.new_string(kind)?;
            let full = env.byte_array_from_slice(&full)?;
            let square = match &square {
                Some(s) => jni::objects::JObject::from(env.byte_array_from_slice(s)?),
                None => jni::objects::JObject::null(),
            };
            let sig = jni::jni_sig!("(Ljava/lang/String;[B[B)V");
            env.call_method(
                a,
                jni::jni_str!("saveShot"),
                sig,
                &[
                    jni::JValue::Object(&kind),
                    jni::JValue::Object(&full),
                    jni::JValue::Object(&square),
                ],
            )
            .map(drop)
        });
        if let Err(e) = saved {
            log!("{e}");
        }
    });
}

/// The release's game_data.pak, kept in internal storage by version and fetched from the release the first time.
/// The APK carries none, as every release shares one pack. Returns `Ok(None)` if the activity is destroyed while
/// waiting for the download, so the next start can try again.
fn release_pack(android: &AndroidApp) -> Result<Option<Vec<u8>>, String> {
    let path = pack_path(android).ok_or("no internal storage")?;
    if let Ok(bytes) = std::fs::read(&path) {
        return Ok(Some(bytes));
    }
    if !FETCHING.swap(true, Ordering::SeqCst) {
        let dir = path.parent().ok_or("no internal storage")?;
        for old in std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
        {
            if old
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("game_data-") && n.ends_with(".pak"))
            {
                let _ = std::fs::remove_file(old);
            }
        }
        let url = format!(
            "https://github.com/KyleJamesWalker/last-harvest/releases/download/{VERSION}/game_data.pak"
        );
        log!("data: fetching {url}");
        *PACK.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let vm = unsafe { jni::JavaVM::from_raw(android.vm_as_ptr().cast()) };
        let asked = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let activity =
                unsafe { jni::objects::JObject::from_raw(env, android.activity_as_ptr().cast()) };
            let (url, to) = (
                env.new_string(&url)?,
                env.new_string(path.to_string_lossy())?,
            );
            let sig = jni::jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V");
            env.call_method(
                &activity,
                jni::jni_str!("fetchPack"),
                sig,
                &[jni::JValue::Object(&url), jni::JValue::Object(&to)],
            )?;
            Ok(())
        });
        if let Err(e) = asked {
            FETCHING.store(false, Ordering::SeqCst);
            return Err(format!("fetchPack: {e}"));
        }
    }
    let mut destroyed = false;
    loop {
        if let Some(done) = PACK.lock().unwrap_or_else(|e| e.into_inner()).take() {
            FETCHING.store(false, Ordering::SeqCst);
            done?;
            return std::fs::read(&path).map(Some).map_err(text);
        }
        // The window and resume this drops are taken up again once the game starts.
        android.poll_events(Some(Duration::from_millis(100)), |event| {
            if matches!(event, PollEvent::Main(MainEvent::Destroy)) {
                destroyed = true;
            }
        });
        if destroyed {
            return Ok(None);
        }
    }
}

/// Where this version's release pack is kept in internal storage.
fn pack_path(android: &AndroidApp) -> Option<PathBuf> {
    android
        .internal_data_path()
        .map(|d| d.join(format!("game_data-{VERSION}.pak")))
}

/// The largest 4:3 rect centered in a `w` by `h` window, as x, y, width and height in GL's bottom-up pixels.
fn fit(w: u32, h: u32) -> [i32; 4] {
    let k = (w as f32 / SCREEN_W).min(h as f32 / SCREEN_H);
    let (fw, fh) = ((SCREEN_W * k).round() as i32, (SCREEN_H * k).round() as i32);
    [(w as i32 - fw) / 2, (h as i32 - fh) / 2, fw, fh]
}

/// Runs the vibrator through `MainActivity` for `ms` milliseconds, or stops it.
fn vibrate(android: &AndroidApp, ms: Option<i32>) {
    let vm = unsafe { jni::JavaVM::from_raw(android.vm_as_ptr().cast()) };
    let result = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        let activity =
            unsafe { jni::objects::JObject::from_raw(env, android.activity_as_ptr().cast()) };
        match ms {
            Some(ms) => env.call_method(
                &activity,
                jni::jni_str!("vibrate"),
                jni::jni_sig!("(I)V"),
                &[jni::JValue::Int(ms)],
            )?,
            None => env.call_method(
                &activity,
                jni::jni_str!("stopVibrate"),
                jni::jni_sig!("()V"),
                &[],
            )?,
        };
        Ok(())
    });
    if let Err(e) = result {
        log!("vibrate: {e}");
    }
}

/// The second screen's window and the surface the bottom screen draws on.
struct Bottom {
    surface: Surface<WindowSurface>,
    window: ndk::native_window::NativeWindow,
}

/// What Android takes away while the app is in the background: the window, and with it the surface.
/// Fields drop in order: GL objects and surfaces before the context, the window last, and `App` drops this before `display`.
struct Gl {
    renderer: Renderer,
    gl: glow::Context,
    bottom: Option<Bottom>,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    window: ndk::native_window::NativeWindow,
    /// The frame rate last asked of Android for this window.
    hinted: Option<u32>,
}

struct App {
    android: AndroidApp,
    game: Game,
    platform: crate::platform::Hooks,
    tracker: InputTracker,
    ticker: crate::clock::Ticker,
    pacer: crate::clock::Pacer,
    gl: Option<Gl>,
    config: Option<Config>,
    display: Option<Display>,
    sounds: &'static samples::Files,
    audio: Option<audio::Audio>,
    fingers: Fingers,
    /// Fingers on the second screen, in its 0..1 coordinates.
    bottom_fingers: Fingers,
    /// The vibrator is running, as `Outputs::rumble` last said.
    rumbling: bool,
    pads: Vec<PadState>,
    seats: Seats,
    /// Players 2 onward's press trackers.
    trackers: Vec<InputTracker>,
    /// When the attached pads were last listed, to drop the ones unplugged.
    listed: Instant,
    last: Instant,
    save_path: Option<PathBuf>,
    replay_dir: Option<PathBuf>,
    written: Save,
    unsaved: f32,
    stats: Stats,
    online: crate::online::Online,
    quit: bool,
}

/// Writes each finished replay into `dir`, keeping the last ten.
fn keep_replays(dir: Option<&Path>, raws: Vec<Vec<u8>>) {
    let Some(dir) = dir else { return };
    for raw in raws {
        match crate::replays::keep(dir, &raw, log::unix_now()) {
            Ok(path) => log!(
                "replay: {} ({} bytes before gzip)",
                path.display(),
                raw.len()
            ),
            Err(e) => log!("replay: {}: {e}", dir.display()),
        }
    }
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Asks the compositor to run the display at `fps` where it can; `ANativeWindow_setFrameRate` is API 30, so it is
/// looked up at run time.
fn hint_frame_rate(window: &ndk::native_window::NativeWindow, fps: u32) {
    type SetFrameRate = unsafe extern "C" fn(*mut std::ffi::c_void, f32, i8) -> i32;
    let sym = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"ANativeWindow_setFrameRate".as_ptr()) };
    if sym.is_null() {
        return;
    }
    let set: SetFrameRate = unsafe { std::mem::transmute(sym) };
    let err = unsafe { set(window.ptr().as_ptr().cast(), fps as f32, 0) };
    if err != 0 {
        log!("frame rate {fps}: error {err}");
    }
}

fn size(window: &ndk::native_window::NativeWindow) -> Result<[NonZeroU32; 2], String> {
    let dim = |v: i32| NonZeroU32::new(v.max(0) as u32).ok_or("the window has no size");
    Ok([dim(window.width())?, dim(window.height())?])
}

impl App {
    fn drop_gl(&mut self) {
        self.gl = None;
        second(|s| {
            s.in_use = false;
            s.dropping = false;
        });
        DROPPED.notify_all();
    }

    fn start_gl(&mut self) -> Result<(), String> {
        self.drop_gl();
        let window = self.android.native_window().ok_or("no window")?;
        let raw = RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(window.ptr().cast()));
        let display = match &self.display {
            Some(d) => d.clone(),
            None => unsafe {
                Display::new(
                    RawDisplayHandle::Android(AndroidDisplayHandle::new()),
                    DisplayApiPreference::Egl,
                )
            }
            .map_err(text)?,
        };
        let config = match &self.config {
            Some(c) => c.clone(),
            None => {
                let template = ConfigTemplateBuilder::new()
                    .with_depth_size(24)
                    .with_api(Api::GLES3)
                    .compatible_with_native_window(raw)
                    .build();
                unsafe { display.find_configs(template) }
                    .map_err(text)?
                    .max_by_key(|c| c.depth_size().min(24))
                    .ok_or("no GL config")?
            }
        };
        let context_attrs = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::Gles(Some(Version::new(3, 0))))
            .build(Some(raw));
        let not_current =
            unsafe { display.create_context(&config, &context_attrs) }.map_err(text)?;
        let [w, h] = size(&window)?;
        let surface_attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(raw, w, h);
        let surface =
            unsafe { display.create_window_surface(&config, &surface_attrs) }.map_err(text)?;
        let context = not_current.make_current(&surface).map_err(text)?;
        surface
            .set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN))
            .ok();
        let gl =
            unsafe { glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s)) };
        let renderer = Renderer::new(&gl, Profile::Gles)?;
        self.display = Some(display);
        self.config = Some(config);
        self.gl = Some(Gl {
            renderer,
            gl,
            bottom: None,
            surface,
            context,
            window,
            hinted: None,
        });
        second(|s| s.fresh |= s.window.is_some());
        self.last = Instant::now();
        Ok(())
    }

    fn event(&mut self, event: PollEvent) {
        let PollEvent::Main(event) = event else {
            return;
        };
        match event {
            MainEvent::InitWindow { .. } => {
                if let Err(e) = self.start_gl() {
                    log!("gl: {e}");
                }
            }
            MainEvent::TerminateWindow { .. } => {
                self.drop_gl();
                self.persist(0.0, true);
            }
            MainEvent::Resume { .. } => {
                if self.audio.is_none() {
                    self.audio = audio::Audio::open(self.sounds)
                        .inspect_err(|e| log!("audio disabled: {e}"))
                        .ok();
                }
            }
            MainEvent::Pause => {
                self.audio = None;
                self.fingers = Fingers::default();
                self.bottom_fingers = Fingers::default();
                if std::mem::take(&mut self.rumbling) {
                    vibrate(&self.android, None);
                }
                for p in &mut self.pads {
                    *p = PadState {
                        id: p.id,
                        ..Default::default()
                    };
                }
                self.persist(0.0, true);
                self.platform.exiting();
            }
            MainEvent::Destroy => {
                self.audio = None;
                if std::mem::take(&mut self.rumbling) {
                    vibrate(&self.android, None);
                }
                self.game.close_online();
                self.online.send(&mut self.game);
                self.persist(0.0, true);
                self.platform.exiting();
                keep_replays(self.replay_dir.as_deref(), self.game.end_replays());
                self.drop_gl();
                self.quit = true;
            }
            _ => {}
        }
    }

    fn read_input(&mut self) {
        for (phase, id, x, y) in second(|s| std::mem::take(&mut s.touches)) {
            match phase {
                0 => self.bottom_fingers.down(id, [x, y]),
                1 => self.bottom_fingers.moved(id, [x, y]),
                _ => self.bottom_fingers.up(id),
            }
        }
        let android = self.android.clone();
        let Ok(mut events) = android.input_events_iter() else {
            return;
        };
        while events.next(|e| self.input(e)) {}
    }

    fn input(&mut self, event: &InputEvent) -> InputStatus {
        match event {
            InputEvent::KeyEvent(k) => {
                let Some(b) = pad_button(k.key_code()) else {
                    if k.action() == KeyAction::Down && k.repeat_count() == 0 {
                        log!("key: {:?}", k.key_code());
                    }
                    return InputStatus::Unhandled;
                };
                let pad = pad_state(&mut self.pads, &self.android, k.device_id());
                match k.action() {
                    KeyAction::Down => {
                        pad.used = true;
                        pad.keys |= b;
                        pad.struck |= b;
                    }
                    KeyAction::Up => pad.keys.set(b, false),
                    _ => {}
                }
                InputStatus::Handled
            }
            InputEvent::MotionEvent(m) if u32::from(m.source()) & JOYSTICK != 0 => {
                let p = m.pointer_at_index(0);
                let pad = pad_state(&mut self.pads, &self.android, m.device_id());
                pad.stick = [p.axis_value(Axis::X), p.axis_value(Axis::Y)]
                    .map(|v| if v.abs() < STICK_DEAD { 0.0 } else { v });
                pad.hat = [p.axis_value(Axis::HatX), p.axis_value(Axis::HatY)];
                let z = p.axis_value(Axis::Z);
                pad.look = if z.abs() < STICK_DEAD { 0.0 } else { z };
                if pad.stick != [0.0; 2] || pad.look != 0.0 || pad.hat.iter().any(|v| v.abs() > 0.5)
                {
                    pad.used = true;
                }
                InputStatus::Handled
            }
            InputEvent::MotionEvent(m) => {
                self.touch(m);
                InputStatus::Handled
            }
            _ => InputStatus::Unhandled,
        }
    }

    fn touch(&mut self, m: &MotionEvent) {
        match m.action() {
            MotionAction::Down | MotionAction::PointerDown => {
                let p = m.pointer_at_index(m.pointer_index());
                self.fingers.down(p.pointer_id(), [p.x(), p.y()]);
            }
            MotionAction::Move => {
                for p in m.pointers() {
                    self.fingers.moved(p.pointer_id(), [p.x(), p.y()]);
                }
            }
            MotionAction::Up | MotionAction::PointerUp => self
                .fingers
                .up(m.pointer_at_index(m.pointer_index()).pointer_id()),
            MotionAction::Cancel => {
                for p in m.pointers() {
                    self.fingers.up(p.pointer_id());
                }
            }
            _ => {}
        }
    }

    /// Takes up a second screen Java handed over, or lets one go.
    fn follow_second(&mut self) {
        if second(|s| s.dropping) {
            if let Some(g) = &mut self.gl {
                g.bottom = None;
            }
            self.bottom_fingers = Fingers::default();
            second(|s| {
                s.in_use = false;
                s.dropping = false;
            });
            DROPPED.notify_all();
            log!("second screen: gone");
        }
        let Some(g) = &mut self.gl else { return };
        let Some(window) = second(|s| {
            if std::mem::take(&mut s.fresh) {
                let w = s.window.clone();
                s.in_use = w.is_some();
                w
            } else {
                None
            }
        }) else {
            return;
        };
        g.bottom = None;
        let (Some(display), Some(config)) = (&self.display, &self.config) else {
            second(|s| {
                s.in_use = false;
                s.dropping = false;
            });
            DROPPED.notify_all();
            return;
        };
        let raw = RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(window.ptr().cast()));
        let made = size(&window).and_then(|[w, h]| {
            let attrs = SurfaceAttributesBuilder::<WindowSurface>::new().build(raw, w, h);
            unsafe { display.create_window_surface(config, &attrs) }.map_err(text)
        });
        match made {
            Ok(surface) => {
                log!("second screen: {}x{}", window.width(), window.height());
                // Vsync on the main screen paces the loop; waiting on both would halve the frame rate.
                surface
                    .set_swap_interval(&g.context, SwapInterval::DontWait)
                    .ok();
                g.bottom = Some(Bottom { surface, window });
            }
            Err(e) => {
                second(|s| {
                    s.in_use = false;
                    s.dropping = false;
                });
                DROPPED.notify_all();
                log!("second screen: {e}");
            }
        }
    }

    fn persist(&mut self, dt: f32, now: bool) {
        let save = self.game.save();
        if *save == self.written {
            self.unsaved = 0.0;
            return;
        }
        self.unsaved += dt;
        if (now || self.unsaved >= SETTLE)
            && let Some(path) = &self.save_path
        {
            let tmp = path.with_extension("tmp");
            match std::fs::write(&tmp, save.to_text()).and_then(|()| std::fs::rename(&tmp, path)) {
                Ok(()) => self.written = save.clone(),
                Err(e) => log!("save: {}: {e}", path.display()),
            }
            self.unsaved = 0.0;
        }
    }

    /// With no window, an online night goes on as with a handheld's lid shut: the room's traffic keeps moving, and
    /// this device sends no input.
    fn away(&mut self) {
        let now = Instant::now();
        let frame = now.duration_since(self.last);
        self.last = now;
        if self.game.net_traffic().is_none() {
            return;
        }
        let input = self.tracker.frame(RawInput {
            lid_closed: true,
            ..Default::default()
        });
        self.online
            .pump(&mut self.game, frame.as_secs_f32().min(0.05));
        for input in self.ticker.frame(frame, input) {
            self.game.update(&input, crate::clock::STEP);
        }
        self.online.send(&mut self.game);
    }

    fn tick(&mut self) {
        let Some(g) = &mut self.gl else {
            return self.away();
        };
        let now = Instant::now();
        let fps = self.game.frame_cap().fps();
        self.pacer.frame(now, fps);
        if g.hinted != Some(fps) {
            g.hinted = Some(fps);
            hint_frame_rate(&g.window, fps);
        }
        let frame = now.duration_since(self.last);
        let frame_ms = frame.as_secs_f32() * 1000.0;
        let dt = (frame_ms / 1000.0).min(0.05);
        self.last = now;
        let Ok([w, h]) = size(&g.window) else { return };
        if g.surface.width() != Some(w.get()) || g.surface.height() != Some(h.get()) {
            g.surface.resize(&g.context, w, h);
        }
        let pads: Vec<Pad> = self.pads.iter_mut().map(PadState::take).collect();
        if self.listed.elapsed() >= PAD_LIST {
            self.listed = Instant::now();
            if let Some(ids) = attached_pads(&self.android) {
                self.pads
                    .retain(|p| ids.contains(&p.id) || p.keys != Buttons::NONE);
            }
        }
        // As on the desktop, split-screen is for one screen; two screens seat one player.
        let splits = g.bottom.is_none();
        self.seats.update(&pads, splits && self.game.at_title());
        self.seats.name_buttons(&pads, &mut self.game);
        self.game.set_players(self.seats.players());
        let seated = self.seats.inputs(&pads);
        let others = crate::seated_others(&seated, &mut self.trackers);
        let (held, stick, look) = seated[0];
        let touches = match &g.bottom {
            // Two screens: only the second takes touches, as the bottom screen's, through its letterbox.
            Some(b) => {
                let (bw, bh) = (
                    b.window.width().max(1) as u32,
                    b.window.height().max(1) as u32,
                );
                let [x, y, fw, fh] = fit(bw, bh);
                let top = bh as i32 - y - fh;
                self.fingers.frame(|p| p);
                self.bottom_fingers.frame(|[nx, ny]| {
                    [
                        (nx * bw as f32 - x as f32) / fw as f32 * SCREEN_W,
                        (ny * bh as f32 - top as f32) / fh as f32 * SCREEN_H,
                    ]
                })
            }
            None => self.fingers.frame(|p| p),
        };
        let raw = RawInput {
            held,
            stick,
            look,
            touch: touches.iter().flatten().next().copied(),
            touches,
            ..Default::default()
        };
        let input = self.tracker.frame(raw);
        if let Some(name) = CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).take() {
            self.game.set_folder(&name);
        }
        self.game.set_system(self.stats.frame(frame_ms));
        self.game.set_phone(
            g.bottom
                .is_none()
                .then_some([w.get() as f32, h.get() as f32]),
        );
        self.online.pump(&mut self.game, dt);
        for inputs in self
            .ticker
            .frame_all(frame, std::iter::once(input).chain(others).collect())
        {
            self.game.update_all(&inputs, crate::clock::STEP);
        }
        self.online.send(&mut self.game);
        crate::platform::serve(&mut self.game, &mut self.platform, dt);
        keep_replays(self.replay_dir.as_deref(), self.game.take_replays());
        if self.game.take_replays_request() {
            let saved = self
                .replay_dir
                .as_deref()
                .map(crate::replays::saved)
                .unwrap_or_default();
            self.game.set_saved_replays(saved);
        }
        if self.game.take_folder_request() {
            pick_folder(&self.android);
        }
        let sounds = self.game.take_sounds();
        if let Some(audio) = &self.audio {
            let outputs = self.game.outputs();
            audio.follow_data();
            audio.set_volumes(outputs.music, outputs.effects);
            audio.set_dread(outputs.dread);
            audio.set_dawn(outputs.dawn);
            audio.set_beds(outputs.screens_on[0]);
            sounds.into_iter().for_each(|s| audio.play(s));
        }
        let rumble = self.game.outputs().rumble;
        if rumble != self.rumbling {
            self.rumbling = rumble;
            // Longer than any pulse the game asks for; stopVibrate cuts it off when the game's rumble ends.
            vibrate(&self.android, rumble.then_some(2000));
        }
        let views = crate::lay_out_views(&mut self.game, splits, [w.get(), h.get()]);
        let frame = self.game.draw_at(self.ticker.alpha());
        let capture = self.game.take_screenshot();
        let mut shots = Vec::new();
        let black = Canvas {
            clear: [0.0, 0.0, 0.0, 1.0],
            ..Default::default()
        };
        if let Some(b) = &g.bottom {
            let (bw, bh) = (
                b.window.width().max(1) as u32,
                b.window.height().max(1) as u32,
            );
            if b.surface.width() != Some(bw) || b.surface.height() != Some(bh) {
                b.surface.resize(
                    &g.context,
                    NonZeroU32::new(bw).unwrap_or(NonZeroU32::MIN),
                    NonZeroU32::new(bh).unwrap_or(NonZeroU32::MIN),
                );
            }
            if g.context.make_current(&b.surface).is_ok() {
                g.renderer.draw(&g.gl, &black, [0, 0, bw as i32, bh as i32]);
                g.renderer.draw(&g.gl, &frame.bottom, fit(bw, bh));
                if capture.is_some() {
                    shots.push(shot::read_back(&g.gl, bw, bh));
                }
                if let Err(e) = b.surface.swap_buffers(&g.context) {
                    log!("swap bottom: {e}");
                }
            }
            if let Err(e) = g.context.make_current(&g.surface) {
                log!("gl: {e}");
            }
            g.renderer
                .draw(&g.gl, &black, [0, 0, w.get() as i32, h.get() as i32]);
            g.renderer.draw(&g.gl, &frame.top, fit(w.get(), h.get()));
            if capture.is_some() {
                let [x, y, fw, fh] = fit(w.get(), h.get());
                let top = Shot {
                    top: [x, h.get() as i32 - y - fh, fw, fh].map(|v| v.max(0) as u32),
                    ..shot::read_back(&g.gl, w.get(), h.get())
                };
                // The photo is the top screen's picture, the first of the two stacked.
                shots.insert(0, top);
            }
        } else if views > 1 {
            crate::draw_split(
                &mut g.renderer,
                &g.gl,
                &crate::frame_views(&frame, views),
                [w.get() as i32, h.get() as i32],
            );
            if capture.is_some() {
                let mine = last_harvest_render::split::split(views, [w.get(), h.get()])
                    .get(self.game.menu_view())
                    .copied();
                shots.push(Shot {
                    top: mine.unwrap_or([0, 0, w.get(), h.get()]),
                    ..shot::read_back(&g.gl, w.get(), h.get())
                });
            }
        } else if let Some(phone) = &frame.phone {
            crate::draw_phone(
                &mut g.renderer,
                &g.gl,
                &frame,
                phone,
                [w.get() as i32, h.get() as i32],
            );
            if capture.is_some() {
                let pic = phone.top.map(|r| r.map(|v| v.round().max(0.0) as u32));
                shots.push(Shot {
                    top: pic.unwrap_or([0, 0, w.get(), h.get()]),
                    ..shot::read_back(&g.gl, w.get(), h.get())
                });
            }
        }
        if let Some(capture) = capture {
            let img = if shots.len() > 1 {
                let top = shots[0].top;
                Shot {
                    top,
                    ..shot::stack(shots)
                }
            } else {
                shots.pop().unwrap_or(Shot {
                    width: 0,
                    height: 0,
                    rgba: Vec::new(),
                    top: [0; 4],
                })
            };
            if img.width > 0 {
                save_shot(&self.android, capture, img);
            }
        }
        if let Err(e) = g.surface.swap_buffers(&g.context) {
            log!("swap: {e}");
        }
        self.persist(dt, false);
    }
}

/// Points the game at its mods, cards, props and maps: a copy of the game folder's, which `MainActivity` makes before
/// the game loads them, else `Android/data/<app>/files/data` until the player chooses a game folder.
fn data_folders(android: &AndroidApp) {
    let copied = android
        .internal_data_path()
        .map(|d| d.join("folder"))
        .filter(|copy| {
            let copy = copy.to_string_lossy().into_owned();
            let done = activity(android, "copyFolder", |env, a| {
                let dest = env.new_string(&copy)?;
                env.call_method(
                    a,
                    jni::jni_str!("copyFolder"),
                    jni::jni_sig!("(Ljava/lang/String;)Z"),
                    &[jni::JValue::Object(&dest)],
                )?
                .z()
            });
            done.inspect_err(|e| log!("{e}")).unwrap_or(false)
        });
    let Some(data) = copied
        .clone()
        .or_else(|| android.external_data_path().map(|d| d.join("data")))
    else {
        return;
    };
    for (var, dir) in [
        ("LAST_HARVEST_MODS", "mods"),
        ("LAST_HARVEST_ENEMIES", "enemies"),
        ("LAST_HARVEST_PLAYERS", "players"),
        ("LAST_HARVEST_PROPS", "props"),
        ("LAST_HARVEST_MAPS", "maps"),
    ] {
        let path = data.join(dir);
        if let Err(e) = std::fs::create_dir_all(&path) {
            log!("data: {}: {e}", path.display());
        }
        // Set before any other thread starts, on the only thread reading the environment.
        unsafe { std::env::set_var(var, &path) };
    }
    if copied.is_some() {
        log!(
            "data: mods and cards from the game folder {}",
            folder_name(android)
        );
        return;
    }
    let readme = data.join("README.txt");
    if !readme.exists() {
        let _ = std::fs::write(&readme, include_str!("../../../assets/data-README.txt"));
    }
    log!("data: mods and cards in {}", data.display());
}

/// Installs the game's data once per process and keeps its sound files for later starts: Android often destroys
/// and recreates `MainActivity` inside a live process, where `data::install` has already run and refuses a second
/// install. Returns `Ok(None)` if the activity is destroyed while fetching the release pack.
fn load_data(android: &AndroidApp) -> Result<Option<&'static samples::Files>, String> {
    static LOCK: Mutex<()> = Mutex::new(());
    static SOUNDS: OnceLock<samples::Files> = OnceLock::new();
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sounds) = SOUNDS.get() {
        return Ok(Some(sounds));
    }
    data_folders(android);
    let bundled = android
        .asset_manager()
        .open(c"game_data.pak")
        .map(|mut a| a.buffer().map(|b| Some(b.to_vec())).map_err(text));
    let pack = match bundled.unwrap_or_else(|| {
        if cfg!(feature = "store") {
            Err("the APK carries no game_data.pak".to_string())
        } else {
            release_pack(android)
        }
    }) {
        Ok(Some(bytes)) => Pak::read(Cursor::new(bytes)).inspect_err(|_| {
            if let Some(path) = pack_path(android) {
                let _ = std::fs::remove_file(path);
            }
        }),
        Ok(None) => return Ok(None),
        Err(e) => Err(e),
    };
    let off = android
        .internal_data_path()
        .and_then(|d| std::fs::read_to_string(d.join("save.txt")).ok())
        .map(|t| last_harvest_game::mods_off_in(&t))
        .unwrap_or_default();
    let sounds = match pack {
        Ok(pack) => pak::install_without(Some(pack), None, &off)?,
        Err(e) => {
            log!("data: {e}");
            WITHOUT_DATA.store(true, Ordering::SeqCst);
            pak::install_without(
                None,
                Some(if cfg!(feature = "store") {
                    format!("Reinstall the game: its data is missing ({e}).")
                } else {
                    format!(
                        "Connect to the internet and start the game again to download its data ({e})."
                    )
                }),
                &off,
            )?
        }
    };
    Ok(Some(SOUNDS.get_or_init(|| sounds)))
}

/// The device's language. `ndk`'s own `language()` panics on a three-letter one.
fn language(android: &AndroidApp) -> Option<String> {
    unsafe extern "C" {
        fn AConfiguration_getLanguage(
            config: *mut std::ffi::c_void,
            language: *mut std::ffi::c_char,
        );
    }
    let config = android.config().copy();
    let mut bytes = [0u8; 2];
    // SAFETY: `config` is a live configuration of our own, and the call writes two bytes.
    unsafe { AConfiguration_getLanguage(config.ptr().as_ptr().cast(), bytes.as_mut_ptr().cast()) };
    crate::android_language(bytes)
}

fn run(android: AndroidApp) -> Result<(), String> {
    let Some(sounds) = load_data(&android)? else {
        return Ok(());
    };
    CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).take();
    second(|s| s.touches.clear());
    if let Some(dir) = android.internal_data_path() {
        crate::metrics::install_crash_hook(dir);
    }
    let save_path = android.internal_data_path().map(|d| d.join("save.txt"));
    let saved = save_path
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| Save::parse(&t))
        .unwrap_or_default();
    if let Some(language) = language(&android) {
        last_harvest_game::set_device_language(&language);
    }
    let mut game = Game::new(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.as_nanos() as u64),
    );
    game.load(saved.clone());
    game.record_replays(crate::replays::info());
    game.set_backlights(false);
    game.set_frame_caps(true);
    game.set_captures(true);
    game.set_buttons_by_name(true);
    game.set_folder(&folder_name(&android));
    crate::online::set_up(&mut game);
    let mut app = App {
        android: android.clone(),
        game,
        platform: crate::platform::Hooks::new(
            crate::platform::backend(),
            android.internal_data_path(),
        ),
        tracker: InputTracker::default(),
        ticker: crate::clock::Ticker::default(),
        pacer: crate::clock::Pacer::default(),
        gl: None,
        config: None,
        display: None,
        sounds,
        audio: None,
        fingers: Fingers::default(),
        bottom_fingers: Fingers::default(),
        rumbling: false,
        pads: Vec::new(),
        seats: Seats::default(),
        trackers: Vec::new(),
        listed: Instant::now(),
        last: Instant::now(),
        save_path,
        replay_dir: android.internal_data_path().map(|d| d.join("replays")),
        written: saved,
        unsaved: 0.0,
        stats: Stats::new(),
        online: Default::default(),
        quit: false,
    };
    if android.native_window().is_some() {
        if let Err(e) = app.start_gl() {
            log!("gl: {e}");
        }
        app.audio = audio::Audio::open(app.sounds)
            .inspect_err(|e| log!("audio disabled: {e}"))
            .ok();
    }
    while !app.quit {
        // With a window, vsync in swap_buffers and the frame cap pace the loop; without one, wait for Android to give it back.
        let timeout = if app.gl.is_some() {
            Some(app.pacer.wait(Instant::now()))
        } else {
            app.game.net_traffic().map(|_| AWAY_POLL)
        };
        android.poll_events(timeout, |event| app.event(event));
        if app.quit {
            break;
        }
        app.read_input();
        app.follow_second();
        if app.gl.is_some() && !app.pacer.wait(Instant::now()).is_zero() {
            continue;
        }
        app.tick();
    }
    if WITHOUT_DATA.load(Ordering::SeqCst) {
        // Only a new process can install the pack, so the next start must not reuse this one.
        std::process::exit(0);
    }
    Ok(())
}

#[unsafe(no_mangle)]
fn android_main(android: AndroidApp) {
    if let Err(e) = run(android) {
        log!("last-harvest: {e}");
    }
}
