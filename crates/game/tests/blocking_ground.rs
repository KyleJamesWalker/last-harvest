//! Ground that blocks, as a pack's `ground.txt` brings it to hand-made maps and random farms, in a process of its own:
//! the ground a map paints is one for the whole process.

use last_harvest_game::{MapSource, built_in_table, check_map, set_farm, set_map_ground};

/// A 20 by 14 map all of `.`, but for row or column rules of deep water.
fn map(wet: impl Fn(usize, usize) -> bool) -> String {
    let rows: String = (0..14)
        .map(|y| {
            let row: String = (0..20).map(|x| if wet(x, y) { '~' } else { '.' }).collect();
            row + "\n"
        })
        .collect();
    format!("name Sea\nsize 20 14\nspawn 4 6\nhome 15 6\nground\n{rows}props\n")
}

#[test]
fn a_map_or_a_farm_with_ground_that_blocks_plays_only_where_home_can_be_reached() {
    let own = built_in_table("ground.txt").unwrap();
    let deep = "\n[~]\nname Deep water\nart FIRE\nblocks yes\nfps 4\nedge PATH ,\n";
    set_map_ground(&format!("{own}{deep}")).unwrap();
    let check = |text: String| check_map("sea.map.txt", text).map(|_| ());

    let sea = |x: usize, y: usize| x < 2 || y < 2 || x > 17 || y > 11;
    assert_eq!(check(map(sea)), Ok(()), "an island in a sea");
    let cut = check(map(|x, _| x == 10)).unwrap_err();
    assert!(cut.contains("no way from the spawn to home"), "{cut}");
    assert_eq!(check(map(|x, y| x == 10 && y != 3)), Ok(()), "by a ford");
    let under = check(map(|x, y| (x, y) == (4, 6))).unwrap_err();
    assert!(
        under.contains("the spawn at 4 6") && under.contains("ground that blocks"),
        "{under}"
    );

    let farm = built_in_table("farm.txt").unwrap();
    let ponds = farm
        .replace("plain s 1 p 1", "plain ~ 1")
        .replace("crops c 2", "crops");
    assert_ne!(ponds, farm);
    set_farm(&ponds).unwrap();
    for seed in 0..20 {
        let src = MapSource::random("Ponds", [72, 54], seed);
        assert!(src.ground.contains(&b'~'), "seed {seed} has a pond");
        assert_eq!(check(src.to_text()), Ok(()), "seed {seed}");
    }
}
