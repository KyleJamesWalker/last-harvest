//! A scripted teammate in this device's first seat, and what that seat did over the night as this device saw it.

use crate::harvest::online::{Drift, drift};
use crate::harvest::teammate::{Rule, SeatReport, Teammate};
use crate::{Game, Input, State};

impl Game {
    /// Readies a game nobody watches: past the how-to, with player card `card` and at `difficulty` when given.
    pub fn unattended(&mut self, card: Option<&str>, difficulty: Option<crate::Difficulty>) {
        let save = self.save().clone();
        self.load(crate::Save {
            how_to_seen: true,
            player: card.map_or(save.player, crate::save::LookId::new),
            difficulty: difficulty.unwrap_or(save.difficulty),
            ..save
        });
    }

    /// The teammate's buttons for this device's first seat over the next `dt` seconds, and the rule that chose them;
    /// none outside a run.
    pub fn teammate_input(&self, t: &mut Teammate, dt: f32) -> Option<(Input, Rule)> {
        let State::Harvest(h) = &self.state else {
            return None;
        };
        Some(t.play(h, dt))
    }

    /// This device's first seat's night so far; none outside a run.
    pub fn seat_report(&self) -> Option<SeatReport> {
        let State::Harvest(h) = &self.state else {
            return None;
        };
        let prediction = self
            .net
            .as_ref()
            .map_or_else(Drift::default, |n| drift(n.prediction().to_vec()));
        Some(h.seat_report(prediction))
    }
}
