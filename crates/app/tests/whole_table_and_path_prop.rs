//! A pack's whole powerups.txt fires a bullet from its own `add/effects.txt`, and its path is drawn by its own prop.

mod common;

use last_harvest::pak;
use last_harvest_game::{Canvas, MapSource, Shape, Showcase, data, named_props, player_powerups};

#[test]
fn a_whole_powerups_with_added_effects_and_a_path_of_a_prop_load() {
    let dir = common::isolate("whole-and-path");
    let powerups = format!(
        "{}\n[test_gun]\nname Test gun\nkind weapon\nicon WHITE\ndoes gun\nbullet test_shot\ndamage 5\n",
        last_harvest_game::built_in_table("powerups.txt").unwrap()
    );
    let ground = "[=]\nname Planks\nart PROP_PLANKS\ncell path\n";
    let row = format!("{}\n", ".".repeat(16));
    let path = format!("...{}...\n", "=".repeat(10));
    let map = format!(
        "name Pier\nsize 16 12\nspawn 8 6\nhome 8 5\nground\n{}{path}{}props\n",
        row.repeat(3),
        row.repeat(8)
    );
    let files = vec![
        (
            last_harvest_pack::MANIFEST.to_string(),
            last_harvest_pack::mod_manifest("pier").into_bytes(),
        ),
        ("powerups.txt".into(), powerups.into_bytes()),
        (
            "add/effects.txt".into(),
            b"[test_shot]\nlength 9\n".to_vec(),
        ),
        ("add/ground.txt".into(), ground.into()),
        (
            "props/planks.prop.png".into(),
            last_harvest_pack::prop::write("[planks]\nframes 16\n", 256, 16, &[255; 256 * 16 * 4])
                .unwrap(),
        ),
        ("maps/pier.map.txt".into(), map.clone().into_bytes()),
    ];
    std::fs::write(dir.join("mods/pier.pak"), common::bytes(&files)).unwrap();
    pak::install(Some(common::read(&common::base())), None).expect("the pack installs");
    assert_eq!(data::problems(), None, "{:?}", data::load_report().problems);
    assert!(player_powerups("").iter().any(|p| p == "test_gun"));
    assert_eq!(data::maps().len(), 1);

    let mut s = Showcase::new(7);
    s.show_map(Some(&MapSource::parse(&map).unwrap())).unwrap();
    let mut c = Canvas::default();
    s.plan(&mut c, [0.0, 0.0], 1.0);
    let props = named_props();
    let planks = props.iter().find(|n| n.name == "PROP_PLANKS").unwrap();
    for (frame, joins) in [(2, "east"), (8, "west"), (10, "both ways")] {
        assert!(
            c.shapes
                .iter()
                .any(|sh| matches!(sh, Shape::Art { art, .. } if *art == planks.frames[frame])),
            "a cell joined {joins} lays the prop's frame {frame}"
        );
    }
}
