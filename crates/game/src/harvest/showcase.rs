//! One sprite placed on a quiet farm and drawn the way the game draws both screens, for the sprite editor.

use crate::fmath as fm;
use crate::{SCREEN_H, SCREEN_W};
use std::f32::consts::{FRAC_PI_2, TAU};

use super::death::{Cause, Death};
use super::juice::{CORPSE_FALL, Corpse};
use super::map::{CellCrop, Stalk, Sway, TILE};
use super::weapons::{Swing, SwingShow};
use super::{FLASH_TIME, HURT_FRAMES, Harvest, Look, map_scale, view_h, view_w, view3d};
use crate::art::{Art, Stand};
use crate::{Canvas, Color};

/// The sprite on show, centered at `pos` with its feet on the ground.
#[derive(Clone)]
pub(super) struct Shown {
    /// Seconds since dusk that the scene is lit as, or as long as it has run.
    pub night: Option<f32>,
    pub frames: Vec<Art>,
    pub stand: Stand,
    pub fps: f32,
    pub pos: [f32; 2],
    /// Whether the player stands beside it, or is left out so the view can come close.
    pub player: bool,
    /// More figures left standing about, each walking in place where it was dropped.
    pub crowd: Vec<(Vec<Art>, [f32; 2])>,
    /// Whether it wears a ready grenade, as a player's walking frames do.
    pub worn: bool,
    /// A sky to stand around the horizon in place of the map's.
    pub sky: Option<Vec<Art>>,
    /// A picture to come up at dawn in place of the game's sun.
    pub sun: Option<Art>,
    /// A light to see it in, in place of the farm's.
    pub light: Option<super::map::Light>,
}

impl Shown {
    pub fn frame(&self, t: f32) -> Art {
        self.frames[(t * self.fps) as usize % self.frames.len()]
    }
}

/// A card's figure for Hurt and Kill: per facing, its standing, flash, hurt and maybe dead frames.
#[derive(Clone)]
pub struct Figure {
    pub stand: [Art; 3],
    pub flash: [Art; 3],
    pub hurt: [Art; 3],
    pub dead: Option<[Art; 3]>,
    pub gibs: usize,
    /// Its own blood color, else effects.txt's.
    pub blood: Option<[u8; 3]>,
}

/// The seed hand-made maps are built with in the editor, so their scatter holds still while editing.
const SEED: u64 = 7;

/// Seconds a killed figure stays gone before it stands again.
const DEAD_TIME: f32 = 3.0;
/// How hard a blast throws a figure it kills, as one half its radius away would.
const BLAST_FLING: f32 = 135.0;

/// The field a crop on show stands in, in tiles: its top, two middles and its bottom down, and wide enough to show
/// the top's frames side by side.
const CROP_ROWS: usize = 4;
const CROP_COLS: usize = 3;

/// Seconds between one swing on show ending and the next starting.
const SWING_REST: f32 = 0.5;

/// The frames of a crop's pieces: its top, its middle and its bottom.
pub type CropPieces = (Vec<Art>, Vec<Art>, Vec<Art>);

/// A crop to stand in the sprite's place: its pieces on the map, its pieces in 3D, and how it sways.
#[derive(Clone, Debug, PartialEq)]
pub struct CropShow {
    pub flat: CropPieces,
    pub standing: CropPieces,
    pub sway: Sway,
    /// Cards each cell's crop stands one above another in 3D.
    pub tall: u8,
}

/// What kills a figure, and how it goes down.
type Killed = (Cause, Death);

pub struct Showcase {
    seed: u64,
    harvest: Harvest,
    /// A hit playing on the figure: what it shows, how it dies if it does, and seconds since.
    strike: Option<(Figure, Option<Killed>, f32)>,
    /// The figure lying dead in its place, as a corpse lies in the game.
    lying: Option<Figure>,
    /// A crop standing in a small field in the sprite's place.
    crop: Option<CropShow>,
    /// The cells the crop's field covers, with what stood on each before.
    under: Vec<(usize, usize, CellCrop)>,
    /// A weapon's swing the sprite plays as from the player, with its frames and how it stands, and seconds since
    /// the last one started.
    swing: Option<(SwingShow, Vec<Art>, Stand, f32)>,
}

impl Showcase {
    pub fn new(seed: u64) -> Self {
        let mut harvest = Harvest::calm(seed);
        harvest.birds.clear();
        let pos = [harvest.map.spawn[0], harvest.map.spawn[1] - 3.0 * TILE];
        harvest.shown = Some(Shown {
            night: None,
            frames: Vec::new(),
            stand: Stand::Figure { lift: 0.0 },
            fps: 6.0,
            pos,
            player: true,
            crowd: Vec::new(),
            worn: false,
            sky: None,
            sun: None,
            light: None,
        });
        Self {
            seed,
            harvest,
            strike: None,
            lying: None,
            crop: None,
            under: Vec::new(),
            swing: None,
        }
    }

    /// Hits the figure as a bullet would: a flash, then its hurt frame.
    pub fn hurt(&mut self, figure: Figure) {
        self.strike = Some((figure, None, 0.0));
    }

    /// Kills the figure as the game does when `cause` puts one down that goes as `death`, then stands it up again.
    pub fn kill(&mut self, figure: Figure, cause: Cause, death: Death) {
        self.strike = Some((figure, Some((cause, death)), 0.0));
    }

    /// Lays the figure down dead in its place, or stands it up again.
    pub fn lie(&mut self, figure: Option<Figure>) {
        self.lying = figure;
    }

    /// What a strike shows at `t`: a frame, nothing once dead, or None when it's over.
    fn struck(figure: &Figure, kill: bool, t: f32) -> Option<Vec<Art>> {
        let front = 0;
        match t {
            t if t < FLASH_TIME => Some(vec![figure.flash[front]]),
            t if kill && t < FLASH_TIME + DEAD_TIME => Some(Vec::new()),
            t if !kill && t < FLASH_TIME + HURT_FRAMES => Some(vec![figure.hurt[front]]),
            _ => None,
        }
    }

    /// Plays the sprite as a weapon's swing from the player, over and over, in place of standing it on its own; None
    /// stands it again.
    pub fn swing(&mut self, show: Option<SwingShow>) {
        if self.swing.as_ref().map(|s| s.0) == show {
            return;
        }
        self.harvest.me_mut().swings.clear();
        self.swing = show.map(|s| (s, Vec::new(), Stand::Figure { lift: 0.0 }, f32::INFINITY));
    }

    /// Shows `frames`, animated at `fps`, standing as `stand`.
    pub fn show(&mut self, frames: Vec<Art>, stand: Stand, fps: f32) {
        let lying = self.lying.is_some().then(Vec::new);
        let struck = self
            .strike
            .as_ref()
            .and_then(|(f, kill, t)| Self::struck(f, kill.is_some(), *t))
            .or(lying);
        let frames = match &mut self.swing {
            Some((_, art, how, _)) => {
                (*art, *how) = (frames, stand);
                Vec::new()
            }
            None if self.crop.is_some() => Vec::new(),
            None => frames,
        };
        if let Some(s) = &mut self.harvest.shown {
            s.frames = struck.unwrap_or(frames);
            s.stand = stand;
            s.fps = fps;
        }
    }

    /// Stands a crop in the sprite's place, in a field `CROP_ROWS` tiles north to south laid as a hand-made map
    /// lays one, or takes it away with None.
    pub fn show_crop(&mut self, crop: Option<CropShow>) {
        let h = &mut self.harvest;
        for (x, y, was) in self.under.drain(..) {
            h.map.set_crop(x, y, was);
        }
        self.crop = crop;
        let (
            Some(CropShow {
                flat: (top, middle, bottom),
                standing: (t3, m3, b3),
                sway,
                tall,
            }),
            Some(s),
        ) = (&self.crop, &h.shown)
        else {
            return;
        };
        let [tx, ty] = s.pos.map(|v| (v / TILE) as usize);
        let (x0, y0) = (
            tx.saturating_sub(CROP_COLS / 2),
            ty.saturating_sub(CROP_ROWS / 2),
        );
        let (x1, y1) = ((x0 + CROP_COLS).min(h.map.w), (y0 + CROP_ROWS).min(h.map.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let (up, down) = (y > y0, y + 1 < y1);
                let flat = super::map::crop_piece((top, middle, bottom), [x, y], up, down);
                let stalk = Stalk::of((t3, m3, b3), [x, y], up, down, *tall, *sway);
                self.under
                    .push((x, y, h.map.set_crop(x, y, (Some(flat), Some(stalk)))));
            }
        }
    }

    /// Shows where the sprite on show wears a ready grenade, for a player's walking frames.
    pub fn wear_grenade(&mut self, on: bool) {
        if let Some(s) = &mut self.harvest.shown {
            s.worn = on;
        }
    }

    /// Stands `sky` around the horizon in place of the map's, and brings `sun` up at dawn in place of the game's.
    pub fn show_sky(&mut self, sky: Option<Vec<Art>>, sun: Option<Art>) {
        if let Some(s) = &mut self.harvest.shown {
            (s.sky, s.sun) = (sky, sun);
        }
    }

    /// Sees the scene in `light` in place of the farm's, or in the farm's again for None.
    pub fn show_light(&mut self, light: Option<super::map::Light>) {
        if let Some(s) = &mut self.harvest.shown {
            s.light = light;
        }
    }

    /// Lights the scene as it is `minutes` after dusk, whatever its own clock says.
    pub fn at_night(&mut self, minutes: f32) {
        if let Some(s) = &mut self.harvest.shown {
            s.night = Some(minutes * 60.0);
        }
    }

    /// How many faces the sprite on show is drawn with in 3D, before those turned from the camera are left out.
    pub fn quads(&self) -> Option<usize> {
        let s = self
            .harvest
            .shown
            .as_ref()
            .filter(|s| !s.frames.is_empty())?;
        Some(view3d::quads(s.frame(self.harvest.t), s.stand))
    }

    /// Shows a hand-made map instead of the quiet farm, or the farm again for None; says why a map can't be built.
    /// The sprite on show moves to the map's spawn.
    pub fn show_map(&mut self, src: Option<&super::map::MapSource>) -> Result<(), String> {
        self.stand_on(match src {
            Some(src) => Harvest::calm_on(SEED, src)?,
            None => Harvest::calm(SEED),
        });
        Ok(())
    }

    /// Shows a patch of the ground `code` as `text`, a `ground.txt` or a farm's, has it, without changing the ground in
    /// use; says why one can't be read.
    pub fn show_ground(&mut self, text: &str, code: u8) -> Result<(), String> {
        let map = super::map::Map::patch(text, code)?;
        let t = self.harvest.t;
        self.stand_on(Harvest::calm_with(SEED, crate::rng::Rng::new(SEED), map));
        self.harvest.t = t;
        Ok(())
    }

    fn stand_on(&mut self, mut harvest: Harvest) {
        harvest.birds.clear();
        let shown = self.harvest.shown.take().map(|s| Shown {
            pos: harvest.map.spawn,
            ..s
        });
        harvest.shown = shown;
        self.harvest = harvest;
        self.under.clear();
    }

    /// Puts the sprite on show, and so the views, over the tile `at`.
    pub fn look_at(&mut self, [x, y]: [usize; 2]) {
        if let Some(s) = &mut self.harvest.shown {
            s.pos = [(x as f32 + 0.5) * TILE, (y as f32 + 0.5) * TILE];
        }
    }

    /// The map from above with its top-left at `cam` in map pixels, `scale` screen pixels to a map pixel, drawn
    /// over the whole canvas.
    pub fn plan(&self, c: &mut Canvas, cam: [f32; 2], scale: f32) {
        self.harvest.world(c, cam, scale, [1.0; 4], false);
    }

    /// Builds the farm again with a barrier on each side just in front of the sprite, or without.
    pub fn barricade(&mut self, on: bool) {
        self.rebuild(on, false);
    }

    /// A new farm from `seed`, with the sprite back near its spawn and a barricade before it if `barricade`.
    pub fn new_farm(&mut self, seed: u64, barricade: bool) {
        self.seed = seed;
        self.rebuild(barricade, true);
    }

    /// Stands the sprite, and so the views, where its middle is at `p` on the canvas of `map(zoom, from)`.
    pub fn place(&mut self, p: [f32; 2], zoom: f32, from: [f32; 2]) {
        if let Some(at) = self.shown_at() {
            let scale = map_scale() * zoom;
            let middle = [SCREEN_W / 2.0, SCREEN_H / 2.0];
            self.walk([0, 1].map(|i| from[i] + (p[i] - middle[i]) / scale - at[i]));
        }
    }

    /// `from`, the middle of `map(zoom, from)`, scrolled `by` of its canvas.
    pub fn scrolled(from: [f32; 2], by: [f32; 2], zoom: f32) -> [f32; 2] {
        [0, 1].map(|i| from[i] + by[i] / (map_scale() * zoom))
    }

    /// Moves the sprite, and so the views, `delta` map pixels, staying on the map.
    pub fn walk(&mut self, delta: [f32; 2]) {
        let (w, h) = (self.harvest.map.width_px(), self.harvest.map.height_px());
        if let Some(s) = &mut self.harvest.shown {
            s.pos = [
                (s.pos[0] + delta[0]).clamp(TILE, w - TILE),
                (s.pos[1] + delta[1]).clamp(TILE, h - TILE),
            ];
        }
    }

    /// The farm from `seed` built again, the sprite kept where it is unless `respawn`, with barriers before it if
    /// `barricade`.
    fn rebuild(&mut self, barricade: bool, respawn: bool) {
        let mut shown = self.harvest.shown.take();
        let mut harvest = Harvest::calm(self.seed);
        harvest.birds.clear();
        if let Some(s) = shown.as_mut().filter(|_| respawn) {
            s.pos = [harvest.map.spawn[0], harvest.map.spawn[1] - 3.0 * TILE];
            s.crowd.clear();
        }
        // A tile toward the camera, one to each side of the line to it.
        let yaw = self.harvest.me().view_yaw;
        let (forward, right) = ([fm::cos(yaw), fm::sin(yaw)], [-fm::sin(yaw), fm::cos(yaw)]);
        if let Some(s) = shown.as_ref().filter(|_| barricade) {
            for side in [-1.0, 1.0] {
                let [x, y] = [0, 1].map(|i| s.pos[i] - forward[i] * TILE + side * right[i] * TILE);
                if x >= 0.0 && y >= 0.0 {
                    harvest
                        .map
                        .barrier((x / TILE) as usize, (y / TILE) as usize);
                }
            }
        }
        harvest.shown = shown;
        (harvest.zoom, harvest.lift) = (self.harvest.zoom, self.harvest.lift);
        harvest.me_mut().view_yaw = yaw;
        self.harvest = harvest;
        self.under.clear();
    }

    /// Leaves a copy of the figure on show standing where it is.
    pub fn drop_copy(&mut self) {
        if let Some(s) = self.harvest.shown.as_mut().filter(|s| !s.frames.is_empty()) {
            s.crowd.push((s.frames.clone(), s.pos));
        }
    }

    /// Takes away the last copy dropped, or every one with `all`.
    pub fn pick_up(&mut self, all: bool) {
        if let Some(s) = &mut self.harvest.shown {
            if all {
                s.crowd.clear();
            } else {
                s.crowd.pop();
            }
        }
    }

    /// How many copies stand about.
    pub fn crowd(&self) -> usize {
        self.harvest.shown.as_ref().map_or(0, |s| s.crowd.len())
    }

    /// Where the sprite on show stands, in map pixels.
    pub fn shown_at(&self) -> Option<[f32; 2]> {
        self.harvest.shown.as_ref().map(|s| s.pos)
    }

    /// Magnifies the 3D view `zoom` times, from a camera raised `lift` tiles.
    pub fn zoom(&mut self, zoom: f32, lift: f32) {
        self.harvest.zoom = zoom;
        self.harvest.lift = lift;
    }

    /// Puts the player beside the sprite, or leaves them out.
    pub fn show_player(&mut self, on: bool) {
        if let Some(s) = &mut self.harvest.shown {
            s.player = on;
        }
    }

    /// Moves the clock on and walks the player around the sprite to look at it from `yaw`, `distance` map pixels away.
    pub fn update(&mut self, dt: f32, yaw: f32, distance: f32) {
        let (forward, right) = ([fm::cos(yaw), fm::sin(yaw)], [-fm::sin(yaw), fm::cos(yaw)]);
        if let Some((figure, kill, t)) = &mut self.strike {
            let before = *t;
            *t += dt;
            let pos = self.harvest.shown.as_ref().map(|s| s.pos);
            if let (Some(pos), Some((cause, death))) = (pos, *kill)
                && before < FLASH_TIME
                && *t >= FLASH_TIME
            {
                let look = Look {
                    walk: figure.stand.map(|a| vec![a]),
                    flash: figure.flash,
                    hurt: figure.hurt,
                    dead: figure.dead,
                    blink: Default::default(),
                    aim: Default::default(),
                    attack: Default::default(),
                    style: Default::default(),
                };
                let (gibs, blood) = (figure.gibs, figure.blood);
                self.harvest.gore(
                    pos,
                    forward,
                    if cause == Cause::Blast {
                        BLAST_FLING
                    } else {
                        0.0
                    },
                    death,
                    [-forward[0], -forward[1]],
                    &look,
                    gibs,
                    blood,
                );
            }
            if Self::struck(figure, kill.is_some(), *t).is_none() {
                self.strike = None;
            }
        }
        let h = &mut self.harvest;
        h.t += dt;
        for f in &mut h.fx {
            f.t += dt;
        }
        h.fx.retain(|f| !f.done());
        h.juice.tick(dt);
        let Some(s) = &h.shown else { return };
        // The lying corpse is laid fresh each frame, so it never sinks; a killed one always moves at first.
        h.juice
            .corpses
            .retain(|c| c.pos != s.pos || c.vel != [0.0; 2]);
        if let Some(f) = &self.lying {
            let dead = f.dead.map(|d| (d, [-forward[0], -forward[1]]));
            h.juice.corpses.push(Corpse {
                art: f.hurt[0],
                style: f.stand[0].style(),
                dead,
                flip: false,
                pos: s.pos,
                z: 0.0,
                vel: [0.0; 2],
                vz: 0.0,
                fall: forward,
                age: CORPSE_FALL,
                spin: 0.0,
                death: Death::Topple,
                air: 0.0,
            });
        }
        // A step to the side keeps a shown player from standing between the camera and the sprite.
        let aside = if s.player { 14.0 } else { 0.0 };
        h.me_mut().pos = [
            s.pos[0] - forward[0] * distance - right[0] * aside,
            s.pos[1] - forward[1] * distance - right[1] * aside,
        ];
        h.me_mut().view_yaw = yaw;
        h.me_mut().aim = forward;
        for s in &mut h.me_mut().swings {
            s.age += dt;
        }
        h.me_mut().swings.retain(|s| s.age < s.life);
        let Some((show, frames, stand, since)) = &mut self.swing else {
            return;
        };
        *since += dt;
        if frames.is_empty() || *since < show.life + SWING_REST {
            return;
        }
        *since = 0.0;
        let fps = h.shown.as_ref().map_or(6.0, |s| s.fps);
        let art = frames[(h.t * fps) as usize % frames.len()];
        let (angle, reach) = match show.sweep {
            true => ([yaw, yaw + TAU], [show.reach; 2]),
            false => ([yaw; 2], [2.0, show.reach]),
        };
        h.me_mut().swings.push(Swing {
            art,
            fade: show.fade,
            age: 0.0,
            life: show.life,
            angle,
            reach,
            stand: Some(*stand),
            smash: show.smash,
        });
    }

    /// The 2.5D view, as on the top screen.
    pub fn top(&self) -> Canvas {
        let scene = view3d::scene(&self.harvest);
        Canvas {
            clear: [scene.fog[0], scene.fog[1], scene.fog[2], 1.0],
            cards: Some(scene),
            ..Default::default()
        }
    }

    /// The map around the sprite, as on the bottom screen, magnified `zoom` times past the game's own scale.
    pub fn map(&self, zoom: f32, from: Option<[f32; 2]>) -> Canvas {
        let mut c = Canvas {
            clear: [0.0, 0.0, 0.0, 1.0],
            ..Default::default()
        };
        let h = &self.harvest;
        let Some(s) = &h.shown else { return c };
        let scale = map_scale() * zoom;
        let at = from.unwrap_or(s.pos);
        let cam = [
            at[0] - view_w() / zoom / 2.0,
            at[1] - 8.0 - view_h() / zoom / 2.0,
        ];
        let wash = view3d::sky(h).wash;
        let tint: Color = [0, 1, 2, 3].map(|i| {
            if i == 3 {
                1.0
            } else {
                1.0 - wash[3] + wash[3] * wash[i]
            }
        });
        h.world(&mut c, cam, scale, tint, false);
        c
    }

    /// Default viewing angle: looking north, as a new run starts.
    pub fn yaw() -> f32 {
        -FRAC_PI_2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art;

    fn figure(dead: bool) -> Figure {
        let a = [art::SKINNY_HURT[0]; 3];
        Figure {
            stand: [art::SKINNY_FRONT[0]; 3],
            flash: a,
            hurt: a,
            dead: dead.then_some(a),
            gibs: 9,
            blood: None,
        }
    }

    #[test]
    fn the_scene_is_lit_by_the_time_set_and_holds_there_while_it_runs() {
        let mut s = Showcase::new(7);
        let fog = |s: &Showcase| view3d::sky(&s.harvest).fog;
        let dusk = fog(&s);
        s.at_night(super::super::night_minutes());
        let dawn = fog(&s);
        assert!(dawn[0] > dusk[0], "warmer by dawn");
        s.at_night(0.0);
        s.harvest.t = super::super::dawn();
        assert_eq!(fog(&s), dusk, "its own clock doesn't move it");
        s.at_night(super::super::night_minutes() - 1.5);
        let late = fog(&s);
        assert!(dusk[0] < late[0] && late[0] < dawn[0], "between the two");
        s.show_map(None).unwrap();
        assert_eq!(fog(&s), late, "and a new farm keeps it");
        let own = super::super::map::Light {
            fog: [[0.5; 3], [0.25; 3]],
            ..Default::default()
        };
        s.show_light(Some(own));
        s.at_night(0.0);
        s.show_map(None).unwrap();
        assert_eq!(
            fog(&s),
            [0.5; 3],
            "a light of its own, which a new farm keeps"
        );
        s.at_night(super::super::night_minutes());
        assert_eq!(fog(&s), [0.25; 3]);
        s.show_light(None);
        assert_eq!(fog(&s), dawn, "and the farm's again");
    }

    #[test]
    fn kill_flashes_leaves_a_corpse_and_stands_again() {
        let mut s = Showcase::new(7);
        let frames = vec![art::SKINNY_FRONT[0]];
        s.show(frames.clone(), Stand::Figure { lift: 0.0 }, 6.0);
        s.kill(figure(true), Cause::Shot, Death::Topple);
        s.update(0.01, Showcase::yaw(), 48.0);
        s.show(frames.clone(), Stand::Figure { lift: 0.0 }, 6.0);
        assert_eq!(
            s.harvest.shown.as_ref().unwrap().frames,
            vec![art::SKINNY_HURT[0]],
            "it flashes first"
        );
        s.update(FLASH_TIME, Showcase::yaw(), 48.0);
        s.show(frames.clone(), Stand::Figure { lift: 0.0 }, 6.0);
        assert!(
            s.harvest.shown.as_ref().unwrap().frames.is_empty(),
            "then it's gone"
        );
        assert_eq!(s.harvest.juice.corpses.len(), 1);
        assert!(
            s.harvest.juice.corpses[0].dead.is_some(),
            "its own dead frames"
        );
        assert!(!s.harvest.juice.particles.is_empty(), "with gibs");
        s.update(DEAD_TIME, Showcase::yaw(), 48.0);
        s.show(frames.clone(), Stand::Figure { lift: 0.0 }, 6.0);
        assert_eq!(
            s.harvest.shown.as_ref().unwrap().frames,
            frames,
            "and stands again"
        );
    }

    #[test]
    fn a_kill_goes_down_as_told_and_only_a_blast_throws_it() {
        for cause in Cause::ALL {
            for death in Death::ALL {
                let mut s = Showcase::new(7);
                s.kill(figure(true), cause, death);
                s.update(FLASH_TIME + 0.01, Showcase::yaw(), 48.0);
                let c = &s.harvest.juice.corpses[0];
                assert_eq!(c.death, death);
                let thrown =
                    death == Death::Flung || (cause, death) == (Cause::Blast, Death::Topple);
                assert_eq!(c.z > 0.0, thrown, "{cause:?} {death:?}");
            }
        }
    }

    #[test]
    fn a_lying_figure_is_a_corpse_that_stays_until_it_stands() {
        let mut s = Showcase::new(7);
        let frames = vec![art::SKINNY_FRONT[0]];
        s.lie(Some(figure(false)));
        for _ in 0..3 {
            s.update(5.0, Showcase::yaw(), 48.0);
        }
        s.show(frames.clone(), Stand::Figure { lift: 0.0 }, 6.0);
        assert!(
            s.harvest.shown.as_ref().unwrap().frames.is_empty(),
            "it isn't standing too"
        );
        assert_eq!(s.harvest.juice.corpses.len(), 1);
        assert_eq!(
            s.harvest.juice.corpses[0].tipped(),
            1.0,
            "tipped flat, as the game leaves one"
        );
        assert_eq!(s.harvest.juice.corpses[0].sunk(), 0.0, "and never sinks");
        s.lie(None);
        s.update(0.01, Showcase::yaw(), 48.0);
        s.show(frames.clone(), Stand::Figure { lift: 0.0 }, 6.0);
        assert!(s.harvest.juice.corpses.is_empty());
        assert_eq!(s.harvest.shown.as_ref().unwrap().frames, frames);
    }

    #[test]
    fn a_players_facing_shows_its_grenade_in_both_views() {
        let mut s = Showcase::new(7);
        s.show_player(false);
        // A sprite with no place of its own wears it where the game picks.
        s.show(vec![art::SKINNY_FRONT[0]], Stand::Figure { lift: 0.0 }, 6.0);
        s.update(0.01, Showcase::yaw(), 48.0);
        let drawn = |s: &Showcase| {
            (
                s.top().cards.unwrap().cards.len(),
                s.map(1.0, None).shapes.len(),
            )
        };
        let bare = drawn(&s);
        s.wear_grenade(true);
        let (cards, shapes) = drawn(&s);
        assert!(
            cards > bare.0 && shapes == bare.1 + 1,
            "{bare:?} then {:?}",
            (cards, shapes)
        );
    }

    #[test]
    fn a_crop_stands_in_a_field_in_the_sprites_place_top_middles_bottom_and_goes_again() {
        let mut s = Showcase::new(7);
        let [tx, ty] = s.shown_at().unwrap().map(|v| (v / TILE) as usize);
        let before: Vec<_> = (ty - 2..ty + 2)
            .map(|y| s.harvest.map.tile(tx, y).1)
            .collect();
        let (top, middle, bottom) = (art::CORN_TOP.to_vec(), vec![art::HAY], vec![art::BARRIER]);
        let sway = Sway {
            degrees: 4.0,
            seconds: 3.5,
        };
        let corn = CropShow {
            flat: (top.clone(), middle.clone(), bottom.clone()),
            standing: (top.clone(), bottom.clone(), bottom.clone()),
            sway,
            tall: 3,
        };
        s.show_crop(Some(corn.clone()));
        s.show(vec![art::CORN_TOP[0]], Stand::Prop { depth: 2.0 }, 6.0);
        assert!(
            s.harvest.shown.as_ref().unwrap().frames.is_empty(),
            "the field stands in its place"
        );
        let column = |s: &Showcase, x: usize| {
            (ty - 2..ty + 2)
                .map(|y| s.harvest.map.tile(x, y).1.unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(column(&s, tx)[1..], [art::HAY, art::HAY, art::BARRIER]);
        let cap = |y| super::super::map::crop_piece((&top, &middle, &bottom), [tx, y], false, true);
        assert_eq!(column(&s, tx)[0], cap(ty - 2), "as a map picks them");
        let standing: Vec<Stalk> = (ty - 2..ty + 2)
            .map(|y| s.harvest.map.standing(tx, y).unwrap())
            .collect();
        let caps: Vec<Art> = (ty - 2..ty + 2).map(cap).collect();
        assert!(
            standing
                .iter()
                .zip(&caps)
                .all(|(k, cap)| (k.lower, k.top, k.tall, k.sway)
                    == ([art::BARRIER; 2], *cap, 3, sway)),
            "3D stands tall crop_3d columns, swaying: {standing:?}"
        );
        s.show_crop(Some(corn));
        assert_eq!(
            s.under.len(),
            CROP_ROWS * CROP_COLS,
            "showing it again lays it once"
        );
        s.show_crop(None);
        assert_eq!(
            (ty - 2..ty + 2)
                .map(|y| s.harvest.map.tile(tx, y).1)
                .collect::<Vec<_>>(),
            before
        );
    }

    /// The cost of a corn field's 3D cards, tall and short, swaying and still:
    /// `cargo test --release -p last-harvest-game --lib -- --ignored sway_cost --nocapture`.
    #[test]
    #[ignore]
    fn sway_cost() {
        let rows: String = (0..54)
            .map(|y| {
                format!(
                    "{}\n",
                    if (2..52).contains(&y) {
                        "c".repeat(72)
                    } else {
                        ".".repeat(72)
                    }
                )
            })
            .collect();
        let src = super::super::map::MapSource::parse(&format!(
            "name Corn\nsize 72 54\nspawn 36 1\nhome 37 1\nground\n{rows}props\n"
        ))
        .unwrap();
        let mut h = Harvest::calm_on(7, &src).unwrap();
        h.me_mut().pos = [36.0 * TILE, 30.0 * TILE];
        let laid: Vec<Option<Stalk>> = (0..h.map.h)
            .flat_map(|y| (0..h.map.w).map(move |x| (x, y)))
            .map(|(x, y)| h.map.standing(x, y))
            .collect();
        for (tall, sway) in [(3, true), (3, false), (1, true), (1, false)] {
            for (i, k) in laid.iter().enumerate() {
                let (x, y) = (i % h.map.w, i / h.map.w);
                let k = k.map(|k| {
                    let short = Stalk {
                        lower: [k.top; 2],
                        ..k
                    };
                    Stalk {
                        tall,
                        sway: if sway { k.sway } else { Sway::default() },
                        ..if tall == 1 { short } else { k }
                    }
                });
                h.map.set_crop(x, y, (h.map.tile(x, y).1, k));
            }
            let n = 400;
            for k in 0..50 {
                h.t = k as f32 * 0.016;
                std::hint::black_box(view3d::scene(&h));
            }
            let start = std::time::Instant::now();
            for k in 0..n {
                h.t = k as f32 * 0.016;
                std::hint::black_box(view3d::scene(&h));
            }
            let ms = start.elapsed().as_secs_f64() * 1000.0 / n as f64;
            println!(
                "tall {tall} sway {sway}: {} cards, {ms:.4} ms a scene",
                view3d::scene(&h).cards.len()
            );
        }
    }

    #[test]
    fn hurt_shows_the_hurt_frame_then_the_walk() {
        let mut s = Showcase::new(7);
        let frames = vec![art::SKINNY_FRONT[0]];
        s.hurt(figure(false));
        s.update(FLASH_TIME + 0.01, Showcase::yaw(), 48.0);
        s.show(frames.clone(), Stand::Figure { lift: 0.0 }, 6.0);
        assert_eq!(
            s.harvest.shown.as_ref().unwrap().frames,
            vec![art::SKINNY_HURT[0]]
        );
        assert!(s.harvest.juice.corpses.is_empty());
        s.update(HURT_FRAMES, Showcase::yaw(), 48.0);
        s.show(frames.clone(), Stand::Figure { lift: 0.0 }, 6.0);
        assert_eq!(s.harvest.shown.as_ref().unwrap().frames, frames);
    }
}
