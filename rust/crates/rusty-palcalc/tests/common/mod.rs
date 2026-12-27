//! Shared by the screen tests: the made-up world, and the app opened on a data folder.

#[path = "../../../palcalc-savegame/tests/common/mod.rs"]
pub mod savegame_common;

use std::path::Path;
use std::sync::Arc;

use palcalc_app::saves::load_save;
use palcalc_app::target::Catalogs;
use palcalc_data::GameData;
use rusty_palcalc::Dashboard;
use rusty_palcalc::app::{App, Background, Options, SAVE_DELAY};
use rusty_palcalc::headless::Screen;
use slint::{ComponentHandle, Model};

#[allow(dead_code)] // (not every test uses it)
/// Writes palcalc-savegame's made-up worlds under `root` and returns the folder of the one
/// with the most players, then the most Pals, then the first path.
pub fn world(root: &Path) -> String {
    let _ = std::fs::remove_dir_all(root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let db = GameData::embedded();
    let mut loaded = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else if e.file_name() == "Level.sav" {
                let folder = dir.to_str().unwrap().to_owned();
                if let Ok(w) = load_save(&folder, "", db) {
                    loaded.push((w.contents.players.len(), w.contents.pals.len(), folder));
                }
            }
        }
    }
    loaded.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    loaded
        .into_iter()
        .next()
        .expect("a made-up world that loads")
        .2
}

#[allow(dead_code)] // (not every test uses it)
pub fn open(data: &Path, screen: &Screen) -> App {
    open_with(data, screen, Background::Inline)
}

pub fn open_with(data: &Path, screen: &Screen, background: Background) -> App {
    let app = App::new(Options {
        data_folder: data.to_path_buf(),
        home: String::new(),
        detect: Arc::new(Vec::new),
        pick: Arc::new(|| None),
        pick_csv: Arc::new(|| None),
        pick_save_zip: Arc::new(|_| None),
        pick_crash_log: Arc::new(|| None),
        updates: palcalc_app::updates::System::none(),
        background,
        save_delay: SAVE_DELAY,
    })
    .unwrap();
    app.ui.show().unwrap();
    screen.advance(100);
    app
}

/// Where `name` is in the Pal picker.
#[allow(dead_code)] // (not every test uses it)
pub fn species(catalogs: &Catalogs, name: &str) -> i32 {
    let at = catalogs.species.iter().position(|s| s.name == name);
    at.expect(name) as i32
}

/// The results table on screen, to compare.
#[allow(dead_code)] // (not every test uses it)
pub fn results(app: &App) -> Vec<String> {
    let d = app.ui.global::<Dashboard>();
    d.get_results().iter().map(|r| format!("{r:?}")).collect()
}
