//! Checks Find All Breedable ([`palcalc_solver::breedable`]) and Combos By Child
//! ([`palcalc_solver::parent_combos`]) against the C# calculators (PalCalc.ParityDump
//! `breedable`, see BreedableDump.cs) on random owned Pals, with Gender Reversers on and off.
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips the comparison (CI never does).

use std::path::Path;
use std::process::Command;

use palcalc_data::{GameData, Gender, PalIdx};
use palcalc_solver::breedable::{Breedable, IvRanges, OwnedPal, breedable};
use palcalc_solver::parent_combos::{Availability, parent_combos};
use serde_json::{Value, json};

/// A small repeatable random source (xorshift).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

struct Scenario {
    reversers: bool,
    pals: Vec<OwnedPal>,
    children: Vec<PalIdx>,
}

fn scenario(db: &GameData, rng: &mut Rng, n: usize) -> Scenario {
    let all: Vec<PalIdx> = db.pal_entries().map(|(pal, _)| pal).collect();
    let named = |name: &str| db.pal_by_internal_name(name).expect(name);
    // A few species, so pairs of one species and ties between copies come up often.
    let mut species: Vec<PalIdx> = (0..1 + rng.below(12))
        .map(|_| all[rng.below(all.len())])
        .collect();
    if n.is_multiple_of(3) {
        // The two forms the tools hide.
        species.extend([named("PlantSlime_Flower"), named("ChickenPal_Gold")]);
    }
    let count = if n == 0 { 0 } else { 1 + rng.below(40) };
    let pals = (0..count)
        .map(|i| OwnedPal {
            pal: species[rng.below(species.len())],
            gender: match rng.below(20) {
                0 => Gender::None,
                g if g % 2 == 0 => Gender::Male,
                _ => Gender::Female,
            },
            // Few different values, so ties are common.
            ivs: std::array::from_fn(|_| 50 * rng.below(3) as i32),
            breeds_faster: rng.below(4) == 0,
            container_id: ["b", "A", "a"][rng.below(3)].into(),
            index: (i / 2) as i32,
        })
        .collect();
    let mut children: Vec<PalIdx> = (0..6).map(|_| all[rng.below(all.len())]).collect();
    children.push(species[0]);
    // Children of pairs with gender rules.
    let ruled: Vec<PalIdx> = db
        .breeding
        .iter()
        .filter(|r| matches!(r.parent1.gender, Gender::Male | Gender::Female))
        .map(|r| r.child)
        .collect();
    children.push(ruled[rng.below(ruled.len())]);
    Scenario {
        reversers: rng.below(2) == 0,
        pals,
        children,
    }
}

fn scenario_json(db: &GameData, s: &Scenario) -> Value {
    json!({
        "reversers": s.reversers,
        "children": s.children.iter().map(|c| &db.pal(*c).internal_name).collect::<Vec<_>>(),
        "pals": s.pals.iter().map(|p| json!({
            "pal": db.pal(p.pal).internal_name,
            "gender": p.gender.code(),
            "ivs": p.ivs,
            "faster": p.breeds_faster,
            "container": p.container_id,
            "index": p.index,
        })).collect::<Vec<_>>(),
    })
}

fn ivs_json(ivs: IvRanges) -> Value {
    json!(ivs.iter().flat_map(|r| [r.0, r.1]).collect::<Vec<_>>())
}

fn availability(a: Availability) -> &'static str {
    match a {
        Availability::Owned => "Owned",
        Availability::Breedable => "Breedable",
        Availability::CatchOnly => "CatchOnly",
        Availability::NotBreedable => "NotBreedable",
    }
}

/// The answer in BreedableDump.cs's layout.
fn answer(db: &GameData, s: &Scenario) -> Value {
    let name = |pal: PalIdx| db.pal(pal).internal_name.as_str();
    let found: Breedable = breedable(db, &s.pals, s.reversers);
    let entries: Vec<Value> = found
        .entries
        .iter()
        .map(|e| {
            let row = e.source.map(|source| db.row(source.row));
            json!([
                name(e.pal),
                e.steps,
                row.map(|r| name(r.parent1.pal)),
                row.map(|r| name(r.parent2.pal)),
                e.source.and_then(|s| s.parent1),
                e.source.and_then(|s| s.parent2),
                e.owned,
                ivs_json(e.ivs),
                e.both_genders,
            ])
        })
        .collect();
    let combos: Vec<Value> = s
        .children
        .iter()
        .map(|&child| {
            let lists = [false, true].map(|prefer_faster| {
                parent_combos(db, &s.pals, &found, s.reversers, child, prefer_faster)
                    .iter()
                    .map(|c| {
                        let row = db.row(c.row);
                        json!([
                            name(row.parent1.pal),
                            name(row.parent2.pal),
                            c.parent1,
                            c.parent2,
                            c.parent1_gender.code(),
                            availability(c.availability1),
                            availability(c.availability2),
                            c.ivs.map(ivs_json),
                            c.faster_parents(&s.pals),
                        ])
                    })
                    .collect::<Vec<_>>()
            });
            json!(lists)
        })
        .collect();
    json!({
        "entries": entries,
        "notReachable": found.not_reachable.iter().map(|p| name(*p)).collect::<Vec<_>>(),
        "combos": combos,
    })
}

fn csharp(scenarios: &Value) -> Vec<Value> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let input = dir.join("breedable-in.json");
    let out = dir.join("breedable-out.json");
    std::fs::write(&input, serde_json::to_vec(scenarios).unwrap()).unwrap();
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj");
    let status = Command::new("dotnet")
        .args(["run", "-c", "Release", "--project"])
        .arg(project)
        .args(["--", "breedable"])
        .arg(&input)
        .arg(&out)
        .stdout(std::process::Stdio::null())
        .status()
        .expect("running `dotnet` (needs the .NET SDK; set PALCALC_SKIP_CSHARP_PARITY=1 to skip)");
    assert!(status.success(), "PalCalc.ParityDump failed: {status}");
    serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap()
}

#[test]
fn breedable_and_combos_match_the_original() {
    if std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some() {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
        return;
    }
    let db = GameData::embedded();
    let mut rng = Rng(0x5eed_b4ee);
    let scenarios: Vec<Scenario> = (0..40).map(|n| scenario(db, &mut rng, n)).collect();
    let input: Vec<Value> = scenarios.iter().map(|s| scenario_json(db, s)).collect();
    let want = csharp(&json!(input));
    assert_eq!(want.len(), scenarios.len());

    let (mut bred, mut deepest, mut ready) = (0, 0, 0);
    for (n, (s, want)) in scenarios.iter().zip(&want).enumerate() {
        let got = answer(db, s);
        for part in ["entries", "notReachable", "combos"] {
            let (got, want) = (got[part].as_array(), want[part].as_array());
            let (got, want) = (got.unwrap(), want.unwrap());
            for (i, (g, w)) in got.iter().zip(want).enumerate() {
                assert_eq!(g, w, "scenario {n}, {part} {i}");
            }
            assert_eq!(got.len(), want.len(), "scenario {n}, number of {part}");
        }
        for e in got["entries"].as_array().unwrap() {
            let steps = e[1].as_i64().unwrap();
            bred += usize::from(steps > 0);
            deepest = deepest.max(steps);
        }
        ready += got["combos"]
            .to_string()
            .matches("\"Owned\",\"Owned\"")
            .count();
    }
    // The scenarios cover what the tools are for.
    assert!(
        bred > 500 && deepest >= 3 && ready > 5,
        "{bred} {deepest} {ready}"
    );
}
