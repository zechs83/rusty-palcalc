//! Which files make up a world, for a world folder (Steam, or a server) and for an Xbox /
//! Game Pass world ([`crate::game_pass`]).

use std::path::{Path, PathBuf};

use crate::game_pass;

/// A world's save files, by what they hold. Each list is one save, in parts when the game
/// split it; empty when it isn't there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldFiles {
    pub level: Vec<PathBuf>,
    pub level_meta: Vec<PathBuf>,
    pub local_data: Vec<PathBuf>,
    pub world_option: Vec<PathBuf>,
    /// By name.
    pub players: Vec<PlayerSave>,
    /// The account's `GlobalPalStorage`, shared by its worlds.
    pub global_palbox: Vec<PathBuf>,
}

/// A player's save and Dimensional Pal Storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerSave {
    /// The file name without `.sav`; Palworld names it after the player's ID, without dashes.
    pub stem: String,
    pub files: Vec<PathBuf>,
    pub dps: Vec<PathBuf>,
}

impl WorldFiles {
    pub fn find(world_folder: &Path) -> WorldFiles {
        match game_pass::account_of(world_folder) {
            Some((account, id)) => WorldFiles {
                level: account.files(id, "Level"),
                level_meta: account.files(id, "LevelMeta"),
                local_data: account.files(id, "LocalData"),
                world_option: account.files(id, "WorldOption"),
                players: account
                    .player_ids(id)
                    .into_iter()
                    .map(|player| PlayerSave {
                        stem: player.to_owned(),
                        files: account.files(id, &format!("Players-{player}")),
                        dps: account.files(id, &format!("Players-{player}_dps")),
                    })
                    .filter(|p| !p.files.is_empty())
                    .collect(),
                global_palbox: account.global_palbox(),
            },
            None => WorldFiles {
                level: parts(world_folder, "Level.sav"),
                level_meta: parts(world_folder, "LevelMeta.sav"),
                local_data: parts(world_folder, "LocalData.sav"),
                world_option: parts(world_folder, "WorldOption.sav"),
                players: players(&world_folder.join("Players")),
                global_palbox: world_folder
                    .parent()
                    .map(|p| p.join("GlobalPalStorage.sav"))
                    .filter(|p| p.is_file())
                    .into_iter()
                    .collect(),
            },
        }
    }
}

/// The `*.sav` files in `Players/`, by name, each with its `_dps.sav` if there is one.
fn players(folder: &Path) -> Vec<PlayerSave> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.ends_with(".sav")))
        .map(|e| e.path())
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            let stem = name.strip_suffix(".sav").unwrap_or(name).to_owned();
            if stem.ends_with("_dps") {
                return None;
            }
            let dps = folder.join(format!("{stem}_dps.sav"));
            Some(PlayerSave {
                stem,
                files: vec![path],
                dps: dps.is_file().then_some(dps).into_iter().collect(),
            })
        })
        .collect()
}

/// Whether `name` is one of the files making up `base` (`Level.sav`): the same name, or the
/// name followed by `-`, `_`, or a digit, with the same extension (C# `MatchesPath`).
fn is_part_of(name: &str, base: &str) -> bool {
    let (base_name, base_ext) = base.rsplit_once('.').expect("an extension");
    let Some((file_name, ext)) = name.rsplit_once('.') else {
        return false;
    };
    name.starts_with(base_name)
        && ext == base_ext
        && (file_name == base_name
            || file_name[base_name.len()..]
                .starts_with(|c: char| c == '-' || c == '_' || c.is_ascii_digit()))
}

/// The files in `folder` making up `base`, in order of their names (by character code; C#
/// sorts by the language's rules, which can order `-` and `_` the other way). Empty if the
/// folder can't be read.
fn parts(folder: &Path, base: &str) -> Vec<PathBuf> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            is_part_of(&name, base).then(|| {
                let stem = name
                    .rsplit_once('.')
                    .map_or(name.as_str(), |(s, _)| s)
                    .to_owned();
                (stem, e.path())
            })
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_parts_by_name() {
        assert!(is_part_of("Level.sav", "Level.sav"));
        assert!(is_part_of("Level-1.sav", "Level.sav"));
        assert!(is_part_of("Level_2.sav", "Level.sav"));
        assert!(is_part_of("Level3.sav", "Level.sav"));
        assert!(!is_part_of("LevelMeta.sav", "Level.sav"));
        assert!(!is_part_of("level.sav", "Level.sav"));
        assert!(!is_part_of("Level.sav.bak", "Level.sav"));
        assert!(!is_part_of("Level.x.sav", "Level.sav"));
        assert!(is_part_of("LevelMeta-1.sav", "LevelMeta.sav"));
    }
}
