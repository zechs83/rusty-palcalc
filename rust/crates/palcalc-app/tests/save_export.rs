//! Export Save: the ZIP of a made-up world, unpacked, loads as the same world. For a normal
//! folder, a level in parts, and an Xbox / Game Pass world.

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::io::Read;
use std::path::{Path, PathBuf};

use palcalc_app::save_export::export;
use palcalc_app::saves::load_save;
use palcalc_data::GameData;
use palcalc_savegame::LoadedWorld;
use savegame_common::game_pass::{world, write_account};

fn load(folder: &Path) -> LoadedWorld {
    load_save(folder.to_str().unwrap(), "", GameData::embedded()).unwrap()
}

fn unpack(zip: &Path, to: &Path) -> Vec<String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip).unwrap()).unwrap();
    let mut names = Vec::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let name = file.name().unwrap().into_owned();
        let path = to.join(&name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        std::fs::write(path, bytes).unwrap();
        names.push(name);
    }
    names
}

fn assert_same(before: &LoadedWorld, after: &LoadedWorld) {
    assert_eq!(before.contents, after.contents);
    assert_eq!(before.world_name, after.world_name);
    assert_eq!(before.in_game_day, after.in_game_day);
    assert_eq!(before.player_files, after.player_files);
}

#[test]
fn an_exported_save_loads_the_same() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("save-export");
    let _ = std::fs::remove_dir_all(&root);
    for (path, bytes) in savegame_common::worlds::files() {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }

    for name in ["full", "split"] {
        let folder = root.join(name).join("world");
        let before = load(&folder);
        assert!(!before.contents.pals.is_empty());
        let zip = root.join(format!("{name}.zip"));
        export(&folder, &zip).unwrap();
        // Beside a copy of the Global Palbox, which isn't part of the world.
        let to = root.join(format!("{name}-again"));
        let names = unpack(&zip, &to.join("world"));
        let global = root.join(name).join("GlobalPalStorage.sav");
        if global.is_file() {
            std::fs::copy(global, to.join("GlobalPalStorage.sav")).unwrap();
        }
        assert_same(&before, &load(&to.join("world")));
        if name == "split" {
            assert_eq!(names[..3], ["Level-0.sav", "Level-1.sav", "Level-2.sav"]);
        } else {
            assert_eq!(names[..2], ["Level.sav", "LevelMeta.sav"]);
            assert!(names.iter().any(|n| n.ends_with("_dps.sav")), "{names:?}");
        }
    }

    // A Game Pass world comes out as an ordinary folder.
    let files: Vec<(String, Vec<u8>)> = savegame_common::worlds::files()
        .into_iter()
        .filter(|(path, _)| path.ends_with(".sav"))
        .filter_map(|(path, data)| Some((path.strip_prefix("full/world/")?.to_owned(), data)))
        .collect();
    let account = root.join("wgs").join("0001_A");
    write_account(&account, &world("1111", &files));
    let before = load(&account.join("1111"));
    let zip = root.join("game-pass.zip");
    export(&account.join("1111"), &zip).unwrap();
    let to = root.join("game-pass-again").join("world");
    let names = unpack(&zip, &to);
    assert!(names.iter().all(|n| n.ends_with(".sav")), "{names:?}");
    assert_same(&before, &load(&to));

    // Problems leave an older export, and the save itself, alone.
    let folder = root.join("full").join("world");
    let level = folder.join("Level.sav");
    let (old_zip, old_level) = (std::fs::read(&zip).unwrap(), std::fs::read(&level).unwrap());
    assert!(export(&root.join("nowhere"), &zip).is_err());
    assert_eq!(std::fs::read(&zip).unwrap(), old_zip);
    assert!(export(&folder, &level).is_err());
    assert_eq!(std::fs::read(&level).unwrap(), old_level);
    let _ = std::fs::remove_dir_all(&root);
}
