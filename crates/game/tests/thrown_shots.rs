//! Installs a pack whose zombies throw a shot of the pack's own, as the app does at start-up.

use last_harvest_game::data::{self, Card, Data};
use last_harvest_game::{kill_sounds, table_with};

fn card(name: &str, text: &str, [fw, fh]: [u32; 2], down: u32) -> Card {
    Card {
        detail: last_harvest_game::detail::Detail::HALF,
        worn: String::new(),
        name: name.into(),
        text: text.into(),
        frame: [fw, fh],
        sheet: vec![255; (fw * fh * down * 4) as usize],
    }
}

#[test]
fn a_card_may_name_its_packs_own_shot_but_not_one_nobody_has() {
    let thrower = |id: &str, shot: &str| {
        let text = format!("[{id}]\nname Thrower\nranged 80\nshot {shot}\n");
        card(&format!("{id}.enemy.png"), &text, [16, 16], 3 * 5)
    };
    let effects = table_with(
        "effects.txt",
        last_harvest_game::built_in_table("effects.txt").unwrap(),
        "[thorn]\nart PROP_THORN\nfps 8\n",
    )
    .unwrap();
    let notes = data::install(Data {
        cards: vec![thrower("thrower", "thorn"), thrower("typo", "thron")],
        props: vec![card("thorn.prop.png", "[thorn]\nframes 1\n", [12, 4], 1)],
        effects: Some(effects),
        ..Data::default()
    })
    .unwrap();
    assert_eq!(
        notes,
        ["typo.enemy.png: shot thron: no [thron] in effects.txt"]
    );
    assert!(kill_sounds().any(|s| s == "kill-thrower"));
    assert!(!kill_sounds().any(|s| s == "kill-typo"));
    assert!(data::problems().is_none(), "{:?}", data::problems());
}
