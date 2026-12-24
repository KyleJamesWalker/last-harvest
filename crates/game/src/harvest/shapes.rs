//! Shapes for colors: the marks drawn, with Settings' "Shapes for colors" on, beside cues that otherwise differ only
//! by color. Each keeps its shape on any background, as it is drawn over a dark outline.

// Drawing only: nothing here may feed Harvest::update, so std's float functions are fine.
#![allow(clippy::disallowed_methods)]

use super::{Harvest, view3d};
use crate::{Canvas, Color};

const fn rgb(hex: u32) -> Color {
    [
        ((hex >> 16) & 0xFF) as f32 / 255.0,
        ((hex >> 8) & 0xFF) as f32 / 255.0,
        (hex & 0xFF) as f32 / 255.0,
        1.0,
    ]
}

const CROWN: Color = rgb(0xE8D27A);
const DRIP: Color = rgb(0xD1CBAB);
pub(super) const OUTLINE: Color = rgb(0x241E1E);
pub(super) const STRIKE: Color = rgb(0xFFFFFF);
pub(super) const TOP_LEVEL: Color = rgb(0xE8D27A);

/// Whether the player asked for them.
pub(super) fn on() -> bool {
    crate::comfort::get().shapes
}

fn faded(c: Color, a: f32) -> Color {
    [c[0], c[1], c[2], c[3] * a]
}

/// A three-pointed crown `s` pixels across, its base's middle at (x, y): over a horde's leader.
pub(super) fn crown(c: &mut Canvas, x: f32, y: f32, s: f32, a: f32) {
    let o = (s / 8.0).max(1.5);
    for (color, grow) in [(faded(OUTLINE, a), o), (faded(CROWN, a), 0.0)] {
        let band = s * 0.3;
        c.rect(
            x - s / 2.0 - grow,
            y - band - grow,
            s + 2.0 * grow,
            band + 2.0 * grow,
            color,
        );
        let (w, h) = (s * 0.22, s * 0.4);
        for k in [-1.0, 0.0, 1.0] {
            let px = x + k * (s - w) / 2.0;
            let tall = if k == 0.0 { h * 1.3 } else { h };
            c.rect(
                px - w / 2.0 - grow,
                y - band - tall - grow,
                w + 2.0 * grow,
                tall + grow,
                color,
            );
        }
    }
}

/// A drop `r` pixels wide at its round bottom, (x, y), narrowing upward: fuel dripping off a soaked zombie.
pub(super) fn drop(c: &mut Canvas, x: f32, y: f32, r: f32, a: f32) {
    let o = (r / 3.0).max(1.0);
    for (color, grow) in [(faded(OUTLINE, a), o), (faded(DRIP, a), 0.0)] {
        c.circle(x, y, r + grow, color);
        c.circle(x, y - r * 0.9, r * 0.65 + grow, color);
        c.circle(x, y - r * 1.6, r * 0.35 + grow, color);
    }
}

/// Two drops falling down either side of a sprite, from `top` to `top + fall`, `w` apart, `t` seconds into their
/// loop.
pub(super) fn drips(c: &mut Canvas, [x, top, w, fall]: [f32; 4], r: f32, t: f32) {
    for (side, phase) in [(-1.0, 0.0), (1.0, 0.5)] {
        let k = (t * 1.4 + phase).fract();
        let a = (1.0 - k) * (k * 6.0).min(1.0);
        drop(c, x + side * w * 0.45, top + fall * k, r, a);
    }
}

/// A bar `w` wide through (x, y): a card about to be banished.
pub(super) fn strike(c: &mut Canvas, x: f32, y: f32, w: f32, a: f32) {
    c.rect(x - 2.0, y - 5.0, w + 4.0, 10.0, faded(OUTLINE, a));
    c.rect(x, y - 3.0, w, 6.0, faded(STRIKE, a));
}

impl Harvest {
    /// Over the 3D view: a crown over each leader and drops falling off each soaked zombie in sight.
    pub(super) fn state_marks(&self, c: &mut Canvas, view_proj: glam::Mat4) {
        if !on() {
            return;
        }
        for (_, z) in self
            .zombies
            .iter()
            .enumerate()
            .filter(|&(i, z)| !self.lies_dead(i) && z.rise >= 1.0 && (z.leader || z.soak > 0.0))
            .filter(|(_, z)| self.in_sight(z.pos))
        {
            let a = z.art(z.facing.0);
            let size = if z.boss { 2.0 } else { 1.0 };
            let (w, h) = (a.w() * size, a.h() * size);
            let (Some(([x, head], _)), Some(([_, feet], _))) = (
                view3d::to_screen(view_proj, z.pos, h),
                view3d::to_screen(view_proj, z.pos, 0.0),
            ) else {
                continue;
            };
            // Screen pixels to one of the sprite's.
            let px = ((feet - head) / h).max(0.0);
            if px < 0.5 {
                continue;
            }
            if z.leader {
                crown(c, x, head - 2.0 * px, (9.0 * px).clamp(14.0, 48.0), 1.0);
            }
            if z.soak > 0.0 {
                drips(
                    c,
                    [x, head + h * 0.2 * px, w * px, h * 0.6 * px],
                    (1.5 * px).clamp(3.0, 9.0),
                    self.anim_t() + z.id as f32 * 0.37,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Kind, Zombie, map};
    use super::*;
    use crate::comfort::{self, Comfort};
    use crate::draw::Shape;
    use crate::{Frame, Input};

    /// How many shapes `c` draws in `color`, whatever their alpha.
    fn in_color(c: &Canvas, color: Color) -> usize {
        c.shapes
            .iter()
            .filter(|s| match s {
                Shape::Rect { color: k, .. } | Shape::Circle { color: k, .. } => {
                    k[..3] == color[..3] && k[3] > 0.0
                }
                _ => false,
            })
            .count()
    }

    /// A leader and a soaked zombie a few steps ahead of the player, drawn with shapes for colors `shapes`.
    fn drawn(shapes: bool) -> Frame {
        let mut h = Harvest::calm_on(1, &map::MapSource::new("Field", [80, 60])).unwrap();
        h.me_mut().pos = [640.0, 480.0];
        h.me_mut().view_yaw = 0.0;
        h.t = 10.0;
        let mut leader = Zombie::new(Kind::named("big"), [700.0, 480.0], 1e6, 1.0, 0.0);
        leader.leader = true;
        let mut soaked = Zombie::new(Kind::named("skinny"), [700.0, 520.0], 1e6, 1.0, 0.0);
        (soaked.soak, soaked.id) = (30.0, 7);
        h.zombies.extend([leader, soaked]);
        h.update(&Input::default(), 1.0 / 60.0, &mut Vec::new());
        comfort::set(Comfort {
            shapes,
            ..Comfort::default()
        });
        let mut f = Frame::default();
        h.draw(&mut f, false);
        comfort::set(Comfort::default());
        f
    }

    #[test]
    fn with_shapes_on_a_leader_wears_a_crown_and_a_soaked_zombie_drips_on_both_screens() {
        let off = drawn(false);
        for c in [&off.top, &off.bottom] {
            assert_eq!((in_color(c, CROWN), in_color(c, DRIP)), (0, 0));
        }
        let on = drawn(true);
        for (name, c) in [("top", &on.top), ("map", &on.bottom)] {
            assert_eq!(in_color(c, CROWN), 4, "{name}: a band and three points");
            assert!(in_color(c, DRIP) > 0, "{name}: drops");
        }
    }

    #[test]
    fn the_shapes_are_drawn_in_palette_colors() {
        let palette = crate::paint::palette();
        for c in [CROWN, DRIP, OUTLINE, STRIKE, TOP_LEVEL] {
            let rgb = [0, 1, 2].map(|i| (c[i] * 255.0).round() as u8);
            assert!(palette.contains(&rgb), "{rgb:02X?} isn't in palette.txt");
        }
    }
    fn texts(c: &Canvas) -> Vec<String> {
        c.shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect()
    }

    fn with_shapes<T>(shapes: bool, f: impl FnOnce() -> T) -> T {
        comfort::set(Comfort {
            shapes,
            ..Comfort::default()
        });
        let out = f();
        comfort::set(Comfort::default());
        out
    }

    #[test]
    fn with_shapes_on_a_downed_teammate_says_so_over_the_view_and_on_the_map() {
        let mut h = Harvest::calm_on(3, &map::MapSource::new("Open", [60, 60]))
            .unwrap()
            .with_players(2);
        h.players[1].pos = [h.players[0].pos[0] + 60.0, h.players[0].pos[1]];
        h.players[1].down = Some(0.0);
        for shapes in [false, true] {
            let f = with_shapes(shapes, || {
                let mut f = Frame::default();
                h.draw(&mut f, false);
                f
            });
            for c in [&f.top, &f.bottom] {
                let said = texts(c).iter().any(|t| t.contains("P2 DOWN"));
                assert_eq!(said, shapes, "{:?}", texts(c));
            }
        }
    }

    #[test]
    fn with_shapes_on_cards_to_banish_are_struck_through_and_a_top_level_icon_is_underlined() {
        let mut h = Harvest::calm_on(1, &map::MapSource::new("Field", [40, 30])).unwrap();
        h.deal_cards_with_rerolls(0);
        h.banishing = true;
        let outlines = |shapes| {
            with_shapes(shapes, || {
                let mut f = Frame::default();
                h.draw(&mut f, false);
                in_color(&f.bottom, OUTLINE)
            })
        };
        assert_eq!(outlines(false), 0);
        assert!(outlines(true) > 0, "struck through");

        let def = (0..super::super::book().defs.len())
            .find(|&d| super::super::book().defs[d].max > 1)
            .unwrap();
        let max = super::super::book().defs[def].max;
        let bars = |shapes, level| {
            with_shapes(shapes, || {
                let mut c = Canvas::default();
                super::super::draw::powerup_icons(&mut c, 0.0, 0.0, 48.0, [(def, level)], 1.0);
                in_color(&c, TOP_LEVEL)
            })
        };
        assert_eq!((bars(false, max), bars(true, max - 1)), (0, 0));
        assert_eq!(bars(true, max), 1);
    }
}
