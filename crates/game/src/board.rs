//! The menus' weathered boards: what every button, row and panel is drawn on.

use crate::draw::{Canvas, Color, Shape};

/// How a board stands out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Board {
    /// A row or a button.
    Plain,
    /// The one in focus, lit by a lantern.
    Lit,
    /// One that does nothing now.
    Off,
}

impl Board {
    pub(crate) fn on(on: bool) -> Self {
        if on { Self::Lit } else { Self::Plain }
    }
}

/// A board's pixel, in canvas pixels.
const PX: f32 = 4.0;

struct Wood {
    lip: Color,
    face: Color,
    grain: Color,
    foot: Color,
    nail: Color,
}

const fn rgb(hex: u32) -> Color {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        1.0,
    ]
}

const PLAIN: Wood = Wood {
    lip: rgb(0x594540),
    face: rgb(0x443830),
    grain: rgb(0x35272F),
    foot: rgb(0x231C2B),
    nail: rgb(0x787074),
};
const LIT: Wood = Wood {
    lip: rgb(0xB5863D),
    face: rgb(0x7A5530),
    grain: rgb(0x665048),
    foot: rgb(0x35272F),
    nail: rgb(0xE2BC5A),
};
const OFF: Wood = Wood {
    lip: rgb(0x443830),
    face: rgb(0x241E1E),
    grain: rgb(0x000000),
    foot: rgb(0x000000),
    nail: rgb(0x544F58),
};

/// The same roll for the same place, so a board keeps its grain from frame to frame.
fn roll(seed: u32, n: u32) -> u32 {
    let mut v = seed ^ n.wrapping_mul(0x9E37_79B9);
    v = (v ^ (v >> 15)).wrapping_mul(0x2C1B_3C6D);
    v = (v ^ (v >> 12)).wrapping_mul(0x297A_2D39);
    v ^ (v >> 15)
}

/// Draws a board over the rectangle: planks laid side by side where it is tall, ragged at the ends.
pub(crate) fn draw(c: &mut Canvas, at: [f32; 4], how: Board) {
    let seed = (at[0] as i32 as u32)
        .wrapping_mul(31)
        .wrapping_add(at[1] as i32 as u32)
        .wrapping_mul(977);
    draw_as(c, at, how, seed, 1.0);
}

/// A board whose grain comes from `seed`, so it keeps it while the board moves, `alpha` faded in.
pub(crate) fn draw_as(c: &mut Canvas, [x, y, w, h]: [f32; 4], how: Board, seed: u32, alpha: f32) {
    let first = c.shapes.len();
    let wood = match how {
        Board::Plain => &PLAIN,
        Board::Lit => &LIT,
        Board::Off => &OFF,
    };
    if how == Board::Lit {
        for (reach, a) in [(12.0, 0.08), (6.0, 0.14)] {
            c.rect(
                x - reach,
                y - reach,
                w + 2.0 * reach,
                h + 2.0 * reach,
                [0.97, 0.75, 0.35, a],
            );
        }
    }
    c.rect(x + PX, y + PX, w, h, [0.02, 0.02, 0.03, 0.55]);
    let planks = (h / 110.0).round().max(1.0);
    let tall = h / planks;
    for i in 0..planks as u32 {
        plank(
            c,
            [x, y + i as f32 * tall, w, tall],
            wood,
            seed.wrapping_add(i),
        );
    }
    if alpha < 1.0 {
        for s in &mut c.shapes[first..] {
            if let Shape::Rect { color, .. } = s {
                color[3] *= alpha;
            }
        }
    }
}

fn plank(c: &mut Canvas, [x, y, w, h]: [f32; 4], wood: &Wood, seed: u32) {
    c.rect(x + PX, y, w - 2.0 * PX, h, wood.face);
    let bits = (h / (2.0 * PX)).ceil() as u32;
    for i in 0..bits {
        let top = y + i as f32 * 2.0 * PX;
        let tall = (2.0 * PX).min(y + h - top);
        let r = roll(seed, i);
        if r & 3 != 0 {
            c.rect(x, top, PX, tall, wood.face);
        }
        if r & 12 != 0 {
            c.rect(x + w - PX, top, PX, tall, wood.face);
        }
    }
    let lines = ((h / PX) as u32 / 3).clamp(2, 6);
    let rows = ((h / PX) as u32).saturating_sub(3).max(1);
    let cols = ((w / PX) as u32).max(8);
    let [r, g, b, _] = wood.grain;
    for i in 0..lines * (1 + cols / 90) {
        let n = roll(seed, 100 + i);
        let row = 1 + (n % rows);
        let long = (6 + (n >> 8) % (cols / 4).clamp(1, 34)).min(cols - 4);
        let from = 2 + (n >> 16) % (cols - 3 - long).max(1);
        c.rect(
            x + from as f32 * PX,
            y + row as f32 * PX,
            long as f32 * PX,
            PX,
            [r, g, b, 0.5],
        );
    }
    c.rect(x + PX, y, w - 2.0 * PX, PX, wood.lip);
    c.rect(x + PX, y + h - PX, w - 2.0 * PX, PX, wood.foot);
    let mid = y + ((h / PX / 2.0).floor() - 0.5) * PX;
    for nx in [x + 2.0 * PX, x + w - 3.0 * PX] {
        c.rect(nx, mid + PX, PX, PX, wood.foot);
        c.rect(nx, mid, PX, PX, wood.nail);
    }
}

/// A post for boards to hang on, from `y` down.
pub(crate) fn post(c: &mut Canvas, x: f32, y: f32, h: f32) {
    let w = 7.0 * PX;
    c.rect(x + PX, y - PX, w - 2.0 * PX, PX, OFF.lip);
    c.rect(x, y, w, h, OFF.face);
    c.rect(x, y, PX, h, OFF.lip);
    c.rect(x + w - PX, y, PX, h, OFF.foot);
    for i in 0..(h / 60.0) as u32 {
        let r = roll(x as u32, i);
        let at = (2 + r % 3) as f32 * PX;
        let long = (4 + (r >> 4) % 8) as f32 * PX;
        c.rect(x + at, y + i as f32 * 60.0 + 8.0, PX, long, OFF.grain);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_draws_the_same_each_frame_and_keeps_to_its_place() {
        for (w, h) in [(600.0, 48.0), (300.0, 76.0), (944.0, 300.0), (60.0, 40.0)] {
            let mut twice = [Canvas::default(), Canvas::default()];
            for c in &mut twice {
                draw(c, [40.0, 100.0, w, h], Board::Plain);
            }
            assert_eq!(twice[0].shapes, twice[1].shapes);
            for s in &twice[0].shapes {
                let Shape::Rect {
                    x, y, w: sw, h: sh, ..
                } = *s
                else {
                    panic!("only rectangles");
                };
                assert!(x >= 40.0 && y >= 100.0, "{w}x{h}: {s:?}");
                assert!(x + sw <= 40.0 + w + PX + 0.01, "{w}x{h}: {s:?}");
                assert!(y + sh <= 100.0 + h + PX + 0.01, "{w}x{h}: {s:?}");
            }
        }
    }
}
