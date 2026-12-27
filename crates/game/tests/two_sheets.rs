//! Installs more art than the packed sheet has room for, in a process of its own: installing reads the game's data
//! once and for good.

use last_harvest_game::art::{self, ATLAS_H, ATLAS_W};
use last_harvest_game::data::{self, Card, Data};
use last_harvest_game::detail::Detail;

const PROPS: u8 = 60;
const SIDE: u32 = 250;

fn color(i: u8) -> [u8; 4] {
    [i, 255 - i, 40, 255]
}

#[test]
fn what_the_packed_sheet_cannot_hold_goes_on_a_second() {
    let props = (0..PROPS)
        .map(|i| Card {
            detail: Detail::HALF,
            worn: String::new(),
            name: format!("big{i}.prop.png"),
            text: format!("[big{i}]\n"),
            frame: [SIDE; 2],
            sheet: color(i).repeat((SIDE * SIDE) as usize),
        })
        .collect();
    let notes = data::install(Data {
        atlas: Some(vec![0; art::SHEET].into()),
        props,
        ..Data::default()
    })
    .unwrap();
    assert!(notes.is_empty(), "{notes:?}");
    let px = art::pixels();
    assert_eq!(px.len(), 2 * art::SHEET);
    let named = last_harvest_game::named_props();
    let mut on = [0; 2];
    for i in 0..PROPS {
        let name = format!("PROP_BIG{i}");
        let prop = named.iter().find(|p| p.name == name).unwrap();
        let [x, y, w, h] = prop.frames[0].rect().map(u32::from);
        assert_eq!([w, h], [SIDE; 2]);
        assert_eq!(y / ATLAS_H, (y + h - 1) / ATLAS_H, "on one sheet");
        on[(y / ATLAS_H) as usize] += 1;
        for row in y..y + h {
            let at = ((row * ATLAS_W + x) * 4) as usize;
            let line = &px[at..at + (w * 4) as usize];
            assert!(line.as_chunks().0.iter().all(|p| *p == color(i)), "big{i}");
        }
    }
    assert!(on[0] > 0 && on[1] > 0, "{on:?}");
}
