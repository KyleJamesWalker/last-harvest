//! How the player looks: the game's own farmer, or a player card's figure.

use super::Look;
use super::enemies::{MAX_PLAYER_WALK, draw_cell, draw_strips, place};
use super::powerups::{Kind, Unlock, book};
use crate::Tier;
use crate::art::Art;
use crate::data::Card;
use crate::sets::PerSet;
use crate::strings::{Words, language_line};
use crate::style::Style;
use crate::worn::Worn;

/// The most a player card's id can be, so a save keeps it inline.
pub const ID_MAX: usize = 24;

pub struct PlayerLook {
    pub id: String,
    pub name: Words,
    /// A sentence about the look, for the Player setting; empty when it has none.
    pub about: Words,
    pub(crate) look: Look,
    /// The weapons a run starts with at each difficulty, by id; None keeps the game's. Ids, since the powerup
    /// table can't be read while the cards install.
    pub(crate) start: [Option<Vec<String>>; 3],
    pub(crate) base: [Option<f32>; 3],
    /// The pack's farm this look plays on, by id; None for the game's.
    pub farm: Option<String>,
    /// What opens it, counted over every difficulty; `Start` for one open from the first night.
    pub unlock: Unlock,
}

/// What a player card's text says: its id, name and about, and the weapons it starts with at each difficulty, by id;
/// None for a difficulty keeps the game's own.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerFields {
    pub id: String,
    pub name: Words,
    /// Empty when the card has no `about`.
    pub about: Words,
    pub start: [Option<Vec<String>>; 3],
    /// Health, speed and magnet before upgrades, where the card sets them over tuning.txt's.
    pub base: [Option<f32>; 3],
    /// The pack's farm the card plays on, by id; None for the game's.
    pub farm: Option<String>,
    /// Its style in the 3D view.
    pub style: Style,
    /// What opens it to be played; `Start` when the card has no `unlock`.
    pub unlock: Unlock,
    /// Frames in each walking row, the standing one included; 3 when the card has no `walk`.
    pub walk: usize,
    /// Its sheet has shooting rows, as long as the walking ones.
    pub shoot: bool,
}

impl PlayerFields {
    /// How many frames across the card's sheet is: its longest row.
    pub fn cols(&self) -> usize {
        self.walk.max(3)
    }
}

/// The numbers a player card can set over tuning.txt's, by key, in the order of `PlayerFields::base`.
pub const BASE_KEYS: [&str; 3] = ["hp", "speed", "magnet"];

/// Every weapon a player card can start with, by id and name.
pub fn weapons() -> Vec<(String, String)> {
    book()
        .defs
        .iter()
        .filter(|d| d.kind == Kind::Weapon)
        .map(|d| (d.id.clone(), d.name.show().to_string()))
        .collect()
}

/// The powerups a run as the player with `id`, the farmer's for "", can be offered, by id: all but the others' own.
pub fn player_powerups(id: &str) -> Vec<String> {
    book()
        .defs
        .iter()
        .filter(|d| d.for_player(id))
        .map(|d| d.id.clone())
        .collect()
}

/// How many weapons a run can carry, and so a player card can start with.
pub fn weapon_slots() -> usize {
    book().weapon_slots
}

/// The weapons the game starts a run with at `difficulty`, by id.
pub fn default_start(difficulty: Tier) -> Vec<String> {
    book().start[difficulty as usize]
        .iter()
        .map(|&i| book().defs[i].id.clone())
        .collect()
}

/// A player card's text with its `start` line for `difficulty` set to `weapons`, or removed when None.
pub fn set_player_start(text: &str, difficulty: Tier, weapons: Option<&[String]>) -> String {
    let mine = |line: &str| {
        let words: Vec<&str> = line
            .split('#')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .collect();
        words.first() == Some(&"start") && words.get(1) == Some(&difficulty.key())
    };
    let line = weapons.map(|w| {
        format!("start       {:<6} {}", difficulty.key(), w.join(" "))
            .trim_end()
            .to_string()
    });
    let mut out: Vec<String> = text
        .lines()
        .filter(|l| !mine(l))
        .map(str::to_string)
        .collect();
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out.extend(line);
    out.join("\n") + "\n"
}

/// A player card's text with its `farm` line set to `id`, or removed when None.
pub fn set_player_farm(text: &str, id: Option<&str>) -> String {
    let mine = |line: &str| {
        line.split('#')
            .next()
            .unwrap_or("")
            .split_whitespace()
            .next()
            == Some("farm")
    };
    let mut out: Vec<String> = text
        .lines()
        .filter(|l| !mine(l))
        .map(str::to_string)
        .collect();
    while out.last().is_some_and(|l| l.trim().is_empty()) {
        out.pop();
    }
    out.extend(id.map(|id| format!("farm        {id}")));
    out.join("\n") + "\n"
}

/// Lays out and paints with the farm the look `id` plays on, as a run on it starts.
pub fn use_player_farm(id: &str) {
    super::use_farm(look(id).farm.as_deref());
}

static LOOKS: PerSet<Vec<PlayerLook>> = PerSet::new();

fn farmer() -> PlayerLook {
    PlayerLook {
        id: String::new(),
        name: Words::of("player.farmer"),
        about: Words::of("player.farmer_about"),
        look: super::player_look(),
        start: Default::default(),
        base: [None; 3],
        farm: None,
        unlock: Unlock::Start,
    }
}

/// The looks to choose from: the farmer first, then the player cards.
pub fn looks() -> &'static [PlayerLook] {
    LOOKS.get_or_init(|| vec![farmer()])
}

/// The looks of the game's own data, even while a host's is in use.
pub fn own_looks() -> &'static [PlayerLook] {
    LOOKS.own().get_or_init(|| vec![farmer()])
}

/// The look with `id`, or the farmer's when there's none.
pub fn look(id: &str) -> &'static PlayerLook {
    looks().iter().find(|l| l.id == id).unwrap_or(&looks()[0])
}

impl PlayerLook {
    /// The weapons this look starts a run with at `difficulty`, by powerup, when it has its own: the weapons it
    /// names, as many as a run carries.
    pub(crate) fn start_defs(&self, difficulty: Tier) -> Option<Vec<usize>> {
        let ids = self.start[difficulty as usize].as_ref()?;
        let mut defs: Vec<usize> = Vec::new();
        for def in ids
            .iter()
            .filter_map(|w| book().index(w))
            .filter(|&i| book().defs[i].kind == Kind::Weapon && book().defs[i].for_player(&self.id))
        {
            // A weapon named twice would sit in two slots, and the second could never level.
            if !defs.contains(&def) && defs.len() < book().weapon_slots {
                defs.push(def);
            }
        }
        Some(defs)
    }

    /// The names of the weapons this look starts a run with at `difficulty`: its own, else the game's.
    pub fn start_names(&self, difficulty: Tier) -> Vec<String> {
        let defs = self
            .start_defs(difficulty)
            .unwrap_or_else(|| book().start[difficulty as usize].clone());
        let shown = defs.iter().map(|&i| book().defs[i].name.show());
        shown.map(String::from).collect()
    }
}

pub(super) fn install(cards: Vec<PlayerLook>) {
    LOOKS.set(std::iter::once(farmer()).chain(cards).collect());
}

/// A player card's settings, from its text: an `[id]` line, `name` and `about` lines, a `start DIFFICULTY
/// WEAPON...` line for any difficulty whose starting weapons it sets, a `farm ID` line for a pack's farm, an
/// `unlock` line, a `walk N` and a `shoot` line for its sheet's rows, and `depth` and `outline` lines.
pub fn player_fields(text: &str) -> Result<PlayerFields, String> {
    parse(text, true)
}

/// How many frames across a player card's sheet is and whether it has shooting rows, from its text. Safe to call
/// before the game's data is installed.
pub fn player_sheet(text: &str) -> Result<(usize, bool), String> {
    parse(text, false).map(|f| (f.cols(), f.shoot))
}

/// Reads a player card's text, checking its weapons against the powerup table when `check` says to; installing
/// cards can't, since that comes before the table can be read.
fn parse(text: &str, check: bool) -> Result<PlayerFields, String> {
    let (mut id, mut start): (Option<String>, [Option<Vec<String>>; 3]) =
        (None, Default::default());
    let (mut name, mut about) = (Words::default(), Words::default());
    let mut base = [None; 3];
    let mut farm = None;
    let mut style = Style::default();
    let mut unlock = Unlock::Start;
    let (mut walk, mut shoot) = (3, false);
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let n = i + 1;
        let words: Vec<&str> = line.split_whitespace().collect();
        match (
            line.strip_prefix('[').and_then(|l| l.strip_suffix(']')),
            &words[..],
        ) {
            (Some(v), _) if id.is_none() => id = Some(v.to_string()),
            (None, [key, ..])
                if id.is_some() && matches!(language_line(key).0, "name" | "about") =>
            {
                let (word, code) = language_line(key);
                let said = line[key.len()..].trim();
                if word == "name" {
                    name.set(code, said.to_string());
                } else {
                    let said = super::enemies::about(said).map_err(|e| format!("line {n}: {e}"))?;
                    about.set(code, said);
                }
            }
            (None, ["start", d, weapons @ ..]) if id.is_some() => {
                let d = Tier::from_key(d).ok_or_else(|| {
                    format!("line {n}: start names easy, normal or hard first, not {d:?}")
                })?;
                if check {
                    // An id the game doesn't know may be a weapon the mod's own powerups.txt adds.
                    if let Some(w) = weapons.iter().find(|w| {
                        book()
                            .index(w)
                            .is_some_and(|i| book().defs[i].kind != Kind::Weapon)
                    }) {
                        return Err(format!("line {n}: {w:?} isn't a weapon"));
                    }
                    let mine = id.as_deref().unwrap_or("");
                    if let Some(d) = weapons
                        .iter()
                        .filter_map(|w| book().index(w))
                        .map(|i| &book().defs[i])
                        .find(|d| !d.for_player(mine))
                    {
                        return Err(format!(
                            "line {n}: {} is player {}'s own",
                            d.id,
                            d.player.as_deref().unwrap_or("")
                        ));
                    }
                    if weapons.len() > book().weapon_slots {
                        return Err(format!(
                            "line {n}: a run carries at most {} weapons",
                            book().weapon_slots
                        ));
                    }
                }
                start[d as usize] = Some(weapons.iter().map(|w| w.to_string()).collect());
            }
            (None, ["farm", f]) if id.is_some() => {
                if !super::valid_farm_id(f) {
                    return Err(format!(
                        "line {n}: a farm's id is 1 to {} of a-z, 0-9 and _",
                        super::FARM_ID_MAX
                    ));
                }
                farm = Some(f.to_string());
            }
            (None, ["unlock", ..]) if id.is_some() => {
                unlock = Unlock::parse("unlock", &words[1..].join(" "))
                    .map_err(|e| format!("line {n}: {e}"))?;
            }
            (None, ["walk", frames @ ..]) if id.is_some() => {
                let said = frames.join(" ");
                walk = said
                    .parse()
                    .ok()
                    .filter(|n| (1..=MAX_PLAYER_WALK).contains(n))
                    .ok_or_else(|| {
                        format!("line {n}: walk is 1 to {MAX_PLAYER_WALK} frames, not {said:?}")
                    })?;
            }
            (None, ["shoot"]) if id.is_some() => shoot = true,
            (None, [key @ ("depth" | "outline"), v]) if id.is_some() => {
                style
                    .read(key, v)
                    .unwrap_or(Ok(()))
                    .map_err(|e| format!("line {n}: {e}"))?;
            }
            (None, [key, v]) if id.is_some() && BASE_KEYS.contains(key) => {
                let at = BASE_KEYS.iter().position(|k| k == key).unwrap_or(0);
                base[at] = Some(
                    v.parse::<f32>()
                        .ok()
                        .filter(|v| v.is_finite() && *v > 0.0 && *v <= 1000.0)
                        .ok_or_else(|| {
                            format!("line {n}: {key} is a number above 0, up to 1000")
                        })?,
                );
            }
            _ => {
                return Err(format!(
                    "line {n}: a player card has its [id], a name, an about, start lines, hp, speed and magnet, a depth, an outline, a farm, an unlock, a walk and a shoot, nothing else"
                ));
            }
        }
    }
    let id = id.ok_or("a player card starts with its [id]")?;
    if id.is_empty()
        || id.len() > ID_MAX
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(format!(
            "[{id}]: a player card's id is 1 to {ID_MAX} of a-z, 0-9 and _"
        ));
    }
    let name = name.or_base(&id);
    Ok(PlayerFields {
        id,
        name,
        about,
        start,
        base,
        farm,
        style,
        unlock,
        walk,
        shoot,
    })
}

/// What `pack` makes of the player cards.
#[derive(Default)]
pub(super) struct Packed {
    /// A line for each card left out.
    pub notes: Vec<String>,
    pub rects: Vec<[u16; 4]>,
    pub looks: Vec<PlayerLook>,
    /// Where walk frames wear a ready grenade, for those whose card says.
    pub worn: Vec<(Art, Worn)>,
    /// Each rect's detail, by place.
    pub detail: Vec<crate::detail::Detail>,
    /// Frames with their Top strips.
    pub tops: Vec<(Art, Art)>,
}

/// The player cards' looks with their frames drawn into `atlas` from `cursor` on, numbered from `first`.
pub(super) fn pack(
    cards: &[Card],
    atlas: &mut [u8],
    cursor: &mut [u16; 3],
    first: usize,
) -> Packed {
    let Packed {
        mut notes,
        mut rects,
        mut looks,
        mut worn,
        mut detail,
        mut tops,
    } = Packed::default();
    for card in cards {
        let PlayerFields {
            id,
            name,
            about,
            start,
            base,
            farm,
            style,
            unlock,
            walk,
            shoot,
        } = match parse(&card.text, false) {
            Ok(f) => f,
            Err(e) => {
                notes.push(format!("{}: {e}", card.name));
                continue;
            }
        };
        let [fw, fh] = card.frame;
        let cols = walk.max(3) as u32;
        let Some(rows) = super::enemies::rows(card, cols).filter(|&r| (r == 9) == shoot) else {
            let down = if shoot { "nine" } else { "five or six" };
            notes.push(format!(
                "{}: frames are 1 to 64 game pixels, {cols} across and {down} down",
                card.name
            ));
            continue;
        };
        if looks.iter().any(|l| l.id == id) {
            notes.push(format!("{}: another player card is [{id}] too", card.name));
            continue;
        }
        let dead = super::enemies::has_dead(card, cols);
        let cells: Vec<(u32, u32)> = (0..rows)
            .filter(|&row| row != 5 || dead)
            .flat_map(|row| {
                let across = if (3..6).contains(&row) {
                    3
                } else {
                    walk as u32
                };
                (0..across).map(move |col| (col, row))
            })
            .collect();
        let mut try_cursor = *cursor;
        let spots = cells
            .iter()
            .map(|_| place(&mut try_cursor, [fw as u16, fh as u16]))
            .collect::<Option<Vec<_>>>();
        let mut strips = Vec::new();
        let size = (cols, rows);
        let strip_of = draw_strips(card, size, &mut try_cursor, atlas, &mut strips);
        let (Some(spots), Some(strip_of)) = (spots, strip_of) else {
            notes.push(format!("{}: no room left in the sprite texture", card.name));
            continue;
        };
        *cursor = try_cursor;
        let at = first + rects.len();
        for (&cell, spot) in cells.iter().zip(spots) {
            draw_cell(card, cols, cell, cell.0, spot, atlas);
            rects.push([spot[0], spot[1], fw as u16, fh as u16]);
            detail.push(card.detail);
        }
        let art = |k: usize| Art((at + k) as u16);
        detail.extend(strips.iter().map(|_| card.detail));
        rects.extend(strips);
        tops.extend(cells.iter().enumerate().filter_map(|(k, &(_, row))| {
            Some((art(k), art(cells.len() + strip_of[row as usize]?)))
        }));
        let facings_from = |k: usize| {
            std::array::from_fn(|f| (k + f * walk..k + (f + 1) * walk).map(art).collect())
        };
        let still = 3 * walk;
        let stills = |k: usize| [art(k), art(k + 1), art(k + 2)];
        let look = Look {
            walk: facings_from(0),
            flash: stills(still),
            hurt: stills(still + 3),
            dead: dead.then(|| stills(still + 6)),
            blink: Default::default(),
            aim: if shoot {
                facings_from(still + if dead { 9 } else { 6 })
            } else {
                Default::default()
            },
            attack: Default::default(),
            style: style.whole(),
        };
        // The card format checked the chunk on reading.
        let facings = crate::worn::parse_card(&card.worn).unwrap_or_default();
        for (f, frames) in facings.iter().enumerate() {
            worn.extend(
                (0..walk).filter_map(|k| Some((art(f * walk + k), crate::worn::frame(frames, k)?))),
            );
        }
        looks.push(PlayerLook {
            id,
            name,
            about,
            look,
            start,
            base,
            farm,
            unlock,
        });
    }
    Packed {
        notes,
        rects,
        looks,
        worn,
        detail,
        tops,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::{ATLAS_H, ATLAS_W};
    use crate::style::{Depth, Outline};

    #[test]
    fn a_player_card_reads_its_id_and_name_and_nothing_else() {
        let f = player_fields("[jo]\nname Jo the Farmer\nstart normal crows knife\nstart hard\n")
            .unwrap();
        assert_eq!((f.id.as_str(), f.name.base()), ("jo", "Jo the Farmer"));
        assert_eq!(
            f.start,
            [
                None,
                Some(vec!["crows".into(), "knife".into()]),
                Some(vec![])
            ]
        );
        assert_eq!(player_fields("# mine\n[jo]").unwrap().name, "jo");
        assert!(
            player_fields("[jo]\nstart normal vaccine").is_err(),
            "only weapons"
        );
        assert!(
            player_fields("[jo]\nstart normal urumi").is_ok(),
            "a weapon a mod's powerups.txt adds"
        );
        assert!(player_fields("[jo]\nstart nightmare knife").is_err());
        assert_eq!(
            player_fields("[jo]\nhp 120\nspeed 60").unwrap().base,
            [Some(120.0), Some(60.0), None]
        );
        assert!(
            player_fields("[jo]\nhp 0")
                .err()
                .unwrap()
                .starts_with("line 2: hp")
        );
        assert_eq!(player_fields("[jo]").unwrap().style, Style::default());
        let lined = player_fields("[jo]\noutline thin\ndepth black").unwrap();
        assert_eq!(lined.style.outline, Some(Outline::Thin));
        assert_eq!(lined.style.depth, Some(Depth::Black));
        assert!(
            player_fields("[jo]\noutline thick")
                .err()
                .unwrap()
                .starts_with("line 2: outline is none")
        );
        assert!(player_fields("[jo]\nwings 2").is_err());
        assert!(player_fields("[Jo!]").is_err());
        assert!(player_fields("name Jo").is_err());
        assert_eq!(
            player_fields("[jo]\nabout Up with the sun.").unwrap().about,
            "Up with the sun."
        );
        assert_eq!(
            player_fields("[jo]").unwrap().about,
            "",
            "an old card without one still reads"
        );
        assert!(
            player_fields("[jo]\nabout")
                .err()
                .unwrap()
                .starts_with("line 2: about")
        );
        assert!(
            player_fields(&format!("[jo]\nabout {}", "y".repeat(81)))
                .err()
                .unwrap()
                .contains("at most 80")
        );
        assert!(
            super::super::enemies::about(looks()[0].about.base()).is_ok(),
            "the farmer's own fits the limits"
        );
    }

    #[test]
    fn a_farm_line_names_a_packs_farm_and_is_set_and_cleared() {
        assert_eq!(
            player_fields("[kd]\nfarm kd_farm").unwrap().farm.as_deref(),
            Some("kd_farm")
        );
        assert_eq!(player_fields("[kd]").unwrap().farm, None);
        assert!(
            player_fields("[kd]\nfarm Kd")
                .err()
                .unwrap()
                .starts_with("line 2: a farm's id")
        );
        assert!(player_fields("[kd]\nfarm a b").is_err());
        let text = set_player_farm("[kd]\nname Kd\nfarm old\n\n", Some("cane"));
        assert_eq!(text, "[kd]\nname Kd\nfarm        cane\n");
        assert_eq!(set_player_farm(&text, None), "[kd]\nname Kd\n");
    }

    #[test]
    fn an_unlock_line_takes_a_powerups_conditions_and_a_card_without_one_is_open() {
        let unlock = |line: &str| player_fields(&format!("[jo]\n{line}")).map(|f| f.unlock);
        assert_eq!(unlock(""), Ok(Unlock::Start));
        assert_eq!(unlock("unlock start"), Ok(Unlock::Start));
        assert_eq!(unlock("unlock dawns 1"), Ok(Unlock::Dawns(1)));
        for c in crate::unlock_conditions().into_iter().skip(1) {
            assert!(unlock(&format!("unlock {c} 3")).is_ok(), "{c}");
        }
        for bad in ["unlock", "unlock dawns", "unlock dawns x", "unlock wins 3"] {
            assert!(unlock(bad).unwrap_err().starts_with("line 2: "), "{bad}");
        }
    }

    #[test]
    fn start_lines_are_set_and_cleared_one_difficulty_at_a_time() {
        let text = "[jo]\nname Jo\nstart easy pistol\n";
        let text = set_player_start(
            text,
            Tier::Hard,
            Some(&["crows".to_string(), "dog".to_string()]),
        );
        let text = set_player_start(&text, Tier::Easy, None);
        assert_eq!(text, "[jo]\nname Jo\nstart       hard   crows dog\n");
        let text = set_player_start(&text, Tier::Normal, Some(&[]));
        assert_eq!(
            player_fields(&text).unwrap().start,
            [None, Some(vec![]), Some(vec!["crows".into(), "dog".into()])]
        );
        assert_eq!(default_start(Tier::Easy), ["pistol", "knife"]);
        assert!(
            weapons()
                .iter()
                .any(|(id, name)| id == "rifle" && name == "Hunting rifle")
        );
    }

    #[test]
    fn a_start_keeps_each_weapon_once_and_only_weapons() {
        let start = Some(vec![
            "pistol".into(),
            "pistol".into(),
            "heal".into(),
            "knife".into(),
            "nope".into(),
        ]);
        let jo = PlayerLook {
            id: "jo".into(),
            name: "Jo".into(),
            about: Words::default(),
            look: super::super::player_look(),
            start: [None, start, None],
            base: [None; 3],
            farm: None,
            unlock: Unlock::Start,
        };
        assert_eq!(jo.start_names(Tier::Normal), ["Pistol", "Knife"]);
    }

    #[test]
    fn a_look_without_its_own_start_names_the_games() {
        assert_eq!(looks()[0].start_names(Tier::Easy), ["Pistol", "Knife"]);
        assert_eq!(looks()[0].start_names(Tier::Hard), ["Pistol", "Knife"]);
    }

    #[test]
    fn player_cards_pack_after_the_others_and_skip_repeats() {
        let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
        let card = |text: &str| Card {
            detail: crate::detail::Detail::HALF,
            worn: String::new(),
            name: "p.player.png".into(),
            text: text.into(),
            frame: [8, 8],
            sheet: vec![255; 3 * 8 * 5 * 8 * 4],
        };
        let mut cursor = super::super::enemies::start();
        let jo = Card {
            worn: "side 1 2 ; 3 4\nback hide\n".into(),
            ..card("[jo]\nname Jo\nabout Calm.")
        };
        let Packed {
            notes,
            rects,
            looks,
            worn,
            ..
        } = pack(
            &[jo, card("[jo]"), card("[x]\nwings 1")],
            &mut atlas,
            &mut cursor,
            500,
        );
        let at = |a: u16, x, y| (Art(a), Worn::At([x, y]));
        assert_eq!(
            worn,
            [
                at(503, 1, 2),
                at(504, 3, 4),
                at(505, 3, 4),
                (Art(506), Worn::Hidden),
                (Art(507), Worn::Hidden),
                (Art(508), Worn::Hidden)
            ],
            "the front says nothing"
        );
        assert_eq!(notes.len(), 2, "{notes:?}");
        assert_eq!(looks[0].about, "Calm.");
        assert_eq!((rects.len(), looks.len()), (15, 1));
        assert_eq!(looks[0].look.walk[1][0], Art(503));
        assert_eq!(looks[0].look.hurt[2], Art(514));
        assert_eq!(
            look("nobody").name,
            "Farmer",
            "an unknown id falls back to the farmer"
        );
    }

    #[test]
    fn a_walk_line_sets_the_frames_a_facing_and_three_is_the_default() {
        assert_eq!(player_sheet("[jo]"), Ok((3, false)));
        assert_eq!(player_sheet("[jo]\nwalk 1\nshoot"), Ok((3, true)));
        assert_eq!(player_sheet("[jo]\nwalk 16"), Ok((MAX_PLAYER_WALK, false)));
        assert_eq!(player_fields("[jo]\nwalk 9").unwrap().walk, 9);
        for bad in ["walk", "walk 0", "walk 17", "walk nine", "walk 3 3"] {
            let e = player_sheet(&format!("[jo]\n{bad}")).unwrap_err();
            assert!(e.starts_with("line 2: walk is 1 to 16"), "{e}");
        }
        assert!(player_sheet("[jo]\nshoot 9").is_err());
    }

    #[test]
    fn a_long_walk_packs_with_its_shooting_frames_and_worn_places() {
        const N: usize = 9;
        let (side, shot) = (4usize, [40u8, 50, 60, 255]);
        let sheet = |rows: usize, clear: &[(usize, usize)]| {
            let mut px = vec![255u8; N * side * rows * side * 4];
            for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (col, row) = (i % (N * side) / side, i / (N * side) / side);
                if row < 3 {
                    p.copy_from_slice(&[(row * N + col) as u8 + 1, 0, 0, 255]);
                } else if row >= 6 {
                    p.copy_from_slice(&shot);
                }
                if clear.contains(&(col, row)) {
                    p.fill(0);
                }
            }
            px
        };
        let card = |text: &str, sheet: Vec<u8>| Card {
            detail: crate::detail::Detail::HALF,
            worn: "front 1 1 ; 2 2\n".into(),
            name: "jo.player.png".into(),
            text: text.into(),
            frame: [side as u32; 2],
            sheet,
        };
        let packed = |card: Card| {
            let mut atlas = vec![0u8; (ATLAS_W * ATLAS_H * 4) as usize];
            let p = pack(&[card], &mut atlas, &mut super::super::enemies::start(), 0);
            (p, atlas)
        };

        let dead = [(0, 5), (1, 5), (2, 5)];
        let clear = [&dead[..], &[(4, 7)]].concat();
        let (p, atlas) = packed(card("[jo]\nwalk 9\nshoot", sheet(9, &clear)));
        assert_eq!(p.notes, Vec::<String>::new());
        let look = &p.looks[0].look;
        let lens = |rows: &[Vec<Art>; 3]| rows.each_ref().map(Vec::len);
        assert_eq!((lens(&look.walk), lens(&look.aim)), ([N; 3], [N; 3]));
        assert!(look.dead.is_none(), "a clear dead row is no dead row");
        assert_eq!(p.rects.len(), 3 * N + 6 + 3 * N);
        let pixel = |a: Art| {
            let [x, y, ..] = p.rects[a.0 as usize];
            let i = ((y as u32 * ATLAS_W + x as u32) * 4) as usize;
            [atlas[i], atlas[i + 1], atlas[i + 2], atlas[i + 3]]
        };
        assert_eq!(pixel(look.walk[2][8]), [27, 0, 0, 255]);
        assert_eq!(pixel(look.aim[1][3]), shot);
        assert_eq!(
            pixel(look.aim[1][4]),
            pixel(look.walk[1][4]),
            "a clear shooting frame shows the same step walking"
        );
        assert_eq!(p.worn.len(), N, "one a walking frame");
        assert_eq!(p.worn[8], (look.walk[0][8], Worn::At([2, 2])));

        let (p, _) = packed(card("[jo]\nwalk 9", sheet(5, &[])));
        assert!(p.looks[0].look.aim.iter().all(Vec::is_empty));
        for (text, rows, says) in [
            ("[jo]\nwalk 9", 9, "9 across and five or six down"),
            ("[jo]\nwalk 9\nshoot", 5, "9 across and nine down"),
        ] {
            let (p, _) = packed(card(text, sheet(rows, &[])));
            assert!(
                p.looks.is_empty() && p.notes[0].contains(says),
                "{:?}",
                p.notes
            );
        }
    }
}
