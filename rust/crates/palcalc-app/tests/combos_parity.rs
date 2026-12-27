//! Checks Combos By Child's groups, card texts, and all seven sorts
//! ([`palcalc_app::combos_tool`]) against the original's, on random owned Pals, through
//! PalCalc.ParityDump `breedable` (its "sorted" answers, see BreedableDump.cs).
//!
//! Needs the .NET SDK. `PALCALC_SKIP_CSHARP_PARITY=1` skips it (CI never does).

mod common;

use std::path::Path;
use std::process::Command;

use common::Rng;
use palcalc_app::Grids;
use palcalc_app::breedable_tool::Prepared;
use palcalc_app::combos_tool::{Sort, groups};
use palcalc_app::filters::speeds_breeding;
use palcalc_data::{GameData, Gender, PalIdx, PassiveIdx, PassiveRef};
use palcalc_savegame::{LocationType, PalInstance, PalLocation, WorldContents};
use serde_json::{Value, json};

struct Scenario {
    reversers: bool,
    pals: Vec<PalInstance>,
    children: Vec<PalIdx>,
}

fn scenario(db: &GameData, rng: &mut Rng, philanthropist: PassiveIdx) -> Scenario {
    let all: Vec<PalIdx> = db.pal_entries().map(|(pal, _)| pal).collect();
    let species: Vec<PalIdx> = (0..5 + rng.below(80)).map(|_| *rng.pick(&all)).collect();
    let pals = (0..20 + rng.below(150))
        .map(|i| PalInstance {
            pal: *rng.pick(&species),
            instance_id: None,
            external_container_id: None,
            nickname: None,
            level: 1,
            owner_player_id: None,
            location: PalLocation {
                container_id: "box".into(),
                location_type: LocationType::Palbox,
                index: i as i32,
            },
            gender: *rng.pick(&[Gender::Male, Gender::Female]),
            passives: if rng.chance(25) {
                vec![PassiveRef::Known(philanthropist)]
            } else {
                vec![]
            },
            rank: 1,
            attacks: vec![],
            equipped_attacks: vec![],
            is_on_expedition: false,
            // Few different values, so ties are common.
            iv_hp: 25 * rng.below(4) as i32,
            iv_shot: 25 * rng.below(4) as i32,
            iv_defense: 25 * rng.below(4) as i32,
            iv_melee: 0,
        })
        .collect();
    let mut children: Vec<PalIdx> = (0..5).map(|_| *rng.pick(&all)).collect();
    children.push(species[0]);
    Scenario {
        reversers: rng.chance(50),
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
            "ivs": [p.iv_hp, p.iv_shot, p.iv_defense],
            "faster": !p.passives.is_empty(),
            "container": p.location.container_id,
            "index": p.location.index,
        })).collect::<Vec<_>>(),
    })
}

fn csharp(scenarios: &Value) -> Vec<Value> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let input = dir.join("combos-in.json");
    let out = dir.join("combos-out.json");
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

/// The groups in BreedableDump.cs's "sorted" layout.
fn answer(prepared: &Prepared, child: PalIdx, sort: Sort) -> Value {
    let groups: Vec<Value> = groups(prepared, child, sort)
        .into_iter()
        .map(|g| {
            let cards: Vec<Value> = g
                .cards
                .into_iter()
                .map(|c| {
                    let parents = c.parents.map(|p| {
                        json!([
                            p.name,
                            p.hint,
                            p.owned.map(|o| o.ivs.join("/")),
                            p.needs_reverser,
                            p.faster.is_some(),
                        ])
                    });
                    json!([parents, c.child_ivs.map(|ivs| ivs.join("/"))])
                })
                .collect();
            json!([g.title, cards])
        })
        .collect();
    json!(groups)
}

#[test]
fn groups_and_sorts_match_the_original() {
    if std::env::var_os("PALCALC_SKIP_CSHARP_PARITY").is_some() {
        eprintln!("PALCALC_SKIP_CSHARP_PARITY is set: not comparing with C#");
        return;
    }
    let db = GameData::embedded();
    let philanthropist = db
        .standard_passives()
        .find(|&skill| speeds_breeding(db, skill))
        .expect("Philanthropist");
    let mut rng = Rng(0xC0_4B05);
    let scenarios: Vec<Scenario> = (0..20)
        .map(|_| scenario(db, &mut rng, philanthropist))
        .collect();
    let input: Vec<Value> = scenarios.iter().map(|s| scenario_json(db, s)).collect();
    let want = csharp(&json!(input));
    assert_eq!(want.len(), scenarios.len());

    let mut seen = [0; 3];
    for (n, (s, want)) in scenarios.into_iter().zip(&want).enumerate() {
        let places = (0..s.pals.len()).collect();
        let world = WorldContents {
            pals: s.pals,
            ..Default::default()
        };
        let prepared = Prepared::new(db, world, places, Grids::default(), s.reversers);
        for (c, &child) in s.children.iter().enumerate() {
            for (k, sort) in Sort::ALL.into_iter().enumerate() {
                let got = answer(&prepared, child, sort);
                let want = &want["sorted"][c][k];
                assert_eq!(&got, want, "scenario {n}, {}, {sort:?}", db.pal(child).name);
                for (i, title) in ["Ready", "Breed or", "Neither"].iter().enumerate() {
                    seen[i] += got.to_string().matches(title).count();
                }
            }
        }
    }
    assert!(seen.iter().all(|&n| n > 50), "{seen:?}");
}
