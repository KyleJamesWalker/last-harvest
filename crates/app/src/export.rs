//! `--export-replay`: a replay drawn offscreen a tick per frame at 60 fps, whatever the wall clock does, with its
//! sound rendered beside it, and encoded to MP4 by the system's `ffmpeg`.

use std::error::Error;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

use glow::HasContext;
use last_harvest::{audio, clock, log, pak, replays, samples};
use last_harvest_game::replay::{Replay, Viewer};
use last_harvest_game::{Frame, SCREEN_H, SCREEN_W};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

use super::{gfx, persist};

pub const USAGE: &str = "\
usage: last-harvest --export-replay FILE --out OUT.mp4 [options]

Draws a replay offscreen at 60 fps and encodes it, with its sound, to an MP4 through ffmpeg on the PATH (or
LAST_HARVEST_FFMPEG). It needs a display to open a hidden GL window: on a headless machine, run it under xvfb-run.

  --out FILE        the MP4 to write
  --size WxH        the video's size, both even (1920x1080, or 1024x1536 with --screens both)
  --screens S       top, the night as played; or both, the top screen over the bottom (top)
  --from SECS       start this far into the replay (0)
  --to SECS         stop this far into it (its end)
  --player N        whose view to show, from 1 (1)
  --no-audio        video only
";

const RATE: u32 = 48_000;
const SAMPLES: u8 = 4;

struct Opts {
    replay: PathBuf,
    out: PathBuf,
    size: Option<[u32; 2]>,
    both: bool,
    from: f32,
    to: Option<f32>,
    player: usize,
    audio: bool,
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        replay: PathBuf::new(),
        out: PathBuf::new(),
        size: None,
        both: false,
        from: 0.0,
        to: None,
        player: 0,
        audio: true,
    };
    let mut out = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        let secs = |v: &String| {
            v.parse::<f32>()
                .ok()
                .filter(|s| s.is_finite() && *s >= 0.0)
                .ok_or_else(|| format!("{arg}: {v} is not a number of seconds"))
        };
        match arg.as_str() {
            "--export-replay" => o.replay = value()?.into(),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--size" => {
                let v = value()?;
                let size = v
                    .split_once('x')
                    .and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))
                    .filter(|s: &[u32; 2]| {
                        s.iter().all(|&n| (16..=8192).contains(&n) && n % 2 == 0)
                    })
                    .ok_or_else(|| format!("--size: {v} is not WxH, each even and 16 to 8192"))?;
                o.size = Some(size);
            }
            "--screens" => {
                o.both = match value()?.as_str() {
                    "top" => false,
                    "both" => true,
                    v => return Err(format!("--screens: {v} is not top or both")),
                }
            }
            "--from" => o.from = secs(value()?)?,
            "--to" => o.to = Some(secs(value()?)?),
            "--player" => {
                let v = value()?;
                o.player = v
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n >= 1)
                    .ok_or_else(|| format!("--player: {v} is not a player from 1"))?
                    - 1;
            }
            "--no-audio" => o.audio = false,
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    o.out = out.ok_or("--out is needed")?;
    if o.to.is_some_and(|to| to <= o.from) {
        return Err("--to must come after --from".into());
    }
    Ok(o)
}

/// The canvas of a `w`x`h` picture: the least of its shape that holds a 1024x768 screen.
fn filling([w, h]: [f32; 2]) -> [f32; 2] {
    let k = (w / SCREEN_W).min(h / SCREEN_H);
    [w / k, h / k]
}

/// Exports the replay `args` name, or says why it can't.
pub fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    if args.len() < 2 || args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{USAGE}");
        return Ok(());
    }
    let o = parse(args).map_err(|e| format!("{e}\n\n{USAGE}"))?;
    if let Some(d) = o
        .out
        .parent()
        .filter(|d| !d.as_os_str().is_empty() && !d.is_dir())
    {
        return Err(format!("--out: {} is not a folder", d.display()).into());
    }
    let ffmpeg = ffmpeg()?;
    let sounds = pak::load_without(&persist::mods_off())?;
    let bytes = std::fs::read(&o.replay).map_err(|e| format!("{}: {e}", o.replay.display()))?;
    let r = Replay::read(&replays::unpack(&bytes)?)?;
    r.check_content()?;
    let here = last_harvest_game::data::fingerprint()
        .map_or_else(|| "built-in".to_string(), |d| format!("{d:016x}"));
    if r.info("data").is_some_and(|d| d != here) {
        eprintln!(
            "warning: recorded with other game data or mods, so it may drift from what was played"
        );
    }
    let event_loop = EventLoop::new().map_err(|e| {
        format!("no display to draw on ({e}); on a headless machine, run this under xvfb-run")
    })?;
    let mut job = Job {
        o,
        ffmpeg,
        sounds,
        replay: Some(r),
        result: None,
    };
    event_loop.run_app(&mut job)?;
    job.result
        .unwrap_or_else(|| Err("the window system never started".into()))
}

/// The ffmpeg to run, checked to start.
fn ffmpeg() -> Result<PathBuf, String> {
    let path = std::env::var_os("LAST_HARVEST_FFMPEG")
        .filter(|p| !p.is_empty())
        .map_or_else(|| "ffmpeg".into(), PathBuf::from);
    match Command::new(&path)
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        Ok(s) if s.success() => Ok(path),
        Ok(s) => Err(format!("{} -version failed: {s}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(format!(
            "exporting needs ffmpeg, and {} was not found: install it (apt install ffmpeg, brew install ffmpeg, \
             winget install ffmpeg) or set LAST_HARVEST_FFMPEG to its path",
            path.display()
        )),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

struct Job {
    o: Opts,
    ffmpeg: PathBuf,
    sounds: samples::Files,
    replay: Option<Replay>,
    result: Option<Result<(), Box<dyn Error>>>,
}

impl ApplicationHandler for Job {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if let Some(r) = self.replay.take() {
            let result = self.export(el, r);
            if result.is_err() {
                for what in ["video.mp4", "audio.f32"] {
                    std::fs::remove_file(temp(&self.o.out, what)).ok();
                }
            }
            self.result = Some(result);
            el.exit();
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

impl Job {
    fn export(&self, el: &ActiveEventLoop, r: Replay) -> Result<(), Box<dyn Error>> {
        let o = &self.o;
        let tick = |secs: f32| (secs * clock::HZ as f32).round() as u64;
        let end = o.to.map_or(r.ticks, |s| tick(s).min(r.ticks));
        let from = tick(o.from);
        if from >= end {
            return Err(format!(
                "--from is past the replay's end at {:.1} s",
                r.ticks as f32 / clock::HZ as f32
            )
            .into());
        }
        let mut viewer = Viewer::new(r);
        let player = o.player.min(viewer.players() - 1);
        let both = o.both && !viewer.one_screen();
        if o.both && !both {
            eprintln!(
                "warning: this night was played on one screen, so only the top screen is drawn"
            );
        }
        let [w, h] = o
            .size
            .unwrap_or(if both { [1024, 1536] } else { [1920, 1080] });
        let mut hidden = gfx::Hidden::new(el)?;
        let target = Target::new(&hidden.gl, [w, h])?;

        let video = if o.audio {
            temp(&o.out, "video.mp4")
        } else {
            o.out.clone()
        };
        let mut enc = Encoder::start(&self.ffmpeg, [w, h], &video)?;
        let pcm_path = temp(&o.out, "audio.f32");
        let mut sound = o
            .audio
            .then(|| -> std::io::Result<_> {
                let synth = {
                    let [music, effects] = volumes();
                    audio::Offline::new(&self.sounds, RATE as f32, music, effects)
                };
                Ok((synth, BufWriter::new(File::create(&pcm_path)?)))
            })
            .transpose()?;
        let per_tick = (RATE / clock::HZ) as usize;
        let (mut cues, mut pcm) = (Vec::new(), Vec::with_capacity(per_tick * 2));
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        let frames = end - from;
        log!("export: {frames} frames, {w}x{h}, to {}", o.out.display());
        let started = std::time::Instant::now();
        for t in 0..end {
            cues.clear();
            if !viewer.step(&mut cues) {
                break;
            }
            if let Some((synth, file)) = &mut sound {
                pcm.clear();
                synth.set_map(viewer.map_id());
                synth.render(&cues, viewer.dread(), viewer.at_dawn(), per_tick, &mut pcm);
                if t >= from {
                    let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
                    file.write_all(&bytes)?;
                }
            }
            if t < from {
                continue;
            }
            let mut f = Frame::default();
            viewer.draw(player, 1.0, &mut f, false);
            if !both {
                f.top.refit(filling([w as f32, h as f32]));
            }
            target.draw(&hidden.gl, &mut hidden.renderer, &f, both, &mut pixels);
            enc.frame(&pixels)?;
            let done = t + 1 - from;
            if done % (clock::HZ as u64 * 10) == 0 {
                eprintln!(
                    "export: {:.0} of {:.0} s, {:.1}x real time",
                    done as f32 / clock::HZ as f32,
                    frames as f32 / clock::HZ as f32,
                    done as f32 / clock::HZ as f32 / started.elapsed().as_secs_f32()
                );
            }
        }
        if let Some(d) = viewer.drift() {
            eprintln!(
                "warning: the replay drifted from its recording at {:.1} s",
                d.secs
            );
        }
        target.delete(&hidden.gl);
        enc.finish()?;
        if let Some((_, mut file)) = sound {
            file.flush()?;
            drop(file);
            let muxed = mux(&self.ffmpeg, &video, &pcm_path, &o.out);
            std::fs::remove_file(&video).ok();
            std::fs::remove_file(&pcm_path).ok();
            muxed?;
        }
        eprintln!(
            "export: wrote {} ({frames} frames) in {:.1} s",
            o.out.display(),
            started.elapsed().as_secs_f32()
        );
        Ok(())
    }
}

/// The music and effects levels the game starts at.
fn volumes() -> [f32; 2] {
    let save = last_harvest_game::Save::default();
    [save.music, save.effects].map(|v| f32::from(v) / f32::from(last_harvest_game::LEVELS))
}

/// A scratch file beside `out`, named after it.
fn temp(out: &Path, what: &str) -> PathBuf {
    let mut name = out.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{what}.part"));
    out.with_file_name(name)
}

/// A multisampled framebuffer to draw into and a plain one it resolves to, to read back.
struct Target {
    size: [u32; 2],
    msaa: glow::Framebuffer,
    resolved: glow::Framebuffer,
    buffers: [glow::Renderbuffer; 3],
}

impl Target {
    fn new(gl: &glow::Context, [w, h]: [u32; 2]) -> Result<Self, String> {
        unsafe {
            let samples = gl
                .get_parameter_i32(glow::MAX_SAMPLES)
                .clamp(0, SAMPLES as i32);
            let color = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(color));
            gl.renderbuffer_storage_multisample(
                glow::RENDERBUFFER,
                samples,
                glow::RGBA8,
                w as i32,
                h as i32,
            );
            let depth = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            gl.renderbuffer_storage_multisample(
                glow::RENDERBUFFER,
                samples,
                glow::DEPTH_COMPONENT24,
                w as i32,
                h as i32,
            );
            let msaa = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(msaa));
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                Some(color),
            );
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_ATTACHMENT,
                glow::RENDERBUFFER,
                Some(depth),
            );
            let ok = gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            let plain = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(plain));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::RGBA8, w as i32, h as i32);
            let resolved = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(resolved));
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::RENDERBUFFER,
                Some(plain),
            );
            let ok =
                ok && gl.check_framebuffer_status(glow::FRAMEBUFFER) == glow::FRAMEBUFFER_COMPLETE;
            let target = Self {
                size: [w, h],
                msaa,
                resolved,
                buffers: [color, depth, plain],
            };
            if !ok {
                target.delete(gl);
                return Err(format!("no {w}x{h} framebuffer with {samples} samples"));
            }
            log!("export: {w}x{h} framebuffer, {samples} samples");
            Ok(target)
        }
    }

    /// Draws `f`'s top screen, or both one over the other, and reads the pixels back as RGBA rows from the bottom.
    fn draw(
        &self,
        gl: &glow::Context,
        renderer: &mut last_harvest_render::Renderer,
        f: &Frame,
        both: bool,
        pixels: &mut [u8],
    ) {
        let [w, h] = self.size.map(|n| n as i32);
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.msaa));
        }
        if both {
            let half = h / 2;
            renderer.draw_view(gl, &f.top, [0, h - half, w, half]);
            renderer.draw_view(gl, &f.bottom, [0, 0, w, h - half]);
        } else {
            renderer.draw_view(gl, &f.top, [0, 0, w, h]);
        }
        unsafe {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.msaa));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.resolved));
            gl.blit_framebuffer(
                0,
                0,
                w,
                h,
                0,
                0,
                w,
                h,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.resolved));
            gl.read_pixels(
                0,
                0,
                w,
                h,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(pixels)),
            );
        }
    }

    fn delete(&self, gl: &glow::Context) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.delete_framebuffer(self.msaa);
            gl.delete_framebuffer(self.resolved);
            self.buffers.iter().for_each(|&b| gl.delete_renderbuffer(b));
        }
    }
}

/// ffmpeg reading raw frames on its stdin.
struct Encoder {
    child: Child,
    stdin: Option<ChildStdin>,
}

impl Encoder {
    fn start(ffmpeg: &Path, [w, h]: [u32; 2], out: &Path) -> Result<Self, Box<dyn Error>> {
        let mut child = Command::new(ffmpeg)
            .args(["-y", "-hide_banner", "-loglevel", "error"])
            .args([
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                &format!("{w}x{h}"),
            ])
            .args(["-r", &clock::HZ.to_string(), "-i", "-"])
            .args([
                "-vf", "vflip", "-c:v", "libx264", "-preset", "medium", "-crf", "18",
            ])
            .args([
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
                "-f",
                "mp4",
            ])
            .arg(out)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take();
        Ok(Self { child, stdin })
    }

    fn frame(&mut self, rgba: &[u8]) -> Result<(), Box<dyn Error>> {
        let Some(stdin) = &mut self.stdin else {
            return Err("ffmpeg is closed".into());
        };
        if let Err(e) = stdin.write_all(rgba) {
            self.stdin = None;
            let status = self.child.wait()?;
            return Err(format!("ffmpeg stopped taking frames ({e}), exiting {status}").into());
        }
        Ok(())
    }

    fn finish(mut self) -> Result<(), Box<dyn Error>> {
        drop(self.stdin.take());
        let status = self.child.wait()?;
        if !status.success() {
            return Err(format!("ffmpeg failed encoding: {status}").into());
        }
        Ok(())
    }
}

/// The encoded `video` with the raw stereo `pcm` beside it as AAC, into `out`.
fn mux(ffmpeg: &Path, video: &Path, pcm: &Path, out: &Path) -> Result<(), Box<dyn Error>> {
    let status = Command::new(ffmpeg)
        .args(["-y", "-hide_banner", "-loglevel", "error", "-i"])
        .arg(video)
        .args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", "2", "-i"])
        .arg(pcm)
        .args([
            "-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k",
        ])
        .args(["-shortest", "-movflags", "+faststart", "-f", "mp4"])
        .arg(out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg failed adding the sound: {status}").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn a_wide_or_tall_videos_canvas_reaches_its_edges() {
        assert_eq!(filling([1024.0, 768.0]), [SCREEN_W, SCREEN_H]);
        assert_eq!(filling([2048.0, 768.0]), [2048.0, SCREEN_H]);
        assert_eq!(filling([1024.0, 1536.0]), [SCREEN_W, 1536.0]);
    }

    #[test]
    fn options_read_and_bad_ones_say_why() {
        let o = parse(&args(
            "--export-replay a.lhr --out a.mp4 --size 1280x720 --screens both --from 5 --to 9.5 --player 2 --no-audio",
        ))
        .unwrap();
        assert_eq!(o.replay, PathBuf::from("a.lhr"));
        assert_eq!(o.out, PathBuf::from("a.mp4"));
        assert_eq!(o.size, Some([1280, 720]));
        assert!(o.both && !o.audio);
        assert_eq!((o.from, o.to, o.player), (5.0, Some(9.5), 1));
        for (bad, why) in [
            ("--export-replay a.lhr", "--out"),
            ("--export-replay a.lhr --out a.mp4 --size 1281x720", "even"),
            (
                "--export-replay a.lhr --out a.mp4 --screens left",
                "top or both",
            ),
            ("--export-replay a.lhr --out a.mp4 --from 4 --to 2", "after"),
            ("--export-replay a.lhr --out a.mp4 --player 0", "from 1"),
            ("--export-replay a.lhr --out a.mp4 --fps 30", "unknown"),
        ] {
            let e = parse(&args(bad)).err().unwrap();
            assert!(e.contains(why), "{bad}: {e}");
        }
    }

    #[test]
    fn scratch_files_sit_beside_the_output() {
        assert_eq!(
            temp(Path::new("out/night.mp4"), "video.mp4"),
            PathBuf::from("out/night.mp4.video.mp4.part")
        );
    }
}
