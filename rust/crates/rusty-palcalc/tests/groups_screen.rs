//! Groups in the dashboard's Target Pals list: made, filled by dragging and from a card's
//! menu, collapsed, queued, renamed, deleted, and still there after a restart.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::PathBuf;

use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background};
use rusty_palcalc::headless;
use rusty_palcalc::{Dashboard, Dialog, Nav, Target};
use slint::{ComponentHandle, Model};

/// The list as text: headings as "Name (cards)", hidden cards left out.
fn list(app: &App) -> Vec<String> {
    let rows = app.ui.global::<Dashboard>().get_cards();
    rows.iter()
        .map(|row| {
            if row.heading {
                format!("{} ({})", row.species, row.count)
            } else {
                row.species.to_string()
            }
        })
        .collect()
}

#[test]
fn groups() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("groups-screen");
    let folder = common::world(&root.join("worlds"));
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = common::open_with(&data, &screen, Background::InlineHoldSearch);
    app.load_path(&folder);
    app.ui.global::<Nav>().invoke_select_tab(4);
    let catalogs = Catalogs::new(GameData::embedded());
    let dash = app.ui.global::<Dashboard>();
    let dialog = app.ui.global::<Dialog>();
    for name in ["Lamball", "Cattiva", "Chikipi", "Foxparks"] {
        dash.invoke_new_target();
        let target = app.ui.global::<Target>();
        target.invoke_species_picked(common::species(&catalogs, name));
    }
    screen.advance(100);
    // As before there were groups.
    assert_eq!(list(&app), ["Lamball", "Cattiva", "Chikipi", "Foxparks"]);

    // A name is needed, and it can't be taken.
    dash.invoke_new_group(-1);
    assert!(dialog.get_visible() && dialog.get_asking_name() && !dialog.get_can_save());
    dialog.invoke_name_edited("Combat".into());
    dialog.invoke_save();
    dash.invoke_new_group(1);
    dialog.invoke_name_edited("combat".into());
    assert!(!dialog.get_can_save());
    assert!(dialog.get_name_error().contains("group"));
    dialog.invoke_name_edited("Workers".into());
    dialog.invoke_save();
    assert!(!dialog.get_visible());
    let rows = [
        "No group (3)",
        "Lamball",
        "Chikipi",
        "Foxparks",
        "Combat (0)",
        "Workers (1)",
        "Cattiva",
    ];
    assert_eq!(list(&app), rows);

    // Dragging with the mouse. The rows are found by the group lit up under the pointer.
    screen.advance(100);
    let x = 80.0;
    let hold = |y: f32, to: f32| {
        screen.press_at(x, y);
        for y in [y + (to - y) / 2.0, to, to] {
            screen.hover(x, y);
            screen.advance(20);
        }
        (dash.get_dragged(), dash.get_drag_over())
    };
    let drop = |y: f32| {
        screen.release_at(x, y);
        screen.advance(20);
    };
    // Where the list starts: the first height at which a press drags the first card.
    let mut top = 100.0;
    let first = loop {
        let held = hold(top, top + 20.0);
        // (let go outside the list, where nothing happens)
        screen.hover(x, 5.0);
        screen.advance(20);
        assert_eq!(dash.get_drag_over(), -2);
        drop(5.0);
        if held.0 == 0 {
            break top;
        }
        top += 6.0;
        assert!(top < 800.0);
    };
    assert_eq!(list(&app), rows);
    assert_eq!(dash.get_dragged(), -1);
    let y_of = |group: i32| {
        let mut y = first;
        loop {
            let held = hold(first + 8.0, y);
            screen.hover(x, 5.0);
            screen.advance(20);
            drop(5.0);
            if held.1 == group {
                return y + 4.0;
            }
            y += 6.0;
            assert!(y < 800.0, "group {group}");
        }
    };
    let combat = y_of(0);
    assert_eq!(hold(first + 8.0, combat), (0, 0));
    assert_eq!(dash.get_drag_name(), "Lamball");
    drop(combat);
    let moved = [
        "No group (2)",
        "Chikipi",
        "Foxparks",
        "Combat (1)",
        "Lamball",
        "Workers (1)",
        "Cattiva",
    ];
    assert_eq!(list(&app), moved);
    // Dragging isn't a click: the open card is still the last one made.
    let open = || {
        dash.get_cards()
            .iter()
            .find(|c| c.selected)
            .map(|c| c.species.to_string())
    };
    assert_eq!(open().as_deref(), Some("Foxparks"));
    // A click still opens a card.
    screen.click(x, first + 8.0);
    assert_eq!(open().as_deref(), Some("Chikipi"));

    // From the card's menu: into a group, and out again.
    dash.invoke_move_card(3, 1);
    dash.invoke_move_card(1, -1);
    let grouped = [
        "No group (2)",
        "Cattiva",
        "Chikipi",
        "Combat (1)",
        "Lamball",
        "Workers (1)",
        "Foxparks",
    ];
    assert_eq!(list(&app), grouped);

    // Queue: only the group's, also while it's collapsed. Queue All follows the list.
    dash.invoke_toggle_group(1);
    assert_eq!(list(&app).len(), 6);
    dash.invoke_queue_group(1);
    assert_eq!(dash.get_queue_running(), "Foxparks");
    assert_eq!(dash.get_queue().row_count(), 0);
    dash.invoke_queue_all();
    let waiting: Vec<String> = dash.get_queue().iter().map(|n| n.to_string()).collect();
    assert_eq!(waiting, ["Cattiva", "Chikipi", "Lamball"]);
    while app.finish_search() {}
    assert!(dash.get_cards().iter().all(|c| c.search != "Searching"));

    // Renaming and deleting. The cards are kept.
    dash.invoke_rename_group(0);
    dialog.invoke_name_edited("Fighters".into());
    dialog.invoke_save();
    assert!(list(&app).contains(&"Fighters (1)".to_owned()));
    dash.invoke_delete_group(0);
    assert!(dialog.get_visible());
    dialog.invoke_cancel();
    assert!(list(&app).contains(&"Fighters (1)".to_owned()));
    dash.invoke_delete_group(0);
    dialog.invoke_confirm();
    let left = [
        "No group (3)",
        "Lamball",
        "Cattiva",
        "Chikipi",
        "Workers (1)",
    ];
    assert_eq!(list(&app), left);

    // Kept for the next launch, collapsed too.
    screen.advance(1000);
    drop_app(app);
    let app = common::open_with(&data, &screen, Background::InlineHoldSearch);
    assert_eq!(list(&app), left);
    let dash = app.ui.global::<Dashboard>();
    dash.invoke_toggle_group(0);
    assert_eq!(list(&app).last().unwrap(), "Foxparks");
}

fn drop_app(app: App) {
    app.ui.hide().unwrap();
}
