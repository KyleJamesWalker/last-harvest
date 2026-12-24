//! Figures between the camera and the player they hide turn see-through, for each view on its own. Only drawing
//! reads this.

use super::map::TILE;
use super::view3d::CAMERA_BACK;
use super::{Harvest, PlayerId, sub};
use crate::fmath as fm;

/// How opaque a figure is while it hides the player.
const VEILED: f32 = 0.45;
/// The share of the player hidden where a figure starts to turn see-through, and where it is fully so.
const HIDES: [f32; 2] = [0.04, 0.2];
/// Seconds to turn see-through, or solid again.
const EASE: f32 = 0.12;
/// Tiles the camera's eye stands off the ground.
pub(super) const EYE_HEIGHT: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Who {
    Zombie(u32),
    Player(PlayerId),
}

/// A figure on its way to see-through: 0 solid, 1 fully so.
#[derive(Clone, Copy, Debug)]
pub(super) struct Veil {
    pub who: Who,
    pub k: f32,
}

/// A figure's box as the camera sees it: how far off its middle is, how far right, its size and its feet's height.
struct Seen {
    far: f32,
    right: f32,
    size: [f32; 2],
    feet: f32,
}

impl Seen {
    fn rect(&self, eye: f32) -> [f32; 4] {
        let half = self.size[0] / 2.0;
        // What's still underground hides nothing.
        let (foot, head) = (self.feet.max(0.0), (self.feet + self.size[1]).max(0.0));
        [self.right - half, foot - eye, self.right + half, head - eye].map(|v| v / self.far)
    }

    /// The share of `other`'s box this one lies over.
    fn hides(&self, other: &Seen, eye: f32) -> f32 {
        if self.far >= other.far || self.far <= 0.0 {
            return 0.0;
        }
        let (a, b) = (self.rect(eye), other.rect(eye));
        let over = |i: usize| (a[i + 2].min(b[i + 2]) - a[i].max(b[i])).max(0.0);
        let area = (b[2] - b[0]) * (b[3] - b[1]);
        if area > 0.0 {
            over(0) * over(1) / area
        } else {
            0.0
        }
    }
}

fn dot(a: [f32; 2], b: [f32; 2]) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

impl Harvest {
    /// Eases every view's figures toward see-through or solid.
    pub(super) fn veil(&mut self, dt: f32) {
        for v in 0..self.views {
            self.as_view(v, |h| h.veil_view(dt));
        }
    }

    fn veil_view(&mut self, dt: f32) {
        let hiding = self.hiding();
        let step = dt / EASE;
        let veils = &mut self.eye_mut().veils;
        for v in veils.iter_mut() {
            let to = hiding.iter().find(|h| h.who == v.who).map_or(0.0, |h| h.k);
            v.k += (to - v.k).clamp(-step, step);
        }
        for h in hiding {
            if !veils.iter().any(|v| v.who == h.who) {
                veils.push(Veil {
                    k: h.k.min(step),
                    ..h
                });
            }
        }
        veils.retain(|v| v.k > 0.0);
    }

    /// How see-through each figure hiding the view's player should be.
    fn hiding(&self) -> Vec<Veil> {
        let me = self.eye();
        if me.lead.is_some() || me.sunk_away() {
            return Vec::new();
        }
        let forward = [fm::cos(me.view_yaw), fm::sin(me.view_yaw)];
        let right = [-forward[1], forward[0]];
        let eye = EYE_HEIGHT + self.lift;
        let seen = |pos: [f32; 2], size: [f32; 2], rise: f32| {
            let d = sub(pos, me.pos);
            Seen {
                far: CAMERA_BACK + dot(d, forward) / TILE,
                right: dot(d, right) / TILE,
                size: size.map(|s| s / TILE),
                feet: (rise - 1.0) * size[1] / TILE,
            }
        };
        let own = seen(me.pos, me.size(), 1.0);
        let veil = |who, seen: Seen| {
            let k = (seen.hides(&own, eye) - HIDES[0]) / (HIDES[1] - HIDES[0]);
            (k > 0.0).then(|| Veil { who, k: k.min(1.0) })
        };
        let near = |pos: [f32; 2]| {
            let d = sub(pos, me.pos);
            dot(d, d) < (CAMERA_BACK * TILE) * (CAMERA_BACK * TILE)
        };
        let climbing = self.burrowed.iter().filter(|z| z.rise > 0.0);
        let zombies = self
            .zombies
            .iter()
            .chain(climbing)
            .filter(|z| near(z.pos))
            .filter_map(|z| {
                let a = self.zombie_art(z, z.facing.0);
                let big = if z.boss { 2.0 } else { 1.0 };
                veil(
                    Who::Zombie(z.id),
                    seen(z.pos, [a.w() * big, a.h() * big], z.rise),
                )
            });
        let players = self
            .players
            .iter()
            .enumerate()
            .filter(|&(p, pl)| {
                p != self.viewer && pl.lead.is_none() && !pl.sunk_away() && near(pl.pos)
            })
            .filter_map(|(p, pl)| veil(Who::Player(p), seen(pl.pos, pl.size(), 1.0)));
        zombies.chain(players).collect()
    }

    /// How opaque the view being drawn shows a figure.
    pub(super) fn veiled(&self, who: Who) -> f32 {
        let k = self
            .eye()
            .veils
            .iter()
            .find(|v| v.who == who)
            .map_or(0.0, |v| v.k);
        1.0 - k + VEILED * k
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Kind, Zombie, map};
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    /// A calm run on open dirt facing east, a zombie at each of `at`, tiles ahead and to the right.
    fn facing(at: &[[f32; 2]]) -> Harvest {
        let src = map::MapSource::new("Open", [40, 14]);
        let mut h = Harvest::calm_on(1, &src).unwrap();
        h.me_mut().pos = [20.5 * TILE, 7.5 * TILE];
        h.me_mut().view_yaw = 0.0;
        h.zombies = at
            .iter()
            .zip(1..)
            .map(|(&[ahead, right], id)| {
                let pos = [h.me().pos[0] + ahead * TILE, h.me().pos[1] + right * TILE];
                Zombie {
                    id,
                    ..Zombie::new(Kind::common(), pos, 1000.0, 1.0, 0.0)
                }
            })
            .collect();
        h
    }

    fn shown(h: &Harvest) -> Vec<f32> {
        h.zombies
            .iter()
            .map(|z| h.veiled(Who::Zombie(z.id)))
            .collect()
    }

    #[test]
    fn only_a_zombie_that_hides_the_player_turns_see_through() {
        let mut h = facing(&[
            [-0.5, 0.0],
            [-0.5, 0.4],
            [0.5, 0.0],
            [0.0, 0.6],
            [-0.5, 1.6],
            [-3.0, 0.0],
        ]);
        for _ in 0..30 {
            h.veil(DT);
        }
        assert_eq!(shown(&h), [VEILED, VEILED, 1.0, 1.0, 1.0, 1.0]);
    }

    #[test]
    fn a_zombie_eases_see_through_and_back_over_a_few_frames() {
        let mut h = facing(&[[-0.5, 0.0]]);
        let mut last = 1.0;
        let frames = (EASE / DT).ceil() as usize;
        for _ in 0..frames {
            h.veil(DT);
            let now = shown(&h)[0];
            assert!(now < last && last - now < 0.1, "{last} to {now}");
            last = now;
        }
        assert_eq!(last, VEILED);
        h.zombies[0].pos[0] += TILE;
        h.veil(DT);
        assert!((VEILED + 0.01..VEILED + 0.1).contains(&shown(&h)[0]));
        for _ in 0..frames {
            h.veil(DT);
        }
        assert_eq!(shown(&h), [1.0]);
        assert!(h.eye().veils.is_empty(), "nothing kept for a solid figure");
    }

    #[test]
    fn a_zombie_still_underground_hides_nobody() {
        let mut h = facing(&[[-0.5, 0.0]]);
        h.zombies[0].rise = 0.0;
        h.veil(1.0);
        assert_eq!(shown(&h), [1.0]);
    }

    #[test]
    fn each_view_sees_through_only_what_hides_its_own_player() {
        let mut h = facing(&[[-0.5, 0.0], [-0.5, 5.0]])
            .with_players(2)
            .with_views(2);
        let me = h.me().pos;
        h.players[1].pos = [me[0], me[1] + 5.0 * TILE];
        h.players[1].view_yaw = 0.0;
        h.veil(1.0);
        let views = [0, 1].map(|v| h.as_view(v, |h| shown(h)));
        assert_eq!(views, [[VEILED, 1.0], [1.0, VEILED]]);
    }

    #[test]
    fn the_scene_veils_every_face_of_the_figure_and_nothing_else() {
        let mut h = facing(&[[-0.5, 0.0], [2.0, 0.0]]);
        let veiled = |h: &Harvest| {
            super::super::view3d::scene(h)
                .cards
                .iter()
                .filter(|c| c.veil)
                .map(|c| c.alpha)
                .collect::<Vec<_>>()
        };
        let solid = super::super::view3d::scene(&h).cards.len();
        assert!(veiled(&h).is_empty());
        h.veil(1.0);
        let faces = veiled(&h);
        assert!(faces.len() > 1 && faces.iter().all(|&a| a == VEILED));
        assert_eq!(super::super::view3d::scene(&h).cards.len(), solid);
        h.zombies.remove(0);
        assert_eq!(
            super::super::view3d::scene(&h).cards.len() + faces.len(),
            solid,
            "every face the zombie had"
        );
    }

    #[test]
    fn the_bench_veils_only_the_zombies_behind_its_player() {
        let mut h = Harvest::bench([40, 40]);
        let most = (0..12)
            .map(|k| {
                h.me_mut().view_yaw = k as f32 * std::f32::consts::TAU / 12.0;
                h.veil(1.0);
                h.veil(1.0);
                shown(&h).iter().filter(|&&a| a < 1.0).count()
            })
            .max();
        assert!((1..40).contains(&most.unwrap()), "{most:?} of 300");
    }
}
