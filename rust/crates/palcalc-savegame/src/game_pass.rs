//! Xbox / Game Pass saves: finds a world's files inside the Xbox app's save folder, like
//! PalCalc.SaveReader's `SaveFile/Xbox/` classes and `XboxSaveGame`. Read only.
//!
//! There's no folder per world. Each Xbox account has one folder under
//! `%LOCALAPPDATA%\Packages\PocketpairInc.Palworld_…\SystemAppData\wgs`, holding
//! `containers.index` and many folders with coded names. The index names each of those: a
//! world's files are `<world ID>-Level-01`, `-LevelMeta`, `-LocalData`, `-WorldOption`,
//! `-Players-<player ID>`, and `-Players-<player ID>_dps`; the account's `GlobalPalStorage`
//! has no world ID. Inside a named folder, `container.<n>` gives the coded name of the file
//! with the data, an ordinary Palworld save.
//!
//! The rest of the program knows a world by its folder, so a Game Pass world goes by
//! `<account folder>/<world ID>`, which isn't a real folder. [`crate::files::WorldFiles`]
//! turns either kind into the real files.

use std::path::{Path, PathBuf};

/// The file in an account's folder that names everything else.
pub const INDEX_FILE: &str = "containers.index";

/// The index version current saves use; it has 8 more bytes in its header than older ones.
const INDEX_VERSION: u32 = 14;

/// One named folder in `containers.index`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct IndexEntry {
    name: String,
    /// Which `container.<n>` file is current.
    number: u8,
    folder: String,
    /// When it was last saved (Windows file time).
    saved: u64,
}

/// Reads little-endian values; `None` past the end, so damaged files can't cause a crash.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(n)?;
        self.0 = rest;
        Some(taken)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    /// A length in characters, then UTF-16 text.
    fn text(&mut self) -> Option<String> {
        let len = usize::try_from(self.u32()?).ok()?.checked_mul(2)?;
        Some(utf16(self.take(len)?))
    }

    /// A GUID, as the Xbox app names files and folders after it.
    fn coded_name(&mut self) -> Option<String> {
        const ORDER: [usize; 16] = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
        let guid = self.take(16)?;
        Some(ORDER.iter().map(|&i| format!("{:02X}", guid[i])).collect())
    }
}

fn utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16_lossy(&units)
        .trim_end_matches('\0')
        .to_owned()
}

/// The entries of `containers.index` (C# `Container.TryParse`); `None` when it's damaged.
fn read_index(bytes: &[u8]) -> Option<Vec<IndexEntry>> {
    let mut b = Bytes(bytes);
    let version = b.u32()?;
    let count = b.u32()?;
    b.text()?; // a name for people, usually empty
    b.text()?; // the game's package name
    b.take(12)?;
    b.text()?; // the index's own GUID
    if version == INDEX_VERSION {
        b.take(8)?;
    }
    let mut entries = Vec::new();
    for _ in 0..count {
        let name = b.text()?;
        b.text()?; // the name again
        b.text()?; // the cloud copy's ID
        let number = b.take(1)?[0];
        b.take(4)?;
        let folder = b.coded_name()?;
        let saved = b.u64()?;
        b.take(16)?; // unknown, and the size
        entries.push(IndexEntry {
            name,
            number,
            folder,
            saved,
        });
    }
    Some(entries)
}

/// The data file a `container.<n>` file points to (C# `ContainerFile.TryParse`). It gives
/// two names, which differ while a save is being uploaded; the first that's there is used.
fn data_file(folder: &Path, number: u8) -> Option<PathBuf> {
    let bytes = std::fs::read(folder.join(format!("container.{number}"))).ok()?;
    let mut b = Bytes(&bytes);
    b.u32()?;
    for _ in 0..b.u32()? {
        let name = utf16(b.take(128)?);
        let files = [b.coded_name()?, b.coded_name()?];
        if name == "Data" {
            return files.iter().map(|f| folder.join(f)).find(|f| f.is_file());
        }
    }
    None
}

/// What a name in the index stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SaveName<'a> {
    /// Empty for the account's own files.
    world_id: &'a str,
    /// `Level`, `LevelMeta`, `Players-<ID>`, …
    base: &'a str,
    /// The `01` of `Level-01`.
    part: Option<u32>,
}

/// `None` for backups (`<world ID>-Slot1-Level-01`) and names without a world ID, other
/// than the Global Palbox.
fn save_name(name: &str) -> Option<SaveName<'_>> {
    let (world_id, rest) = name.split_once('-').unwrap_or(("", name));
    if world_id.is_empty() && rest != GLOBAL_PALBOX {
        return None;
    }
    let (base, part) = match rest.rsplit_once('-') {
        Some((base, n)) if n.len() == 2 => match n.parse() {
            Ok(n) => (base, Some(n)),
            Err(_) => (rest, None),
        },
        _ => (rest, None),
    };
    let is_backup = base.strip_prefix("Slot").is_some_and(|r| {
        r.split_once('-')
            .is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    });
    (!is_backup).then_some(SaveName {
        world_id,
        base,
        part,
    })
}

const GLOBAL_PALBOX: &str = "GlobalPalStorage";

/// An account's folder, read once.
#[derive(Debug, Clone)]
pub(crate) struct Account {
    folder: PathBuf,
    entries: Vec<IndexEntry>,
}

impl Account {
    /// `None` when `folder` has no readable `containers.index`.
    pub(crate) fn open(folder: &Path) -> Option<Account> {
        let bytes = std::fs::read(folder.join(INDEX_FILE)).ok()?;
        Some(Account {
            folder: folder.to_path_buf(),
            entries: read_index(&bytes)?,
        })
    }

    /// The files making up `base` for `world_id`, in order. A save split into numbered parts
    /// is joined in that order, as the original does. An unnumbered `Level` beside
    /// `Level-01` is left over from before Palworld numbered them, so it's skipped (the
    /// original puts it last, where it's never read).
    pub(crate) fn files(&self, world_id: &str, base: &str) -> Vec<PathBuf> {
        let mut found: Vec<(Option<u32>, &IndexEntry)> = Vec::new();
        for entry in &self.entries {
            let Some(name) = save_name(&entry.name) else {
                continue;
            };
            if name.world_id != world_id || name.base != base {
                continue;
            }
            // (the same name twice hasn't been seen; the newest would be the current one)
            match found.iter_mut().find(|(part, _)| *part == name.part) {
                Some(same) if same.1.saved < entry.saved => same.1 = entry,
                Some(_) => {}
                None => found.push((name.part, entry)),
            }
        }
        if found.iter().any(|(part, _)| part.is_some()) {
            found.retain(|(part, _)| part.is_some());
        }
        found.sort_by_key(|(part, _)| *part);
        found
            .into_iter()
            .filter_map(|(_, e)| data_file(&self.folder.join(&e.folder), e.number))
            .collect()
    }

    pub(crate) fn global_palbox(&self) -> Vec<PathBuf> {
        self.files("", GLOBAL_PALBOX)
    }

    /// The IDs of the world's players that have a player file, sorted.
    pub(crate) fn player_ids(&self, world_id: &str) -> Vec<&str> {
        let mut ids: Vec<&str> = self
            .entries
            .iter()
            .filter_map(|e| save_name(&e.name))
            .filter(|n| n.world_id == world_id)
            .filter_map(|n| n.base.strip_prefix("Players-"))
            .filter(|id| !id.ends_with("_dps"))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// The IDs of the worlds whose level is there, sorted. The index also keeps worlds
    /// with only leftovers, such as another player's world this account once joined.
    fn world_ids(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self
            .entries
            .iter()
            .filter_map(|e| save_name(&e.name))
            .filter(|n| n.base == "Level")
            .map(|n| n.world_id)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|id| !self.files(id, "Level").is_empty());
        ids
    }
}

/// Whether `folder` is an Xbox account's save folder.
pub fn is_account_folder(folder: &Path) -> bool {
    folder.join(INDEX_FILE).is_file()
}

/// The worlds in an account's folder, as the paths this program knows them by.
pub fn worlds(account_folder: &Path) -> Vec<PathBuf> {
    Account::open(account_folder)
        .map(|a| {
            a.world_ids()
                .iter()
                .map(|id| account_folder.join(id))
                .collect()
        })
        .unwrap_or_default()
}

/// The account and world ID when `world_folder` is a Game Pass world's path. Whether that
/// world is in the account isn't checked.
pub(crate) fn account_of(world_folder: &Path) -> Option<(Account, &str)> {
    if world_folder.is_dir() {
        return None;
    }
    let id = world_folder.file_name()?.to_str()?;
    Some((Account::open(world_folder.parent()?)?, id))
}

/// Whether `path` stands for a Game Pass world that's there.
pub fn is_world(path: &Path) -> bool {
    account_of(path).is_some_and(|(account, id)| account.world_ids().contains(&id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_in_the_index() {
        let name = |n| save_name(n).map(|s| (s.world_id, s.base, s.part));
        assert_eq!(name("AB12-Level-01"), Some(("AB12", "Level", Some(1))));
        assert_eq!(name("AB12-Level"), Some(("AB12", "Level", None)));
        assert_eq!(name("AB12-LevelMeta"), Some(("AB12", "LevelMeta", None)));
        assert_eq!(
            name("AB12-Players-0001_dps"),
            Some(("AB12", "Players-0001_dps", None))
        );
        assert_eq!(name("GlobalPalStorage"), Some(("", GLOBAL_PALBOX, None)));
        for skipped in [
            "AB12-Slot1-Level-01",
            "AB12-Slot12-Players-0001",
            "UserOption",
            "GDKBackupTimestamps",
            "",
        ] {
            assert_eq!(name(skipped), None, "{skipped}");
        }
    }

    #[test]
    fn coded_names_swap_the_first_groups() {
        let guid: Vec<u8> = (0..16).collect();
        assert_eq!(
            Bytes(&guid).coded_name().as_deref(),
            Some("030201000504070608090A0B0C0D0E0F")
        );
        assert_eq!(Bytes(&guid[1..]).coded_name(), None);
    }

    #[test]
    fn a_damaged_index_is_refused() {
        assert_eq!(read_index(b""), None);
        // More entries, or longer text, than there are bytes for.
        let mut index = Vec::new();
        for n in [INDEX_VERSION, u32::MAX, 0, 0] {
            index.extend_from_slice(&n.to_le_bytes());
        }
        index.extend_from_slice(&[0; 12 + 4 + 8]);
        assert_eq!(read_index(&index), None);
        index[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(read_index(&index), None);
    }
}
