//! Browse to an Xbox / Game Pass folder with two worlds: a message, and both worlds in the
//! list with the newest selected. Load opens that one; picking the other loads it, and it's
//! remembered.

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rusty_palcalc::app::{App, Background, Options, SAVE_DELAY};
use rusty_palcalc::{LoadSave, headless};
use savegame_common::game_pass::{world, write_account};
use slint::{ComponentHandle, Model};

fn open(data: &Path, pick: PathBuf) -> App {
    let app = App::new(Options {
        data_folder: data.to_path_buf(),
        home: String::new(),
        detect: Arc::new(Vec::new),
        pick: Arc::new(move || Some(pick.clone())),
        pick_csv: Arc::new(|| None),
        pick_save_zip: Arc::new(|_| None),
        pick_crash_log: Arc::new(|| None),
        updates: palcalc_app::updates::System::none(),
        background: Background::Inline,
        save_delay: SAVE_DELAY,
    })
    .unwrap();
    app.ui.show().unwrap();
    app
}

#[test]
fn browse_to_a_game_pass_folder() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("screen-game-pass");
    let _ = std::fs::remove_dir_all(&root);
    let files = |folder: &str| -> Vec<(String, Vec<u8>)> {
        savegame_common::worlds::files()
            .into_iter()
            .filter(|(path, _)| path.ends_with(".sav"))
            .filter_map(|(path, data)| Some((path.strip_prefix(folder)?.to_owned(), data)))
            .collect()
    };
    let account = root.join("wgs").join("0001_A");
    let mut entries = world("1111", &files("full/world/"));
    entries.extend(world("2222", &files("broken-meta/world/")));
    write_account(&account, &entries);

    let screen = headless::install(1600, 900);
    let data = root.join("data");
    let app = open(&data, account.join("containers.index"));
    screen.advance(100);
    let ls = app.ui.global::<LoadSave>();
    ls.invoke_browse();
    screen.advance(100);
    assert!(!ls.get_has_save());
    assert!(
        ls.get_error().contains("more than one world"),
        "{}",
        ls.get_error()
    );
    assert_eq!(ls.get_choices().row_count(), 2);
    assert!(ls.get_selected_choice() >= 0 && ls.get_can_load());
    ls.invoke_load();
    screen.advance(100);
    assert!(ls.get_has_save(), "{}", ls.get_error());
    let first = ls.get_world_folder();

    // Clicking the other one in the dropdown loads it.
    ls.invoke_browse();
    screen.advance(100);
    assert!(!ls.get_has_save());
    assert_eq!(ls.get_choices().row_count(), 2);
    assert_eq!(ls.get_selected_choice(), 0);
    screen.click(300.0, 170.0);
    screen.advance(300);
    // (the second of the rows, each 48 px high, that start just under the box)
    screen.click(300.0, 272.0);
    screen.advance(1000);
    assert!(ls.get_has_save(), "{}", ls.get_error());
    assert_eq!(ls.get_load_label(), "Reload");
    let second = ls.get_world_folder();
    assert_ne!(first, second);
    drop(app);

    // Remembered: the next launch has it in the box, and Load reads it.
    let app = open(&data, PathBuf::new());
    screen.advance(100);
    let ls = app.ui.global::<LoadSave>();
    assert!(!ls.get_has_save());
    ls.invoke_load();
    screen.advance(100);
    assert!(ls.get_has_save(), "{}", ls.get_error());
    assert_eq!(ls.get_world_folder(), second);
    let _ = std::fs::remove_dir_all(&root);
}
