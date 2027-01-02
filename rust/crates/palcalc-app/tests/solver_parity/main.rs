//! Checks the solver ([`palcalc_solver::native`]) against the C# solver, and the numbers and
//! text the app shows for its paths. Runs `rust/parity/PalCalc.ParityDump csharp-solve` on
//! one thread and compares the best path: breeding time, eggs, gold, and Special Cakes.
//!
//! C# breaks ties by a hash that changes every launch, so its best path can change even on
//! one thread. Rust sorts those ties by creation order and always returns the same path. C#
//! is started until every search has matched one launch, or until the tries run out. Which
//! tree produced that time can still differ, so the tree itself is not compared.
//!
//! - `solver_data_builds`: Rust builds the solver's game data and can name every Pal,
//!   passive, and attack again.
//! - `searches_match_csharp`: the searches in `odd.rs` (C# and Rust refuse the same ones, or
//!   find the same best path), the ones in `likely.rs`, and the self-check's sample search.
//! - `step_times_add_up`: the time breakdown of each step. Needs no C#.
//! - `real_worlds_match_csharp`: with `PALCALC_TEST_SAVES=<folder>`, a few searches on the
//!   first world under it.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips the C# checks (CI never does).

mod likely;
mod odd;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use likely::{Searched, coverage, made_up_case, real_world_cases, search_all};
use odd::{Pools, check_solution, pal_of, rust_search, scenario, unusable_owned_scenario};
use palcalc_app::results::row;
use palcalc_app::self_check::{SAMPLE_BEST_TICKS, sample_search_best};
use palcalc_app::{Context, Grids, source_pals};
use palcalc_data::{GameData, Gender, PassiveRef};
use palcalc_solver::native::{Quiet, SearchSettings, SearchTarget, Solution, SolverData, StepKind};
use palcalc_solver::protocol::{GameSettings, SpecialCakePolicy};
use palcalc_solver::step_time::StepTime;
use palcalc_solver::ticks::Ticks;
use serde_json::{Value, json};

fn skip() -> bool {
    let skip = std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some();
    if skip {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
    }
    skip
}

/// A small, repeatable random source (xorshift64*).
pub struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }

    pub fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// What Rust answered for one search C# also runs.
enum Rust<'a> {
    /// The request was refused.
    Refused,
    /// The paths found, and the time limit.
    Found(&'a Solution, Ticks),
    /// Only the best time is known.
    Best(Ticks),
}

/// One search to run in C#, with what Rust made of it.
struct Search<'a> {
    name: String,
    json: Value,
    rust: Rust<'a>,
}

impl Search<'_> {
    /// True when this C# answer agrees with Rust. Rust also refuses a required passive or
    /// attack the game data doesn't list, and a target with no gender. The C# solver still
    /// searches those; the Target editor never offers them, so any answer will do there.
    fn agrees(&self, csharp: &Value) -> bool {
        match self.rust {
            Rust::Refused => true,
            Rust::Found(solution, max_effort) => same_best(solution, max_effort, csharp),
            Rust::Best(ticks) => {
                csharp["found"] == json!(true) && csharp["effort"] == json!(ticks.0)
            }
        }
    }
}

/// How many C# launches to try. One launch can pick a different tied path.
const CSHARP_TRIES: usize = 12;

/// Runs the searches in C#, then again the ones that haven't matched yet, until all have.
/// Fails with what every launch answered. Returns how many launches it took, and how many
/// searches C# refused.
fn compare_with_csharp(searches: &[Search], name: &str) -> (usize, usize) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let input = dir.join(format!("{name}-solve-searches.json"));
    let out = dir.join(format!("{name}-solve.json"));
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let mut answers: Vec<Vec<Value>> = vec![Vec::new(); searches.len()];
    let mut left: Vec<usize> = (0..searches.len()).collect();
    let mut launches = 0;
    while !left.is_empty() && launches < CSHARP_TRIES {
        launches += 1;
        let sent: Vec<&Value> = left.iter().map(|&i| &searches[i].json).collect();
        std::fs::write(&input, serde_json::to_vec(&sent).unwrap()).unwrap();
        let status = Command::new("dotnet")
            .args(["run", "-c", "Release", "--project"])
            .arg(&project)
            .args(["--", "csharp-solve"])
            .arg(&input)
            .arg(&out)
            .stdout(std::process::Stdio::null())
            .status()
            .expect(
                "running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)",
            );
        assert!(status.success(), "PalCalc.ParityDump failed: {status}");
        let text = std::fs::read_to_string(&out).unwrap();
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(all.len(), left.len());
        for (&i, answer) in left.iter().zip(all) {
            answers[i].push(answer);
        }
        left.retain(|&i| !answers[i].iter().any(|a| searches[i].agrees(a)));
    }
    if let Some(&i) = left.first() {
        let rust = match &searches[i].rust {
            Rust::Refused => unreachable!("any answer agrees"),
            Rust::Found(solution, _) => describe_best(solution),
            Rust::Best(ticks) => format!("{} ticks", ticks.0),
        };
        let seen: Vec<String> = answers[i].iter().map(describe).collect();
        panic!(
            "{} of {} searches differ. {}: Rust's best ({rust}) matched none of the C# \
             launches: {seen:?}",
            left.len(),
            searches.len(),
            searches[i].name
        );
    }
    let refused = answers.iter().filter(|a| a[0].get("error").is_some());
    (launches, refused.count())
}

/// True when this C# answer has the same best-path numbers as Rust. C# can return paths slower
/// than the limit when the target needs one gender; Rust drops those, so a C# best path over
/// the limit counts as no path.
fn same_best(solution: &Solution, max_effort: Ticks, csharp: &Value) -> bool {
    if csharp.get("error").is_some() {
        return false;
    }
    if csharp["effort"].as_i64().is_some_and(|e| e > max_effort.0) {
        return solution.paths.is_empty();
    }
    let Some(root) = best_path(solution) else {
        return csharp["found"] == json!(false);
    };
    if csharp["found"] != json!(true) {
        return false;
    }
    let step = &solution.steps[root];
    step.effort.0 == csharp["effort"].as_i64().unwrap_or(i64::MIN)
        && i64::from(step.total_eggs) == csharp["eggs"].as_i64().unwrap_or(i64::MIN)
        && i64::from(step.gold) == csharp["gold"].as_i64().unwrap_or(i64::MIN)
        && i64::from(step.expected_cakes) == csharp["cakes"].as_i64().unwrap_or(i64::MIN)
}

/// What one C# launch answered, for the failure message.
fn describe(csharp: &Value) -> String {
    if let Some(e) = csharp.get("error") {
        format!("error {e}")
    } else if csharp["found"] == json!(true) {
        format!(
            "{} ticks, {} eggs, {} gold, {} cakes",
            csharp["effort"], csharp["eggs"], csharp["gold"], csharp["cakes"]
        )
    } else {
        "no path".to_owned()
    }
}

fn describe_best(solution: &Solution) -> String {
    best_path(solution).map_or("no path".to_owned(), |root| {
        let step = &solution.steps[root];
        format!(
            "{} ticks, {} eggs, {} gold, {} cakes",
            step.effort.0, step.total_eggs, step.gold, step.expected_cakes
        )
    })
}

/// The path with the smallest time, then eggs, gold, and steps.
fn best_path(solution: &Solution) -> Option<usize> {
    solution.paths.iter().copied().min_by_key(|&i| {
        let s = &solution.steps[i];
        (s.effort.0, s.total_eggs, s.gold, s.total_steps)
    })
}

/// The searches from `odd.rs`, ready to compare. No path may take longer than the limit.
fn odd_searches<'a>(
    scenarios: &[odd::Scenario],
    solutions: &'a [Option<Solution>],
) -> Vec<Search<'a>> {
    let one = |(i, (s, solution)): (usize, (&odd::Scenario, &'a Option<Solution>))| {
        let name = format!("odd search {i}");
        let limit = s.settings.max_effort;
        for &p in solution.iter().flat_map(|found| &found.paths) {
            let effort = solution.as_ref().unwrap().steps[p].effort;
            assert!(effort <= limit, "{name}: a path over the limit");
        }
        Search {
            name,
            json: s.json.clone(),
            rust: solution
                .as_ref()
                .map_or(Rust::Refused, |found| Rust::Found(found, limit)),
        }
    };
    scenarios
        .iter()
        .zip(solutions)
        .enumerate()
        .map(one)
        .collect()
}

/// The searches from `likely.rs`, ready to compare. They all have paths.
fn likely_searches(searched: &[Searched]) -> impl Iterator<Item = Search<'_>> {
    searched.iter().enumerate().map(|(i, s)| Search {
        name: format!("likely search {i}"),
        json: s.json.clone(),
        rust: Rust::Found(&s.solution, Ticks(i64::MAX)),
    })
}

/// Writes each path's text, so a broken formatter fails here too. Returns (paths, lines).
fn write_texts(db: &GameData, searched: &[Searched]) -> (usize, usize) {
    let grids = Grids::default();
    let (mut paths, mut lines) = (0, 0);
    for (case, s) in searched.iter().enumerate() {
        let ctx = Context {
            db,
            pals: &s.pals,
            grids: &grids,
        };
        for (i, &path) in s.solution.paths.iter().enumerate() {
            let built = row(&s.solution, path, i + 1, &ctx);
            assert!(!built.path_text.is_empty(), "case {case}: empty path text");
            paths += 1;
            lines += built.path_text.lines().count();
        }
    }
    (paths, lines)
}

/// The sample search `--self-check` runs, for C#: two Lamballs, one with Swift
/// (MoveSpeed_up_3) and one with Runner (MoveSpeed_up_2).
fn self_check_sample() -> Value {
    json!({
        "target": {
            "pal": "SheepBall",
            "gender": "WILDCARD",
            "requiredPassives": ["MoveSpeed_up_3", "MoveSpeed_up_2"],
            "optionalPassives": [],
            "requiredAttacks": [],
            "ivHp": 0, "ivAttack": 0, "ivDefense": 0,
        },
        "settings": {
            "maxBreedingSteps": 2,
            "maxSolverIterations": 2,
            "maxWildPals": 0,
            "allowedWildPals": [],
            "bannedBredPals": [],
            "maxInputIrrelevantPassives": 2,
            "maxBredIrrelevantPassives": 1,
            "maxEffortTicks": 7 * 24 * 3600 * 10_000_000i64,
            "maxThreads": 1,
            "maxSurgeryCost": 0,
            "surgeryPassives": [],
            "skipSurgeryPassivesDuringSearch": false,
            "useGenderReversers": false,
            "specialCakePolicy": "attackInheritanceOnly",
            "trainPals": true,
            "breedingTimeTicks": 300 * 10_000_000i64,
            "multipleBreedingFarms": false,
            "massiveEggIncubationTimeTicks": 120 * 60 * 10_000_000i64,
            "multipleIncubators": true,
        },
        "pals": [
            {
                "pal": "SheepBall", "gender": "MALE", "passives": ["MoveSpeed_up_3"],
                "attacks": [], "location": "Palbox", "slot": 0, "nickname": null,
                "owner": "self-check", "level": 1, "ivHp": 0, "ivShot": 0, "ivDefense": 0,
            },
            {
                "pal": "SheepBall", "gender": "FEMALE", "passives": ["MoveSpeed_up_2"],
                "attacks": [], "location": "Palbox", "slot": 1, "nickname": null,
                "owner": "self-check", "level": 1, "ivHp": 0, "ivShot": 0, "ivDefense": 0,
            },
        ],
        "statusIntervalMs": 1000,
    })
}

#[test]
fn solver_data_builds() {
    let db = GameData::embedded();
    let native = SolverData::new(db).expect("Rust builds the solver's game data");
    let rust = native.game_data();
    for (i, pal) in rust.pals.iter().enumerate() {
        let back = native.pal(i as u32);
        assert_eq!(db.pal(back).internal_name, pal.internal_name);
        assert_eq!(native.pal_index(back), i as u32);
    }
    for (i, passive) in rust.passives.iter().enumerate() {
        assert_eq!(db.passive_ref_name(native.passive(i as u32)), passive.name);
    }
    for (i, attack) in rust.attacks.iter().enumerate() {
        assert_eq!(db.attack_ref_name(native.attack(i as u32)), attack.name);
    }
    eprintln!(
        "solver data: {} Pals, {} passives, {} attacks, {} breeding rows",
        rust.pals.len(),
        rust.passives.len(),
        rust.attacks.len(),
        rust.breeding.len()
    );
}

#[test]
fn searches_match_csharp() {
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let native = SolverData::new(db).unwrap();

    let pools = Pools::new(db);
    let mut rng = Rng(0x3A_5EED);
    // Small searches, so both solvers finish quickly.
    let mut scenarios: Vec<odd::Scenario> = (0..40)
        .map(|_| scenario(&mut rng, db, &pools, true))
        .collect();
    let search = |s: &odd::Scenario| rust_search(&native, db, s, s.pals.as_deref().unwrap());
    for (names, steps, input_extra) in [
        (["Anubis", "Kitsun Noct", "Eidrolon Ignis"], 1, 1),
        (["Incineram", "Bushi", "Solmora"], 10, 3),
        (["Grizzbolt", "Mossanda", "Beakon"], 1, 3),
    ] {
        let [without, with] =
            [false, true].map(|own| unusable_owned_scenario(db, names, steps, input_extra, own));
        let best = |s: &odd::Scenario| {
            let solution = search(s).unwrap();
            let root = best_path(&solution).expect("a path");
            solution.steps[root].effort
        };
        assert_eq!(best(&without), best(&with), "{names:?}");
        scenarios.push(with);
    }
    let solutions: Vec<Option<Solution>> = scenarios.iter().map(search).collect();

    let mut rng = Rng(0x3B_7E47);
    let cases = (0..160).map(|_| made_up_case(&mut rng, db)).collect();
    let searched = search_all(&native, db, cases);

    let mut searches = odd_searches(&scenarios, &solutions);
    searches.extend(likely_searches(&searched));
    assert_eq!(sample_search_best(db).unwrap(), Some(SAMPLE_BEST_TICKS));
    searches.push(Search {
        name: "the self-check's sample search".to_owned(),
        json: self_check_sample(),
        rust: Rust::Best(Ticks(SAMPLE_BEST_TICKS)),
    });
    let (launches, csharp_refused) = compare_with_csharp(&searches, "made-up");

    let ran = solutions.iter().flatten().count();
    let found = solutions.iter().flatten().filter(|s| !s.paths.is_empty());
    let found = found.count();
    let (paths, lines) = write_texts(db, &searched);
    let seen = coverage(&searched);
    eprintln!(
        "{} searches match after {launches} C# launches",
        searches.len()
    );
    eprintln!(
        "odd: {ran} ran, {found} found a path, {} refused by Rust, {csharp_refused} by C#",
        solutions.len() - ran
    );
    eprintln!(
        "likely: {} searches, {paths} paths, {lines} lines of text; steps seen: \
         {} Gender Reverser, {} both-gender pairs, {} wild, {} with attacks, {} surgery, \
         {} other bred",
        searched.len(),
        seen[0],
        seen[1],
        seen[2],
        seen[3],
        seen[4],
        seen[5]
    );
    assert!(ran >= 15, "too few odd searches ran");
    assert!(found > 3, "only the fixed odd searches found a path");
    assert!(searched.len() >= 60, "too few likely searches found paths");
    assert!(
        seen.iter().all(|&n| n > 0),
        "some kind of step never came up: {seen:?}"
    );
}

/// Every bred and wild step of made-up paths can be explained, with parts that add up to
/// the time the search found (`step_time` returns nothing otherwise). Needs no C#.
#[test]
fn step_times_add_up() {
    let db = GameData::embedded();
    let native = SolverData::new(db).unwrap();
    let mut rng = Rng(0x71_4E5);
    let (mut bred, mut wild, mut gendered, mut fast, mut waited, mut attacks) = (0, 0, 0, 0, 0, 0);
    for _ in 0..160 {
        let mut case = made_up_case(&mut rng, db);
        let game = &mut case.settings.game_settings;
        game.breeding_time_ticks = rng.range(1, 900) * 10_000_000;
        game.massive_egg_incubation_time_ticks = rng.range(0, 300) * 600_000_000;
        game.multiple_incubators = rng.chance(70);
        let game = game.clone();
        let Some(searched) = search_all(&native, db, vec![case]).pop() else {
            continue;
        };
        let solution = &searched.solution;
        for (i, step) in solution.steps.iter().enumerate() {
            let time = native.step_time(&game, solution, i);
            match (&step.kind, time) {
                (StepKind::Bred(_), Some(StepTime::Bred(time))) => {
                    assert_eq!(time.laying + time.hatching, step.self_effort);
                    assert_eq!(time.own + time.parents.together, step.effort);
                    bred += 1;
                    gendered += usize::from(time.gender.is_some());
                    fast += usize::from(time.fast_parents > 0);
                    waited += usize::from(time.parents.together > Ticks::ZERO);
                    attacks += usize::from(time.attacks < 1.0);
                }
                (StepKind::Wild { .. }, Some(StepTime::Wild { total, .. })) => {
                    assert_eq!(total, step.effort);
                    wild += 1;
                }
                (StepKind::Bred(_) | StepKind::Wild { .. }, time) => {
                    panic!("no explanation for {step:?}: {time:?}")
                }
                (_, time) => assert_eq!(time, None),
            }
        }
    }
    let seen = [bred, wild, gendered, fast, waited, attacks];
    eprintln!("steps: {seen:?}");
    assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
}

/// World folders (with a whole `Level.sav`) under `root`, sorted, at most `max`.
fn world_folders(root: &Path, max: usize) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if dir.join("Level.sav").is_file() {
            found.push(dir.clone());
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            stack.extend(entries.flatten().map(|e| e.path()).filter(|p| p.is_dir()));
        }
    }
    found.sort();
    found.truncate(max);
    found
}

#[test]
fn real_worlds_match_csharp() {
    let Some(root) = std::env::var_os("PALCALC_TEST_SAVES") else {
        eprintln!("PALCALC_TEST_SAVES isn't set: no real worlds to check");
        return;
    };
    if skip() {
        return;
    }
    let db = GameData::embedded();
    let native = SolverData::new(db).unwrap();
    let folders = world_folders(Path::new(&root), 1);
    let folder = folders.first().expect("a world folder");
    let world = palcalc_savegame::load_world(folder, db).expect("the world loads");
    let sources = source_pals(&world.contents.pals);

    // A few small searches keep the real-save check short.
    let pools = Pools::new(db);
    let mut rng = Rng(0x5A_7E5);
    let scenarios: Vec<odd::Scenario> = (0..3)
        .map(|_| {
            let mut s = scenario(&mut rng, db, &pools, true);
            s.json.as_object_mut().unwrap().remove("pals");
            s.json["world"] = json!(folder.to_str().unwrap());
            s.pals = None;
            s
        })
        .collect();
    let solutions: Vec<Option<Solution>> = scenarios
        .iter()
        .map(|s| rust_search(&native, db, s, &sources))
        .collect();
    let cases = real_world_cases(db, folder, &world.contents.pals);
    let searched = search_all(&native, db, cases);
    assert!(!searched.is_empty(), "no search found a path");

    let mut searches = odd_searches(&scenarios, &solutions);
    searches.extend(likely_searches(&searched));
    let (launches, _) = compare_with_csharp(&searches, "real");
    let (paths, lines) = write_texts(db, &searched);
    eprintln!(
        "real world: {} searches match after {launches} C# launches, {paths} paths, {lines} \
         lines of text",
        searches.len()
    );

    // A typical search on the first world, timed: Anubis with the world's most common
    // passive, using the app's starting settings (every core).
    let pals = &sources;
    let mut counts = std::collections::HashMap::new();
    for p in pals.iter().flat_map(|p| &p.passives) {
        if let PassiveRef::Known(i) = p {
            *counts.entry(*i).or_insert(0) += 1;
        }
    }
    let common = counts
        .into_iter()
        .max_by_key(|&(i, n)| (n, std::cmp::Reverse(i)));
    let target = SearchTarget {
        pal: pal_of(db, "Anubis"),
        gender: Gender::Wildcard,
        required_passives: common
            .map(|(i, _)| PassiveRef::Known(i))
            .into_iter()
            .collect(),
        optional_passives: Vec::new(),
        required_attacks: Vec::new(),
        iv_hp: 0,
        iv_attack: 0,
        iv_defense: 0,
    };
    let settings = SearchSettings {
        game_settings: GameSettings {
            breeding_time_ticks: 5 * 60 * 10_000_000,
            multiple_breeding_farms: false,
            massive_egg_incubation_time_ticks: 2 * 3600 * 10_000_000,
            multiple_incubators: true,
        },
        max_breeding_steps: 6,
        max_solver_iterations: 20,
        max_wild_pals: 0,
        allowed_wild_pals: Vec::new(),
        banned_bred_pals: Vec::new(),
        max_input_irrelevant_passives: 2,
        max_bred_irrelevant_passives: 1,
        max_effort: Ticks(7 * 24 * 3600 * 10_000_000),
        max_threads: 0,
        max_surgery_cost: 0,
        surgery_passives: Vec::new(),
        skip_surgery_passives_during_search: false,
        use_gender_reversers: false,
        special_cake_policy: SpecialCakePolicy::AttackInheritanceOnly,
        train_pals: true,
    };
    let prepared = native
        .request(db, &target, &settings, pals, Duration::from_millis(100))
        .expect("the request builds");
    let started = Instant::now();
    let solution = native.solve(&prepared, &Quiet).expect("the search runs");
    check_solution(&native, pals, &prepared, &solution);
    eprintln!(
        "Anubis with {} on {} Pals: {} paths in {:.1} s",
        target
            .required_passives
            .first()
            .map_or("no passives".to_owned(), |p| db.passive_ref_name(p)),
        prepared.request.owned_pals.len(),
        solution.paths.len(),
        started.elapsed().as_secs_f64()
    );
}
