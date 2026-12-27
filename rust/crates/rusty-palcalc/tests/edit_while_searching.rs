//! Changes targets, settings and cards while a search runs, and checks that its results
//! reach the card that started it, worked out from what it started with.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::PathBuf;

use palcalc_app::dashboard::{EMPTY_TITLE, ENDED_EMPTY, SEARCH_STOPPED_DELETED};
use palcalc_app::solve::{CANCELED_OUTCOME, EDITED_TARGET_NOTE, EMPTY_OUTCOME, RUNNING_NOTE};
use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::app::{App, Background};
use rusty_palcalc::{Dashboard, Filters, LoadSave, Nav, Solve, Target, Tools, headless};
use slint::{ComponentHandle, Model};

/// The results table and tree on screen, to compare.
fn paths(app: &App) -> (Vec<String>, Vec<String>) {
    let d = app.ui.global::<Dashboard>();
    (
        d.get_results().iter().map(|r| format!("{r:?}")).collect(),
        d.get_tree_cards()
            .iter()
            .map(|c| format!("{} {:?} {:?}", c.title, (c.x, c.y), c.checked))
            .collect(),
    )
}

/// Marks the first card of the tree as done, by its circle.
fn mark_step(app: &App) {
    let d = app.ui.global::<Dashboard>();
    let card = d.get_tree_cards().row_data(0).unwrap();
    let zoom = d.get_tree_zoom();
    let x = d.get_tree_pad_x() - d.get_tree_scroll_x() + (card.x + card.width - 16.0) * zoom;
    let y = d.get_tree_pad_y() - d.get_tree_scroll_y() + (card.y + 16.0) * zoom;
    assert!(d.invoke_tree_press(x, y));
    d.invoke_tree_release(x, y);
}

fn view(app: &App) -> [f32; 3] {
    let d = app.ui.global::<Dashboard>();
    [
        d.get_tree_zoom(),
        d.get_tree_scroll_x(),
        d.get_tree_scroll_y(),
    ]
}

#[test]
fn edit_while_searching() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("edit-while-searching");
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
    let load = app.ui.global::<LoadSave>();
    let cards = || dash.get_cards().row_count();
    let selected = || dash.get_cards().iter().position(|c| c.selected);

    // Card 0 is Lamball and card 1 is Cattiva, each with its paths.
    solve.invoke_box_edited(1, "2".into());
    solve.invoke_box_edited(3, "1".into());
    target.invoke_species_picked(species("Lamball"));
    solve.invoke_run();
    assert!(solve.get_show_cancel() && !solve.get_show_run());
    assert!(!dash.get_has_path());
    assert!(app.finish_search());
    let lamball = paths(&app);
    assert!(!lamball.0.is_empty(), "{}", solve.get_outcome());
    dash.invoke_new_target();
    target.invoke_species_picked(species("Cattiva"));
    solve.invoke_run();
    assert!(app.finish_search());
    let cattiva = paths(&app);
    assert!(!cattiva.0.is_empty());
    assert_ne!(lamball, cattiva);

    // Search Lamball again, and look at Cattiva meanwhile: its paths show, with the
    // search's progress named after its own Pal. Only one search runs at a time.
    dash.invoke_select_card(0);
    solve.invoke_run();
    assert!(!solve.get_has_running_note(), "nothing changed yet");
    dash.invoke_select_card(1);
    assert_eq!(paths(&app), cattiva);
    assert!(solve.get_show_cancel());
    let status = solve.get_status();
    assert!(status.starts_with("Lamball: "), "{status}");
    assert!(!solve.get_has_running_note(), "another card isn't a change");
    assert!(solve.get_can_run(), "it can wait its turn");
    // Back on its card: no old paths while it searches.
    dash.invoke_select_card(0);
    assert!(!dash.get_has_path());
    assert!(!solve.get_status().starts_with("Lamball: "));

    // Edits work, and say that the search doesn't use them. The save can't change.
    solve.invoke_box_edited(1, "0".into());
    assert_eq!(solve.get_wild(), "0");
    assert_eq!(solve.get_running_note(), RUNNING_NOTE);
    app.ui.global::<Filters>().invoke_container_clicked(0);
    target.invoke_iv_edited(0, "50".into());
    assert_eq!(target.get_hp_hint(), "At least 50");
    assert!(app.ui.global::<Tools>().get_can_open());
    assert!(!load.get_can_load() && !load.get_can_browse() && !load.get_can_edit_path());
    app.load_path(&folder);
    assert!(load.get_has_save() && solve.get_show_cancel());

    // It finishes while Cattiva is open. Cattiva's screen stays as it is, down to a step
    // marked done; Lamball's card has the paths it was started for.
    dash.invoke_select_card(1);
    screen.advance(100);
    mark_step(&app);
    dash.invoke_tree_zoom_in();
    let (marked, zoomed) = (paths(&app), view(&app));
    assert_ne!(marked, cattiva);
    let scrolls = solve.get_scroll_steps();
    let outcome = solve.get_outcome();
    assert!(app.finish_search());
    screen.advance(100);
    assert_eq!(paths(&app), marked);
    assert_eq!(view(&app), zoomed);
    assert_eq!(solve.get_outcome(), outcome);
    assert_eq!(solve.get_scroll_steps(), scrolls);
    assert_eq!(selected(), Some(1));
    assert!(solve.get_show_run() && !solve.get_show_cancel());
    dash.invoke_select_card(0);
    assert_eq!(paths(&app).0, lamball.0, "worked out with the old settings");
    assert_eq!(
        target.get_hp_hint(),
        "At least 50",
        "and the card keeps its edit"
    );
    assert!(solve.get_outcome().ends_with(EDITED_TARGET_NOTE));
    target.invoke_iv_edited(0, "0".into());
    app.ui.global::<Filters>().invoke_container_clicked(0);
    solve.invoke_box_edited(1, "2".into());

    // New, and a third card, while card 0 searches. Its paths don't land on either.
    solve.invoke_run();
    dash.invoke_new_target();
    assert!(!dash.get_has_path() && solve.get_show_cancel());
    target.invoke_species_picked(species("Chikipi"));
    assert_eq!(cards(), 3);
    assert!(app.finish_search());
    assert!(!dash.get_has_path() && !solve.get_has_outcome());
    dash.invoke_select_card(0);
    assert_eq!(paths(&app), lamball);

    // Clearing the searched Pal doesn't stop its search.
    solve.invoke_run();
    target.invoke_species_cleared();
    assert!(solve.get_show_cancel());
    target.invoke_species_picked(species("Lamball"));
    assert!(app.finish_search());
    assert_eq!(paths(&app), lamball);

    assert!(!solve.get_outcome().contains(EDITED_TARGET_NOTE));

    // Pause, Resume and Cancel work from another card. Once canceled, Pause can't undo
    // it. Only the searched card says so.
    solve.invoke_run();
    dash.invoke_select_card(1);
    solve.invoke_pause();
    assert!(solve.get_show_resume() && !solve.get_show_pause());
    assert!(solve.get_status().starts_with("Lamball: Paused"));
    solve.invoke_resume();
    assert!(solve.get_show_pause() && !solve.get_show_resume());
    solve.invoke_cancel();
    solve.invoke_pause();
    assert!(!solve.get_show_resume());
    assert!(app.finish_search());
    assert_eq!(paths(&app), cattiva);
    assert_eq!(solve.get_outcome(), outcome);
    dash.invoke_select_card(0);
    assert_eq!(solve.get_outcome(), CANCELED_OUTCOME);
    assert!(!dash.get_has_path());

    // So does a search without a path.
    solve.invoke_box_edited(1, "0".into());
    solve.invoke_run();
    solve.invoke_box_edited(1, "2".into());
    dash.invoke_select_card(1);
    assert!(app.finish_search());
    assert_eq!(paths(&app), cattiva);
    assert_eq!(solve.get_outcome(), outcome);
    dash.invoke_select_card(0);
    assert_eq!(solve.get_outcome(), EMPTY_OUTCOME);
    // The card in place of the tree says so too, until another card or search.
    assert!(solve.get_no_path());
    assert_eq!(dash.get_empty_title(), ENDED_EMPTY);
    assert_eq!(dash.get_empty_message(), EMPTY_OUTCOME);
    dash.invoke_select_card(1);
    assert!(!solve.get_no_path());
    assert_eq!(dash.get_empty_title(), EMPTY_TITLE);
    dash.invoke_select_card(0);
    assert!(solve.get_no_path());

    // Deleting another card leaves the search alone, though every place moves up.
    solve.invoke_run();
    dash.invoke_select_card(1);
    dash.invoke_delete_card(2);
    assert_eq!(cards(), 2);
    assert!(solve.get_show_cancel());
    assert!(app.finish_search());
    dash.invoke_select_card(0);
    assert_eq!(paths(&app), lamball);

    // Deleting the searched card stops its search. The card that opens keeps its own
    // paths and outcome, and the late result goes nowhere.
    solve.invoke_run();
    dash.invoke_delete_card(0);
    assert_eq!(cards(), 1);
    assert!(solve.get_show_run() && solve.get_can_run());
    assert_eq!(solve.get_status(), SEARCH_STOPPED_DELETED);
    assert_eq!(paths(&app), cattiva);
    assert_eq!(solve.get_outcome(), outcome);
    assert!(app.finish_search());
    assert_eq!(paths(&app), cattiva);
    assert_eq!(cards(), 1);

    // The same when another card is open. (Its paths are gone from the file too.)
    dash.invoke_new_target();
    target.invoke_species_picked(species("Lamball"));
    solve.invoke_run();
    dash.invoke_select_card(0);
    dash.invoke_delete_card(1);
    assert_eq!(solve.get_status(), SEARCH_STOPPED_DELETED);
    assert_eq!(paths(&app), cattiva);
    assert!(app.finish_search());
    assert_eq!(paths(&app), cattiva);

    // Paths that arrived while another card was open are there after a restart.
    dash.invoke_new_target();
    target.invoke_species_picked(species("Lamball"));
    solve.invoke_run();
    dash.invoke_select_card(0);
    assert!(app.finish_search());
    screen.advance(1000);
    drop((target, solve, dash, load));
    drop(app);
    let app = common::open(&data, &screen);
    app.load_path(&folder);
    let dash = app.ui.global::<Dashboard>();
    dash.invoke_select_card(0);
    assert_eq!(paths(&app), cattiva);
    dash.invoke_select_card(1);
    assert_eq!(paths(&app).0, lamball.0);

    // A card left without its Pal isn't saved. After a restart, a new card gets its id
    // (one more than the highest saved one), but not its paths.
    dash.invoke_delete_card(1);
    screen.advance(1000);
    drop(dash);
    drop(app);
    let app = common::open(&data, &screen);
    app.load_path(&folder);
    let target = app.ui.global::<Target>();
    target.invoke_species_picked(species("Lamball"));
    app.ui.global::<Solve>().invoke_run();
    assert!(app.ui.global::<Dashboard>().get_has_path());
    target.invoke_species_cleared();
    screen.advance(1000);
    drop(target);
    drop(app);
    let app = common::open(&data, &screen);
    app.load_path(&folder);
    let dash = app.ui.global::<Dashboard>();
    assert_eq!(dash.get_cards().row_count(), 1);
    app.ui
        .global::<Target>()
        .invoke_species_picked(species("Chikipi"));
    app.load_path(&folder);
    assert_eq!(dash.get_cards().row_count(), 2);
    assert!(!dash.get_has_path());
}
