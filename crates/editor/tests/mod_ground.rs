//! A mod whose own props are the ground and the farm, in a process of its own: a mod's `ground.txt` and `farm.txt` set
//! what every map in the process lays.

use last_harvest_game::PropLine;
use sprite_editor::store::FsStore;
use sprite_editor::studio::Studio;

#[test]
fn a_mods_props_pave_a_map_scatter_on_a_random_farm_and_leave_with_it() {
    let dir = std::env::temp_dir().join(format!("lh-mod-ground-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for d in ["maps", "props"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let store = || {
        Box::new(FsStore {
            dir: dir.clone(),
            catalog: dir.join("art.txt"),
            cards: dir.join("enemies"),
        })
    };
    let sheet = [200, 180, 40, 255].repeat(32 * 16 * 32);
    for name in ["aa", "sand"] {
        let text = format!("[{name}]\nframes 16\n");
        let png = last_harvest_pack::prop::write(&text, 32 * 16, 32, &sheet).unwrap();
        std::fs::write(dir.join(format!("props/{name}.prop.png")), png).unwrap();
    }
    let built_in = |file| last_harvest_game::built_in_table(file).unwrap();
    let ground = built_in("ground.txt").replacen("art DIRT", "art PROP_SAND", 1);
    assert!(ground.contains("PROP_SAND"));
    std::fs::write(dir.join("ground.txt"), ground).unwrap();
    std::fs::write(
        dir.join("farm.txt"),
        built_in("farm.txt").replacen("[scatter]", "[scatter]\nPROP_AA 30", 1),
    )
    .unwrap();
    std::fs::write(
        dir.join("maps/yard.map.txt"),
        format!(
            "name Yard\nsize 40 30\nspawn 20 15\nhome 20 14\nground\n{}props\nPROP_AA 5 5\n",
            format!("{}\n", ".".repeat(40)).repeat(30)
        ),
    )
    .unwrap();
    let mut s = Studio::new(store(), "MAP_YARD");
    s.editor.set_modding();
    s.tick(0.1);
    s.canvases();
    s.editor.remote("POST", "/press", b"Randomize");
    let props = &s.editor.map_source().unwrap().props;
    assert!(
        props
            .iter()
            .any(|(_, p)| matches!(p, PropLine::Sprite { name, .. } if name == "PROP_AA")),
        "a random farm scatters the mod's own"
    );
    s.editor.remote("POST", "/press", b"Revert");
    for page in ["BARREL", "MAP_YARD", "DATA_GROUND__2E", "DATA_FARM_FARM"] {
        assert_eq!(
            s.editor.remote("POST", &format!("/open/{page}"), b"").0,
            200
        );
        s.tick(0.1);
        s.canvases();
    }
    let _ = std::fs::remove_dir_all(dir);
}
