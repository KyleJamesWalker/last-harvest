//! Extras a free copy earns by watching an ad, and a bought one has: more banishes, rerolls and favors in a run, and
//! one return from the dead. `tuning.txt` `[offers]` sets the numbers. Without a platform that has ads, none of it
//! shows and a run plays as `[levelup]` says.

use super::player::ME;
use super::replay::{Op, Set};
use super::{Flow, Harvest, online};
use crate::strings::{tr, trf};
use crate::{Align, Buttons, Canvas, Input, Offer, SCREEN_H, SCREEN_W, Sfx};

const RAISE: [f32; 4] = [212.0, 420.0, 600.0, 110.0];
const REST: [f32; 4] = [212.0, 560.0, 600.0, 110.0];
/// Seconds before the prompt takes a press, so one meant for the fight doesn't answer it.
const SETTLE: f32 = 0.8;

/// A run's extras as it stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Offers {
    /// Banishes, rerolls and favors the run may still spend between them; none leaves each its own count alone.
    pub uses: Option<u32>,
    pub raises: u32,
    /// The platform can grant more uses, and a raise, just now.
    pub ready: [bool; 2],
    /// The player has fallen and is asked whether to rise: seconds since.
    pub grave: Option<f32>,
    pub want: Option<Offer>,
}

impl Harvest {
    /// The player has fallen and is asked whether to rise.
    pub(crate) fn raise_asked(&self) -> bool {
        self.offers.grave.is_some()
    }

    pub(crate) fn networked(&self) -> bool {
        self.net.role != online::Role::Off
    }

    /// The banishes, rerolls or favors left of a count of `n`.
    pub(super) fn uses_left(&self, n: u32) -> u32 {
        self.offers.uses.map_or(n, |u| u.min(n))
    }

    pub(super) fn spend_use(&mut self) {
        if let Some(u) = &mut self.offers.uses {
            *u = u.saturating_sub(1);
        }
    }

    /// More uses would let the run spend one of a count of `n`, and the platform can grant them.
    pub(super) fn uses_offered(&self, n: u32) -> bool {
        n > 0 && self.offers.uses == Some(0) && self.offers.ready[0]
    }

    /// Whether the platform can grant more uses and a raise now.
    pub fn set_offers_ready(&mut self, uses: bool, raise: bool) {
        self.tape_set(Set::Offers([uses, raise]));
        self.offers.ready = [uses, raise];
    }

    /// Gives what `offer` earned. The replay keeps it.
    pub fn grant(&mut self, offer: Offer, sounds: &mut Vec<Sfx>) {
        match offer {
            Offer::Uses => {
                let more = crate::tuning::tuning().offer_uses as u8;
                self.op(Op::Uses(more), sounds);
            }
            Offer::Raise => self.op(Op::Raise, sounds),
            Offer::Break => {}
        }
    }

    /// An ad brought the fallen player back.
    pub(super) fn rise_again(&mut self, sounds: &mut Vec<Sfx>) {
        if self.offers.grave.take().is_none() || self.offers.raises == 0 {
            return;
        }
        self.offers.raises -= 1;
        self.revive(ME, sounds, &mut Flow::default());
        // It came from no vaccine, so it uses none up.
        self.players[ME].revived -= 1;
    }

    /// Whether the player, just fallen, is asked first.
    pub(super) fn raise_offered(&self) -> bool {
        self.offers.raises > 0 && self.offers.ready[1]
    }

    pub(super) fn grave(&mut self, input: &Input, dt: f32, sounds: &mut Vec<Sfx>) {
        let Some(t) = self.offers.grave.as_mut() else {
            return;
        };
        *t += dt;
        if *t < SETTLE {
            return;
        }
        let tapped = |[x, y, w, h]: [f32; 4]| {
            input.touch.is_some_and(|[px, py]| {
                input.touch_started && (x..x + w).contains(&px) && (y..y + h).contains(&py)
            })
        };
        if input.pressed.contains(Buttons::X) || tapped(RAISE) {
            self.offers.want = Some(Offer::Raise);
            sounds.push(Sfx::MenuOpen);
        } else if input.pressed.contains(Buttons::B) || tapped(REST) {
            self.offers.raises = 0;
            self.offers.grave = None;
        }
    }

    pub(super) fn draw_grave(&self, c: &mut Canvas) {
        let Some(t) = self.offers.grave else { return };
        let k = (t / SETTLE).min(1.0);
        c.rect(0.0, 0.0, SCREEN_W, SCREEN_H, [0.0, 0.0, 0.0, 0.7 * k]);
        let mid = SCREEN_W / 2.0;
        c.text_centered(150.0, 14.0, [0.4, 1.0, 0.5, k], tr("offers.raise_title"));
        let text = if self.offers.uses.is_some() {
            tr("offers.raise_ad")
        } else {
            tr("offers.raise_text")
        };
        c.label(text, mid, 290.0, 36.0, [1.0, 1.0, 1.0, k], Align::Center);
        if t >= SETTLE {
            crate::menu::button(c, RAISE, tr("offers.raise"), true);
            crate::menu::button(c, REST, tr("offers.rest"), false);
        }
    }

    /// What a level-up key says after its name: how many are left, or what an ad adds.
    pub(super) fn uses_label(&self, n: u32) -> String {
        if self.uses_offered(n) {
            format!("+{}", crate::tuning::tuning().offer_uses)
        } else {
            self.uses_left(n).to_string()
        }
    }

    /// The top screen's line while an ad would give more uses.
    pub(super) fn uses_hint(&self) -> Option<String> {
        self.uses_offered(self.banishes + self.rerolls + self.favors)
            .then(|| trf("offers.more", &[&crate::tuning::tuning().offer_uses]))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Phase;
    use super::super::replay::{Nothing, Replay, Setup, play};
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn free(seed: u64) -> Harvest {
        Setup {
            uses: Some(1),
            raises: 1,
            mates: false,
            ..Setup::night(seed)
        }
        .harvest()
    }

    fn step(h: &mut Harvest, pressed: Buttons) -> Flow {
        let input = Input {
            held: pressed,
            pressed,
            ..Default::default()
        };
        h.update(&input, DT, &mut Vec::new())
    }

    fn wait(h: &mut Harvest, secs: f32) {
        for _ in 0..(secs / DT) as u32 {
            step(h, Buttons::NONE);
        }
    }

    #[test]
    fn a_free_run_spends_one_use_then_two_an_ad_up_to_what_a_bought_one_has() {
        let mut h = free(3);
        h.set_offers_ready(true, true);
        let t = crate::tuning::tuning();
        let bought = (t.banish + t.reroll) as u32;
        let (mut spent, mut ads) = (0, 0);
        h.op(Op::Deal, &mut Vec::new());
        wait(&mut h, 2.0);
        for button in [Buttons::R1, Buttons::L1].repeat(12) {
            let before = h.banishes + h.rerolls;
            let flow = step(&mut h, button);
            spent += before - (h.banishes + h.rerolls);
            if let Some(offer) = flow.offer {
                assert_eq!(offer, Offer::Uses);
                assert_eq!(spent, 1 + 2 * ads, "an ad is offered once all are spent");
                h.grant(offer, &mut Vec::new());
                ads += 1;
            }
            wait(&mut h, 1.0);
        }
        assert_eq!((spent, ads), (bought, 2));
    }

    #[test]
    fn with_no_ad_loaded_a_spent_run_offers_nothing() {
        let mut h = free(3);
        h.op(Op::Deal, &mut Vec::new());
        wait(&mut h, 2.0);
        step(&mut h, Buttons::R1);
        wait(&mut h, 1.0);
        assert!(step(&mut h, Buttons::R1).offer.is_none());
        h.players[ME].hp = 0.0;
        h.op(Op::Resume, &mut Vec::new());
        wait(&mut h, 0.1);
        assert!(h.over(), "a fall is a fall");
    }

    #[test]
    fn the_fallen_rise_once_and_a_run_ends_only_at_the_fall_that_holds() {
        let mut h = free(5);
        h.set_offers_ready(false, true);
        h.players[ME].hp = 0.0;
        assert!(step(&mut h, Buttons::NONE).ended.is_none());
        assert!(
            step(&mut h, Buttons::X).offer.is_none(),
            "a press from the fight doesn't answer"
        );
        wait(&mut h, SETTLE + 0.1);
        assert_eq!(step(&mut h, Buttons::X).offer, Some(Offer::Raise));
        wait(&mut h, 1.0);
        assert!(h.raise_asked(), "an ad left early asks again");
        h.grant(Offer::Raise, &mut Vec::new());
        assert!(h.players[ME].hp > 0.0 && h.players[ME].revived == 0);
        wait(&mut h, 0.5);
        h.players[ME].hp = 0.0;
        assert!(step(&mut h, Buttons::NONE).ended.is_some(), "only once");
    }

    #[test]
    fn choosing_rest_ends_the_run() {
        let mut h = free(5);
        h.set_offers_ready(false, true);
        h.players[ME].hp = 0.0;
        wait(&mut h, SETTLE + 0.1);
        assert!(step(&mut h, Buttons::B).ended.is_none());
        assert!(step(&mut h, Buttons::NONE).ended.is_some());
    }

    #[test]
    fn a_replay_plays_the_ads_uses_and_the_rise_again() {
        let mut h = free(9);
        h.record(Vec::new());
        h.set_offers_ready(true, true);
        wait(&mut h, 1.0);
        h.op(Op::Deal, &mut Vec::new());
        wait(&mut h, 2.0);
        for _ in 0..2 {
            step(&mut h, Buttons::R1);
            wait(&mut h, 1.0);
        }
        h.grant(Offer::Uses, &mut Vec::new());
        step(&mut h, Buttons::R1);
        wait(&mut h, 1.0);
        h.op(Op::Resume, &mut Vec::new());
        // Nothing is touched outside the tape: the dead have to bite the player down.
        let mut rose = false;
        for _ in 0..(400.0 / DT) as u32 {
            if h.over() {
                break;
            }
            if matches!(h.phase, Phase::LevelUp { .. }) {
                step(&mut h, Buttons::X);
                continue;
            }
            step(&mut h, Buttons::NONE);
            if h.offers.grave.is_some_and(|t| t > SETTLE) {
                h.grant(Offer::Raise, &mut Vec::new());
                rose = true;
            }
        }
        assert!(rose && h.over(), "fell twice");
        let bytes = h.stop_recording().pop().or(h.take_replays().pop());
        let replay = Replay::read(&bytes.expect("a recording")).unwrap();
        assert_eq!((replay.setup.uses, replay.setup.raises), (Some(1), 1));
        assert_eq!(play(&replay, &mut Nothing).drift, None);
    }
}
