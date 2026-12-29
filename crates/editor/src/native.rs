//! The editor in a window.

use std::error::Error;
use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use glutin::config::{ConfigTemplateBuilder, GlConfig};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, GlProfile, NotCurrentGlContext, PossiblyCurrentContext,
    Version,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use last_harvest_render::{Profile, Renderer};
use raw_window_handle::HasWindowHandle;
use sprite_editor::editor::Key;
#[cfg(not(feature = "modding"))]
use sprite_editor::store::FsStore;
use sprite_editor::studio::Studio;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key as WKey, ModifiersState, NamedKey};
use winit::window::{Window, WindowId};

use crate::remote::{self, Call, Reply};
use crate::sound_io::SoundIo;

/// The window's size where the screen has room for it.
const WINDOW: [f32; 2] = [1500.0, 750.0 + BAR];
/// How often a window out of sight ticks, as no screen paces it.
const TICK: Duration = Duration::from_millis(16);
pub const NO_GAME: &str = "A hidden editor starts no game";

/// Builds the game beside this editor, so it packs the sprites as saved, then opens it on its weapon range trying
/// `setup`; the build runs off the editor's thread and a failed one falls back to the last build.
#[cfg(not(feature = "modding"))]
fn try_in_game(setup: &str) -> Result<(), String> {
    let game = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("last-harvest");
    let file = std::env::temp_dir().join(format!("last-harvest-range-{}.txt", std::process::id()));
    std::fs::write(&file, setup).map_err(|e| format!("{}: {e}", file.display()))?;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::thread::spawn(move || {
        let mut build = std::process::Command::new("cargo");
        build
            .current_dir(&root)
            .args(["build", "-p", "last-harvest"]);
        if !cfg!(debug_assertions) {
            build.arg("--release");
        }
        match build.status() {
            Ok(s) if s.success() => {}
            other => {
                eprintln!("Try it: building the game failed ({other:?}); trying the last build")
            }
        }
        if !game.exists() {
            return eprintln!(
                "Try it: no game at {}: cargo build -p last-harvest",
                game.display()
            );
        }
        if let Err(e) = std::process::Command::new(&game)
            .env("LAST_HARVEST_START", "range")
            .env("LAST_HARVEST_RANGE", &file)
            .spawn()
        {
            eprintln!("Try it: {}: {e}", game.display());
        }
    });
    Ok(())
}

/// Opens the game beside this editor on its weapon range trying `setup`.
#[cfg(feature = "modding")]
fn try_in_game(setup: &str) -> Result<(), String> {
    let game = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name(format!("last-harvest{}", std::env::consts::EXE_SUFFIX));
    if !game.exists() {
        return Err("The game isn't beside the editor, so there's no range to try it on".into());
    }
    let file = std::env::temp_dir().join(format!("last-harvest-range-{}.txt", std::process::id()));
    std::fs::write(&file, setup).map_err(|e| format!("{}: {e}", file.display()))?;
    std::process::Command::new(&game)
        .env("LAST_HARVEST_START", "range")
        .env("LAST_HARVEST_RANGE", &file)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", game.display()))
}

struct Gl {
    window: Window,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
    gl: glow::Context,
    renderer: Renderer,
}

/// The toolbar's height above the panes.
#[cfg(feature = "modding")]
const BAR: f32 = crate::desk::HEIGHT;
#[cfg(not(feature = "modding"))]
const BAR: f32 = 0.0;

struct App {
    gl: Option<Gl>,
    studio: Studio,
    cursor: [f32; 2],
    modifiers: ModifiersState,
    last: Instant,
    frames: u32,
    i_held: bool,
    /// Saves the window as a PNG at the end of the next frame.
    shot: Option<std::path::PathBuf>,
    /// The window's inner size in logical points.
    size: [f32; 2],
    remote: Option<std::sync::mpsc::Receiver<Call>>,
    next: Instant,
    /// Remote requests for a picture of the window, answered at the end of the next frame.
    shots: Vec<std::sync::mpsc::Sender<Reply>>,
    sound: SoundIo,
    #[cfg(feature = "modding")]
    desk: crate::desk::Desk,
    #[cfg(feature = "modding")]
    pads: crate::hand::Pads,
    #[cfg(feature = "modding")]
    hand: crate::hand::Hand,
    #[cfg(feature = "modding")]
    keyboard: crate::keyboard::Keyboard,
}

impl App {
    fn new() -> Result<Self, String> {
        #[cfg(not(feature = "modding"))]
        let store = FsStore::default();
        #[cfg(not(feature = "modding"))]
        eprintln!("sprites: {}", store.dir.display());
        #[cfg(feature = "modding")]
        let (mut desk, store, note) = crate::desk::open(unseen())?;
        let door = std::env::var("SPRITE_EDITOR_REMOTE").ok().map(|p| {
            let rx = p
                .parse()
                .map_err(|e| format!("SPRITE_EDITOR_REMOTE: {e}"))
                .and_then(remote::listen)?;
            eprintln!("remote: http://127.0.0.1:{p}");
            Ok(rx)
        });
        let remote = way_in(door, hidden())?;
        let open = std::env::var("SPRITE_EDITOR_OPEN").unwrap_or_default();
        #[cfg_attr(not(feature = "modding"), expect(unused_mut))]
        let mut studio = Studio::new(Box::new(store), &open);
        #[cfg(feature = "modding")]
        {
            studio.editor.set_modding();
            desk.start(&studio.editor);
            if let Some(note) = note {
                studio.editor.say(note);
            }
        }
        Ok(Self {
            gl: None,
            studio,
            cursor: [0.0; 2],
            modifiers: ModifiersState::empty(),
            last: Instant::now(),
            frames: 0,
            i_held: false,
            shot: None,
            size: WINDOW,
            remote,
            next: Instant::now(),
            shots: Vec::new(),
            sound: SoundIo::new(unseen()),
            #[cfg(feature = "modding")]
            desk,
            #[cfg(feature = "modding")]
            pads: crate::hand::Pads::open(),
            #[cfg(feature = "modding")]
            hand: Default::default(),
            #[cfg(feature = "modding")]
            keyboard: Default::default(),
        })
    }

    /// The space the panes have, under the toolbar.
    fn room(&self) -> [f32; 2] {
        [self.size[0], (self.size[1] - BAR).max(1.0)]
    }

    fn in_room(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [x, y - BAR]
    }

    fn frame(&mut self) {
        let dt = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        #[cfg(feature = "modding")]
        self.play_pad(dt);
        let room = self.room();
        let Some(g) = &mut self.gl else { return };
        for call in self.remote.iter().flat_map(|rx| rx.try_iter()) {
            if call.method == "GET" && call.path == "/shot.png" {
                self.shots.push(call.reply);
            } else if call.method == "POST" && call.path.starts_with("/view") {
                let arg = |k: &str| {
                    call.path
                        .split_once('?')
                        .into_iter()
                        .flat_map(|(_, q)| q.split('&'))
                        .find_map(|p| p.strip_prefix(k)?.strip_prefix('=')?.parse::<f32>().ok())
                };
                self.studio
                    .turn_view(arg("yaw").unwrap_or(0.0), arg("closer").unwrap_or(0.0));
                self.studio
                    .step(["right", "down"].map(|k| arg(k).unwrap_or(0.0)));
                if let Some(minutes) = arg("night") {
                    self.studio.set_night(minutes);
                }
                let _ =
                    call.reply
                        .send((200, "text/plain; charset=utf-8", b"turned".to_vec(), None));
            } else {
                let editor = &mut self.studio.editor;
                #[cfg(feature = "modding")]
                let reply = self
                    .desk
                    .remote(editor, &call.method, &call.path, &call.body);
                #[cfg(not(feature = "modding"))]
                let reply = editor.remote(&call.method, &call.path, &call.body);
                let _ = call.reply.send(reply);
            }
        }
        self.sound.frame(&mut self.studio.editor);
        #[cfg(feature = "modding")]
        self.desk.frame(&mut self.studio.editor);
        if let Some(pixels) = self.studio.tick(dt) {
            g.renderer.set_art(&g.gl, pixels);
        }
        if let Some(setup) = self.studio.editor.tried.take() {
            let tried = if unseen() {
                Err(NO_GAME.into())
            } else {
                try_in_game(&setup)
            };
            if let Err(e) = tried {
                self.studio.editor.say(e);
            }
        }
        g.window.set_title(&self.studio.editor.title());
        let s = g.window.scale_factor() as f32;
        let px = |v: f32| (v * s).round() as i32;
        let blank = last_harvest_game::Canvas {
            clear: [0.1, 0.1, 0.12, 1.0],
            ..Default::default()
        };
        let whole = [0, 0, px(self.size[0]), px(self.size[1])];
        g.renderer.draw(&g.gl, &blank, whole);
        for (canvas, [x, y, w, h]) in self.studio.canvases().iter().zip(Studio::panes(room)) {
            g.renderer
                .draw(&g.gl, canvas, [px(x), px(room[1] - y - h), px(w), px(h)]);
        }
        #[cfg(feature = "modding")]
        g.renderer.draw(
            &g.gl,
            &self.desk.canvas(self.size[0]),
            [0, px(room[1]), px(self.size[0]), px(BAR)],
        );
        #[cfg(feature = "modding")]
        if self.hand.active || self.desk.files().is_some() {
            let mut over = last_harvest_game::Canvas {
                clear: [0.0; 4],
                size: Some(self.size),
                ..Default::default()
            };
            if let Some(typed) = self.desk.text(&self.studio.editor) {
                let cursor = self.desk.cursor(&self.studio.editor);
                self.keyboard.draw(&mut over, self.size, typed, cursor);
            }
            if let Some(files) = self.desk.files() {
                files.draw(&mut over, self.size);
            }
            self.hand.draw(&mut over);
            g.renderer.draw(&g.gl, &over, whole);
        }
        self.frames += 1;
        // SPRITE_EDITOR_SHOT saves the window once the previews have settled, then quits: for checking the editor from scripts.
        let scripted = std::env::var_os("SPRITE_EDITOR_SHOT").filter(|_| self.frames == 40);
        if let Some(path) = self.shot.take().or(scripted.clone().map(Into::into)) {
            let size = g.window.inner_size();
            match save_shot(&g.gl, size.width, size.height, &path) {
                Ok(()) => eprintln!("saved {}", path.display()),
                Err(e) => eprintln!("shot failed: {e}"),
            }
            if scripted.is_some() {
                std::process::exit(0);
            }
        }
        if !self.shots.is_empty() {
            let size = g.window.inner_size();
            let reply = shot_png(&g.gl, size.width, size.height).map_or_else(
                |e| {
                    (
                        500,
                        "text/plain; charset=utf-8",
                        e.to_string().into_bytes(),
                        None,
                    )
                },
                |png| (200, "image/png", png, None),
            );
            for to in self.shots.drain(..) {
                let _ = to.send(reply.clone());
            }
        }
        if let Err(e) = g.surface.swap_buffers(&g.context) {
            eprintln!("swap: {e}");
        }
    }

    fn point_at(&mut self, now: [f32; 2]) {
        let (pane, p) = self.studio.locate_move(self.room(), self.in_room(now));
        let (_, before) = self
            .studio
            .locate_move(self.room(), self.in_room(self.cursor));
        self.cursor = now;
        self.studio.motion(pane, p, p[0] - before[0]);
    }

    fn point_down(&mut self, right: bool, shift: bool) {
        #[cfg(feature = "modding")]
        {
            self.desk.stay();
            if self.desk.files().is_some() {
                self.desk
                    .press_files(&mut self.studio.editor, self.size, self.cursor);
                return;
            }
            if self.cursor[1] < BAR {
                if !right {
                    self.desk.press(
                        &mut self.studio.editor,
                        self.size[0],
                        self.cursor[0],
                        self.hand.active,
                    );
                }
                return;
            }
            self.desk.stop_typing(&mut self.studio.editor);
        }
        let (pane, p) = Studio::locate(self.room(), self.in_room(self.cursor));
        self.studio.press(pane, p, right, shift);
    }

    fn scroll(&mut self, dy: f32) {
        #[cfg(feature = "modding")]
        if let Some(files) = self.desk.files() {
            return files.scroll(self.size, dy);
        }
        let (pane, p) = Studio::locate(self.room(), self.in_room(self.cursor));
        self.studio.wheel(pane, p, dy);
    }

    /// Hides the pad's pointer and brings the mouse's back.
    #[cfg(feature = "modding")]
    fn mouse_takes_over(&mut self, at: [f32; 2]) {
        if self.hand.active
            && let Some(g) = &self.gl
        {
            g.window.set_cursor_visible(true);
        }
        self.hand.yield_to(at);
    }

    #[cfg(feature = "modding")]
    fn play_pad(&mut self, dt: f32) {
        use crate::hand::Does;
        let was = self.hand.active;
        // Pads report to every window: the game's play must not draw here.
        let ours = self.gl.as_ref().is_some_and(|g| g.window.has_focus());
        let read = self.pads.read();
        let now = if ours { read } else { Default::default() };
        for does in self.hand.step(now, dt, self.size) {
            match does {
                Does::Move(at) => self.point_at(at),
                Does::Press { right } => self.pad_press(right),
                Does::Release => self.studio.release(),
                Does::Scroll(dy) => self.scroll(dy),
                Does::Pick(on) => self.studio.editor.peek(on),
                Does::Key(k) => self.give(k),
            }
        }
        if self.hand.active != was
            && let Some(g) = &self.gl
        {
            g.window.set_cursor_visible(!self.hand.active);
        }
    }

    /// A press of the pad's pointer: on the keyboard while it's up, else as a mouse's.
    #[cfg(feature = "modding")]
    fn pad_press(&mut self, right: bool) {
        use crate::keyboard::Press;
        let editor = &mut self.studio.editor;
        if let (Some(cursor), Some(typed)) = (self.desk.cursor(editor), editor.text())
            && let Some(at) = self
                .keyboard
                .cursor_at(self.size, typed, cursor, self.cursor)
        {
            return editor.set_cursor(at);
        }
        if self.desk.text(&self.studio.editor).is_some()
            && let Some(on_it) = self.keyboard.press(self.size, self.cursor)
        {
            match on_it {
                Some(Press::Char(c)) if self.typed(&c.to_string()) => {}
                Some(Press::Char(c)) => self.give(Key::Char(c.to_ascii_lowercase())),
                Some(Press::Key(k)) => self.give(k),
                Some(Press::Shift) | None => {}
            }
            return;
        }
        self.point_down(right, self.hand.shift());
    }

    /// Gives typed `text` as it is to a line that takes any letters; false when none is open.
    fn typed(&mut self, text: &str) -> bool {
        #[cfg(feature = "modding")]
        if self.desk.files().is_some() {
            return true;
        }
        #[cfg(feature = "modding")]
        if self.desk.typing() {
            self.desk.type_text(text);
            return true;
        }
        self.studio.editor.type_text(text)
    }

    fn key(&mut self, key: &WKey) {
        let cmd = self.modifiers.super_key() || self.modifiers.control_key();
        let k = match key {
            WKey::Character(s) if cmd => match s.to_lowercase().as_str() {
                "z" if self.modifiers.shift_key() => Key::Redo,
                "z" => Key::Undo,
                "y" => Key::Redo,
                "s" => Key::Save,
                "c" => Key::Copy,
                "x" => Key::Cut,
                "v" => Key::Paste,
                _ => return,
            },
            WKey::Character(s) => match s.chars().next() {
                Some(c) => Key::Char(c.to_ascii_lowercase()),
                None => return,
            },
            WKey::Named(NamedKey::Space) => Key::Char(' '),
            WKey::Named(NamedKey::Enter) => Key::Enter,
            WKey::Named(NamedKey::Escape) => Key::Escape,
            WKey::Named(NamedKey::Backspace) => Key::Backspace,
            WKey::Named(NamedKey::Delete) => Key::Delete,
            WKey::Named(NamedKey::Home) => Key::Home,
            WKey::Named(NamedKey::End) => Key::End,
            WKey::Named(NamedKey::ArrowUp) => Key::Up,
            WKey::Named(NamedKey::ArrowDown) => Key::Down,
            WKey::Named(NamedKey::ArrowLeft) => Key::Left,
            WKey::Named(NamedKey::ArrowRight) => Key::Right,
            #[cfg(not(feature = "modding"))]
            WKey::Named(NamedKey::F12) => {
                self.shot = Some(
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join(format!("../../target/editor-{}.png", self.frames)),
                );
                return;
            }
            _ => return,
        };
        self.give(k);
    }

    fn give(&mut self, k: Key) {
        let shift = self.modifiers.shift_key();
        #[cfg(feature = "modding")]
        if self.desk.files().is_some() {
            if k == Key::Escape {
                self.desk.close_files();
            }
            return;
        }
        #[cfg(feature = "modding")]
        if self.desk.typing() {
            return self.desk.type_key(&mut self.studio.editor, k);
        }
        #[cfg(feature = "modding")]
        let shift = shift || self.hand.shift();
        self.studio.editor.nudge = if shift { 8 } else { 1 };
        self.studio.editor.key(k);
    }
}

/// Puts the editor's icon in the Dock; winit can't set a window icon on macOS.
#[cfg(all(target_os = "macos", not(feature = "modding")))]
fn dock_icon() {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(icon) = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../assets/private/icons/editor-512.png"
    )) else {
        return;
    };
    let data = NSData::with_bytes(&icon);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: on the main thread, with an image AppKit decoded itself.
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.gl.is_some() {
            return;
        }
        match open(el) {
            Ok(g) => {
                self.size = logical(&g.window, g.window.inner_size());
                self.gl = Some(g);
                self.studio.editor.changed = true;
                #[cfg(all(target_os = "macos", not(feature = "modding")))]
                dock_icon();
            }
            Err(e) => {
                eprintln!("gl: {e}");
                #[cfg(feature = "modding")]
                if !scripted() {
                    crate::desk::refuse(&format!("The graphics didn't start: {e}"));
                }
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            #[cfg(feature = "modding")]
            WindowEvent::CloseRequested if !self.desk.may_close(&mut self.studio.editor) => {}
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(size) => {
                if let (Some(g), Some(w), Some(h)) = (
                    &self.gl,
                    NonZeroU32::new(size.width),
                    NonZeroU32::new(size.height),
                ) {
                    g.surface.resize(&g.context, w, h);
                    self.size = logical(&g.window, size);
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
                self.studio
                    .editor
                    .peek(self.i_held || self.modifiers.alt_key());
            }
            // I and Option hold the color picker; letting go returns to the tool.
            WindowEvent::KeyboardInput { event, .. }
                if matches!(&event.logical_key, WKey::Character(c) if c.eq_ignore_ascii_case("i"))
                    && !self.studio.editor.wants_text() =>
            {
                if !event.repeat {
                    self.i_held = event.state == ElementState::Pressed;
                    self.studio
                        .editor
                        .peek(self.i_held || self.modifiers.alt_key());
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                #[cfg(feature = "modding")]
                self.desk.stay();
                let command = self.modifiers.super_key() || self.modifiers.control_key();
                if let Some(text) = event
                    .text
                    .as_deref()
                    .filter(|t| !command && !t.is_empty() && !t.chars().any(char::is_control))
                    && self.typed(text)
                {
                    return;
                }
                self.key(&event.logical_key)
            }
            WindowEvent::CursorMoved { position, .. } => {
                let s = self.gl.as_ref().map_or(1.0, |g| g.window.scale_factor()) as f32;
                let now = [position.x as f32 / s, position.y as f32 / s];
                #[cfg(feature = "modding")]
                self.mouse_takes_over(now);
                self.point_at(now);
            }
            WindowEvent::MouseInput { state, button, .. } => match (state, button) {
                (ElementState::Pressed, MouseButton::Left | MouseButton::Right) => {
                    self.point_down(button == MouseButton::Right, self.modifiers.shift_key())
                }
                (ElementState::Pressed, _) => {}
                (ElementState::Released, _) => self.studio.release(),
            },
            WindowEvent::MouseWheel { delta, .. } => self.scroll(match delta {
                MouseScrollDelta::LineDelta(_, y) => y,
                MouseScrollDelta::PixelDelta(p) => p.y as f32 / 20.0,
            }),
            WindowEvent::RedrawRequested => self.frame(),
            #[cfg(feature = "modding")]
            WindowEvent::DroppedFile(path) => self.desk.dropped(path),
            #[cfg(not(feature = "modding"))]
            WindowEvent::DroppedFile(path) => {
                let name = path
                    .file_name()
                    .map_or(String::new(), |n| n.to_string_lossy().into_owned());
                match std::fs::read(&path) {
                    Ok(bytes) if self.studio.editor.is_sky() => {
                        self.studio.editor.import_sky(&name, &bytes);
                    }
                    Ok(bytes) => self.studio.editor.import_sound(&name, &bytes),
                    Err(e) => self.studio.editor.say(format!("{name}: {e}")),
                }
            }
            _ => {}
        }
    }

    #[cfg(feature = "modding")]
    fn exiting(&mut self, _el: &ActiveEventLoop) {
        self.desk.stop_playing();
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if unseen() {
            let now = Instant::now();
            if now >= self.next {
                self.next = now + TICK;
                self.frame();
            }
            el.set_control_flow(ControlFlow::WaitUntil(self.next));
        } else if let Some(g) = &self.gl {
            g.window.request_redraw();
        }
    }
}

/// Whether the window only draws a picture for a script, then quits.
fn scripted() -> bool {
    std::env::var_os("SPRITE_EDITOR_SHOT").is_some()
}

/// Whether only the remote door shows the editor, until it is stopped.
fn hidden() -> bool {
    std::env::var("SPRITE_EDITOR_HIDDEN").is_ok_and(|v| asks_to_hide(&v))
}

fn asks_to_hide(v: &str) -> bool {
    !matches!(v, "" | "0")
}

/// Whether the window stays out of sight, silent and without focus.
fn unseen() -> bool {
    scripted() || hidden()
}

/// The remote door, if it opened; a hidden editor without one could only be killed, so it doesn't start.
fn way_in<T>(door: Option<Result<T, String>>, hidden: bool) -> Result<Option<T>, String> {
    match door {
        Some(Ok(rx)) => Ok(Some(rx)),
        Some(Err(e)) if hidden => Err(e),
        Some(Err(e)) => {
            eprintln!("{e}");
            Ok(None)
        }
        None if hidden => Err("SPRITE_EDITOR_HIDDEN needs a port in SPRITE_EDITOR_REMOTE".into()),
        None => Ok(None),
    }
}

/// Keeps macOS from slowing a program without a window on screen.
#[cfg(target_os = "macos")]
fn stay_awake() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
    let why = NSString::from_str("Answering the remote door");
    let held = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
        &why,
    );
    std::mem::forget(held);
}

fn logical(window: &Window, size: PhysicalSize<u32>) -> [f32; 2] {
    let size = size.to_logical::<f32>(window.scale_factor());
    [size.width, size.height]
}

/// `WINDOW`, or as much of the primary screen as keeps its shape when that's smaller.
fn fit(el: &ActiveEventLoop) -> [f32; 2] {
    let Some(m) = el
        .primary_monitor()
        .or_else(|| el.available_monitors().next())
    else {
        return WINDOW;
    };
    let screen = m.size().to_logical::<f32>(m.scale_factor());
    let w = WINDOW[0]
        .min(screen.width * 0.95)
        .min(screen.height * 0.85 * WINDOW[0] / WINDOW[1])
        .max(400.0);
    [w.floor(), (w * WINDOW[1] / WINDOW[0]).floor()]
}

fn open(el: &ActiveEventLoop) -> Result<Gl, Box<dyn Error>> {
    let [w, h] = fit(el);
    let attrs = Window::default_attributes()
        .with_title(if cfg!(feature = "modding") {
            "LastHarvest card editor"
        } else {
            "LastHarvest sprite editor"
        })
        .with_visible(!unseen())
        .with_inner_size(LogicalSize::new(w, h))
        .with_resizable(true);
    let template = ConfigTemplateBuilder::new().with_depth_size(24);
    let (window, config) = DisplayBuilder::new()
        .with_window_attributes(Some(attrs))
        .build(el, template, |configs| {
            configs
                .max_by_key(|c| (c.depth_size().min(24), c.num_samples().min(4)))
                .expect("no GL config")
        })?;
    let window = window.ok_or("no window")?;
    let context_attrs = ContextAttributesBuilder::new()
        .with_profile(GlProfile::Core)
        .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
        .build(Some(window.window_handle()?.as_raw()));
    let display = config.display();
    let not_current = unsafe { display.create_context(&config, &context_attrs)? };
    let surface_attrs = window.build_surface_attributes(Default::default())?;
    let surface = unsafe { display.create_window_surface(&config, &surface_attrs)? };
    let context = not_current.make_current(&surface)?;
    let pace = if unseen() {
        SwapInterval::DontWait
    } else {
        SwapInterval::Wait(NonZeroU32::MIN)
    };
    surface.set_swap_interval(&context, pace).ok();
    let gl = unsafe { glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s)) };
    let renderer = Renderer::new(&gl, Profile::Desktop)?;
    Ok(Gl {
        window,
        surface,
        context,
        gl,
        renderer,
    })
}

fn shot_png(gl: &glow::Context, w: u32, h: u32) -> Result<Vec<u8>, Box<dyn Error>> {
    use glow::HasContext;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    unsafe {
        gl.read_pixels(
            0,
            0,
            w as i32,
            h as i32,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelPackData::Slice(Some(&mut rgba)),
        )
    };
    let rows: Vec<u8> = rgba
        .chunks_exact((w * 4) as usize)
        .rev()
        .flatten()
        .copied()
        .collect();
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&rows)?;
    Ok(out)
}

fn save_shot(
    gl: &glow::Context,
    w: u32,
    h: u32,
    path: &std::path::Path,
) -> Result<(), Box<dyn Error>> {
    Ok(std::fs::write(path, shot_png(gl, w, h)?)?)
}

pub fn main() -> Result<(), Box<dyn Error>> {
    let mut event_loop = EventLoop::builder();
    #[cfg(target_os = "macos")]
    if unseen() {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        event_loop
            .with_activation_policy(ActivationPolicy::Prohibited)
            .with_activate_ignoring_other_apps(false);
        stay_awake();
    }
    let event_loop = event_loop.build()?;
    let mut app = match App::new() {
        Ok(app) => app,
        Err(why) => {
            #[cfg(feature = "modding")]
            if !unseen() {
                crate::desk::refuse(&why);
            }
            return Err(why.into());
        }
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_editor_starts_only_with_a_door_and_a_seen_one_starts_anyway() {
        assert!(asks_to_hide("1") && !asks_to_hide("0") && !asks_to_hide(""));
        let shut = || Some(Err::<u8, _>("port taken".to_string()));
        assert_eq!(way_in(Some(Ok(7)), true), Ok(Some(7)));
        assert_eq!(way_in(shut(), true), Err("port taken".into()));
        assert!(way_in::<u8>(None, true).is_err());
        assert_eq!(way_in(shut(), false), Ok(None));
        assert_eq!(way_in::<u8>(None, false), Ok(None));
    }
}
