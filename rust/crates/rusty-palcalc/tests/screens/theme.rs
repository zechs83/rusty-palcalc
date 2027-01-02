//! Help > Theme: the colors change at once, are kept for next time, and stay when the
//! settings are reset. The dashboard's Save section, open or folded, is kept the same way.
//!
//! Slint allows one platform per process, so this is one test that runs the steps in order.

use crate::common;
use std::path::PathBuf;

use rusty_palcalc::{Dashboard, Dialog, HelpMenu, Nav, Theme, headless};
use slint::ComponentHandle;

pub fn run() {
    let data = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("theme-screen");
    let _ = std::fs::remove_dir_all(&data);
    let screen = headless::install(1600, 900);
    let settings = || std::fs::read_to_string(data.join("settings.json")).unwrap_or_default();

    let app = common::open(&data, &screen);
    let colors = app.ui.global::<Theme>();
    assert!(colors.get_dark(), "dark is the default");
    app.ui.global::<HelpMenu>().invoke_theme_picked(1);
    assert!(!colors.get_dark());
    app.flush();
    assert!(
        settings().contains("\"theme\": \"light\""),
        "{}",
        settings()
    );

    // Kept for next time, and not one of the settings that Reset puts back.
    let app = common::open(&data, &screen);
    let colors = app.ui.global::<Theme>();
    assert!(!colors.get_dark());
    app.ui.global::<Nav>().invoke_reset();
    app.ui.global::<Dialog>().invoke_confirm();
    assert!(!colors.get_dark());

    // The desktop's: this test has none to ask, and Slint then uses light.
    app.ui.global::<HelpMenu>().invoke_theme_picked(2);
    assert!(!colors.get_dark());
    app.flush();
    assert!(settings().contains("\"theme\": \"system\""));

    // Dark isn't written, being the default.
    app.ui.global::<HelpMenu>().invoke_theme_picked(0);
    assert!(colors.get_dark());
    app.flush();
    assert!(!settings().contains("theme"));

    // The dashboard's Save section.
    let dashboard = app.ui.global::<Dashboard>();
    assert!(dashboard.get_save_open(), "open at first");
    assert!(!settings().contains("saveSectionCollapsed"));
    dashboard.invoke_save_toggled(false);
    app.flush();
    assert!(settings().contains("\"saveSectionCollapsed\": true"));
    let app = common::open(&data, &screen);
    let dashboard = app.ui.global::<Dashboard>();
    assert!(!dashboard.get_save_open());
    dashboard.invoke_save_toggled(true);
    app.flush();
    assert!(dashboard.get_save_open());
    assert!(!settings().contains("saveSectionCollapsed"));
}
