//! Makes a blank save without a screen: naming it, adding a Pal by hand, breeding from it,
//! switching to a real save and back, a restart, and removing it.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::Path;

use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::app::App;
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{Dashboard, Dialog, Inspector, LoadSave, Nav, Solve, Target};
use slint::{ComponentHandle, Model};

fn choice(app: &App, label: &str) -> Option<i32> {
    let choices = app.ui.global::<LoadSave>().get_choices();
    let at = choices.iter().position(|c| c.label == label);
    at.map(|i| i as i32)
}

fn open(data: &Path, screen: &Screen) -> App {
    let app = common::open(data, screen);
    screen.advance(100);
    app
}

#[test]
fn blank_save() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("blank-save-screen");
    let data = root.join("data");
    let folder = common::world(&root.join("worlds"));
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = open(&data, &screen);
    let load = app.ui.global::<LoadSave>();
    let dialog = app.ui.global::<Dialog>();
    let g = app.ui.global::<Inspector>();
    let solve = app.ui.global::<Solve>();
    let dash = app.ui.global::<Dashboard>();
    let catalogs = Catalogs::new(GameData::embedded());

    // Named, it's the save on screen. There's nothing in it to list or export.
    load.invoke_new_blank_save();
    screen.advance(100);
    screen.type_text("Console");
    screen.press_enter();
    screen.advance(100);
    assert!(load.get_has_save() && load.get_blank() && !load.get_can_export());
    assert_eq!(load.get_world_name(), "Console");
    assert_eq!(load.get_load_label(), "Reload");
    assert_eq!(load.get_selected_choice(), choice(&app, "Console").unwrap());
    let shown = choice(&app, "Console").unwrap() as usize;
    let detail = load.get_choices().row_data(shown).unwrap().detail;
    assert!(detail.starts_with("Blank save"), "{detail}");
    load.invoke_new_blank_save();
    dialog.invoke_name_edited("console".into());
    assert!(!dialog.get_can_save(), "one of each name");
    dialog.invoke_cancel();

    // A Pal added by hand, and a search that uses it.
    let counts = load.get_counts_line();
    g.invoke_open();
    assert!(g.get_visible() && g.get_message().contains("custom container"));
    g.invoke_new_container();
    dialog.invoke_name_edited("Mine".into());
    dialog.invoke_save();
    g.invoke_add_pal();
    g.invoke_picked(9, common::species(&catalogs, "Anubis"));
    assert_eq!(g.get_status(), "1 custom Pal");
    g.invoke_close();
    assert_ne!(load.get_counts_line(), counts);
    let search = |app: &App| {
        app.ui.global::<Solve>().invoke_run();
        common::results(app)
    };
    app.ui.global::<Nav>().invoke_select_tab(4);
    solve.invoke_box_edited(0, "1".into());
    solve.invoke_box_edited(1, "0".into());
    dash.invoke_new_target();
    let target = app.ui.global::<Target>();
    target.invoke_species_picked(common::species(&catalogs, "Anubis"));
    let found = search(&app);
    assert!(!found.is_empty(), "{}", solve.get_outcome());
    let outcome = solve.get_outcome();

    // Its Pals and paths are its own.
    app.load_path(&folder);
    screen.advance(1000);
    assert!(!load.get_blank() && load.get_can_export());
    assert!(common::results(&app).is_empty());
    assert!(search(&app).is_empty());
    load.invoke_choose(choice(&app, "Console").unwrap());
    screen.advance(1000);
    assert_eq!(load.get_world_name(), "Console");
    g.invoke_open();
    assert_eq!(g.get_pals().row_count(), 1);
    g.invoke_close();
    app.ui.global::<Nav>().invoke_select_tab(4);
    assert_eq!(search(&app), found);
    screen.advance(1000);
    drop((load, dialog, g, solve, dash, target));
    drop(app);

    // It's there after a restart, with its paths, and they aren't called old.
    let app = open(&data, &screen);
    let load = app.ui.global::<LoadSave>();
    load.invoke_load();
    screen.advance(1000);
    assert_eq!(load.get_world_name(), "Console");
    app.ui.global::<Dashboard>().invoke_select_card(0);
    assert_eq!(common::results(&app), found);
    assert_eq!(app.ui.global::<Solve>().get_outcome(), outcome);

    // Removing it asks first, and leaves nothing of it.
    load.invoke_remove_blank_save();
    let dialog = app.ui.global::<Dialog>();
    assert!(dialog.get_visible() && load.get_has_save());
    dialog.invoke_confirm();
    screen.advance(1000);
    assert!(!load.get_has_save() && choice(&app, "Console").is_none());
    for file in ["custom-pals.json", "settings.json", "paths.json"] {
        let text = std::fs::read_to_string(data.join(file)).unwrap();
        assert!(!text.contains("Console"), "{file}: {text}");
    }
    app.load_path(&folder);
    screen.advance(100);
    assert!(load.get_has_save(), "a real save still loads");
    drop((load, dialog));
    drop(app);
    std::fs::remove_dir_all(&data).unwrap();
}
