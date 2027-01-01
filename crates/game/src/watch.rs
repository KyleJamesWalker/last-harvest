//! Watching a recorded night: the saved replays to choose from, and one played back on the run's own screens with
//! pause, speed and whose view to follow. Nothing here touches the save.

use crate::draw::{Align, Canvas, Color};
use crate::harvest::replay::{Device, Kind, Replay, SCRUB_WORK, Viewer};
use crate::input::{Buttons, Input};
use crate::strings::{count, tr, trf};
use crate::{DIM, HOT, SCREEN_W, Sfx, WHITE, pad};

pub(crate) const SPEEDS: [f32; 6] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0];
const NORMAL: usize = 2;
/// Faster than this, a replay plays without its sounds.
const LOUDEST: f32 = 2.0;
const RED: Color = [1.0, 0.45, 0.4, 1.0];
/// The strip of controls: its height, then each button's width and the gap between them.
pub(crate) const STRIP_H: f32 = 128.0;
const BUTTON_W: f32 = 152.0;
const GAP: f32 = 12.0;
/// Ticks a highlight jump plays a frame on its way, so a long one doesn't stall the screen.
const SEEK_BUDGET: u64 = 240;
/// The strip's previous and next highlight buttons, between its clock and its speed.
const LIGHT_W: f32 = 150.0;
const LIGHT_H: f32 = 36.0;
/// Photo mode's previous and next highlight buttons on the bottom screen, clear of its help.
const PHOTO_LIGHT_Y: f32 = 660.0;
const PHOTO_LIGHT_W: f32 = 300.0;
const PHOTO_LIGHT_H: f32 = 72.0;
/// Holding Left or Right while paused: seconds before it scrubs, then ticks a frame from 1 rising to `SCRUB_TOP` over
/// `SCRUB_RAMP` seconds.
const SCRUB_DELAY: f32 = 0.3;
const SCRUB_RAMP: f32 = 1.0;
const SCRUB_TOP: f32 = 8.0;

/// A replay the platform kept, as read for the list: its file name, its bytes, and a line saying what night it was or
/// why it can't be watched.
pub(crate) struct Saved {
    pub name: String,
    raw: Vec<u8>,
    pub line: Result<String, String>,
}

impl Saved {
    pub fn new(name: String, raw: Vec<u8>) -> Self {
        let line = Replay::read(&raw).and_then(|r| {
            r.check_content()?;
            Ok(describe(&r, &name))
        });
        Self { name, raw, line }
    }

    /// The replay, ready to watch, and a word on anything that may keep it from playing exactly here.
    pub fn open(&self) -> Result<(Replay, Option<String>), String> {
        let r = Replay::read(&self.raw)?;
        r.check_content()?;
        let here = crate::data::fingerprint()
            .map_or_else(|| "built-in".to_string(), |d| format!("{d:016x}"));
        let warn = r
            .info("data")
            .filter(|d| *d != here)
            .map(|_| tr("watch.drift").to_string());
        Ok((r, warn))
    }
}

/// One line for the list: when, the difficulty, how long, the map and who played.
fn describe(r: &Replay, name: &str) -> String {
    let s = &r.setup;
    let secs = r.ticks / 60;
    let maps = crate::data::maps();
    let map = maps
        .iter()
        .find(|m| m.id == s.map)
        .map_or(tr("setup.random_farm"), |m| m.name.as_str());
    let who = match &s.kind {
        Kind::Host { .. } => trf("watch.online", &[&players(s.players)]),
        _ if s.players + s.bots > 1 => players(s.players + s.bots),
        _ => crate::player_looks()
            .iter()
            .find(|l| l.id == s.look)
            .map_or_else(
                || tr("player.farmer").to_string(),
                |l| l.name.show().to_string(),
            ),
    };
    let when = when(name).unwrap_or_else(|| name.to_string());
    format!(
        "{when}   {}   {}:{:02}   {map}   {who}",
        s.difficulty.name(),
        secs / 60,
        secs % 60
    )
}

fn players(n: usize) -> String {
    count(n as u32, "watch.one_player", "watch.players")
}

/// A replay file's time, from its `night-<unix seconds>-<n>` name, in UTC.
pub(crate) fn when(name: &str) -> Option<String> {
    let unix: i64 = name
        .strip_prefix("night-")?
        .split('-')
        .next()?
        .parse()
        .ok()?;
    let (days, secs) = (unix.div_euclid(86_400), unix.rem_euclid(86_400));
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    Some(format!(
        "{year}-{month:02}-{day:02} {:02}:{:02}",
        secs / 3600,
        secs % 3600 / 60
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Leave,
    Slower,
    Play,
    Faster,
    Player,
    Photo,
}

const CONTROLS: [Control; 6] = [
    Control::Leave,
    Control::Slower,
    Control::Play,
    Control::Faster,
    Control::Player,
    Control::Photo,
];

fn button(i: usize, top: f32) -> [f32; 4] {
    let x0 = (SCREEN_W - (CONTROLS.len() as f32 * (BUTTON_W + GAP) - GAP)) / 2.0;
    [x0 + i as f32 * (BUTTON_W + GAP), top + 62.0, BUTTON_W, 56.0]
}

fn inside([x, y]: [f32; 2], [rx, ry, w, h]: [f32; 4]) -> bool {
    (rx..rx + w).contains(&x) && (ry..ry + h).contains(&y)
}

/// The strip's previous (0) or next (1) highlight button.
fn light_button(i: usize, top: f32) -> [f32; 4] {
    [
        SCREEN_W / 2.0 - LIGHT_W - GAP / 2.0 + i as f32 * (LIGHT_W + GAP),
        top + 22.0,
        LIGHT_W,
        LIGHT_H,
    ]
}

/// Photo mode's previous (0) or next (1) highlight button, on the bottom screen.
fn photo_light_button(i: usize) -> [f32; 4] {
    [
        SCREEN_W / 2.0 - PHOTO_LIGHT_W - GAP + i as f32 * (PHOTO_LIGHT_W + 2.0 * GAP),
        PHOTO_LIGHT_Y,
        PHOTO_LIGHT_W,
        PHOTO_LIGHT_H,
    ]
}

/// A replay on show: how fast it plays, whether it's paused and whose view it follows.
pub(crate) struct Watching {
    viewer: Viewer,
    speed: usize,
    paused: bool,
    /// The player whose view is shown, by place in the night's players.
    follow: usize,
    /// Ticks owed at the speed chosen, played once a whole one is due.
    owed: f32,
    stepped: bool,
    /// The replay stopped itself where it drifted, once.
    stopped_at_drift: bool,
    warn: Option<String>,
    /// The screen photo mode's guides are laid out for.
    device: Device,
    /// Photo mode asked for a capture this frame.
    capture: bool,
    /// A highlight being jumped to, by the ticks played there, and whether photo mode opens on arriving.
    jump: Option<(u64, bool)>,
    /// Photo mode's highlight buttons take taps: there's a bottom screen, apart from the picture.
    photo_taps: bool,
    scrub: Option<Scrub>,
}

/// Left (-1) or Right (1) held while paused: how long, and the ticks owed.
struct Scrub {
    by: i32,
    held: f32,
    owed: f32,
}

impl Watching {
    pub fn new(r: Replay, warn: Option<String>) -> Self {
        Self {
            viewer: Viewer::new(r),
            speed: NORMAL,
            paused: false,
            follow: 0,
            owed: 0.0,
            stepped: false,
            stopped_at_drift: false,
            warn,
            device: Device::default(),
            capture: false,
            jump: None,
            photo_taps: false,
            scrub: None,
        }
    }

    /// Whether photo mode's highlight buttons on the bottom screen take taps.
    pub fn set_photo_taps(&mut self, on: bool) {
        self.photo_taps = on;
    }

    /// The tick a jump `by` highlights from where the replay stands lands on: the next (1) or the previous (-1).
    fn highlight_from(&self, by: i32) -> Option<u64> {
        let now = self.jump.map_or(self.viewer.played().0, |j| j.0);
        let at = self.viewer.highlights().iter().map(|h| h.tick + 1);
        if by > 0 {
            at.filter(|&t| t > now).min()
        } else {
            at.filter(|&t| t < now).max()
        }
    }

    /// Starts toward the next (1) or previous (-1) highlight, paused, reopening photo mode there if it's open now.
    fn jump_by(&mut self, by: i32, sounds: &mut Vec<Sfx>) {
        let Some(to) = self.highlight_from(by) else {
            sounds.push(Sfx::Miss);
            return;
        };
        let photo = self.viewer.in_photo() || self.jump.is_some_and(|j| j.1);
        self.viewer.close_photo();
        (self.jump, self.paused, self.owed, self.scrub) = (Some((to, photo)), true, 0.0, None);
        sounds.push(Sfx::MenuOpen);
    }

    /// Plays on toward the highlight being jumped to; true while still on the way.
    fn seeking(&mut self) -> bool {
        let Some((to, photo)) = self.jump else {
            return false;
        };
        if self.viewer.seek_toward(to, SEEK_BUDGET) {
            self.jump = None;
            if photo {
                self.viewer.open_photo(self.follow, self.device);
            }
        }
        self.viewer.hold();
        true
    }

    /// Lays photo mode's guides out for `device`.
    pub fn set_device(&mut self, device: Device) {
        self.device = device;
    }

    pub fn in_photo(&self) -> bool {
        self.viewer.in_photo()
    }

    /// Photo mode asked for a capture last frame.
    pub fn take_capture(&mut self) -> bool {
        std::mem::take(&mut self.capture)
    }

    /// Hides or shows photo mode's guides.
    pub fn toggle_guides(&mut self) {
        self.viewer.toggle_guides();
    }

    /// A frame: photo mode while it's open, else the viewer's buttons, or a tap on the strip at `top`, then the ticks
    /// due; false once left. X or Photo pauses and opens photo mode where the night stands.
    pub fn update(
        &mut self,
        input: &Input,
        tap: Option<[f32; 2]>,
        top: f32,
        dt: f32,
        sounds: &mut Vec<Sfx>,
    ) -> bool {
        self.stepped = false;
        let pressed = |b: Buttons| input.pressed.contains(b);
        let lights = !self.viewer.highlights().is_empty();
        if self.viewer.in_photo() {
            let tapped = tap
                .filter(|_| lights && self.photo_taps)
                .and_then(|p| (0..2).find(|&i| inside(p, photo_light_button(i))));
            let lifting = input.held.contains(Buttons::L1);
            let by = match tapped {
                Some(i) => 2 * i as i32 - 1,
                None if lights && lifting => {
                    pressed(Buttons::RIGHT) as i32 - pressed(Buttons::LEFT) as i32
                }
                None => 0,
            };
            if by != 0 {
                self.jump_by(by, sounds);
                self.seeking();
                return true;
            }
            let input = if tapped.is_some()
                || (lights && self.photo_taps && tap.is_some_and(|p| p[1] >= PHOTO_LIGHT_Y))
            {
                Input {
                    touch_started: false,
                    ..*input
                }
            } else {
                *input
            };
            self.capture = self.viewer.photo(&input, dt, self.device, sounds).capture;
            self.viewer.hold();
            return true;
        }
        let tapped = tap
            .and_then(|p| (0..CONTROLS.len()).find(|&i| inside(p, button(i, top))))
            .map(|i| CONTROLS[i]);
        if pressed(Buttons::B) || tapped == Some(Control::Leave) {
            sounds.push(Sfx::MenuBack);
            return false;
        }
        let light = tap
            .filter(|_| lights)
            .and_then(|p| (0..2).find(|&i| inside(p, light_button(i, top))));
        let by = match light {
            Some(i) => 2 * i as i32 - 1,
            None if lights => pressed(Buttons::UP) as i32 - pressed(Buttons::DOWN) as i32,
            None => 0,
        };
        if by != 0 {
            self.jump_by(by, sounds);
        }
        if self.seeking() {
            return true;
        }
        if pressed(Buttons::X) || tapped == Some(Control::Photo) {
            (self.paused, self.owed, self.scrub) = (true, 0.0, None);
            self.viewer.open_photo(self.follow, self.device);
            self.viewer.hold();
            sounds.push(Sfx::MenuMove);
            return true;
        }
        if pressed(Buttons::A) || pressed(Buttons::START) || tapped == Some(Control::Play) {
            if self.viewer.ended() {
                self.viewer.rewind();
                (self.paused, self.stopped_at_drift) = (false, false);
            } else {
                self.paused = !self.paused;
            }
            sounds.push(Sfx::MenuMove);
        }
        let stepping = self.stepping();
        let slower = pressed(Buttons::LEFT) || tapped == Some(Control::Slower);
        let faster = pressed(Buttons::RIGHT) || tapped == Some(Control::Faster);
        let by = if stepping {
            0
        } else {
            faster as i32 - slower as i32
        };
        let speed = (self.speed as i32 + by).clamp(0, SPEEDS.len() as i32 - 1) as usize;
        if speed != self.speed {
            self.speed = speed;
            sounds.push(Sfx::MenuMove);
        }
        let n = self.viewer.players();
        let turn = (pressed(Buttons::R1) || tapped == Some(Control::Player)) as i32
            - pressed(Buttons::L1) as i32;
        if turn != 0 && n > 1 {
            self.follow = (self.follow as i32 + turn).rem_euclid(n as i32) as usize;
            sounds.push(Sfx::MenuMove);
        }
        if stepping && (slower || faster) {
            self.scrub = (slower != faster).then(|| Scrub {
                by: faster as i32 - slower as i32,
                held: 0.0,
                owed: 0.0,
            });
        } else if !stepping || self.scrubbing(input, top, dt, sounds) {
            self.scrub = None;
        } else if self.scrub.is_some() {
            return true;
        }
        if stepping && slower {
            if self.viewer.step_back() {
                self.paused = true;
                sounds.push(Sfx::MenuBack);
            }
            self.owed = 0.0;
            self.viewer.hold();
            return true;
        }
        let once = stepping && (faster || pressed(Buttons::Y));
        if (self.paused && !once) || self.viewer.ended() {
            self.viewer.fill_behind(SCRUB_WORK);
            self.owed = 0.0;
            self.viewer.hold();
            return true;
        }
        self.owed += if once { 1.0 } else { SPEEDS[self.speed] };
        let loud = SPEEDS[self.speed] <= LOUDEST;
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            let mut heard = Vec::new();
            if !self.viewer.step(&mut heard) {
                break;
            }
            self.stepped = true;
            if loud {
                sounds.extend(heard);
            }
            if self.viewer.drift().is_some() && !self.stopped_at_drift {
                (self.stopped_at_drift, self.paused, self.owed) = (true, true, 0.0);
                sounds.push(Sfx::Miss);
            }
        }
        if !self.stepped {
            self.viewer.hold();
        }
        true
    }

    /// The night as the followed player saw it; `alpha` of the way through the last tick when one played this frame.
    /// In photo mode, a `clean` frame is the capture.
    pub fn draw(&mut self, alpha: f32, f: &mut crate::Frame, clean: bool) {
        let alpha = if self.stepped && self.speed == NORMAL {
            alpha
        } else {
            1.0
        };
        self.viewer.draw(self.follow, alpha, f, clean);
    }

    #[cfg(test)]
    pub fn paused(&self) -> bool {
        self.paused
    }

    #[cfg(test)]
    pub fn at(&self) -> (u64, u64, Option<usize>) {
        (
            self.viewer.played().0,
            self.viewer.checksum(),
            self.viewer.menu(),
        )
    }

    #[cfg(test)]
    pub fn ended(&self) -> bool {
        self.viewer.ended()
    }

    #[cfg(test)]
    pub fn drift(&self) -> Option<&crate::harvest::replay::Drift> {
        self.viewer.drift()
    }

    /// A frame of a held Left or Right, or its Back or Step held down; true once it's let go.
    fn scrubbing(&mut self, input: &Input, top: f32, dt: f32, sounds: &mut Vec<Sfx>) -> bool {
        let Some(s) = &mut self.scrub else {
            return false;
        };
        let (key, control) = if s.by < 0 {
            (Buttons::LEFT, Control::Slower)
        } else {
            (Buttons::RIGHT, Control::Faster)
        };
        let i = CONTROLS
            .iter()
            .position(|&c| c == control)
            .expect("a control");
        let held = input.held.contains(key) && !input.held.contains(Buttons::LEFT | Buttons::RIGHT)
            || input.touch.is_some_and(|p| inside(p, button(i, top)));
        if !held {
            return true;
        }
        s.held += dt;
        let ramp = ((s.held - SCRUB_DELAY) / SCRUB_RAMP).clamp(0.0, 1.0);
        if s.held > SCRUB_DELAY {
            s.owed += (1.0 + (SCRUB_TOP - 1.0) * ramp) * dt * 60.0;
        }
        let n = s.owed as u64;
        s.owed -= n as f32;
        if s.by < 0 {
            if self.viewer.scrub_back(n) < n {
                s.owed = 0.0;
            }
        } else {
            let mut quiet = Vec::new();
            for _ in 0..n {
                if !self.viewer.step(&mut quiet) {
                    break;
                }
                quiet.clear();
                if self.viewer.drift().is_some() && !self.stopped_at_drift {
                    self.stopped_at_drift = true;
                    sounds.push(Sfx::Miss);
                    self.viewer.hold();
                    return true;
                }
            }
        }
        self.owed = 0.0;
        self.viewer.hold();
        false
    }

    /// Left and Right step a tick instead of setting the speed.
    fn stepping(&self) -> bool {
        self.paused || self.viewer.ended()
    }

    pub fn map_id(&self) -> &str {
        self.viewer.map_id()
    }

    pub fn at_dawn(&self) -> bool {
        self.viewer.at_dawn()
    }

    pub fn dread(&self) -> f32 {
        if self.paused {
            0.0
        } else {
            self.viewer.dread()
        }
    }

    /// Whose view is on show, and where the night drifted, across the top screen.
    pub fn draw_banner(&self, c: &mut Canvas) {
        c.anchor([0.5, 0.0]);
        let mut y = 200.0;
        let shown = self.viewer.shown(self.follow);
        if self.viewer.players() > 1 {
            let who = if shown == self.follow {
                trf("watch.watching", &[&(self.follow + 1)])
            } else {
                trf("watch.turned", &[&(self.follow + 1), &(shown + 1)])
            };
            c.label(who, SCREEN_W / 2.0, y, 30.0, HOT, Align::Center);
            y += 44.0;
        }
        if let Some(d) = self.viewer.drift() {
            c.rect(0.0, y - 6.0, SCREEN_W, 96.0, [0.0, 0.0, 0.0, 0.6]);
            let at = clock(d.tick as f32 / 60.0);
            c.label(
                trf("watch.drifted", &[&at, &d.tick]),
                SCREEN_W / 2.0,
                y,
                32.0,
                RED,
                Align::Center,
            );
            let more = match &d.check {
                Some((tick, want, got)) => {
                    let off = want
                        .players
                        .iter()
                        .zip(&got.players)
                        .map(|(a, b)| {
                            let d = [a[0] - b[0], a[1] - b[1]];
                            (d[0] * d[0] + d[1] * d[1]).sqrt()
                        })
                        .fold(0.0f32, f32::max);
                    trf(
                        "watch.checkpoint",
                        &[
                            &tick,
                            &want.zombies,
                            &got.zombies,
                            &format_args!("{:.0}", off),
                        ],
                    )
                }
                None => tr("watch.from_here").to_string(),
            };
            c.label(more, SCREEN_W / 2.0, y + 44.0, 24.0, WHITE, Align::Center);
        } else if let Some(w) = &self.warn {
            c.label(w.clone(), SCREEN_W / 2.0, y, 24.0, DIM, Align::Center);
        }
    }

    /// The controls and how far through the night it is, in a strip from `top`; `hints` names the pad's buttons.
    pub fn draw_strip(&self, c: &mut Canvas, top: f32, hints: bool) {
        c.anchor([0.5, if top > 0.0 { 1.0 } else { 0.0 }]);
        c.rect(0.0, top, SCREEN_W, STRIP_H, [0.0, 0.0, 0.0, 0.7]);
        let r = self.viewer.replay();
        let (ticks, secs) = self.viewer.played();
        let total = r.ticks.max(1);
        let [bx, bw] = [24.0, SCREEN_W - 48.0];
        c.rect(bx, top + 10.0, bw, 8.0, [1.0, 1.0, 1.0, 0.2]);
        c.rect(bx, top + 10.0, bw * ticks as f32 / total as f32, 8.0, HOT);
        for h in self.viewer.highlights() {
            let x = bx + bw * (h.tick + 1) as f32 / total as f32;
            c.rect(x - 3.0, top + 2.0, 6.0, 6.0, WHITE);
        }
        if let Some(d) = self.viewer.drift() {
            c.rect(
                bx + bw * d.tick as f32 / total as f32 - 2.0,
                top + 4.0,
                4.0,
                20.0,
                RED,
            );
        }
        let state = if self.jump.is_some() {
            tr("watch.seeking")
        } else if self.viewer.ended() {
            tr("watch.ended")
        } else if self.paused {
            tr("watch.paused")
        } else {
            tr("watch.replay")
        };
        c.label(
            format!("{state}   {} / {}", clock(secs), clock(total as f32 / 60.0)),
            bx,
            top + 24.0,
            28.0,
            WHITE,
            Align::Left,
        );
        let speed = SPEEDS[self.speed];
        let speed = if speed < 1.0 {
            format!("{speed}x")
        } else {
            format!("{speed:.0}x")
        };
        let n = self.viewer.players();
        let who = if n > 1 {
            format!("   {}", trf("watch.which", &[&(self.follow + 1), &n]))
        } else {
            String::new()
        };
        c.label(
            format!("{speed}{who}"),
            bx + bw,
            top + 24.0,
            28.0,
            WHITE,
            Align::Right,
        );
        let play = if self.viewer.ended() {
            tr("watch.again")
        } else if self.paused {
            tr("watch.play")
        } else {
            tr("watch.pause")
        };
        let stepping = self.stepping();
        for (i, control) in CONTROLS.into_iter().enumerate() {
            let [x, y, w, h] = button(i, top);
            let off = (control == Control::Player && n < 2)
                || (control == Control::Faster && self.viewer.ended());
            c.rect(x, y, w, h, [1.0, 1.0, 1.0, if off { 0.04 } else { 0.12 }]);
            let text = match (control, hints) {
                (Control::Leave, true) => pad::menu_hint(tr("watch.leave_key")),
                (Control::Leave, false) => tr("watch.leave").into(),
                (Control::Slower, true) if stepping => tr("watch.back_key").into(),
                (Control::Slower, true) => tr("watch.slower_key").into(),
                (Control::Slower, false) if stepping => tr("watch.back").into(),
                (Control::Slower, false) => tr("watch.slower").into(),
                (Control::Play, true) => pad::menu_hint(&trf("watch.play_key", &[&play])),
                (Control::Play, false) => play.into(),
                (Control::Faster, true) if stepping => tr("watch.step_key").into(),
                (Control::Faster, true) => tr("watch.faster_key").into(),
                (Control::Faster, false) if stepping => tr("watch.step").into(),
                (Control::Faster, false) => tr("watch.faster").into(),
                (Control::Player, true) => pad::menu_hint(tr("watch.player_key")),
                (Control::Player, false) => tr("watch.player").into(),
                (Control::Photo, true) => pad::menu_hint(tr("watch.photo_key")),
                (Control::Photo, false) => tr("watch.photo").into(),
            };
            crate::menu::fit_label(
                c,
                &text,
                x + w / 2.0,
                y + h / 2.0 - 13.0,
                26.0,
                w - 12.0,
                if off { DIM } else { WHITE },
                Align::Center,
            );
        }
        if !self.viewer.highlights().is_empty() {
            let names = [
                ("watch.previous_key", "watch.photo_previous"),
                ("watch.next_key", "watch.photo_next"),
            ];
            for (i, (key, name)) in names.into_iter().enumerate() {
                let [x, y, w, h] = light_button(i, top);
                let off = self.highlight_from(2 * i as i32 - 1).is_none();
                c.rect(x, y, w, h, [1.0, 1.0, 1.0, if off { 0.04 } else { 0.12 }]);
                let label = tr(if hints { key } else { name });
                crate::menu::fit_label(
                    c,
                    label,
                    x + w / 2.0,
                    y + 6.0,
                    22.0,
                    w - 10.0,
                    if off { DIM } else { WHITE },
                    Align::Center,
                );
            }
        }
        if hints && self.paused && !self.viewer.ended() {
            c.label(
                pad::menu_hint(tr("watch.step_tick")),
                bx + bw,
                top + STRIP_H - 4.0,
                20.0,
                DIM,
                Align::Right,
            );
        }
    }
}

impl Watching {
    /// Photo mode's highlight keys over a replay, on the bottom screen or, with one screen, along the picture's top.
    pub fn draw_photo_lights(&self, f: &mut crate::Frame, one_screen: bool, hints: bool) {
        if self.viewer.highlights().is_empty() || !self.viewer.in_photo() {
            return;
        }
        let names = [tr("watch.photo_previous"), tr("watch.photo_next")];
        if one_screen {
            let c = &mut f.top;
            c.anchor([0.5, 0.0]);
            c.rect(0.0, 0.0, SCREEN_W, 48.0, [0.0, 0.0, 0.0, 0.55]);
            let text = pad::menu_hint(tr("watch.highlight"));
            c.label(text, SCREEN_W / 2.0, 10.0, 26.0, WHITE, Align::Center);
            return;
        }
        let c = &mut f.bottom;
        c.anchor([0.5, 1.0]);
        for (i, name) in names.into_iter().enumerate() {
            let [x, y, w, h] = photo_light_button(i);
            let off = self.highlight_from(2 * i as i32 - 1).is_none();
            c.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.6]);
            c.rect(x, y, w, h, [1.0, 1.0, 1.0, if off { 0.04 } else { 0.14 }]);
            let label = if hints {
                pad::menu_hint(tr(["watch.photo_left", "watch.photo_right"][i]))
            } else {
                name.to_string()
            };
            crate::menu::fit_label(
                c,
                &label,
                x + w / 2.0,
                y + h / 2.0 - 14.0,
                28.0,
                w - 16.0,
                if off { DIM } else { WHITE },
                Align::Center,
            );
        }
    }
}

/// Seconds as m:ss.
fn clock(secs: f32) -> String {
    let s = secs.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harvest::Highlight;
    use crate::harvest::replay::write_highlights;
    use crate::harvest::sandbox::{Plan, night, parse_build};

    /// A short recorded night with highlights at `ticks`.
    fn with_highlights(ticks: &[u64]) -> Replay {
        let n = night(&Plan {
            record: Some(vec![("game".into(), "test".into())]),
            until: Some(50.0),
            ..Plan::new(parse_build("pistol:2").unwrap())
        });
        let mut raw = n.replay.unwrap();
        let lights: Vec<Highlight> = ticks
            .iter()
            .map(|&tick| Highlight {
                tick,
                ..Highlight::default()
            })
            .collect();
        write_highlights(&mut raw, &lights);
        Replay::read(&raw).unwrap()
    }

    /// The checksum of the night after `ticks` ticks of a straight replay.
    fn straight(r: &Replay, ticks: u64) -> u64 {
        let mut v = Viewer::new(r.clone());
        let mut quiet = Vec::new();
        while v.played().0 < ticks && v.step(&mut quiet) {
            quiet.clear();
        }
        v.checksum()
    }

    /// Presses `held` and `pressed` for a frame, then waits out any jump.
    fn press(w: &mut Watching, held: Buttons, pressed: Buttons) {
        let input = Input {
            held: held | pressed,
            pressed,
            ..Input::default()
        };
        let mut sounds = Vec::new();
        w.update(&input, None, 0.0, 1.0 / 60.0, &mut sounds);
        let idle = Input {
            held,
            ..Input::default()
        };
        for _ in 0..1000 {
            if w.jump.is_none() {
                return;
            }
            w.update(&idle, None, 0.0, 1.0 / 60.0, &mut sounds);
        }
        panic!("the jump never landed");
    }

    #[test]
    fn up_and_down_jump_between_highlights_and_photo_mode_goes_along() {
        let r = with_highlights(&[100, 1300, 2500]);
        let want = |t| straight(&r, t);
        let mut w = Watching::new(r.clone(), None);
        press(&mut w, Buttons::NONE, Buttons::UP);
        assert_eq!(
            w.at().0,
            101,
            "the first highlight shows once its tick has played"
        );
        assert_eq!(w.at().1, want(101));
        assert!(w.paused(), "a jump pauses there");
        press(&mut w, Buttons::NONE, Buttons::UP);
        assert_eq!((w.at().0, w.at().1), (1301, want(1301)));
        press(&mut w, Buttons::NONE, Buttons::DOWN);
        assert_eq!(
            (w.at().0, w.at().1),
            (101, want(101)),
            "back from a saved point"
        );
        press(&mut w, Buttons::NONE, Buttons::DOWN);
        assert_eq!(w.at().0, 101, "nothing before the first");

        press(&mut w, Buttons::NONE, Buttons::X);
        assert!(w.in_photo());
        press(&mut w, Buttons::L1, Buttons::RIGHT);
        assert!(w.in_photo(), "photo mode opens again where it lands");
        press(&mut w, Buttons::L1, Buttons::RIGHT);
        assert_eq!(w.at().0, 2501);
        press(&mut w, Buttons::NONE, Buttons::B);
        assert!(!w.in_photo());
        assert_eq!(w.at().1, want(2501), "photo mode left the night as it was");
    }

    #[test]
    fn a_replay_name_reads_as_its_time() {
        assert_eq!(
            when("night-1795237918-00.lhr").as_deref(),
            Some("2026-11-21 05:11")
        );
        assert_eq!(
            when("night-0000000000-01.lhr").as_deref(),
            Some("1970-01-01 00:00")
        );
        assert_eq!(when("dog.lhr"), None);
    }
}
