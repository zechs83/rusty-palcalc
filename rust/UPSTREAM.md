# What comes from the original PalCalc

Rusty PalCalc started as a fork of [tylercamp/palcalc](https://github.com/tylercamp/palcalc) (MIT, Copyright 2024 Tyler Camp, see [LICENSE.txt](../LICENSE.txt)). This repository keeps only the parts of it that the program or its tests use.

**Last synced commit:** `20029bf8f918478731702c1ab5c03510cdad8e05`

| In tylercamp/palcalc | Here |
|---|---|
| `PalCalc.Model/db.json`, `breeding.json` | `crates/palcalc-data/game-data/` |
| `PalCalc.UI/Resources/Pals/` | `crates/rusty-palcalc/assets/pals/` |
| `PalCalc.UI/Resources/TraitRank/` | `crates/rusty-palcalc/assets/passive-ranks/` |
| `DungeonSmall.png`, `T_icon_compass_camp.png` and `PassiveSpecialBackground.png` in `PalCalc.UI/Resources/` | `crates/rusty-palcalc/assets/icons/` |
| `PalCalc.UI/Resources/Map.jpeg` | `crates/rusty-palcalc/assets/map.jpg`, a smaller copy (`src/map_picture.rs` has the command) |
| `PalCalc.Model/`, `PalCalc.SaveReader/`, `PalCalc.Solver/` (code only) | `parity/csharp/`, only for the comparison tests |

The C# code is the same as the original's, except for what lets it build and run on Linux: the Xbox classes are behind `#if WINDOWS`, `LibOoz.cs` also loads our own `libooz` builds (`packaging/build-libooz.sh`), and the project files point at `game-data/`.

## Bringing in newer changes (fish)

See what changed since the last sync. The map is in the list, so a new one shows up here too.

```fish
git remote add upstream https://github.com/tylercamp/palcalc.git  # once
git fetch upstream
set last 20029bf8f918478731702c1ab5c03510cdad8e05
git diff --stat $last upstream/main -- PalCalc.Model PalCalc.SaveReader PalCalc.Solver PalCalc.UI/Resources
```

1. Copy changed game data and pictures to the folders above, for example `git show upstream/main:PalCalc.Model/db.json > rust/crates/palcalc-data/game-data/db.json`.
2. Apply the C# changes: `git diff $last upstream/main -- 'PalCalc.Solver/*.cs' | git apply --directory=rust/parity/csharp` (the same for the other two folders).
3. Make the same changes in the Rust crates. The comparison tests fail until they match.
4. Look for changes to the original's screens in `PalCalc.UI` that are worth having here.
5. Put the new commit at the top of this file and run the checks in [README.md](README.md#build-and-test-fish).
