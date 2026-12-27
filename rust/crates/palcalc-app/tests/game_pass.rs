//! Xbox / Game Pass saves in the app: finding them, what can be picked with Browse or typed,
//! and what Export Crash Log takes from them.

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};

use palcalc_app::saves::{
    NO_GAME_PASS_WORLD, SEVERAL_GAME_PASS_WORLDS, find_game_pass, game_pass_worlds_in, load_save,
    normalize_save_path, resolve_world_folder,
};
use palcalc_app::{crash_log, load_save::save_choices};
use palcalc_data::GameData;
use savegame_common::game_pass::{named, world, write_account};

const FIRST: &str = "11111111111111111111111111111111";
const SECOND: &str = "22222222222222222222222222222222";

fn files(folder: &str) -> Vec<(String, Vec<u8>)> {
    savegame_common::worlds::files()
        .into_iter()
        .filter(|(path, _)| path.ends_with(".sav"))
        .filter_map(|(path, data)| Some((path.strip_prefix(folder)?.to_owned(), data)))
        .collect()
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_owned()
}

#[test]
fn game_pass_saves_in_the_app() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("app-game-pass");
    let _ = std::fs::remove_dir_all(&root);
    // Joined one by one: the app's paths have only `\` on Windows, and they're compared as text.
    let wgs = root
        .join("Packages")
        .join("PocketpairInc.Palworld_x")
        .join("SystemAppData")
        .join("wgs");
    let one = wgs.join("0001_A");
    write_account(&one, &world(FIRST, &files("full/world/")));

    // One world: every way of pointing at it gives its path.
    let expected = text(&one.join(FIRST));
    let coded_folder = std::fs::read_dir(&one)
        .unwrap()
        .flatten()
        .find(|e| e.path().is_dir())
        .unwrap()
        .path();
    for picked in [
        one.join("containers.index"),
        one.clone(),
        one.join(FIRST),
        coded_folder.clone(),
        coded_folder.join("container.7"),
        wgs.clone(),
        wgs.parent().unwrap().to_path_buf(),
    ] {
        assert_eq!(
            resolve_world_folder(Some(&text(&picked)), "").as_deref(),
            Ok(expected.as_str()),
            "{}",
            picked.display()
        );
    }
    assert_eq!(normalize_save_path(Some(&expected), ""), expected);
    assert!(resolve_world_folder(Some(&text(&one.join(SECOND))), "").is_err());
    let loaded = load_save(&expected, "", GameData::embedded()).unwrap();
    assert_eq!(text(&loaded.world_folder), expected);

    // Found on Windows, and shown as a Game Pass save.
    let found = find_game_pass(&text(&root));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].world_folder, expected);
    assert_eq!(found[0].label, "Made-up World (Day 9)");
    assert!(found[0].game_pass && found[0].last_modified.is_some());
    let (choices, _) = save_choices(&[], &found, "");
    assert_eq!(choices[0].source, "Game Pass save");

    // Two worlds: a message, and both are listed.
    let mut entries = world(FIRST, &files("full/world/"));
    entries.extend(world(SECOND, &files("broken-meta/world/")));
    write_account(&wgs.join("0002_A"), &entries);
    let account = text(&wgs.join("0002_A"));
    assert_eq!(
        resolve_world_folder(Some(&account), ""),
        Err(SEVERAL_GAME_PASS_WORLDS.into())
    );
    assert_eq!(game_pass_worlds_in(&account).unwrap().len(), 2);
    assert_eq!(game_pass_worlds_in(&text(&wgs)).unwrap().len(), 3);
    assert_eq!(game_pass_worlds_in(&text(&coded_folder.join("x"))), None);

    // No complete world.
    let empty = root.join("empty");
    write_account(&empty, &[named(format!("{FIRST}-LocalData"), Vec::new())]);
    assert_eq!(
        resolve_world_folder(Some(&text(&empty)), ""),
        Err(NO_GAME_PASS_WORLD.into())
    );

    // Export Crash Log: only that world's files, under their usual names.
    let entries = crash_log::entries(
        &root.join("no-data"),
        &[one.join(FIRST)],
        &root.join("x.zip"),
    );
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names[..2], ["save-0/Level.sav", "save-0/LevelMeta.sav"]);
    assert_eq!(names.last(), Some(&"save-0/containers.index"));
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("save-0/Players/") && n.ends_with("_dps.sav"))
    );
    assert!(entries.iter().all(|e| e.path.is_file()));
    let _ = std::fs::remove_dir_all(&root);
}
