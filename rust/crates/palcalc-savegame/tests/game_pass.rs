//! Xbox / Game Pass saves: the made-up worlds, stored the way the Xbox app keeps them, load
//! as they do from an ordinary world folder (which `world_parity.rs` compares with C#). The
//! C# classes for these only build on Windows, so they can't be compared here.

mod common;

use std::path::{Path, PathBuf};

use common::game_pass::{Kind, named, world, wrap, write_account};
use common::worlds;
use palcalc_data::GameData;
use palcalc_savegame::{LoadedWorld, game_pass, level_is_valid, load_world, read_level_meta_alone};

const ID: &str = "0123456789ABCDEF0123456789ABCDEF";

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("game-pass-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("folder");
    dir
}

type Files = Vec<(String, Vec<u8>)>;

/// One made-up world's saves, with names relative to its folder, and the Global Palbox.
fn made_up(name: &str) -> (Files, Option<Vec<u8>>) {
    let (mut files, mut global) = (Vec::new(), None);
    for (path, data) in worlds::files() {
        if path == format!("{name}/GlobalPalStorage.sav") {
            global = Some(data);
        } else if let Some(rest) = path.strip_prefix(&format!("{name}/world/"))
            && rest.ends_with(".sav")
        {
            files.push((rest.to_owned(), data));
        }
    }
    assert!(!files.is_empty(), "no made-up world {name}");
    (files, global)
}

fn write_folder(root: &Path, files: &[(String, Vec<u8>)], global: Option<&Vec<u8>>) -> PathBuf {
    let folder = root.join(ID);
    for (path, data) in files {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        std::fs::write(path, data).expect("write");
    }
    if let Some(data) = global {
        std::fs::write(root.join("GlobalPalStorage.sav"), data).expect("write");
    }
    folder
}

/// Without what depends on where the files are.
fn comparable(mut w: LoadedWorld) -> LoadedWorld {
    w.world_folder = PathBuf::new();
    w.last_modified = std::time::SystemTime::UNIX_EPOCH;
    for warning in &mut w.warnings {
        if let Some(at) = warning.find("skipping: ") {
            warning.truncate(at);
        }
    }
    w
}

fn assert_same(a: &LoadedWorld, b: &LoadedWorld) {
    assert_eq!(a.warnings, b.warnings);
    assert_eq!(a.player_files, b.player_files);
    assert!(a == b, "the worlds differ");
}

fn load(folder: &Path) -> LoadedWorld {
    comparable(load_world(folder, GameData::embedded()).expect("the world loads"))
}

#[test]
fn loads_like_a_world_folder() {
    let root = scratch("same");
    let (files, global) = made_up("full");
    let folder = write_folder(&root.join("steam"), &files, global.as_ref());

    let account = root.join("wgs/account");
    let mut entries = world(ID, &files);
    // Backups and files that aren't a world's change nothing.
    entries.push(named(format!("{ID}-Slot1-Level-01"), b"a backup".to_vec()));
    entries.push(named("UserOption", b"options".to_vec()));
    entries.push(named("GDKBackupTimestamps", b"times".to_vec()));
    entries.push(named("GlobalPalStorage", global.expect("a Global Palbox")));
    // Nor does the old level from before they were numbered, or a world with no level.
    entries.push(named(format!("{ID}-Level"), b"an old level".to_vec()));
    entries.push(named("FFFF-LocalData", b"left over".to_vec()));
    let mut gone = named("EEEE-Level-01", Vec::new());
    gone.kind = Kind::NotDownloaded;
    entries.push(gone);
    entries[0].kind = Kind::Uploading;
    write_account(&account, &entries);

    let path = account.join(ID);
    assert_eq!(game_pass::worlds(&account), std::slice::from_ref(&path));
    assert!(game_pass::is_world(&path) && level_is_valid(&path));
    assert!(!game_pass::is_world(&account.join("EEEE")));
    assert!(!game_pass::is_world(&folder));
    let loaded = load(&path);
    assert!(loaded.has_global_palbox && loaded.player_files.iter().any(|p| p.has_dps));
    assert_same(&loaded, &load(&folder));
    let meta = |f: &Path| read_level_meta_alone(f).map(|r| r.expect("a name").world_name);
    assert!(meta(&path).is_some());
    assert_eq!(meta(&path), meta(&folder));
}

#[test]
fn a_level_in_numbered_parts_is_joined() {
    let root = scratch("parts");
    let (files, _) = made_up("full");
    let folder = write_folder(&root.join("steam"), &files, None);
    let level = &files
        .iter()
        .find(|(p, _)| p == "Level.sav")
        .expect("a level")
        .1;
    let wrapped = wrap(level);
    let (first, rest) = wrapped.split_at(wrapped.len() / 2);
    let mut second = b"\x34\x12\0\0\x02\0\0\0CNK0".to_vec();
    second.extend_from_slice(rest);

    let mut entries = world(ID, &files);
    entries.retain(|e| !e.name.ends_with("-Level-01"));
    entries.insert(0, named(format!("{ID}-Level-02"), second));
    entries.push(named(format!("{ID}-Level-01"), first.to_vec()));
    let account = root.join("account");
    write_account(&account, &entries);
    assert_same(&load(&account.join(ID)), &load(&folder));
}

#[test]
fn damaged_folders_have_no_worlds() {
    let root = scratch("damaged");
    let (files, _) = made_up("full");
    write_account(&root, &world(ID, &files));
    let index = std::fs::read(root.join(game_pass::INDEX_FILE)).expect("the index");
    for len in (0..index.len()).step_by(7) {
        std::fs::write(root.join(game_pass::INDEX_FILE), &index[..len]).expect("write");
        assert!(game_pass::worlds(&root).is_empty(), "cut to {len} bytes");
        assert!(load_world(&root.join(ID), GameData::embedded()).is_err());
    }
    std::fs::write(root.join(game_pass::INDEX_FILE), &index).expect("write");
    assert_eq!(game_pass::worlds(&root).len(), 1);
}

/// Real folders, when `PALCALC_TEST_GAME_PASS=<folder>` holds some (any depth): every world
/// in them loads.
#[test]
fn real_game_pass_worlds_load() {
    let Some(root) = std::env::var_os("PALCALC_TEST_GAME_PASS") else {
        eprintln!("PALCALC_TEST_GAME_PASS isn't set: no real Game Pass worlds to check");
        return;
    };
    let (mut stack, mut worlds) = (vec![PathBuf::from(root)], Vec::new());
    while let Some(dir) = stack.pop() {
        worlds.extend(game_pass::worlds(&dir));
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            }
        }
    }
    assert!(!worlds.is_empty(), "no Game Pass worlds");
    for path in &worlds {
        let w = load_world(path, GameData::embedded()).expect("the world loads");
        eprintln!(
            "{} Pals, {} of {} player files read, Global Palbox {}",
            w.contents.pals.len(),
            w.player_files
                .iter()
                .filter(|p| p.player_id.is_some())
                .count(),
            w.player_files.len(),
            w.has_global_palbox
        );
    }
}
