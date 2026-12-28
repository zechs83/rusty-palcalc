//! Blank saves (C# "virtual saves"): a save with nothing in it but the Pals people add by
//! hand ([`crate::custom_pals`]), for those who can't get at their save files, such as on
//! a console.
//!
//! One goes by a made-up path, `blank:<name>`, wherever a world folder would be, so recent
//! saves, "Start here next time", and saved paths treat it like any other. It's never a
//! folder on disk. The names are in `custom-pals.json`.

use std::path::PathBuf;
use std::time::SystemTime;

use palcalc_savegame::{LoadedWorld, WorldContents};

use crate::target::validate_name;

const PREFIX: &str = "blank:";

/// What a blank save goes by instead of a world folder.
pub fn path(name: &str) -> String {
    format!("{PREFIX}{name}")
}

/// The blank save's name, if that's what `path` is.
pub fn name_of(path: &str) -> Option<&str> {
    path.trim().strip_prefix(PREFIX)
}

/// The world a blank save loads as.
pub fn world(name: &str) -> LoadedWorld {
    LoadedWorld {
        world_folder: PathBuf::from(path(name)),
        world_name: name.to_owned(),
        host_player_name: None,
        host_player_level: None,
        in_game_day: None,
        is_server_save: false,
        // Always the same, so its paths never count as older than the save.
        last_modified: SystemTime::UNIX_EPOCH,
        contents: WorldContents {
            pals: Vec::new(),
            players: Vec::new(),
            guilds: Vec::new(),
            bases: Vec::new(),
            containers: Vec::new(),
        },
        player_files: Vec::new(),
        has_global_palbox: false,
        warnings: Vec::new(),
    }
}

/// Why a new blank save can't be called `name`; empty when it can.
pub fn name_error(names: &[String], name: &str) -> String {
    validate_name(names.iter().map(String::as_str), "blank save", name, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::load_save::{recent_entry, save_choices};
    use crate::saves::{load_save, normalize_save_path};
    use palcalc_data::GameData;

    #[test]
    fn a_blank_save_loads_by_its_path() {
        // Names that would mean something as a path are only names.
        for name in ["My console world", "Level.sav", "~/a/../b", "\"quoted\""] {
            let path = path(name);
            assert_eq!(name_of(&path), Some(name));
            assert_eq!(normalize_save_path(Some(&path), "/home/x"), path);
            let world = load_save(&path, "/home/x", GameData::embedded()).unwrap();
            assert_eq!(world.world_name, name);
            assert_eq!(world.world_folder.to_str(), Some(path.as_str()));
            assert!(world.contents.pals.is_empty());

            let entry = recent_entry(&world, crate::files::DateTime::MIN);
            let (choices, selected) = save_choices(&[entry], &[], &path);
            assert_eq!((choices.len(), selected), (1, Some(0)));
            assert_eq!(choices[0].label, name);
            assert!(choices[0].detail().starts_with("Blank save"));
        }
        assert_eq!(name_of("/saves/blank:one"), None);
    }

    #[test]
    fn names_are_used_once() {
        let names = ["Console".to_owned()];
        assert_eq!(name_error(&names, "Other"), "");
        assert!(name_error(&names, " console ").contains("already"));
        assert!(!name_error(&names, " ").is_empty());
    }
}
