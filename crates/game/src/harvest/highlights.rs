//! A night's highlights: its busiest moments, scored as it plays from kills, damage, big blasts, scarecrow bursts, big
//! zombies down and close calls, and kept spread across the night. A won night shows them at dawn as photos, and its
//! replay keeps their ticks to jump between.

use std::sync::Arc;

use super::{Flow, GOLD, Harvest, Phase, WHITE, clock, online};
use crate::{Align, Buttons, Canvas, Frame, Input, SCREEN_H, SCREEN_W, Sfx, pad};

/// Ticks a second, as replays count them.
const HZ: f32 = 60.0;

/// One of a night's busiest moments: the tick it happened in, its points, and what made it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Highlight {
    /// The tick it happened in, from the night's first; a replay shows it once `tick + 1` ticks have played.
    pub tick: u64,
    /// Seconds into the night by its own clock, which stands still through pauses, level-ups and hit-stop.
    pub secs: u32,
    pub score: u32,
    pub kills: u32,
    /// The most kills one blast made.
    pub blast: u32,
    pub bursts: u32,
    /// Big zombies, bosses and horde leaders killed.
    pub heavy: u32,
    /// The HP a player was left with at a close call, rounded up; 0 for none.
    pub close: u32,
}

impl Highlight {
    /// A short caption, such as "31 down in one blast".
    pub fn caption(&self) -> String {
        let t = crate::tuning::tuning();
        let big = self.blast >= (t.highlight_blast_min as u32).max(2);
        match () {
            _ if big && self.bursts > 0 => {
                format!("Scarecrow burst: {} down in one blast", self.blast)
            }
            _ if big => format!("{} down in one blast", self.blast),
            _ if self.bursts > 0 => "A scarecrow bursts".to_string(),
            _ if self.close > 0 => format!("Escaped with {} HP", self.close),
            _ if self.heavy > 1 => format!("{} big ones down", self.heavy),
            _ if self.heavy == 1 => "A big one down".to_string(),
            _ if self.kills > 0 => format!(
                "{} down in {} seconds",
                self.kills,
                t.highlight_moment.max(1.0).round()
            ),
            _ => "In the thick of it".to_string(),
        }
    }
}

/// A highlight kept, and the night as it looked then once there is a picture.
#[derive(Clone)]
pub(super) struct Pick {
    pub light: Highlight,
    pub photo: Option<Arc<Canvas>>,
}

/// What this tick did that totals can't tell.
#[derive(Clone, Copy, Default)]
struct Now {
    blast: u32,
    bursts: u32,
    heavy: u32,
}

/// The moment being added up: what it has so far, its points, and its best tick once it could be kept.
#[derive(Clone, Default)]
struct Moment {
    start: u64,
    light: Highlight,
    points: f32,
    /// The tick it would be pictured at, its second of the night and its points, once it could be kept.
    best: Option<(u64, u32, f32)>,
    photo: Option<Arc<Canvas>>,
}

/// Scoring as the night plays. Nothing here feeds the night back, so it leaves replays and checksums alone.
#[derive(Clone, Default)]
pub(super) struct Lights {
    /// Ticks begun, so the one under way is `ticks - 1`, the replay's own count.
    ticks: u64,
    now: Now,
    kills: u32,
    useful: f32,
    /// Players under the close-call line, by bit.
    below: u64,
    moment: Moment,
    picks: Vec<Pick>,
    /// The night is over and the picks are final.
    done: bool,
    /// Take a picture of each moment that could be kept; only a night someone watches needs them.
    pub photos: bool,
}

/// How the scorer weighs a tick, from `tuning.txt`'s `[photo]`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Weights {
    pub count: usize,
    /// Seconds of the night's clock.
    pub spacing: u32,
    /// Ticks.
    pub moment: u64,
    pub kill: f32,
    pub damage: f32,
    pub blast: f32,
    pub blast_min: u32,
    pub burst: f32,
    pub heavy: f32,
    pub close: f32,
    pub close_hp: f32,
    pub least: f32,
}

impl Weights {
    pub fn from_tuning() -> Self {
        let t = crate::tuning::tuning();
        Self {
            count: t.highlights as usize,
            spacing: t.highlight_spacing as u32,
            moment: ((t.highlight_moment * HZ) as u64).max(1),
            kill: t.highlight_kill,
            damage: t.highlight_damage,
            blast: t.highlight_blast,
            blast_min: (t.highlight_blast_min as u32).max(2),
            burst: t.highlight_burst,
            heavy: t.highlight_heavy,
            close: t.highlight_close,
            close_hp: t.highlight_close_hp,
            least: t.highlight_least,
        }
    }
}

/// What the scorer saw over one tick.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Seen {
    pub kills: u32,
    pub damage: f32,
    pub blast: u32,
    pub bursts: u32,
    pub heavy: u32,
    /// HP left at a close call this tick, rounded up; 0 for none.
    pub close: u32,
}

impl Lights {
    /// A blast killed `n`.
    pub fn blast(&mut self, n: u32) {
        self.now.blast = self.now.blast.max(n);
    }

    pub fn burst(&mut self) {
        self.now.bursts += 1;
    }

    pub fn heavy(&mut self) {
        self.now.heavy += 1;
    }

    /// The tick about to play, as the replay counts it.
    pub fn begin(&mut self) -> u64 {
        self.ticks += 1;
        self.ticks - 1
    }

    pub fn begun(&self) -> u64 {
        self.ticks
    }

    /// The candidates so far, or once the night is over its highlights, in the night's order.
    pub fn picks(&self) -> &[Pick] {
        &self.picks
    }

    /// The highlights a won night ended with; none before its end, or for a loss.
    pub fn won(&self) -> Vec<Highlight> {
        if self.done {
            self.picks.iter().map(|p| p.light).collect()
        } else {
            Vec::new()
        }
    }

    /// Adds tick `tick`'s `seen`, `secs` into the night, to its moment, closing the last moment first once this one
    /// is past it. True when this tick is now the one the moment would be pictured at.
    pub fn add(&mut self, w: &Weights, tick: u64, secs: u32, seen: Seen) -> bool {
        if tick >= self.moment.start + w.moment {
            self.close(w);
            self.moment = Moment {
                start: tick,
                ..Moment::default()
            };
        }
        let big = seen.blast >= w.blast_min;
        let points = seen.kills as f32 * w.kill
            + seen.damage * w.damage
            + if big {
                seen.blast as f32 * w.blast
            } else {
                0.0
            }
            + seen.bursts as f32 * w.burst
            + seen.heavy as f32 * w.heavy
            + if seen.close > 0 { w.close } else { 0.0 };
        let m = &mut self.moment;
        let l = &mut m.light;
        l.kills += seen.kills;
        l.blast = l.blast.max(seen.blast);
        l.bursts += seen.bursts;
        l.heavy += seen.heavy;
        if seen.close > 0 {
            l.close = if l.close == 0 {
                seen.close
            } else {
                l.close.min(seen.close)
            };
        }
        m.points += points;
        // A later tick takes the picture over only when clearly busier, so a long fight takes few pictures.
        let better = points > 0.0 && m.best.is_none_or(|(.., b)| points > b * 1.5);
        if better && self.keeps(w, secs, self.moment.points) {
            self.moment.best = Some((tick, secs, points));
            return true;
        }
        false
    }

    /// The picture for the moment's best tick so far.
    pub fn picture(&mut self, photo: Canvas) {
        self.moment.photo = Some(Arc::new(photo));
    }

    /// The night ended this tick: its last moment closes, and the busiest candidates spaced apart are kept, or none
    /// for a loss.
    pub fn end(&mut self, w: &Weights, won: bool) {
        self.close(w);
        self.moment = Moment::default();
        let mut by_score = std::mem::take(&mut self.picks);
        by_score.sort_by_key(|p| (std::cmp::Reverse(p.light.score), p.light.tick));
        if won {
            for p in by_score {
                if self.picks.len() < w.count
                    && self
                        .picks
                        .iter()
                        .all(|q| q.light.secs.abs_diff(p.light.secs) >= w.spacing)
                {
                    self.picks.push(p);
                }
            }
            self.picks.sort_by_key(|p| p.light.tick);
        }
        self.done = true;
    }

    /// Candidates kept while the night plays: the busiest moment of each stretch `spacing` long, and no more than
    /// twice the photos wanted.
    fn bucket(w: &Weights, secs: u32) -> u32 {
        secs / w.spacing.max(1)
    }

    fn most(w: &Weights) -> usize {
        w.count * 2
    }

    /// Whether a moment `secs` into the night worth `points` would be kept over what's kept now.
    fn keeps(&self, w: &Weights, secs: u32, points: f32) -> bool {
        if w.count == 0 || points < w.least {
            return false;
        }
        let b = Self::bucket(w, secs);
        match self
            .picks
            .iter()
            .find(|p| Self::bucket(w, p.light.secs) == b)
        {
            Some(p) => points > p.light.score as f32,
            None => {
                self.picks.len() < Self::most(w)
                    || self.picks.iter().any(|p| points > p.light.score as f32)
            }
        }
    }

    /// Keeps the moment as its stretch's candidate if it beats the one there, dropping the weakest when there's no
    /// room.
    fn close(&mut self, w: &Weights) {
        let m = std::mem::take(&mut self.moment);
        let Some((tick, secs, _)) = m.best.filter(|&(_, s, _)| self.keeps(w, s, m.points)) else {
            return;
        };
        let b = Self::bucket(w, secs);
        self.picks.retain(|p| Self::bucket(w, p.light.secs) != b);
        if self.picks.len() >= Self::most(w)
            && let Some(weakest) = (0..self.picks.len()).min_by_key(|&i| self.picks[i].light.score)
        {
            self.picks.remove(weakest);
        }
        self.picks.push(Pick {
            light: Highlight {
                tick,
                secs,
                score: m.points.round() as u32,
                ..m.light
            },
            photo: m.photo,
        });
        self.picks.sort_by_key(|p| p.light.tick);
    }
}

impl Harvest {
    /// After a tick: what it did goes to the scorer, and the moment's picture is taken when this tick is its best.
    pub(super) fn score_tick(&mut self, tick: u64, ended: Option<bool>) {
        let now = std::mem::take(&mut self.lights.now);
        if self.lights.done || self.range.is_some() || self.bench {
            return;
        }
        let w = Weights::from_tuning();
        let useful: f32 = (0..self.players.len())
            .map(|p| self.juice.tally.sum(p).1)
            .sum();
        let kills = self.kills;
        let mut close = 0;
        for (p, pl) in self.players.iter().enumerate().take(64) {
            let bit = 1u64 << p;
            let under = pl.alive() && pl.hp > 0.0 && pl.hp <= pl.kit.max_hp() * w.close_hp;
            if under && self.lights.below & bit == 0 {
                let left = pl.hp.ceil() as u32;
                close = if close == 0 { left } else { close.min(left) };
            }
            if under {
                self.lights.below |= bit;
            } else {
                self.lights.below &= !bit;
            }
        }
        let seen = Seen {
            kills: kills.saturating_sub(self.lights.kills),
            damage: (useful - self.lights.useful).max(0.0),
            blast: now.blast,
            bursts: now.bursts,
            heavy: now.heavy,
            close,
        };
        (self.lights.kills, self.lights.useful) = (kills, useful);
        let playing = !matches!(self.phase, Phase::Over { .. }) || ended.is_some();
        let secs = self.t as u32;
        let shoots = self.lights.photos && self.net.role == online::Role::Off;
        if playing && self.lights.add(&w, tick, secs, seen) && shoots {
            let photo = self.photo_canvas();
            self.lights.picture(photo);
        }
        if let Some(won) = ended {
            self.lights.end(&w, won);
        }
    }

    /// The night as the photo mode camera first frames it, with no HUD: what a highlight's picture shows.
    fn photo_canvas(&self) -> Canvas {
        let scene = super::view3d::scene(self);
        Canvas {
            clear: [scene.fog[0], scene.fog[1], scene.fog[2], 1.0],
            cards: Some(scene),
            ..Canvas::default()
        }
    }

    /// Takes a picture of each moment that could be a highlight, for the dawn screen; only a night on show needs it.
    pub fn set_takes_highlights(&mut self, on: bool) {
        self.lights.photos = on;
    }

    /// The highlights this night ended with: none until it's won.
    pub fn highlights(&self) -> Vec<Highlight> {
        self.lights.won()
    }
}

/// The dawn screen's photos: the one on show, and whether its caption is hidden for the device's own screenshot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Reel {
    at: usize,
    bare: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    Back,
    Prev,
    Save,
    Next,
}

const KEYS: [Key; 4] = [Key::Back, Key::Prev, Key::Save, Key::Next];
/// The bottom screen's buttons, and the dawn screen's one that opens the photos.
const KEY_W: f32 = 220.0;
const KEY_GAP: f32 = 16.0;
const KEY_Y: f32 = 650.0;
const KEY_H: f32 = 80.0;
const OPEN: [f32; 4] = [SCREEN_W / 2.0 - 200.0, 640.0, 400.0, 88.0];

fn key_rect(i: usize) -> [f32; 4] {
    let x0 = (SCREEN_W - (KEYS.len() as f32 * (KEY_W + KEY_GAP) - KEY_GAP)) / 2.0;
    [x0 + i as f32 * (KEY_W + KEY_GAP), KEY_Y, KEY_W, KEY_H]
}

fn inside([x, y]: [f32; 2], [rx, ry, w, h]: [f32; 4]) -> bool {
    (rx..rx + w).contains(&x) && (ry..ry + h).contains(&y)
}

/// Where the list of captions starts on the bottom screen, and each row's height for `n` of them.
fn rows(n: usize) -> (f32, f32) {
    (110.0, (500.0 / n.max(1) as f32).min(56.0))
}

impl Harvest {
    /// The highlights with a picture, in the night's order.
    fn reel_photos(&self) -> Vec<(Highlight, &Arc<Canvas>)> {
        self.lights
            .picks()
            .iter()
            .filter_map(|p| Some((p.light, p.photo.as_ref()?)))
            .collect()
    }

    /// The night was won, its summary is up and there are photos to show.
    pub(super) fn reel_ready(&self) -> bool {
        matches!(self.phase, Phase::Over { t, won: true } if t > 1.0)
            && self.net.role == online::Role::Off
            && self.lights.picks().iter().any(|p| p.photo.is_some())
    }

    pub fn in_reel(&self) -> bool {
        self.reel.is_some()
    }

    /// The dawn screen's photos: Y or the bottom screen's button opens them; Left and Right go through them, X or R1
    /// saves the one on show, and B or Y goes back. True when the input went to them.
    pub(super) fn reel_input(
        &mut self,
        input: &Input,
        sounds: &mut Vec<Sfx>,
        flow: &mut Flow,
    ) -> bool {
        let pressed = |b: Buttons| input.pressed.contains(b);
        let any = input.touch.filter(|_| input.touch_started && self.taps);
        // On one screen a tap lands on the picture: anywhere opens the photos, then its sides turn them.
        let (tap, side) = if self.single {
            (None, any.map(|t| (t[0] * 3.0 / SCREEN_W) as i32 - 1))
        } else {
            (any, None)
        };
        let Some(mut reel) = self.reel else {
            if self.reel_ready()
                && (pressed(Buttons::Y) || side.is_some() || tap.is_some_and(|t| inside(t, OPEN)))
            {
                self.reel = Some(Reel::default());
                sounds.push(Sfx::Tick(6));
                return true;
            }
            return false;
        };
        let n = self.reel_photos().len();
        if n == 0 {
            self.reel = None;
            return false;
        }
        let (top, row) = rows(n);
        let tapped = tap.and_then(|t| {
            (0..KEYS.len())
                .find(|&i| inside(t, key_rect(i)))
                .map(|i| KEYS[i])
        });
        let row_tapped = tap
            .filter(|t| t[1] >= top && t[1] < top + row * n as f32)
            .map(|t| ((t[1] - top) / row) as usize);
        if pressed(Buttons::B) || pressed(Buttons::Y) || tapped == Some(Key::Back) {
            self.reel = None;
            sounds.push(Sfx::Tick(0));
            return true;
        }
        let step = (pressed(Buttons::RIGHT)
            || pressed(Buttons::DOWN)
            || tapped == Some(Key::Next)
            || side.is_some_and(|s| s > 0)) as i32
            - (pressed(Buttons::LEFT)
                || pressed(Buttons::UP)
                || tapped == Some(Key::Prev)
                || side.is_some_and(|s| s < 0)) as i32;
        let at = match row_tapped {
            Some(r) => r.min(n - 1),
            None => (reel.at as i32 + step).rem_euclid(n as i32) as usize,
        };
        if at != reel.at {
            reel.at = at;
            sounds.push(Sfx::Tick(at as u8 * 2));
        }
        flow.capture = pressed(Buttons::X)
            || pressed(Buttons::R1)
            || tapped == Some(Key::Save)
            || side == Some(0);
        self.reel = Some(reel);
        true
    }

    /// Hides or shows the caption, where the platform can't save a photo and the player takes their own.
    pub(super) fn toggle_reel_caption(&mut self) {
        if let Some(r) = &mut self.reel {
            r.bare = !r.bare;
        }
    }

    /// The photo on show above, and the list of them and their buttons below; a `clean` frame is the photo alone.
    pub(super) fn draw_reel(&self, f: &mut Frame, clean: bool) {
        let photos = self.reel_photos();
        let Some(reel) = self.reel.filter(|r| r.at < photos.len()) else {
            return;
        };
        let (light, photo) = photos[reel.at];
        let at = |h: &Highlight| clock(h.secs as f32);
        f.top = Canvas::clone(photo);
        f.bottom.clear = [0.0, 0.0, 0.0, 1.0];
        if clean {
            return;
        }
        let n = photos.len();
        let save = if self.saves_photos {
            "Save"
        } else {
            "Hide text"
        };
        if !reel.bare {
            let c = &mut f.top;
            c.anchor([0.5, 1.0]);
            c.rect(0.0, SCREEN_H - 96.0, SCREEN_W, 96.0, [0.0, 0.0, 0.0, 0.6]);
            crate::menu::fit_label(
                c,
                &light.caption(),
                32.0,
                SCREEN_H - 78.0,
                40.0,
                SCREEN_W - 260.0,
                WHITE,
                Align::Left,
            );
            c.label(
                format!("{}   {} / {n}", at(&light), reel.at + 1),
                SCREEN_W - 32.0,
                SCREEN_H - 72.0,
                30.0,
                GOLD,
                Align::Right,
            );
            if self.single {
                c.anchor([0.5, 0.0]);
                c.rect(0.0, 0.0, SCREEN_W, 56.0, [0.0, 0.0, 0.0, 0.6]);
                let keys = if self.touch_keys {
                    format!(
                        "Tap a side: photo   Tap the middle: {}   Back: back",
                        save.to_lowercase()
                    )
                } else {
                    format!(
                        "Left / Right: photo   {{X}}: {}   {{B}}: back",
                        save.to_lowercase()
                    )
                };
                c.label(
                    pad::hint(&keys),
                    SCREEN_W / 2.0,
                    12.0,
                    28.0,
                    WHITE,
                    Align::Center,
                );
            }
        }
        if self.single {
            return;
        }
        let c = &mut f.bottom;
        c.anchor([0.5, 0.5]);
        c.label(
            "THE NIGHT IN PHOTOS",
            SCREEN_W / 2.0,
            36.0,
            44.0,
            GOLD,
            Align::Center,
        );
        let (top, row) = rows(n);
        for (i, (h, _)) in photos.iter().enumerate() {
            let y = top + i as f32 * row;
            if i == reel.at {
                c.rect(40.0, y, SCREEN_W - 80.0, row - 6.0, [1.0, 1.0, 1.0, 0.16]);
            }
            let size = (row * 0.55).min(30.0);
            let text_y = y + (row - 6.0 - size) / 2.0;
            let color = if i == reel.at { GOLD } else { WHITE };
            c.label(at(h), 64.0, text_y, size, color, Align::Left);
            crate::menu::fit_label(
                c,
                &h.caption(),
                190.0,
                text_y,
                size,
                SCREEN_W - 260.0,
                color,
                Align::Left,
            );
        }
        let hints = !self.touch_keys;
        for (i, key) in KEYS.into_iter().enumerate() {
            let [x, y, w, h] = key_rect(i);
            c.rect(x, y, w, h, [1.0, 1.0, 1.0, 0.12]);
            let text = match (key, hints) {
                (Key::Back, true) => pad::hint("{B}: Back"),
                (Key::Prev, true) => "Left: Previous".into(),
                (Key::Save, true) => pad::hint(&format!("{{X}}: {save}")),
                (Key::Next, true) => "Right: Next".into(),
                (Key::Back, false) => "Back".into(),
                (Key::Prev, false) => "Previous".into(),
                (Key::Save, false) => save.into(),
                (Key::Next, false) => "Next".into(),
            };
            crate::menu::fit_label(
                c,
                &text,
                x + w / 2.0,
                y + h / 2.0 - 15.0,
                30.0,
                w - 16.0,
                WHITE,
                Align::Center,
            );
        }
    }

    /// The dawn screen's word that the night's photos are there, and on the bottom screen a button to open them.
    pub(super) fn reel_offer(&self, f: &mut Frame) {
        if !self.reel_ready() {
            return;
        }
        let n = self.reel_photos().len();
        if !self.single {
            let c = &mut f.bottom;
            c.anchor([0.5, 0.5]);
            let [x, y, w, h] = OPEN;
            c.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.7]);
            c.rect(x + 3.0, y + 3.0, w - 6.0, h - 6.0, [1.0, 0.85, 0.3, 0.25]);
            let text = if self.taps {
                format!("Night in photos ({n})")
            } else {
                pad::hint(&format!("{{Y}}: night in photos ({n})"))
            };
            crate::menu::fit_label(
                c,
                &text,
                x + w / 2.0,
                y + h / 2.0 - 17.0,
                34.0,
                w - 20.0,
                WHITE,
                Align::Center,
            );
        }
    }
}

/// A calm night a few seconds before dawn, recorded, its player at home with a swarm of 12 round a point beside
/// them that a blast will take down; `won` leaves them standing, else they fall.
#[cfg(test)]
pub(crate) fn last_stand(won: bool) -> (Harvest, Vec<Highlight>, Vec<u8>) {
    let mut h = Harvest::calm(4);
    h.setup = Some(Box::new(super::replay::Setup::night(4)));
    h.record(vec![("game".into(), "test".into())]);
    h.set_takes_highlights(true);
    h.me_mut().kit.weapons.clear();
    h.zombies.clear();
    h.tells.clear();
    h.t = super::dawn() - 3.0;
    let home = h.map.home;
    h.me_mut().pos = home;
    let at = [home[0] + 60.0, home[1]];
    let mut sounds = Vec::new();
    let tick = |h: &mut Harvest| h.update(&Input::default(), 1.0 / 60.0, &mut Vec::new());
    tick(&mut h);
    for i in 0..12 {
        let mut z = super::Zombie::new(
            super::Kind::named("skinny"),
            [at[0] + (i % 4) as f32 * 3.0, at[1] + (i / 4) as f32 * 3.0],
            1.0,
            0.0,
            0.0,
        );
        z.id = 100 + i;
        h.zombies.push(z);
    }
    h.explode(at, 30.0, 50.0, &mut sounds);
    if !won {
        h.me_mut().hp = 0.0;
    }
    let mut ended = None;
    for _ in 0..60 * 30 {
        let flow = tick(&mut h);
        ended = ended.or(flow.ended);
        if ended.is_some() {
            break;
        }
    }
    assert_eq!(ended.map(|r| r.won), Some(won), "the night ends as planned");
    let lights = h.highlights();
    let replay = h.take_replays().pop().expect("a recording");
    (h, lights, replay)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Buttons;

    fn weights() -> Weights {
        Weights {
            count: 3,
            spacing: 10,
            moment: 120,
            kill: 1.0,
            damage: 0.0,
            blast: 2.0,
            blast_min: 5,
            burst: 10.0,
            heavy: 8.0,
            close: 15.0,
            close_hp: 0.2,
            least: 5.0,
        }
    }

    fn kills(n: u32) -> Seen {
        Seen {
            kills: n,
            ..Seen::default()
        }
    }

    /// Plays `ticks` ticks through a scorer, each tick's `seen` from `at`, then ends the night.
    fn play(ticks: u64, won: bool, at: impl Fn(u64) -> Seen) -> Lights {
        let w = weights();
        let mut l = Lights::default();
        for t in 0..ticks {
            let tick = l.begin();
            assert_eq!(tick, t);
            l.add(&w, tick, (t / 60) as u32, at(t));
        }
        l.end(&w, won);
        l
    }

    #[test]
    fn one_blast_through_a_swarm_outranks_kills_scattered_over_the_night() {
        let l = play(6000, true, |t| match t {
            // A kill every half second all night, one at a time.
            _ if t % 30 == 0 && t != 3000 => kills(1),
            3000 => Seen {
                kills: 31,
                blast: 31,
                bursts: 1,
                ..Seen::default()
            },
            _ => Seen::default(),
        });
        let won = l.won();
        let best = won.iter().max_by_key(|h| h.score).expect("highlights");
        assert_eq!(best.tick, 3000);
        assert_eq!(best.caption(), "Scarecrow burst: 31 down in one blast");
        assert!(
            won.iter()
                .all(|h| h.tick == 3000 || h.score < best.score / 4)
        );
    }

    #[test]
    fn picks_keep_their_spacing_and_their_number() {
        let w = weights();
        // A busy moment every 200 ticks, each a little busier than the last.
        let l = play(6000, true, |t| {
            if t % 200 == 50 {
                kills(5 + (t / 200) as u32)
            } else {
                Seen::default()
            }
        });
        let won = l.won();
        assert_eq!(won.len(), w.count);
        for pair in won.windows(2) {
            assert!(pair[1].secs - pair[0].secs >= w.spacing, "{won:?}");
        }
        assert_eq!(won.last().unwrap().tick, 5850, "the busiest is kept");
    }

    #[test]
    fn a_loss_keeps_no_highlights() {
        let l = play(3000, false, |t| {
            if t % 100 == 0 {
                kills(20)
            } else {
                Seen::default()
            }
        });
        assert!(l.won().is_empty() && l.picks().is_empty());
        let l = play(3000, true, |t| {
            if t % 100 == 0 {
                kills(20)
            } else {
                Seen::default()
            }
        });
        assert!(!l.won().is_empty());
    }

    #[test]
    fn quiet_moments_are_never_kept() {
        let l = play(3000, true, |t| {
            if t % 120 == 0 {
                kills(1)
            } else {
                Seen::default()
            }
        });
        assert!(l.won().is_empty());
    }

    #[test]
    fn a_long_fight_takes_few_pictures() {
        let w = weights();
        let mut l = Lights::default();
        let mut pictures = 0;
        for _ in 0..1200 {
            let tick = l.begin();
            if l.add(&w, tick, (tick / 60) as u32, kills(1 + (tick % 3) as u32)) {
                pictures += 1;
            }
        }
        assert!(
            pictures <= 30,
            "{pictures} pictures in 20 seconds of fighting"
        );
    }

    #[test]
    fn a_won_night_keeps_its_blast_in_the_replay_and_shows_it_at_dawn() {
        let (mut h, lights, replay) = last_stand(true);
        assert_eq!(lights.len(), 1, "{lights:?}");
        assert_eq!(lights[0].caption(), "12 down in one blast");
        let r = super::super::replay::Replay::read(&replay).unwrap();
        assert_eq!(r.highlights, lights, "the replay keeps them");

        let press = |h: &mut Harvest, b: Buttons| {
            let input = Input {
                pressed: b,
                ..Input::default()
            };
            h.update(&input, 0.5, &mut Vec::new())
        };
        assert!(!h.in_reel());
        press(&mut h, Buttons::NONE);
        press(&mut h, Buttons::NONE);
        press(&mut h, Buttons::NONE);
        press(&mut h, Buttons::Y);
        assert!(h.in_reel(), "Y opens the photos once the summary is up");
        let mut f = Frame::default();
        h.draw(&mut f, true);
        assert!(
            f.top.cards.is_some() && f.top.shapes.is_empty(),
            "a clean photo has no HUD or caption"
        );
        let mut f = Frame::default();
        h.draw(&mut f, false);
        assert!(!f.top.shapes.is_empty(), "the caption shows over it");
        assert!(press(&mut h, Buttons::X).capture, "X saves it");
        assert!(
            press(&mut h, Buttons::A).ended.is_none() && h.in_reel(),
            "A doesn't start the next night under the photos"
        );
        press(&mut h, Buttons::B);
        assert!(
            !h.in_reel() && matches!(h.phase, Phase::Over { won: true, .. }),
            "B goes back to the summary"
        );
    }

    #[test]
    fn on_one_screen_taps_open_the_photos_then_turn_and_save_them() {
        let (mut h, ..) = last_stand(true);
        (h.single, h.taps) = (true, true);
        let tap = |h: &mut Harvest, x: f32| {
            let input = Input {
                touch: Some([x, SCREEN_H / 2.0]),
                touch_started: true,
                ..Input::default()
            };
            h.update(&input, 0.5, &mut Vec::new())
        };
        for _ in 0..3 {
            h.update(&Input::default(), 0.5, &mut Vec::new());
        }
        assert!(
            !tap(&mut h, SCREEN_W * 0.9).capture && h.in_reel(),
            "a tap opens them"
        );
        assert!(!tap(&mut h, SCREEN_W * 0.1).capture, "a side turns them");
        assert!(tap(&mut h, SCREEN_W / 2.0).capture, "the middle saves");
        let start = Input {
            pressed: Buttons::START,
            ..Input::default()
        };
        h.update(&start, 0.5, &mut Vec::new());
        assert!(
            h.in_reel(),
            "Start doesn't leave the photos for the next night"
        );
    }

    #[test]
    fn a_lost_night_keeps_no_highlights_and_offers_no_photos() {
        let (mut h, lights, replay) = last_stand(false);
        assert!(lights.is_empty());
        let r = super::super::replay::Replay::read(&replay).unwrap();
        assert!(r.highlights.is_empty());
        for _ in 0..20 {
            h.update(
                &Input {
                    pressed: Buttons::Y,
                    ..Input::default()
                },
                0.5,
                &mut Vec::new(),
            );
        }
        assert!(!h.in_reel());
    }

    #[test]
    fn captions_say_what_happened() {
        let h = |f: fn(&mut Highlight)| {
            let mut h = Highlight {
                kills: 9,
                ..Highlight::default()
            };
            f(&mut h);
            h.caption()
        };
        assert_eq!(h(|_| {}), "9 down in 2 seconds");
        assert_eq!(h(|h| h.close = 3), "Escaped with 3 HP");
        assert_eq!(h(|h| h.heavy = 1), "A big one down");
        assert_eq!(h(|h| h.bursts = 1), "A scarecrow bursts");
        assert_eq!(h(|h| h.blast = 6), "6 down in one blast");
    }
}
