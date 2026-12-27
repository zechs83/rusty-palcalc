//! Drives Find All Breedable without a screen: opening it from the Tools menu with real
//! clicks, the groups for a made-up world with one couple, a search that shows only
//! what matches, and boxes of its own that change only the next Run (with the Run button
//! marked until then), never the Filters tab.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::Path;

use rusty_palcalc::headless;
use rusty_palcalc::{Filters, LoadSave, Solve, ToolGroupItem, Tools};
use slint::{ComponentHandle, Model};

#[test]
fn find_all_breedable() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("breedable-screen");
    let folder = root.join("world");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("Level.sav"),
        common::savegame_common::worlds::couple_level("SheepBall", "PinkCat"),
    )
    .unwrap();
    let folder = folder.to_str().unwrap().to_owned();
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = common::open(&data, &screen);
    let tools = app.ui.global::<Tools>();
    let groups = || -> Vec<ToolGroupItem> { tools.get_groups().iter().collect() };
    let titles = || -> Vec<String> { groups().iter().map(|g| g.title.to_string()).collect() };

    tools.invoke_open_breedable();
    assert!(!tools.get_visible(), "nothing to work with before a save");
    assert!(!tools.get_can_open());

    app.load_path(&folder);
    assert!(app.ui.global::<LoadSave>().get_has_save());
    assert!(tools.get_can_open());
    screen.advance(1000);

    // Tools is the first button in the tab bar; its menu's first line opens the window.
    screen.press_tab();
    screen.type_text(" ");
    screen.advance(100);
    screen.click(1350.0, 74.0);
    screen.advance(100);
    assert!(tools.get_visible());
    assert!(!tools.get_working());
    let first = titles();
    assert_eq!(first[0], "Already Owned (2)");
    assert!(first[1].starts_with("1 Step ("), "{first:?}");
    assert!(
        first.last().unwrap().starts_with("Not Reachable ("),
        "{first:?}"
    );
    let owned = groups()[0].cards.row_data(0).unwrap();
    assert!(!owned.owned.place.is_empty() && !owned.has_parents);
    assert!(owned.ivs.starts_with("HP "));
    let child = groups()[1].cards.row_data(0).unwrap();
    assert!(groups()[1].bred && child.has_parents);
    for parent in [&child.parent1, &child.parent2] {
        let gender = if parent.name == "Lamball" {
            "♂"
        } else {
            "♀"
        };
        assert_eq!(parent.gender, gender, "{}", parent.name);
        assert!(!parent.place.is_empty());
    }
    // Every Pal is listed once, whichever group it's in.
    let count =
        |groups: &[ToolGroupItem]| -> usize { groups.iter().map(|g| g.cards.row_count()).sum() };
    let total = count(&groups());
    assert!(total > 200, "{total}");

    // The search box has the keyboard; only matches stay, and their groups.
    let name = owned.name.to_string();
    screen.type_text(&name.to_lowercase());
    assert_eq!(tools.get_query(), name.to_lowercase());
    assert!(groups().iter().all(|g| {
        let mut cards = g.cards.iter();
        cards.all(|c| c.name.to_lowercase().contains(&name.to_lowercase()))
    }));
    assert_eq!(titles()[0], "Already Owned (1 of 2)");
    assert_eq!(tools.get_message(), "");
    screen.type_text("zzz");
    assert!(groups().is_empty());
    assert_eq!(tools.get_message(), "No Pals match your search.");
    for _ in 0..3 {
        screen.press_backspace();
    }
    assert_eq!(titles()[0], "Already Owned (1 of 2)");
    for _ in name.chars() {
        screen.press_backspace();
    }
    assert_eq!(titles(), first);
    assert_eq!(count(&groups()), total);
    assert_eq!(tools.get_message(), "");

    // Its own boxes: they change here, not on the Filters tab or in a search's settings,
    // and the answer waits for Run.
    let filters = app.ui.global::<Filters>();
    let (summary, reversers) = (
        filters.get_summary(),
        app.ui.global::<Solve>().get_reversers(),
    );
    assert!(!tools.get_outdated(), "just run");
    tools.invoke_reversers_toggled();
    assert!(tools.get_outdated());
    tools.invoke_reversers_toggled();
    assert!(!tools.get_outdated(), "back to what was run");
    for guild in tools.get_tree().iter().filter(|r| r.player < 0) {
        tools.invoke_tree_clicked(guild.guild, -1);
    }
    for (i, c) in tools.get_containers().iter().enumerate() {
        assert!(c.included);
        tools.invoke_container_clicked(i as i32);
    }
    tools.invoke_reversers_toggled();
    assert!(tools.get_summary().starts_with("0 of "));
    assert_eq!(filters.get_summary(), summary);
    assert_eq!(app.ui.global::<Solve>().get_reversers(), reversers);
    assert_eq!(titles(), first, "nothing changes before Run");
    assert!(tools.get_outdated());
    // Run works from the keyboard: it comes after the search and the two checkboxes.
    screen.press_tab();
    for _ in 0..4 {
        if tools.get_outdated() {
            screen.press_tab();
            screen.press_enter();
        }
    }
    assert!(!tools.get_outdated());
    assert_eq!(titles().len(), 1, "no Pals: nothing can be reached");
    assert_eq!(count(&groups()), total);

    // Escape closes it; opening again starts from the Filters tab's boxes, with no search.
    tools.invoke_searched("lam".into());
    screen.press_escape();
    assert!(!tools.get_visible());
    tools.invoke_open_breedable();
    assert_eq!(tools.get_query(), "");
    assert_eq!(tools.get_summary(), summary);
    assert_eq!(tools.get_reversers(), reversers);
    assert_eq!(titles(), first);
    app.flush();
}
