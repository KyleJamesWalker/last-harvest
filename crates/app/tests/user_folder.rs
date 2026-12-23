//! A store build's chosen folder holds everything the game keeps beside the binary elsewhere, and is made if missing.

mod common;

use last_harvest::{pak, user_folder};
use last_harvest_game::data;
use last_harvest_pack as pack;

#[test]
fn a_chosen_folder_is_made_and_its_mods_are_read() {
    let beside = last_harvest::home().expect("the test binary's folder");
    assert_eq!(
        Some(beside.as_path()),
        std::env::current_exe().unwrap().parent(),
        "beside the binary until a build chooses"
    );
    let dir = std::env::temp_dir().join(format!("lh-user-folder-{}/new", std::process::id()));
    user_folder::keep_files_in(dir.clone());
    assert_eq!(last_harvest::home(), Some(dir.clone()));
    let mods = dir.join("data/mods");
    std::fs::create_dir_all(&mods).expect("the folder was made");
    let manifest = pack::mod_manifest("a").into_bytes();
    std::fs::write(
        mods.join("a.pak"),
        common::bytes(&vec![(pack::MANIFEST.to_string(), manifest)]),
    )
    .unwrap();
    user_folder::keep_files_in(beside);
    assert_eq!(last_harvest::home(), Some(dir.clone()), "the first stands");
    pak::install(Some(common::read(&common::base())), None).expect("the pack installs");
    assert_eq!(data::load_report().mods, ["a.pak"]);
    std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
}
