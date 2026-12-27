//! Checks a map against props that fill more than one sheet, as the packer does, in a process of its own: the props
//! can be added once.

use last_harvest_game::data::Card;
use last_harvest_game::detail::Detail;

#[test]
fn a_map_is_checked_against_props_on_the_second_sheet() {
    let props: Vec<_> = (0..60)
        .map(|i| Card {
            detail: Detail::HALF,
            worn: String::new(),
            name: format!("big{i}.prop.png"),
            text: format!("[big{i}]\n"),
            frame: [250; 2],
            sheet: [90, 60, 30, 255].repeat(250 * 250),
        })
        .collect();
    let notes = last_harvest_game::load_props_for_checks(&props);
    assert!(notes.is_empty(), "{notes:?}");
    let map = |spawn: &str| {
        let row = ".".repeat(40);
        let text = format!(
            "name Test\nsize 40 40\nspawn {spawn}\nhome 36 36\nground\n{}\nprops\nPROP_BIG0 1 1\nPROP_BIG59 20 1\n",
            [row.as_str(); 40].join("\n")
        );
        last_harvest_game::check_map_on_any_farm("test.map.txt", text)
    };
    assert!(map("32 32").is_ok(), "{:?}", map("32 32").err());
    assert!(map("28 8").is_err(), "the spawn is inside a prop");
}
