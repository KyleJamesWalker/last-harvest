//! The daily night: one seed per UTC day fixes the farm, the waves, the starting kit and the powerups the cards deal
//! from, so every player plays the same night, and the best run of the day goes to the day's board.

use crate::draw::{Align, Canvas};
use crate::harvest::{self, Progress, Run};
use crate::input::{Buttons, Input};
use crate::menu::{Page, inside, wrap_label};
use crate::strings::{tr, trf};
use crate::{DIM, Difficulty, Game, HOT, SCREEN_W, Sfx, WHITE, fmath as fm, pad, replay};

const BACK: [f32; 4] = [40.0, 626.0, 280.0, 96.0];
const START: [f32; 4] = [340.0, 626.0, SCREEN_W - 380.0, 96.0];
/// Scores the board shows.
const BOARD_ROWS: usize = 5;

/// A UTC day, counted in days from the Unix epoch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(pub u32);

impl Day {
    pub fn from_unix(secs: u64) -> Self {
        Day((secs / 86_400) as u32)
    }

    /// The date as `YYYY-MM-DD`, the board's key.
    pub fn key(self) -> String {
        let (y, m, d) = civil(self.0 as i64);
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// The night's seed, the same on every device for the day.
    pub fn seed(self) -> u64 {
        let mut z = (self.0 as u64 ^ 0x6C61_7374_6861_7276).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        (z ^ (z >> 31)) as u32 as u64 + 1
    }
}

/// The year, month and day of a day count from the Unix epoch (Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

/// How a daily run ranks: reaching dawn first, then kills, then seconds survived.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Score {
    pub won: bool,
    pub kills: u32,
    pub secs: u32,
}

impl Score {
    pub fn of(run: &Run) -> Self {
        Score {
            won: run.won,
            kills: run.kills,
            secs: run.secs,
        }
    }

    /// One number that sorts as the score does, for a platform's board.
    pub fn packed(self) -> u64 {
        (self.won as u64) << 56 | (self.kills.min(0xFF_FFFF) as u64) << 32 | self.secs as u64
    }

    pub fn from_packed(v: u64) -> Self {
        Score {
            won: v >> 56 & 1 == 1,
            kills: (v >> 32 & 0xFF_FFFF) as u32,
            secs: v as u32,
        }
    }

    pub fn text(self) -> String {
        let how = if self.won {
            tr("daily.dawn").to_string()
        } else {
            format!("{}:{:02}", self.secs / 60, self.secs % 60)
        };
        trf("daily.kills", &[&how, &self.kills])
    }

    pub fn to_text(self) -> String {
        format!("{} {} {}", self.won as u8, self.kills, self.secs)
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let w: Vec<&str> = text.split_whitespace().collect();
        match w[..] {
            [won, kills, secs] => Some(Score {
                won: won == "1",
                kills: kills.parse().ok()?,
                secs: secs.parse().ok()?,
            }),
            _ => None,
        }
    }
}

/// The night `day` plays, whoever plays it: the generated farm, normal difficulty, the farmer with the game's start
/// kit and one seeded weapon, one player, and every powerup dealable. Only `one_screen`, how it shows, is the device's.
pub fn setup(day: Day, one_screen: bool) -> replay::Setup {
    let seed = day.seed();
    let tier = Difficulty::NORMAL.tier();
    replay::Setup {
        progress: Progress {
            everything: true,
            hidden: harvest::hidden_powerups(""),
            ..Progress::default()
        },
        farm: Some(String::new()),
        kit: harvest::daily_weapon(seed, tier).map_or(String::new(), |(id, _)| format!("{id}:1")),
        one_screen,
        daily: Some(day.0),
        ..replay::Setup::night(seed)
    }
}

/// The weapons `day`'s night starts with, by name.
fn kit_names(day: Day) -> Vec<String> {
    let tier = Difficulty::NORMAL.tier();
    let mut names = harvest::player_looks()[0].start_names(tier);
    names.extend(harvest::daily_weapon(day.seed(), tier).map(|(_, name)| name.to_string()));
    names
}

/// Whether daily runs stay off the board, as the player's own mods or files may change the night.
pub(crate) fn off_the_board() -> bool {
    crate::data::load_report().changed_by_player
}

impl Game {
    /// The platform's clock, in seconds from the Unix epoch; every shell sets it each frame. The day's best is kept
    /// only for its own day.
    pub fn set_clock(&mut self, unix_secs: u64) {
        let today = Day::from_unix(unix_secs);
        self.today = Some(today);
        if self.save.daily.is_some_and(|(day, _)| day != today) {
            self.save.daily = None;
        }
    }

    /// Today's board as the platform fetched it, best first; a board for any other day is ignored. A letter the font
    /// lacks shows as `?`, as a platform's names may be in any script.
    pub fn set_daily_board(&mut self, day: &str, entries: Vec<(String, u64)>) {
        if self.today.is_some_and(|t| t.key() == day) {
            let scores = entries
                .into_iter()
                .map(|(name, v)| {
                    let shown = |c| if crate::font::drawable(c) { c } else { '?' };
                    (name.chars().map(shown).collect(), Score::from_packed(v))
                })
                .collect();
            self.daily_board = Some((day.to_string(), scores));
        }
    }

    /// Nights reached at dawn over every difficulty, and how many open the daily night.
    pub(crate) fn daily_dawns(&self) -> (u32, u32) {
        let dawns = self.save.records.iter().map(|(_, r)| r.dawns).sum();
        (dawns, crate::tuning::tuning().daily_unlock as u32)
    }

    pub(crate) fn daily_open(&self) -> bool {
        let (dawns, need) = self.daily_dawns();
        self.unlock_all || dawns >= need
    }

    /// The player's best daily run today.
    pub fn daily_best(&self) -> Option<Score> {
        self.save
            .daily
            .filter(|&(day, _)| Some(day) == self.today)
            .map(|(_, s)| s)
    }

    pub(crate) fn open_daily_page(&mut self) {
        self.page = Page::Daily;
        if let Some(today) = self.today {
            self.asks.push(crate::Ask::DailyBoard(today));
        }
        self.sounds.push(Sfx::MenuOpen);
    }

    /// A daily run ended: keeps it if it's the best on its day, and posts it to its day's board unless the player's own
    /// mods or files may have changed the night. The data can't change during a run, so its state now is the run's.
    pub(crate) fn daily_ended(&mut self, day: u32, run: &Run) {
        let (day, score) = (Day(day), Score::of(run));
        if self
            .save
            .daily
            .is_none_or(|(d, best)| d != day || best < score)
        {
            self.save.daily = Some((day, score));
        }
        if !off_the_board() {
            self.asks.push(crate::Ask::DailyScore(day, score));
        }
        self.asks.push(crate::Ask::DailyBoard(day));
    }

    pub(crate) fn daily_page(&mut self, input: &Input, tapped: Option<[f32; 2]>) {
        if input.pressed.contains(Buttons::B) || tapped.is_some_and(|p| inside(p, BACK)) {
            self.page = Page::Main;
            self.sounds.push(Sfx::MenuBack);
            return;
        }
        let start = input.pressed.any(Buttons::A | Buttons::START)
            || tapped.is_some_and(|p| inside(p, START));
        if !start {
            return;
        }
        match self.today {
            Some(_) if self.daily_open() => self.open(crate::Scene::Daily),
            _ => self.sounds.push(Sfx::Miss),
        }
    }

    pub(crate) fn draw_daily(&self, c: &mut Canvas) {
        c.rect(0.0, 0.0, SCREEN_W, crate::SCREEN_H, [0.12, 0.12, 0.15, 1.0]);
        let mid = SCREEN_W / 2.0;
        c.label(tr("daily.title"), mid, 24.0, 52.0, WHITE, Align::Center);
        let Some(today) = self.today else {
            c.label(tr("daily.no_clock"), mid, 120.0, 34.0, DIM, Align::Center);
            return self.draw_daily_buttons(c, false);
        };
        c.label(
            format!("{} UTC", today.key()),
            mid,
            86.0,
            30.0,
            HOT,
            Align::Center,
        );
        let open = self.daily_open();
        let modded = off_the_board();
        let about = if open {
            let key = if modded { "daily.modded" } else { "daily.same" };
            trf(key, &[&kit_names(today).join(", ")])
        } else {
            let (dawns, need) = self.daily_dawns();
            trf("daily.locked", &[&need, &dawns])
        };
        wrap_label(
            c,
            &about,
            mid,
            134.0,
            30.0,
            SCREEN_W - 120.0,
            3,
            if modded && open { HOT } else { WHITE },
            Align::Center,
        );
        let best = match self.daily_best() {
            Some(s) => trf("daily.best", &[&s.text()]),
            None => tr("daily.no_run").to_string(),
        };
        c.label(best, mid, 262.0, 32.0, WHITE, Align::Center);
        c.label(tr("daily.board"), mid, 324.0, 30.0, DIM, Align::Center);
        let board = self
            .daily_board
            .as_ref()
            .filter(|(day, _)| *day == today.key());
        match board {
            Some((_, scores)) if !scores.is_empty() => {
                for (i, (name, s)) in scores.iter().take(BOARD_ROWS).enumerate() {
                    let y = 368.0 + i as f32 * 52.0;
                    let row = format!("{}. {name}", i + 1);
                    c.label(row, 120.0, y, 30.0, WHITE, Align::Left);
                    c.label(s.text(), SCREEN_W - 120.0, y, 30.0, WHITE, Align::Right);
                }
            }
            Some(_) => c.label(tr("daily.no_scores"), mid, 380.0, 28.0, DIM, Align::Center),
            None => c.label(tr("daily.offline"), mid, 380.0, 28.0, DIM, Align::Center),
        }
        self.draw_daily_buttons(c, open);
    }

    fn draw_daily_buttons(&self, c: &mut Canvas, open: bool) {
        let [x, y, w, h] = BACK;
        c.rect(x, y, w, h, [1.0, 1.0, 1.0, 0.08]);
        c.label(
            pad::menu_hint(tr("menu.back")),
            x + w / 2.0,
            y + h / 2.0 - 20.0,
            40.0,
            WHITE,
            Align::Center,
        );
        let [x, y, w, h] = START;
        let pulse = 0.55 + 0.45 * fm::sin(self.clock * 3.0).abs();
        let (fill, text) = if open {
            ([1.0, 0.85, 0.3, 0.3], [HOT[0], HOT[1], HOT[2], pulse])
        } else {
            ([1.0, 1.0, 1.0, 0.05], DIM)
        };
        c.rect(x, y, w, h, fill);
        c.label(
            tr("setup.start"),
            x + w / 2.0,
            y + h / 2.0 - 26.0,
            52.0,
            text,
            Align::Center,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Ask, Scene, State};

    /// 2026-12-02 at noon UTC.
    const NOON: u64 = 1_796_212_800;

    fn press(game: &mut Game, b: Buttons) {
        game.update(
            &Input {
                held: b,
                pressed: b,
                ..Input::default()
            },
            1.0 / 60.0,
        );
    }

    fn dawns(game: &mut Game, d: Difficulty, n: u32) {
        game.save.records_mut(d).unwrap().dawns = n;
    }

    #[test]
    fn the_daily_night_opens_after_two_dawns_over_every_difficulty() {
        let mut game = Game::new(1);
        game.set_clock(NOON);
        game.open_daily_page();
        assert_eq!(game.take_asks(), [Ask::DailyBoard(Day(20_789))]);
        assert_eq!(Day(20_789).key(), "2026-12-02");
        press(&mut game, Buttons::A);
        assert!(matches!(game.state, State::Title), "locked on a fresh save");
        dawns(&mut game, Difficulty::NORMAL, 1);
        assert!(!game.daily_open());
        dawns(&mut game, Difficulty::HARD, 1);
        assert_eq!(game.daily_dawns(), (2, 2));
        press(&mut game, Buttons::A);
        let State::Harvest(h) = &game.state else {
            panic!("the second dawn opens it");
        };
        assert_eq!(h.daily_day(), Some(20_789));
    }

    #[test]
    fn every_save_builds_the_same_daily_night() {
        let built = |game: &mut Game| {
            game.set_clock(NOON);
            game.open(Scene::Daily);
            match &game.state {
                State::Harvest(h) => h.built_from().cloned().unwrap(),
                _ => panic!("no night"),
            }
        };
        let mut fresh = Game::new(1);
        let mut veteran = Game::new(99);
        veteran.save.difficulty = Difficulty::HARD;
        veteran.save.enemies_off = 0b110;
        dawns(&mut veteran, Difficulty::HARD, 40);
        veteran.save.records_mut(Difficulty::HARD).unwrap().found = u64::MAX >> 8;
        veteran.kit = "dog:3".into();
        veteran.start_t = 300.0;
        veteran.endless = true;
        veteran.unlock_all = true;
        let a = built(&mut fresh);
        assert_eq!(a, built(&mut veteran));
        assert_eq!((a.seed, a.daily), (Day(20_789).seed(), Some(20_789)));
        assert!(a.progress.everything && a.players == 1);
    }

    #[test]
    fn a_daily_run_keeps_the_days_best_posts_each_score_and_forgets_it_the_next_day() {
        let mut game = Game::new(1);
        game.set_clock(NOON);
        let run = |won, kills| Run {
            secs: 400,
            kills,
            level: 9,
            won,
            broke: false,
            difficulty: Difficulty::NORMAL,
            dps: 10,
            kit: [None; harvest::RUN_KIT],
        };
        game.daily_ended(20_789, &run(false, 120));
        game.daily_ended(20_789, &run(false, 40));
        let best = Score::of(&run(false, 120));
        assert_eq!(game.daily_best(), Some(best));
        assert_eq!(
            game.take_asks(),
            [
                Ask::DailyScore(Day(20_789), best),
                Ask::DailyBoard(Day(20_789)),
                Ask::DailyScore(Day(20_789), Score::of(&run(false, 40))),
                Ask::DailyBoard(Day(20_789)),
            ]
        );
        game.set_daily_board("2026-12-01", vec![("old".into(), 9)]);
        assert_eq!(game.daily_board, None, "another day's board");
        game.set_daily_board("2026-12-02", vec![("ana".into(), best.packed())]);
        assert_eq!(game.daily_board.as_ref().unwrap().1, [("ana".into(), best)]);
        game.set_daily_board("2026-12-02", vec![("Zoë 李".into(), 9)]);
        assert_eq!(game.daily_board.as_ref().unwrap().1[0].0, "Zoë ?");
        game.set_clock(NOON + 86_400);
        assert_eq!((game.daily_best(), game.save.daily), (None, None));
    }

    #[test]
    fn a_day_names_its_date_and_seeds_the_same_night_everywhere() {
        assert_eq!(Day(0).key(), "1970-01-01");
        assert_eq!(Day::from_unix(1_796_256_000).key(), "2026-12-03");
        assert_eq!(Day::from_unix(1_796_255_999).key(), "2026-12-02");
        assert_eq!(Day(11_016).key(), "2000-02-29");
        let seeds: std::collections::HashSet<u64> =
            (20_000..20_400).map(|d| Day(d).seed()).collect();
        assert_eq!(seeds.len(), 400, "each day its own seed");
        assert_eq!(Day(20_424).seed(), Day(20_424).seed());
        assert!(seeds.iter().all(|&s| (1..=1 << 32).contains(&s)));
    }

    #[test]
    fn a_score_ranks_dawn_then_kills_then_time_and_packs_in_order() {
        let s = |won, kills, secs| Score { won, kills, secs };
        let mut scores = [
            s(false, 300, 500),
            s(true, 10, 600),
            s(false, 300, 90),
            s(false, 5, 599),
        ];
        scores.sort();
        assert_eq!(
            scores,
            [
                s(false, 5, 599),
                s(false, 300, 90),
                s(false, 300, 500),
                s(true, 10, 600)
            ]
        );
        for w in scores.windows(2) {
            assert!(w[0].packed() < w[1].packed());
        }
        for x in scores {
            assert_eq!(Score::from_packed(x.packed()), x);
            assert_eq!(Score::from_text(&x.to_text()), Some(x));
        }
        assert_eq!(
            s(true, 12, 600).packed(),
            1 << 56 | 12 << 32 | 600,
            "the layout the platform hook documents"
        );
        assert_eq!(s(true, 12, 600).text(), "Dawn, 12 kills");
        assert_eq!(s(false, 3, 125).text(), "2:05, 3 kills");
    }
}
