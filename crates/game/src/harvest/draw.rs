//! Both screens' 2D drawing: the map below, and the HUD, numbers and overlays over the 3D view above.

// Drawing only: nothing here may feed Harvest::update, so std's float functions are fine.
#![allow(clippy::disallowed_methods)]

use crate::strings::{tr, trf};
use std::f32::consts::{PI, TAU};

use super::card::{self, Words};
use super::juice::{self, Tone};
use super::map::TILE;
use super::powerups::{Kind, Zone, book};
use super::reel::Turning;
use super::sight::Mark;
use super::weapons::{BOLT_LIFE, Hazard};
use super::{
    CARD_H, CARD_W, CARD_X, CHOICE_ROW, CHOICE_TOP, Choice, DropKind, Facing, GOLD, Harvest,
    LEVEL_KEYS, LevelKey, PAUSE_CHOICES, PAUSE_ROW, PICK_TIME, PROP_FLASH, Phase, RED, TELL_TIME,
    TURNED, Thrown, WHITE, clock, level_key_shows, map_scale, player_pose, player_worn, view3d,
    worn_corner,
};
use crate::art::Stand;
use crate::art::{self, Art};
use crate::board::{self, Board};
use crate::{Align, Buttons, Canvas, Color, Frame, SCREEN_H, SCREEN_W, pad};

/// Whether a sprite is drawn from above, lying on the ground.
fn lies_flat(a: art::Art) -> bool {
    matches!(a.stand(), Some(Stand::Slab { .. } | Stand::Ground))
}

impl Harvest {
    /// The run's screens; in photo mode, a `clean` frame is the capture, with no guides.
    pub fn draw(&self, f: &mut Frame, clean: bool) {
        if let Some(photo) = self.dawn_photo(true).filter(|_| clean || self.reel_bare()) {
            f.top = photo;
            f.bottom.clear = [0.0, 0.0, 0.0, 1.0];
            return;
        }
        if self.photo.is_some() && !self.photo_by_other() {
            self.photo_frame(f, clean);
        } else {
            self.draw_screens(f);
            self.draw_range(&mut f.top, &mut f.bottom);
            self.reel_keys(f);
        }
        if self.single {
            self.single_frame(f);
        }
    }

    /// The top screen is the 3D view; the bottom is the map, where a tap throws a grenade.
    fn draw_screens(&self, f: &mut Frame) {
        let scene = view3d::scene(self);
        let view_proj = scene.view_proj;
        f.top.clear = [scene.fog[0], scene.fog[1], scene.fog[2], 1.0];
        if let Some(mut photo) = self.dawn_photo(false) {
            f.top.clear = photo.clear;
            f.top.cards = photo.cards.take();
            f.top.anchor([-1.0, -1.0]);
            f.top.rect(
                0.0,
                0.0,
                SCREEN_W,
                SCREEN_H,
                [0.0, 0.0, 0.0, self.dawn_dip()],
            );
        } else {
            self.popups(&mut f.top, &scene);
            self.motes(&mut f.top, &scene);
            f.top.cards = Some(scene);
        }
        f.top.anchor([-1.0, -1.0]);
        self.vignette(&mut f.top);
        self.hud(&mut f.top);
        self.lead_hud(&mut f.top);
        f.top.anchor([0.5, 0.5]);
        self.way_home(&mut f.top, view_proj);
        self.teammates(&mut f.top, view_proj);
        self.barrel_mark(&mut f.top, view_proj);
        self.ticket_mark(&mut f.top, view_proj);
        self.state_marks(&mut f.top, view_proj);
        f.top.anchor([0.5, 0.0]);
        self.banner(&mut f.top);
        f.top.anchor([0.5, 0.5]);
        self.overlays(&mut f.top);
        self.paused_top(&mut f.top);

        let c = &mut f.bottom;
        c.clear = [0.0, 0.0, 0.0, 1.0];
        let tint = self.map_tint();
        // Sight stops counting once the run ends, so the map shows the night as it is.
        let fog = !matches!(self.phase, Phase::Over { .. }) && self.eye().lead.is_none();
        let cam = self.map_camera();
        c.laid_out();
        self.world(c, cam, map_scale(), tint, fog);
        if fog {
            self.view_cone(c, cam);
        }
        self.home_on_map(c, cam, self.canvas);
        self.ticket_on_map(c, cam, self.canvas);
        self.teammates_on_map(c, cam, self.canvas);
        c.anchor([1.0, 1.0]);
        self.grenade_tray(c);
        c.anchor([0.0, 1.0]);
        self.kit_tray(c);
        c.laid_out();
        self.aim_mark(c, cam);
        c.laid_out();
        self.rise_mark(c, cam);
        c.anchor([0.5, 0.5]);
        self.paused_bottom(c);
        self.draw_grave(c);
        if let Phase::LevelUp {
            choices,
            selected,
            t,
            picked,
        } = &self.phase
            && self.eye().lead.is_none()
        {
            let fade = picked.map_or(1.0, |p| 1.0 - p / PICK_TIME);
            c.rect(
                0.0,
                0.0,
                SCREEN_W,
                SCREEN_H,
                [0.0, 0.0, 0.0, 0.6 * (t / 0.2).min(1.0) * fade],
            );
            let how = match (self.banishing, self.favoring, self.taps) {
                (true, ..) => tr("cards.banish_one"),
                (_, true, _) => tr("cards.favor_one"),
                _ if self.by_touch() => tr("cards.offer_touch"),
                (.., true) => &pad::card_hint(tr("cards.offer_tap")),
                (.., false) => &pad::card_hint(tr("cards.offer")),
            };
            c.label(
                how,
                SCREEN_W / 2.0,
                60.0,
                32.0,
                [1.0, 1.0, 1.0, fade],
                Align::Center,
            );
            self.choices(c, choices, *selected, *t, *picked, CHOICE_TOP);
            self.level_keys(c, fade);
            if self.views > 1 && picked.is_some_and(|p| p >= PICK_TIME) {
                c.label(
                    tr("cards.waiting"),
                    SCREEN_W / 2.0,
                    SCREEN_H / 2.0 - 20.0,
                    40.0,
                    WHITE,
                    Align::Center,
                );
            }
        }
    }

    /// Banish, Reroll and Favor under the cards, each with its pad button and how many the run has left. A key that
    /// `tuning.txt` sets to 0 isn't drawn, nor Favor before `favor_level`.
    fn level_keys(&self, c: &mut Canvas, fade: f32) {
        for (key, [x, y, w, h]) in LEVEL_KEYS {
            let (name, pad, left) = match key {
                LevelKey::Banish => (tr("cards.banish"), pad::label(Buttons::L1), self.banishes),
                LevelKey::Reroll => (tr("cards.reroll"), pad::label(Buttons::R1), self.rerolls),
                LevelKey::Favor => (tr("cards.favor"), pad::label(Buttons::Y), self.favors),
            };
            if !level_key_shows(key, self.level) {
                continue;
            }
            let offered = self.uses_offered(left);
            let count = self.uses_label(left);
            let left = if offered { left } else { self.uses_left(left) };
            let a = if left > 0 { fade } else { 0.4 * fade };
            let how = if left > 0 { Board::Plain } else { Board::Off };
            board::draw_as(c, [x, y, w, h], how, key as u32, fade);
            let armed = match key {
                LevelKey::Banish if self.banishing => Some(RED),
                LevelKey::Favor if self.favoring => Some(GOLD),
                _ => None,
            };
            if let Some([r, g, b, _]) = armed {
                c.rect(x, y, w, h, [r, g, b, 0.4 * a]);
            }
            c.label(
                &*pad,
                x + 16.0,
                y + 10.0,
                26.0,
                [1.0, 1.0, 1.0, 0.6 * a],
                Align::Left,
            );
            if offered {
                c.label(
                    tr("offers.ad"),
                    x + w - 16.0,
                    y + 10.0,
                    26.0,
                    [GOLD[0], GOLD[1], GOLD[2], a],
                    Align::Right,
                );
            }
            c.label(
                format!("{name}  {count}"),
                x + w / 2.0,
                y + h / 2.0 - 20.0,
                40.0,
                [WHITE[0], WHITE[1], WHITE[2], a],
                Align::Center,
            );
        }
    }

    /// The sky's wash multiplied into the map's colors: the same look as a translucent layer, without its fill cost.
    pub(super) fn map_tint(&self) -> Color {
        let wash = view3d::sky(self).wash;
        [0, 1, 2, 3].map(|i| {
            if i == 3 {
                1.0
            } else {
                1.0 - wash[3] + wash[3] * wash[i]
            }
        })
    }

    /// Damage numbers over the 3D view, popping up and drifting away.
    fn popups(&self, c: &mut Canvas, scene: &crate::scene3d::CardScene) {
        for p in &self.juice.popups {
            let (rise, pop) = p.rise();
            let Some(([x, y], dist)) = view3d::to_screen(scene.view_proj, p.pos, rise) else {
                continue;
            };
            let size = 30.0 * pop * (3.5 / dist).clamp(0.45, 1.6);
            let a = p.fade();
            let (color, text, k) = match p.tone {
                Tone::Hit => ([0.98, 0.94, 0.8, a], p.value.to_string(), 1.15),
                Tone::Crit => ([1.0, 0.6, 0.16, a], format!("{}!", p.value), 1.55),
                Tone::Hurt => ([1.0, 0.3, 0.22, a], format!("-{}", p.value), 1.25),
                Tone::Heal => ([0.6, 0.95, 0.45, a], format!("+{}", p.value), 1.25),
            };
            c.outlined(&text, x, y, size * k, color, Align::Center);
        }
    }

    /// Collected money arcing up into the XP bar.
    fn motes(&self, c: &mut Canvas, scene: &crate::scene3d::CardScene) {
        let end = [
            SCREEN_W * (self.xp_shown / self.next_xp as f32).clamp(0.0, 1.0),
            7.0,
        ];
        for m in &self.juice.motes {
            let Some((start, _)) = view3d::to_screen(scene.view_proj, m.pos, 8.0) else {
                continue;
            };
            let k = m.age / juice::MOTE_TIME;
            let e = k * k;
            let lift = (k * PI).sin() * 60.0;
            let (x, y) = (
                start[0] + (end[0] - start[0]) * e,
                start[1] + (end[1] - start[1]) * e - lift,
            );
            c.circle(x, y, 7.0 - 3.0 * k, [1.0, 0.9, 0.4, 1.0]);
            c.circle(x, y, 3.0, [1.0, 1.0, 0.9, 1.0]);
        }
    }

    /// Red creeping in from the edges: a flash when hit, and a pulse in time with the heart when nearly dead.
    fn vignette(&self, c: &mut Canvas) {
        let health = self.eye().hp / self.eye().kit.max_hp();
        let low = ((0.35 - health) / 0.35).clamp(0.0, 1.0);
        let beat = (1.0 - (self.heartbeat.max(0.0) / (0.5 + health * 2.0)) * 4.0).max(0.0);
        let hit = if crate::comfort::get().flashes {
            self.juice.hurt / 0.35
        } else {
            0.0
        };
        let a = (low * (0.3 + 0.4 * beat) + hit * 0.5).min(0.9);
        if hit > 0.0 {
            c.rect(0.0, 0.0, SCREEN_W, SCREEN_H, [0.8, 0.05, 0.05, hit * 0.18]);
        }
        if a <= 0.01 {
            return;
        }
        let red = [0.6, 0.0, 0.0, a / 6.0];
        for i in 1..=6 {
            let t = i as f32 * 26.0;
            c.rect(0.0, 0.0, SCREEN_W, t, red);
            c.rect(0.0, SCREEN_H - t, SCREEN_W, t, red);
            c.rect(0.0, t, t, SCREEN_H - 2.0 * t, red);
            c.rect(SCREEN_W - t, t, t, SCREEN_H - 2.0 * t, red);
        }
    }

    fn banner(&self, c: &mut Canvas) {
        let Some(b) = &self.juice.banner else { return };
        let k = (b.age / 0.18).min(1.0);
        let fade = ((b.life - b.age) / 0.4).clamp(0.0, 1.0);
        let color = [b.color[0], b.color[1], b.color[2], b.color[3] * fade];
        if b.big {
            let scale = 16.0 * back_out(k);
            let y = 300.0 - scale * 2.5;
            c.text_centered(y + scale * 0.4, scale, [0.0, 0.0, 0.0, 0.6 * fade], &b.text);
            c.text_centered(y, scale, color, &b.text);
        } else {
            let x = SCREEN_W / 2.0 - (1.0 - back_out(k)) * 500.0;
            c.rect(0.0, 112.0, SCREEN_W, 64.0, [0.0, 0.0, 0.0, 0.45 * fade * k]);
            c.label_fit(
                &b.text,
                x,
                120.0,
                44.0,
                SCREEN_W - 48.0,
                color,
                Align::Center,
            );
        }
    }

    /// Dots along the edges of what the 3D view can see.
    pub(super) fn view_cone(&self, c: &mut Canvas, cam: [f32; 2]) {
        self.view_cone_from(c, cam, self.eye().pos);
    }

    /// The view cone's dots, from a camera standing at `from`.
    pub(super) fn view_cone_from(&self, c: &mut Canvas, cam: [f32; 2], from: [f32; 2]) {
        let half = self.ahead_half();
        let lit = if self.eye().beam > 0.0 {
            [1.0, 1.0, 0.8, 1.0]
        } else {
            [1.0, 0.9, 0.6, 0.8]
        };
        let sight = crate::tuning::tuning().map_sight;
        for edge in [-half, half] {
            let a = self.eye().view_yaw + edge;
            for k in 1..9 {
                let r = k as f32 / 8.0 * sight;
                let (x, y) = (
                    (from[0] + a.cos() * r - cam[0]) * map_scale(),
                    (from[1] - 6.0 + a.sin() * r - cam[1]) * map_scale(),
                );
                c.circle(
                    x,
                    y,
                    5.0,
                    [lit[0], lit[1], lit[2], lit[3] - k as f32 * 0.08],
                );
            }
        }
    }

    /// Grenades ready, bottom right, with the next one filling in.
    fn grenade_tray(&self, c: &mut Canvas) {
        self.grenades_at(c, SCREEN_W - 28.0, SCREEN_H - 6.0, 5.0);
    }

    /// The grenade tray with its right and bottom edges at `right` and `bottom`, each grenade's pixels `k` across.
    pub(super) fn grenades_at(&self, c: &mut Canvas, right: f32, bottom: f32, k: f32) {
        let a = art::GRENADE;
        let slot = a.w() * k + 2.4 * k;
        let most = self.eye().kit.grenades();
        let panel = most * slot + 4.8 * k;
        let top = bottom - a.h() * k - 6.8 * k;
        c.rect(
            right - panel,
            top,
            panel,
            a.h() * k + 6.8 * k,
            [0.0, 0.0, 0.0, 0.6],
        );
        for i in 0..most as usize {
            let x = right - 2.4 * k - (i as f32 + 1.0) * slot;
            let y = bottom - 3.6 * k - a.h() * k;
            let fill = (self.eye().grenades - i as f32).clamp(0.0, 1.0);
            let color = if fill >= 1.0 {
                WHITE
            } else {
                [0.4, 0.4, 0.4, 0.6]
            };
            c.art(a, x, y, k, false, color);
            if fill > 0.0 && fill < 1.0 {
                c.rect(x, y + a.h() * k + 0.8 * k, a.w() * k * fill, k, GOLD);
            }
        }
    }

    /// The weapons and passives carried, bottom left, each with its level.
    fn kit_tray(&self, c: &mut Canvas) {
        self.kit_at(c, 24.0, SCREEN_H - 24.0, 40.0);
    }

    /// The weapons over the passives, left edge `x`, the passives' row ending at `bottom`, icons `size` across.
    pub(super) fn kit_at(&self, c: &mut Canvas, x: f32, bottom: f32, size: f32) {
        let rows: [Vec<(usize, u32)>; 2] = [
            self.eye()
                .kit
                .weapons
                .iter()
                .map(|a| (a.def, a.level))
                .collect(),
            self.eye().kit.passives.clone(),
        ];
        for (r, row) in rows.iter().enumerate() {
            let y = bottom - (2 - r) as f32 * (size + size / 4.0);
            powerup_icons(c, x, y, size, row.iter().copied(), 1.0);
        }
    }

    /// The run's weapons over its passives, at their levels, at the top right of the end screen.
    fn build_panel(&self, c: &mut Canvas, a: f32) {
        let (size, gap) = (40.0, 8.0);
        let x = SCREEN_W - 24.0 - 6.0 * (size + gap) + gap;
        let top = 196.0;
        c.rect(
            x - 8.0,
            top - 8.0,
            SCREEN_W - 16.0 - x + 8.0,
            30.0 + 2.0 * (size + 10.0) + 16.0,
            [0.0, 0.0, 0.0, 0.45 * a],
        );
        c.label(
            tr("over.build"),
            x,
            top,
            24.0,
            [1.0, 1.0, 1.0, 0.6 * a],
            Align::Left,
        );
        let rows = [
            self.eye()
                .kit
                .weapons
                .iter()
                .map(|w| (w.def, w.level))
                .collect::<Vec<_>>(),
            self.eye().kit.passives.clone(),
        ];
        for (r, row) in rows.into_iter().enumerate() {
            powerup_icons(c, x, top + 30.0 + r as f32 * (size + 10.0), size, row, a);
        }
    }

    /// Draws the map and everything on it, with `cam` at the top-left and each art pixel `scale` screen pixels across.
    /// `fog` shows zombies as remembered, other moving things only while in sight, and leaves out bullets, blood,
    /// particles and the dead; terrain and props always show.
    pub(super) fn world(&self, c: &mut Canvas, cam: [f32; 2], scale: f32, tint: Color, fog: bool) {
        let known = |p: [f32; 2]| !fog || self.in_sight(p);
        let shade = |k: Color| [k[0] * tint[0], k[1] * tint[1], k[2] * tint[2], k[3]];
        let lit = shade(WHITE);
        let (view_w, view_h) = (self.canvas[0] / scale, self.canvas[1] / scale);
        let at = |x: f32, y: f32| ((x - cam[0]) * scale, (y - cam[1]) * scale);

        let (tx0, ty0) = ((cam[0] / TILE) as usize, (cam[1] / TILE) as usize);
        let (tx1, ty1) = (
            ((cam[0] + view_w) / TILE).ceil() as usize,
            ((cam[1] + view_h) / TILE).ceil() as usize,
        );
        for ty in ty0..ty1.min(self.map.h) {
            for tx in tx0..tx1.min(self.map.w) {
                let (ground, edges) = self.map.ground_at(tx, ty, self.anim_t());
                let (_, overlay) = self.map.tile(tx, ty);
                let (sx, sy) = at(tx as f32 * TILE, ty as f32 * TILE);
                c.art(ground, sx, sy, scale, false, lit);
                for o in edges.chain(overlay) {
                    c.art(o, sx, sy, scale, false, lit);
                }
            }
        }
        let visible = |x: f32, y: f32, w: f32, h: f32| {
            x + w > cam[0] && x < cam[0] + view_w && y + h > cam[1] && y < cam[1] + view_h
        };
        let stains = self
            .stains
            .iter()
            .filter(|_| !fog)
            .map(|&(a, x, y, [r, g, b])| (a, x, y, [r, g, b, 1.0]));
        for (a, x, y, color) in self
            .map
            .decals
            .iter()
            .map(|&(a, x, y)| (a, x, y, WHITE))
            .chain(stains)
        {
            if visible(x, y, a.w(), a.h()) {
                let (sx, sy) = at(x, y);
                c.art(a, sx, sy, scale, false, shade(color));
            }
        }
        if let Some(s) = self
            .shown
            .as_ref()
            .filter(|s| s.stand == Stand::Ground && !s.frames.is_empty())
        {
            let a = s.frame(self.anim_t());
            let (sx, sy) = at(s.pos[0] - a.w() / 2.0, s.pos[1] - a.h() / 2.0);
            c.art(a, sx, sy, scale, false, lit);
        }
        for t in self.tells.iter().filter(|t| known(t.pos)) {
            let k = (t.t / TELL_TIME).min(1.0);
            let (sx, sy) = at(t.pos[0], t.pos[1]);
            c.circle(sx, sy, (2.0 + 3.0 * k) * scale, [0.2, 0.13, 0.07, 0.8]);
        }
        for z in self
            .burrowed
            .iter()
            .filter(|z| z.rise == 0.0 && known(z.pos) && !self.map.barred_at(z.pos))
        {
            let a = super::effects::effects()
                .mound
                .looping(self.anim_t() + z.id as f32 * 0.37);
            let (sx, sy) = at(z.pos[0] - a.w() / 2.0, z.pos[1] - a.h() + 1.0);
            c.art(a, sx, sy, scale, z.dir[0] < 0.0, lit);
        }
        for p in &self.patches {
            let fade = ((p.life - p.age) / 0.5).clamp(0.0, 1.0);
            match p.hazard {
                Hazard::Tacks => {
                    let a = p.look().looping(self.anim_t());
                    for s in super::weapons::tack_spots(p.pos, p.radius) {
                        let (sx, sy) = at(s[0] - a.w() / 2.0, s[1] - a.h() / 2.0);
                        c.art(a, sx, sy, scale, false, shade([1.0, 1.0, 1.0, fade]));
                    }
                }
                Hazard::Fire => {
                    let fire = super::effects::effects().fire;
                    let a = fire.looping(self.anim_t() + p.pos[0] / fire.fps);
                    let (sx, sy) = at(p.pos[0] - a.w() / 2.0, p.pos[1] - a.h());
                    c.art(a, sx, sy, scale, false, [1.0, 1.0, 1.0, fade]);
                }
                Hazard::Flare => {
                    let (sx, sy) = at(p.pos[0], p.pos[1]);
                    c.circle(sx, sy, p.radius * scale, [1.0, 0.3, 0.2, 0.12 * fade]);
                    let a = super::effects::effects().flare.looping(self.anim_t());
                    let (sx, sy) = at(p.pos[0] - a.w() / 2.0, p.pos[1] - a.h());
                    c.art(a, sx, sy, scale, false, WHITE);
                }
            }
        }
        for corpse in self.juice.corpses.iter().filter(|_| !fog) {
            let fade = match super::death::gone_after(corpse.death) {
                Some(end) => 1.0 - corpse.age / end,
                None => 1.0 - corpse.sunk() / 8.0,
            }
            .max(0.0);
            let a = corpse
                .dead
                .map_or(corpse.art, |(dead, dir)| dead[Facing::of(dir).0.index()]);
            let (sx, sy) = at(corpse.pos[0], corpse.pos[1] - corpse.z - 3.0);
            let turn = if corpse.fall[0] < 0.0 { -1.0 } else { 1.0 };
            let angle = if corpse.z > 0.0 {
                corpse.spin
            } else {
                corpse.tipped() * PI / 2.0 * turn
            };
            c.art_rotated(a, sx, sy, scale, angle, shade([0.8, 0.8, 0.8, fade]));
        }
        for d in self.drops.iter().filter(|d| known(d.pos)) {
            let a = match d.kind {
                DropKind::Money(_) => super::effects::effects().money.once(d.age),
                DropKind::Health => super::effects::effects().health.looping(d.age),
                DropKind::Chest => super::effects::effects().chest.looping(d.age),
            };
            let size = d.size();
            let (sx, sy) = at(d.pos[0] - a.w() * size / 2.0, d.pos[1] - a.h() * size - d.z);
            c.art(a, sx, sy, scale * size, false, lit);
        }

        let shown: Vec<(Mark, f32)> = if fog {
            self.eye().marks.iter().map(|m| (*m, m.fade())).collect()
        } else {
            let live = self
                .zombies
                .iter()
                .enumerate()
                .filter(|&(i, _)| !self.lies_dead(i))
                .map(|(_, z)| z)
                .chain(self.burrowed.iter().filter(|z| z.rise > 0.0));
            live.map(|z| (Mark::of(self, z), 1.0)).collect()
        };
        for (m, fade) in shown.iter().filter(|(m, _)| m.leader || m.boss) {
            let (sx, sy) = at(m.pos[0], m.pos[1]);
            let pulse = 0.35 + 0.25 * (self.anim_t() * 6.0).sin();
            let (r, ring) = if m.boss {
                (16.0, HARVESTER)
            } else {
                (9.0, GOLD)
            };
            c.circle(sx, sy, r * scale, [ring[0], ring[1], ring[2], pulse * fade]);
        }
        // Props, zombies and the player, drawn back to front by where they meet the ground.
        // The last fields are how much of each sprite shows, as zombies still in the ground show only their top,
        // and how bright, as a prop just hit flashes.
        let mut sprites: Vec<(f32, Art, f32, f32, bool, f32, Color)> = Vec::new();
        for p in &self.map.props {
            let a = p.frame(self.anim_t());
            if visible(p.x, p.y, a.w(), a.h()) {
                let b = if p.flash > 0.0 { PROP_FLASH } else { 1.0 };
                sprites.push((p.base, a, p.x, p.y, false, 1.0, [b, b, b, 1.0]));
            }
        }
        for r in &self.barrels {
            let a = if r.flash > 0.0 {
                art::BARREL_FLASH
            } else {
                art::BARREL
            };
            if visible(r.pos[0], r.pos[1], TILE, TILE) {
                sprites.push((
                    r.pos[1] + a.h(),
                    a,
                    r.pos[0],
                    r.pos[1],
                    false,
                    1.0,
                    [1.0; 4],
                ));
            }
        }
        for &(m, fade) in &shown {
            let a = m.art;
            let [r, g, b] = if m.soaked {
                super::juice::soak()
            } else {
                [1.0; 3]
            };
            sprites.push((
                m.pos[1],
                a,
                m.pos[0] - a.w() / 2.0,
                m.pos[1] - a.h() * m.rise + 2.0,
                m.flip,
                m.rise,
                [r, g, b, fade],
            ));
        }
        if let Some(s) = self
            .shown
            .as_ref()
            .filter(|s| s.stand != Stand::Ground && !s.frames.is_empty())
        {
            let a = s.frame(self.anim_t());
            let (x, y) = (s.pos[0] - a.w() / 2.0, s.pos[1] - a.h());
            sprites.push((s.pos[1], a, x, y, false, 1.0, [1.0; 4]));
            if let Some(at) = a.worn_at().filter(|_| s.worn) {
                let [gx, gy] = worn_corner(at, a, false);
                sprites.push((
                    s.pos[1] + 0.01,
                    art::GRENADE_WORN,
                    x + gx,
                    y + gy,
                    false,
                    1.0,
                    [1.0; 4],
                ));
            }
        }
        for b in &self.birds {
            let a = b.art();
            sprites.push((
                b.pos[1],
                a,
                b.pos[0] - a.w() / 2.0,
                b.pos[1] - a.h() - b.z,
                b.flip,
                1.0,
                [1.0; 4],
            ));
        }
        for d in &self.decoys {
            let a = art::SCARECROW;
            sprites.push((
                d.pos[1],
                a,
                d.pos[0] - a.w() / 2.0,
                d.pos[1] - a.h() + 2.0,
                false,
                1.0,
                [1.0; 4],
            ));
        }
        for s in &self.stakes {
            let a = super::effects::effects().stake.looping(s.age);
            sprites.push((
                s.pos[1],
                a,
                s.pos[0] - a.w() / 2.0,
                s.pos[1] - a.h() + 2.0,
                false,
                1.0,
                [1.0; 4],
            ));
        }
        for m in &self.mines {
            let a = m.art();
            let foot = if lies_flat(a) {
                a.h() / 2.0
            } else {
                a.h() - 2.0
            };
            sprites.push((
                m.pos[1],
                a,
                m.pos[0] - a.w() / 2.0,
                m.pos[1] - foot,
                false,
                1.0,
                [1.0; 4],
            ));
        }
        for d in self.players.iter().flat_map(|p| &p.dogs) {
            let a = d.art();
            sprites.push((
                d.pos[1],
                a,
                d.pos[0] - a.w() / 2.0,
                d.pos[1] - a.h() + 2.0 - d.lift(),
                d.heading[0] < 0.0,
                1.0,
                [1.0; 4],
            ));
        }
        for d in self.players.iter().flat_map(|p| &p.drones) {
            let a = d.art();
            sprites.push((
                d.pos[1],
                a,
                d.pos[0] - a.w() / 2.0,
                d.pos[1] - a.h() + 2.0 - d.lift(),
                d.heading[0] < 0.0,
                1.0,
                [1.0; 4],
            ));
        }
        for (i, (p, flip)) in self.crows().into_iter().enumerate() {
            let crow = super::effects::effects().crow;
            let a = crow.looping(self.anim_t() + i as f32 / crow.fps);
            sprites.push((
                p[1],
                a,
                p[0] - a.w() / 2.0,
                p[1] - a.h() - 12.0,
                flip,
                1.0,
                [1.0; 4],
            ));
        }
        for (p, pl) in self
            .players
            .iter()
            .enumerate()
            .filter(|(_, pl)| pl.lead.is_none() && !pl.sunk_away())
        {
            let (facing, flip) = pl.facing;
            let (a, rise) = player_pose(self, p, facing);
            if p != self.viewer || self.shown.as_ref().is_none_or(|s| s.player) {
                let (x, y) = (pl.pos[0] - a.w() / 2.0, pl.pos[1] - a.h() * rise + 2.0);
                sprites.push((pl.pos[1], a, x, y, flip, rise, [1.0; 4]));
                if let Some((at, bright)) = player_worn(self, p, facing) {
                    let [gx, gy] = worn_corner(at, a, flip);
                    sprites.push((
                        pl.pos[1] + 0.01,
                        art::GRENADE_WORN,
                        x + gx,
                        y + gy,
                        flip,
                        1.0,
                        [bright, bright, bright, 1.0],
                    ));
                }
            }
        }
        sprites.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, a, x, y, flip, show, k) in sprites {
            let (sx, sy) = at(x, y);
            c.art_top(
                a,
                sx,
                sy,
                scale,
                flip,
                show,
                [lit[0] * k[0], lit[1] * k[1], lit[2] * k[2], lit[3] * k[3]],
            );
        }
        if super::shapes::on() {
            for (m, fade) in shown.iter().filter(|(m, _)| m.leader || m.soaked) {
                let a = m.art;
                let (sx, top) = at(m.pos[0], m.pos[1] - a.h() * m.rise + 2.0);
                if m.leader {
                    super::shapes::crown(c, sx, top - scale, (8.0 * scale).max(10.0), *fade);
                }
                if m.soaked {
                    super::shapes::drips(
                        c,
                        [
                            sx,
                            top + a.h() * 0.2 * scale,
                            a.w() * scale,
                            a.h() * 0.6 * scale * m.rise,
                        ],
                        (2.0 * scale).max(4.0),
                        self.anim_t() + m.id as f32 * 0.37,
                    );
                }
            }
        }

        let own_shot = super::effects::effects().bullet.shot;
        for b in self.bullets.iter().filter(|_| !fog) {
            let pos = b.drawn();
            let Some(shot) = b.look.map_or(own_shot, |e| e.shot) else {
                let (sx, sy) = at(pos[0], pos[1]);
                let a = b
                    .look
                    .unwrap_or(super::effects::effects().bullet)
                    .looping(b.age);
                c.art_rotated(a, sx, sy, scale, b.vel[1].atan2(b.vel[0]), lit);
                continue;
            };
            let [r, g, bl] = shot.color;
            let tail = shot.tail(pos, b.vel, b.age);
            if let Some(frames) = shot.sprites[super::effects::TRACER] {
                let a = frames[(b.age * 12.0) as usize % frames.len()];
                let length = ((pos[0] - tail[0]).powi(2) + (pos[1] - tail[1]).powi(2)).sqrt();
                let (sx, sy) = at((pos[0] + tail[0]) / 2.0, (pos[1] + tail[1]) / 2.0);
                c.art_rotated(
                    a,
                    sx,
                    sy,
                    scale * length / a.w(),
                    b.vel[1].atan2(b.vel[0]),
                    lit,
                );
                continue;
            }
            // Overlapping dots, close enough at the head to read as one line.
            let n = ((shot.length / (shot.size * 0.35)).ceil() as usize).clamp(4, 32);
            for i in 0..n {
                let k = i as f32 / (n - 1) as f32;
                let (width, bright) = super::effects::Shot::taper(k);
                let (sx, sy) = at(
                    pos[0] + (tail[0] - pos[0]) * k,
                    pos[1] + (tail[1] - pos[1]) * k,
                );
                c.circle(
                    sx,
                    sy,
                    shot.size * width * scale / 2.0,
                    [
                        lit[0] * r * bright,
                        lit[1] * g * bright,
                        lit[2] * bl * bright,
                        lit[3],
                    ],
                );
            }
        }
        for s in self.spits.iter().filter(|s| known(s.pos)) {
            let (sx, sy) = at(s.pos[0], s.pos[1]);
            let [r, g, b] = s.tint();
            c.art_rotated(
                s.art(),
                sx,
                sy,
                scale,
                s.vel[1].atan2(s.vel[0]),
                [lit[0] * r, lit[1] * g, lit[2] * b, lit[3]],
            );
        }
        for fx in &self.fx {
            // Placed by its middle; one on the ground has its foot 6 pixels below its spot, as in the 3D view.
            let up = if fx.ground {
                fx.frame().h() / 2.0 - 6.0
            } else {
                0.0
            };
            let (sx, sy) = at(fx.pos[0], fx.pos[1] - up);
            let [r, g, b] = fx.tint;
            c.art_rotated(
                fx.frame(),
                sx,
                sy,
                scale,
                fx.angle,
                [lit[0] * r, lit[1] * g, lit[2] * b, lit[3] * fx.alpha()],
            );
        }
        for (pl, s) in self
            .players
            .iter()
            .flat_map(|pl| pl.swings.iter().map(move |s| (pl, s)))
        {
            let (angle, r) = s.now();
            let (sx, sy) = at(
                pl.pos[0] + angle.cos() * r,
                pl.pos[1] - 6.0 + angle.sin() * r,
            );
            c.art_rotated(
                s.art,
                sx,
                sy,
                scale,
                angle + super::weapons::SWING_TURN,
                [lit[0], lit[1], lit[2], lit[3] * s.alpha()],
            );
        }
        for b in &self.bolts {
            let fade = 1.0 - b.age / BOLT_LIFE;
            for w in b.points.windows(2) {
                for k in 0..8 {
                    let t = k as f32 / 8.0;
                    let jitter = ((k as f32 * 7.3 + b.age * 90.0).sin()) * 3.0;
                    let (sx, sy) = at(
                        w[0][0] + (w[1][0] - w[0][0]) * t + jitter,
                        w[0][1] + (w[1][1] - w[0][1]) * t - jitter,
                    );
                    c.circle(sx, sy, 1.2 * scale, [0.7, 0.85, 1.0, fade]);
                }
            }
        }
        let bits = self.juice.particles.iter().chain(&self.juice.flung);
        for p in bits.filter(|_| !fog) {
            let s = p.size_now() * scale;
            let (sx, sy) = at(p.pos[0], p.pos[1] - p.z);
            match p.frame() {
                Some(a) => c.art_rotated(a, sx, sy, s / a.w(), 0.0, [1.0, 1.0, 1.0, p.alpha()]),
                None => c.rect(
                    sx - s / 2.0,
                    sy - s / 2.0,
                    s,
                    s,
                    [p.color[0], p.color[1], p.color[2], p.alpha()],
                ),
            }
        }
        if fog {
            self.shade_unseen(c, cam, scale);
        }
        for r in &self.juice.rings {
            let rr = r.now();
            let fade = 1.0 - r.age / r.life;
            for i in 0..32 {
                let a = i as f32 / 32.0 * TAU;
                let (sx, sy) = at(r.center[0] + a.cos() * rr, r.center[1] + a.sin() * rr);
                c.circle(
                    sx,
                    sy,
                    1.5 * scale * fade,
                    [r.color[0], r.color[1], r.color[2], fade],
                );
            }
        }
        for g in &self.thrown {
            let (p, lift) = g.at();
            let k = (g.t / crate::tuning::tuning().grenade_flight).min(1.0);
            let (gx, gy) = at(p[0], p[1]);
            c.circle(gx, gy, (2.0 + 2.0 * k) * scale, [0.0, 0.0, 0.0, 0.4]);
            let (sx, sy) = at(p[0], p[1] - 6.0 - lift);
            c.art_rotated(g.art(), sx, sy, scale, g.t * 12.0, lit);
            if g.kind != Thrown::Grenade {
                continue;
            }
            for i in 0..8 {
                let a = g.t * 3.0 + i as f32 / 8.0 * TAU;
                let rr = crate::tuning::tuning().grenade_radius * (1.15 - 0.15 * k);
                let (sx, sy) = at(g.to[0] + a.cos() * rr, g.to[1] + a.sin() * rr);
                c.circle(sx, sy, 1.5 * scale, [1.0, 0.25, 0.15, 0.85]);
            }
        }
    }

    fn overlays(&self, c: &mut Canvas) {
        match &self.phase {
            Phase::Playing => {}
            Phase::LevelUp { .. } if self.eye().lead.is_some() => {}
            Phase::LevelUp {
                choices,
                selected,
                t,
                picked,
            } => {
                let fade = picked.map_or(1.0, |p| 1.0 - p / PICK_TIME);
                c.rect(
                    0.0,
                    0.0,
                    SCREEN_W,
                    SCREEN_H,
                    [0.0, 0.0, 0.0, 0.55 * (t / 0.2).min(1.0) * fade],
                );
                if self.glory > 0.0 {
                    c.rect(
                        0.0,
                        0.0,
                        SCREEN_W,
                        SCREEN_H,
                        [1.0, 0.9, 0.6, self.glory / 0.25 * 0.5],
                    );
                }
                // Embers drifting up behind the title.
                for i in 0..24 {
                    let seed = i as f32 * 12.9898;
                    let x = (seed.sin() * 43758.545).fract().abs() * SCREEN_W;
                    let y = SCREEN_H
                        - ((t * (40.0 + i as f32 * 7.0) + seed * 50.0) % (SCREEN_H + 40.0));
                    c.circle(
                        x,
                        y,
                        3.0 + (i % 3) as f32 * 2.0,
                        [1.0, 0.8, 0.3, 0.5 * fade],
                    );
                }
                let scale = 12.0 * back_out((t / 0.3).min(1.0)) + (t * 4.0).sin() * 0.4;
                c.text_centered(
                    150.0 - (scale - 12.0) * 2.5,
                    scale,
                    [GOLD[0], GOLD[1], GOLD[2], fade],
                    tr("cards.level_up"),
                );
                self.choices(c, choices, *selected, *t, *picked, 270.0);
                let keys: Vec<String> = [
                    (tr("cards.banish_key"), self.banishes, LevelKey::Banish),
                    (tr("cards.reroll_key"), self.rerolls, LevelKey::Reroll),
                    (tr("cards.favor_key"), self.favors, LevelKey::Favor),
                ]
                .into_iter()
                .filter(|k| level_key_shows(k.2, self.level))
                .map(|(name, left, _)| {
                    trf("cards.left", &[&pad::hint(name), &self.uses_left(left)])
                })
                .collect();
                c.label(
                    self.uses_hint().unwrap_or_else(|| keys.join("      ")),
                    SCREEN_W / 2.0,
                    716.0,
                    26.0,
                    [1.0, 1.0, 1.0, 0.7 * fade],
                    Align::Center,
                );
            }
            Phase::Over { t, won } => {
                // A death waits for the player to climb back out before the summary shows.
                let t = if *won { *t } else { t - TURNED };
                if t <= 0.0 {
                    return;
                }
                let k = (t / 0.6).min(1.0);
                c.rect(0.0, 0.0, SCREEN_W, SCREEN_H, [0.0, 0.0, 0.0, 0.6 * k]);
                self.reel_caption(c, k);
                c.anchor([0.5, 0.5]);
                let (title, color) = if *won {
                    (tr("over.home"), GOLD)
                } else {
                    (tr("over.turned"), RED)
                };
                let scale = 16.0 * back_out(k);
                // The middle stays clear, where the turned player stands, with the damage table to its left.
                let (title_y, line_y) = (130.0, 560.0);
                c.text_centered(title_y - scale * 2.5, scale, color, title);
                let a = ((t - 0.5) / 0.4).clamp(0.0, 1.0);
                self.damage_table(c, a);
                self.build_panel(c, a);
                let line = if self.t >= super::dawn() {
                    let past = clock(self.t - super::dawn());
                    let key = if *won {
                        "over.home_past"
                    } else {
                        "over.lasted_past"
                    };
                    trf(key, &[&past, &self.level, &self.kills])
                } else {
                    trf("over.survived", &[&clock(self.t), &self.level, &self.kills])
                };
                c.label(
                    line,
                    SCREEN_W / 2.0,
                    line_y,
                    40.0,
                    [1.0, 1.0, 1.0, a],
                    Align::Center,
                );
                if self.daily.is_some() && crate::daily::off_the_board() {
                    crate::menu::fit_label(
                        c,
                        tr("daily.not_posted"),
                        SCREEN_W / 2.0,
                        line_y + 46.0,
                        26.0,
                        SCREEN_W - 48.0,
                        [GOLD[0], GOLD[1], GOLD[2], a],
                        Align::Center,
                    );
                }
                let (keys_y, keys_size) = if self.views > 1 {
                    (line_y + 52.0, 28.0)
                } else {
                    (line_y + 80.0, 32.0)
                };
                let mut keys = tr("over.keys").to_string();
                if self.credit_link() {
                    keys += "      ";
                    keys += tr("credit.key");
                }
                if self.by_touch() {
                    self.draw_over_keys(c, a);
                } else {
                    crate::menu::fit_label(
                        c,
                        &pad::menu_hint(&keys),
                        SCREEN_W / 2.0,
                        keys_y,
                        keys_size,
                        SCREEN_W - 48.0,
                        [1.0, 1.0, 1.0, 0.7 * a],
                        Align::Center,
                    );
                }
                if self.views > 1 {
                    let mut seats: Vec<usize> = (0..self.players.len()).collect();
                    seats.sort_by_key(|&p| self.number(p));
                    let each = seats.into_iter().map(|p| {
                        let (kills, useful) = self.juice.tally.sum(p);
                        let b = self.juice.tally.book(p);
                        let led = if b.led > 0.0 {
                            format!("  {}", trf("over.led", &[&clock(b.led), &b.bites]))
                        } else {
                            String::new()
                        };
                        let damage = grouped(useful.round() as u64);
                        trf("over.each", &[&self.number(p), &kills, &damage]) + &led
                    });
                    for (k, line) in each.enumerate() {
                        c.label(
                            line,
                            SCREEN_W / 2.0,
                            line_y + 92.0 + k as f32 * 28.0 * crate::comfort::text(24.0) / 24.0,
                            24.0,
                            [1.0, 1.0, 1.0, a],
                            Align::Center,
                        );
                    }
                }
                let names: Vec<&str> = self
                    .newly
                    .iter()
                    .map(|&i| book().defs[i].name.show())
                    .collect();
                let news = [
                    (!names.is_empty()).then(|| trf("over.found", &[&names.join(", ")])),
                    match self.ready {
                        0 => None,
                        1 => Some(tr("over.ready_one").to_string()),
                        n => Some(trf("over.ready_many", &[&n])),
                    },
                    self.opened.clone(),
                    self.credit.clone(),
                ];
                for (k, line) in news.into_iter().flatten().enumerate() {
                    let y = line_y - 80.0 - k as f32 * 48.0;
                    crate::menu::fit_label(
                        c,
                        &line,
                        SCREEN_W / 2.0,
                        y,
                        34.0,
                        SCREEN_W - 48.0,
                        [GOLD[0], GOLD[1], GOLD[2], a],
                        Align::Center,
                    );
                }
            }
        }
    }

    /// The run's damage and damage a second by weapon, most first, then the whole run's, faded in by `a`.
    fn damage_table(&self, c: &mut Canvas, a: f32) {
        let tally = &self.juice.tally;
        let rows = tally.rows(self.viewer);
        let size = 24.0;
        let k = crate::comfort::text(size) / size;
        let (x, top, row_h) = (24.0, 196.0, 26.0 * k);
        let (damage_x, dps_x) = (x + 290.0 * k, x + 410.0 * k);
        let lines = rows.len() as f32 + 2.0;
        c.rect(
            x - 8.0,
            top - 8.0,
            dps_x - x + 16.0,
            lines * row_h + 16.0,
            [0.0, 0.0, 0.0, 0.45 * a],
        );
        let dim = [1.0, 1.0, 1.0, 0.6 * a];
        c.label(tr("over.damage"), damage_x, top, size, dim, Align::Right);
        c.label(tr("over.per_second"), dps_x, top, size, dim, Align::Right);
        let line = |c: &mut Canvas, i: usize, name: &str, damage: f32, dps: f32, color: Color| {
            let y = top + (i as f32 + 1.0) * row_h;
            let damage = grouped(damage.round() as u64);
            let room = damage_x - x - 12.0 - crate::fit::text_width(&damage, size * k);
            c.label_fit(name, x, y, size, room, color, Align::Left);
            c.label(damage, damage_x, y, size, color, Align::Right);
            c.label(per_second(dps), dps_x, y, size, color, Align::Right);
        };
        let white = [1.0, 1.0, 1.0, a];
        for (i, r) in rows.iter().enumerate() {
            let name =
                r.by.map_or(tr("over.thrown"), |d| book().defs[d].name.show());
            line(c, i, name, r.damage, r.dps, white);
        }
        line(
            c,
            rows.len(),
            tr("over.whole"),
            tally.total(self.viewer),
            tally.dps(self.viewer),
            [GOLD[0], GOLD[1], GOLD[2], a],
        );
    }

    /// While X is held, a crosshair on the barrel the aimed weapons are going for.
    fn barrel_mark(&self, c: &mut Canvas, view_proj: glam::Mat4) {
        let Some(d) = self
            .barrel_reach()
            .filter(|_| self.targeting)
            .and_then(|reach| self.barrel_ahead(reach))
        else {
            return;
        };
        let Some(([x, y], dist)) = view3d::to_screen(
            view_proj,
            [self.eye().pos[0] + d[0], self.eye().pos[1] + d[1]],
            8.0,
        ) else {
            return;
        };
        let r = (90.0 / dist).clamp(18.0, 60.0) * (1.0 + 0.1 * (self.t * 10.0).sin());
        let red = [1.0, 0.3, 0.2, 0.9];
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
            let (cx, cy) = (x + dx * r, y + dy * r);
            let (w, h) = if dx != 0.0 {
                (r * 0.6, 5.0)
            } else {
                (5.0, r * 0.6)
            };
            c.rect(cx - w / 2.0, cy - h / 2.0, w, h, red);
        }
        c.circle(x, y, 5.0, red);
    }

    /// After dawn, where the farmhouse is: over it when it's in view, else at the edge it lies past.
    fn way_home(&self, c: &mut Canvas, view_proj: glam::Mat4) {
        if self.t < super::dawn() || !matches!(self.phase, Phase::Playing | Phase::LevelUp { .. }) {
            return;
        }
        let d = [
            self.map.home[0] - self.eye().pos[0],
            self.map.home[1] - self.eye().pos[1],
        ];
        let far = format!("{:.0}m", (d[0] * d[0] + d[1] * d[1]).sqrt() / TILE);
        let pulse = [
            GOLD[0],
            GOLD[1],
            GOLD[2],
            0.75 + 0.25 * (self.t * 5.0).sin(),
        ];
        let [x0, y0, x1, y1] = self.seen_box();
        let shown = view3d::to_screen(view_proj, self.map.home, 30.0).filter(|([x, y], _)| {
            (x0 + 60.0..x1 - 60.0).contains(x) && (y0 + 120.0..y1).contains(y)
        });
        if let Some(([x, y], _)) = shown {
            c.label(
                trf("run.home", &[&far]),
                x,
                y - 40.0,
                34.0,
                pulse,
                Align::Center,
            );
            c.label("v", x, y - 6.0, 34.0, pulse, Align::Center);
            return;
        }
        let (fwd, right) = (
            [self.eye().view_yaw.cos(), self.eye().view_yaw.sin()],
            [-self.eye().view_yaw.sin(), self.eye().view_yaw.cos()],
        );
        let (ahead, side) = (
            d[0] * fwd[0] + d[1] * fwd[1],
            d[0] * right[0] + d[1] * right[1],
        );
        if ahead < 0.0 && side.abs() < -ahead {
            c.anchor([0.5, 1.0]);
            c.label(
                trf("run.home_behind", &[&far, &pad::label(Buttons::B)]),
                SCREEN_W / 2.0,
                SCREEN_H - 70.0,
                34.0,
                pulse,
                Align::Center,
            );
        } else if side > 0.0 {
            c.anchor([1.0, 0.0]);
            c.label(
                trf("run.home_right", &[&far]),
                SCREEN_W - 24.0,
                140.0,
                34.0,
                pulse,
                Align::Right,
            );
        } else {
            c.anchor([0.0, 0.0]);
            c.label(
                trf("run.home_left", &[&far]),
                24.0,
                140.0,
                34.0,
                pulse,
                Align::Left,
            );
        }
        c.anchor([0.5, 0.5]);
    }

    /// What the view being drawn shows of the 1024x768 drawing laid out in its middle, as [left, top, right, bottom]:
    /// more than the screen in a view that isn't 4:3.
    fn seen_box(&self) -> [f32; 4] {
        let [ex, ey] = [
            (self.canvas[0] - SCREEN_W) / 2.0,
            (self.canvas[1] - SCREEN_H) / 2.0,
        ];
        [-ex, -ey, SCREEN_W + ex, SCREEN_H + ey]
    }

    /// Each other player's number over them in the view ahead, or at the edge they lie past when out of sight.
    fn teammates(&self, c: &mut Canvas, view_proj: glam::Mat4) {
        let (fwd, right) = (
            [self.eye().view_yaw.cos(), self.eye().view_yaw.sin()],
            [-self.eye().view_yaw.sin(), self.eye().view_yaw.cos()],
        );
        for (p, pl) in self
            .players
            .iter()
            .enumerate()
            .filter(|&(p, pl)| p != self.viewer && !pl.picking() && !pl.sunk_away())
        {
            let color = if pl.alive() { WHITE } else { RED };
            let name = self.teammate_name(p);
            let [x0, y0, x1, y1] = self.seen_box();
            let shown =
                view3d::to_screen(view_proj, pl.pos, pl.tall() + 7.0).filter(|([x, y], _)| {
                    (x0 + 40.0..x1 - 40.0).contains(x) && (y0 + 60.0..y1 - 40.0).contains(y)
                });
            if let Some(([x, y], _)) = shown {
                c.label(name, x, y - 30.0, 30.0, color, Align::Center);
                continue;
            }
            let d = [pl.pos[0] - self.eye().pos[0], pl.pos[1] - self.eye().pos[1]];
            let (ahead, side) = (
                d[0] * fwd[0] + d[1] * fwd[1],
                d[0] * right[0] + d[1] * right[1],
            );
            let far = format!("{:.0}m", (d[0] * d[0] + d[1] * d[1]).sqrt() / TILE);
            let y = 200.0 + p as f32 * 44.0;
            if ahead < 0.0 && side.abs() < -ahead {
                c.anchor([0.5, 0.0]);
                c.label(
                    trf("run.mate_behind", &[&name, &far]),
                    SCREEN_W / 2.0,
                    70.0 + p as f32 * 36.0,
                    30.0,
                    color,
                    Align::Center,
                );
            } else if side > 0.0 {
                c.anchor([1.0, 0.0]);
                c.label(
                    format!("{name}  {far}  >"),
                    SCREEN_W - 24.0,
                    y,
                    30.0,
                    color,
                    Align::Right,
                );
            } else {
                c.anchor([0.0, 0.0]);
                c.label(
                    format!("<  {name}  {far}"),
                    24.0,
                    y,
                    30.0,
                    color,
                    Align::Left,
                );
            }
            c.anchor([0.5, 0.5]);
        }
    }

    /// A teammate's number, and with shapes for colors on, DOWN beside it while they're down, as red says otherwise.
    fn teammate_name(&self, p: usize) -> String {
        if self.players[p].alive() || !super::shapes::on() {
            trf("run.mate", &[&self.number(p)])
        } else {
            trf("run.mate_down", &[&self.number(p)])
        }
    }

    /// Each other player's number on a map `size` pixels across and down, pinned to the edge when they're off it.
    pub(super) fn teammates_on_map(&self, c: &mut Canvas, cam: [f32; 2], [w, h]: [f32; 2]) {
        for (p, pl) in self
            .players
            .iter()
            .enumerate()
            .filter(|&(p, pl)| p != self.viewer && !pl.picking() && !pl.sunk_away())
        {
            let x = ((pl.pos[0] - cam[0]) * map_scale()).clamp(30.0, w - 30.0);
            let y = ((pl.pos[1] - cam[1]) * map_scale()).clamp(60.0, h - 30.0);
            c.label(
                self.teammate_name(p),
                x,
                y - 44.0,
                28.0,
                if pl.alive() { WHITE } else { RED },
                Align::Center,
            );
        }
    }

    /// After dawn, the farmhouse's step on the map, pinned to the edge when it's off the map.
    pub(super) fn home_on_map(&self, c: &mut Canvas, cam: [f32; 2], [w, h]: [f32; 2]) {
        if self.t < super::dawn() {
            return;
        }
        let x = ((self.map.home[0] - cam[0]) * map_scale()).clamp(40.0, w - 40.0);
        let y = ((self.map.home[1] - cam[1]) * map_scale()).clamp(40.0, h - 40.0);
        let pulse = 0.5 + 0.4 * (self.anim_t() * 5.0).sin();
        c.circle(
            x,
            y,
            14.0 * map_scale() / 2.0,
            [GOLD[0], GOLD[1], GOLD[2], pulse * 0.5],
        );
        c.circle(
            x,
            y,
            5.0 * map_scale() / 2.0,
            [GOLD[0], GOLD[1], GOLD[2], 1.0],
        );
        c.label(tr("run.home_mark"), x, y - 52.0, 30.0, GOLD, Align::Center);
    }

    /// While the truck driver holds a collection ticket, a coin bobbing over his head.
    fn ticket_mark(&self, c: &mut Canvas, view_proj: glam::Mat4) {
        if !matches!(self.phase, Phase::Playing | Phase::LevelUp { .. }) {
            return;
        }
        let Some(at) = self.ticket() else { return };
        let Some(([x, y], dist)) =
            view3d::to_screen(view_proj, at, 30.0 + 2.0 * (self.t * 4.0).sin())
        else {
            return;
        };
        let a = super::effects::effects().money.once(10.0);
        let scale = (10.0 / dist).clamp(3.0, 6.0);
        c.circle(
            x,
            y,
            a.w() * scale,
            [
                GOLD[0],
                GOLD[1],
                GOLD[2],
                0.25 + 0.15 * (self.t * 5.0).sin(),
            ],
        );
        c.art(
            a,
            x - a.w() * scale / 2.0,
            y - a.h() * scale / 2.0,
            scale,
            false,
            WHITE,
        );
    }

    /// While the truck driver holds a collection ticket, where he stands on the map, pinned to the edge when off it.
    pub(super) fn ticket_on_map(&self, c: &mut Canvas, cam: [f32; 2], [w, h]: [f32; 2]) {
        let Some(at) = self.ticket() else { return };
        let x = ((at[0] - cam[0]) * map_scale()).clamp(40.0, w - 40.0);
        let y = ((at[1] - cam[1]) * map_scale()).clamp(40.0, h - 40.0);
        let pulse = 0.5 + 0.4 * (self.anim_t() * 5.0).sin();
        c.circle(
            x,
            y,
            14.0 * map_scale() / 2.0,
            [GOLD[0], GOLD[1], GOLD[2], pulse * 0.5],
        );
        c.circle(x, y, 5.0 * map_scale() / 2.0, GOLD);
        let a = super::effects::effects().money.once(10.0);
        c.art(
            a,
            x - a.w() * map_scale() / 2.0,
            y - 30.0 - a.h() * map_scale() / 2.0,
            map_scale(),
            false,
            WHITE,
        );
    }

    /// Start's pause: the run's numbers over the dimmed view.
    fn paused_top(&self, c: &mut Canvas) {
        if self.menu.is_none() && !self.photo_by_other() {
            return;
        }
        c.rect(0.0, 0.0, SCREEN_W, SCREEN_H, [0.0, 0.0, 0.0, 0.6]);
        c.text_centered(250.0, 16.0, WHITE, tr("title.paused"));
        if self.views > 1 {
            c.label(
                self.paused_line(),
                SCREEN_W / 2.0,
                340.0,
                40.0,
                GOLD,
                Align::Center,
            );
        }
        let line = trf("run.status", &[&clock(self.t), &self.level, &self.kills]);
        c.label(line, SCREEN_W / 2.0, 420.0, 40.0, WHITE, Align::Center);
    }

    /// Who holds the night still in co-op, and what for.
    fn paused_line(&self) -> String {
        let key = if self.photo.is_some() {
            "run.photo_by"
        } else {
            "run.paused_by"
        };
        trf(key, &[&self.number(self.paused_by)])
    }

    /// Start's pause choices, in the rows the level-up cards use so a tap lands the same way.
    fn paused_bottom(&self, c: &mut Canvas) {
        let Some(at) = self.menu.or(self.photo_by_other().then_some(0)) else {
            return;
        };
        c.rect(0.0, 0.0, SCREEN_W, SCREEN_H, [0.0, 0.0, 0.0, 0.6]);
        if self.paused_by != self.viewer {
            c.text_centered(250.0, 16.0, WHITE, tr("title.paused"));
            c.label(
                self.paused_line(),
                SCREEN_W / 2.0,
                360.0,
                40.0,
                GOLD,
                Align::Center,
            );
            return;
        }
        let how = pad::menu_hint(if self.by_touch() {
            tr("run.resume_touch")
        } else if self.taps {
            tr("run.resume_tap")
        } else {
            tr("run.resume_key")
        });
        c.label(how, SCREEN_W / 2.0, 60.0, 32.0, WHITE, Align::Center);
        for (i, name) in PAUSE_CHOICES.iter().enumerate() {
            let (x, y, w, h) = (
                212.0,
                CHOICE_TOP + i as f32 * PAUSE_ROW,
                600.0,
                PAUSE_ROW - 20.0,
            );
            let on = i == at;
            board::draw(c, [x, y, w, h], Board::on(on));
            c.label(
                tr(name),
                SCREEN_W / 2.0,
                y + h / 2.0 - 26.0,
                48.0,
                if on { GOLD } else { WHITE },
                Align::Center,
            );
        }
        if self.takes_notes {
            crate::note::draw_open(c);
        }
    }

    fn hud(&self, c: &mut Canvas) {
        // XP across the top, with a bright leading edge; it flashes while full.
        c.anchor([-1.0, 0.0]);
        let k = (self.xp_shown / self.next_xp as f32).clamp(0.0, 1.0);
        c.rect(0.0, 0.0, SCREEN_W, 14.0, [0.0, 0.0, 0.0, 0.6]);
        let glint = (1.0 - self.chain.0 / 0.15).max(0.0);
        let bar = if self.leveling > 0.0 && (self.juice.clock * 16.0).sin() > 0.0 {
            WHITE
        } else {
            [
                GOLD[0],
                GOLD[1] + (1.0 - GOLD[1]) * glint,
                GOLD[2] + (1.0 - GOLD[2]) * glint,
                1.0,
            ]
        };
        c.rect(0.0, 0.0, SCREEN_W * k, 14.0, bar);
        if k > 0.01 && k < 1.0 {
            c.rect(SCREEN_W * k - 8.0, 0.0, 8.0, 14.0, [1.0, 1.0, 0.85, 0.9]);
        }
        // Health, with a pale chunk trailing what was just lost; it throbs when low.
        c.anchor([0.0, 0.0]);
        let (bx, by, bw, bh) = (24.0, 30.0, 240.0, 22.0);
        let max = self.eye().kit.max_hp();
        c.rect(bx - 3.0, by - 3.0, bw + 6.0, bh + 6.0, [0.0, 0.0, 0.0, 0.7]);
        c.rect(
            bx,
            by,
            bw * (self.hp_shown / max).clamp(0.0, 1.0),
            bh,
            [1.0, 0.9, 0.8, 0.85],
        );
        let health = self.eye().hp / max;
        let throb = if health < 0.3 {
            0.5 + 0.5 * (self.juice.clock * 10.0).sin()
        } else {
            0.0
        };
        c.rect(
            bx,
            by,
            bw * health.clamp(0.0, 1.0),
            bh,
            [RED[0] + 0.15 * throb, RED[1] + 0.1 * throb, RED[2], 1.0],
        );
        if self.range.is_none() {
            c.outlined(
                &trf("run.level", &[&self.level]),
                bx - 2.0,
                by + 30.0,
                38.0,
                BONE,
                Align::Left,
            );
        }
        c.anchor([0.5, 0.0]);
        if self.range.is_some() {
        } else if self.t >= super::dawn() {
            c.outlined(
                &trf("run.dawn_clock", &[&clock(self.t - super::dawn())]),
                SCREEN_W / 2.0,
                22.0,
                56.0,
                HARVESTER,
                Align::Center,
            );
            c.label(
                trf(
                    "run.fury",
                    &[&format_args!("{:.0}", (self.fury - 1.0) * 100.0)],
                ),
                SCREEN_W / 2.0,
                96.0,
                30.0,
                HARVESTER,
                Align::Center,
            );
        } else {
            c.outlined(
                &clock(self.t),
                SCREEN_W / 2.0,
                22.0,
                56.0,
                BONE,
                Align::Center,
            );
        }
        c.anchor([1.0, 0.0]);
        let bump = 1.0 + 0.35 * (1.0 - self.kill_bump / 0.15).max(0.0);
        let count = grouped(self.kills.into());
        let size = 48.0 * bump;
        let y = 22.0 - 12.0 * (bump - 1.0);
        c.outlined(&count, SCREEN_W - 24.0, y, size, BONE, Align::Right);
        let left = SCREEN_W - 40.0 - crate::fit::text_width(&count, crate::comfort::text(size));
        skull(c, left - 9.0 * 4.0, 32.0, 4.0);
    }

    /// What the reels throw off: hearts flying in to set them going, then sparks from each card as it stops.
    fn reel_sparks(&self, c: &mut Canvas, choices: &[Choice; 3], t: f32, top: f32) {
        const FLY: f32 = 0.45;
        let chance = |n: usize| ((n as f32 * 12.9898).sin() * 43_758.547).fract().abs();
        for i in 0..3 {
            let (stop, y) = (self.reel_stop(choices, i), top + i as f32 * CHOICE_ROW);
            let since = t - self.dealt[i];
            if stop == self.dealt[i] {
                continue;
            }
            for j in 0..5 {
                let k = (since - j as f32 * 0.05 - i as f32 * 0.07) / FLY;
                if !(0.0..1.0).contains(&k) {
                    continue;
                }
                let r = chance(i * 5 + j);
                let from = [SCREEN_W * (0.25 + 0.5 * r), SCREEN_H + 30.0];
                let to = [CARD_X + 64.0 + 120.0 * j as f32, y + CARD_H / 2.0];
                let (px, py) = (
                    from[0] + (to[0] - from[0]) * k,
                    from[1] + (to[1] - from[1]) * k * (2.0 - k)
                        - (k * std::f32::consts::PI).sin() * 60.0,
                );
                let size = 9.0 - 4.0 * k;
                let heart = crate::art::ZOMBIE_HEART[(t * 12.0) as usize % 6];
                c.art(heart, px, py, size, false, [1.0, 1.0, 1.0, 1.0 - k * k * k]);
            }
            let past = t - stop;
            let big = choices[i].rare || choices[i].found;
            let (n, life) = if big { (44, 0.9) } else { (12, 0.45) };
            if !(0.0..life).contains(&past) {
                continue;
            }
            let color = match (choices[i].found, choices[i].rare) {
                (true, _) => FIND,
                (_, true) => GOLD,
                _ => [1.0, 0.85, 0.6, 1.0],
            };
            for j in 0..n {
                let [a, b, s] = [0, 1, 2].map(|q| chance(100 + i * 151 + j * 3 + q));
                let wide = if big { CARD_W } else { 120.0 };
                let speed = if big { 520.0 } else { 300.0 };
                let px = CARD_X + 16.0 + wide * a + (a - 0.5) * speed * past;
                let py = y + CARD_H / 2.0 + (b - 0.75) * speed * past + 700.0 * past * past;
                let size = (4.0 + 6.0 * s) * (1.0 - past / life);
                c.rect(
                    px,
                    py,
                    size,
                    size,
                    [color[0], color[1], color[2], 1.0 - past / life],
                );
            }
        }
    }

    /// A card still turning: a row of upgrades' pictures running left past the place its own stops at.
    fn reel(&self, c: &mut Canvas, [x, y, w, h]: [f32; 4], i: usize, up: usize, r: Turning) {
        const SIZE: f32 = 96.0;
        const STEP: f32 = 112.0;
        board::draw_as(c, [x, y, w, h], Board::on(false), 300 + 40 * i as u32, 1.0);
        let (slot, top) = (x + 16.0, y + (h - SIZE) / 2.0);
        c.rect(slot, top, SIZE, SIZE, [0.0, 0.0, 0.0, 0.35]);
        c.clip(Some([x + 6.0, y, w - 12.0, h]));
        let first = r.at.floor() as i32;
        for m in first - 1..first + (w / STEP) as i32 + 2 {
            let at = slot + (m as f32 - r.at) * STEP;
            let far = ((at - slot).abs() / w).min(1.0);
            let art = self.reel_picture(up, i, m, r.stop);
            let alpha = 1.0 - 0.75 * far;
            for ghost in (1..4).rev() {
                let a = alpha * r.speed * 0.3 / ghost as f32;
                let behind = ghost as f32 * r.speed * 26.0;
                c.art(
                    art,
                    at + behind,
                    top,
                    SIZE / 16.0,
                    false,
                    [1.0, 1.0, 1.0, a],
                );
            }
            c.art(art, at, top, SIZE / 16.0, false, [1.0, 1.0, 1.0, alpha]);
        }
        c.clip(None);
        // The mark the pictures run past, kicked by each one.
        let kick = (1.0 - r.at.fract()) * 5.0 * r.speed.sqrt();
        let (o, t) = (4.0 + kick, 5.0);
        let glow = if r.held {
            0.7 + 0.3 * (r.at * 9.0).sin()
        } else {
            0.55
        };
        let gold = [GOLD[0], GOLD[1], GOLD[2], glow];
        let (l, u, s) = (slot - o, top - o, SIZE + 2.0 * o);
        c.rect(l, u, s, t, gold);
        c.rect(l, u + s - t, s, t, gold);
        c.rect(l, u, t, s, gold);
        c.rect(l + s - t, u, t, s, gold);
        if r.held {
            for (ex, ey, ew, eh) in [
                (x - 6.0, y - 6.0, w + 12.0, 6.0),
                (x - 6.0, y + h, w + 12.0, 6.0),
                (x - 6.0, y, 6.0, h),
                (x + w, y, 6.0, h),
            ] {
                c.rect(ex, ey, ew, eh, [GOLD[0], GOLD[1], GOLD[2], glow * 0.8]);
            }
        }
    }

    /// The upgrade cards: each slides in a beat after the last, the selected one breathes, rare ones shimmer gold,
    /// and a pick flashes white while the rest fade.
    fn choices(
        &self,
        c: &mut Canvas,
        choices: &[Choice; 3],
        selected: usize,
        t: f32,
        picked: Option<f32>,
        top: f32,
    ) {
        let fade = picked.map_or(1.0, |p| 1.0 - p / PICK_TIME);
        let last = self.last_stop(choices);
        let jolt = self.reel_jolt(choices, t);
        for (i, ch) in choices.iter().enumerate() {
            let k = back_out(((t - self.dealt[i] - i as f32 * 0.07) / 0.28).clamp(0.0, 1.0));
            let turning = picked
                .is_none()
                .then(|| self.reel_at(choices, i, t))
                .flatten();
            let on = i == selected && (picked.is_some() || t >= last);
            let (x, y) = (
                CARD_X + (1.0 - k) * 1000.0 + jolt[0],
                top + i as f32 * CHOICE_ROW + jolt[1],
            );
            let (w, h) = (CARD_W, CARD_H);
            let alpha = if on { 1.0 } else { fade };
            if let Some(reel) = turning {
                self.reel(c, [x, y, w, h], i, ch.up, reel);
                continue;
            }
            let doomed = self.banishing && book().defs[ch.up].kind != Kind::Filler;
            let blessed = self.favoring && book().defs[ch.up].kind != Kind::Filler;
            if ch.rare || ch.found || doomed || blessed {
                let glint = 0.6 + 0.4 * (t * 5.0).sin();
                let edge = if doomed {
                    RED
                } else if ch.found {
                    FIND
                } else {
                    GOLD
                };
                c.rect(
                    x - 5.0,
                    y - 5.0,
                    w + 10.0,
                    h + 10.0,
                    [edge[0], edge[1], edge[2], glint * alpha],
                );
            }
            board::draw_as(
                c,
                [x, y, w, h],
                Board::on(on && picked.is_none()),
                300 + 40 * i as u32,
                alpha,
            );
            if on && picked.is_none() {
                let breath = 0.05 + 0.05 * (t * 6.0).sin();
                c.rect(x, y, w, h, [1.0, 0.8, 0.4, breath]);
            }
            let def = &book().defs[ch.up];
            let (from, to) = match picked {
                Some(_) => self.card_levels[i],
                None => (
                    self.eye().kit.level(ch.up),
                    self.eye().kit.raised(ch.up, if ch.rare { 2 } else { 1 }),
                ),
            };
            if let Some(p) = picked.filter(|_| on && crate::comfort::get().flashes) {
                c.rect(x, y, w, h, [1.0, 1.0, 1.0, 0.8 * (1.0 - p / PICK_TIME)]);
            }
            let since = t - self.reel_stop(choices, i);
            if picked.is_none() && since < LANDED && self.last_stop(choices) > self.dealt[i] {
                let left = 1.0 - since / LANDED;
                let [r, g, b, a] = match (ch.found, ch.rare) {
                    (true, _) => [FIND[0], FIND[1], FIND[2], 0.85],
                    (_, true) => [GOLD[0], GOLD[1], GOLD[2], 0.85],
                    _ => [1.0, 1.0, 1.0, 0.25],
                };
                if crate::comfort::get().flashes {
                    c.rect(x, y, w, h, [r, g, b, a * left]);
                }
            }
            if ch.rare {
                let band = x + (t * 0.9).fract() * (w + 60.0) - 60.0;
                let (b0, b1) = (band.max(x), (band + 60.0).min(x + w));
                if b1 > b0 {
                    c.rect(b0, y, b1 - b0, h, [1.0, 1.0, 0.9, 0.12 * alpha]);
                }
            }
            let icon = 6.0;
            c.rect(
                x + 16.0,
                y + (h - 16.0 * icon) / 2.0,
                16.0 * icon,
                16.0 * icon,
                [0.0, 0.0, 0.0, 0.35 * alpha],
            );
            c.art(
                def.icon,
                x + 16.0,
                y + (h - 16.0 * icon) / 2.0,
                icon,
                false,
                [1.0, 1.0, 1.0, alpha],
            );
            let favored = self.favored == Some(ch.up);
            let words = Words::new(def, (from, to), ch.rare, ch.found, favored).laid_out();
            let (left, right) = (x + card::LEFT, x + w - 28.0);
            let mut put = |line: &card::Line, x: f32, color: Color, a: f32, align: Align| {
                if line.text.is_empty() {
                    return;
                }
                let color = [color[0], color[1], color[2], a];
                c.label_exact(line.text.clone(), x, y + line.y, line.size, color, align);
            };
            let name_color = if on { GOLD } else { WHITE };
            put(&words.name, left, name_color, alpha, Align::Left);
            if let Some(corner) = &words.corner {
                let color = if ch.found { FIND } else { GOLD };
                put(corner, right, color, alpha, Align::Right);
            }
            put(&words.tag, right, zone_color(def.zone), alpha, Align::Right);
            for line in &words.blurb {
                put(line, left, WHITE, 0.75 * alpha, Align::Left);
            }
            if doomed && super::shapes::on() {
                let card::Line { text, size, y: at } = &words.name;
                let long = crate::fit::text_width(text, *size);
                super::shapes::strike(c, left - 6.0, y + at + size * 0.62, long + 12.0, alpha);
            }
        }
        if picked.is_none() {
            self.reel_sparks(c, choices, t, top);
        }
    }
}

/// Seconds a card stays lit after its reel stops.
const LANDED: f32 = 0.3;

const BONE: Color = [0.92, 0.88, 0.78, 1.0];
const SHADED_BONE: Color = [0.79, 0.74, 0.65, 1.0];
/// The edge and tag of a found powerup's card, apart from a rare one's gold.
const FIND: Color = [0.45, 1.0, 0.6, 1.0];
pub(super) const HARVESTER: Color = [1.0, 0.45, 0.3, 1.0];

fn zone_color(zone: Option<Zone>) -> Color {
    match zone {
        Some(Zone::Ahead) => [1.0, 0.85, 0.45, 1.0],
        Some(Zone::Around) => [0.6, 0.9, 1.0, 1.0],
        Some(Zone::Behind) => [1.0, 0.55, 0.5, 1.0],
        Some(Zone::Far) => [0.7, 1.0, 0.6, 1.0],
        None => [0.8, 0.8, 0.85, 1.0],
    }
}

/// Eases from 0 to 1, overshooting a little before settling.
/// The kill count's skull, its top-left at (x, y), `px` canvas pixels to each of its own.
fn skull(c: &mut Canvas, x: f32, y: f32, px: f32) {
    // From the top, each row's runs of bone as (from, to).
    const ROWS: [&[(u8, u8)]; 9] = [
        &[(2, 7)],
        &[(1, 8)],
        &[(0, 9)],
        &[(0, 1), (4, 5), (8, 9)],
        &[(0, 1), (4, 5), (8, 9)],
        &[(0, 4), (5, 9)],
        &[(1, 8)],
        &[(2, 3), (4, 5), (6, 7)],
        &[(2, 3), (4, 5), (6, 7)],
    ];
    let dark = [0.05, 0.04, 0.06, 1.0];
    c.rect(x - px, y + px, 11.0 * px, 6.0 * px, dark);
    c.rect(x + px, y - px, 7.0 * px, 11.0 * px, dark);
    c.rect(x, y, 9.0 * px, 7.5 * px, dark);
    for (i, runs) in ROWS.iter().enumerate() {
        for &(from, to) in *runs {
            let wide = f32::from(to - from) * px;
            let color = if i > 5 { SHADED_BONE } else { BONE };
            c.rect(x + f32::from(from) * px, y + i as f32 * px, wide, px, color);
        }
    }
}

/// Powerup icons in a row from (x, y), `size` pixels square, each with its level in its corner, gold at its top level.
pub(crate) fn powerup_icons(
    c: &mut Canvas,
    x: f32,
    y: f32,
    size: f32,
    held: impl IntoIterator<Item = (usize, u32)>,
    alpha: f32,
) {
    let label = size / 2.0;
    for (i, (def, level)) in held.into_iter().enumerate() {
        let Some(d) = book().defs.get(def) else {
            continue;
        };
        let x = x + i as f32 * (size + size / 5.0);
        c.rect(
            x - 2.0,
            y - 2.0,
            size + 4.0,
            size + 4.0,
            [0.0, 0.0, 0.0, 0.6 * alpha],
        );
        c.art(d.icon, x, y, size / 16.0, false, [1.0, 1.0, 1.0, alpha]);
        let top = level >= d.max;
        let color = if top { GOLD } else { WHITE };
        if top && super::shapes::on() {
            let bar = (size / 10.0).max(3.0);
            let [o, t] = [super::shapes::OUTLINE, super::shapes::TOP_LEVEL];
            c.rect(
                x - 2.0,
                y + size + 2.0,
                size + 4.0,
                bar + 2.0,
                [o[0], o[1], o[2], alpha],
            );
            c.rect(x, y + size + 3.0, size, bar, [t[0], t[1], t[2], alpha]);
        }
        c.label(
            level.to_string(),
            x + size - 2.0,
            y + size - label,
            label,
            [color[0], color[1], color[2], alpha],
            Align::Right,
        );
    }
}

/// A whole number with commas between each three digits.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Damage a second, to a tenth below ten.
fn per_second(dps: f32) -> String {
    if dps < 10.0 {
        format!("{dps:.1}")
    } else {
        format!("{dps:.0}")
    }
}

fn back_out(k: f32) -> f32 {
    let c = 1.70158;
    let k = k - 1.0;
    1.0 + k * k * ((c + 1.0) * k + c)
}
