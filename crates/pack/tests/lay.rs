//! The packer's `lay` command writes one whole pack from a base and a mod folder, or says what is wrong.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use last_harvest_pack::{MANIFEST, POWERUPS, Pak, card, manifest, write};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lh-lay-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    for sub in ["mod/enemies", "mod/add", "mod/maps"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let base = [
        (MANIFEST.to_string(), manifest().into_bytes()),
        (
            POWERUPS.to_string(),
            include_bytes!("../../game/powerups.txt").to_vec(),
        ),
    ];
    write(std::fs::File::create(dir.join("base.pak")).unwrap(), &base).unwrap();
    let ghoul = card::write("[ghoul]\nname Ghoul\n", 48, 80, &[255; 48 * 80 * 4]).unwrap();
    std::fs::write(dir.join("mod/enemies/ghoul.enemy.png"), ghoul).unwrap();
    std::fs::write(
        dir.join("mod/add/powerups.txt"),
        "[test_gun]\nkind weapon\nicon WHITE\ndoes gun\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("mod/add/ground.txt"),
        "[k]\nname Cane\nart SOIL\ncell open\n",
    )
    .unwrap();
    let rows: String = (0..12).map(|_| format!("{}\n", "k".repeat(16))).collect();
    std::fs::write(
        dir.join("mod/maps/cane.map.txt"),
        format!("name Cane\nsize 16 12\nspawn 8 6\nhome 8 5\nground\n{rows}props\n"),
    )
    .unwrap();
    dir
}

fn lay(dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_last-harvest-pack"))
        .arg("lay")
        .args(["base.pak", "mod", "out.pak"].map(|p| dir.join(p)))
        .output()
        .unwrap()
}

#[test]
fn a_folder_laid_over_a_base_makes_one_whole_pack() {
    let dir = folder("whole");
    let out = lay(&dir);
    assert!(out.status.success(), "{out:?}");
    let pak = Pak::open(&dir.join("out.pak")).unwrap();
    assert_eq!(pak.id(), Some("game_data"), "the base keeps its manifest");
    assert!(pak.get("enemies/ghoul.enemy.png").is_some());
    let powerups = std::str::from_utf8(pak.get(POWERUPS).unwrap()).unwrap();
    assert!(powerups.contains("[pistol]") && powerups.contains("[test_gun]"));
}

#[test]
fn what_the_game_would_leave_out_or_not_read_fails() {
    for (file, text, says) in [
        (
            "enemies/ghoul.png",
            "x",
            "reads nothing from enemies/ghoul.png",
        ),
        ("enemies/bad.enemy.png", "x", "enemies/bad.enemy.png"),
        (
            "add/powerups.txt",
            "[a]\nmax none\n",
            "add/powerups.txt: 2:",
        ),
        ("maps/bad.map.txt", "name Bad\n", "bad.map.txt"),
    ] {
        let dir = folder("bad");
        std::fs::write(dir.join("mod").join(file), text).unwrap();
        let out = lay(&dir);
        let e = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && e.contains(says), "{file}: {e}");
        assert!(!dir.join("out.pak").exists(), "{file}");
    }
}

/// Packs `files` alone with the `mod` command, and gives what it printed as an error when it refused.
fn pack_mod(name: &str, files: &[(&str, &[u8])]) -> Result<Pak, String> {
    let dir = std::env::temp_dir().join(format!("lh-mod-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    for (file, bytes) in files {
        let path = dir.join("mod").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let out = Command::new(env!("CARGO_BIN_EXE_last-harvest-pack"))
        .arg("mod")
        .args(["mod", "out.pak"].map(|p| dir.join(p)))
        .output()
        .unwrap();
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    Pak::open(&dir.join("out.pak"))
}

#[test]
fn a_whole_powerups_may_name_a_section_the_pack_adds_to_effects() {
    let powerups = format!(
        "{}\n[test_gun]\nkind weapon\nicon WHITE\ndoes gun\nbullet test_shot\n",
        include_str!("../../game/powerups.txt")
    );
    let pack = |name, effects: &[u8]| {
        pack_mod(
            name,
            &[
                (POWERUPS, powerups.as_bytes()),
                ("add/effects.txt", effects),
            ],
        )
    };
    assert!(pack("added", b"[test_shot]\nlength 9\n").is_ok());
    let e = pack("other", b"[other_shot]\nlength 9\n").err().unwrap();
    assert!(
        e.contains("bullet test_shot: no [test_shot] in effects.txt"),
        "{e}"
    );
    let e = pack("unread", b"[test_shot]\nlength long\n").err().unwrap();
    assert!(e.contains("add/effects.txt: 2:"), "{e}");
}

#[test]
fn a_path_may_be_a_prop_of_sixteen_frames_and_no_fewer() {
    let prop = |frames: u32| {
        last_harvest_pack::prop::write(
            &format!("[planks]\nframes {frames}\n"),
            16 * frames,
            16,
            &vec![255; (16 * frames * 16 * 4) as usize],
        )
        .unwrap()
    };
    let ground = b"[=]\nname Planks\nart PROP_PLANKS\ncell path\n";
    for file in ["add/ground.txt", "farms/pier.ground.txt"] {
        let pack = |name: &str, frames| {
            pack_mod(
                &format!("{name}-{}", file.len()),
                &[(file, ground), ("props/planks.prop.png", &prop(frames))],
            )
        };
        assert_eq!(pack("whole", 16).err(), None, "{file}");
        let e = pack("short", 4).err().unwrap();
        assert!(
            e.contains("[=] is a path, so its art has 16 frames"),
            "{file}: {e}"
        );
    }
}

#[test]
fn an_edges_sprites_are_in_the_pack_and_have_a_frame_for_each_place() {
    let ground = "[~]\nname Sea\nart SOIL\nedge PROP_SHORE\ncorner PROP_NOOK\n";
    let prop = |id: &str, frames: u32| {
        last_harvest_pack::prop::write(
            &format!("[{id}]\nframes {frames}\n"),
            4 * frames,
            4,
            &vec![255; (4 * frames * 4 * 4) as usize],
        )
        .unwrap()
    };
    for (nook, in_base, says) in [
        (Some(4), false, None),
        (Some(4), true, None),
        (Some(3), false, Some("a corner has 4 frames")),
        (None, false, Some("no prop called PROP_NOOK")),
    ] {
        let dir = folder("edges");
        std::fs::create_dir_all(dir.join("mod/props")).unwrap();
        std::fs::write(dir.join("mod/add/ground.txt"), ground).unwrap();
        std::fs::remove_file(dir.join("mod/maps/cane.map.txt")).unwrap();
        std::fs::write(dir.join("mod/props/shore.prop.png"), prop("shore", 16)).unwrap();
        if let Some(bytes) = nook.map(|n| prop("nook", n)) {
            if in_base {
                let base = [
                    (MANIFEST.to_string(), manifest().into_bytes()),
                    (
                        POWERUPS.to_string(),
                        include_bytes!("../../game/powerups.txt").to_vec(),
                    ),
                    ("props/nook.prop.png".to_string(), bytes),
                ];
                write(std::fs::File::create(dir.join("base.pak")).unwrap(), &base).unwrap();
            } else {
                std::fs::write(dir.join("mod/props/nook.prop.png"), bytes).unwrap();
            }
        }
        let out = lay(&dir);
        let e = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.success(), says.is_none(), "{nook:?}: {e}");
        assert!(e.contains(says.unwrap_or_default()), "{nook:?}: {e}");
    }
}
