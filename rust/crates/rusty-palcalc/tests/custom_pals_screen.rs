//! Adds custom Pals in the Save Inspector without a screen: making a container, a Pal with
//! real typing, a breeding search that uses it, a waiting search that keeps the Pals it
//! was added with, and what comes back after a restart.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::Path;

use palcalc_app::custom_pals::{CUSTOM_PALS_FILE, CustomPalsFile};
use palcalc_app::saved_paths::OLDER_CUSTOM_PALS_NOTE;
use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background};
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{Dashboard, Dialog, Inspector, LoadSave, Nav, Solve, Target};
use slint::{ComponentHandle, Model};

/// The slots of the container on screen: the Pal's name, "?" without one, and "+".
fn slots(app: &App) -> Vec<String> {
    let tabs = app.ui.global::<Inspector>().get_tabs();
    assert_eq!(tabs.row_count(), 1);
    let slots = tabs.row_data(0).unwrap().slots;
    let text = |slot: rusty_palcalc::SlotItem| match slot.pal {
        _ if slot.add => "+".to_owned(),
        -1 => "?".to_owned(),
        _ => slot.name.to_string(),
    };
    slots.iter().map(text).collect()
}

fn row(app: &App, start: &str) -> Option<i32> {
    let rows = app.ui.global::<Inspector>().get_rows();
    let at = rows.iter().position(|r| r.label.starts_with(start));
    at.map(|i| i as i32)
}

fn open(data: &Path, folder: &str, screen: &Screen) -> App {
    let app = common::open_with(data, screen, Background::InlineHoldSearch);
    app.load_path(folder);
    app.ui.global::<Nav>().invoke_select_tab(4);
    screen.advance(1000);
    app
}

#[test]
fn custom_pals() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("custom-pals-screen");
    let data = root.join("data");
    let file = data.join(CUSTOM_PALS_FILE);
    let folder = common::world(&root.join("worlds"));
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = open(&data, &folder, &screen);
    let g = app.ui.global::<Inspector>();
    let dialog = app.ui.global::<Dialog>();
    let catalogs = Catalogs::new(GameData::embedded());
    let anubis = common::species(&catalogs, "Anubis");
    g.invoke_open();
    screen.advance(100);
    let own = g.get_pals().row_count();
    assert_eq!(g.get_status(), format!("{own} Pals in this save"));
    assert!(row(&app, "Custom Containers").is_none());
    assert!(g.get_pals().iter().all(|p| !p.name.starts_with("Anubis")));

    // A name is asked for, and then the new container is on screen, empty.
    // (the window is built by the first click, and its Pal box takes the keyboard then)
    screen.click(700.0, 850.0);
    screen.advance(100);
    screen.click(220.0, 807.0);
    screen.advance(100);
    screen.type_text("Wanted");
    screen.press_enter();
    screen.advance(100);
    assert!(!dialog.get_visible() && g.get_custom());
    assert!(row(&app, "Custom Containers (0)").is_some());
    let wanted = row(&app, "Wanted (0)").unwrap();
    assert!(g.get_rows().row_data(wanted as usize).unwrap().selected);
    assert_eq!(slots(&app), ["+"]);
    // The same name again isn't taken.
    g.invoke_new_container();
    dialog.invoke_name_edited(" wanted ".into());
    assert!(!dialog.get_can_save());
    dialog.invoke_cancel();

    // + adds a Pal, and its Pal box has the keyboard.
    screen.click(413.0, 295.0);
    screen.advance(100);
    assert!(g.get_editor_open() && g.get_editing() == 0);
    assert_eq!(slots(&app), ["?", "+"]);
    assert!(!g.get_editor_note().is_empty(), "it has no species yet");
    assert_eq!(g.get_status(), format!("{own} Pals in this save"));
    screen.press_enter();
    screen.advance(100);
    assert_eq!(g.get_open_picker(), 9);
    screen.type_text("Anubis");
    screen.press_enter();
    screen.advance(100);
    assert_eq!(slots(&app), ["Anubis ♂", "+"]);
    assert_eq!(g.get_chosen().row_data(9).unwrap(), "Anubis");
    assert_eq!(g.get_editor_note(), "");
    assert_eq!(
        g.get_status(),
        format!("{own} Pals in this save, and 1 custom")
    );
    g.invoke_own_gender_picked(1);
    assert_eq!(slots(&app), ["Anubis ♀", "+"]);
    // IVs: a number that can't be is pointed out, and isn't kept.
    g.invoke_own_iv_edited(0, "90".into());
    g.invoke_own_iv_edited(0, "900".into());
    assert!(!g.get_editor_note().is_empty());
    g.invoke_own_iv_edited(0, "95".into());
    assert_eq!(g.get_editor_note(), "");
    // A passive and an attack. The other boxes no longer offer them.
    for which in [10, 14] {
        g.invoke_picker_opened(which + 1);
        let offered = g.get_picker_items().row_count();
        let first = g.get_picker_items().row_data(0).unwrap();
        g.invoke_picked(which, first.index);
        assert_eq!(
            g.get_chosen().row_data(which as usize).unwrap(),
            first.label
        );
        g.invoke_picker_opened(which + 1);
        assert_eq!(g.get_picker_items().row_count(), offered - 1);
    }
    g.invoke_picker_dismissed();
    assert!(g.get_chosen().iter().take(9).all(|name| name.is_empty()));

    // The search finds it, and stays when Pals are added.
    g.invoke_picked(0, anubis);
    g.invoke_iv_edited(0, "95".into());
    assert_eq!(row(&app, "All matches (1)"), Some(0));
    assert!(row(&app, "Wanted (1)").is_some());
    g.invoke_add_pal();
    assert_eq!(g.get_editing(), 1);
    assert_eq!(row(&app, "All matches (1)"), Some(0));
    g.invoke_remove_pal();
    assert!(!g.get_editor_open());
    assert_eq!(slots(&app), ["Anubis ♀", "+"]);
    // In the list of matches, a click opens it in the editor too.
    g.invoke_row_clicked(0);
    assert!(!g.get_custom());
    let found = g.get_pals().row_data(0).unwrap();
    assert!(found.place.contains("Wanted"));
    g.invoke_pal_clicked(found.pal);
    assert!(g.get_editor_open() && !g.get_details_open());
    assert_eq!(g.get_selected(), found.pal);
    assert_eq!(g.get_own_iv_hp(), "95");
    g.invoke_pal_clicked(found.pal);
    assert!(!g.get_editor_open());
    g.invoke_reset();
    // One of the save's own shows its details instead.
    g.invoke_pal_clicked(0);
    assert!(g.get_details_open() && !g.get_editor_open());
    g.invoke_close();

    // It's in the file, and the save's own list doesn't have it.
    screen.advance(1000);
    let saved = CustomPalsFile::from_json(&std::fs::read(&file).unwrap()).unwrap();
    let made = &saved.worlds[0].containers[0];
    assert_eq!((made.name.as_str(), made.pals.len()), ("Wanted", 1));
    assert_eq!((made.pals[0].iv_hp, made.pals[0].female), (95, true));
    assert_eq!(app.ui.global::<LoadSave>().get_rows().row_count(), own);

    // A breeding search uses it. One that was already waiting still has it after it's
    // deleted; one added later doesn't.
    let target = app.ui.global::<Target>();
    let solve = app.ui.global::<Solve>();
    let dash = app.ui.global::<Dashboard>();
    solve.invoke_box_edited(0, "1".into());
    solve.invoke_box_edited(1, "0".into());
    dash.invoke_new_target();
    target.invoke_species_picked(common::species(&catalogs, "Lamball"));
    dash.invoke_new_target();
    target.invoke_species_picked(anubis);
    dash.invoke_queue_all();
    g.invoke_open();
    g.invoke_row_clicked(row(&app, "Wanted").unwrap());
    g.invoke_delete_container();
    assert!(dialog.get_visible());
    dialog.invoke_confirm();
    assert!(row(&app, "Custom Containers").is_none() && g.get_all());
    g.invoke_close();
    assert!(app.finish_search());
    assert!(app.finish_search());
    let results = common::results(&app);
    assert!(!results.is_empty(), "{}", solve.get_outcome());
    solve.invoke_run();
    assert!(app.finish_search());
    assert!(common::results(&app).is_empty(), "the Pal is gone");
    screen.advance(1000);

    // Made again, with a second container, and searched.
    g.invoke_open();
    for name in ["Later", "Also"] {
        g.invoke_new_container();
        dialog.invoke_name_edited(name.into());
        dialog.invoke_save();
    }
    g.invoke_add_pal();
    g.invoke_picked(9, anubis);
    // Renaming keeps it on screen, and its Pal in the editor.
    g.invoke_rename_container();
    dialog.invoke_name_edited("Zoo".into());
    dialog.invoke_save();
    assert!(g.get_custom() && g.get_editor_open());
    assert_eq!(g.get_editor_container(), "Zoo");
    assert_eq!(slots(&app), ["Anubis ♂", "+"]);
    assert!(row(&app, "Later (0)") < row(&app, "Zoo (1)"), "by name");
    g.invoke_close();
    solve.invoke_run();
    assert!(app.finish_search());
    let results = common::results(&app);
    assert!(!results.is_empty());
    let outcome = solve.get_outcome();
    screen.advance(1000);
    drop((g, dialog, target, solve, dash));
    drop(app);

    // After a restart it's all there, and the paths aren't called old.
    let app = open(&data, &folder, &screen);
    app.ui.global::<Dashboard>().invoke_select_card(1);
    assert_eq!(common::results(&app), results);
    assert_eq!(app.ui.global::<Solve>().get_outcome(), outcome);
    let g = app.ui.global::<Inspector>();
    g.invoke_open();
    g.invoke_row_clicked(row(&app, "Zoo (1)").unwrap());
    g.invoke_custom_clicked(0);
    g.invoke_own_iv_edited(2, "7".into());
    g.invoke_close();
    screen.advance(1000);
    drop(g);
    drop(app);

    // Changed since: the paths say so.
    let app = open(&data, &folder, &screen);
    app.ui.global::<Dashboard>().invoke_select_card(1);
    let outcome = app.ui.global::<Solve>().get_outcome();
    assert!(outcome.contains(OLDER_CUSTOM_PALS_NOTE), "{outcome}");
    drop(app);

    // A file that can't be read is kept, and the save still loads.
    std::fs::write(&file, "not json").unwrap();
    let app = open(&data, &folder, &screen);
    let kept = data.join("custom-pals.bad.json");
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "not json");
    let g = app.ui.global::<Inspector>();
    g.invoke_open();
    assert_eq!(g.get_status(), format!("{own} Pals in this save"));
    drop(g);
    drop(app);
    std::fs::remove_dir_all(&data).unwrap();
}
