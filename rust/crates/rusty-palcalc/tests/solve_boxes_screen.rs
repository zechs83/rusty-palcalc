//! Drives the window without a screen and checks that Reset All Settings empties typed
//! text out of the solver's boxes, on the Solve tab and on the Breeding Dashboard: the
//! seven number boxes, Max Gold Cost, and the surgery search.
//!
//! The shared values reset even when a box on screen keeps its old text, so reading them
//! isn't enough. Each box is typed into with the keyboard, and typed into again after the
//! reset: the text it then reports is what it was really holding, plus the new letter.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::PathBuf;

use common::{open, world};
use rusty_palcalc::headless::{self, Screen};
use rusty_palcalc::{Dashboard, Dialog, Nav, Solve};
use slint::ComponentHandle;

const BOXES: [&str; 9] = [
    "Max Breeding Steps",
    "Max Wild Pals",
    "Max Solver Steps",
    "Max CPUs",
    "Max days",
    "Max Input Irrelevant Passives",
    "Max Bred Irrelevant Passives",
    "Max Gold Cost",
    "the surgery search",
];

/// The shared values, in the order of [`BOXES`].
fn values(solve: &Solve) -> [String; 9] {
    [
        solve.get_breeding(),
        solve.get_wild(),
        solve.get_solver_steps(),
        solve.get_threads(),
        solve.get_days(),
        solve.get_input_passives(),
        solve.get_bred_passives(),
        solve.get_gold(),
        solve.get_surgery_query(),
    ]
    .map(|text| text.to_string())
}

/// Tabs through the page and adds a 7 to the end of each box once. Every box must have
/// held its value from `before`.
fn type_in_every_box(screen: &Screen, solve: &Solve, before: &[String; 9], when: &str) {
    let mut typed = [false; 9];
    for _ in 0..200 {
        screen.press_tab();
        screen.press_end();
        let was = values(solve);
        screen.type_text("7");
        let now = values(solve);
        for i in 0..BOXES.len() {
            if now[i] != was[i] && !typed[i] {
                assert_eq!(now[i], format!("{}7", before[i]), "{} {when}", BOXES[i]);
                typed[i] = true;
            }
        }
        if typed.iter().all(|done| *done) {
            return;
        }
    }
    let missed: Vec<_> = (0..BOXES.len())
        .filter(|i| !typed[*i])
        .map(|i| BOXES[i])
        .collect();
    panic!("Tab never reached {missed:?} {when}");
}

#[test]
fn reset_clears_typed_boxes() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("solve-boxes-screen");
    let folder = world(&root.join("worlds"));
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = open(&data, &screen);
    // The other tabs only show once a save is loaded.
    app.load_path(&folder);
    let nav = app.ui.global::<Nav>();
    let solve = app.ui.global::<Solve>();
    let dialog = app.ui.global::<Dialog>();
    let defaults = values(&solve);

    for (tab, name) in [(3, "on Solve"), (4, "on the dashboard")] {
        nav.invoke_select_tab(tab);
        assert_eq!(nav.get_current_tab(), tab);
        if tab == 4 {
            app.ui.global::<Dashboard>().set_open_list(1);
        }
        screen.advance(100);
        type_in_every_box(&screen, &solve, &defaults, &format!("{name}, first typing"));

        nav.invoke_reset();
        dialog.invoke_confirm();
        screen.advance(100);
        assert_eq!(values(&solve), defaults, "Reset restores the values {name}");
        type_in_every_box(&screen, &solve, &defaults, &format!("{name}, after Reset"));

        nav.invoke_reset();
        dialog.invoke_confirm();
        screen.advance(100);
    }
}
