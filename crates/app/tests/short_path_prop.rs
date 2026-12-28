//! A pack whose path is a prop of too few frames keeps the game's own ground rather than stopping the game.

mod common;

use last_harvest::pak;
use last_harvest_game::data;

#[test]
fn a_path_of_a_prop_with_too_few_frames_is_left_out_and_says_so() {
    let dir = common::isolate("short-path");
    let files = vec![
        (
            last_harvest_pack::MANIFEST.to_string(),
            last_harvest_pack::mod_manifest("pier").into_bytes(),
        ),
        (
            "add/ground.txt".into(),
            b"[=]\nart PROP_PLANKS\ncell path\n".to_vec(),
        ),
        ("props/planks.prop.png".into(), common::prop("planks")),
        ("maps/yard.map.txt".into(), common::map("Yard")),
    ];
    std::fs::write(dir.join("mods/pier.pak"), common::bytes(&files)).unwrap();
    pak::install(Some(common::read(&common::base())), None).expect("the game still starts");
    let (_, said) = data::problems().expect("the ground is refused");
    assert!(
        said.contains("[=] is a path, so its art has 16 frames") && said.contains("ground.txt"),
        "{said}"
    );
    assert_eq!(data::maps().len(), 1, "the rest of the pack stays");
}
