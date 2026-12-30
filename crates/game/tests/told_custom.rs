//! What a mod or the player made never goes by its own name in what a night tells the play stats.

use last_harvest_game::data::{self, Data, Made};
use last_harvest_game::sandbox::{self, Plan};
use last_harvest_game::{built_in_table, told_powerup};

#[test]
fn a_mods_powerup_and_enemies_are_told_as_custom() {
    let own = built_in_table("powerups.txt").unwrap();
    let i = own.find("[knife]").unwrap();
    let knife = &own[i..i + own[i + 1..].find("\n[").unwrap() + 1];
    let with = format!(
        "{own}\n{}\n",
        knife.replace("[knife]", "[aunt_ednas_pan]\nicon ICON_KNIFE\ndoes knife")
    );
    data::install(Data {
        powerups: Some(with),
        made: Some(vec![(Made::Powerup, "pistol".into())]),
        ..Data::default()
    })
    .unwrap();
    let at = |id: &str| {
        (0..)
            .find(|&d| last_harvest_game::powerup_id(d) == Some(id))
            .unwrap()
    };
    assert_eq!(told_powerup(at("pistol")).as_deref(), Some("pistol"));
    assert_eq!(
        told_powerup(at("aunt_ednas_pan")).as_deref(),
        Some("custom")
    );
    assert_eq!(told_powerup(9999), None);

    let night = sandbox::night(&Plan {
        until: Some(200.0),
        ..Plan::new(sandbox::parse_build("pistol").unwrap())
    });
    assert!(night.fell.is_some(), "a lone pistol falls");
    let by = &night.told.falls[0].by;
    assert!(
        ["custom", "custom:shot", "own_blast"].contains(&by.as_str()),
        "{by}"
    );
    assert!(!night.told.cards.is_empty());
    assert!(
        night
            .told
            .cards
            .iter()
            .all(|c| ["pistol", "custom"].contains(&c.powerup.as_str())),
        "{:?}",
        night.told.cards
    );
}
