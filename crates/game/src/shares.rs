//! Each save's own share of the totals that add up over every night, so merging two saves adds what each earned and
//! merging them again adds nothing. A save only ever adds to its own share, under a random id of its own; a merge takes
//! the higher of the two for each share, and a total is the sum of its shares. When in doubt a total comes out too low,
//! never too high: a total is easily played past, and an achievement can't be taken back.

use std::collections::BTreeMap;

/// The share of what was earned before shares, whose device isn't known. Two saves may both hold the same nights in it.
const BEFORE: &str = "before";
/// Most shares a record keeps, the largest first.
const SHARES_MAX: usize = 64;
const DEVICE_MAX: usize = 32;

/// The totals that add up over every night.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub kills: u32,
    pub nights: u32,
    pub dawns: u32,
    pub breakers: u32,
    pub breaker_dawns: u32,
}

impl Totals {
    fn each(self, o: Self, f: impl Fn(u32, u32) -> u32) -> Self {
        Self {
            kills: f(self.kills, o.kills),
            nights: f(self.nights, o.nights),
            dawns: f(self.dawns, o.dawns),
            breakers: f(self.breakers, o.breakers),
            breaker_dawns: f(self.breaker_dawns, o.breaker_dawns),
        }
    }

    pub(crate) fn max(self, o: Self) -> Self {
        self.each(o, u32::max)
    }

    fn plus(self, o: Self) -> Self {
        self.each(o, u32::saturating_add)
    }

    fn less(self, o: Self) -> Self {
        self.each(o, u32::saturating_sub)
    }

    fn to_text(self) -> String {
        format!(
            "kills:{} nights:{} dawns:{} breakers:{} breaker_dawns:{}",
            self.kills, self.nights, self.dawns, self.breakers, self.breaker_dawns
        )
    }

    fn from_text(text: &str) -> Self {
        let mut t = Self::default();
        for (key, value) in text.split_whitespace().filter_map(|w| w.split_once(':')) {
            let n = value.parse().unwrap_or(0);
            match key {
                "kills" => t.kills = n,
                "nights" => t.nights = n,
                "dawns" => t.dawns = n,
                "breakers" => t.breakers = n,
                "breaker_dawns" => t.breaker_dawns = n,
                _ => {}
            }
        }
        t
    }
}

/// One record's shares by device; empty until a device with an id first adds to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shares(BTreeMap<String, Totals>);

impl Shares {
    fn sum(&self) -> Totals {
        self.0.values().fold(Totals::default(), |a, &b| a.plus(b))
    }

    /// These shares, or when there are none yet, all of `total` as earned before them.
    fn or_before(&self, total: Totals) -> Self {
        if self.0.is_empty() && total != Totals::default() {
            Self([(BEFORE.to_string(), total)].into())
        } else {
            self.clone()
        }
    }

    /// Notes that `device` took the total from `was` to `now`.
    pub(crate) fn earn(&mut self, device: &str, was: Totals, now: Totals) {
        *self = self.or_before(was);
        let mine = self.0.entry(device.to_string()).or_default();
        *mine = mine.plus(now.less(was));
        self.trim(device);
    }

    /// The shares and the total of two copies of one record, each given with its total. A total above its shares, from
    /// a damaged file or shares dropped as too many, is kept but not added to.
    pub(crate) fn merge(mine: (&Self, Totals), other: (&Self, Totals)) -> (Self, Totals) {
        let highest = mine.1.max(other.1);
        if mine.0.0.is_empty() && other.0.0.is_empty() {
            return (Self::default(), highest);
        }
        let mut all = mine.0.or_before(mine.1);
        for (device, &t) in &other.0.or_before(other.1).0 {
            let share = all.0.entry(device.clone()).or_default();
            *share = share.max(t);
        }
        let total = highest.max(all.sum());
        (all, total)
    }

    /// Drops the smallest shares past `SHARES_MAX`, but never `device`'s own or the one from before shares.
    pub(crate) fn trim(&mut self, device: &str) {
        while self.0.len() > SHARES_MAX {
            let least = self
                .0
                .iter()
                .filter(|(id, _)| *id != device && *id != BEFORE)
                .min_by_key(|(_, t)| (t.kills, t.nights))
                .map(|(id, _)| id.clone());
            match least {
                Some(id) => self.0.remove(&id),
                None => return,
            };
        }
    }

    /// A line each, as `share.<record>.<device>=<totals>`.
    pub(crate) fn to_text(&self, record: &str) -> String {
        self.0
            .iter()
            .map(|(device, t)| format!("share.{record}.{device}={}\n", t.to_text()))
            .collect()
    }

    pub(crate) fn read(&mut self, device: &str, value: &str) {
        if valid_device(device) {
            self.0.insert(device.to_string(), Totals::from_text(value));
        }
    }

    /// The total these shares came with, or their sum where that is higher.
    pub(crate) fn at_least(&self, total: Totals) -> Totals {
        total.max(self.sum())
    }
}

pub(crate) fn valid_device(id: &str) -> bool {
    (1..=DEVICE_MAX).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Difficulty;
    use crate::rng::Rng;
    use crate::save::Save;

    const D: Difficulty = Difficulty::NORMAL;

    fn device(id: &str) -> Save {
        Save {
            device: Some(id.into()),
            ..Save::default()
        }
    }

    fn play(save: &mut Save, kills: u32) {
        let r = save.records(D);
        let now = Totals {
            kills: r.kills + kills,
            nights: r.nights + 1,
            dawns: r.dawns,
            breakers: r.breakers,
            breaker_dawns: r.breaker_dawns,
        };
        save.earn(D, now);
    }

    fn kills(save: &Save) -> u32 {
        save.records(D).kills
    }

    /// A save as a build from before shares leaves it: it writes no line it doesn't know.
    fn through_an_old_build(save: &Save) -> Save {
        let text = save.to_text();
        let kept = text
            .lines()
            .filter(|l| !l.starts_with("share.") && !l.starts_with("device="))
            .map(|l| format!("{l}\n"));
        Save::parse(&kept.collect::<String>())
    }

    #[test]
    fn nights_played_apart_add_up_and_syncing_again_adds_nothing() {
        let (mut deck, mut phone) = (device("deck"), device("phone"));
        play(&mut deck, 100);
        play(&mut phone, 50);
        let both = deck.with_progress_of(&phone);
        assert_eq!((kills(&both), both.records(D).nights), (150, 2));
        assert_eq!(
            kills(&phone.with_progress_of(&deck)),
            150,
            "either way round"
        );
        assert_eq!(both.with_progress_of(&phone), both);
        assert_eq!(kills(&both.with_progress_of(&deck)), 150);
        assert_eq!(
            both.device.as_deref(),
            Some("deck"),
            "each keeps its own id"
        );
        assert_eq!(Save::parse(&both.to_text()), both);
    }

    #[test]
    fn four_devices_in_any_order_of_play_sync_and_reload_agree_on_the_true_total() {
        for seed in 1..=200 {
            let mut rng = Rng::new(seed);
            let mut pick = |n: u32| rng.next_u32() % n;
            let mut all: Vec<Save> = ["a", "b", "c", "d"].map(device).into();
            let (mut cloud, mut truth) = (Save::default(), 0);
            for _ in 0..80 {
                let at = pick(4) as usize;
                let save = &mut all[at];
                match pick(3) {
                    0 => *save = Save::parse(&save.to_text()),
                    1 => {
                        *save = save.with_progress_of(&cloud);
                        cloud = save.clone();
                    }
                    _ => {
                        let n = 1 + pick(60);
                        truth += n;
                        play(save, n);
                    }
                }
                assert!(
                    all.iter().all(|s| kills(s) <= truth),
                    "seed {seed}: too many"
                );
            }
            for _ in 0..2 {
                for save in &mut all {
                    *save = save.with_progress_of(&cloud);
                    cloud = save.clone();
                }
            }
            assert!(all.iter().all(|s| kills(s) == truth), "seed {seed}");
        }
    }

    #[test]
    fn totals_from_before_shares_count_once_and_new_nights_add_to_them() {
        let mut old = Save::default();
        play(&mut old, 300);
        assert!(!old.to_text().contains("share."), "no id, no shares");
        let [mut deck, mut phone] = ["deck", "phone"].map(|id| Save {
            device: Some(id.into()),
            ..old.clone()
        });
        play(&mut deck, 20);
        play(&mut phone, 5);
        assert_eq!(kills(&deck.with_progress_of(&phone)), 325);
        let mut unplayed = device("new");
        unplayed.records = old.records.clone();
        assert_eq!(kills(&unplayed.with_progress_of(&deck)), 320);
        assert_eq!(kills(&deck.with_progress_of(&unplayed)), 320);
    }

    #[test]
    fn a_reinstall_adds_to_what_the_cloud_kept() {
        let mut first = device("first");
        play(&mut first, 100);
        let cloud = first.clone();
        let mut again = device("again");
        play(&mut again, 10);
        let mut again = again.with_progress_of(&cloud);
        play(&mut again, 10);
        assert_eq!(kills(&again), 120);
        assert_eq!(kills(&again.with_progress_of(&cloud)), 120);
    }

    #[test]
    fn a_copied_save_folder_never_counts_twice() {
        let mut one = device("same");
        play(&mut one, 100);
        let mut copy = one.clone();
        play(&mut one, 30);
        play(&mut copy, 50);
        assert_eq!(
            kills(&one.with_progress_of(&copy)),
            150,
            "the higher of the two"
        );
    }

    #[test]
    fn progress_made_without_an_account_is_added_once_however_often_it_is_copied() {
        let (mut account, mut apart) = (device("account"), device("apart"));
        play(&mut account, 100);
        play(&mut apart, 40);
        let once = account.with_separate(&apart);
        assert_eq!(kills(&once), 140);
        assert_eq!(once.with_separate(&apart), once);
        play(&mut apart, 5);
        assert_eq!(kills(&once.with_separate(&apart)), 145);
    }

    #[test]
    fn a_reset_clears_every_share_and_an_older_copy_cant_bring_one_back() {
        let (mut deck, mut phone) = (device("deck"), device("phone"));
        play(&mut deck, 100);
        play(&mut phone, 50);
        let old = phone.with_progress_of(&deck);
        let mut deck = deck.with_progress_of(&phone).without_progress();
        assert_eq!(deck.device, None, "a reset asks for a new id");
        deck.device = Some("deck2".into());
        play(&mut deck, 7);
        assert_eq!(kills(&deck.with_progress_of(&old)), 7);
        let mut phone = old.with_progress_of(&deck);
        play(&mut phone, 3);
        assert_eq!(kills(&phone.with_progress_of(&deck)), 10);
        assert_eq!(kills(&deck.with_progress_of(&phone)), 10);
    }

    /// The one case that can count twice, and then only once more: an older build drops the shares, so what they held
    /// looks like nights from before them.
    #[test]
    fn a_trip_through_an_older_build_can_repeat_a_share_once_but_never_grows() {
        let mut deck = device("deck");
        play(&mut deck, 100);
        let cloud = deck.clone();
        let mut back = through_an_old_build(&deck);
        back.device = Some("back".into());
        play(&mut back, 1);
        let mut merged = back.with_progress_of(&cloud);
        let first = kills(&merged);
        assert!(first <= 201, "{first}");
        for _ in 0..5 {
            merged = merged.with_progress_of(&cloud).with_progress_of(&back);
        }
        assert_eq!(kills(&merged), first);
    }

    #[test]
    fn too_many_devices_count_low_and_keep_this_ones_share() {
        let mut cloud = Save::default();
        for i in 0..100 {
            let mut save = device(&format!("d{i}"));
            play(&mut save, 100 + i);
            cloud = save.with_progress_of(&cloud);
        }
        let truth = (0..100).map(|i| 100 + i).sum::<u32>();
        assert!((8_000..=truth).contains(&kills(&cloud)), "low, never high");
        assert_eq!(cloud.records(D).shares.0.len(), SHARES_MAX);
        let mut small = device("small");
        play(&mut small, 1);
        let mut small = small.with_progress_of(&cloud);
        assert!(small.records(D).shares.0.contains_key("small"));
        let had = kills(&small);
        play(&mut small, 9);
        assert_eq!(kills(&small), had + 9, "a night always counts here");
        assert!(kills(&small) <= truth + 10);
    }

    #[test]
    fn damaged_share_lines_are_dropped_or_read_as_nothing() {
        let text = "record.normal=kills:10\nshare.normal.ok=kills:4 nights:x\nshare.normal.b-d=kills:9\nshare.normal=kills:9\nshare.gone.ok=kills:9\ndevice=a b\n";
        let save = Save::parse(text);
        assert_eq!(save.device, None);
        assert_eq!(kills(&save), 10);
        assert_eq!(save.records(D).shares.sum().kills, 4);
        let max = u32::MAX;
        let full = format!(
            "record.normal=kills:1\nshare.normal.a=kills:{max}\nshare.normal.b=kills:{max}\n"
        );
        assert_eq!(kills(&Save::parse(&full)), max);
    }
}
