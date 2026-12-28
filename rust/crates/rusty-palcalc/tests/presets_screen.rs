//! The presets window's groups, which work like the Target Pals': the built-in presets of a
//! new copy, folding, searching, dragging, moving, renaming and deleting, still there after a
//! restart, and Add Built-in Presets in a list from an older version.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::PathBuf;

use rusty_palcalc::app::{App, Background};
use rusty_palcalc::headless;
use rusty_palcalc::{Dialog, Nav, PresetItem, Target};
use slint::{ComponentHandle, Model};

fn rows(app: &App) -> Vec<PresetItem> {
    app.ui.global::<Target>().get_presets().iter().collect()
}

/// The headings as "Name (presets)".
fn headings(app: &App) -> Vec<String> {
    let rows = rows(app);
    let headings = rows.iter().filter(|r| r.heading);
    headings
        .map(|r| format!("{} ({})", r.name, r.count))
        .collect()
}

/// The names of the presets shown in a group.
fn shown(app: &App, group: i32) -> Vec<String> {
    let rows = rows(app);
    let presets = rows.iter().filter(|r| !r.heading && r.group == group);
    presets.map(|r| r.name.to_string()).collect()
}

fn index(app: &App, name: &str) -> i32 {
    let row = rows(app).into_iter().find(|r| r.name == name);
    row.unwrap_or_else(|| panic!("no {name}")).index
}

#[test]
fn preset_groups() {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("presets-screen/data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = common::open_with(&data, &screen, Background::Inline);
    app.ui.global::<Nav>().invoke_select_tab(2);
    let target = app.ui.global::<Target>();
    let dialog = app.ui.global::<Dialog>();
    target.invoke_presets_show();
    screen.advance(100);

    // A new copy: nothing in no group, and nothing to add.
    let new = [
        "No group (0)",
        "Workers (5)",
        "Combat (6)",
        "Mounts (4)",
        "Support (4)",
        "Early Game (3)",
    ];
    assert_eq!(headings(&app), new);
    assert!(!target.get_can_add_builtin());
    target.invoke_presets_add_builtin();
    assert!(!dialog.get_visible());

    // Folded, and opened by a search, which leaves out groups without a match.
    target.invoke_preset_toggle_group(0);
    assert!(shown(&app, 0).is_empty());
    assert_eq!(headings(&app), new);
    screen.type_text("butcher");
    assert_eq!(headings(&app), ["Support (1)"]);
    target.invoke_preset_searched("work slave".into());
    assert_eq!(shown(&app, 0), ["Fastest Worker"]);
    target.invoke_preset_toggle_group(0);
    target.invoke_preset_searched("".into());
    assert!(shown(&app, 0).is_empty(), "still folded");

    // Dragging with the mouse. The lines are found by the group lit up under the pointer.
    screen.advance(100);
    let x = 500.0;
    let hold = |y: f32, to: f32| {
        screen.press_at(x, y);
        for y in [y + (to - y) / 2.0, to, to] {
            screen.hover(x, y);
            screen.advance(20);
        }
        let over = target.get_preset_drag_over();
        (target.get_preset_dragged(), over)
    };
    let drop = |y: f32| {
        screen.release_at(x, y);
        screen.advance(20);
    };
    // (let go outside the window, where nothing happens)
    let cancel = || {
        screen.hover(x, 5.0);
        screen.advance(20);
        assert_eq!(target.get_preset_drag_over(), -2);
        drop(5.0);
    };
    let boss = index(&app, "Boss Fighter");
    let first = (150..800)
        .step_by(10)
        .map(|y| y as f32)
        .find(|&y| {
            let held = hold(y, y + 20.0).0;
            cancel();
            held == boss
        })
        .expect("Boss Fighter's line");
    let workers = (150..800)
        .step_by(10)
        .map(|y| y as f32)
        .find(|&y| {
            let over = hold(first, y).1;
            cancel();
            over == 0
        })
        .expect("the Workers heading");
    assert_eq!(headings(&app), new);
    assert!(target.get_presets_open(), "dragging doesn't use a preset");
    assert_eq!(hold(first, workers + 4.0), (boss, 0));
    assert_eq!(target.get_preset_drag_name(), "Boss Fighter");
    drop(workers + 4.0);
    assert_eq!(target.get_preset_dragged(), -1);
    assert_eq!(headings(&app)[1..3], ["Workers (6)", "Combat (5)"]);
    assert!(target.get_presets_open());

    // From the menu: a new group, and none.
    target.invoke_preset_new_group(index(&app, "Tank"));
    dialog.invoke_name_edited("combat".into());
    assert!(!dialog.get_can_save());
    dialog.invoke_name_edited("Raids".into());
    dialog.invoke_save();
    assert_eq!(shown(&app, 5), ["Tank"]);
    target.invoke_preset_move(index(&app, "Tank"), -1);
    assert_eq!(shown(&app, -1), ["Tank"]);

    // A renamed preset stays in its group, and a deleted one leaves it.
    target.invoke_preset_rename(index(&app, "Butcher"));
    dialog.invoke_name_edited("A Butcher".into());
    dialog.invoke_save();
    assert_eq!(shown(&app, 3)[0], "A Butcher");
    assert!(!target.get_can_add_builtin(), "the same passives");
    target.invoke_preset_delete(index(&app, "A Butcher"));
    assert!(!dialog.get_harmless());
    dialog.invoke_confirm();
    assert_eq!(shown(&app, 3).len(), 3);
    assert!(target.get_can_add_builtin());

    // Renaming and deleting a group. Its presets are kept.
    target.invoke_preset_rename_group(5);
    dialog.invoke_name_edited("Bosses".into());
    dialog.invoke_save();
    target.invoke_preset_delete_group(4);
    assert!(dialog.get_message().contains("presets are kept"));
    dialog.invoke_confirm();
    let left = [
        "No group (4)",
        "Workers (6)",
        "Combat (4)",
        "Mounts (4)",
        "Support (3)",
        "Bosses (0)",
    ];
    assert_eq!(headings(&app), left);

    // Kept for the next launch, folded too.
    app.ui.hide().unwrap();
    std::mem::drop(app);
    let app = common::open_with(&data, &screen, Background::Inline);
    assert_eq!(headings(&app), left);
    assert!(shown(&app, 0).is_empty());

    // The deleted one comes back to its group. The others stay where they were put.
    let target = app.ui.global::<Target>();
    let dialog = app.ui.global::<Dialog>();
    target.invoke_presets_add_builtin();
    assert_eq!(
        dialog.get_message(),
        "Add 1 built-in preset? Your own presets won't change."
    );
    assert!(dialog.get_harmless());
    dialog.invoke_cancel();
    assert_eq!(headings(&app), left);
    target.invoke_presets_add_builtin();
    dialog.invoke_confirm();
    assert!(!target.get_can_add_builtin());
    assert_eq!(shown(&app, 3).len(), 4);
    assert_eq!(headings(&app)[0], left[0]);
    app.ui.hide().unwrap();
    std::mem::drop(app);

    // A list from 0.1.0-beta.8: one preset it came with, and one of the user's.
    let old = r#"{ "version": 1, "presets": [
        { "name": "Night Shift Worker", "requiredPassives":
          ["CraftSpeed_up3", "CraftSpeed_up2", "PAL_CorporateSlave", "Vampire"], "optionalPassives": [] },
        { "name": "Mine", "requiredPassives": ["Legend"], "optionalPassives": [] } ] }"#;
    std::fs::write(data.join("presets.json"), old).unwrap();
    let app = common::open_with(&data, &screen, Background::Inline);
    assert_eq!(rows(&app).len(), 2, "no headings without groups");
    let target = app.ui.global::<Target>();
    let dialog = app.ui.global::<Dialog>();
    target.invoke_presets_add_builtin();
    let message = dialog.get_message();
    assert!(message.starts_with("Add 22 built-in presets?"), "{message}");
    assert!(message.ends_with("replaced: Night Shift Worker."));
    dialog.invoke_confirm();
    assert_eq!(headings(&app)[1..], new[1..]);
    assert_eq!(shown(&app, -1), ["Mine"]);

    // Clear All Presets asks, then leaves nothing, also after a restart.
    target.invoke_presets_clear();
    assert!(!dialog.get_harmless());
    assert!(
        dialog
            .get_message()
            .starts_with("Delete all 23 presets and every group?")
    );
    dialog.invoke_cancel();
    assert_eq!(shown(&app, -1), ["Mine"]);
    target.invoke_presets_clear();
    dialog.invoke_confirm();
    assert!(rows(&app).is_empty());
    assert!(!target.get_can_clear_presets());
    assert!(target.get_can_add_builtin());
    app.ui.hide().unwrap();
    std::mem::drop(app);
    let app = common::open_with(&data, &screen, Background::Inline);
    assert!(rows(&app).is_empty());
    let target = app.ui.global::<Target>();
    let dialog = app.ui.global::<Dialog>();
    target.invoke_presets_add_builtin();
    assert_eq!(dialog.get_message(), "Add 22 built-in presets?");
    dialog.invoke_confirm();
    assert_eq!(headings(&app), new);
}
