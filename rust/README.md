# Rusty PalCalc workspace

Rusty PalCalc is a Rust rewrite of PalCalc. The original PalCalc is by Tyler Camp (MIT License). Game data still comes from the original's `db.json` and `breeding.json`, so Palworld updates can be copied over and then checked against the C# engine. [UPSTREAM.md](UPSTREAM.md) lists everything that comes from the original and how to sync it.

The program version is 0.1.0-beta.8. What it does for players is in the [main README](../README.md).

## What's here

| Folder | What it is |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` | The workspace: its members, locked crate versions, and the pinned Rust version. Everything builds into `target/`. |
| `crates/palcalc-data/` | Game data, read from the original's `db.json` and `breeding.json` in `game-data/`. |
| `crates/palcalc-ooz/` | Oodle Kraken and Mermaid decoder, translated from ooz. **GPL-3.0-or-later**. |
| `crates/palcalc-save/` | Opens save files and unpacks the data. |
| `crates/palcalc-gvas/` | Reads the GVAS data inside an unpacked save. |
| `crates/palcalc-savegame/` | Turns save data into Pals, players, and worlds. |
| `crates/palcalc-solver/` | The breeding solver. |
| `crates/palcalc-app/` | App logic without screens: path text, settings files, saved breeding paths, save finding, Filters, Target, Solve, dashboard, tree layout, About, the log, the crash log, and the self-check. |
| `crates/rusty-palcalc/` | The program. Slint screens filled from `palcalc-app`. **GPL-3.0-or-later**. |
| `parity/PalCalc.ParityDump/` | A C# program that writes what the C# engine reads, the C# solver's best path, the Target tab's skill warnings, the passive search, the Target pickers' search, Export Save CSV, and the Tools menu's answers (copied from the original app), and FuzzySharp's match scores as JSON. The Rust tests compare against it. |
| `parity/csharp/` | The original's C# game data, save reading, and solver code, which ParityDump runs. Not part of the program. |

CI: `.github/workflows/rust.yml` runs format, lint, and tests on Linux and Windows, and builds Rusty PalCalc for both systems. `.github/workflows/build-libooz.yml` rebuilds the Linux `libooz.so` that the C# save reader uses in those tests.

## Try Rusty PalCalc

```fish
cd rust
cargo run --release -p rusty-palcalc
```

Settings go in `target/release/data/`. Other options:

- `cargo run --release -p rusty-palcalc -- --screenshot <folder> [world folder]` draws the screens into PNG files without opening a window.
- `cargo run --release -p rusty-palcalc -- --self-check [world folder]` checks the Oodle decoder, the solver, and optionally one save, then exits with 0 (all OK) or 1.

## Releases

`.github/workflows/release-rusty-palcalc.yml` builds the downloads: `rusty-palcalc-<version>-linux-x86_64.tar.gz`, `rusty-palcalc-<version>-windows-x86_64.zip`, and `SHA256SUMS.txt`. Each archive holds a `rusty-palcalc-<version>/` folder with the program, `packaging/rusty-palcalc/README.txt`, and the license files. Linux is built on Ubuntu 22.04 (glibc 2.35 and newer); Windows is cross-built with MinGW-w64 and then run on a Windows machine. Both must pass `--self-check`.

- **To try a build,** run the workflow by hand from the Actions tab (Rusty PalCalc downloads → Run workflow), or push a change to the workflow or `packaging/rusty-palcalc/`. The files are kept as workflow artifacts for 14 days and nothing is published.
- **Versions follow [semver](https://semver.org/).** A published version is never changed or re-tagged; a fix ships as a new version. Pre-releases count up as `0.1.0-beta.2`, `0.1.0-beta.3`, and so on.
- **To release,** set `version` in `crates/rusty-palcalc/Cargo.toml`, add the version to `CHANGELOG.md`, then publish a GitHub release tagged `v<version>` (for example `v0.1.0-beta`). The workflow refuses any other tag, then attaches the files to the release.

On Windows the release build is a windowed program (no console window). `--self-check` and `--screenshot` still print to the terminal they're started from; in `cmd` the prompt may come back before the output. `build.rs` embeds the icon and version details Explorer shows for the `.exe`.

## Build and test (fish)

You need Rust and the .NET SDK. The comparison tests run `parity/PalCalc.ParityDump`. To run the Rust tests without .NET, set `PALCALC_SKIP_CSHARP_PARITY=1` (CI never skips them).

```fish
cd rust
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
dotnet build parity/PalCalc.ParityDump/PalCalc.ParityDump.csproj -warnaserror
```

A full build on every core can use a lot of memory (Slint with LTO in release). If your computer runs out, build the tests first with two jobs and a memory limit, then run them in a smaller one (Linux with systemd):

```fish
cd rust
systemd-run --user --scope -p MemoryMax=8G -p MemorySwapMax=2G env CARGO_BUILD_JOBS=2 cargo test --locked --workspace --release --no-run
systemd-run --user --scope -p MemoryMax=8G -p MemorySwapMax=2G env CARGO_BUILD_JOBS=2 cargo test --locked --workspace --no-run
systemd-run --user --scope -p MemoryMax=3G -p MemorySwapMax=0 cargo test --locked --workspace
```

To compare real saves with the C# reader, point `PALCALC_TEST_SAVES` at a folder of them. Saves stay on your computer and are never committed. For Xbox / Game Pass, the C# classes only build on Windows, so `PALCALC_TEST_GAME_PASS` (a folder with copies of `wgs` folders in it) only checks that every world there loads: `cargo test -p palcalc-savegame --test game_pass`.

```fish
PALCALC_TEST_SAVES=/path/to/saves cargo test --release -p palcalc-save -p palcalc-gvas -p palcalc-savegame -p palcalc-solver -p palcalc-app
```

Other test switches:

- `PALCALC_PARITY_DUMP=<file>` reuses a game-data dump instead of running the C# program again.
- `PALCALC_TEST_DATA=<folder>` reads a real `data/` folder (settings, targets, presets) in the settings test.
- `PALCALC_WRITE_FIXTURES=1` rewrites the screen-wording and `data/*.json` fixtures in `crates/palcalc-app/tests/fixtures/`. Check the diff before committing.

Screen tests (`crates/rusty-palcalc/tests/screens/`) are one test program, because each one links the whole app. Slint allows one platform per process, so `main.rs` runs every screen in a process of its own. A new screen is a file with a `run` function and a line in the `screens!` list. They draw at 1600×900 without a window. Run them as part of the workspace, because the build shares Slint features across crates: `cargo test --workspace --test screens` for all, or with `-- tree` at the end for one.

## C# vs Rust differences

The Rust code copies the C# engine closely, including some odd behavior, so tests can compare the two directly. These are the differences we know about and accept:

- **C# isn't fully repeatable.** The same C# search can give a different list of paths in a different launch or with a different thread count, because .NET randomizes string hashes per launch and ties are decided by hash order. The best path almost always matches. The tests compare Rust's best path (time, eggs, gold, cakes) with the one-thread C# search, and pass if any of up to 12 C# launches matches. Rust gives the same list on every run and for every thread count.
- **Owned male/female pairs.** When Rust uses a male and a female copy of an owned Pal, it can label that input `composite` where C# labels it `owned`.
- **Gender wildcards.** When either gender costs the same, C# can mark parents `WILDCARD` or `OPPOSITE_WILDCARD`. Rust may pick a definite gender there.
- **Same-species parents** can be listed in either order. C# orders them by a per-launch hash.
- **Element names.** C# leaves element English names empty (a constructor parameter name doesn't match the JSON field). Rust reads them, so attack details show the element.
- **Attack search.** The Target attack pickers also list attacks whose element matches the search ("fire"). The original searches attack names only.
- **Built-in presets.** With no `data/presets.json` yet, the presets window lists 22 ready-made passive presets (`palcalc-app/src/builtin_presets.rs`). The original starts with none. Add Built-in Presets adds the ones a list doesn't have, and replaces the never-changed ones from versions up to 0.1.0-beta.8.
- **Clear All Presets.** Empties the list, groups too. An empty list is saved, so the built-in ones don't come back by themselves.
- **Preset groups.** The original's list has none. They work like the Target Pal groups below (`palcalc-app/src/groups.rs`, `ui/groups.slint`) and are saved in `presets.json` under `groups`, by the presets' names.
- **Breeding tree.** Laid out as in the original (a card per use of a Pal, each parent one column left of its child), plus a "Used 3×" tag on a Pal that appears more than once, which the original doesn't show. Hovering a card's picture or name shows the Paldex number, also not in the original.
- **Missing save files.** Load save lists Detected Players and the Global Palbox as the original's save page does, and also warns (on Load save and in the dashboard's Save pane) when a player's file is missing, since their Dimensional Pal Storage can't be read. The original only shows "Not found".
- **Already-owned hint.** When the fastest result is an owned Pal and there are others, an amber note points at them and the results list is highlighted briefly when the search finishes. The original has no such hint.
- **Avoid Philanthropist Pals.** A search option the original doesn't have, off by default. The app leaves Pals with a breeding-speed passive out of the owned Pals it gives the solver (`filters::search_pals`), unless the target wants that passive. The solver is unchanged.
- **Target Reset buttons.** The Target editor has Reset All plus a Reset for the Minimum IVs box and one for the skills box. The original's editor has no Reset buttons.
- **Crash log.** Help > Export Crash Log (`palcalc-app/src/crash_log.rs`) packs the same kinds of files as the original (all of `data/`, and the last two saves loaded, whole when small or else their main files). The original also writes `CRASHLOG.zip` by itself after a crash or a failed save load; Rusty PalCalc writes nothing outside `data/`, so the "Something went wrong" box has an Export Crash Log button instead. Player files keep their own names (the original adds a second `.sav`), Dimensional Pal Storage files are included, and there's no save cache to add. A short note says where the ZIP went; the original shows nothing on success.
- **Debug Logging** writes Rusty PalCalc's own debug lines only, so the window libraries' output doesn't bury them.
- **Where a time comes from.** Clicking a bred or wild card's time opens a breakdown (`palcalc-solver/src/step_time.rs`). It works the time out again with the search's own formulas and shows nothing unless the result is exactly the path's. The original has only the total.
- **Pal Location.** The original shows a Pal's slot, and its base on the map, in a popup while the pointer is over its location. Here a pin opens a window (`palcalc-app/src/map.rs`, `ui/places.slint`), which can also show the whole map. The map is a 4096-pixel copy of the original's (`rusty-palcalc/src/map_picture.rs` has the command that made it).
- **Target Pal groups.** The original's list has none. They're saved in `targets.json` under `groups`, by the cards' ids, and that part isn't written when there are no groups.
- **Check for Updates** (`palcalc-app/src/updates.rs`) runs only when clicked, sees pre-releases (the original's check doesn't), and can replace the program after asking. The web part is the system's `curl`.
- **Find All Breedable and Combos By Child.** Open inside the main window instead of in their own window. In Find All Breedable, a search shows only the matching cards (the original shows all of them and makes the matches pulse) and is cleared each time the tool opens. Run turns orange when the Source Pals or Gender Reversers boxes have changed since the last run. In Combos By Child, a parent with Philanthropist shows its rank icon instead of a hand with a heart.
- **Save Inspector.** Opens inside the main window and has no Details tab (raw save data for finding bugs). "All Pals" lists every match in one place, containers whose owner isn't known are listed under Other instead of being left out, an empty IV box asks for nothing (the original's Max IVs starts at 0, which hides nearly every Pal), and attacks that share a name count as one.
- **Custom Pals.** Edited in the Save Inspector and kept in `data/custom-pals.json` (`palcalc-app/src/custom_pals.rs`), written only after a change. A Pal, passive or attack the game data doesn't have stays in the file and is left out of searches; the original loses every custom Pal then. Export Save CSV leaves custom Pals out, as the original does. A waiting search keeps the custom Pals it was added with, and saved paths say when custom Pals changed since.
- **Blank saves.** The original's Virtual Saves (`palcalc-app/src/blank_saves.rs`). They go by a made-up path, `blank:<name>`, in the settings and saved paths, and are never a folder on disk.
- **Export Save.** Also puts each player's Dimensional Pal Storage in the ZIP. For an Xbox / Game Pass save, it leaves out the original's second copy of the files under their Game Pass names (`_raw_`). It stops with a message if a file can't be read.
- **Export Save CSV.** Says where the file went (the original shows a message only when it couldn't be written). Both use the Windows region's list separator; on Linux Rusty PalCalc uses a comma.
- **Times.** Rust writes times in `data/*.json` and reads save times in UTC; C# uses local time. Only the order of saves depends on this.
- **Error text.** Folder errors use the system's own message, and the Rust save reader words its failure reasons differently. Messages that start the same way ("couldn't finish reading this save.") still match. Rust also names the file that couldn't be read, or both files when two with a `_dps.sav` belong to one player.
- **Damaged data files.** When a file in `data/` can't be read, Rust keeps a copy as `<name>.bad.json`, uses defaults and says so on the Load save tab. The original also carries on with defaults, but can then save them over its settings and custom Pals files without keeping a copy.
- **Time limit.** With a limit set, C# can return slower paths when the target needs one gender. Its window never sets one. Rust's Max days box does, so Rust drops those paths.
- **Damaged Oodle data.** On some damaged data libooz carries on and fills the output with whatever memory follows its buffer. `palcalc-ooz` returns an error instead. When both accept the data, they give the same bytes.
- **Sorting non-English text.** C# sorts some names (player files, presets) by culture rules; Rust uses the .NET en-US order measured for ASCII and falls back to code-point order for other characters.

## Licenses

The code in this workspace is MIT ([LICENSE-MIT.txt](LICENSE-MIT.txt)), except `crates/palcalc-ooz`, which is **GPL-3.0-or-later** because it's translated from ooz, and `crates/rusty-palcalc`, which is **GPL-3.0-or-later** because it includes both and uses Slint under its GPL option. Slint's GPL option is version 3 only, so a Rusty PalCalc build is shared under GPL version 3 as a whole.

- **Save files** use `flate2` and related crates, all usable under the MIT License.
- **Slint** is used under its GPL-3.0 option. About carries the "Made with Slint" credit.
- **Notices:** `crates/rusty-palcalc/Licenses/THIRD-PARTY-NOTICES.txt` holds the copyright notice and license text of every crate in the Linux and Windows builds, plus the Rust standard library and the MinGW-w64 runtime. It ships in each download and shows in the Licenses window. Whenever `Cargo.lock` changes, it must be rebuilt from `cargo tree -e normal` for both targets, with each crate's license files from Cargo's cache.
