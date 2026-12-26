//! The words on an upgrade card and where they go: each shrinks or wraps to stay on its card and off the others.

use super::powerups::{Def, Kind};
use crate::strings::{tr, trf};
use crate::{comfort, fit};

/// How wide the words' part of a card is, from its icon to its right margin.
pub(super) const ROOM: f32 = super::CARD_W - 28.0 - LEFT;
/// Where the words start, from the card's left edge.
pub(super) const LEFT: f32 = 32.0 + 96.0;

/// The smallest words on a card, 12 pixels on a 480-line screen.
const LEAST: f32 = 20.0;
const NAME: f32 = 40.0;
const NAME_LEAST: f32 = NAME * 2.0 / 3.0;
const SMALL: f32 = 26.0;
/// The largest size of which two lines fit under the name.
const TWO_LINES: f32 = 30.0;
const PITCH: f32 = 1.15;
/// The largest size the line under a tag has room for.
const MOST: f32 = 34.0;
/// How much smaller a line may get before it wraps instead.
const WRAP_PAST: f32 = 2.0;

pub(super) struct Words {
    pub name: String,
    /// What makes the card special, in its corner.
    pub corner: Option<String>,
    pub tag: String,
    pub blurb: String,
}

/// One line on a card. `x` is from the left of the words' part, or its right for the corner and the tag.
#[derive(Clone, Debug)]
pub(super) struct Line {
    pub text: String,
    pub y: f32,
    pub size: f32,
}

pub(super) struct Layout {
    pub name: Line,
    pub corner: Option<Line>,
    pub tag: Line,
    pub blurb: Vec<Line>,
}

impl Words {
    /// The words of `def`'s card for going from level `from` to `to`.
    pub fn new(def: &Def, (from, to): (u32, u32), rare: bool, found: bool, favored: bool) -> Self {
        let level = match def.kind {
            Kind::Filler => String::new(),
            _ if favored => trf("cards.favored", &[&to]),
            _ if from == 0 && to > 1 => trf("cards.new_at", &[&to]),
            _ if from == 0 => tr("cards.new").into(),
            _ => trf("cards.level", &[&to]),
        };
        let zone = if def.zone.is_none() && def.kind == Kind::Passive {
            tr("cards.passive").into()
        } else {
            def.zone_tag()
        };
        let corner = if found {
            Some("cards.found")
        } else if rare && to > def.max {
            Some("cards.breaker")
        } else {
            rare.then_some("cards.rare")
        };
        Self {
            name: def.name.show().into(),
            corner: corner.map(|key| tr(key).into()),
            tag: format!("{zone}  {level}").trim().into(),
            blurb: def.change(from, to),
        }
    }

    pub fn laid_out(&self) -> Layout {
        let line = |text: &str, y: f32, size: f32, room: f32, least: f32| {
            let (text, fits) = fit::line(text, comfort::text(size), room, least);
            Line {
                text,
                y: y - (fits - size) / 2.0,
                size: fits,
            }
        };
        let corner = self
            .corner
            .as_ref()
            .map(|c| line(c, 16.0, 30.0, ROOM / 2.0, LEAST));
        let beside_name = 16.0
            + corner
                .as_ref()
                .map_or(fit::text_width(&self.tag, LEAST).min(ROOM / 2.0), |c| {
                    fit::text_width(&c.text, c.size)
                });
        let name = line(&self.name, 12.0, NAME, ROOM - beside_name, NAME_LEAST);
        let tag = if corner.is_some() {
            line(&self.tag, 52.0, SMALL, ROOM, LEAST)
        } else {
            let left = ROOM - fit::text_width(&name.text, name.size) - 16.0;
            line(&self.tag, 16.0, SMALL, left, LEAST)
        };
        let beside_tag = if corner.is_some() {
            ROOM - fit::text_width(&tag.text, tag.size) - 24.0
        } else {
            ROOM
        };
        Layout {
            blurb: blurb(&self.blurb, beside_tag),
            name,
            corner,
            tag,
        }
    }
}

/// The blurb's lines at the largest size that holds them: one under the name, or under a tag that leaves it no room
/// there, or else two, the first beside the tag.
fn blurb(text: &str, first: f32) -> Vec<Line> {
    let most = comfort::text(SMALL).min(MOST);
    let one = |room: f32| most.min((room - 0.1) / fit::em(text).max(1e-3));
    let single = |text: String, size: f32, y: f32| {
        let y = y - (size - SMALL) / 2.0;
        vec![Line { text, y, size }]
    };
    let (beside, under) = (one(first), one(ROOM));
    let (size, y) = if under > beside {
        (under, 92.0)
    } else {
        (beside, 62.0)
    };
    let rooms = [first, ROOM];
    let two = |size: f32, lines: Vec<String>| {
        let top = 60.0 - (size - SMALL) * 1.2;
        let lines = lines.into_iter().enumerate();
        lines
            .map(|(i, text)| Line {
                text,
                y: top + i as f32 * size * PITCH,
                size,
            })
            .collect()
    };
    let mut wrapped = most.min(TWO_LINES);
    // Beside a long tag the first line would hold only a word or two.
    let roomy = first >= ROOM / 2.0 || size < LEAST;
    while roomy && wrapped >= LEAST && wrapped > size + WRAP_PAST {
        if let Some(lines) = fit::split(text, wrapped, &rooms) {
            return two(wrapped, lines);
        }
        wrapped -= 0.5;
    }
    if size >= LEAST {
        return single(text.into(), size, y);
    }
    match fit::split(text, LEAST, &rooms).unwrap_or_else(|| fit::split_and_cut(text, LEAST, &rooms))
    {
        lines if lines.len() == 2 => two(LEAST, lines),
        _ => single(fit::cut(text, LEAST, ROOM), LEAST, 92.0),
    }
}

#[cfg(test)]
mod tests {
    use super::super::powerups::book;
    use super::*;
    use crate::comfort::{Comfort, set, set_view_scale};
    use crate::save::TextSize;
    use crate::strings::{languages, set_device_language};

    /// Runs `check` at every text size, on a whole screen and on the smallest split view, naming each.
    fn at_every_size(mut check: impl FnMut(&str)) {
        for text in [TextSize::Normal, TextSize::Large] {
            for view in [None, Some(0.625), Some(0.45)] {
                set(Comfort {
                    text,
                    ..Comfort::default()
                });
                set_view_scale(view);
                check(&format!("{text:?} text, view {view:?}"));
            }
        }
        set(Comfort::default());
        set_view_scale(None);
    }

    /// The places its words' ink takes on a card: across from the words' left edge, and down from the card's top.
    fn inked(l: &Layout) -> Vec<(&Line, [f32; 4])> {
        let ink = |line: &'_ Line, right: bool| {
            let w = fit::text_width(&line.text, line.size);
            let x = if right { ROOM - w } else { 0.0 };
            [x, line.y + 0.28 * line.size, x + w, line.y + line.size]
        };
        let lefts = std::iter::once(&l.name).chain(&l.blurb);
        let rights = l.corner.iter().chain([&l.tag]);
        lefts
            .map(|line| (line, ink(line, false)))
            .chain(rights.map(|line| (line, ink(line, true))))
            .filter(|(line, _)| !line.text.is_empty())
            .collect()
    }

    /// What is wrong with where a card's words are.
    fn faults(l: &Layout) -> Vec<String> {
        let mut out = Vec::new();
        let placed = inked(l);
        for (i, (line, b)) in placed.iter().enumerate() {
            let low = line.y + 1.2 * line.size;
            if b[0] < -0.1 || b[2] > ROOM + 0.1 || b[1] < 0.0 || low > super::super::CARD_H {
                out.push(format!("{:?} is off the card at {b:?}, {low}", line.text));
            }
            if line.size < LEAST {
                out.push(format!("{:?} is too small at {}", line.text, line.size));
            }
            for (other, o) in &placed[i + 1..] {
                if b[0] < o[2] && o[0] < b[2] && b[1] < o[3] && o[1] < b[3] {
                    out.push(format!("{:?} runs into {:?}", line.text, other.text));
                }
            }
        }
        out
    }

    #[test]
    fn every_card_holds_all_its_words_in_every_language() {
        let mut wrong = Vec::new();
        for (code, _) in languages() {
            set_device_language(code);
            at_every_size(|how| {
                for (i, def) in book().defs.iter().enumerate() {
                    for from in 0..=def.max + 1 {
                        for (rare, found, favored) in [
                            (false, false, false),
                            (false, false, true),
                            (true, false, false),
                            (true, false, true),
                            (false, true, false),
                            (true, true, false),
                        ] {
                            let to = from + 1 + u32::from(rare);
                            let words = Words::new(def, (from, to), rare, found, favored);
                            let l = words.laid_out();
                            let mut bad = faults(&l);
                            let blurb: Vec<&str> = l
                                .blurb
                                .iter()
                                .flat_map(|b| b.text.split_whitespace())
                                .collect();
                            let whole: Vec<&str> = words.blurb.split_whitespace().collect();
                            if blurb != whole {
                                bad.push(format!("{blurb:?} is cut short"));
                            }
                            if l.name.text != words.name || l.tag.text != words.tag {
                                bad.push(format!("{:?}, {:?} is cut short", l.name, l.tag));
                            }
                            if l.corner.map(|c| c.text) != words.corner {
                                bad.push("the corner is cut short".into());
                            }
                            for b in bad {
                                wrong.push(format!("{} {i} {from}>{to} {how}: {b}", code));
                            }
                        }
                    }
                }
            });
        }
        set_device_language("");
        assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
    }

    #[test]
    fn a_mods_words_of_any_length_stay_on_their_card() {
        let texts = [
            String::new(),
            "i".into(),
            "W".repeat(400),
            "WIDE LOAD ".repeat(40),
            "Shoots what's ahead and then ".repeat(3),
            "Damage 1000000 > 2000000   ".repeat(6),
            "word ".repeat(300),
        ];
        at_every_size(|how| {
            for name in &texts {
                for tag in &texts {
                    for blurb in &texts {
                        for corner in [None, Some("Level breaker!".into()), Some("W".repeat(90))] {
                            let words = Words {
                                name: name.clone(),
                                corner,
                                tag: tag.clone(),
                                blurb: blurb.clone(),
                            };
                            let bad = faults(&words.laid_out());
                            assert!(bad.is_empty(), "{how}: {bad:?}");
                        }
                    }
                }
            }
        });
    }

    #[test]
    fn no_powerups_name_is_cut_short_where_it_is_shown() {
        use crate::SCREEN_W;
        for (code, _) in languages() {
            set_device_language(code);
            at_every_size(|how| {
                let whole = |text: String, size: f32, room: f32| {
                    let (shown, _) = fit::line(&text, comfort::text(size), room, size * 2.0 / 3.0);
                    assert_eq!(shown, text, "{code}, {how}: cut to {room}");
                };
                for def in &book().defs {
                    let name = def.name.show();
                    let loud = name.to_uppercase();
                    let next = trf("title.next", &[&name, &def.unlock.text()]);
                    whole(next, 24.0, SCREEN_W - 48.0);
                    whole(trf("run.found", &[&loud]), 44.0, SCREEN_W - 48.0);
                    whole(trf("run.breaker", &[&loud, &99]), 44.0, SCREEN_W - 48.0);
                    let k = comfort::text(24.0) / 24.0;
                    let damage = fit::text_width("999,999", 24.0 * k);
                    whole(name.into(), 24.0, 290.0 * k - 12.0 - damage);
                    whole(
                        format!("{name}  level breaker 99  on cooldown"),
                        32.0,
                        596.0,
                    );
                }
            });
        }
        set_device_language("");
    }
}
