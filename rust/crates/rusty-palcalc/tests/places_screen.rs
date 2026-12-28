//! Drives the Pal Location window without a screen: a real click on an owned card's pin
//! opens it with the Pal's slot marked, a base Pal also gets the map, which zooms, drags
//! and stays in its frame, and Escape closes it. A drag from the pin doesn't open it.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

mod common;

use std::path::Path;

use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::headless;
use rusty_palcalc::{Dashboard, Nav, Places, Solve, Target};
use slint::{ComponentHandle, Model};

#[test]
fn pal_location() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("places-screen");
    let folder = root.join("world");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("Level.sav"),
        common::savegame_common::worlds::couple_at_base_level("SheepBall", "PinkCat"),
    )
    .unwrap();
    let data = root.join("data");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let app = common::open(&data, &screen);
    app.load_path(folder.to_str().unwrap());
    let catalogs = Catalogs::new(GameData::embedded());
    let dashboard = app.ui.global::<Dashboard>();
    let places = app.ui.global::<Places>();
    app.ui.global::<Nav>().invoke_select_tab(4);

    // The best path to an owned Pal is that Pal: one card, with a pin.
    let find = |name: &str| {
        app.ui
            .global::<Target>()
            .invoke_species_picked(common::species(&catalogs, name));
        app.ui.global::<Solve>().invoke_run();
        screen.advance(100);
        let cards = dashboard.get_tree_cards();
        assert_eq!(cards.row_count(), 1, "{name}");
        let card = cards.row_data(0).unwrap();
        assert!(card.placed && !card.checkable && !card.timed);
        card
    };
    // Where a point of the tree is on the canvas, and the canvas in the window (from one
    // move over it, since Rust keeps the point it was given).
    let on_screen = |tx: f32, ty: f32| {
        screen.hover(700.0, 600.0);
        let origin = (
            700.0 - dashboard.get_tree_tip_x(),
            600.0 - dashboard.get_tree_tip_y(),
        );
        let zoom = dashboard.get_tree_zoom();
        (
            origin.0 + dashboard.get_tree_pad_x() - dashboard.get_tree_scroll_x() + tx * zoom,
            origin.1 + dashboard.get_tree_pad_y() - dashboard.get_tree_scroll_y() + ty * zoom,
        )
    };

    // At a base: the slot and the map.
    let card = find("Lamball");
    let pin = on_screen(card.x + card.width - 16.0, card.y + 16.0);
    screen.hover(pin.0, pin.1);
    assert!(dashboard.get_tree_over_link());
    assert_eq!(dashboard.get_tree_tip(), "See where this Pal is.");
    screen.drag(pin, (pin.0 + 60.0, pin.1 + 90.0));
    assert!(!places.get_visible(), "a drag from the pin isn't a click");
    screen.click(pin.0, pin.1);
    screen.advance(100);
    assert!(places.get_visible() && places.get_has_map());
    assert_eq!(places.get_pals().row_count(), 1);
    let pal = places.get_pals().row_data(0).unwrap();
    assert_eq!(pal.name, "Lamball ♂");
    assert_eq!(pal.place, "A base, slot (2,2)");
    assert!(pal.coords.starts_with("Map -"), "{}", pal.coords);
    assert_eq!((pal.columns, pal.rows, pal.slot), (5, 3, 6));
    assert_eq!(pal.tab, "");

    // The map is read, and zoomed in on the base.
    assert!(!places.get_reading());
    assert_eq!(places.get_map().size().width, 4096);
    assert_eq!(places.get_small_map().size().width, 1024);
    assert_eq!(places.get_pins().row_count(), 1);
    assert!(places.get_sharp());
    let opened = places.get_map_size();
    places.invoke_map_whole();
    let whole = places.get_map_size();
    assert!((opened / whole - 3.5).abs() < 0.01, "{opened} {whole}");
    assert!(!places.get_sharp(), "the small copy when zoomed out");
    // The wheel zooms and a drag moves the map, through the real window.
    screen.scroll(700.0, 400.0, 180.0);
    let zoomed = places.get_map_size();
    assert!((zoomed / whole - 1.728).abs() < 0.01, "three notches");
    let before = (places.get_map_x(), places.get_map_y());
    screen.drag((700.0, 400.0), (680.0, 370.0));
    let after = (places.get_map_x(), places.get_map_y());
    assert!(
        (after.0 - before.0 + 20.0).abs() < 1.0,
        "{before:?} {after:?}"
    );
    assert!(
        (after.1 - before.1 + 30.0).abs() < 1.0,
        "{before:?} {after:?}"
    );
    places.invoke_map_pins();
    assert_eq!(places.get_map_size(), opened);
    screen.press_escape();
    assert!(!places.get_visible());
    assert_eq!(places.get_map().size().width, 0, "the map isn't kept");
    assert!(!dashboard.get_tree_cards().row_data(0).unwrap().checked);

    // In a container of a base the save doesn't have: only the slot.
    let card = find("Cattiva");
    let pin = on_screen(card.x + card.width - 16.0, card.y + 16.0);
    screen.click(pin.0, pin.1);
    screen.advance(100);
    assert!(places.get_visible() && !places.get_has_map());
    let pal = places.get_pals().row_data(0).unwrap();
    assert_eq!(pal.name, "Cattiva ♀");
    assert_eq!(pal.place, "A base, slot (2,1)");
    assert_eq!((pal.columns, pal.rows, pal.slot), (5, 3, 1));
    assert_eq!((pal.tab.as_str(), pal.coords.as_str()), ("", ""));
    screen.press_escape();
    assert!(!places.get_visible());
    app.flush();
}
