//! What each frame of a ground's `edge` or `corner` is for: which sides of the tile the same ground joins on.

use super::Editor;
use super::tables::cut;
use crate::table::Table;

const SIDES: [&str; 4] = ["N", "E", "S", "W"];
const CORNERS: [&str; 4] = ["NE", "SE", "SW", "NW"];
/// Room for a ground's name in the line over the canvas.
const NAME_ROOM: f32 = 150.0;

/// A ground code that lays the open sprite over its tiles.
pub(super) struct EdgeUse {
    /// Its `corner` line does, not its `edge`.
    corner: bool,
    name: String,
    /// Its code, and the farm whose ground it is, when it isn't the game's.
    code: String,
    farm: Option<String>,
}

impl EdgeUse {
    /// The codes in a `ground.txt`, or in `farm`'s, whose edge or corner is `sprite`.
    fn find(ground: &str, farm: Option<&str>, sprite: &str) -> Vec<Self> {
        let t = Table::new("ground.txt", ground);
        let of = |code: String| {
            let entries = t.entries(&code);
            let name = entries.iter().find(|e| e.key == "name");
            let name = name.map_or(code.clone(), |e| e.value.clone());
            entries
                .iter()
                .filter(|e| ["edge", "corner"].contains(&e.key.as_str()))
                .filter(|e| e.value.split_whitespace().next() == Some(sprite))
                .map(|e| Self {
                    corner: e.key == "corner",
                    name: name.clone(),
                    code: code.clone(),
                    farm: farm.map(str::to_string),
                })
                .collect::<Vec<_>>()
        };
        t.sections().into_iter().flat_map(of).collect()
    }
}

fn listed(sides: impl Iterator<Item = &'static str>) -> String {
    sides.collect::<Vec<_>>().join(", ")
}

/// The sides an edge's frame is for, or the corner a corner's is, frames counted from 0.
fn sides(corner: bool, frame: usize) -> String {
    match (corner, frame) {
        (true, k @ 0..4) => format!(
            "joins {}, {}; other ground {}",
            SIDES[k],
            SIDES[(k + 1) % 4],
            CORNERS[k]
        ),
        (false, 0) => "joins no side".into(),
        (false, 15) => "joins every side, so it never shows".into(),
        (false, mask @ 1..15) => {
            let on = |joined: bool| {
                let all = SIDES.iter().enumerate();
                listed(
                    all.filter(move |(k, _)| (mask >> k & 1 == 1) == joined)
                        .map(|(_, s)| *s),
                )
            };
            format!("joins {}; other ground {}", on(true), on(false))
        }
        (true, _) => "never shows: a corner has 4 frames".into(),
        (false, _) => "never shows: an edge has 16 frames".into(),
    }
}

impl Editor {
    /// Finds the ground codes, the game's and each farm's, that lay the open sprite over their tiles.
    pub(super) fn load_edges(&mut self) {
        self.edges.clear();
        if self.none_open() {
            return;
        }
        let sprite = &self.sprite.name;
        let games = [
            self.store.read_table("ground.txt"),
            self.store.store_table("ground.txt"),
        ];
        let mut found: Vec<EdgeUse> = Vec::new();
        for t in games.iter().flatten() {
            found.extend(EdgeUse::find(t, None, sprite));
        }
        for (id, t) in self.farm_grounds() {
            found.extend(EdgeUse::find(&t, Some(&id), sprite));
        }
        self.edges = found;
    }

    /// A line for the frame on show, if the open sprite is a ground's edge, and one if it is a corner, such as "Edge of
    /// Sea (ground ~): joins N, E; other ground S, W".
    pub fn edge_roles(&self) -> Vec<String> {
        let role = |corner: bool| {
            let mut uses = self.edges.iter().filter(|u| u.corner == corner);
            let first = uses.next()?;
            let more = match uses.count() {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            let farm = first.farm.as_ref();
            Some(format!(
                "{} of {} (ground {}{}){more}: {}",
                if corner { "Corner" } else { "Edge" },
                cut(&first.name, NAME_ROOM),
                first.code,
                farm.map_or(String::new(), |id| format!(", farm {id}")),
                sides(corner, self.frame)
            ))
        };
        [false, true].into_iter().filter_map(role).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Action, Editor, tests};
    use super::*;

    #[test]
    fn a_frame_names_the_sides_the_game_shows_it_for() {
        assert_eq!(sides(false, 0), "joins no side");
        assert_eq!(sides(false, 1), "joins N; other ground E, S, W");
        assert_eq!(sides(false, 10), "joins E, W; other ground N, S");
        assert_eq!(sides(false, 14), "joins E, S, W; other ground N");
        assert!(sides(false, 15).contains("never shows"));
        assert!(sides(false, 16).contains("never shows"));
        assert_eq!(sides(true, 0), "joins N, E; other ground NE");
        assert_eq!(sides(true, 1), "joins E, S; other ground SE");
        assert_eq!(sides(true, 3), "joins W, N; other ground NW");
        assert!(sides(true, 4).contains("never shows"));
    }

    fn roles(e: &Editor) -> Vec<String> {
        let mut c = last_harvest_game::Canvas::default();
        e.draw(&mut c);
        let texts = c.shapes.into_iter().filter_map(|s| match s {
            last_harvest_game::Shape::Text { text, .. } => Some(text),
            _ => None,
        });
        texts.filter(|t| t.contains(" (ground ")).collect()
    }

    #[test]
    fn an_open_edge_or_corner_says_its_frames_sides_for_the_games_ground_and_a_farms() {
        for modding in [false, true] {
            let dir = tests::tmp().join(format!("edge-roles-{modding}"));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut e = tests::editor_in(&dir, dir.join("art.txt"));
            if modding {
                e.set_modding();
            }
            let own = last_harvest_game::built_in_table("ground.txt").unwrap();
            let sea = "[~]\nname Sea\nart DIRT\nedge PATH g\n";
            e.store
                .save_table("ground.txt", &format!("{own}\n{sea}"))
                .unwrap();
            e.store
                .save_table(
                    "farms/kd.ground.txt",
                    "[w]\nname A lagoon with a very long name indeed\nart DIRT\nedge PATH\ncorner GRASS\n",
                )
                .unwrap();
            e.switch_to("PATH".into());
            assert_eq!(
                roles(&e),
                ["Edge of Sea (ground ~) and 1 more: joins no side"]
            );
            e.act(Action::Frame(3), false);
            assert_eq!(
                roles(&e),
                ["Edge of Sea (ground ~) and 1 more: joins N, E; other ground S, W"]
            );
            e.switch_to("GRASS".into());
            e.act(Action::Frame(1), false);
            let said = roles(&e);
            assert!(
                said.len() == 1
                    && said[0].starts_with("Corner of A lagoon")
                    && said[0].ends_with("... (ground w, farm kd): joins E, S; other ground SE"),
                "{said:?}"
            );
            e.switch_to("BARREL".into());
            assert!(roles(&e).is_empty());
        }
    }
}
