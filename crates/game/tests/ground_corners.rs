//! An edge's corner pieces on a hand-made map, in both views, in a process of its own: the ground a map paints is one
//! for the whole process.

use last_harvest_game::{
    MapSource, Shape, Showcase, art, art::Art, built_in_table, set_map_ground,
};

const TILE: f32 = 16.0;

/// A 20 by 14 map of `sea`, but for dirt at `land` and `w` at `joined`.
fn show(land: &[[usize; 2]], joined: &[[usize; 2]]) -> Showcase {
    let rows: String = (0..14)
        .map(|y| {
            let row: String = (0..20)
                .map(|x| match [x, y] {
                    at if land.contains(&at) => '.',
                    at if joined.contains(&at) => 'w',
                    _ => '~',
                })
                .collect();
            row + "\n"
        })
        .collect();
    let map = format!("name Sea\nsize 20 14\nspawn 9 8\nhome 10 8\nground\n{rows}props\n");
    let mut s = Showcase::new(7);
    s.show_map(Some(&MapSource::parse(&map).unwrap())).unwrap();
    s
}

/// Where each of `frames` lies on the map, and which one, as the map draws them.
fn flat(s: &Showcase, frames: &[Art]) -> Vec<([usize; 2], usize)> {
    let mut c = Default::default();
    s.plan(&mut c, [0.0, 0.0], 1.0);
    c.shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Art { art, x, y, .. } => Some((
                [x, y].map(|v| (v / TILE) as usize),
                frames.iter().position(|f| f == art)?,
            )),
            _ => None,
        })
        .collect()
}

/// The same in the 2.5D view, checking that each lies on its tile's own corners and comes after the tile.
fn deep(s: &Showcase, frames: &[Art]) -> Vec<([usize; 2], usize)> {
    let uv = |a: Art| {
        let [x, y, w, h] = a.rect().map(f32::from);
        let (aw, ah) = (art::ATLAS_W as f32, art::ATLAS_H as f32);
        [x / aw, y / ah, (x + w) / aw, (y + h) / ah]
    };
    let cards = s.top().cards.unwrap();
    let mut seen = Vec::new();
    for (i, card) in cards.cards.iter().enumerate() {
        let Some(k) = frames.iter().position(|f| uv(*f) == card.uv) else {
            continue;
        };
        let tile = cards
            .cards
            .iter()
            .position(|c| art::SOIL.iter().any(|a| uv(*a) == c.uv) && c.corners == card.corners);
        assert!(tile.expect("a tile under it") < i);
        let at = card.corners[0];
        seen.push(([at.x as usize, at.z as usize], k));
    }
    seen
}

#[test]
fn an_inner_corner_shows_its_piece_in_both_views_and_open_sea_none() {
    let sea = "\n[~]\nart SOIL\nedge PATH w\ncorner GRASS\n[w]\nart SOIL\n";
    let own = built_in_table("ground.txt").unwrap();
    set_map_ground(&format!("{own}{sea}")).unwrap();
    let (edges, corners) = (&art::PATH[..], &art::GRASS[..]);

    let open = show(&[], &[[9, 5]]);
    assert!(flat(&open, edges).is_empty() && flat(&open, corners).is_empty());
    assert!(deep(&open, edges).is_empty() && deep(&open, corners).is_empty());

    let island = show(&[[9, 5]], &[]);
    let around = [([8, 6], 0), ([8, 4], 1), ([10, 4], 2), ([10, 6], 3)];
    let four = show(&[[8, 4], [10, 4], [8, 6], [10, 6]], &[]);
    let middle = [0, 1, 2, 3].map(|k| ([9, 5], k));
    let bay = show(&[[9, 5], [10, 4]], &[]);
    let turn = [([10, 5], 0), ([9, 4], 0)];
    for view in [flat, deep] {
        let mut seen = view(&island, corners);
        seen.sort_by_key(|s| s.1);
        assert_eq!(seen, around);
        assert_eq!(view(&island, edges).len(), 4);

        let mut seen = view(&four, corners);
        seen.retain(|s| s.0 == [9, 5]);
        assert_eq!(seen, middle, "one cell takes all four");

        let seen = view(&bay, corners);
        assert!(turn.iter().all(|(at, _)| !seen.iter().any(|s| s.0 == *at)));
        assert_eq!(seen.len(), 6, "none where the edge turns: {seen:?}");
    }

    set_map_ground(&format!("{own}{}", sea.replace("corner GRASS\n", ""))).unwrap();
    let plain = show(&[[9, 5]], &[]);
    for view in [flat, deep] {
        assert_eq!(view(&plain, edges).len(), 4, "an edge alone is as it was");
        assert!(view(&plain, corners).is_empty());
    }
}
