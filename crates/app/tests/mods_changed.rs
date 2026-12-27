//! The mods folder is watched against what this start found there.

use last_harvest::pak;

#[test]
fn a_pack_exported_while_the_game_runs_asks_for_a_restart() {
    let dir = std::env::temp_dir().join(format!("lh-mods-changed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // SAFETY: this binary's only test, before it starts a thread.
    unsafe { std::env::set_var("LAST_HARVEST_MODS", &dir) };
    assert!(!pak::mods_changed(), "nothing was loaded yet");
    pak::set_items(Vec::new());
    std::fs::write(dir.join("notes.txt"), "not a pack").unwrap();
    assert!(!pak::mods_changed());
    std::fs::write(dir.join("yard.pak"), "a pack").unwrap();
    assert!(pak::mods_changed());
    std::fs::remove_file(dir.join("yard.pak")).unwrap();
    assert!(!pak::mods_changed(), "it is as it was");
    std::fs::remove_dir_all(&dir).unwrap();
}
