//! Installs detailed cards the way the app does at start-up, in a process of its own: installing reads the game's
//! data once and for good.

use last_harvest_game::art::{self, Art};
use last_harvest_game::data::{self, Card, Data};
use last_harvest_game::detail::Detail;

/// A card of `side`-pixel frames, `texels` to a game pixel on `grid`, opaque all over, three across and five down.
fn card(name: &str, text: &str, side: u32, (texels, grid): (u8, u8)) -> Card {
    Card {
        detail: Detail { texels, grid },
        worn: String::new(),
        name: name.into(),
        text: text.into(),
        frame: [side, side],
        sheet: vec![255; (side * 3 * side * 5 * 4) as usize],
    }
}

#[test]
fn a_detailed_card_draws_its_full_pixels_at_a_plain_cards_size() {
    let cards = vec![
        card("ghost.enemy.png", "[ghost]\nname Ghost\n", 128, (2, 1)),
        card("fiend.enemy.png", "[fiend]\nname Fiend\n", 128, (2, 2)),
        card("fine.enemy.png", "[fine]\nname Fine\n", 64, (8, 2)),
        card("big.enemy.png", "[big2]\nname Too big\n", 128, (1, 1)),
    ];
    let players = vec![card("jo.player.png", "[jo]\nname Jo\n", 64, (4, 1))];
    let notes = data::install(Data {
        cards,
        players,
        ..Data::default()
    })
    .unwrap();
    assert_eq!(
        notes.len(),
        2,
        "128 pixels is past 64 game pixels at one each, and a card's detail stops at 2: {notes:?}"
    );
    assert!(notes[0].starts_with("fine.enemy.png"), "{notes:?}");
    assert!(notes[1].starts_with("big.enemy.png"), "{notes:?}");
    // The player card's frames come last.
    let jo = Art((art::count() - 1) as u16);
    assert_eq!(
        (jo.texels(), jo.rect()[2], jo.w(), jo.h()),
        (4, 64, 16.0, 16.0)
    );
    for (back, grid) in [(16, 2), (31, 1)] {
        let a = Art((art::count() - back) as u16);
        assert_eq!(a.detail(), Detail { texels: 2, grid });
        assert_eq!((a.rect()[3], a.w()), (128, 64.0), "either grid, one size");
    }
}
