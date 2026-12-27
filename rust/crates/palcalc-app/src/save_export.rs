//! Export Save (C# `CommonSaveOperationsViewModel.ExportSave`): a ZIP of the loaded world's
//! save files under their usual names, to share or keep. An Xbox / Game Pass world becomes
//! an ordinary world folder.
//!
//! Unlike the original, each player's Dimensional Pal Storage goes in too, and the Game
//! Pass files don't go in a second time under their own names. The Global Palbox isn't part
//! of a world, so neither puts it in.

use std::io;
use std::path::{Path, PathBuf};

use palcalc_savegame::WorldFiles;

use crate::crash_log::{Entry, Unreadable, write_zip};

const ATTEMPTS: usize = 3;

/// The file name the save dialog suggests, from the world's folder and the one above it
/// (the Steam user or Game Pass account).
pub fn default_file_name(world_folder: &Path) -> String {
    let name = |p: Option<&Path>| {
        p.and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
    };
    let names: Vec<String> = [name(world_folder.parent()), name(Some(world_folder))]
        .into_iter()
        .flatten()
        .collect();
    format!("Palworld-{}.zip", names.join("-"))
}

/// A world's files by the names an ordinary world folder has. A save in several parts gets
/// numbered names, in order.
pub fn entries(files: WorldFiles) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut add = |name: &str, parts: Vec<PathBuf>| {
        // (as wide as the last number, because the parts are read back in name order)
        let width = parts.len().saturating_sub(1).to_string().len();
        let single = parts.len() == 1;
        for (n, path) in parts.into_iter().enumerate() {
            let name = if single {
                format!("{name}.sav")
            } else {
                format!("{name}-{n:0width$}.sav")
            };
            out.push(Entry { name, path });
        }
    };
    add("Level", files.level);
    add("LevelMeta", files.level_meta);
    add("LocalData", files.local_data);
    add("WorldOption", files.world_option);
    for player in files.players {
        add(&format!("Players/{}", player.stem), player.files);
        add(&format!("Players/{}_dps", player.stem), player.dps);
    }
    out
}

/// Writes the world's ZIP to `out`, replacing it. Nothing is written when a file can't be
/// read, so a ZIP is never missing one.
///
/// Palworld gives a Game Pass save's files new names every time it saves, so when one is
/// gone, the world is looked up again, up to 3 times in all.
pub fn export(world_folder: &Path, out: &Path) -> io::Result<()> {
    let mut attempt = 1;
    loop {
        let result = export_once(world_folder, out);
        match &result {
            Err(e) if e.kind() == io::ErrorKind::NotFound && attempt < ATTEMPTS => attempt += 1,
            _ => return result,
        }
    }
}

fn export_once(world_folder: &Path, out: &Path) -> io::Result<()> {
    let files = WorldFiles::find(world_folder);
    if files.level.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "the save's files are no longer there",
        ));
    }
    let entries = entries(files);
    let target = std::fs::canonicalize(out).ok();
    for entry in &entries {
        // Before touching `out`, so a problem here can't cost an older export.
        std::fs::File::open(&entry.path)?;
        if target.is_some() && std::fs::canonicalize(&entry.path).ok() == target {
            return Err(io::Error::other("that file is part of the save itself"));
        }
    }
    write_zip(out, &entries, Unreadable::Fail)
}

pub fn done_note(path: &Path) -> String {
    format!("Save exported to {}.", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(
            default_file_name(Path::new("saves/0123/ABCD")),
            "Palworld-0123-ABCD.zip"
        );
        assert_eq!(default_file_name(Path::new("ABCD")), "Palworld-ABCD.zip");
        let names = |parts: usize| -> Vec<String> {
            entries(WorldFiles {
                level: vec![PathBuf::from("x"); parts],
                ..Default::default()
            })
            .into_iter()
            .map(|e| e.name)
            .collect()
        };
        assert_eq!(names(1), ["Level.sav"]);
        assert_eq!(names(2), ["Level-0.sav", "Level-1.sav"]);
        // Still in order when sorted by name.
        let many = names(12);
        assert_eq!((&*many[2], &*many[11]), ("Level-02.sav", "Level-11.sav"));
        assert!(many.is_sorted());
    }
}
