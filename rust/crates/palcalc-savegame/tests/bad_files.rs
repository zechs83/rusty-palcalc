//! A world with a file that can't be read, or two storage files for one player, is refused
//! with a message naming the file.

mod common;

use std::path::{Path, PathBuf};

use common::worlds;
use palcalc_data::GameData;
use palcalc_savegame::load_world;

fn write(root: &Path, files: &[(String, Vec<u8>)]) {
    let _ = std::fs::remove_dir_all(root);
    for (path, data) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("folder");
        std::fs::write(path, data).expect("write");
    }
}

#[test]
fn the_message_names_the_bad_file() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("bad-files");
    write(&root, &worlds::files());
    let refused = |world: &str| {
        load_world(&root.join(world), GameData::embedded())
            .expect_err("the world is refused")
            .to_string()
    };

    let player = format!("Players/{:032X}", 1);
    for (path, name) in [
        (format!("world/{player}.sav"), format!("{player}.sav")),
        (
            format!("world/{player}_dps.sav"),
            format!("{player}_dps.sav"),
        ),
        ("world/Level.sav".into(), "Level.sav".into()),
        ("GlobalPalStorage.sav".into(), "GlobalPalStorage.sav".into()),
    ] {
        let path = root.join("full").join(path);
        let whole = std::fs::read(&path).expect("the file");
        std::fs::write(&path, &whole[..whole.len() - 40]).expect("write");
        let message = refused("full/world");
        assert!(
            message.starts_with(&format!("{name} may be damaged")),
            "{message}"
        );
        std::fs::write(&path, whole).expect("write");
    }
    load_world(&root.join("full/world"), GameData::embedded()).expect("the whole world loads");

    let message = refused("edge-same-player/world");
    assert!(
        message.starts_with("Players/A_dps.sav and Players/B_dps.sav belong to the same player."),
        "{message}"
    );
}
