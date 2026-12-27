//! One RGBA texture holding the game's rasterized fonts.

use std::collections::HashMap;

use last_harvest_game::{Align, Face, SIGN_SCALE};

/// Glyphs are rasterized once at this height and scaled when drawn; mipmaps keep small text smooth.
const GLYPH_PX: f32 = 48.0;
const PAD: u32 = 4;
pub const SIZE: u32 = 1024;

#[derive(Clone, Copy)]
pub struct Glyph {
    pub uv: [f32; 4],
    /// Offset from the pen position on the baseline to the bitmap's top-left, in `GLYPH_PX` units.
    pub offset: [f32; 2],
    pub size: [f32; 2],
    pub advance: f32,
}

pub struct Atlas {
    pub rgba: Vec<u8>,
    glyphs: HashMap<char, Glyph>,
    /// The signs' face; a letter it lacks draws in the reading one.
    signs: HashMap<char, Glyph>,
    ascent: f32,
    /// Where the next glyph goes, and how tall its row is.
    pen: [u32; 3],
}

/// A positioned glyph quad in screen pixels.
pub struct Placed {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
}

impl Atlas {
    /// The text atlas from the pack's font, else the game's own when a mod's won't read or fit.
    pub fn build() -> Result<Self, String> {
        Self::from_font(last_harvest_game::data::font())
            .or_else(|e| {
                eprintln!("font: {e}; using the game's own");
                Self::from_font(last_harvest_game::data::built_in_font())
            })
            .map(|a| a.with_signs(last_harvest_game::data::sign_font()))
    }

    fn from_font(bytes: &[u8]) -> Result<Self, String> {
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())?;
        let ascent = font
            .horizontal_line_metrics(GLYPH_PX)
            .map_or(GLYPH_PX * 0.8, |m| m.ascent);
        let mut atlas = Self {
            rgba: vec![0u8; (SIZE * SIZE * 4) as usize],
            glyphs: HashMap::new(),
            signs: HashMap::new(),
            ascent,
            pen: [PAD, PAD, 0],
        };
        atlas.glyphs = atlas.add(&font, GLYPH_PX)?;
        Ok(atlas)
    }

    /// Adds the signs' face where there is room; without it the reading face draws everything.
    fn with_signs(mut self, bytes: Option<&[u8]>) -> Self {
        let Some(bytes) = bytes else { return self };
        let signs = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
            .map_err(String::from)
            .and_then(|font| self.add(&font, GLYPH_PX * SIGN_SCALE));
        match signs {
            Ok(signs) => self.signs = signs,
            Err(e) => eprintln!("sign font: {e}"),
        }
        self
    }

    /// Rasterizes `font` at `px` into what is left of the texture.
    fn add(&mut self, font: &fontdue::Font, px: f32) -> Result<HashMap<char, Glyph>, String> {
        let mut glyphs = HashMap::new();
        let [mut x, mut y, mut row_h] = self.pen;
        // A font without the accented letters, or without the room for them, still loads.
        let extra = ('\u{a1}'..='\u{17f}').filter(|&ch| font.lookup_glyph_index(ch) != 0);
        for ch in (' '..='~').chain(extra) {
            let needed = ch.is_ascii();
            let m = font.metrics(ch, px);
            if m.width as u32 + 2 * PAD > SIZE || m.height as u32 + 2 * PAD > SIZE {
                if !needed {
                    continue;
                }
                return Err(format!(
                    "its {ch:?} is too big for the {SIZE}px text texture"
                ));
            }
            let (m, bitmap) = font.rasterize(ch, px);
            let (gw, gh) = (m.width as u32, m.height as u32);
            if x + gw + PAD > SIZE {
                (x, y, row_h) = (PAD, y + row_h + PAD, 0);
            }
            if x + gw + PAD > SIZE || y + gh + PAD > SIZE {
                if !needed {
                    break;
                }
                return Err(format!("its glyphs don't fit the {SIZE}px text texture"));
            }
            for row in 0..gh {
                for col in 0..gw {
                    let a = bitmap[(row * gw + col) as usize];
                    let i = (((y + row) * SIZE + x + col) * 4) as usize;
                    self.rgba[i..i + 4].copy_from_slice(&[255, 255, 255, a]);
                }
            }
            let s = SIZE as f32;
            glyphs.insert(
                ch,
                Glyph {
                    uv: [
                        x as f32 / s,
                        y as f32 / s,
                        (x + gw) as f32 / s,
                        (y + gh) as f32 / s,
                    ],
                    offset: [m.xmin as f32, -(m.ymin as f32 + gh as f32)],
                    size: [gw as f32, gh as f32],
                    advance: m.advance_width,
                },
            );
            x += gw + PAD;
            row_h = row_h.max(gh);
        }
        self.pen = [x, y, row_h];
        Ok(glyphs)
    }

    /// Lays out one line of text; unknown characters advance like a space.
    pub fn layout(
        &self,
        face: Face,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        align: Align,
    ) -> Vec<Placed> {
        let glyph = |c: &char| match face {
            Face::Sign => self.signs.get(c).or_else(|| self.glyphs.get(c)),
            Face::Reading => self.glyphs.get(c),
        };
        let scale = size / GLYPH_PX;
        let space = glyph(&' ').map_or(GLYPH_PX * 0.3, |g| g.advance);
        let width: f32 = text
            .chars()
            .map(|c| glyph(&c).map_or(space, |g| g.advance))
            .sum::<f32>()
            * scale;
        let mut pen = match align {
            Align::Left => x,
            Align::Center => x - width / 2.0,
            Align::Right => x - width,
        };
        let baseline = y + self.ascent * scale;
        let mut out = Vec::new();
        for c in text.chars() {
            let Some(g) = glyph(&c) else {
                pen += space * scale;
                continue;
            };
            if g.size[0] > 0.0 {
                let (gx, gy) = (pen + g.offset[0] * scale, baseline + g.offset[1] * scale);
                out.push(Placed {
                    rect: [gx, gy, g.size[0] * scale, g.size[1] * scale],
                    uv: g.uv,
                });
            }
            pen += g.advance * scale;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_font_that_wont_read_is_an_error() {
        assert!(Atlas::from_font(b"not a font").is_err());
    }

    #[test]
    fn the_games_font_has_every_letter_its_words_use() {
        let atlas = Atlas::build().unwrap();
        for file in last_harvest_game::TABLES {
            let text = last_harvest_game::built_in_table(file).unwrap();
            for line in text.lines().map(|l| l.split('#').next().unwrap_or("")) {
                let missing: String = line
                    .chars()
                    .filter(|c| !c.is_whitespace() && !atlas.glyphs.contains_key(c))
                    .collect();
                assert!(missing.is_empty(), "{file}: no {missing:?} for {line:?}");
            }
        }
        for c in "áéíóúüñÁÉÍÓÚÜÑ¿¡ºª«»çãõàèêëïôßæøåłşğőů".chars()
        {
            assert!(atlas.glyphs.contains_key(&c), "{c}");
        }
    }

    #[test]
    fn the_game_measures_text_as_it_draws() {
        let atlas = Atlas::build().unwrap();
        for (face, size) in [(Face::Reading, 20.0), (Face::Sign, 40.0)] {
            let of = match face {
                Face::Reading => &atlas.glyphs,
                Face::Sign => &atlas.signs,
            };
            for (c, g) in of {
                let measured = last_harvest_game::text_width(&c.to_string(), size);
                let drawn = g.advance * size / GLYPH_PX;
                assert!((measured - drawn).abs() < 0.01, "{face:?} {c:?}");
            }
            let space = last_harvest_game::text_width(" ", size);
            for unknown in ["\u{a0}", "\u{4e00}"] {
                assert_eq!(last_harvest_game::text_width(unknown, size), space);
            }
        }
    }

    #[test]
    fn the_signs_face_has_every_letter_the_languages_use() {
        let atlas = Atlas::build().unwrap();
        for c in (' '..='~').chain("áéíóúüñÁÉÍÓÚÜÑ¿¡".chars()) {
            assert!(atlas.signs.contains_key(&c), "{c}");
        }
    }

    #[test]
    fn builds_and_lays_out_text() {
        let atlas = Atlas::build().unwrap();
        assert!(atlas.glyphs.contains_key(&'A'));
        let left = atlas.layout(Face::Reading, "Hi", 0.0, 0.0, 24.0, Align::Left);
        let centered = atlas.layout(Face::Reading, "Hi", 100.0, 0.0, 24.0, Align::Center);
        assert_eq!(left.len(), 2);
        assert!(centered[0].rect[0] < 100.0 && centered[1].rect[0] > 100.0 - 24.0);
    }
}
