//! The per-frame 3D scene a backend draws under the 2D shapes: textured quads from the art texture.

use std::cell::Cell;

pub use glam::{Mat4, Vec3};

/// Short-lived lights on top of the lantern, such as muzzle flashes and explosions.
pub const MAX_FLASHES: usize = 4;

/// The line around an outlined figure and its dark sides: `palette.txt`'s 0D0A10.
pub const LINE_COLOR: [f32; 3] = [13.0 / 255.0, 10.0 / 255.0, 16.0 / 255.0];

/// Textured quads from the art texture, lit by a lantern and a few flashes, and faded into fog.
#[derive(Clone, Debug)]
pub struct CardScene {
    pub view_proj: Mat4,
    pub eye: Vec3,
    pub light: Vec3,
    pub light_color: [f32; 3],
    /// How far the light reaches, in world units.
    pub light_range: f32,
    pub flashes: Vec<Flash>,
    pub ambient: [f32; 3],
    /// 1 is full color, 0 is grey.
    pub saturation: f32,
    pub fog: [f32; 3],
    /// Distances from the eye where fog starts and where it is total.
    pub fog_range: [f32; 2],
    pub cards: Vec<Card>,
}

thread_local! {
    static SPARE: Cell<Vec<Card>> = const { Cell::new(Vec::new()) };
}

pub(crate) fn spare_cards() -> Vec<Card> {
    SPARE.take()
}

impl Drop for CardScene {
    fn drop(&mut self) {
        let mut cards = std::mem::take(&mut self.cards);
        cards.clear();
        let old = SPARE.take();
        SPARE.set(if old.capacity() > cards.capacity() {
            old
        } else {
            cards
        });
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Flash {
    pub pos: Vec3,
    pub color: [f32; 3],
    pub range: f32,
}

/// The glow fog doesn't touch.
pub const NO_FOG: f32 = 1.0 / 0.7;

/// One quad. Corners run top-left, top-right, bottom-right, bottom-left, matching `uv` (u0, v0, u1, v1).
#[derive(Clone, Copy, Debug)]
pub struct Card {
    pub corners: [Vec3; 4],
    pub uv: [f32; 4],
    pub normal: Vec3,
    /// Multiplies the texture color.
    pub tint: [f32; 3],
    /// 0 is lit and fogged like everything else; 1 shines at full color through the dark, and
    /// `NO_FOG` through any distance too.
    pub glow: f32,
    /// Below 1, it blends over what is behind it, drawn after every opaque card.
    pub alpha: f32,
    /// See-through as part of a solid figure: only the figure's nearest faces show, over everything behind it.
    pub veil: bool,
    /// How many texture pixels wide a dark line runs around the picture, on its left, right and top. The card and its
    /// `uv` reach that much past the picture on those sides.
    pub line: f32,
}

impl Card {
    pub fn new(corners: [Vec3; 4], uv: [f32; 4], normal: Vec3) -> Self {
        Self {
            corners,
            uv,
            normal,
            tint: [1.0; 3],
            glow: 0.0,
            alpha: 1.0,
            veil: false,
            line: 0.0,
        }
    }
}
