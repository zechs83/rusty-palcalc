//! Drives the Save Inspector without a screen: opening it from the Tools menu, the
//! container list, a container's slots, a search with real clicks and typing, All matches,
//! a Pal's details, and the Pal Location window over it.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::Path;

use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::headless;
use rusty_palcalc::{Inspector, Places, Target};
use slint::{ComponentHandle, Model};

#[test]
fn save_inspector() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("inspector-screen");
    let data = root.join("data");
    let folder = common::world(&root.join("worlds"));
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = common::open(&data, &screen);
    let g = app.ui.global::<Inspector>();
    g.invoke_open();
    assert!(!g.get_visible(), "nothing to look at before a save");

    app.load_path(&folder);
    screen.advance(1000);
    // The Tools menu's third line.
    screen.press_tab();
    screen.type_text(" ");
    screen.advance(100);
    screen.click(1350.0, 142.0);
    screen.advance(100);
    assert!(g.get_visible());
    let labels = || -> Vec<String> { g.get_rows().iter().map(|r| r.label.to_string()).collect() };
    let total = g.get_pals().row_count();
    assert!(g.get_all() && total > 2);
    assert_eq!(labels()[0], format!("All Pals ({total})"));
    assert_eq!(g.get_status(), format!("{total} Pals in this save"));
    assert!(!g.get_searching() && g.get_message().is_empty());

    // Every container's Pals together are all of them, each in one slot.
    let containers: Vec<i32> = (g.get_rows().iter().enumerate())
        .filter(|(i, r)| *i > 0 && !r.group)
        .map(|(i, _)| i as i32)
        .collect();
    assert!(containers.len() > 2, "{:?}", labels());
    let mut seen = Vec::new();
    for &row in &containers {
        g.invoke_row_clicked(row);
        assert!(!g.get_all() && g.get_rows().row_data(row as usize).unwrap().selected);
        for tab in g.get_tabs().iter() {
            assert_eq!(tab.slots.row_count() % tab.columns as usize, 0);
            seen.extend(tab.slots.iter().map(|s| s.pal).filter(|p| *p >= 0));
        }
        screen.advance(50);
    }
    seen.sort_unstable();
    assert_eq!(seen, (0..total as i32).collect::<Vec<_>>());

    // A guild's line folds what's under it, without changing what's shown.
    let before = labels();
    let guild = g.get_rows().iter().position(|r| r.group).unwrap() as i32;
    g.invoke_row_clicked(guild);
    assert!(labels().len() < before.len());
    g.invoke_row_clicked(guild);
    assert_eq!(labels(), before);
    g.invoke_row_clicked(0);
    screen.advance(50);

    // The Pal box has the keyboard: Enter opens its list, and Enter again takes the first.
    g.invoke_close();
    g.invoke_open();
    screen.advance(100);
    let first = g.get_pals().row_data(0).unwrap();
    let species = first.name.rsplit_once(' ').unwrap().0.to_owned();
    screen.press_enter();
    screen.advance(100);
    assert_eq!(g.get_open_picker(), 0);
    let all = g.get_picker_items().row_count();
    screen.type_text(&species);
    assert!(g.get_picker_items().row_count() < all);
    screen.press_enter();
    screen.advance(100);
    assert_eq!(g.get_open_picker(), -1);
    assert_eq!(g.get_chosen().row_data(0).unwrap(), species);
    let found = g.get_pals().row_count();
    assert!(found >= 1 && found < total);
    assert!(g.get_pals().iter().all(|p| p.name.starts_with(&species)));
    assert_eq!(labels()[0], format!("All matches ({found})"));
    // The Target tab's own Pal picker isn't touched.
    assert_eq!(app.ui.global::<Target>().get_species_query(), "");

    // The list says what each passive does, on hover.
    for pal in g.get_pals().iter() {
        assert_eq!(pal.passives.is_empty(), pal.passives_tip.is_empty());
    }

    // A real click on the first match shows its details; the pin shows its place.
    screen.click(900.0, 298.0);
    assert_eq!(g.get_selected(), g.get_pals().row_data(0).unwrap().pal);
    let details = g.get_details();
    assert!(details.name.starts_with(&species) && details.about.starts_with("Level "));
    screen.advance(100);
    g.invoke_show_place();
    let places = app.ui.global::<Places>();
    assert!(places.get_visible());
    assert_eq!(places.get_pals().row_data(0).unwrap().place, details.place);
    screen.advance(100);
    screen.press_escape();
    screen.advance(100);
    assert!(!places.get_visible() && g.get_visible(), "only one closed");
    let selected = g.get_selected();
    g.invoke_pal_clicked(selected);
    assert_eq!(g.get_selected(), -1, "a second click closes them");

    // In a container, the others fade and its line counts the matches.
    for &row in &containers {
        g.invoke_row_clicked(row);
        for slot in g
            .get_tabs()
            .iter()
            .flat_map(|t| t.slots.iter().collect::<Vec<_>>())
        {
            assert_eq!(
                slot.pal >= 0 && !slot.faded,
                slot.name.starts_with(&species)
            );
        }
    }
    g.invoke_row_clicked(0);

    // Passives and attacks list everything and can be cleared.
    let catalogs = Catalogs::new(GameData::embedded());
    g.invoke_picker_opened(1);
    assert_eq!(g.get_picker_items().row_count(), catalogs.passives.len());
    g.invoke_picker_opened(5);
    assert!(g.get_picker_items().row_count() > catalogs.attacks.len());
    g.invoke_picker_dismissed();
    // A chosen passive's box says what it does; the other boxes have nothing to say.
    let described = |which: usize| {
        !g.get_chosen_descriptions()
            .row_data(which)
            .unwrap()
            .is_empty()
    };
    g.invoke_picked(1, 0);
    assert!(described(1) && !described(0) && !described(2));
    g.invoke_cleared(1);
    assert!(!described(1));
    g.invoke_picked(5, 0);
    assert!(!g.get_chosen().row_data(5).unwrap().is_empty());
    g.invoke_cleared(5);
    g.invoke_cleared(0);
    assert_eq!(g.get_pals().row_count(), total);

    // IVs: a number that can't be is pointed out and asks for nothing.
    g.invoke_iv_edited(0, "150".into());
    assert!(g.get_status_warns() && g.get_pals().row_count() == total);
    g.invoke_iv_edited(0, "100".into());
    g.invoke_iv_edited(1, "100".into());
    g.invoke_picked(1, 0);
    assert_eq!(g.get_pals().row_count(), 0);
    assert_eq!(g.get_status(), "No matches found");
    assert_eq!(g.get_message(), "No matches found");
    g.set_iv_hp("100".into());
    g.invoke_reset();
    assert_eq!(g.get_iv_hp(), "");
    assert_eq!(g.get_pals().row_count(), total);
    assert!(!g.get_searching() && !g.get_status_warns());

    screen.press_escape();
    screen.advance(100);
    assert!(!g.get_visible());
    std::fs::remove_dir_all(&data).unwrap();
}
