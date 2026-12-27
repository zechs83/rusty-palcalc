//! Writes made-up worlds the way the Xbox app keeps them (see palcalc-savegame's
//! `game_pass` module).

use std::path::Path;

/// One named folder: its name in the index, and the data file in it.
pub struct Named {
    pub name: String,
    pub data: Vec<u8>,
    pub kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    /// Halfway through an upload: the two file names differ, and only the second is there.
    Uploading,
    /// In the index, but its folder is empty.
    NotDownloaded,
}

pub fn named(name: impl Into<String>, data: Vec<u8>) -> Named {
    Named {
        name: name.into(),
        data,
        kind: Kind::Normal,
    }
}

/// The marker in front of an Xbox save's usual header.
pub fn wrap(save: &[u8]) -> Vec<u8> {
    let mut out = b"\x34\x12\0\0\x01\0\0\0CNK0".to_vec();
    out.extend_from_slice(save);
    out
}

/// The index names for one world folder's files, given as (`Players/0001.sav`, bytes).
/// `Level.sav` becomes a wrapped `Level-01`.
pub fn world(id: &str, files: &[(String, Vec<u8>)]) -> Vec<Named> {
    files
        .iter()
        .map(|(path, data)| {
            let name = path.trim_end_matches(".sav").replace('/', "-");
            if name == "Level" {
                named(format!("{id}-Level-01"), wrap(data))
            } else {
                named(format!("{id}-{name}"), data.clone())
            }
        })
        .collect()
}

pub fn write_account(folder: &Path, entries: &[Named]) {
    let u32s = |out: &mut Vec<u8>, n: usize| out.extend_from_slice(&(n as u32).to_le_bytes());
    let text = |out: &mut Vec<u8>, s: &str| {
        out.extend_from_slice(&(s.len() as u32).to_le_bytes());
        out.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
    };
    let guid = |n: usize, k: u8| {
        let mut g = [k; 16];
        g[..4].copy_from_slice(&(n as u32 + 1).to_le_bytes());
        g
    };
    let file_name = |g: &[u8; 16]| {
        let order = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
        order
            .iter()
            .map(|&i: &usize| format!("{:02X}", g[i]))
            .collect::<String>()
    };

    let mut index = Vec::new();
    u32s(&mut index, 14);
    u32s(&mut index, entries.len());
    text(&mut index, "");
    text(
        &mut index,
        "PocketpairInc.Palworld_ad4psfrxyesvt!AppPalShipping",
    );
    index.extend_from_slice(&[0; 12]);
    text(&mut index, "00000000-0000-0000-0000-000000000000");
    index.extend_from_slice(&[0; 8]);
    for (i, e) in entries.iter().enumerate() {
        let (folder_id, first, second) = (guid(i, 1), guid(i, 2), guid(i, 3));
        text(&mut index, &e.name);
        text(&mut index, &e.name);
        text(&mut index, "\"0x8DD23C5\"");
        index.push(7);
        u32s(&mut index, 1);
        index.extend_from_slice(&folder_id);
        index.extend_from_slice(&(i as u64).to_le_bytes());
        index.extend_from_slice(&[0; 8]);
        index.extend_from_slice(&(e.data.len() as u64).to_le_bytes());

        let dir = folder.join(file_name(&folder_id));
        std::fs::create_dir_all(&dir).expect("folder");
        if e.kind == Kind::NotDownloaded {
            continue;
        }
        let mut container = Vec::new();
        u32s(&mut container, 4);
        u32s(&mut container, 1);
        let mut name: Vec<u8> = "Data".encode_utf16().flat_map(u16::to_le_bytes).collect();
        name.resize(128, 0);
        container.extend(name);
        let stored = if e.kind == Kind::Uploading {
            second
        } else {
            first
        };
        container.extend_from_slice(&first);
        container.extend_from_slice(&stored);
        std::fs::write(dir.join("container.7"), container).expect("write");
        std::fs::write(dir.join(file_name(&stored)), &e.data).expect("write");
    }
    std::fs::write(folder.join("containers.index"), index).expect("write");
}
