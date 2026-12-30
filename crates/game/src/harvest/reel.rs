//! The draw before an upgrade: each level-up card spins through upgrades' pictures and stops one after another, a rare
//! or found one late. What was dealt is settled before the first turn, so skipping the show changes nothing.

use super::powerups::book;
use super::{CARDS_IN, Card, Choice, Harvest};
use crate::art::Art;
use crate::fmath as fm;
use crate::tuning::tuning;

/// Seconds after the last card stops before one can be taken, so the press that skipped the draw doesn't also pick.
const SETTLE: f32 = 0.15;
/// Pictures a second, before the reel slows.
const PACE: f32 = 14.0;

/// A card for more than the usual level, which its reel holds back.
fn prize(c: &Choice) -> bool {
    c.rare || c.found
}

/// A card's reel partway: how many pictures have passed, and the one it stops on.
#[derive(Clone, Copy)]
pub(super) struct Turning {
    pub at: f32,
    pub stop: i32,
    /// How fast it still turns, from 1 down to 0.
    pub speed: f32,
    /// Held on a rare or found card, past when an everyday one would have stopped.
    pub held: bool,
}

impl Harvest {
    /// When card `i` stops, on the cards' own clock. Cards dealt together stop in turn.
    pub(super) fn reel_stop(&self, choices: &[Choice; 3], i: usize) -> f32 {
        let t = tuning();
        if t.reel <= 0.0 {
            return self.dealt[i];
        }
        let together = |j: &usize| self.dealt[*j] == self.dealt[i];
        let before = (0..i).filter(together).count() as f32;
        let prizes = (0..=i)
            .filter(together)
            .filter(|&j| prize(&choices[j]))
            .count() as f32;
        self.dealt[i] + CARDS_IN + t.reel + t.reel_each * before + t.reel_rare * prizes
    }

    pub(super) fn last_stop(&self, choices: &[Choice; 3]) -> f32 {
        (0..3)
            .map(|i| self.reel_stop(choices, i))
            .fold(0.0, f32::max)
    }

    /// When a card can be taken.
    pub(super) fn cards_ready(&self, choices: &[Choice; 3]) -> f32 {
        if tuning().reel <= 0.0 {
            CARDS_IN + self.last_stop(choices)
        } else {
            self.last_stop(choices) + SETTLE
        }
    }

    /// Whether a press at `t` skips to the last card's stop: once the cards are in, so one left over from the fight
    /// doesn't.
    pub(super) fn reel_skips(&self, choices: &[Choice; 3], t: f32) -> bool {
        let dealt = self.dealt.iter().copied().fold(0.0, f32::max);
        t > dealt + CARDS_IN && t < self.last_stop(choices)
    }

    /// Whether a card stopped after `from` and by `to`, and whether one of those was a prize.
    pub(super) fn reel_stopped(&self, choices: &[Choice; 3], from: f32, to: f32) -> Option<bool> {
        if tuning().reel <= 0.0 {
            return None;
        }
        (0..3)
            .filter(|&i| {
                let stop = self.reel_stop(choices, i);
                from < stop && stop <= to
            })
            .map(|i| prize(&choices[i]))
            .reduce(|a, b| a || b)
    }

    /// Whether the step on from `was` is the first since cards were dealt.
    pub(super) fn reel_starts(&self, was: f32) -> bool {
        tuning().reel > 0.0 && self.dealt.contains(&was)
    }

    /// Whether a picture went by on the first card still turning.
    pub(super) fn reel_ticks(&self, choices: &[Choice; 3], was: f32, t: f32) -> bool {
        (0..3)
            .find_map(|i| Some((self.reel_at(choices, i, was)?, self.reel_at(choices, i, t)?)))
            .is_some_and(|(a, b)| a.at.floor() != b.at.floor())
    }

    /// Card `i`'s reel at `t`, or None once it has stopped.
    pub(super) fn reel_at(&self, choices: &[Choice; 3], i: usize, t: f32) -> Option<Turning> {
        let (start, end) = (self.dealt[i], self.reel_stop(choices, i));
        if t >= end {
            return None;
        }
        let stop = ((end - start) * PACE).round().max(1.0);
        let left = 1.0 - ((t - start) / (end - start)).clamp(0.0, 1.0);
        Some(Turning {
            at: stop * (1.0 - left * left * left),
            stop: stop as i32,
            speed: left * left,
            held: prize(&choices[i]) && t > end - tuning().reel_rare,
        })
    }

    /// How far the cards are knocked at `t` by reels stopping, in pixels.
    pub(super) fn reel_jolt(&self, choices: &[Choice; 3], t: f32) -> [f32; 2] {
        if !crate::comfort::get().shake || tuning().reel <= 0.0 {
            return [0.0; 2];
        }
        let mut out = [0.0; 2];
        for (i, card) in choices.iter().enumerate() {
            let past = t - self.reel_stop(choices, i);
            let (size, lasts) = if prize(card) {
                (16.0, 0.35)
            } else {
                (5.0, 0.12)
            };
            if (0.0..lasts).contains(&past) {
                let left = 1.0 - past / lasts;
                out[0] += fm::sin(past * 75.0) * size * 0.5 * left;
                out[1] += fm::cos(past * 95.0) * size * left;
            }
        }
        out
    }

    /// The picture `m` places along card `i`'s reel: the card's own where it stops, else any the player has unlocked.
    pub(super) fn reel_picture(&self, up: usize, i: usize, m: i32, stop: i32) -> Art {
        let defs = &book().defs;
        if m == stop {
            return defs[up].icon;
        }
        let shown: Vec<usize> = (0..defs.len())
            .filter(|&d| d != up && defs[d].kind != Card::Filler && self.progress.owns(d))
            .collect();
        let n = (m.unsigned_abs() as usize * 7 + i * 11 + self.level as usize * 5)
            .checked_rem(shown.len())
            .map_or(up, |k| shown[k]);
        defs[n].icon
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Phase, Sfx};
    use super::*;
    use crate::{Buttons, Input};

    const DT: f32 = 1.0 / 60.0;

    fn dealt(rare: Option<usize>) -> Harvest {
        let mut h = Harvest::new(4);
        h.deal_cards_with_rerolls(1);
        if let Phase::LevelUp { choices, t, .. } = &mut h.phase {
            *t = 0.0;
            for (i, c) in choices.iter_mut().enumerate() {
                (c.rare, c.found) = (rare == Some(i), false);
            }
        }
        h
    }

    fn cards(h: &Harvest) -> ([Choice; 3], f32, bool) {
        let Phase::LevelUp {
            choices, t, picked, ..
        } = h.phase
        else {
            panic!("no cards")
        };
        (choices, t, picked.is_some())
    }

    /// Steps with `pressed` until `done`, giving the seconds it took and the sounds.
    fn until(h: &mut Harvest, done: impl Fn(&Harvest) -> bool) -> (f32, Vec<Sfx>) {
        let (mut n, mut sounds) = (0, Vec::new());
        while !done(h) {
            h.update(&Input::default(), DT, &mut sounds);
            n += 1;
            assert!(n < 1000);
        }
        (n as f32 * DT, sounds)
    }

    fn press(h: &mut Harvest, b: Buttons) {
        let input = Input {
            held: b,
            pressed: b,
            ..Input::default()
        };
        h.update(&input, DT, &mut Vec::new());
    }

    fn ready(h: &Harvest) -> bool {
        let (choices, t, _) = cards(h);
        t > h.cards_ready(&choices)
    }

    #[test]
    fn the_cards_stop_in_turn_and_a_rare_one_late() {
        let stops = |h: &Harvest| [0, 1, 2].map(|i| h.reel_stop(&cards(h).0, i));
        let mut plain = dealt(None);
        let [a, b, c] = stops(&plain);
        assert!(CARDS_IN < a && a < b && b < c);
        let (secs, sounds) = until(&mut plain, ready);
        assert!(secs < 2.0, "an everyday draw is quick: {secs}");
        let count = |sounds: &[Sfx], s: Sfx| sounds.iter().filter(|&&x| x == s).count();
        assert_eq!(sounds[0], Sfx::ReelStart);
        assert_eq!(count(&sounds, Sfx::ReelStart), 1);
        assert_eq!(count(&sounds, Sfx::ReelStop), 3);
        assert!(count(&sounds, Sfx::ReelTick) > 5);

        let mut rare = dealt(Some(1));
        let [x, y, z] = stops(&rare);
        assert!(x == a && y > b + 0.3 && z > y, "the last waits for it");
        let (_, sounds) = until(&mut rare, ready);
        assert_eq!(count(&sounds, Sfx::ReelRare), 1);
        assert_eq!(count(&sounds, Sfx::ReelStop), 2);
    }

    #[test]
    fn a_press_skips_to_the_cards_dealt_without_taking_one() {
        let mut h = dealt(Some(2));
        let was = cards(&h).0.map(|c| (c.up, c.rare));
        press(&mut h, Buttons::X);
        assert!(!ready(&h) && cards(&h).1 < CARDS_IN, "still sliding in");
        until(&mut h, |h| cards(h).1 > CARDS_IN + 0.05);
        press(&mut h, Buttons::X);
        let (choices, t, picked) = cards(&h);
        assert!(!picked && t >= h.last_stop(&choices));
        press(&mut h, Buttons::X);
        assert!(!cards(&h).2, "a double press takes nothing");
        until(&mut h, ready);
        assert_eq!(cards(&h).0.map(|c| (c.up, c.rare)), was);
        press(&mut h, Buttons::X);
        assert!(cards(&h).2);
    }

    #[test]
    fn a_reroll_spins_all_three_again_and_a_banish_only_its_card() {
        let mut h = dealt(None);
        until(&mut h, ready);
        press(&mut h, Buttons::R1);
        let spinning = |h: &Harvest| {
            let (choices, t, _) = cards(h);
            [0, 1, 2].map(|i| h.reel_at(&choices, i, t).is_some())
        };
        assert_eq!(spinning(&h), [true; 3]);
        until(&mut h, ready);
        press(&mut h, Buttons::L1);
        assert_eq!(spinning(&h), [true, false, false]);
    }

    #[test]
    fn a_reel_ends_on_its_own_card() {
        let h = dealt(None);
        let (choices, ..) = cards(&h);
        for i in 0..3 {
            let end = h.reel_stop(&choices, i);
            let r = h.reel_at(&choices, i, end - 0.001).unwrap();
            assert!((r.at - r.stop as f32).abs() < 0.01);
            assert!(h.reel_at(&choices, i, end).is_none());
        }
    }
}
