//! The save line `--self-check` writes: the world's name and its Pal and player counts, or
//! why the save can't be used. Folders: the made-up worlds from palcalc-savegame's tests and
//! damaged copies, and paths that aren't worlds.
//!
//! What's read from a world is compared with C# in palcalc-savegame's `world_parity.rs`, and
//! the self-check's sample search in `solver_parity/main.rs`.

mod common;

#[path = "../../palcalc-savegame/tests/common/mod.rs"]
mod savegame_common;

use std::path::{Path, PathBuf};

use palcalc_app::saves::{home_folder, resolve_world_folder};
use palcalc_app::self_check::save_line;
use palcalc_data::GameData;
use palcalc_savegame::load_world;

/// World folders (with a whole `Level.sav`) under `root`, sorted.
fn world_folders(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if e.file_name() == "Level.sav" {
                out.push(dir.clone());
            }
        }
    }
    out.sort();
    out
}

#[test]
fn save_lines_tell_what_loaded() {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("self-check-worlds");
    let _ = std::fs::remove_dir_all(&root);
    let files = savegame_common::worlds::files()
        .into_iter()
        .chain(savegame_common::worlds::damaged(40, 0x4C5E1F));
    for (path, bytes) in files {
        let at = root.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    let s = |p: PathBuf| p.to_str().unwrap().to_owned();
    let mut inputs: Vec<String> = world_folders(&root).into_iter().map(s).collect();
    inputs.extend([
        s(root.join("nowhere")),
        s(root.clone()),
        s(root.join("damaged")),
        s(root.join("full")),
        s(root.join("full").join("world").join("Level.sav")),
        String::new(),
    ]);

    let db = GameData::embedded();
    let home = home_folder();
    let (mut loaded, mut refused) = (0, 0);
    for input in &inputs {
        let line = save_line(input, &home, db).replace("\r\n", "\n");
        if let Some(rest) = line.strip_prefix("OK   save: ") {
            let folder = resolve_world_folder(Some(input), &home).expect("the loaded world folder");
            let world = load_world(Path::new(&folder), db).expect("the world loads");
            let (pals, players) = (world.contents.pals.len(), world.contents.players.len());
            assert_eq!(
                rest,
                format!("{}, {pals} pals, {players} players", world.world_name),
                "{input}"
            );
            loaded += 1;
        } else {
            assert!(line.starts_with("FAIL save: "), "{input}: {line}");
            assert!(line.len() > "FAIL save: ".len(), "{input}: no reason given");
            refused += 1;
        }
    }
    eprintln!("{loaded} worlds loaded, {refused} refused");
    assert!(loaded > 5 && refused > 3);
    let _ = std::fs::remove_dir_all(&root);
}
