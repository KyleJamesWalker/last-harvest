//! Packs that each add a weapon to powerups.txt layer over the game's own, and over each other.

mod common;

use last_harvest::pak;
use last_harvest_game::{data, player_powerups};

#[test]
fn two_packs_weapons_join_the_games_own() {
    let dir = common::isolate("added-sections");
    let gun = |id: &str| {
        format!(
            "[{id}]\nname {id}\nkind weapon\nicon WHITE\ndoes gun\nbullet {id}_shot\ndamage 5\n"
        )
    };
    for id in ["first_gun", "second_gun"] {
        let shot = format!("[{id}_shot]\nlength 9\n");
        let files = vec![
            (
                last_harvest_pack::MANIFEST.to_string(),
                last_harvest_pack::mod_manifest(id).into_bytes(),
            ),
            ("add/powerups.txt".into(), gun(id).into_bytes()),
            ("add/effects.txt".into(), shot.into_bytes()),
        ];
        std::fs::write(dir.join(format!("mods/{id}.pak")), common::bytes(&files)).unwrap();
    }
    pak::install(Some(common::read(&common::base())), None).expect("the packs install");
    assert_eq!(data::problems(), None, "{:?}", data::load_report().problems);
    let all = player_powerups("");
    for id in ["pistol", "first_gun", "second_gun"] {
        assert!(all.iter().any(|p| p == id), "{id}: {all:?}");
    }
}
