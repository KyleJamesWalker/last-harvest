//! A store's launcher may give each account its own folder: the player's files go there, the mods stay shared.

mod common;

use last_harvest::{metrics, pak, user_folder};
use last_harvest_game::data;
use last_harvest_pack as pack;

#[test]
fn a_players_folder_holds_their_files_while_mods_stay_shared_and_no_report_names_it() {
    let dir = common::temp_dir("player-folder");
    user_folder::keep_files_in(dir.clone());
    assert_eq!(last_harvest::player_home(), Some(dir.clone()));

    let ana = dir.join("accounts/1001");
    user_folder::keep_player_in(ana.clone());
    assert!(ana.is_dir());
    assert_eq!(last_harvest::player_home(), Some(ana.clone()));
    assert_eq!(last_harvest::home(), Some(dir.clone()));
    user_folder::keep_player_in(dir.join("accounts/1002"));
    assert_eq!(
        last_harvest::player_home(),
        Some(ana.clone()),
        "the first stands"
    );
    assert!(!dir.join("accounts/1002").exists());

    let mods = dir.join("data/mods");
    std::fs::create_dir_all(&mods).unwrap();
    let manifest = pack::mod_manifest("a").into_bytes();
    std::fs::write(
        mods.join("a.pak"),
        common::bytes(&vec![(pack::MANIFEST.to_string(), manifest)]),
    )
    .unwrap();
    pak::install(Some(common::read(&common::base())), None).expect("the pack installs");
    assert_eq!(data::load_report().mods, ["a.pak"]);

    let report = metrics::crash_report(&format!("no {}", ana.join("save.txt").display()), "");
    assert!(report.contains("no <player>"), "{report}");
    assert!(!report.contains("1001"));
    std::fs::remove_dir_all(dir).unwrap();
}
