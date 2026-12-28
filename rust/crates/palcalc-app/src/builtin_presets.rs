//! The Passive Skill Presets a new copy of Rusty PalCalc starts with (the original ships
//! none). They are shown while `data/presets.json` doesn't exist yet
//! ([`crate::files::Store::load_presets_or_builtin`]); the first change writes them to that
//! file, and from then on they are ordinary presets. Add Built-in Presets in the presets
//! window brings in the ones a file doesn't have ([`missing`], [`add`]).
//!
//! Each is one to four required passives, by internal name, in the group it starts in. The
//! sets come from player guides for Palworld 1.0 and 1.1, but Early Game is our own pick of
//! common passives.

use palcalc_data::GameData;

use crate::files::{GroupRecord, PassivePresetRecord, PassivePresetsFile};
use crate::groups;
use crate::remembered::{Preset, Remembered, eq_ignore_case};

/// A preset's name and passives.
pub type Builtin = (&'static str, &'static [&'static str]);

pub const BUILTIN_PRESETS: [(&str, &[Builtin]); 5] = [
    (
        "Workers",
        &[
            // Demon's Hand, Remarkable Craftsmanship, Artisan, Work Slave.
            (
                "Fastest Worker",
                &[
                    "WorldTree_CraftSpeed",
                    "CraftSpeed_up3",
                    "CraftSpeed_up2",
                    "PAL_CorporateSlave",
                ],
            ),
            // Demon's Hand, Remarkable Craftsmanship, Artisan, Insomnia.
            (
                "All-Night Worker",
                &[
                    "WorldTree_CraftSpeed",
                    "CraftSpeed_up3",
                    "CraftSpeed_up2",
                    "Nocturnal",
                ],
            ),
            // Remarkable Craftsmanship, Artisan, Heart of the Immovable King, Mastery of Fasting.
            (
                "Low-Upkeep Worker",
                &[
                    "CraftSpeed_up3",
                    "CraftSpeed_up2",
                    "PAL_Sanity_Down_3",
                    "PAL_FullStomach_Down_3",
                ],
            ),
            // Swift, Runner, Nimble, Insomnia.
            (
                "Hauler",
                &[
                    "MoveSpeed_up_3",
                    "MoveSpeed_up_2",
                    "MoveSpeed_up_1",
                    "Nocturnal",
                ],
            ),
            // Ranch Master, Farmhand, Demon's Hand, Remarkable Craftsmanship.
            (
                "Fastest Rancher",
                &[
                    "WorkSuitabilityAddRank_MonsterFarm_2",
                    "WorkSuitabilityAddRank_MonsterFarm_1",
                    "WorldTree_CraftSpeed",
                    "CraftSpeed_up3",
                ],
            ),
        ],
    ),
    (
        "Combat",
        &[
            // Demon God, Musclehead, Ferocious, Serenity.
            (
                "Damage Dealer",
                &[
                    "PAL_ALLAttack_up3",
                    "Noukin",
                    "PAL_ALLAttack_up2",
                    "CoolTimeReduction_Up_1",
                ],
            ),
            // Immortality, Demon God, Serenity, Legend.
            (
                "All-Round Fighter",
                &[
                    "MutationPal_Immortal",
                    "PAL_ALLAttack_up3",
                    "CoolTimeReduction_Up_1",
                    "Legend",
                ],
            ),
            // Diamond Body, Serenity, Immortality, Demon God.
            (
                "Boss Fighter",
                &[
                    "Deffence_up3",
                    "CoolTimeReduction_Up_1",
                    "MutationPal_Immortal",
                    "PAL_ALLAttack_up3",
                ],
            ),
            // Twin-Edged Holy Blade, God of Destruction, Demon God, Serenity.
            (
                "Glass Cannon",
                &[
                    "WorldTree_ATK",
                    "WorldTree_ATK_DEF",
                    "PAL_ALLAttack_up3",
                    "CoolTimeReduction_Up_1",
                ],
            ),
            // Diamond Body, Burly Body, Heavyweight, Legend.
            (
                "Tank",
                &["Deffence_up3", "Deffence_up2", "Deffence_up2_2", "Legend"],
            ),
            // Immortality, Diamond Body, Legend, Serenity.
            (
                "Raid Tank",
                &[
                    "MutationPal_Immortal",
                    "Deffence_up3",
                    "Legend",
                    "CoolTimeReduction_Up_1",
                ],
            ),
        ],
    ),
    (
        "Mounts",
        &[
            // Dimensional Leap, Swift, Legend, Runner.
            (
                "Fastest Mount",
                &[
                    "WorldTree_MoveSpeed",
                    "MoveSpeed_up_3",
                    "Legend",
                    "MoveSpeed_up_2",
                ],
            ),
            // Dimensional Leap, Swift, Legend, Eternal Engine.
            (
                "Long-Distance Flyer",
                &[
                    "WorldTree_MoveSpeed",
                    "MoveSpeed_up_3",
                    "Legend",
                    "Stamina_Up_3",
                ],
            ),
            // Dimensional Leap, Swift, King of the Waves, Ace Swimmer.
            (
                "Fastest Water Mount",
                &[
                    "WorldTree_MoveSpeed",
                    "MoveSpeed_up_3",
                    "SwimSpeed_up_3",
                    "SwimSpeed_up_2",
                ],
            ),
            // Dimensional Leap, Legend, Diamond Body, Idiosyncratic.
            (
                "Combat Mount",
                &[
                    "WorldTree_MoveSpeed",
                    "Legend",
                    "Deffence_up3",
                    "MutationPal_Mutant",
                ],
            ),
        ],
    ),
    (
        "Support",
        &[
            // Vanguard, Stronghold Strategist, Reload Master, Idiosyncratic.
            (
                "Combat Booster",
                &[
                    "TrainerATK_UP_1",
                    "TrainerDEF_UP_1",
                    "ReloadSpeedUp_Passive",
                    "MutationPal_Mutant",
                ],
            ),
            // Mine Foreman, Logging Foreman, Motivational Leader, Wellness Watcher.
            (
                "Gathering Booster",
                &[
                    "TrainerMining_up1",
                    "TrainerLogging_up1",
                    "TrainerWorkSpeed_UP_1",
                    "PlayerSP_DecreaseRate_Passive",
                ],
            ),
            // Philanthropist, Insomnia. More would be mixed into the children.
            (
                "Breeding Farm Parent",
                &["Test_PalEgg_HatchingSpeed_Up", "Nocturnal"],
            ),
            // Lavish Hospitality, Service-Minded.
            (
                "Butcher",
                &["SelfDeathAddItemDrop_up_3", "SelfDeathAddItemDrop_up_2"],
            ),
        ],
    ),
    (
        "Early Game",
        &[
            // Artisan, Serious, Work Slave, Insomnia.
            (
                "Starter Worker",
                &[
                    "CraftSpeed_up2",
                    "CraftSpeed_up1",
                    "PAL_CorporateSlave",
                    "Nocturnal",
                ],
            ),
            // Ferocious, Musclehead, Serenity, Brave.
            (
                "Starter Fighter",
                &[
                    "PAL_ALLAttack_up2",
                    "Noukin",
                    "CoolTimeReduction_Up_1",
                    "PAL_ALLAttack_up1",
                ],
            ),
            // Runner, Nimble, Infinite Stamina, Fit as a Fiddle.
            (
                "Starter Mount",
                &[
                    "MoveSpeed_up_2",
                    "MoveSpeed_up_1",
                    "Stamina_Up_1",
                    "Stamina_Up_2",
                ],
            ),
        ],
    ),
];

/// What versions up to 0.1.0-beta.8 started with and later ones don't. Adding the built-in
/// presets replaces the ones that were never changed.
const RETIRED: [Builtin; 9] = [
    (
        "Combat Pal",
        &["PAL_ALLAttack_up3", "Noukin", "Legend", "PAL_ALLAttack_up2"],
    ),
    (
        "Worker Pal",
        &[
            "CraftSpeed_up3",
            "CraftSpeed_up2",
            "PAL_CorporateSlave",
            "Rare",
        ],
    ),
    (
        "Night Shift Worker",
        &[
            "CraftSpeed_up3",
            "CraftSpeed_up2",
            "PAL_CorporateSlave",
            "Vampire",
        ],
    ),
    (
        "Mount",
        &["MoveSpeed_up_3", "Legend", "MoveSpeed_up_2", "Stamina_Up_3"],
    ),
    (
        "Flying Mount",
        &["MoveSpeed_up_3", "Legend", "Stamina_Up_3", "Stamina_Up_1"],
    ),
    (
        "Water Mount",
        &[
            "SwimSpeed_up_3",
            "SwimSpeed_up_2",
            "SwimSpeed_up_1",
            "MoveSpeed_up_3",
        ],
    ),
    (
        "Rancher",
        &[
            "WorkSuitabilityAddRank_MonsterFarm_2",
            "WorkSuitabilityAddRank_MonsterFarm_1",
            "CraftSpeed_up3",
            "Vampire",
        ],
    ),
    (
        "Party Buddy",
        &[
            "TrainerATK_UP_1",
            "TrainerDEF_UP_1",
            "TrainerWorkSpeed_UP_1",
            "AutoHPRegeneRate_Passive",
        ],
    ),
    (
        "Gathering Buddy",
        &[
            "TrainerMining_up1",
            "TrainerLogging_up1",
            "TrainerWorkSpeed_UP_1",
            "PlayerSP_DecreaseRate_Passive",
        ],
    ),
];

/// Every built-in preset with its group.
fn all() -> impl Iterator<Item = (&'static str, Builtin)> {
    let presets = BUILTIN_PRESETS.iter();
    presets.flat_map(|(group, list)| list.iter().map(|&preset| (*group, preset)))
}

/// The built-in presets as `presets.json` would hold them.
pub fn file() -> PassivePresetsFile {
    let text = |s: &str| Some(s.to_owned());
    PassivePresetsFile {
        version: 1,
        presets: Some(
            all()
                .map(|(_, (name, passives))| {
                    Some(PassivePresetRecord {
                        name: text(name),
                        required_passives: Some(passives.iter().map(|p| text(p)).collect()),
                        optional_passives: Some(Vec::new()),
                    })
                })
                .collect(),
        ),
        groups: Some(
            BUILTIN_PRESETS
                .iter()
                .map(|(group, presets)| {
                    Some(GroupRecord {
                        name: text(group),
                        collapsed: false,
                        members: Some(presets.iter().map(|(name, _)| text(name)).collect()),
                    })
                })
                .collect(),
        ),
    }
}

/// What Add Built-in Presets would change.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Missing {
    /// Presets to add, each with its group.
    pub presets: Vec<(&'static str, Preset)>,
    /// Never-changed ones from older versions that are taken out, by name.
    pub retired: Vec<String>,
}

/// The built-in presets the list doesn't have. One with the same name, or with the same
/// passives under another name, counts as having it.
pub fn missing(db: &GameData, presets: &[Preset]) -> Missing {
    let is_retired = |p: &Preset| {
        let same = |old: &Builtin| old.0 == p.name && same_passives(p, &preset(db, *old));
        RETIRED.iter().any(same)
    };
    let (retired, kept): (Vec<&Preset>, Vec<&Preset>) = presets.iter().partition(|p| is_retired(p));
    Missing {
        presets: all()
            .map(|(group, builtin)| (group, preset(db, builtin)))
            .filter(|(_, new)| {
                !kept
                    .iter()
                    .any(|p| eq_ignore_case(&p.name, &new.name) || same_passives(p, new))
            })
            .collect(),
        retired: retired.iter().map(|p| p.name.clone()).collect(),
    }
}

/// Adds the missing ones to their groups, which are made when needed. Everything else stays,
/// but in a list without groups the built-in presets it already had are sorted in too.
pub fn add(db: &GameData, remembered: &mut Remembered) {
    let Missing { presets, retired } = missing(db, &remembered.presets);
    if presets.is_empty() {
        return;
    }
    for name in &retired {
        remembered.presets.retain(|p| p.name != *name);
        groups::leave(&mut remembered.preset_groups, name);
    }
    let sort_all = remembered.preset_groups.is_empty();
    for (group, builtin) in all() {
        let new = presets.iter().find(|(_, p)| p.name == builtin.0);
        if let Some((_, new)) = new {
            remembered.insert_preset(new.clone());
        } else if !(sort_all && remembered.presets.iter().any(|p| p.name == builtin.0)) {
            continue;
        }
        let list = &mut remembered.preset_groups;
        match list.iter().position(|g| eq_ignore_case(&g.name, group)) {
            Some(i) => {
                groups::move_to(list, builtin.0, Some(i));
            }
            None => groups::add(list, group, Some(builtin.0)),
        }
    }
}

fn preset(db: &GameData, (name, passives): Builtin) -> Preset {
    Preset {
        name: name.to_owned(),
        required: passives
            .iter()
            .filter_map(|p| db.passive_by_internal_name(p))
            .collect(),
        optional: Vec::new(),
    }
}

/// In any order.
fn same_passives(a: &Preset, b: &Preset) -> bool {
    let same = |a: &[_], b: &[_]| a.len() == b.len() && a.iter().all(|p| b.contains(p));
    same(&a.required, &b.required) && same(&a.optional, &b.optional)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every passive is in the game data and pickable on the Target tab, and no two presets
    /// are the same. Catches a passive renamed by a game-data update.
    #[test]
    fn presets_name_real_passives() {
        let db = GameData::embedded();
        for (name, passives) in all().map(|(_, p)| p).chain(RETIRED) {
            for internal in passives {
                let i = db
                    .passive_by_internal_name(internal)
                    .unwrap_or_else(|| panic!("{name}: no passive {internal}"));
                assert!(
                    db.passive(i).is_standard,
                    "{name}: {internal} isn't a standard passive"
                );
            }
            let mut unique = passives.to_vec();
            unique.sort();
            unique.dedup();
            assert_eq!(unique.len(), passives.len(), "{name}: different passives");
            assert!((1..=4).contains(&unique.len()), "{name}");
        }
        let presets: Vec<Preset> = all().map(|(_, p)| preset(db, p)).collect();
        for (i, a) in presets.iter().enumerate() {
            for b in &presets[..i] {
                assert!(!eq_ignore_case(&a.name, &b.name), "{}", a.name);
                assert!(!same_passives(a, b), "{} and {}", a.name, b.name);
            }
        }
    }

    /// Built-in presets only when presets.json is missing, and nothing is written.
    #[test]
    fn only_a_missing_file_gives_them() {
        use crate::files::{PRESETS_FILE, Store};
        let dir = std::env::temp_dir().join(format!("palcalc-builtin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let count = |dir: &std::path::Path| {
            let file = Store::new(dir).load_presets_or_builtin();
            file.presets.unwrap().len()
        };

        assert_eq!(count(&dir), all().count());
        assert!(!dir.join(PRESETS_FILE).exists(), "nothing written");

        // Saved with no presets (all deleted): stays empty.
        Store::new(&dir).save_presets(&PassivePresetsFile::default());
        assert_eq!(count(&dir), 0);

        // A file that can't be read: no presets, as before.
        std::fs::write(dir.join(PRESETS_FILE), "not json").unwrap();
        assert_eq!(count(&dir), 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn fresh(db: &GameData) -> Remembered {
        let mut remembered = Remembered::new(db);
        remembered.restore(db, &Default::default(), &Default::default(), &file());
        remembered
    }

    /// An untouched list from 0.1.0-beta.8 becomes what a new copy has, with the user's own.
    #[test]
    fn an_old_list_is_brought_up_to_date() {
        let db = GameData::embedded();
        let mut old = Remembered::new(db);
        let find = |name: &str| all().map(|(_, p)| p).find(|p| p.0 == name).unwrap();
        for builtin in RETIRED
            .into_iter()
            .chain([find("Tank"), find("Low-Upkeep Worker")])
        {
            old.insert_preset(preset(db, builtin));
        }
        // Changed by the user, so they stay: another passive, and another name.
        old.presets
            .iter_mut()
            .find(|p| p.name == "Mount")
            .unwrap()
            .required
            .pop();
        old.presets
            .iter_mut()
            .find(|p| p.name == "Rancher")
            .unwrap()
            .name = "My Rancher".into();
        assert_eq!(missing(db, &old.presets).retired.len(), 7);

        add(db, &mut old);
        let new = fresh(db);
        assert_eq!(old.preset_groups, new.preset_groups);
        let own: Vec<&str> = old
            .presets
            .iter()
            .filter(|p| !new.presets.contains(p))
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(own, ["Mount", "My Rancher"]);
        assert_eq!(missing(db, &old.presets), Missing::default());
    }

    #[test]
    fn only_missing_ones_are_added() {
        let db = GameData::embedded();
        let mut list = fresh(db);
        assert_eq!(missing(db, &list.presets), Missing::default());
        // Renamed: the same passives, so it isn't missing.
        let i = list
            .presets
            .iter()
            .position(|p| p.name == "Hauler")
            .unwrap();
        list.presets[i].name = "Carrier".into();
        // Deleted, and its group too.
        list.presets
            .retain(|p| p.name != "Butcher" && p.name != "Tank");
        list.preset_groups.retain(|g| g.name != "Support");
        list.preset_groups
            .iter_mut()
            .for_each(|g| g.collapsed = true);
        let names: Vec<String> = missing(db, &list.presets)
            .presets
            .iter()
            .map(|(_, p)| p.name.clone())
            .collect();
        assert_eq!(names, ["Tank", "Butcher"]);
        add(db, &mut list);
        // Only the deleted one went into the group made again.
        let support = list.preset_groups.last().unwrap();
        assert_eq!(
            (support.name.as_str(), &support.members[..]),
            ("Support", &["Butcher".to_owned()][..])
        );
        assert!(list.preset_groups[1].members.contains(&"Tank".to_owned()));
        assert!(list.preset_groups[1].collapsed);
    }

    #[test]
    fn groups_are_saved_with_the_presets() {
        let db = GameData::embedded();
        let mut list = fresh(db);
        assert_eq!(
            list.capture_presets(db)
                .to_json()
                .matches("\"collapsed\"")
                .count(),
            5
        );
        list.preset_groups[2].collapsed = true;
        let text = list.capture_presets(db).to_json();
        let read = PassivePresetsFile::from_json(&crate::json::parse(text.as_bytes()).unwrap());
        let mut again = Remembered::new(db);
        let read = read.unwrap().unwrap();
        again.restore(db, &Default::default(), &Default::default(), &read);
        assert_eq!(again.presets, list.presets);
        assert_eq!(again.preset_groups, list.preset_groups);
        list.preset_groups.clear();
        assert!(!list.capture_presets(db).to_json().contains("groups"));
    }
}
