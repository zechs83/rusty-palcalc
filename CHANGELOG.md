# Changelog

What changed in each version of Rusty PalCalc, newest first.

<!--
  When a version is released, add a section for it at the top, headed with the
  version and an optional date (for example "## 0.1.0-beta - Jan 5, 2027"). Versions follow semver.org.
  Write it for players, not programmers.
-->

## Unreleased

- **Custom Pals.** Add Pals that aren't in your save, such as ones a friend would trade you, and use them in searches. In the Save Inspector, make a Custom Container, click **+**, and choose the Pal, its gender, IVs, passives and attacks. Searches and the Tools use them while **Custom containers** is checked on the Filters tab. They're kept for each save in `data/custom-pals.json` and never change the save itself.
- **Blank saves**, for when you can't get a copy of your save, such as on a console. Click **New Blank Save** on the Load save tab, give it a name, and add your Pals by hand.
- **Save Inspector**, in the Tools menu. Look through every container in your save, laid out in slots as in the game: each player's party, Palbox and Dimensional Pal Storage, each base with its viewing cages, and the Global Palbox. Search all of them at once by Pal, gender, passives, attacks and IVs: Pals that don't match fade, and every container shows how many match. **All matches** lists them in one place. Click a Pal for its level, IVs, passives and attacks, and its pin to see where it is.
- **Groups for your Passive Skill Presets**, which work like the Target Pals groups. Make one with New Group in the Presets window, then drag presets onto it or use the ⋮ on a preset. Each group can be collapsed, renamed and deleted (its presets are kept).
- **22 built-in presets** instead of 11, sorted into Workers, Combat, Mounts, Support and Early Game. If you already have a preset list, **Add Built-in Presets** in the Presets window adds the ones you don't have. It asks first, lists the old built-in ones it will replace, and leaves the ones you made or changed alone.
- **Clear All Presets** in the Presets window empties the list, so you can start your own.
- **When a save can't be loaded because of one bad file, the message now names that file** and says what to do about it. The same goes for a backup copy of a player's files left in the Players folder.
- Fixed Max days letting slower paths through when the Target Pal needs a certain gender.
- Fixed searches never suggesting a wild catch for a Pal you own when every one you own has too many unwanted passives to be used.

## 0.1.0-beta.8 - Dec 28, 2026

- **See where your Pals are.** Click the pin on an owned Pal in the breeding tree, Find All Breedable or Combos By Child to see its slot in the Palbox, party, storage or base. For Pals at a base or in a viewing cage, it also shows the base on the world map, which you can zoom and drag.
- **See where a time comes from.** Click the time on a card in the breeding tree to see the chances for the passives and IVs, how many eggs that takes on average, and the time for laying, hatching and the parents. Paths saved by an older version need a new search first.
- **Groups for your Target Pals** on the Breeding Dashboard, such as Workers or Combat. Make one with New Group, then drag Target Pals onto it or use the ⋮ on a card. Each group can be collapsed, renamed, deleted (its Pals are kept), and searched on its own with Queue. Groups are saved.
- **Check for Updates** in the Help menu now works. It only looks when you click it, shows what's new, and asks before it changes anything. Choose Update now to download the new version and replace the program, or open the download page to do it yourself. Your settings, Target Pals, presets and saved paths stay. Updating from inside the program hasn't been tried on a Windows PC yet; if it doesn't work, use the download page and please report it.
- **Light theme.** The Help menu now has a Theme choice: Dark, Light, or System, which follows your desktop. Dark is still the default.
- On the Breeding Dashboard, **Save** can be folded away, with the export buttons and Game Settings, to leave more room for your Target Pals. It stays as you left it.
- The program opens in a slightly wider window, so the search options on the Breeding Dashboard fit in one row.
- Fixed the right side of the Breeding Dashboard being cut off in windows narrower than about 1800 pixels.
- Clicking a checkbox no longer draws a frame around it. Moving to one with Tab still does.
- If exporting, browsing for a save, or one of the Tools fails unexpectedly, the program now shows what went wrong and keeps working, instead of staying stuck on that step.

## 0.1.0-beta.7 - Dec 27, 2026

- **Keep working while a search runs.** Targets, settings and Filters no longer lock, and you can look at your other Target Pals and their paths meanwhile. The search keeps using what you had when you pressed Run, and its paths go to the Target Pal it was started for. Only loading another save waits until it ends.
- **Search for several Target Pals in a row.** While a search runs, Run becomes **Add to Queue**, and **Queue All** on the Breeding Dashboard adds every Target Pal. The queue is listed under your Target Pals, where you can reorder it, remove searches, or clear it. Each search uses the target and settings it was added with. Closing the program with searches left asks first; the queue isn't saved.
- A search that finds no path now says so in amber, with what to try, instead of leaving "No breeding path yet" on the dashboard.
- Fixed the breeding steps on the Solve tab not scrolling, which hid the end of long paths and long lines. **View in Breeding Dashboard** is now beside the heading.
- **Faster searches.** In our limited testing, hard searches took about 40% less time, with the same results. The program is also a little smaller.

## 0.1.0-beta.6 - Dec 27, 2026

- **New Tools menu with Find All Breedable.** It lists every Pal you can breed from the ones you own, grouped by how many breeding steps it takes, with the parents to use and where they are. It has its own Source Pals boxes, so you can try other choices without changing your Filters. The Run button turns orange when your changes aren't in the results yet, and a search shows only the Pals that match.
- **Combos By Child**, also in the Tools menu. Pick a Pal to see every pair of parents that breeds it: the pairs you can breed now, the ones missing a parent, and whether that parent can be bred or has to be caught. Sort the pairs by IVs, name, or Philanthropist.
- **Export Save CSV** files open better in Excel. Names with non-English letters show properly, and on Windows the values are separated the way your region setting expects, so they land in their own columns in regions that use semicolons.
- If the CSV file is still open in another program such as Excel, the message now says to close it and try again.
- **New Export Save button**, beside Export Save CSV. It puts a copy of your save files in a ZIP, to share or keep. An Xbox / Game Pass save comes out as an ordinary save folder.

## 0.1.0-beta.5 - Dec 26, 2026

- **Xbox / Game Pass saves can be opened (experimental).** On Windows, worlds from the Xbox app show up in the save list on their own. You can also browse to the `containers.index` file inside the `wgs` folder, including a copy of that folder on Linux. This was tested with saves from 2024 to January 2026, not with one from Palworld 1.0 or later, so please report any problems.
- Fixed picking a save from the list on the Load save tab doing nothing.

## 0.1.0-beta.4 - Dec 26, 2026

- The Load save tab now lists each player in the save under **Detected Players**, showing whether their player file and Dimensional Pal Storage file were found, plus whether the Global Palbox was found.
- When player files are missing (for example a server save copied without its Players folder), the Load save tab and the dashboard's Save pane now warn that those players' Dimensional Pal Storage can't be read.
- When the fastest result is a Pal you already own, an amber note now says so and points you to the other results for ways to breed more. The results list is highlighted for a moment when the search finishes.
- New **Avoid Philanthropist Pals** checkbox on the Solve tab and the dashboard (off by default). It keeps your Pals with Philanthropist out of a search, so their children can't inherit it, unless your target asks for Philanthropist.
- Gold and rainbow passives on the breeding tree now have their in-game look, with the triangle pattern behind them. Rainbow ones fade from green to purple instead of being dark red.
- Hovering a Pal's picture or name on the breeding tree shows its Paldex number. The tooltips there also have a solid dark background now, so they are easier to read.
- Hovering **Minimum IVs** on the Target editor explains which of your Pals a search picks when several would work equally.
- The Breeding Dashboard gives the breeding tree about half again as much room at the default window size. The solver settings are packed into three rows, the side panes are narrower, and the search status shares a line with the start-here checkbox.
- While a search runs, the dashboard also shows how many pairings it has checked in the current step, as the Solve tab does.
- On the dashboard, the note about a Pal you already own now sits right above the results, the results list shows passives only when they differ between results, and the three Minimum IV boxes share one row.
- Presets now open in their own window, which lists each preset with its passives and their ranks. Search by preset or passive name, click one to use it, and rename, overwrite, or delete it from its row. **Save as Preset** is now in the Skills box beside Presets, and needs at least one passive chosen.
- When you name or rename a preset, the cursor starts in the Name box, and Escape cancels any confirm box.
- Search Passive Skills has a **Group by type** checkbox, off by default and remembered. It lists versions of the same skill together from strongest to weakest, under headings such as Attack, Work Speed, and Fire Attacks.
- Hovering a picker whose chosen name is too long for its box shows the whole name.
- Fixed Reset All Settings leaving typed text in the solver number boxes, Max Gold Cost, and the surgery search, even though the settings themselves had been reset.
- The license notes now say that the Palworld artwork and names aren't covered by the GPL.

## 0.1.0-beta.3 - Dec 23, 2026

- The Target tab's passive and attack lists now check whether each skill can actually reach the chosen Pal: your Pals that have it must be close enough within Max Breeding Steps, wild Pals must be allowed and close enough, and surgery must be allowed and within Max gold.
- Skills that can't be used are greyed out and can't be picked. Hovering the warning sign lists each reason.
- A chosen skill that can't be used (for example from a preset) shows the same reasons when you hover its box.
- New Search Passive Skills panel, opened with the 🔍 button beside Presets on the Target editor. It lists every passive with its tier and description, finds them by name or description even with small typos, and sorts by any column.
- Passive skill rank icons on the breeding tree are now the game's own icons, so the higher ranks are no longer squashed or overlapped.
- Hovering a greyed-out skill in the Target pickers now shows why it can't be used (the reasons didn't appear before).
- Fixed the Target editor staying locked after a search finished or was canceled, if a skills tab was clicked while it ran.
- The Pal, passive, and attack pickers on the Target editor now also find near matches, so a small typo like "lmaball" still finds Lamball. Typing a Paldeck number lists every Pal whose number contains it.
- New Export Save CSV button on the Load save tab and in the dashboard's Save pane. It writes every Pal in your save to a spreadsheet file: species, gender, level, owner, location, map coordinates of its base, IVs, passives, and attacks.
- On the breeding tree, an owned male and female pair that can be used as either gender is now one card listing both Pals side by side, with a purple glowing border, instead of three cards.
- A new copy now comes with eleven passive presets, each a full set of four passives: Combat Pal, Tank, Worker Pal, Low-Upkeep Worker, Night Shift Worker, Mount, Flying Mount, Water Mount, Rancher, Party Buddy, and Gathering Buddy. They can be renamed, changed, or deleted like your own. If you already have saved presets, nothing changes.
- The **About** button is now a **Help** menu with Debug Logging, Export Crash Log, Check for Updates (not working yet), and About.
- **Debug Logging** adds more detail to the log until the app closes. Turn it on, then repeat a problem before reporting it.
- **Export Crash Log** saves a ZIP to attach to a bug report: your settings, Target Pals, presets, saved paths, log files, and the last two saves you loaded. It includes your save files, so share it only with people you trust. It's also on the "Something went wrong" box.
- The Target editor's Minimum IVs box and skills box each have their own **Reset** button, which clears only that box. The Reset button at the top is now **Reset All** and clears the whole Target.
- Fixed a minimum IV box keeping its number after Reset when you had typed in it.
- The breeding tree no longer has long, crossing lines when one Pal is used for several breedings. That Pal now gets a card beside each breeding it feeds, marked **Used 2×**, **Used 3×**, and so on, and every card sits right next to the one it breeds into.

## 0.1.0-beta.2 - Dec 23, 2026

- Surgery gold is no longer counted twice when optional surgery is added on top of required surgery. The original PalCalc has the same fix.
- The version is shown exactly as tagged (0.1.0-beta.2).
- About and the README now say plainly that Rusty PalCalc is free, comes with no warranty, and is used at your own risk.
- The Licenses window and the downloads now carry the full copyright notice and license text of everything built into the program.

## 0.1.0-beta - Dec 22, 2026

The first version of Rusty PalCalc, a Palworld breeding calculator for Linux and Windows based on the original PalCalc by Tyler Camp.

- Reads Steam saves on Linux (including Proton and Flatpak Steam) and Windows. Xbox and Game Pass saves aren't supported.
- Step-by-step tabs (Load save, Filters, Target, Solve) and a Breeding Dashboard with the ranked results and a zoomable breeding tree.
- The breeding tree shows each Pal's passives two to a row, wanted ones first, with what each passive does on hover. Arrows run straight from parent to child and go around cards instead of over them.
- Targets with required and optional passives, minimum IVs, attack skills, and gender. Passive presets can be saved.
- Search options for wild Pals, gold, surgery, gender reversers, and Special Cakes.
- Settings, Filters, recent saves, Target Pals, presets, and each Target Pal's last breeding paths are kept in a `data` folder beside the program. A card's paths come back after a restart, with a note if the game has saved since.
- Downloads for Linux (`.tar.gz`) and Windows (`.zip`): unpack and double-click. No install needed, and nothing is written outside the program's folder. On Windows it opens without a console window.
