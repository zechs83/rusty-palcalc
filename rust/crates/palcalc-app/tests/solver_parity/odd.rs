//! Random targets, settings, and Pals, sensible or not: unknown and "any" passives and
//! attacks, duplicates, Pals without a gender. Also an owned Pal with too many unwanted
//! passives, where catching a wild one must stay possible.

use std::time::Duration;

use palcalc_data::{AttackRef, GameData as Db, Gender, PalIdx, PassiveRef};
use palcalc_solver::native::{
    OwnedStep, Quiet, SearchSettings, SearchTarget, Solution, SolverData, SourcePal, StepKind,
};
use palcalc_solver::protocol::{GameSettings, Location, SpecialCakePolicy};
use palcalc_solver::ticks::Ticks;
use serde_json::{Value, json};

use crate::Rng;

const LOCATIONS: [(Location, &str); 7] = [
    (Location::PlayerParty, "PlayerParty"),
    (Location::Palbox, "Palbox"),
    (Location::Base, "Base"),
    (Location::ViewingCage, "ViewingCage"),
    (Location::Custom, "Custom"),
    (Location::DimensionalPalStorage, "DimensionalPalStorage"),
    (Location::GlobalPalStorage, "GlobalPalStorage"),
];

const POLICIES: [(SpecialCakePolicy, &str); 3] = [
    (SpecialCakePolicy::Never, "never"),
    (
        SpecialCakePolicy::AttackInheritanceOnly,
        "attackInheritanceOnly",
    ),
    (SpecialCakePolicy::AttacksAndPassives, "attacksAndPassives"),
];

/// One search to build both ways: the scenario JSON for C# and the same in Rust.
pub struct Scenario {
    pub json: Value,
    target: SearchTarget,
    pub settings: SearchSettings,
    /// `None` when the Pals come from a world folder.
    pub pals: Option<Vec<SourcePal>>,
    status_interval: Duration,
}

/// Names to draw from: mostly real ones, plus ones C# can't find and "any".
pub struct Pools {
    pals: Vec<String>,
    passives: Vec<String>,
    attacks: Vec<String>,
}

impl Pools {
    pub fn new(db: &Db) -> Self {
        let mut passives: Vec<String> = db
            .standard_passives()
            .map(|p| db.passive(p).internal_name.clone())
            .collect();
        // Partner-skill passives (not "standard"), unknown names, and "any passive".
        passives.extend(
            db.passives
                .iter()
                .filter(|p| !p.is_standard)
                .take(5)
                .map(|p| p.internal_name.clone()),
        );
        passives.extend(["Not_A_Passive".into(), "__VIRT_RAND__".into()]);
        let mut attacks: Vec<String> = db.attacks.iter().map(|a| a.internal_name.clone()).collect();
        attacks.extend(["Not_An_Attack".into(), "__VIRT_RAND__".into()]);
        Pools {
            pals: db.pals.iter().map(|p| p.internal_name.clone()).collect(),
            passives,
            attacks,
        }
    }
}

fn gender_code(rng: &mut Rng, none_percent: u64) -> &'static str {
    if rng.chance(none_percent) {
        "NONE"
    } else {
        rng.pick(&["MALE", "FEMALE", "WILDCARD"])
    }
}

fn names(rng: &mut Rng, pool: &[String], max: usize, common: usize) -> Vec<String> {
    let count = rng.below(max + 1);
    (0..count)
        .map(|_| {
            // Mostly the first `common` (real ones); sometimes the odd ones after them.
            if rng.chance(90) || common >= pool.len() {
                pool[rng.below(common.min(pool.len()))].clone()
            } else {
                pool[common + rng.below(pool.len() - common)].clone()
            }
        })
        .collect()
}

fn gender(code: &str) -> Gender {
    match code {
        "MALE" => Gender::Male,
        "FEMALE" => Gender::Female,
        "WILDCARD" => Gender::Wildcard,
        _ => Gender::None,
    }
}

pub fn pal_of(db: &Db, name: &str) -> PalIdx {
    db.pal_by_internal_name(name).expect("a real Pal")
}

fn passives(db: &Db, names: &[String]) -> Vec<PassiveRef> {
    names
        .iter()
        .map(|n| db.standard_passive_by_internal_name(n))
        .collect()
}

fn attacks(db: &Db, names: &[String]) -> Vec<AttackRef> {
    names
        .iter()
        .map(|n| db.attack_by_internal_name(n))
        .collect()
}

/// A random scenario. `small` keeps the search quick enough to run.
pub fn scenario(rng: &mut Rng, db: &Db, pools: &Pools, small: bool) -> Scenario {
    let common_passives = pools.passives.len() - 7;
    let target_pal = rng.pick(&pools.pals).clone();
    let target_gender = gender_code(rng, 3);
    let required = names(
        rng,
        &pools.passives,
        if small { 2 } else { 5 },
        common_passives,
    );
    let mut optional = names(rng, &pools.passives, 4, common_passives);
    if rng.chance(30) && !required.is_empty() {
        optional.push(required[0].clone());
    }
    // Mostly inheritable-or-not real attacks; unknown ones fail the target in both.
    let required_attacks = names(
        rng,
        &pools.attacks,
        if small { 1 } else { 3 },
        pools.attacks.len() - 2,
    );
    let (iv_hp, iv_attack, iv_defense) = (
        rng.range(0, 100) as i32 * i32::from(rng.chance(20)),
        rng.range(0, 100) as i32 * i32::from(rng.chance(20)),
        rng.range(0, 100) as i32 * i32::from(rng.chance(20)),
    );

    let wild: Vec<String> = (0..rng.below(if small { 6 } else { 40 }))
        .map(|_| rng.pick(&pools.pals).clone())
        .collect();
    let banned: Vec<String> = (0..rng.below(5))
        .map(|_| rng.pick(&pools.pals).clone())
        .collect();
    let surgery = names(rng, &pools.passives, 6, common_passives);
    let (policy, policy_name) = *rng.pick(&POLICIES);
    let breeding_ticks = rng.range(1, 20) * 60 * 10_000_000;
    let massive_ticks = rng.range(1, 4) * 3600 * 10_000_000;
    let farms = rng.chance(50);
    let incubators = rng.chance(50);
    let steps = if small {
        rng.range(1, 3)
    } else {
        rng.range(-1, 9)
    } as i32;
    let iterations = if small {
        rng.range(1, 4)
    } else {
        rng.range(0, 25)
    } as i32;
    let max_wild = if small {
        rng.range(0, 1)
    } else {
        rng.range(-1, 4)
    } as i32;
    let input_extra = rng.range(-2, 6) as i32;
    let bred_extra = rng.range(-2, 6) as i32;
    let effort = rng.range(1, 10 * 24) * 3600 * 10_000_000;
    let threads = if small {
        1
    } else {
        *rng.pick(&[-2, 0, 1, 2, 3, 1000])
    };
    let gold = rng.range(-10, 2_000_000) as i32;
    let skip_surgery = rng.chance(50);
    let reversers = rng.chance(30);
    let train = rng.chance(70);

    let pal_count = rng.below(if small { 12 } else { 40 });
    let mut pal_json = Vec::new();
    let mut pals = Vec::new();
    for _ in 0..pal_count {
        let name = if small && rng.chance(50) {
            // Near the target, so small searches find something.
            target_pal.clone()
        } else {
            rng.pick(&pools.pals).clone()
        };
        let g = gender_code(rng, 10);
        let g = if g == "WILDCARD" { "MALE" } else { g };
        let p = names(rng, &pools.passives, 4, common_passives);
        let a = names(rng, &pools.attacks, 3, pools.attacks.len());
        let (location, location_name) = *rng.pick(&LOCATIONS);
        let owner = *rng.pick(&[None, Some("player-a"), Some("player-b")]);
        let level = rng.range(-3, 60) as i32;
        let ivs = [
            rng.range(0, 100) as i32,
            rng.range(0, 100) as i32,
            rng.range(0, 100) as i32,
        ];
        pal_json.push(json!({
            "pal": name, "gender": g, "passives": p, "attacks": a,
            "location": location_name, "owner": owner, "level": level,
            "ivHp": ivs[0], "ivShot": ivs[1], "ivDefense": ivs[2],
        }));
        pals.push(SourcePal {
            pal: pal_of(db, &name),
            gender: gender(g),
            passives: passives(db, &p),
            attacks: attacks(db, &a),
            location,
            owner: owner.map(str::to_owned),
            level,
            iv_hp: ivs[0],
            iv_attack: ivs[1],
            iv_defense: ivs[2],
        });
    }
    let interval = rng.range(0, 500) as u64;

    let json = json!({
        "target": {
            "pal": target_pal, "gender": target_gender,
            "requiredPassives": required, "optionalPassives": optional,
            "requiredAttacks": required_attacks,
            "ivHp": iv_hp, "ivAttack": iv_attack, "ivDefense": iv_defense,
        },
        "settings": {
            "breedingTimeTicks": breeding_ticks, "multipleBreedingFarms": farms,
            "massiveEggIncubationTimeTicks": massive_ticks, "multipleIncubators": incubators,
            "maxBreedingSteps": steps, "maxSolverIterations": iterations,
            "maxWildPals": max_wild, "allowedWildPals": wild, "bannedBredPals": banned,
            "maxInputIrrelevantPassives": input_extra, "maxBredIrrelevantPassives": bred_extra,
            "maxEffortTicks": effort, "maxThreads": threads, "maxSurgeryCost": gold,
            "surgeryPassives": surgery, "skipSurgeryPassivesDuringSearch": skip_surgery,
            "useGenderReversers": reversers, "specialCakePolicy": policy_name,
            "trainPals": train,
        },
        "pals": pal_json,
        "statusIntervalMs": interval,
    });

    Scenario {
        json,
        target: SearchTarget {
            pal: pal_of(db, &target_pal),
            gender: gender(target_gender),
            required_passives: passives(db, &required),
            optional_passives: passives(db, &optional),
            required_attacks: attacks(db, &required_attacks),
            iv_hp,
            iv_attack,
            iv_defense,
        },
        settings: SearchSettings {
            game_settings: GameSettings {
                breeding_time_ticks: breeding_ticks,
                multiple_breeding_farms: farms,
                massive_egg_incubation_time_ticks: massive_ticks,
                multiple_incubators: incubators,
            },
            max_breeding_steps: steps,
            max_solver_iterations: iterations,
            max_wild_pals: max_wild,
            allowed_wild_pals: wild.iter().map(|n| pal_of(db, n)).collect(),
            banned_bred_pals: banned.iter().map(|n| pal_of(db, n)).collect(),
            max_input_irrelevant_passives: input_extra,
            max_bred_irrelevant_passives: bred_extra,
            max_effort: Ticks(effort),
            max_threads: threads,
            max_surgery_cost: gold,
            surgery_passives: passives(db, &surgery),
            skip_surgery_passives_during_search: skip_surgery,
            use_gender_reversers: reversers,
            special_cake_policy: policy,
            train_pals: train,
        },
        pals: Some(pals),
        status_interval: Duration::from_millis(interval),
    }
}

/// A usable male and, with `own_unusable`, a female of another species over the unwanted
/// passive limit. That other species may also be caught.
pub fn unusable_owned_scenario(
    db: &Db,
    [target, usable, unusable]: [&str; 3],
    steps: i32,
    input_extra: i32,
    own_unusable: bool,
) -> Scenario {
    const MINUTE: i64 = 60 * 10_000_000;
    let by_name = |name: &str| {
        let pal = db.pals.iter().find(|p| p.name == name);
        pal.expect("a real Pal").internal_name.clone()
    };
    let (target, usable, unusable) = (by_name(target), by_name(usable), by_name(unusable));
    let too_many: Vec<String> = db
        .standard_passives()
        .take(input_extra as usize + 1)
        .map(|p| db.passive(p).internal_name.clone())
        .collect();

    let mut owned = vec![(usable, "MALE", Vec::new())];
    if own_unusable {
        owned.push((unusable.clone(), "FEMALE", too_many));
    }
    let pal_json: Vec<Value> = owned
        .iter()
        .map(|(pal, gender, passives)| {
            json!({
                "pal": pal, "gender": gender, "passives": passives, "attacks": [],
                "location": "Palbox", "owner": null, "level": 1,
                "ivHp": 0, "ivShot": 0, "ivDefense": 0,
            })
        })
        .collect();
    let pals = owned
        .iter()
        .map(|(pal, code, names)| SourcePal {
            pal: pal_of(db, pal),
            gender: gender(code),
            passives: passives(db, names),
            attacks: Vec::new(),
            location: Location::Palbox,
            owner: None,
            level: 1,
            iv_hp: 0,
            iv_attack: 0,
            iv_defense: 0,
        })
        .collect();

    let json = json!({
        "target": {
            "pal": target, "gender": "WILDCARD",
            "requiredPassives": [], "optionalPassives": [], "requiredAttacks": [],
            "ivHp": 0, "ivAttack": 0, "ivDefense": 0,
        },
        "settings": {
            "breedingTimeTicks": 5 * MINUTE, "multipleBreedingFarms": false,
            "massiveEggIncubationTimeTicks": 120 * MINUTE, "multipleIncubators": true,
            "maxBreedingSteps": steps, "maxSolverIterations": 20,
            "maxWildPals": 1, "allowedWildPals": [unusable], "bannedBredPals": [],
            "maxInputIrrelevantPassives": input_extra, "maxBredIrrelevantPassives": 1,
            "maxEffortTicks": 30 * 24 * 60 * MINUTE, "maxThreads": 1, "maxSurgeryCost": 0,
            "surgeryPassives": [], "skipSurgeryPassivesDuringSearch": false,
            "useGenderReversers": false, "specialCakePolicy": "never",
            "trainPals": false,
        },
        "pals": pal_json,
        "statusIntervalMs": 100,
    });

    Scenario {
        json,
        target: SearchTarget {
            pal: pal_of(db, &target),
            gender: Gender::Wildcard,
            required_passives: Vec::new(),
            optional_passives: Vec::new(),
            required_attacks: Vec::new(),
            iv_hp: 0,
            iv_attack: 0,
            iv_defense: 0,
        },
        settings: SearchSettings {
            game_settings: GameSettings {
                breeding_time_ticks: 5 * MINUTE,
                multiple_breeding_farms: false,
                massive_egg_incubation_time_ticks: 120 * MINUTE,
                multiple_incubators: true,
            },
            max_breeding_steps: steps,
            max_solver_iterations: 20,
            max_wild_pals: 1,
            allowed_wild_pals: vec![pal_of(db, &unusable)],
            banned_bred_pals: Vec::new(),
            max_input_irrelevant_passives: input_extra,
            max_bred_irrelevant_passives: 1,
            max_effort: Ticks(30 * 24 * 60 * MINUTE),
            max_threads: 1,
            max_surgery_cost: 0,
            surgery_passives: Vec::new(),
            skip_surgery_passives_during_search: false,
            use_gender_reversers: false,
            special_cake_policy: SpecialCakePolicy::Never,
            train_pals: false,
        },
        pals: Some(pals),
        status_interval: Duration::from_millis(100),
    }
}

/// One scenario, searched on one thread. `None` when Rust refuses the request.
pub fn rust_search(
    native: &SolverData,
    db: &Db,
    s: &Scenario,
    pals: &[SourcePal],
) -> Option<Solution> {
    let mut settings = s.settings.clone();
    settings.max_threads = 1;
    let prepared = native
        .request(db, &s.target, &settings, pals, s.status_interval)
        .ok()?;
    let solution = native.solve(&prepared, &Quiet).expect("the search runs");
    check_solution(native, pals, &prepared, &solution);
    Some(solution)
}

/// The Rust-facing answer points at real entries: owned steps at the caller's Pals (never one
/// without a gender), parents and surgery inputs earlier in the list.
pub fn check_solution(
    native: &SolverData,
    pals: &[SourcePal],
    prepared: &palcalc_solver::native::Prepared,
    solution: &palcalc_solver::native::Solution,
) {
    let check_owned = |o: &OwnedStep| {
        let at = prepared
            .sources
            .iter()
            .position(|&s| s == o.source)
            .expect("an owned step is one of the Pals sent");
        assert_ne!(pals[o.source].gender, Gender::None);
        assert_eq!(
            native.pal_index(pals[o.source].pal),
            prepared.request.owned_pals[at].pal
        );
    };
    for (i, step) in solution.steps.iter().enumerate() {
        match &step.kind {
            StepKind::Owned(o) => check_owned(o),
            StepKind::CompositeOwned { male, female } => {
                check_owned(male);
                check_owned(female);
            }
            StepKind::Bred(b) => assert!(b.parent1 < i && b.parent2 < i),
            StepKind::Surgery { input, .. } => assert!(*input < i),
            StepKind::Wild { .. } => {}
        }
    }
    for &p in &solution.paths {
        assert!(p < solution.steps.len());
    }
}
