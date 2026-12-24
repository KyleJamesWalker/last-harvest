//! What a guest's end screen says after a night with a host's content: how much of it the player met, where it comes
//! from, and that store page.

use crate::data::{self, Origin};
use crate::harvest::{self, Harvest, Run};
use crate::strings::{tr, trf};
use crate::{Ask, Buttons, Game, Input};

/// What a host's content adds to this game's own, by place in the data they make together.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Extra {
    kinds: u64,
    powerups: u64,
    maps: Vec<String>,
}

/// The ids of every kind of zombie, powerup and map in the data in use.
pub(crate) struct Known {
    kinds: Vec<String>,
    powerups: Vec<String>,
    maps: Vec<String>,
}

pub(crate) fn known() -> Known {
    Known {
        kinds: harvest::kind_ids(),
        powerups: (0..64)
            .map_while(harvest::powerup_id)
            .map(String::from)
            .collect(),
        maps: data::maps().iter().map(|m| m.id.clone()).collect(),
    }
}

/// What the data in use has that `own` lacks.
pub(crate) fn beyond(own: &Known) -> Extra {
    let now = known();
    let bits = |all: &[String], had: &[String]| {
        let new = all.iter().enumerate().filter(|(_, id)| !had.contains(id));
        new.fold(0u64, |b, (i, _)| b | 1 << i)
    };
    Extra {
        kinds: bits(&now.kinds, &own.kinds),
        powerups: bits(&now.powerups, &own.powerups),
        maps: now
            .maps
            .into_iter()
            .filter(|m| !own.maps.contains(m))
            .collect(),
    }
}

impl Extra {
    /// The end screen's line for a night that met the kinds in `met`, or none when it used nothing of the content.
    fn line(&self, from: &str, met: u64, run: &Run, map: &str) -> Option<String> {
        let kinds = (self.kinds & met).count_ones();
        let used = run.kit.iter().flatten();
        let used = used
            .filter(|(up, _)| self.powerups & (1 << up) != 0)
            .count();
        let count = |n: usize, one, many| match n {
            0 => None,
            1 => Some(tr(one).to_string()),
            n => Some(trf(many, &[&n])),
        };
        let parts: Vec<String> = [
            count(kinds as usize, "credit.zombies_one", "credit.zombies_many"),
            count(used, "credit.powerups_one", "credit.powerups_many"),
            self.maps
                .iter()
                .any(|m| m == map)
                .then(|| tr("credit.farm").to_string()),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!parts.is_empty()).then(|| trf("credit.line", &[&from, &parts.join(", ")]))
    }
}

impl Game {
    /// Whether this device can show a web page beside the game.
    pub fn set_opens_links(&mut self, on: bool) {
        self.opens_links = on;
    }

    /// Follows what of a host's content a guest's night shows, and says it once the night is over.
    pub(crate) fn credit_content(&mut self, h: &mut Harvest, ended: Option<&Run>, input: &Input) {
        let Some(origin) = data::origin().filter(|_| h.is_client()) else {
            return;
        };
        self.online.met |= h.kinds_about();
        let Origin { from, steam_app } = &*origin;
        if let Some(run) = ended {
            let line = self
                .online
                .extra
                .line(from.show(), self.online.met, run, h.map_id());
            h.set_credit(line);
        }
        h.set_credit_link(self.opens_links && steam_app.is_some());
        if let Some(app) = steam_app.filter(|_| h.credit_link())
            && input.pressed.contains(Buttons::Y)
        {
            self.asks.push(Ask::StorePage(app));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_counts_only_what_the_content_added() {
        let extra = Extra {
            kinds: 0b1100,
            powerups: 1 << 9,
            maps: vec!["test".into()],
        };
        let mut run = Run::default();
        run.kit[0] = Some((1, 1));
        assert_eq!(extra.line("the test shop", 0b0011, &run, "farm"), None);
        assert_eq!(
            extra.line("the test shop", 0b0111, &run, "farm").as_deref(),
            Some("From the test shop tonight: 1 kind of zombie")
        );
        run.kit[1] = Some((9, 2));
        assert_eq!(
            extra.line("the test shop", 0b1111, &run, "test").as_deref(),
            Some("From the test shop tonight: 2 kinds of zombie, 1 powerup, the farm")
        );
    }
}
