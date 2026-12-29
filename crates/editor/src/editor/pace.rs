//! How fast the game plays each sprite, so Play and the 2.5D view show it at that speed. Speeds come from the data files
//! as they are saved now, not as this editor was built with them.

use super::Editor;
use crate::sprite;
use crate::table::{TOP, Table};

/// Frames a second for a sprite the game doesn't animate.
pub(super) const STILL_FPS: f32 = 6.0;
/// The fastest the fps buttons go, as a prop's text allows.
pub(super) const MAX_FPS: f32 = 60.0;
const WALKING: [&str; 3] = ["_FRONT", "_SIDE", "_BACK"];

impl Editor {
    fn table_now(&self, file: &str) -> Table {
        Table::new(file, &self.store.read_table(file).unwrap_or_default())
    }

    /// How many times faster everyone walks with the saved `walk_fps` than with the one built in.
    fn walk_scale(&self) -> f32 {
        number(&self.table_now("tuning.txt"), "zombies", "walk_fps")
            .map_or(1.0, |fps| fps / last_harvest_game::walk_fps())
    }

    /// Frames a second the game plays the open sprite at; None when it doesn't animate it.
    fn game_fps(&self) -> Option<f32> {
        let (name, frames) = (self.sprite.name.as_str(), self.sprite.frames.len());
        if self.player_steps() {
            return Some(last_harvest_game::step_fps(frames) * self.walk_scale());
        }
        if ["PLAYER_SHOOT", "PLAYER_FLASH"].contains(&name) && frames > 3 {
            return Some(last_harvest_game::step_fps(frames / 3) * self.walk_scale());
        }
        if let Some(text) = self.sprite.card.as_deref().filter(|_| self.is_card()) {
            let (_, row) = sprite::card_part(name)?;
            if row >= sprite::CARD_ATTACK {
                return Some(last_harvest_game::attack_fps(frames));
            }
            let card = last_harvest_game::card_fields(text).ok()?;
            let (_, speed) = card.numbers.iter().find(|(k, _)| *k == "speed")?;
            return (row < 3)
                .then(|| last_harvest_game::zombie_step_fps(*speed) * self.walk_scale());
        }
        if crate::store::props::id(name).is_some() {
            let prop = last_harvest_game::prop_fields(self.sprite.card.as_deref()?).ok()?;
            return Some(prop.fps).filter(|v| *v > 0.0);
        }
        if name == "CROW_PECK" {
            return Some(last_harvest_game::PECK_FPS);
        }
        self.zombie_fps(name)
            .or_else(|| self.farm_fps(name))
            .or_else(|| self.effect_fps(name))
    }

    /// A built-in zombie's walk, by its speed in enemies.txt.
    fn zombie_fps(&self, name: &str) -> Option<f32> {
        let look = WALKING.iter().find_map(|part| name.strip_suffix(part))?;
        let table = self.table_now("enemies.txt");
        let id = table.sections().into_iter().find(|id| {
            let own = table.entries(id).into_iter().find(|e| e.key == "look");
            own.is_some_and(|e| e.value == look)
        })?;
        let speed = number(&table, &id, "speed")?;
        Some(last_harvest_game::zombie_step_fps(speed) * self.walk_scale())
    }

    /// The truck, its driver and the windmill's fan, whose farm.txt lines end in their speed.
    fn farm_fps(&self, name: &str) -> Option<f32> {
        let table = self.table_now("farm.txt");
        table.sections().iter().find_map(|s| {
            let lines = table.entries(s).into_iter();
            lines
                .filter(|e| ["truck", "driver", "fan"].contains(&e.key.as_str()))
                .find_map(|e| {
                    let (art, fps) = e.value.split_once(char::is_whitespace)?;
                    (art == name).then(|| fps.trim().parse().ok())?
                })
        })
    }

    /// The first effect in effects.txt that plays the sprite.
    fn effect_fps(&self, name: &str) -> Option<f32> {
        let table = self.table_now("effects.txt");
        let section = table.sections().into_iter().find(|s| {
            s != TOP
                && table
                    .entries(s)
                    .iter()
                    .any(|e| e.key == "art" && e.value == name)
        })?;
        number(&table, &section, "fps").or(Some(last_harvest_game::EFFECT_FPS))
    }

    /// Plays a sprite just opened as fast as the game does.
    pub(super) fn pace(&mut self) {
        self.paced = self.game_fps().unwrap_or(STILL_FPS);
        self.fps = self.paced;
    }

    /// Frames a second the previews play at.
    pub fn shown_fps(&self) -> f32 {
        if self.picturing() {
            STILL_FPS
        } else {
            self.fps
        }
    }

    /// Keeps up when an edit changes the game's speed for the sprite, and else leaves the fps as the buttons set it.
    pub(super) fn repace(&mut self) {
        if self.game_fps().unwrap_or(STILL_FPS) != self.paced {
            self.pace();
        }
    }
}

fn number(t: &Table, section: &str, key: &str) -> Option<f32> {
    let lines = t.entries(section).into_iter();
    lines
        .filter(|e| e.key == key)
        .find_map(|e| e.value.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{editor_in, tmp, type_in};
    use super::*;
    use crate::editor::{Action, Ask, Key};

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    /// An editor on the game's own data, which it may save into.
    fn own(name: &str) -> (Editor, std::path::PathBuf) {
        let dir = tmp().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (editor_in(&dir, dir.join("art.txt")), dir)
    }

    #[test]
    fn a_sprite_opens_at_the_games_speed_and_not_at_the_last_ones() {
        let (mut e, _) = own("pace-open");
        for (name, fps) in [("BIG", 12.0), ("SKINNY", 20.0), ("KID", 32.0)]
            .map(|(n, speed)| (n, last_harvest_game::zombie_step_fps(speed)))
        {
            for part in WALKING {
                e.switch_to("PLAYER_FRONT".into());
                let steps = e.sprite.frames.len();
                assert_eq!(e.fps, last_harvest_game::step_fps(steps));
                e.switch_to(format!("{name}{part}"));
                assert!(near(e.fps, fps), "{name}{part}: {} not {fps}", e.fps);
            }
        }
        let effects = e.table_now("effects.txt");
        let effect = |id| number(&effects, id, "fps").unwrap();
        for (name, fps) in [
            ("CROW_PECK", last_harvest_game::PECK_FPS),
            ("CROW_FLY", effect("crow")),
            ("DOG", effect("dog")),
            ("DOG_ATTACK", effect("dog_attack")),
            ("WINDMILL_FAN", 8.0),
            ("TRUCK_DRIVER", 3.0),
            ("BARREL", STILL_FPS),
        ] {
            e.switch_to("PLAYER_FRONT".into());
            e.switch_to(name.into());
            assert_eq!(e.fps, fps, "{name}");
        }
    }

    #[test]
    fn saved_data_sets_the_speed() {
        let (mut e, dir) = own("pace-data");
        for (file, from, to) in [
            ("enemies.txt", "speed       12", "speed       24"),
            ("tuning.txt", "walk_fps 8 ", "walk_fps 16 "),
        ] {
            let table = e.store.read_table(file).unwrap();
            assert!(table.contains(from), "{file}");
            std::fs::write(dir.join(file), table.replacen(from, to, 1)).unwrap();
        }
        e.switch_to("BIG_FRONT".into());
        assert!(near(e.fps, 16.0 * 24.0 / 20.0), "{}", e.fps);
    }

    #[test]
    fn a_cards_walk_follows_its_speed_and_the_fps_buttons_hold_until_that_changes() {
        let (mut e, _) = own("pace-card");
        e.act(Action::Ask(Ask::New), false);
        type_in(&mut e, "card paced");
        e.key(Key::Enter);
        let speed = |e: &Editor| {
            let card = last_harvest_game::card_fields(e.sprite.card.as_deref().unwrap()).unwrap();
            card.numbers.iter().find(|(k, _)| *k == "speed").unwrap().1
        };
        assert!(near(e.fps, last_harvest_game::zombie_step_fps(speed(&e))));
        let was = e.fps;
        e.act(Action::Fps(1), false);
        e.act(Action::AddFrame, false);
        assert!(near(e.fps, was + 1.0), "a zombie's pace ignores its frames");
        e.set_card("speed", Some("40"));
        assert!(near(e.fps, last_harvest_game::zombie_step_fps(40.0)));
    }
}
