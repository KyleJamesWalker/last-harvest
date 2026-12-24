use std::error::Error;
use std::num::NonZeroU32;

use glutin::config::{Config, ConfigTemplateBuilder, GlConfig};
use glutin::context::{
    ContextApi, ContextAttributesBuilder, GlProfile, NotCurrentGlContext, PossiblyCurrentContext,
    PossiblyCurrentGlContext, Version,
};
use glutin::display::{GetGlDisplay, GlDisplay};
use glutin::surface::{GlSurface, Surface, SwapInterval, WindowSurface};
use glutin_winit::{DisplayBuilder, GlWindow};
use last_harvest::log;
use last_harvest::shot::{Shot, read_back, stack};
use last_harvest_game::Frame;
use last_harvest_render::{Profile, Renderer};
use raw_window_handle::HasWindowHandle;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Fullscreen, Icon, Window, WindowAttributes, WindowId};

const MAX_SAMPLES: u8 = 4;
const PROFILE: Profile = if cfg!(target_os = "linux") {
    Profile::Gles
} else {
    Profile::Desktop
};

pub struct Screen {
    pub window: Window,
    surface: Surface<WindowSurface>,
}

impl Screen {
    fn new(window: Window, config: &Config) -> Result<Self, Box<dyn Error>> {
        let attrs = window.build_surface_attributes(Default::default())?;
        let surface = unsafe { config.display().create_window_surface(config, &attrs)? };
        Ok(Self { window, surface })
    }
}

/// One GL context shared by the windows: one per physical screen on the device, or one window that shows the game
/// as on a phone, with `bottom` left out.
pub struct Gfx {
    pub top: Screen,
    pub bottom: Option<Screen>,
    context: PossiblyCurrentContext,
    gl: glow::Context,
    renderer: Renderer,
}

impl Gfx {
    pub fn new(el: &ActiveEventLoop, two: bool) -> Result<Self, Box<dyn Error>> {
        let (top_attrs, bottom_attrs) = window_attrs(el, two);
        let mut template = ConfigTemplateBuilder::new().with_depth_size(24);
        if PROFILE == Profile::Gles {
            template = template.with_api(glutin::config::Api::GLES3);
        }
        let (top_window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(top_attrs))
            .build(el, template, |configs| {
                configs
                    .max_by_key(|c| {
                        (
                            c.depth_size().min(24),
                            c.num_samples().min(MAX_SAMPLES),
                            std::cmp::Reverse(c.num_samples()),
                        )
                    })
                    .expect("no GL config")
            })?;
        log!(
            "gl config: depth {} bits, {} samples",
            config.depth_size(),
            config.num_samples()
        );
        let top_window = top_window.ok_or("display builder made no window")?;
        let bottom_window = bottom_attrs
            .map(|a| glutin_winit::finalize_window(el, a, &config))
            .transpose()?;

        let api = match PROFILE {
            Profile::Gles => ContextApi::Gles(Some(Version::new(3, 0))),
            Profile::Desktop => ContextApi::OpenGl(Some(Version::new(3, 3))),
        };
        let context_attrs = ContextAttributesBuilder::new()
            .with_profile(GlProfile::Core)
            .with_context_api(api)
            .build(Some(top_window.window_handle()?.as_raw()));
        let display = config.display();
        let not_current = unsafe { display.create_context(&config, &context_attrs)? };

        let top = Screen::new(top_window, &config)?;
        let bottom = bottom_window.map(|w| Screen::new(w, &config)).transpose()?;
        let context = not_current.make_current(&top.surface)?;
        if let Some(bottom) = &bottom {
            context.make_current(&bottom.surface)?;
            // Vsync on one screen paces the loop; waiting on both would halve the frame rate.
            bottom
                .surface
                .set_swap_interval(&context, SwapInterval::DontWait)
                .ok();
            context.make_current(&top.surface)?;
        }
        top.surface
            .set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN))
            .ok();

        let gl =
            unsafe { glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s)) };
        let renderer = Renderer::new(&gl, PROFILE)?;
        Ok(Self {
            top,
            bottom,
            context,
            gl,
            renderer,
        })
    }

    pub fn resize(&self, id: WindowId, size: PhysicalSize<u32>) {
        let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
            return;
        };
        for screen in std::iter::once(&self.top).chain(&self.bottom) {
            if screen.window.id() == id {
                screen.surface.resize(&self.context, w, h);
            }
        }
    }

    /// Draws both screens, or in one window the frame as on a phone, or its top screen in `views` split-screen views.
    /// With `capture`, also returns what was drawn, two screens stacked top above bottom, as RGBA rows, and where
    /// the top screen is in it.
    pub fn render(
        &mut self,
        frame: &Frame,
        views: Option<usize>,
        capture: bool,
    ) -> Result<Option<Shot>, Box<dyn Error>> {
        let Self {
            top,
            bottom,
            context,
            gl,
            renderer,
        } = self;
        if let (None, Some(n)) = (&bottom, views) {
            context.make_current(&top.surface)?;
            let size = top.window.inner_size();
            last_harvest::draw_split(
                renderer,
                gl,
                &last_harvest::frame_views(frame, n),
                [size.width as i32, size.height as i32],
            );
            let shot = capture.then(|| read_back(gl, size.width, size.height));
            top.surface.swap_buffers(context)?;
            return Ok(shot);
        }
        if let (None, Some(phone)) = (&bottom, &frame.phone) {
            context.make_current(&top.surface)?;
            let size = top.window.inner_size();
            last_harvest::draw_phone(
                renderer,
                gl,
                frame,
                phone,
                [size.width as i32, size.height as i32],
            );
            let pic = phone.top.map(|r| r.map(|v| v.round().max(0.0) as u32));
            let shot = capture.then(|| Shot {
                top: pic.unwrap_or([0, 0, size.width, size.height]),
                ..read_back(gl, size.width, size.height)
            });
            top.surface.swap_buffers(context)?;
            return Ok(shot);
        }
        let mut shots = Vec::new();
        for (screen, canvas) in
            std::iter::once((&*top, &frame.top)).chain(bottom.as_ref().map(|b| (b, &frame.bottom)))
        {
            context.make_current(&screen.surface)?;
            let size = screen.window.inner_size();
            renderer.draw(gl, canvas, [0, 0, size.width as i32, size.height as i32]);
            if capture {
                shots.push(read_back(gl, size.width, size.height));
            }
            screen.surface.swap_buffers(context)?;
        }
        let top = shots.first().map_or([0; 4], |s| [0, 0, s.width, s.height]);
        Ok(capture.then(|| Shot {
            top,
            ..stack(shots)
        }))
    }
}

/// The game's icon for its windows, where the system shows one: macOS takes the app bundle's instead.
/// A GL context on a window never shown, for drawing into framebuffers of the caller's own.
pub struct Hidden {
    pub renderer: Renderer,
    pub gl: glow::Context,
    _context: PossiblyCurrentContext,
    _surface: Surface<WindowSurface>,
    _window: Window,
}

impl Hidden {
    pub fn new(el: &ActiveEventLoop) -> Result<Self, Box<dyn Error>> {
        let attrs = Window::default_attributes()
            .with_title("Last Harvest export")
            .with_visible(false)
            .with_inner_size(PhysicalSize::new(64, 64));
        let mut template = ConfigTemplateBuilder::new().with_depth_size(24);
        if PROFILE == Profile::Gles {
            template = template.with_api(glutin::config::Api::GLES3);
        }
        let (window, config) = DisplayBuilder::new()
            .with_window_attributes(Some(attrs))
            .build(el, template, |mut configs| {
                configs.next().expect("no GL config")
            })?;
        let window = window.ok_or("display builder made no window")?;
        let api = match PROFILE {
            Profile::Gles => ContextApi::Gles(Some(Version::new(3, 0))),
            Profile::Desktop => ContextApi::OpenGl(Some(Version::new(3, 3))),
        };
        let context_attrs = ContextAttributesBuilder::new()
            .with_profile(GlProfile::Core)
            .with_context_api(api)
            .build(Some(window.window_handle()?.as_raw()));
        let display = config.display();
        let not_current = unsafe { display.create_context(&config, &context_attrs)? };
        let surface = Screen::new(window, &config)?;
        let context = not_current.make_current(&surface.surface)?;
        let gl =
            unsafe { glow::Context::from_loader_function_cstr(|s| display.get_proc_address(s)) };
        let renderer = Renderer::new(&gl, PROFILE)?;
        Ok(Self {
            renderer,
            gl,
            _context: context,
            _surface: surface.surface,
            _window: surface.window,
        })
    }
}

fn icon() -> Option<Icon> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/icon.png"
    ))))
    .read_info()
    .ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgba).ok()?;
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    Icon::from_rgba(rgba, info.width, info.height)
        .inspect_err(|e| log!("icon: {e}"))
        .ok()
}

/// The top window's attributes, and the bottom's when there are `two`: full screen on each of the device's screens,
/// else small windows one above the other. One window is resizable and as wide as a phone held sideways.
fn window_attrs(el: &ActiveEventLoop, two: bool) -> (WindowAttributes, Option<WindowAttributes>) {
    let base = |title: &str| {
        Window::default_attributes()
            .with_title(title)
            .with_resizable(false)
            .with_window_icon(icon())
    };
    let monitors: Vec<_> = el.available_monitors().collect();
    for m in &monitors {
        log!(
            "monitor {:?} {:?} at {:?}",
            m.name(),
            m.size(),
            m.position()
        );
    }
    if !two {
        let attrs = Window::default_attributes()
            .with_title("Last Harvest")
            .with_window_icon(icon());
        let attrs = match window_size() {
            Some([w, h]) => attrs.with_inner_size(PhysicalSize::new(w, h)),
            // Gaming Mode won't stretch a window to fit.
            None if gaming_mode() => attrs.with_fullscreen(Some(Fullscreen::Borderless(None))),
            None => attrs.with_inner_size(LogicalSize::new(1200.0, 600.0)),
        };
        return (attrs, None);
    }
    if cfg!(target_os = "linux") && monitors.len() >= 2 {
        let swapped = std::fs::read_to_string("/sys/class/anbernic_misc/lcdswap")
            .is_ok_and(|s| s.trim() == "1");
        let top_name = std::env::var("LAST_HARVEST_TOP")
            .unwrap_or_else(|_| if swapped { "DSI-2" } else { "DSI-1" }.into());
        let top = monitors
            .iter()
            .find(|m| m.name().as_deref() == Some(&top_name))
            .unwrap_or(&monitors[0]);
        let bottom = monitors
            .iter()
            .find(|m| m.name() != top.name())
            .unwrap_or(&monitors[1]);
        log!("top={:?} bottom={:?}", top.name(), bottom.name());
        let full =
            |m: &winit::monitor::MonitorHandle| Some(Fullscreen::Borderless(Some(m.clone())));
        (
            base("last-harvest top").with_fullscreen(full(top)),
            Some(base("last-harvest bottom").with_fullscreen(full(bottom))),
        )
    } else {
        let size = LogicalSize::new(512.0, 384.0);
        (
            base("last-harvest top")
                .with_inner_size(size)
                .with_position(LogicalPosition::new(200.0, 60.0)),
            Some(
                base("last-harvest bottom")
                    .with_inner_size(size)
                    .with_position(LogicalPosition::new(200.0, 60.0 + 384.0 + 36.0)),
            ),
        )
    }
}

/// Steam's Gaming Mode, on the Steam Deck and other SteamOS handhelds.
pub fn gaming_mode() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d == "gamescope")
}

/// `LAST_HARVEST_WINDOW`, such as `720x720`: the one window's size in pixels, to try a handheld's screen.
fn window_size() -> Option<[u32; 2]> {
    let v = std::env::var("LAST_HARVEST_WINDOW").ok()?;
    let (w, h) = v.split_once('x')?;
    Some([w.parse().ok()?, h.parse().ok()?]).filter(|s| s.iter().all(|&n| n > 0))
}
