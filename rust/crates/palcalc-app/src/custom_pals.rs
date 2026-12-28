//! `data/custom-pals.json`: Pals people add by hand, in named containers, for each world
//! (C# `CustomContainer` and `SaveCustomizations`). They're used like the save's own Pals,
//! and never touch the save.
//!
//! Differences from the original: the file is only written after a change, and a Pal,
//! passive, or attack the game data no longer has stays in the file and is only left out
//! of searches. (The original rewrites its file a few seconds after opening, and one
//! unknown name loses every custom Pal.)

use palcalc_data::{GameData, Gender, PalIdx, PassiveRef};
use palcalc_savegame::{LocationType, PalInstance, PalLocation};
use serde::{Deserialize, Serialize};

use crate::remembered::same_path;
use crate::target::validate_name;

/// The file's name in the data folder.
pub const CUSTOM_PALS_FILE: &str = "custom-pals.json";

/// Boxes in the editor.
pub const PASSIVE_BOXES: usize = 4;
pub const ATTACK_BOXES: usize = 6;

/// The whole file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomPalsFile {
    pub version: u32,
    #[serde(default)]
    pub worlds: Vec<World>,
    /// The names of the blank saves ([`crate::blank_saves`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blank_saves: Vec<String>,
}

impl Default for CustomPalsFile {
    fn default() -> Self {
        CustomPalsFile {
            version: 1,
            worlds: Vec::new(),
            blank_saves: Vec::new(),
        }
    }
}

/// One world's containers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct World {
    pub world_folder: String,
    #[serde(default)]
    pub containers: Vec<Container>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Container {
    /// Unlike the world's other containers', ignoring case.
    pub name: String,
    #[serde(default)]
    pub pals: Vec<CustomPal>,
}

/// A Pal as it's edited. Names are the game's internal ones; `null` is an empty box.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomPal {
    /// Without one, the Pal isn't used yet.
    pub species: Option<String>,
    pub female: bool,
    /// HP, attack, and defense.
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
    pub passives: Vec<Option<String>>,
    pub attacks: Vec<Option<String>>,
}

/// Puts `value` in box `i`, keeping the other boxes where they are.
pub fn set_box(boxes: &mut Vec<Option<String>>, i: usize, value: Option<String>) {
    if boxes.len() <= i {
        boxes.resize(i + 1, None);
    }
    boxes[i] = value;
    while boxes.last().is_some_and(Option::is_none) {
        boxes.pop();
    }
}

impl CustomPal {
    /// Its species, when it has one the game data knows.
    pub fn pal(&self, db: &GameData) -> Option<PalIdx> {
        db.pal_by_internal_name(self.species.as_deref()?)
    }

    pub fn gender(&self) -> Gender {
        if self.female {
            Gender::Female
        } else {
            Gender::Male
        }
    }

    pub fn iv_mut(&mut self, which: usize) -> Option<&mut i32> {
        [&mut self.iv_hp, &mut self.iv_attack, &mut self.iv_defense]
            .into_iter()
            .nth(which)
    }

    /// The Pal as the save's own are kept, or `None` while it has no species. As in the
    /// original, it's level 1 and knows only the attacks chosen for it.
    fn instance(&self, db: &GameData, container: &str, index: usize) -> Option<PalInstance> {
        let mut passives: Vec<PassiveRef> = Vec::new();
        for name in self.passives.iter().flatten() {
            let passive = db.standard_passive_by_internal_name(name);
            if matches!(passive, PassiveRef::Known(_)) && !passives.contains(&passive) {
                passives.push(passive);
            }
        }
        let mut attacks = Vec::new();
        for name in self.attacks.iter().flatten() {
            let attack = db.attack_by_internal_name(name);
            if matches!(attack, palcalc_data::AttackRef::Known(_)) && !attacks.contains(&attack) {
                attacks.push(attack);
            }
        }
        let iv = |iv: i32| iv.clamp(0, 100);
        Some(PalInstance {
            pal: self.pal(db)?,
            instance_id: None,
            external_container_id: None,
            nickname: None,
            level: 1,
            owner_player_id: None,
            location: PalLocation {
                container_id: container.to_owned(),
                location_type: LocationType::Custom,
                index: index as i32,
            },
            gender: self.gender(),
            passives,
            rank: 1,
            equipped_attacks: attacks.clone(),
            attacks,
            is_on_expedition: false,
            iv_hp: iv(self.iv_hp),
            iv_shot: iv(self.iv_attack),
            iv_defense: iv(self.iv_defense),
            iv_melee: 0,
        })
    }
}

/// Every usable Pal in the containers, in order. Each one's location has its container's
/// name and its place there.
pub fn instances(db: &GameData, containers: &[Container]) -> Vec<PalInstance> {
    let pals = containers.iter().flat_map(|container| {
        let pals = container.pals.iter().enumerate();
        pals.filter_map(|(i, pal)| pal.instance(db, &container.name, i))
    });
    pals.collect()
}

/// Tells whether the usable Pals changed since a search: 0 when there are none.
pub fn fingerprint(pals: &[PalInstance]) -> u64 {
    if pals.is_empty() {
        return 0;
    }
    let text = serde_json::to_string(pals).unwrap_or_default();
    // FNV-1a.
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash: u64, b| {
        (hash ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Why a container can't be called `name`; empty when it can.
pub fn name_error(containers: &[Container], name: &str, except: Option<usize>) -> String {
    let names = containers.iter().map(|c| c.name.as_str());
    validate_name(names, "custom container", name, except)
}

impl CustomPalsFile {
    pub fn from_json(bytes: &[u8]) -> Result<CustomPalsFile, String> {
        serde_json::from_slice(bytes).map_err(|e| e.to_string())
    }

    pub fn to_json(&self) -> String {
        // Writing plain structs can't fail.
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// The containers made for a world.
    pub fn containers(&self, world_folder: &str) -> &[Container] {
        self.worlds
            .iter()
            .find(|w| same_path(&w.world_folder, world_folder))
            .map_or(&[], |w| &w.containers)
    }

    pub fn set_containers(&mut self, world_folder: &str, containers: Vec<Container>) {
        let at = (self.worlds.iter()).position(|w| same_path(&w.world_folder, world_folder));
        match at {
            Some(at) if containers.is_empty() => {
                self.worlds.remove(at);
            }
            Some(at) => self.worlds[at].containers = containers,
            None if containers.is_empty() => {}
            None => self.worlds.push(World {
                world_folder: world_folder.to_owned(),
                containers,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lamball() -> CustomPal {
        CustomPal {
            species: Some("SheepBall".into()),
            female: true,
            iv_hp: 90,
            iv_attack: 500,
            passives: vec![
                None,
                Some("MoveSpeed_up_3".into()),
                Some("MoveSpeed_up_3".into()),
                Some("Gone_From_The_Game".into()),
            ],
            attacks: vec![Some("AquaJet".into())],
            ..CustomPal::default()
        }
    }

    #[test]
    fn only_whole_pals_are_used() {
        let db = GameData::embedded();
        let unknown = CustomPal {
            species: Some("Gone_From_The_Game".into()),
            ..CustomPal::default()
        };
        let containers = [
            Container {
                name: "Wanted".into(),
                pals: vec![CustomPal::default(), unknown, lamball()],
            },
            Container::default(),
        ];
        let pals = instances(db, &containers);
        assert_eq!(pals.len(), 1);
        let pal = &pals[0];
        assert_eq!(db.pal(pal.pal).name, "Lamball");
        assert_eq!((pal.gender, pal.level), (Gender::Female, 1));
        assert_eq!((pal.iv_hp, pal.iv_shot, pal.iv_defense), (90, 100, 0));
        assert_eq!(pal.passives.len(), 1, "once, and only known ones");
        assert_eq!(pal.attacks.len(), 1);
        assert_eq!(pal.equipped_attacks, pal.attacks);
        assert_eq!(pal.location.container_id, "Wanted");
        assert_eq!(pal.location.index, 2, "its place in the container");

        assert_eq!(fingerprint(&[]), 0);
        let before = fingerprint(&pals);
        assert_ne!(before, 0);
        let mut changed = pals.clone();
        changed[0].iv_hp = 91;
        assert_ne!(fingerprint(&changed), before);
    }

    #[test]
    fn the_file_keeps_what_the_game_data_does_not_know() {
        let mut file = CustomPalsFile::default();
        let containers = vec![Container {
            name: "Wanted".into(),
            pals: vec![lamball()],
        }];
        file.set_containers("/saves/one", containers.clone());
        file.set_containers("/saves/two", Vec::new());
        assert_eq!(file.worlds.len(), 1);
        let read = CustomPalsFile::from_json(file.to_json().as_bytes()).unwrap();
        assert_eq!(read, file);
        assert_eq!(read.containers("/saves/one"), containers);
        assert!(read.containers("/saves/two").is_empty());
        file.set_containers("/saves/one", Vec::new());
        assert!(file.worlds.is_empty());

        // Missing values keep their defaults; other text is an error.
        let short = br#"{"version":1,"worlds":[{"worldFolder":"a","containers":[{"name":"b","pals":[{}]}]}]}"#;
        let read = CustomPalsFile::from_json(short).unwrap();
        assert_eq!(read.containers("a")[0].pals, [CustomPal::default()]);
        assert!(CustomPalsFile::from_json(b"not json").is_err());
    }

    #[test]
    fn boxes_stay_where_they_are() {
        let mut boxes = Vec::new();
        set_box(&mut boxes, 2, Some("a".into()));
        assert_eq!(boxes, [None, None, Some("a".into())]);
        set_box(&mut boxes, 0, Some("b".into()));
        set_box(&mut boxes, 2, None);
        assert_eq!(boxes, [Some("b".into())]);
    }

    #[test]
    fn names_are_used_once() {
        let containers = [Container {
            name: "Wanted".into(),
            ..Container::default()
        }];
        assert_eq!(name_error(&containers, "Other", None), "");
        assert_eq!(name_error(&containers, " wanted ", Some(0)), "");
        assert!(name_error(&containers, " wanted ", None).contains("already"));
    }
}
