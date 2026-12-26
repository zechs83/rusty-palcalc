//! The types behind Search Passive Skills' "Group by type" (the original has no grouping).
//! The game data has no type for a passive, so they are listed here by internal name,
//! strongest first and drawbacks last: by percentage, or by tier in the types without one.
//! A passive is under every type it improves, but not under one it only makes worse, unless
//! that's its main effect. Boosts that are temporary or conditional don't count, and Two
//! Element Attacks aren't repeated under each element. A passive the lists don't know yet
//! (after a game update) goes under [`OTHER`].

/// The heading for passives no type lists.
pub const OTHER: &str = "Other";

/// In the order shown: by general effect, the main stat first, then the rest by name (Two
/// Element Attacks and Attack Cooldown come after the single elements).
pub const TYPES: [(&str, &[&str]); 30] = [
    // Attacking.
    (
        "Attack",
        &[
            "WorldTree_ATK",
            "WorldTree_ATK_DEF",
            "PAL_ALLAttack_up3",
            "Noukin",
            "Legend",
            "PAL_ALLAttack_up2",
            "MutationPal_Immortal",
            "Rare",
            "PAL_rude",
            "PAL_sadist",
            "CoolTimeReduction_Up_1",
            "PAL_ALLAttack_up1",
            "PAL_oraora",
            "Alien",
            "PAL_ALLAttack_down1",
            "PAL_ALLAttack_down2",
        ],
    ),
    (
        "Dark Attacks",
        &["ElementBoost_Dark_2_PAL", "ElementBoost_Dark_1_PAL"],
    ),
    (
        "Dragon Attacks",
        &["ElementBoost_Dragon_2_PAL", "ElementBoost_Dragon_1_PAL"],
    ),
    (
        "Earth Attacks",
        &["ElementBoost_Earth_2_PAL", "ElementBoost_Earth_1_PAL"],
    ),
    (
        "Electric Attacks",
        &["ElementBoost_Thunder_2_PAL", "ElementBoost_Thunder_1_PAL"],
    ),
    (
        "Fire Attacks",
        &["ElementBoost_Fire_2_PAL", "ElementBoost_Fire_1_PAL"],
    ),
    (
        "Grass Attacks",
        &["ElementBoost_Leaf_2_PAL", "ElementBoost_Leaf_1_PAL"],
    ),
    (
        "Ice Attacks",
        &["ElementBoost_Ice_2_PAL", "ElementBoost_Ice_1_PAL"],
    ),
    (
        "Neutral Attacks",
        &["ElementBoost_Normal_2_PAL", "ElementBoost_Normal_1_PAL"],
    ),
    (
        "Water Attacks",
        &["ElementBoost_Aqua_2_PAL", "ElementBoost_Aqua_1_PAL"],
    ),
    (
        "Two Element Attacks",
        &[
            "EternalFlame",
            "Invader",
            "Salvation",
            "Witch",
            "Nushi",
            "MiniNushi",
        ],
    ),
    (
        "Attack Cooldown",
        &[
            "CoolTimeReduction_Up_1",
            "CoolTimeReduction_Up_2",
            "CoolTimeReduction_Down_1",
        ],
    ),
    // Staying alive.
    (
        "Defense",
        &[
            "WorldTree_DEF",
            "Deffence_up3",
            "MutationPal_Mutant",
            "WorldTree_ATK_DEF",
            "Legend",
            "Nushi",
            "Deffence_up2",
            "Deffence_up2_2",
            "Rare",
            "PAL_masochist",
            "Deffence_up1",
            "PAL_ALLAttack_up3",
            "MiniNushi",
            "Deffence_down1",
            "Deffence_down2",
        ],
    ),
    (
        "Element Resistance",
        &[
            "Alien",
            "ElementResist_Dark_1_PAL",
            "ElementResist_Dragon_1_PAL",
            "ElementResist_Earth_1_PAL",
            "ElementResist_Thunder_1_PAL",
            "ElementResist_Fire_1_PAL",
            "ElementResist_Leaf_1_PAL",
            "ElementResist_Ice_1_PAL",
            "ElementResist_Normal_1_PAL",
            "ElementResist_Aqua_1_PAL",
        ],
    ),
    (
        "Health Recovery",
        &[
            "WorldTreeDragon",
            "SorajimaBoss",
            "MutationPal_Immortal",
            "MutationPal_Mutant",
            "Vampire",
        ],
    ),
    // Same tier: the broader protection first.
    (
        "Immunities",
        &[
            "MutationPal_Mutant",
            "MutationPal_ExplosionResist",
            "SorajimaBoss",
            "VikingBoss",
            "SnowTigerBeastman_otomo",
            "Deffence_up3",
            "Deffence_up2",
            "Deffence_up2_2",
        ],
    ),
    // Getting around.
    (
        "Movement Speed",
        &[
            "WorldTree_MoveSpeed",
            "MoveSpeed_up_3",
            "Legend",
            "MoveSpeed_up_2",
            "MoveSpeed_up_1",
        ],
    ),
    (
        "Mounted Jumps",
        &["RideJumpCount_Increase2", "RideJumpCount_Increase1"],
    ),
    (
        "Stamina",
        &[
            "Stamina_Up_3",
            "Stamina_Up_1",
            "Stamina_Up_2",
            "Stamina_Down_1",
        ],
    ),
    (
        "Swimming",
        &["SwimSpeed_up_3", "SwimSpeed_up_2", "SwimSpeed_up_1"],
    ),
    // Working at a base.
    (
        "Work Speed",
        &[
            "WorldTree_CraftSpeed",
            "CraftSpeed_up3",
            "CraftSpeed_up2",
            "PAL_CorporateSlave",
            "Rare",
            "CraftSpeed_up1",
            "PAL_conceited",
            "CraftSpeed_down1",
            "CraftSpeed_down2",
        ],
    ),
    (
        "Hunger",
        &[
            "WorldTree_FullStomach",
            "PAL_FullStomach_Down_3",
            "PAL_FullStomach_Down_2",
            "PAL_FullStomach_Down_1",
            "PAL_FullStomach_Up_1",
            "PAL_FullStomach_Up_2",
        ],
    ),
    (
        "SAN",
        &[
            "SnowBoss",
            "WorldTree_Sanity",
            "PAL_Sanity_Down_3",
            "PAL_Sanity_Down_2",
            "PAL_Sanity_Down_1",
            "PAL_Sanity_Up_1",
            "PAL_Sanity_Up_2",
        ],
    ),
    ("Sleep", &["Vampire", "Nocturnal", "NightOwl"]),
    // Breeding and income.
    (
        "Breeding",
        &["Test_PalEgg_HatchingSpeed_Up", "MutationPal_Babysitter"],
    ),
    (
        "Item Drops",
        &[
            "SelfDeathAddItemDrop_up_3",
            "SelfDeathAddItemDrop_up_2",
            "GrassBoss",
        ],
    ),
    (
        "Merchant Prices",
        &[
            "DesertBoss",
            "SalePrice_Up_1",
            "SalePrice_Up_2",
            "SalePrice_Down_1",
        ],
    ),
    (
        "Ranching",
        &[
            "WorkSuitabilityAddRank_MonsterFarm_2",
            "WorkSuitabilityAddRank_MonsterFarm_1",
        ],
    ),
    // The player, and one-offs.
    (
        "Player Bonuses",
        &[
            "TrainerWorkSpeed_UP_1",
            "TrainerMining_up1",
            "TrainerLogging_up1",
            "SakurajimaBoss",
            "TrainerATK_UP_1",
            "TrainerDEF_UP_1",
            "AutoHPRegeneRate_Passive",
            "PlayerSP_DecreaseRate_Passive",
            "ReloadSpeedUp_Passive",
        ],
    ),
    ("Special", &["ForestBoss", "ElectricBoss", "NonKilling"]),
];

#[cfg(test)]
mod tests {
    use super::*;
    use palcalc_data::GameData;

    /// Fails when a game update adds, removes, or renames a passive: sort it into a type.
    #[test]
    fn every_standard_passive_has_a_type() {
        let db = GameData::embedded();
        let mut listed: Vec<&str> = TYPES
            .iter()
            .flat_map(|(_, names)| names.iter().copied())
            .collect();
        let mut standard: Vec<&str> = db
            .standard_passives()
            .map(|skill| db.passive(skill).internal_name.as_str())
            .collect();
        listed.sort_unstable();
        standard.sort_unstable();
        listed.dedup();
        assert_eq!(listed, standard);
    }

    #[test]
    fn types_without_percentages_run_from_the_highest_tier() {
        let db = GameData::embedded();
        let by_tier = [
            "Immunities",
            "Sleep",
            "Special",
            "Mounted Jumps",
            "Ranching",
        ];
        let mut checked = 0;
        for (title, names) in TYPES.iter().filter(|(title, _)| by_tier.contains(title)) {
            checked += 1;
            let ranks: Vec<i32> = names
                .iter()
                .map(|n| db.passive(db.passive_by_internal_name(n).unwrap()).rank)
                .collect();
            assert!(ranks.is_sorted_by(|a, b| a >= b), "{title}: {ranks:?}");
        }
        assert_eq!(checked, by_tier.len());
    }

    /// A passive that raises one of these stats is under it, and never twice.
    #[test]
    fn stat_boosts_are_under_their_stat() {
        let db = GameData::embedded();
        for (title, names) in TYPES {
            for (i, name) in names.iter().enumerate() {
                assert!(!names[..i].contains(name), "{title} lists {name} twice");
            }
            if !["Attack", "Defense", "Work Speed", "Movement Speed"].contains(&title) {
                continue;
            }
            let boost = format!("{title} +");
            for skill in db.standard_passives() {
                let p = db.passive(skill);
                let text = p.description.as_deref().unwrap_or_default();
                // "Movement Speed on water" is Swimming, and has no "+" right after it.
                if text.lines().any(|line| line.starts_with(&boost)) {
                    let name = p.internal_name.as_str();
                    assert!(names.contains(&name), "{title} misses {name}");
                }
            }
        }
    }

    /// The types made of stronger and weaker versions of one effect follow the game's own
    /// numbers: the percentage on the stat's own line of the description (else the first
    /// one), negative for a drawback.
    #[test]
    fn versions_run_from_strongest_to_weakest() {
        let db = GameData::embedded();
        let strength = |title: &str, internal: &str| -> f64 {
            let p = db.passive(db.passive_by_internal_name(internal).unwrap());
            let whole = p.description.as_deref().unwrap();
            if whole.contains("SAN values do not decrease") {
                return f64::INFINITY;
            }
            let text = whole
                .lines()
                .find(|line| {
                    line.strip_prefix(title)
                        .is_some_and(|rest| rest.starts_with(" +") || rest.starts_with(" -"))
                })
                .unwrap_or(whole);
            let end = text
                .find('%')
                .unwrap_or_else(|| panic!("{internal}: {text}"));
            let start = text[..end]
                .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
                .map_or(0, |i| i + 1);
            let number: f64 = text[start..end].parse().unwrap();
            let worse = text[..start].ends_with('-') || text[end..].starts_with("% faster");
            if worse { -number } else { number }
        };
        let ranked = [
            "Attack",
            "Defense",
            "Work Speed",
            "Movement Speed",
            "Swimming",
            "Stamina",
            "Hunger",
            "SAN",
            "Attack Cooldown",
        ];
        let mut checked = 0;
        for (title, names) in TYPES {
            if !ranked.contains(&title)
                && !(title.ends_with(" Attacks") && title != "Two Element Attacks")
            {
                continue;
            }
            checked += 1;
            let numbers: Vec<f64> = names.iter().map(|n| strength(title, n)).collect();
            assert!(
                numbers.windows(2).all(|pair| pair[0] >= pair[1]),
                "{title}: {names:?} {numbers:?}"
            );
        }
        assert_eq!(checked, ranked.len() + 9);
    }
}
