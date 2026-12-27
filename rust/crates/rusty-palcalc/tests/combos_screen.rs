//! Drives Combos By Child without a screen: opening it from the Tools menu with a real
//! click, picking the child by keyboard, the groups for a made-up world with one couple,
//! sorting, and what is kept when it opens again.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::Path;

use palcalc_data::GameData;
use rusty_palcalc::headless;
use rusty_palcalc::{LoadSave, ToolGroupItem, Tools};
use slint::{ComponentHandle, Model};

#[test]
fn combos_by_child() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("combos-screen");
    let folder = root.join("world");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("Level.sav"),
        common::savegame_common::worlds::couple_level("SheepBall", "PinkCat"),
    )
    .unwrap();
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = common::open(&data, &screen);
    let tools = app.ui.global::<Tools>();
    let groups = || -> Vec<ToolGroupItem> { tools.get_groups().iter().collect() };

    // A Pal the couple breeds.
    let db = GameData::embedded();
    let named = |name: &str| db.pal_by_internal_name(name).expect(name);
    let couple = [named("SheepBall"), named("PinkCat")];
    let row = db
        .breeding
        .iter()
        .find(|r| {
            r.parent1.pal != r.parent2.pal
                && couple.contains(&r.parent1.pal)
                && couple.contains(&r.parent2.pal)
        })
        .expect("the couple breeds something");
    let child = db.pal(row.child).name.clone();

    app.load_path(folder.to_str().unwrap());
    assert!(app.ui.global::<LoadSave>().get_has_save());
    screen.advance(1000);

    // Tools is the first button in the tab bar; this is its menu's second line.
    screen.press_tab();
    screen.type_text(" ");
    screen.advance(100);
    screen.click(1350.0, 108.0);
    screen.advance(100);
    assert!(tools.get_visible() && tools.get_by_child());
    assert!(!tools.get_working());
    assert!(tools.get_message().starts_with("Choose a Pal"));
    assert!(groups().is_empty());

    // The Child box has the keyboard: Enter opens its list, and Enter there picks the
    // first match.
    screen.press_enter();
    assert!(tools.get_child_open());
    let offered = tools.get_child_items().row_count();
    assert!(offered > 200, "{offered}");
    screen.type_text(&child.to_lowercase());
    assert!(tools.get_child_items().row_count() < offered);
    screen.press_enter();
    screen.advance(100);
    assert!(!tools.get_child_open());
    assert!(tools.get_visible());
    assert!(tools.get_child().ends_with(&child), "{}", tools.get_child());
    assert_eq!(tools.get_message(), "");

    let found = groups();
    assert_eq!(found[0].title, "Ready Now (1)");
    let ready = found[0].combos.row_data(0).unwrap();
    // Parents are in name order.
    assert_eq!(ready.parent1.pal.name, "Cattiva");
    assert_eq!(ready.parent2.pal.name, "Lamball");
    assert_eq!(ready.parent1.pal.gender, "♀");
    assert_eq!(ready.parent1.hint, "");
    assert!(!ready.parent2.pal.place.is_empty());
    assert!(ready.child_ivs.starts_with("HP "));
    let last = found.last().unwrap();
    assert!(
        last.title.starts_with("Neither Parent Owned ("),
        "{}",
        last.title
    );
    assert!(!last.combos.row_data(0).unwrap().parent1.hint.is_empty());

    // Sorting by name backwards turns the last group around.
    let names = |group: &ToolGroupItem| -> Vec<String> {
        let combos = group.combos.iter();
        combos
            .map(|c| format!("{} + {}", c.parent1.pal.name, c.parent2.pal.name))
            .collect()
    };
    tools.invoke_sort_picked(1);
    let forwards = names(groups().last().unwrap());
    tools.invoke_sort_picked(2);
    let mut backwards = names(groups().last().unwrap());
    assert_ne!(forwards, backwards);
    backwards.reverse();
    assert_eq!(forwards, backwards);

    // No Source Pals: nothing is ready once Run is pressed, for the same child.
    for (i, _) in tools.get_containers().iter().enumerate() {
        tools.invoke_container_clicked(i as i32);
    }
    assert_eq!(groups()[0].title, "Ready Now (1)");
    tools.invoke_run();
    assert_eq!(groups().len(), 1);
    assert!(groups()[0].title.starts_with("Neither Parent Owned ("));

    // Escape closes only the list first, then the window. Opening it again clears the
    // child and keeps the sort.
    tools.invoke_show_ivs_toggled();
    screen.press_enter();
    assert!(tools.get_child_open());
    screen.press_escape();
    screen.advance(100);
    assert!(!tools.get_child_open() && tools.get_visible());
    screen.press_escape();
    assert!(!tools.get_visible());
    tools.invoke_open_combos();
    assert_eq!(tools.get_child(), "");
    assert_eq!(tools.get_sort(), 2);
    assert!(tools.get_show_ivs());
    tools.invoke_close();
    // The other tool has its own Show IVs.
    tools.invoke_open_breedable();
    assert!(!tools.get_by_child() && !tools.get_show_ivs());
    assert_eq!(tools.get_message(), "");
    assert!(groups()[0].title.starts_with("Already Owned ("));
    app.flush();
}
