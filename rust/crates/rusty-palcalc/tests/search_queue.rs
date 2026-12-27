//! Queues searches, and checks that each one's results reach its own card, worked out
//! with what it was added with, the same as running them one by one.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::PathBuf;

use palcalc_app::dashboard::{
    CLOSE_TITLE, ENDED_CANCELED, ENDED_EMPTY, SEARCHING, WAITING_CARD, edited_since,
};
use palcalc_app::solve::QUEUED_NOTE;
use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background};
use rusty_palcalc::{Dashboard, Dialog, LoadSave, Nav, Solve, Target, headless};
use slint::platform::WindowEvent;
use slint::{ComponentHandle, Model};

fn results(app: &App) -> Vec<String> {
    let d = app.ui.global::<Dashboard>();
    d.get_results().iter().map(|r| format!("{r:?}")).collect()
}

/// The running search's Pal, then the waiting ones.
fn queue(app: &App) -> Vec<String> {
    let d = app.ui.global::<Dashboard>();
    std::iter::once(d.get_queue_running().to_string())
        .chain(d.get_queue().iter().map(|q| q.species.to_string()))
        .filter(|name| !name.is_empty())
        .collect()
}

/// What each card says about its search.
fn notes(app: &App) -> Vec<String> {
    let d = app.ui.global::<Dashboard>();
    d.get_cards().iter().map(|c| c.search.to_string()).collect()
}

#[test]
fn search_queue() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("search-queue");
    let folder = common::world(&root.join("worlds"));
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = common::open_with(&data, &screen, Background::InlineHoldSearch);
    app.load_path(&folder);
    app.ui.global::<Nav>().invoke_select_tab(4);
    screen.advance(100);
    let catalogs = Catalogs::new(GameData::embedded());
    let species = |name: &str| {
        let at = catalogs.species.iter().position(|s| s.name == name);
        at.expect(name) as i32
    };
    let target = app.ui.global::<Target>();
    let solve = app.ui.global::<Solve>();
    let dash = app.ui.global::<Dashboard>();
    let dialog = app.ui.global::<Dialog>();
    let load = app.ui.global::<LoadSave>();
    solve.invoke_box_edited(1, "2".into());
    solve.invoke_box_edited(3, "1".into());
    assert!(!dash.get_can_queue_all(), "no Target Pals yet");

    // Each on its own first, to compare with.
    let names = ["Lamball", "Cattiva", "Chikipi"];
    let mut alone = Vec::new();
    for name in names {
        dash.invoke_new_target();
        target.invoke_species_picked(species(name));
        solve.invoke_run();
        assert_eq!(queue(&app), [name]);
        assert!(app.finish_search());
        assert!(!results(&app).is_empty(), "{name}: {}", solve.get_outcome());
        alone.push(results(&app));
    }
    assert!(alone[0] != alone[1] && alone[1] != alone[2] && alone[0] != alone[2]);

    // Queue All starts the first and lines up the rest. Pressing it again adds nothing.
    dash.invoke_queue_all();
    dash.invoke_queue_all();
    assert_eq!(queue(&app), names);
    assert_eq!(notes(&app), [SEARCHING, WAITING_CARD, WAITING_CARD]);
    assert_eq!(solve.get_waiting_note(), "2 more searches are waiting.");
    // Chikipi is open. It keeps its paths while it waits, and is already in the queue.
    assert_eq!(results(&app), alone[2]);
    assert!(solve.get_is_waiting() && !solve.get_can_run());
    assert!(!solve.get_has_running_note());

    // Changed settings don't reach the waiting searches, and the open card says so.
    solve.invoke_box_edited(1, "0".into());
    assert_eq!(solve.get_running_note(), QUEUED_NOTE);
    assert!(solve.get_can_run());
    // Nor does an edited target.
    solve.invoke_box_edited(1, "2".into());
    assert!(!solve.get_has_running_note());
    target.invoke_iv_edited(0, "50".into());
    assert_eq!(solve.get_running_note(), QUEUED_NOTE);
    assert_eq!(notes(&app)[2], edited_since(WAITING_CARD, true));
    target.invoke_iv_edited(0, "0".into());
    assert_eq!(notes(&app)[2], WAITING_CARD);
    solve.invoke_box_edited(1, "0".into());

    // The view never moves off Chikipi while the others finish, and the save stays locked
    // until the last one ends.
    let scrolls = solve.get_scroll_steps();
    assert!(app.finish_search());
    assert_eq!(queue(&app), ["Cattiva", "Chikipi"]);
    assert!(app.finish_search());
    assert_eq!(queue(&app), ["Chikipi"]);
    assert!(dash.get_cards().row_data(2).unwrap().selected);
    assert_eq!(solve.get_scroll_steps(), scrolls);
    assert!(results(&app).is_empty(), "its own search is running now");
    assert!(!load.get_can_load());
    assert!(app.finish_search());
    assert!(!app.finish_search());
    assert!(queue(&app).is_empty() && load.get_can_load());
    assert_eq!(notes(&app), ["", "", ""]);
    // All as if run one by one, with the settings from when they were added.
    for (i, paths) in alone.iter().enumerate() {
        dash.invoke_select_card(i as i32);
        assert_eq!(&results(&app), paths, "{}", names[i]);
    }

    // Reordering and removing. The ends don't move past the ends.
    solve.invoke_box_edited(1, "2".into());
    dash.invoke_queue_all();
    let item = |i: usize| dash.get_queue().row_data(i).unwrap();
    assert!(!item(0).can_up && item(0).can_down && item(1).can_up && !item(1).can_down);
    dash.invoke_queue_move(1, -1);
    assert_eq!(queue(&app), ["Lamball", "Chikipi", "Cattiva"]);
    dash.invoke_queue_move(0, -1);
    dash.invoke_queue_move(1, 1);
    assert_eq!(queue(&app), ["Lamball", "Chikipi", "Cattiva"]);
    dash.invoke_queue_remove(0);
    assert_eq!(queue(&app), ["Lamball", "Cattiva"]);
    dash.invoke_queue_remove(5);
    // Added again at the end; updating one that waits keeps its place.
    dash.invoke_select_card(2);
    solve.invoke_run();
    assert_eq!(queue(&app), ["Lamball", "Cattiva", "Chikipi"]);
    solve.invoke_box_edited(1, "0".into());
    dash.invoke_select_card(1);
    solve.invoke_run();
    assert_eq!(queue(&app), ["Lamball", "Cattiva", "Chikipi"]);
    solve.invoke_box_edited(1, "2".into());

    // Pause holds the queue. Cancel goes on to the next one, which isn't paused.
    solve.invoke_pause();
    assert!(solve.get_show_resume());
    solve.invoke_cancel();
    assert!(app.finish_search());
    assert_eq!(queue(&app), ["Cattiva", "Chikipi"]);
    assert!(solve.get_show_pause() && !solve.get_show_resume());
    // Cattiva's update (no wild Pals) finds nothing. Its card says so, and Chikipi's
    // search goes on.
    assert!(app.finish_search());
    assert_eq!(notes(&app), [ENDED_CANCELED, ENDED_EMPTY, SEARCHING]);
    assert_eq!(queue(&app), ["Chikipi"]);
    assert!(app.finish_search());
    dash.invoke_select_card(2);
    assert_eq!(results(&app), alone[2]);

    // Clear Queue leaves the running one.
    dash.invoke_queue_all();
    dash.invoke_queue_clear();
    assert_eq!(queue(&app), ["Lamball"]);
    dash.invoke_queue_all();
    assert_eq!(queue(&app), names);

    // Deleting a waiting card takes it out. Deleting the searched one starts the next.
    dash.invoke_delete_card(1);
    assert_eq!(queue(&app), ["Lamball", "Chikipi"]);
    dash.invoke_delete_card(0);
    assert_eq!(queue(&app), ["Chikipi"]);
    assert!(app.finish_search());
    assert_eq!(results(&app), alone[2]);
    assert!(queue(&app).is_empty());

    // Closing asks first, only with searches left.
    let visible = || app.ui.window().is_visible();
    solve.invoke_run();
    app.ui.window().dispatch_event(WindowEvent::CloseRequested);
    assert!(visible() && dialog.get_visible());
    assert_eq!(dialog.get_title(), CLOSE_TITLE);
    dialog.invoke_cancel();
    assert!(visible() && !dialog.get_visible());
    assert_eq!(queue(&app), ["Chikipi"]);
    app.ui.window().dispatch_event(WindowEvent::CloseRequested);
    dialog.invoke_confirm();
    assert!(!visible());
    app.ui.show().unwrap();
    assert!(app.finish_search(), "the late result goes nowhere");
    assert!(queue(&app).is_empty());
    app.ui.window().dispatch_event(WindowEvent::CloseRequested);
    assert!(!visible() && !dialog.get_visible());
}
