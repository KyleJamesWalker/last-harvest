//! Installs a pack's changes to the game's own sprites, in a process of its own: installing reads the game's data
//! once and for good.

use last_harvest_game::art::{self, ATLAS_H, ATLAS_W, Art, Stand};
use last_harvest_game::data::{self, Data, SpriteFiles};
use last_harvest_game::detail::Detail;
use last_harvest_game::{Depth, Outline};

const BODY: [u8; 4] = [0xC0, 0x30, 0x30, 255];
const SKY: [u8; 4] = [0x5A, 0x6E, 0x3C, 255];

fn frames(name: &str) -> &'static [Art] {
    art::ALL.iter().find(|(n, _)| *n == name).unwrap().1
}

fn pixels(a: Art) -> Vec<[u8; 4]> {
    let [x, y, w, h] = a.rect().map(usize::from);
    let px = art::pixels();
    (y..y + h)
        .flat_map(|row| (x..x + w).map(move |col| (row, col)))
        .map(|(row, col)| {
            let i = (row * ATLAS_W as usize + col) * 4;
            px[i..i + 4].try_into().unwrap()
        })
        .collect()
}

#[test]
fn a_packs_sprite_frames_stand_and_clear_colors_take_the_place_of_the_games() {
    let car = frames("CAR_H")[0];
    let (hay, tree) = (frames("HAY_STACK")[0], frames("DEAD_TREE")[0]);
    let house = frames("HOUSE")[0];
    let (house_rect, house_solid) = (house.rect(), house.solid());
    // Ten by six: the top row sky, the rest body.
    let car_frame: Vec<u8> = (0..6)
        .flat_map(|row| [if row == 0 { SKY } else { BODY }; 10])
        .flatten()
        .collect();
    let grass = frames("GRASS").len();
    let grass_rect = frames("GRASS")[0].rect();
    let leaf = [BODY; 16 * 16].concat();
    // One pixel of its own on the left, which is the car's right.
    let mut back = vec![0; 10 * 6 * 4];
    back[10 * 4..11 * 4].copy_from_slice(&[90, 60, 40, 255]);
    let (sign, sign_back) = (frames("SIGN")[1], frames("SIGN")[0].back());
    let sign_size = [sign.rect()[2], sign.rect()[3]].map(u32::from);
    let sign_pixels = (sign_size[0] * sign_size[1]) as usize;
    let notes = data::install(Data {
        atlas: Some(vec![0; (ATLAS_W * ATLAS_H * 4) as usize].into()),
        sprites: vec![
            SpriteFiles {
                name: "CAR_H".into(),
                frames: vec![([10, 6], car_frame)],
                stand: Some("prop 4".into()),
                clear: Some("#5A6E3C\n".into()),
                depth: Some("tops+sides".into()),
                outline: Some("full\n".into()),
                top: Some(([10, 4], [90, 60, 40, 255].repeat(40))),
                backs: vec![Some(([10, 6], back))],
                detail: None,
            },
            SpriteFiles {
                name: "SIGN".into(),
                backs: vec![None, Some((sign_size, BODY.repeat(sign_pixels)))],
                detail: Some(sign.detail().name().into()),
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "SIGN_LOW".into(),
                backs: vec![Some(([3, 3], BODY.repeat(9)))],
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "HOUSE".into(),
                stand: Some("slab 3".into()),
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "HAY_STACK".into(),
                frames: vec![([31, 20], BODY.repeat(31 * 20))],
                stand: Some("slab 3".into()),
                top: Some(([31, 1], SKY.repeat(31))),
                detail: Some("1\n".into()),
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "DEAD_TREE".into(),
                frames: vec![([8, 8], BODY.repeat(64))],
                detail: Some("0.5".into()),
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "STUMP".into(),
                detail: Some("3".into()),
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "NO_SUCH_SPRITE".into(),
                stand: Some("ground".into()),
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "GRASS".into(),
                frames: vec![([16, 16], vec![255; 16 * 16 * 4]); grass + 1],
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "CORN".into(),
                frames: vec![([16, 16], leaf.clone())],
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "PATH".into(),
                stand: Some("carve".into()),
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "BARREL".into(),
                top: Some(([1, 1], vec![255; 4])),
                ..SpriteFiles::default()
            },
            SpriteFiles {
                name: "BUSH".into(),
                outline: Some("thick".into()),
                ..SpriteFiles::default()
            },
        ],
        ..Data::default()
    })
    .unwrap();

    assert_eq!(car.rect()[2..], [10, 6], "the pack's frame is drawn");
    assert_eq!(pixels(car)[0], SKY);
    assert_eq!(pixels(car)[15], BODY);
    assert_eq!(car.stand(), Some(Stand::Prop { depth: 4.0 }));
    let style = car.style();
    assert_eq!(
        (style.depth(), style.outline()),
        (Depth::TopsSides, Outline::Full)
    );
    let strip = car.top().unwrap();
    assert_eq!(strip.rect()[2..], [10, 4]);
    assert_eq!(pixels(strip)[39], [90, 60, 40, 255]);
    assert_eq!(house.style().outline(), Outline::None, "left as the game's");
    let solid = car.solid();
    assert_ne!(solid, car, "the 3D view stands a copy");
    assert_eq!(solid.rect()[2..], [10, 6]);
    assert!(pixels(solid)[..10].iter().all(|p| p[3] == 0), "without sky");
    assert_eq!(pixels(solid)[15], BODY);

    let behind = pixels(car.back().unwrap());
    assert!(
        behind[..10].iter().all(|p| p[3] == 0),
        "the solid's outline"
    );
    assert_eq!(behind[10..12], [[90, 60, 40, 255], BODY]);
    assert_eq!(hay.back(), None, "a redrawn frame has none of the game's");
    assert_eq!(frames("SIGN")[0].back(), sign_back, "left as the game's");
    let behind = frames("SIGN")[1].back().unwrap();
    assert_eq!(behind.rect()[2..], sign.rect()[2..]);

    assert_eq!((car.detail(), car.w()), (Detail::HALF, 10.0));
    assert_eq!(
        (hay.detail(), hay.w(), hay.h()),
        (Detail::PLAIN, 15.5, 10.0)
    );
    assert_eq!(hay.solid().detail(), Detail::PLAIN);
    assert_eq!(hay.top().map(|t| t.rect()[2]), Some(31));
    assert_eq!((tree.detail(), tree.w()), (Detail::HALF, 8.0));

    assert_eq!(
        house.stand(),
        Some(Stand::Slab {
            height: 3.0,
            lift: 0.0
        })
    );
    assert_eq!(
        (house.rect(), house.solid()),
        (house_rect, house_solid),
        "a stand alone keeps the game's frames"
    );

    assert!(
        frames("CORN").iter().all(|&a| pixels(a) == [BODY; 256]),
        "a pack's one frame stands for however many the game picks between"
    );

    let said = |what: &str| notes.iter().any(|n| n.starts_with(what));
    assert!(
        said("sprites/NO_SUCH_SPRITE: the game has no sprite"),
        "{notes:?}"
    );
    assert!(said("sprites/GRASS: the game's has"), "{notes:?}");
    assert!(said("sprites/PATH: stand.txt is"), "{notes:?}");
    assert!(said("sprites/BUSH: outline.txt: outline is"), "{notes:?}");
    assert!(said("sprites/BARREL: a top strip is"), "{notes:?}");
    assert!(said("sprites/SIGN_LOW: back0.png is the size"), "{notes:?}");
    assert!(said("sprites/STUMP: detail.txt: a detail is"), "{notes:?}");
    assert_eq!(notes.len(), 7, "{notes:?}");
    assert_eq!(frames("GRASS")[0].rect(), grass_rect, "left as it was");
    assert!(data::fingerprint().is_some());
}
