//! What a night tells the play stats beside its `Run`: who played where, what brought players down, which cards came
//! up and what the weapons did. Anything the player or a mod made goes by `CUSTOM`, never by its own name.

use super::enemies::roster;
use super::player::ME;
use super::powerups::book;
use super::{Harvest, Kind, online};
use crate::data::{self, Made};

pub const CUSTOM: &str = "custom";

/// What brought a player down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Foe {
    Bite(Kind),
    Spit(Kind),
    Blast,
}

impl Foe {
    fn name(self) -> String {
        let of = |k: Kind| known(Made::Enemy, &roster().enemies[k.0 as usize].id);
        match self {
            Foe::Bite(k) => of(k),
            Foe::Spit(k) => format!("{}:shot", of(k)),
            Foe::Blast => "own_blast".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fall {
    pub by: String,
    pub secs: u32,
}

/// How often a powerup's card came up and was taken, and the level at which it first was; 0 when it never was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardCount {
    pub powerup: String,
    pub offered: u32,
    pub taken: u32,
    pub first_at: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    pub damage: u32,
    pub kills: u32,
    pub held: u32,
}

/// Everything here is of the whole night on the host's device; `kit`, `grenades` and `character` are the first player's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub character: String,
    /// The hand-made map, or the farm it was laid out as.
    pub map: String,
    /// `normal`, `daily`, `couch` or `online`.
    pub night: &'static str,
    pub players: u32,
    /// The player's own mods, cards or files may have changed what the night played.
    pub modded: bool,
    pub falls: Vec<Fall>,
    pub cards: Vec<CardCount>,
    /// What each powerup of `Run::kit` did, in its order.
    pub kit: Vec<Work>,
    /// What grenades and barrels did.
    pub grenades: Work,
}

/// `id` when the game made it, else `CUSTOM`.
fn known(made: Made, id: &str) -> String {
    if data::made_by_game(made, id) {
        id
    } else {
        CUSTOM
    }
    .into()
}

/// The powerup's id as the play stats may name it.
pub fn told_powerup(def: usize) -> Option<String> {
    Some(known(Made::Powerup, &book().defs.get(def)?.id))
}

impl Harvest {
    /// Counts cards shown to the player whose view this is, unless a bot picks for them.
    pub(super) fn offer(&mut self, defs: impl IntoIterator<Item = usize>) {
        if self.picks_itself() {
            return;
        }
        let v = self.viewer;
        for d in defs {
            self.juice.tally.book_mut(v).offer(d);
        }
    }

    pub(super) fn offer_taken(&mut self, def: usize) {
        if !self.picks_itself() {
            let (v, level) = (self.viewer, self.level);
            self.juice.tally.book_mut(v).take(def, level);
        }
    }

    fn picks_itself(&self) -> bool {
        self.away(self.viewer) || self.bots.iter().any(|(b, _)| *b == self.viewer)
    }

    /// The night as it stands, as `ended` would tell it.
    pub(crate) fn so_far(&self) -> crate::Run {
        self.run(false)
    }

    /// Whether the pause menu offers a note, which only draws: `Game` opens it.
    pub(crate) fn set_takes_notes(&mut self, on: bool) {
        self.takes_notes = on;
    }

    pub fn told(&self) -> Told {
        let humans = self.players.len() - self.bots.len().min(self.players.len() - 1);
        let tally = &self.juice.tally;
        let work = |by| {
            let d = tally.dealt(ME, by);
            let whole = |v: f32| v.max(0.0).round() as u32;
            Work {
                damage: whole(d.raw),
                kills: d.kills,
                held: whole(d.held),
            }
        };
        let look = self.me().look.as_str();
        let farm = super::players::look(look).farm.as_deref();
        let kit = &self.me().kit;
        let held = kit.weapons.iter().map(|a| a.def);
        Told {
            character: match look {
                "" => "farmer".into(),
                id => known(Made::Player, id),
            },
            map: match (self.map_id.as_str(), farm) {
                ("", None) => "farm".into(),
                ("", Some(id)) => known(Made::Farm, id),
                (id, _) => known(Made::Map, id),
            },
            night: if self.daily.is_some() {
                "daily"
            } else if self.net.role != online::Role::Off {
                "online"
            } else if humans > 1 {
                "couch"
            } else {
                "normal"
            },
            players: humans as u32,
            modded: data::load_report().changed_by_player,
            falls: (0..self.players.len())
                .filter(|p| !self.bots.iter().any(|(b, _)| b == p))
                .filter_map(|p| {
                    let b = tally.book(p);
                    Some(Fall {
                        secs: b.fell? as u32,
                        by: b.felled_by.map_or_else(|| "unknown".into(), Foe::name),
                    })
                })
                .collect(),
            cards: self.told_cards(),
            kit: held
                .chain(kit.passives.iter().map(|p| p.0))
                .map(|d| work(Some(d)))
                .collect(),
            grenades: work(None),
        }
    }

    fn told_cards(&self) -> Vec<CardCount> {
        let mut out: Vec<CardCount> = Vec::new();
        for d in 0..book().defs.len() {
            let (mut offered, mut taken, mut first_at) = (0, 0, 0);
            for p in 0..self.players.len() {
                let c = self.juice.tally.book(p).card(d);
                (offered, taken) = (offered + c.0, taken + c.1);
                first_at = sooner(first_at, c.2);
            }
            let Some(powerup) = told_powerup(d).filter(|_| offered > 0) else {
                continue;
            };
            match out.iter_mut().find(|c| c.powerup == powerup) {
                Some(c) => {
                    c.offered += offered;
                    c.taken += taken;
                    c.first_at = sooner(c.first_at, first_at);
                }
                None => out.push(CardCount {
                    powerup,
                    offered,
                    taken,
                    first_at,
                }),
            }
        }
        out
    }
}

/// The lower of two levels, where 0 is none.
fn sooner(a: u32, b: u32) -> u32 {
    if a == 0 || b == 0 { a.max(b) } else { a.min(b) }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::*;

    #[test]
    fn a_night_tells_what_felled_the_player_and_when() {
        let mut h = Harvest::new(1);
        let told = h.told();
        assert_eq!(
            (
                told.character.as_str(),
                told.map.as_str(),
                told.night,
                told.players
            ),
            ("farmer", "farm", "normal", 1)
        );
        assert!(told.falls.is_empty());
        h.t = 75.0;
        h.me_mut().hp = 0.5;
        h.bitten(
            ME,
            50.0,
            Foe::Bite(Kind(0)),
            &mut Vec::new(),
            &mut Flow::default(),
        );
        // A hit holds the world still for a moment.
        while h.me().alive() {
            h.update(&Input::default(), 0.02, &mut Vec::new());
        }
        assert_eq!(
            h.told().falls,
            [Fall {
                by: roster().enemies[0].id.clone(),
                secs: 75
            }]
        );
    }

    #[test]
    fn a_shot_and_the_players_own_blast_are_told_apart_from_a_bite() {
        let id = &roster().enemies[0].id;
        assert_eq!(Foe::Spit(Kind(0)).name(), format!("{id}:shot"));
        assert_eq!(Foe::Blast.name(), "own_blast");
    }

    #[test]
    fn cards_count_each_time_they_come_up_and_the_level_first_taken() {
        let mut h = Harvest::new(1);
        h.offer([0, 1, 2]);
        h.offer([0]);
        h.level = 4;
        h.offer_taken(0);
        h.level = 6;
        h.offer_taken(0);
        let cards = h.told().cards;
        assert_eq!(cards.len(), 3);
        assert_eq!(
            cards[0],
            CardCount {
                powerup: book().defs[0].id.clone(),
                offered: 2,
                taken: 2,
                first_at: 4,
            }
        );
        assert_eq!((cards[1].taken, cards[1].first_at), (0, 0));
    }

    #[test]
    fn a_deal_counts_its_three_cards_and_two_on_a_couch_are_a_couch_night() {
        let mut h = Harvest::new(1).with_players(2);
        let shown = h.roll_choices(&[]);
        let cards = h.told().cards;
        assert_eq!(cards.iter().map(|c| c.offered).sum::<u32>(), 3);
        assert!(
            shown
                .iter()
                .all(|c| cards.iter().any(|k| k.powerup == book().defs[c.up].id))
        );
        let told = h.told();
        assert_eq!((told.night, told.players), ("couch", 2));
    }
}
