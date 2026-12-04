//! The daily night's asks reach the platform's board under the day's date.

use last_harvest::platform::{self, Call, Recorder};
use last_harvest_game::{Ask, DailyScore, Day};

#[test]
fn a_daily_score_and_a_board_fetch_go_to_the_platform_by_date() {
    let seen = Recorder::new();
    let mut backend = seen.clone();
    let score = DailyScore {
        won: true,
        kills: 312,
        secs: 600,
    };
    platform::hand(
        [
            Ask::DailyScore(Day(20_789), score),
            Ask::DailyBoard(Day(20_789)),
        ],
        &mut backend,
    );
    assert_eq!(
        seen.calls(),
        [
            Call::SubmitDaily("2026-12-02".into(), score.packed()),
            Call::FetchDaily("2026-12-02".into()),
        ]
    );
}
