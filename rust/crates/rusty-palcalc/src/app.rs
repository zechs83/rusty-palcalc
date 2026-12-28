//! Connects the screens to the app logic (C# `App`, `MainWindowViewModel`,
//! `LoadSaveViewModel`, `RememberedSettings`): what the window shows comes from
//! `palcalc_app`, and each click or edit changes [`State`] and shows it again.
//!
//! - The Filters tab's boxes (C# `FiltersViewModel`) follow palcalc-app's `filters`
//!   module; the guild and player tree is rebuilt from each loaded world.
//! - The Target tab's form (C# `TargetSelectionViewModel`) follows palcalc-app's `target`
//!   module. It starts empty every launch. Presets go to `data/presets.json` at once.
//! - The Solve tab (C# `SolverResultsViewModel`) follows palcalc-app's `solve` module for
//!   the sentences. The search itself runs here, on a background thread, with Pause and
//!   Cancel. Only the save stays locked meanwhile. The search keeps what it started with,
//!   and its paths go to the Target Pal card that started it.
//! - The Breeding Dashboard (C# `TargetPalListViewModel` and
//!   `BreedingTreeViewModel`) uses the same Target editor, Filters, and Solve objects.
//!   Cards go to `data/targets.json` half a second after a change. Each card's last
//!   search goes to `data/paths.json` when it finishes (palcalc-app's `saved_paths`) and
//!   comes back when that world is loaded again, until the card is run again. Which card
//!   is selected stays in memory. After a search the center pane draws the selected path
//!   as a left-to-right tree.
//! - Saves are read on a background thread, so the window stays responsive; the result
//!   comes back to the window's thread.
//! - Settings are written to `data/settings.json` half a second after the last change, and
//!   when the window closes.
//! - An error that reaches a click or edit goes to the log and shows the "Something went
//!   wrong" box; the app keeps running.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

use palcalc_app::Grids;
use palcalc_app::about::{self, AboutContent, AboutLine};
use palcalc_app::breedable_tool;
use palcalc_app::builtin_presets::{self, Missing};
use palcalc_app::combos_tool;
use palcalc_app::csv_export;
use palcalc_app::custom_pals::CustomPalsFile;
use palcalc_app::dashboard::{
    CLOSE_CONFIRM, CLOSE_TITLE, EMPTY_MESSAGE, EMPTY_TITLE, Ended, RESET_CONFIRM, RESET_MESSAGE,
    RESET_TITLE, SEARCH_STOPPED_DELETED, SEARCHING, TargetPalCard, TargetPals, WAITING_CARD,
    apply_card, card_view, close_message, edited_since, reset_all_settings, species_name,
};
use palcalc_app::files::{DateTime, Store};
use palcalc_app::filters::{
    Bulk, GuildNode, allow_options, allow_status, avoids_philanthropist, bulk, container_rows,
    fresh_tree, has_usable_sources, remember_checked, search_pals, selection, set_container,
    source_pals, summary as filters_summary,
};
use palcalc_app::groups::{self, Group, ListRow};
use palcalc_app::load_save::{
    PalRow, Summary, add_recent, fill_from_detected, filter_rows, is_showing_selected_save,
    list_status, load_button, pal_rows, recent_entry, relabel, summary,
};
use palcalc_app::map::{self, MapView, PalPlace};
use palcalc_app::navigation::{self, NavState};
use palcalc_app::passive_search;
use palcalc_app::remembered::{CONTAINER_KEYS, ThemeChoice};
use palcalc_app::remembered::{
    FilterChoices, GameBox, GameSettingsBoxes, Preset, Remembered, SolverBoxes, SurgeryChoices,
    is_blank, same_path,
};
use palcalc_app::results::{self, ResultRow, format_results_header};
use palcalc_app::save_export;
use palcalc_app::saved_paths::{
    self, OLDER_CUSTOM_PALS_NOTE, OLDER_SAVE_NOTE, PathsFile, SavedPaths,
};
use palcalc_app::saves::{
    DetectedSave, GAME_PASS_WORLD_SELECTED, SEVERAL_GAME_PASS_WORLDS, find_saves,
    game_pass_worlds_in, home_folder, load_save, normalize_save_path,
};
use palcalc_app::search::{
    check_settings, game_settings_message, grids, processor_count, read_limits, search_settings,
};
use palcalc_app::solve::{
    self, CANCELED_OUTCOME, EDITED_TARGET_NOTE, EMPTY_OUTCOME, MAX_SHOWN_PATHS, ProgressText,
    QUEUED_NOTE, RUNNING_NOTE, SELECT_A_PATH, SolveInputs, error_outcome, format_elapsed,
    found_outcome, owned_hint, progress_text, search_target, surgery_bulk, waiting_note,
};
use palcalc_app::step_time;
use palcalc_app::target::{
    ATTACK_HELP, Availability, Catalogs, PASSIVE_HELP, SkillAvailability, SpeciesOption,
    TargetEditor, add_preset, passive_name, preset_summary, rename_preset, search_presets,
    skill_availability, validate_preset_name, view as target_view,
};
use palcalc_app::tree::{
    self, PassiveRole, PassiveTier, TreeInput, TreeLayout, TreeSource, ViewState,
};
use palcalc_app::updates;
use palcalc_app::{crash_log, log_file};
use palcalc_data::{AttackIdx, GameData, Gender, PassiveIdx};
use palcalc_savegame::LoadedWorld;
use palcalc_solver::native::{Prepared, SearchSettings, SearchTarget, SolverData, StepKind};
use palcalc_solver::protocol::GameSettings;
use palcalc_solver::solve::{Control, Host, Status};
use slint::{
    CloseRequestResponse, ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel,
};

use crate::map_picture;
use crate::portraits::portrait;
use crate::{
    About, AboutLineItem, AboutPartItem, AboutTranslationItem, BreedableCardItem, ComboCardItem,
    ComboParentItem, ContainerItem, Crash, Dashboard, Dialog, DropItem, Filters, HelpMenu,
    Inspector, LicenseItem, LoadSave, MainWindow, MapPinItem, Nav, PalCheckItem, PalPlaceItem,
    PalRowItem, PassiveSearch, PassiveSearchRow, PathItem, Places, PlayerFilesItem, PresetItem,
    PresetPassive, ResultTableItem, SaveChoiceItem, Solve, StepTime, StepTimeRow, SurgeryItem,
    Target, TargetCardItem, Theme, ToolGroupItem, ToolPalItem, Tools, TreeCardItem, TreePairItem,
    TreePassiveItem, TreeRowItem, Updates,
};

mod blank_saves;
mod custom_pals;
mod inspector;

/// One fade of the results highlight. The same time as `GlowBorder` in `ui/widgets.slint`.
const GLOW_FADE: Duration = Duration::from_millis(500);

const LICENSE_PROGRAM: &str = include_str!("../Licenses/RUSTY-PALCALC.txt");
const LICENSE_NOTICES: &str = include_str!("../Licenses/THIRD-PARTY-NOTICES.txt");
const LICENSE_GPL: &str = include_str!("../../palcalc-ooz/COPYING");

/// Where problems are reported.
pub const ISSUES_URL: &str = "https://github.com/zechs83/rusty-palcalc/issues";

/// Writes wait this long after the last change, so typing doesn't write on every key.
pub const SAVE_DELAY: Duration = Duration::from_millis(500);

/// Finds Steam saves on this computer.
pub type Detect = Arc<dyn Fn() -> Vec<DetectedSave> + Send + Sync>;
/// Opens a file dialog; `None` when nothing was picked.
pub type Pick = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;
/// The same, for a file to write; given the name to suggest.
pub type PickNamed = Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

/// How slow work (reading a save, finding saves, the file dialog) runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Background {
    /// On another thread; the result comes back through Slint's event loop.
    Threads,
    /// Right away, on the window's thread (tests and screenshots, which have no event loop).
    Inline,
    /// As `Inline`, but a search waits for [`App::finish_search`], so a test can do things
    /// while it runs.
    InlineHoldSearch,
}

/// What the app needs from the computer; tests give made-up ones.
#[derive(Clone)]
pub struct Options {
    /// Where `settings.json` and the other files go.
    pub data_folder: PathBuf,
    /// The user's home folder, for `~` in typed paths.
    pub home: String,
    pub detect: Detect,
    pub pick: Pick,
    /// Asks where to write Export Save CSV's file.
    pub pick_csv: Pick,
    /// Asks where to write Export Save's ZIP.
    pub pick_save_zip: PickNamed,
    /// Asks where to write Export Crash Log's ZIP.
    pub pick_crash_log: Pick,
    /// What Check for Updates needs from the computer.
    pub updates: updates::System,
    pub background: Background,
    /// [`SAVE_DELAY`]; zero writes at once.
    pub save_delay: Duration,
}

impl Options {
    /// The real computer: `data/` beside the program, Steam and Game Pass saves, the
    /// system's file dialog.
    pub fn for_this_computer() -> Options {
        Options {
            data_folder: Store::default_data_folder(),
            home: home_folder(),
            detect: Arc::new(find_saves),
            pick: Arc::new(|| {
                rfd::FileDialog::new()
                    .set_title(
                        "Select Palworld save (Level.sav, or containers.index for Game Pass)",
                    )
                    .add_filter("Palworld save", &["sav", "index"])
                    .add_filter("All files", &["*"])
                    .pick_file()
            }),
            pick_csv: Arc::new(|| {
                rfd::FileDialog::new()
                    .set_title("Export Save CSV")
                    .set_file_name(csv_export::DEFAULT_FILE_NAME)
                    .add_filter("CSV", &["csv"])
                    .save_file()
            }),
            pick_save_zip: Arc::new(|name| {
                rfd::FileDialog::new()
                    .set_title("Export Save")
                    .set_file_name(name)
                    .add_filter("ZIP", &["zip"])
                    .save_file()
            }),
            pick_crash_log: Arc::new(|| {
                rfd::FileDialog::new()
                    .set_title("Export Crash Log")
                    .set_file_name(crash_log::DEFAULT_FILE_NAME)
                    .add_filter("ZIP", &["zip"])
                    .save_file()
            }),
            updates: updates::System::for_this_computer(),
            background: Background::Threads,
            save_delay: SAVE_DELAY,
        }
    }
}

/// The four Game Settings boxes, in the order the screen numbers them.
const GAME_BOXES: [GameBox; 4] = [
    GameBox::BreedingSeconds,
    GameBox::IncubationMinutes,
    GameBox::PalboxWidth,
    GameBox::PalboxHeight,
];

/// Everything the window shows that isn't on screen yet in a ready form.
struct State {
    remembered: Remembered,
    store: Store,
    detected: Vec<DetectedSave>,
    loading: bool,
    error: String,
    world: Option<Rc<LoadedWorld>>,
    /// What the last Export Save or Export Save CSV did, and whether it failed. Cleared by
    /// the next load.
    export_note: String,
    export_failed: bool,
    /// Export Save is running; one at a time.
    save_exporting: bool,
    summary: Summary,
    /// The cleaned-up path the shown save was read from.
    loaded_path: String,
    rows: Vec<PalRow>,
    search: String,
    /// The Filters tab's guild and player boxes for the loaded world.
    tree: Vec<GuildNode>,
    /// The Filters checklists' search boxes: wild, then bred.
    pal_queries: [String; 2],
    /// The Target tab's form. Never saved; empty every launch.
    target: TargetEditor,
    /// Required / Optional / Attack Skills.
    skills_tab: usize,
    /// Which Target picker is open, or -1.
    open_picker: i32,
    /// Text in the open picker's search field. Not the chosen Pal or skill.
    picker_query: String,
    presets_open: bool,
    preset_query: String,
    dialog: TargetDialog,
    show_other_tabs: bool,
    tab: usize,
    /// The start-here checkbox: open the dashboard once the first load works.
    open_dashboard_after_load: bool,
    settings_dirty: bool,
    crash_showing: bool,
    /// The saves loaded this session, for Export Crash Log. Not saved.
    recent_saves: crash_log::RecentSaves,
    /// Export Crash Log: running, and what the last one did (red when it failed).
    crash_log_exporting: bool,
    /// Check for Updates, while its window is open.
    update: Option<updates::Phase>,
    /// Changes when that window closes, so an answer still on its way is dropped.
    update_run: u64,
    crash_log_notice: String,
    crash_log_failed: bool,
    /// The surgery list's search box. Not saved.
    surgery_query: String,
    /// The search now running or paused. Everything but the save can change meanwhile:
    /// it keeps what it started with.
    running: Option<RunningSearch>,
    /// Searches waiting for the running one to end, next first. Never filled while nothing
    /// runs, so whatever stops the running search also calls [`Inner::start_next`].
    waiting: VecDeque<QueuedSearch>,
    /// Bumped when a search starts, so a late result or progress tick is dropped.
    solve_run: u64,
    /// The results on screen: the open card's, never another card's.
    shown: CardSession,
    /// Shown instead of a status when a search ended because its card was deleted.
    stopped_note: &'static str,
    /// Bumped to scroll the Solve page to Run, or down to the breeding steps.
    scroll_run: i32,
    scroll_steps: i32,
    /// Dashboard Target Pals. Restored with no card selected.
    target_pals: TargetPals,
    /// Last finished search for each card, this session only.
    sessions: HashMap<String, CardSession>,
    targets_dirty: bool,
    /// Each card's last breeding paths, kept in `paths.json` across restarts.
    paths: PathsFile,
    /// A picked path row changed `paths`; it's written with the next save.
    paths_dirty: bool,
    /// Last laid-out tree, rebuilt when the selected path or the highlight inputs change.
    tree_layout: TreeLayout,
    tree_stamp: Option<TreeStamp>,
    tree_view: ViewState,
    tree_user_adjusted: bool,
    tree_needs_fit: bool,
    tree_viewport_w: f64,
    tree_viewport_h: f64,
    /// Cards marked done on the tree now on screen. Cleared when the path changes.
    tree_checked: HashSet<i32>,
    /// The circle a press landed on, until the button comes up.
    tree_press: Option<TreePress>,
    tree_tip: String,
    tree_tip_x: f32,
    tree_tip_y: f32,
    /// The pointer is over a completion circle (regular pointer instead of the hand).
    tree_over_check: bool,
    /// It's over a card's time or pin.
    tree_over_link: bool,
    /// The "How long this takes" window, while it's open.
    step_time: Option<step_time::View>,
    /// The Pal Location window, while it's open.
    places: Option<PlacesWindow>,
    /// Bumped when that window opens or closes, so a map read too late is dropped.
    places_run: u64,
    about_open: bool,
    licenses_open: bool,
    license_index: usize,
    /// The Search Passive Skills panel: open, its search text, and its column sort.
    passive_search_open: bool,
    passive_search_query: String,
    passive_search_sort: passive_search::Sort,
    /// The open Tools window, or `None`.
    tool: Option<ToolWindow>,
    /// The Save Inspector, while it's open.
    inspector: Option<inspector::Window>,
    /// Pals added by hand, for every world, and whether they've changed since they were
    /// written. The loaded world's are in `world` too, after its own (app/custom_pals.rs).
    custom: CustomPalsFile,
    custom_dirty: bool,
    /// How many of `world`'s Pals are the save's own.
    save_pals: usize,
    /// Changes with the loaded world's custom Pals.
    custom_mark: u64,
    /// Find All Breedable's search text, cleared each time it opens.
    tool_query: String,
    /// The Show IVs box, one for each [`Tool`], kept until the app closes.
    tool_show_ivs: [bool; 2],
    /// Combos By Child's Sort box, kept the same way.
    tool_sort: combos_tool::Sort,
    /// Bumped when a tool runs or closes, so a late answer is dropped.
    tool_run: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    FindAllBreedable,
    CombosByChild,
}

/// A Tools window: its own copy of the Source Pals and Gender Reversers
/// boxes (made when it opens, never saved), and the last answer.
struct ToolWindow {
    tool: Tool,
    tree: Vec<GuildNode>,
    choices: FilterChoices,
    reversers: bool,
    working: bool,
    /// The last Run's Pals, for Combos By Child's next child.
    prepared: Option<breedable_tool::Prepared>,
    /// Find All Breedable's answer.
    groups: Vec<breedable_tool::Group>,
    /// Combos By Child's child (its place in the species catalog), its open list, and that
    /// list's search.
    child: Option<usize>,
    child_open: bool,
    child_query: String,
}

/// The Pal Location window: one owned Pal, or a pair.
struct PlacesWindow {
    pals: Vec<PalPlace>,
    /// `None` when none of them is at a base.
    map: Option<MapView>,
    /// The map's pictures, full and small, once they're read.
    pictures: Option<[slint::Image; 2]>,
}

/// What the tree last drew, so a later push can skip the layout.
#[derive(Clone, PartialEq)]
struct TreeStamp {
    root: usize,
    required: Vec<PassiveIdx>,
    optional: Vec<PassiveIdx>,
    attacks: Vec<AttackIdx>,
    grids: Grids,
}

/// One card's last solve, held in memory until the app closes.
#[derive(Clone, Default)]
struct CardSession {
    rows: Vec<ResultRow>,
    selected: i32,
    outcome: String,
    ended: Ended,
    status: String,
    elapsed: String,
    /// Where the progress bar stopped, 0 to 100.
    overall: f32,
    /// Kept so the dashboard can draw the selected path.
    solution: Option<palcalc_solver::native::Solution>,
    /// The Pals that search used, so owned cards can show nickname, place, and IVs.
    pals: Vec<palcalc_savegame::PalInstance>,
    /// Container sizes from the Game Settings at the moment of that search.
    grids: Grids,
    /// The game's timers then. `None` for paths an older version saved.
    game: Option<GameSettings>,
    /// See [`State::custom_mark`].
    custom_pals: u64,
}

impl CardSession {
    fn failed(detail: &str) -> CardSession {
        CardSession {
            outcome: error_outcome(detail),
            ended: Ended::Error,
            status: "Stopped because of an error.".into(),
            ..CardSession::default()
        }
    }
}

/// The search now running. Its results go to its card, whichever one is on screen by then.
struct RunningSearch {
    run_id: u64,
    control: Arc<AtomicI32>,
    started: Instant,
    paused: bool,
    /// Its card as it was when Run (or Add to Queue) was pressed.
    card: TargetPalCard,
    /// The settings from the same moment.
    settings: SettingsStamp,
    progress: ProgressText,
    elapsed: String,
}

/// A search waiting its turn. It keeps the target, settings, and Source Pals it was added
/// with. The solver's request is only built when it starts, to save memory.
struct QueuedSearch {
    /// Its card as it was then. A card waits at most once.
    card: TargetPalCard,
    target: SearchTarget,
    settings: SearchSettings,
    /// The save and custom Pals then, and which of them it uses.
    world: Rc<LoadedWorld>,
    pals: Vec<usize>,
    grids: Grids,
    stamp: SettingsStamp,
}

/// Every setting a search uses, to tell when one changed since.
#[derive(Clone, PartialEq)]
struct SettingsStamp {
    solver: SolverBoxes,
    surgery: SurgeryChoices,
    game: GameSettingsBoxes,
    containers: Vec<(&'static str, bool)>,
    wild: Vec<bool>,
    bred: Vec<bool>,
    players: Vec<bool>,
    /// See [`State::custom_mark`].
    custom_pals: u64,
}

type HeldSearch = Box<dyn FnOnce(&Rc<Inner>)>;

struct Inner {
    ui: slint::Weak<MainWindow>,
    db: &'static GameData,
    options: Options,
    state: RefCell<State>,
    save_timer: Timer,
    /// Filters' lists, kept so a click changes rows in place (the lists keep their scroll).
    tree_model: Rc<VecModel<TreeRowItem>>,
    container_model: Rc<VecModel<ContainerItem>>,
    pal_models: [Rc<VecModel<PalCheckItem>>; 2],
    catalogs: Catalogs,
    picker_model: Rc<VecModel<DropItem>>,
    /// Every standard passive for the Search Passive Skills panel, in name order.
    passive_rows: Vec<passive_search::PassiveRow>,
    passive_search_model: Rc<VecModel<PassiveSearchRow>>,
    tool_tree_model: Rc<VecModel<TreeRowItem>>,
    tool_container_model: Rc<VecModel<ContainerItem>>,
    tool_group_model: Rc<VecModel<ToolGroupItem>>,
    tool_child_model: Rc<VecModel<DropItem>>,
    inspector: inspector::Models,
    /// Built once from the embedded game data. `None` if that build failed.
    solver: Option<Arc<SolverData>>,
    surgery_model: Rc<VecModel<SurgeryItem>>,
    path_model: Rc<VecModel<PathItem>>,
    card_model: Rc<VecModel<TargetCardItem>>,
    queue_model: Rc<VecModel<SharedString>>,
    /// The names of the Target Pal groups.
    group_model: Rc<VecModel<SharedString>>,
    preset_model: Rc<VecModel<PresetItem>>,
    /// The names of the groups of presets.
    preset_group_model: Rc<VecModel<SharedString>>,
    result_model: Rc<VecModel<ResultTableItem>>,
    tree_card_model: Rc<VecModel<TreeCardItem>>,
    /// Ticks the run clock while a search is going.
    solve_timer: Timer,
    /// See [`Background::InlineHoldSearch`].
    held_search: RefCell<Option<HeldSearch>>,
    /// Fades the results highlight in and out after a search with an owned-Pal hint.
    glow_timer: Timer,
}

/// What the name box names.
#[derive(Clone, Copy, Debug)]
enum NameAction {
    NewPreset,
    RenamePreset(usize),
    /// With this card or preset in it, when given.
    NewGroup(GroupedList, Option<usize>),
    RenameGroup(GroupedList, usize),
    NewCustomContainer,
    RenameCustomContainer(usize),
    NewBlankSave,
}

/// A list sorted into groups.
#[derive(Clone, Copy, Debug)]
enum GroupedList {
    TargetPals,
    Presets,
}

impl GroupedList {
    fn groups(self, s: &State) -> &[Group] {
        match self {
            GroupedList::TargetPals => &s.target_pals.groups,
            GroupedList::Presets => &s.remembered.preset_groups,
        }
    }

    fn groups_mut(self, s: &mut State) -> &mut Vec<Group> {
        match self {
            GroupedList::TargetPals => &mut s.target_pals.groups,
            GroupedList::Presets => &mut s.remembered.preset_groups,
        }
    }

    /// What its groups call the thing at `index`: a card's id, or a preset's name.
    fn id(self, s: &State, index: usize) -> Option<String> {
        match self {
            GroupedList::TargetPals => s.target_pals.cards.get(index).map(|c| c.id.clone()),
            GroupedList::Presets => s.remembered.presets.get(index).map(|p| p.name.clone()),
        }
    }
}

impl NameAction {
    /// Why `name` can't be used; empty when it can.
    fn error(self, s: &State, name: &str) -> String {
        let presets = &s.remembered.presets;
        match self {
            NameAction::NewPreset => validate_preset_name(presets, name, None),
            NameAction::RenamePreset(i) => validate_preset_name(presets, name, Some(i)),
            NameAction::NewGroup(list, _) => groups::name_error(list.groups(s), name, None),
            NameAction::RenameGroup(list, i) => groups::name_error(list.groups(s), name, Some(i)),
            NameAction::NewBlankSave => {
                palcalc_app::blank_saves::name_error(&s.custom.blank_saves, name)
            }
            NameAction::NewCustomContainer => Self::custom_container_error(s, name, None),
            NameAction::RenameCustomContainer(i) => Self::custom_container_error(s, name, Some(i)),
        }
    }
}

/// What a yes/no box does after yes.
#[derive(Clone, Copy, Debug)]
enum ConfirmAction {
    OverwritePreset(usize),
    DeletePreset(usize),
    DeleteGroup(GroupedList, usize),
    AddBuiltinPresets,
    ClearPresets,
    ResetSettings,
    DeleteCustomContainer(usize),
    /// The one on screen.
    RemoveBlankSave,
    /// Close the program, with searches left.
    Close,
}

/// The name or yes/no box over the window.
#[derive(Clone, Debug, Default)]
enum TargetDialog {
    #[default]
    None,
    Name {
        title: String,
        text: String,
        action: NameAction,
    },
    Confirm {
        title: String,
        message: String,
        label: String,
        action: ConfirmAction,
    },
}

/// The running app: the window and what it shows.
pub struct App {
    pub ui: MainWindow,
    inner: Rc<Inner>,
}

impl App {
    /// Opens the window's state: reads the files in `data/`, starts looking for Steam saves,
    /// and with "Start here next time" loads the last save.
    pub fn new(options: Options) -> Result<App, slint::PlatformError> {
        let db = GameData::embedded();
        let ui = MainWindow::new()?;
        // The desktop matches this id to a desktop file, when a package installs one.
        // We don't write one ourselves (nothing goes outside data/), so on Wayland the
        // title bar shows a generic icon. It has to be set before the window is shown.
        if let Err(e) = slint::set_xdg_app_id(APP_ID) {
            log::warn!("Could not set the window app id: {e}");
        }
        ui.set_app_icon(app_icon());
        let mut store = Store::new(&options.data_folder);
        let custom = store.load_custom_pals();
        let mut remembered = Remembered::new(db);
        let (settings, targets, presets, mut paths) = (
            store.load_settings(),
            store.load_targets(),
            store.load_presets_or_builtin(),
            store.load_paths(),
        );
        remembered.restore(db, &settings, &targets, &presets);
        let mut target_pals = TargetPals::restore(db, &remembered.targets);
        target_pals.restore_groups(&remembered.target_groups);
        // A card without a Pal isn't in targets.json, so a new card can get its id. Its
        // paths must not come along.
        let ids: Vec<&str> = target_pals.cards.iter().map(|c| c.id.as_str()).collect();
        paths.keep_cards(&ids);
        let inner = Rc::new(Inner {
            ui: ui.as_weak(),
            db,
            options,
            state: RefCell::new(State {
                remembered,
                store,
                detected: Vec::new(),
                loading: false,
                error: String::new(),
                world: None,
                export_note: String::new(),
                export_failed: false,
                save_exporting: false,
                summary: Summary::default(),
                loaded_path: String::new(),
                rows: Vec::new(),
                search: String::new(),
                tree: Vec::new(),
                pal_queries: [String::new(), String::new()],
                target: TargetEditor::default(),
                skills_tab: 0,
                open_picker: -1,
                picker_query: String::new(),
                presets_open: false,
                preset_query: String::new(),
                dialog: TargetDialog::None,
                show_other_tabs: false,
                tab: navigation::LOAD_SAVE_TAB,
                open_dashboard_after_load: false,
                settings_dirty: false,
                crash_showing: false,
                recent_saves: crash_log::RecentSaves::default(),
                crash_log_exporting: false,
                update: None,
                update_run: 0,
                crash_log_notice: String::new(),
                crash_log_failed: false,
                surgery_query: String::new(),
                running: None,
                waiting: VecDeque::new(),
                solve_run: 0,
                shown: CardSession::default(),
                stopped_note: "",
                scroll_run: 0,
                scroll_steps: 0,
                target_pals,
                sessions: HashMap::new(),
                targets_dirty: false,
                paths,
                paths_dirty: false,
                tree_layout: TreeLayout::default(),
                tree_stamp: None,
                tree_view: ViewState::IDENTITY,
                tree_user_adjusted: false,
                tree_needs_fit: true,
                tree_viewport_w: 0.0,
                tree_viewport_h: 0.0,
                tree_checked: HashSet::new(),
                tree_press: None,
                tree_tip: String::new(),
                tree_tip_x: 0.0,
                tree_tip_y: 0.0,
                tree_over_check: false,
                tree_over_link: false,
                step_time: None,
                places: None,
                places_run: 0,
                about_open: false,
                licenses_open: false,
                license_index: 0,
                passive_search_open: false,
                passive_search_query: String::new(),
                passive_search_sort: passive_search::Sort::default(),
                tool: None,
                inspector: None,
                custom,
                custom_dirty: false,
                save_pals: 0,
                custom_mark: 0,
                tool_query: String::new(),
                tool_show_ivs: [false; 2],
                tool_sort: combos_tool::Sort::default(),
                tool_run: 0,
            }),
            save_timer: Timer::default(),
            tree_model: Rc::new(VecModel::default()),
            container_model: Rc::new(VecModel::default()),
            pal_models: [Rc::new(VecModel::default()), Rc::new(VecModel::default())],
            catalogs: Catalogs::new(db),
            picker_model: Rc::new(VecModel::default()),
            passive_rows: passive_search::rows(db),
            passive_search_model: Rc::new(VecModel::default()),
            tool_tree_model: Rc::new(VecModel::default()),
            tool_container_model: Rc::new(VecModel::default()),
            tool_group_model: Rc::new(VecModel::default()),
            tool_child_model: Rc::new(VecModel::default()),
            inspector: inspector::Models::new(db),
            solver: match SolverData::new(db) {
                Ok(solver) => Some(Arc::new(solver)),
                Err(error) => {
                    log::error!("The solver's game data didn't load: {error}");
                    None
                }
            },
            surgery_model: Rc::new(VecModel::default()),
            path_model: Rc::new(VecModel::default()),
            card_model: Rc::new(VecModel::default()),
            queue_model: Rc::new(VecModel::default()),
            group_model: Rc::new(VecModel::default()),
            preset_model: Rc::new(VecModel::default()),
            preset_group_model: Rc::new(VecModel::default()),
            result_model: Rc::new(VecModel::default()),
            tree_card_model: Rc::new(VecModel::default()),
            solve_timer: Timer::default(),
            held_search: RefCell::new(None),
            glow_timer: Timer::default(),
        });
        APP.with(|slot| *slot.borrow_mut() = Some(Rc::downgrade(&inner)));
        let filters = ui.global::<Filters>();
        filters.set_tree(ModelRc::from(inner.tree_model.clone()));
        filters.set_containers(ModelRc::from(inner.container_model.clone()));
        filters.set_wild_pals(ModelRc::from(inner.pal_models[0].clone()));
        filters.set_bred_pals(ModelRc::from(inner.pal_models[1].clone()));
        let tools = ui.global::<Tools>();
        tools.set_tree(ModelRc::from(inner.tool_tree_model.clone()));
        tools.set_containers(ModelRc::from(inner.tool_container_model.clone()));
        tools.set_groups(ModelRc::from(inner.tool_group_model.clone()));
        tools.set_child_items(ModelRc::from(inner.tool_child_model.clone()));
        inner.inspector.connect(&ui);
        let sorts: Vec<SharedString> = combos_tool::Sort::ALL
            .iter()
            .map(|sort| sort.label().into())
            .collect();
        tools.set_sorts(ModelRc::new(VecModel::from(sorts)));
        ui.global::<Target>()
            .set_picker_items(ModelRc::from(inner.picker_model.clone()));
        let solve = ui.global::<Solve>();
        solve.set_surgery(ModelRc::from(inner.surgery_model.clone()));
        solve.set_paths(ModelRc::from(inner.path_model.clone()));
        let dashboard = ui.global::<Dashboard>();
        dashboard.set_cards(ModelRc::from(inner.card_model.clone()));
        dashboard.set_queue(ModelRc::from(inner.queue_model.clone()));
        dashboard.set_groups(ModelRc::from(inner.group_model.clone()));
        let target = ui.global::<Target>();
        target.set_presets(ModelRc::from(inner.preset_model.clone()));
        target.set_preset_groups(ModelRc::from(inner.preset_group_model.clone()));
        dashboard.set_results(ModelRc::from(inner.result_model.clone()));
        dashboard.set_tree_cards(ModelRc::from(inner.tree_card_model.clone()));
        fill_about(&ui);
        connect(&ui, &inner);
        let weak = Rc::downgrade(&inner);
        ui.window().on_close_requested(move || {
            if weak.upgrade().is_some_and(|me| me.ask_before_closing()) {
                CloseRequestResponse::KeepWindowShown
            } else {
                CloseRequestResponse::HideWindow
            }
        });
        inner.push_theme();
        inner.push_game_texts();
        inner.push();
        inner.push_rows();
        inner.push_filters();
        inner.push_presets();
        inner.push_target();

        inner.clone().guard(|| inner.detect());
        inner.clone().guard(|| inner.start());
        Ok(App { ui, inner })
    }

    /// Shows the window and runs until it closes; settings still waiting are written then.
    pub fn run(&self) -> Result<(), slint::PlatformError> {
        self.ui.run()?;
        self.flush();
        Ok(())
    }

    /// Writes settings still waiting for the delay.
    pub fn flush(&self) {
        self.inner.flush();
    }

    /// Runs the search [`Background::InlineHoldSearch`] kept waiting. False if there's none.
    pub fn finish_search(&self) -> bool {
        let search = self.inner.held_search.borrow_mut().take();
        let found = search.is_some();
        if let Some(search) = search {
            search(&self.inner);
        }
        found
    }

    /// Puts `path` in the save box and loads it, as picking it with Browse does.
    pub fn load_path(&self, path: &str) {
        let me = self.inner.clone();
        self.inner.guard(|| {
            let folder = normalize_save_path(Some(path), &me.options.home);
            if me.state.borrow().running.is_some() {
                return;
            }
            me.state.borrow_mut().remembered.save_path = folder;
            me.start_load();
        });
    }

    /// Runs `f` as a click would: an error in it shows the "Something went wrong" box.
    pub fn run_guarded(&self, f: impl FnOnce()) {
        self.inner.guard(f);
    }

    /// Scrolls the Solve page to the Breeding steps once the new section has been laid out.
    pub fn scroll_solve_after_layout(&self) {
        self.inner.scroll_solve_after_layout();
    }
}

/// The window's app id. A packaged install's `rusty-palcalc.desktop` would match it.
pub const APP_ID: &str = "rusty-palcalc";

/// The window icon: the rusty calculator the user chose for Rusty PalCalc. Windows and
/// X11 show it; Wayland ignores it.
fn app_icon() -> slint::Image {
    let bytes = include_bytes!("../assets/icon.png");
    image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map(|decoded| {
            let rgba = decoded.into_rgba8();
            slint::Image::from_rgba8(slint::SharedPixelBuffer::clone_from_slice(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
            ))
        })
        .unwrap_or_default()
}

/// Answers the window's callbacks.
fn connect(ui: &MainWindow, inner: &Rc<Inner>) {
    let ls = ui.global::<LoadSave>();
    let nav = ui.global::<Nav>();
    let crash = ui.global::<Crash>();

    macro_rules! on {
        ($target:expr, $method:ident, |$me:ident $(, $arg:ident)*| $body:expr) => {{
            let weak = Rc::downgrade(inner);
            $target.$method(move |$($arg),*| {
                if let Some($me) = weak.upgrade() {
                    let me2 = $me.clone();
                    me2.guard(|| $body);
                }
            });
        }};
    }

    on!(ls, on_choose, |me, index| me.choose(index));
    on!(ls, on_browse, |me| me.browse());
    on!(ls, on_load, |me| me.start_load());
    on!(ls, on_new_blank_save, |me| me.new_blank_save());
    on!(ls, on_remove_blank_save, |me| me.ask_remove_blank_save());
    on!(ls, on_export_csv, |me| me.export_csv());
    on!(ls, on_export_save, |me| me.export_save());
    on!(ls, on_game_text_edited, |me, which, text| me
        .game_text_edited(which, &text));
    on!(ls, on_farms_toggled, |me, checked| me
        .farms_toggled(checked));
    on!(ls, on_search_edited, |me, text| me.search_edited(&text));
    let filters = ui.global::<Filters>();
    on!(filters, on_tree_clicked, |me, guild, player| me
        .tree_clicked(guild, player));
    on!(filters, on_container_clicked, |me, index| me
        .container_clicked(index));
    on!(filters, on_query_edited, |me, wild, text| me
        .pal_query_edited(wild, &text));
    on!(filters, on_pal_clicked, |me, wild, index| me
        .pal_clicked(wild, index));
    on!(filters, on_bulk, |me, wild, what| me.pal_bulk(wild, what));
    let target = ui.global::<Target>();
    on!(target, on_picker_opened, |me, which| me
        .picker_opened(which));
    on!(target, on_picker_searched, |me, text| me
        .picker_searched(&text));
    on!(target, on_picker_dismissed, |me| me.picker_dismissed());
    on!(target, on_species_picked, |me, index| me
        .species_picked(index));
    on!(target, on_species_cleared, |me| me.species_cleared());
    on!(target, on_slot_picked, |me, which, index| me
        .slot_picked(which, index));
    on!(target, on_slot_cleared, |me, which| me.slot_cleared(which));
    on!(target, on_gender_picked, |me, index| me
        .gender_picked(index));
    on!(target, on_iv_edited, |me, which, text| me
        .iv_edited(which, &text));
    on!(target, on_reset, |me| me.target_reset());
    on!(target, on_ivs_reset, |me| me
        .section_reset(TargetEditor::clear_ivs));
    on!(target, on_skills_reset, |me| me
        .section_reset(TargetEditor::clear_skills));
    on!(target, on_skills_tab_picked, |me, index| me
        .skills_tab_picked(index));
    on!(target, on_presets_show, |me| me.presets_show());
    on!(target, on_presets_close, |me| me.presets_close());
    on!(target, on_preset_searched, |me, text| me
        .preset_searched(&text));
    on!(target, on_preset_apply, |me, index| me.preset_apply(index));
    on!(target, on_preset_rename, |me, index| me
        .preset_rename(index));
    on!(target, on_preset_overwrite, |me, index| me
        .preset_overwrite(index));
    on!(target, on_preset_delete, |me, index| me
        .preset_delete(index));
    on!(target, on_preset_save_new, |me| me.preset_save_new());
    let presets = GroupedList::Presets;
    on!(target, on_preset_move, |me, i, group| me
        .move_to_group(presets, i, group));
    on!(target, on_preset_new_group, |me, preset| me
        .new_group(presets, preset));
    on!(target, on_preset_rename_group, |me, i| me
        .rename_group(presets, i));
    on!(target, on_preset_delete_group, |me, i| me
        .delete_group(presets, i));
    on!(target, on_preset_toggle_group, |me, i| me
        .toggle_group(presets, i));
    on!(target, on_presets_add_builtin, |me| me
        .presets_add_builtin());
    on!(target, on_presets_clear, |me| me.presets_clear());
    let dialog = ui.global::<Dialog>();
    on!(dialog, on_name_edited, |me, text| me
        .dialog_name_edited(&text));
    on!(dialog, on_save, |me| me.dialog_save());
    on!(dialog, on_confirm, |me| me.dialog_confirm());
    on!(dialog, on_cancel, |me| me.dialog_cancel());
    on!(nav, on_select_tab, |me, index| me.select_tab(index));
    on!(nav, on_next, |me| me.next());
    on!(nav, on_reset, |me| me.ask_reset());
    let dashboard = ui.global::<Dashboard>();
    on!(dashboard, on_new_target, |me| me.new_target());
    on!(dashboard, on_select_card, |me, index| me.select_card(index));
    on!(dashboard, on_delete_card, |me, index| me.delete_card(index));
    on!(dashboard, on_queue_all, |me| me.queue_all());
    on!(dashboard, on_queue_group, |me, i| me.queue_group(i));
    let cards = GroupedList::TargetPals;
    on!(dashboard, on_move_card, |me, i, group| me
        .move_to_group(cards, i, group));
    on!(dashboard, on_new_group, |me, card| me
        .new_group(cards, card));
    on!(dashboard, on_rename_group, |me, i| me
        .rename_group(cards, i));
    on!(dashboard, on_delete_group, |me, i| me
        .delete_group(cards, i));
    on!(dashboard, on_toggle_group, |me, i| me
        .toggle_group(cards, i));
    on!(dashboard, on_queue_move, |me, index, by| me
        .queue_move(index, by));
    on!(dashboard, on_queue_remove, |me, index| me
        .queue_remove(index));
    on!(dashboard, on_queue_clear, |me| me.queue_clear());
    on!(dashboard, on_save_toggled, |me, open| me
        .save_section_toggled(open));
    on!(dashboard, on_start_here_toggled, |me| me
        .start_here_toggled());
    on!(dashboard, on_tree_viewport, |me, width, height| me
        .tree_viewport(width, height));
    on!(dashboard, on_tree_wheel, |me, delta, x, y| me
        .tree_wheel(delta, x, y));
    on!(dashboard, on_tree_pan, |me, dx, dy| me.tree_pan(dx, dy));
    on!(dashboard, on_tree_fit, |me| me.tree_fit());
    on!(dashboard, on_tree_zoom_in, |me| me.tree_zoom_in());
    on!(dashboard, on_tree_zoom_out, |me| me.tree_zoom_out());
    on!(dashboard, on_tree_release, |me, x, y| me.tree_release(x, y));
    on!(dashboard, on_tree_hover, |me, x, y| me.tree_hover(x, y));
    on!(dashboard, on_tree_leave, |me| me.tree_leave());
    {
        let weak = Rc::downgrade(inner);
        dashboard.on_tree_press(move |x, y| {
            let Some(me) = weak.upgrade() else {
                return false;
            };
            let mut hit = false;
            me.clone().guard(|| hit = me.tree_press(x, y));
            hit
        });
    }
    let about = ui.global::<About>();
    on!(about, on_open, |me| me.open_about());
    on!(about, on_close, |me| me.close_about());
    on!(about, on_open_licenses, |me| me.open_licenses());
    on!(about, on_close_licenses, |me| me.close_licenses());
    on!(about, on_pick_license, |me, index| me.pick_license(index));
    on!(about, on_open_link, |me, url| me.open_link(&url));
    let passives = ui.global::<PassiveSearch>();
    on!(passives, on_open, |me| me.open_passive_search());
    on!(passives, on_close, |me| me.close_passive_search());
    on!(passives, on_searched, |me, text| me
        .passive_search_typed(&text));
    on!(passives, on_group_toggled, |me| me
        .passive_search_group_toggled());
    on!(passives, on_header_clicked, |me, column| me
        .passive_search_sorted(column));
    let tools = ui.global::<Tools>();
    on!(tools, on_open_breedable, |me| me
        .open_tool(Tool::FindAllBreedable));
    on!(tools, on_open_combos, |me| me
        .open_tool(Tool::CombosByChild));
    on!(tools, on_child_opened, |me| me.tool_child_list(true, ""));
    on!(tools, on_child_searched, |me, text| me
        .tool_child_list(true, &text));
    on!(tools, on_child_dismissed, |me| me
        .tool_child_list(false, ""));
    on!(tools, on_child_picked, |me, index| me
        .tool_child_chosen(usize::try_from(index).ok()));
    on!(tools, on_child_cleared, |me| me.tool_child_chosen(None));
    on!(tools, on_sort_picked, |me, index| me.tool_sorted(index));
    on!(tools, on_close, |me| me.close_tool());
    on!(tools, on_run, |me| me.run_tool());
    on!(tools, on_searched, |me, text| me.tool_searched(&text));
    on!(tools, on_show_ivs_toggled, |me| me.tool_show_ivs_toggled());
    on!(tools, on_reversers_toggled, |me| me
        .tool_reversers_toggled());
    on!(tools, on_tree_clicked, |me, guild, player| me
        .tool_tree_clicked(guild, player));
    on!(tools, on_container_clicked, |me, index| me
        .tool_container_clicked(index));
    on!(tools, on_show_place, |me, pal| me.open_tool_place(pal));
    let save = ui.global::<Inspector>();
    on!(save, on_open, |me| me.open_inspector());
    on!(save, on_close, |me| me.close_inspector());
    on!(save, on_row_clicked, |me, i| me.inspector_row_clicked(i));
    on!(save, on_picker_opened, |me, which| me
        .inspector_picker(which, ""));
    on!(save, on_picker_searched, |me, text| me
        .inspector_picker_searched(&text));
    on!(save, on_picker_dismissed, |me| me.inspector_picker(-1, ""));
    on!(save, on_picked, |me, which, i| me
        .inspector_picked(which, Some(i)));
    on!(save, on_cleared, |me, which| me
        .inspector_picked(which, None));
    on!(save, on_gender_picked, |me, i| me
        .inspector_gender_picked(i));
    on!(save, on_iv_mode_picked, |me, i| me
        .inspector_iv_mode_picked(i));
    on!(save, on_iv_edited, |me, which, text| me
        .inspector_iv_edited(which, &text));
    on!(save, on_reset, |me| me.inspector_reset());
    on!(save, on_pal_clicked, |me, pal| me
        .inspector_pal_clicked(pal));
    on!(save, on_show_place, |me| me.inspector_show_place());
    on!(save, on_new_container, |me| me.new_custom_container());
    on!(save, on_rename_container, |me| me.rename_custom_container());
    on!(save, on_delete_container, |me| me.delete_custom_container());
    on!(save, on_add_pal, |me| me.add_custom_pal());
    on!(save, on_custom_clicked, |me, pal| me
        .custom_slot_clicked(pal));
    on!(save, on_own_gender_picked, |me, i| me
        .custom_gender_picked(i));
    on!(save, on_own_iv_edited, |me, which, text| me
        .custom_iv_edited(which, &text));
    on!(save, on_remove_pal, |me| me.remove_custom_pal());
    let solve = ui.global::<Solve>();
    on!(solve, on_box_edited, |me, which, text| me
        .box_edited(which, &text));
    on!(solve, on_cakes_toggled, |me| me.cakes_toggled());
    on!(solve, on_avoid_philanthropist_toggled, |me| me
        .avoid_philanthropist_toggled());
    on!(solve, on_reversers_toggled, |me| me.reversers_toggled());
    on!(solve, on_skip_toggled, |me| me.skip_toggled());
    on!(solve, on_gold_edited, |me, text| me.gold_edited(&text));
    on!(solve, on_surgery_query_edited, |me, text| me
        .surgery_query_edited(&text));
    on!(solve, on_surgery_clicked, |me, index| me
        .surgery_clicked(index));
    on!(solve, on_surgery_bulk, |me, what| me.surgery_bulk(what));
    on!(solve, on_run, |me| me.run_solver());
    on!(solve, on_pause, |me| me.pause_solver());
    on!(solve, on_resume, |me| me.resume_solver());
    on!(solve, on_cancel, |me| me.cancel_solver());
    on!(solve, on_path_picked, |me, index| me.path_picked(index));
    on!(solve, on_open_tree, |me| me
        .select_tab(navigation::DASHBOARD_TAB as i32));
    on!(crash, on_open_log_folder, |me| {
        let _ = open::that_detached(&me.options.data_folder);
    });
    let help = ui.global::<HelpMenu>();
    on!(help, on_theme_picked, |me, choice| me.pick_theme(choice));
    on!(help, on_debug_logging_toggled, |me| me
        .toggle_debug_logging());
    on!(help, on_export_crash_log, |me| me.export_crash_log());
    let updates = ui.global::<Updates>();
    on!(updates, on_check, |me| me.check_for_updates());
    on!(ui.global::<StepTime>(), on_close, |me| me.close_step_time());
    let places = ui.global::<Places>();
    on!(places, on_close, |me| me.close_places());
    on!(places, on_map_frame, |me, width, height| me
        .move_map(|map| map.resize(width.into(), height.into())));
    on!(places, on_map_pan, |me, dx, dy| me
        .move_map(|map| map.pan(dx.into(), dy.into())));
    on!(places, on_map_wheel, |me, delta, x, y| me.move_map(|map| {
        // One notch is 60 pixels, and zooms 1.2 times as in the original.
        let factor = 1.2_f64.powf(f64::from(delta) / 60.0);
        map.zoom(factor, Some((x.into(), y.into())));
    }));
    on!(places, on_map_zoom, |me, factor| me
        .move_map(|map| map.zoom(factor.into(), None)));
    on!(places, on_map_whole, |me| me.move_map(MapView::show_whole));
    on!(places, on_map_pins, |me| me.move_map(MapView::show_pins));
    on!(updates, on_update, |me| me.download_update());
    on!(updates, on_restart, |me| me.restart_updated());
    on!(updates, on_open_page, |me| {
        let page = me.updates_view().map(|view| view.page);
        me.open_link(&page.unwrap_or_default());
    });
    on!(updates, on_close, |me| me.close_updates());
    on!(help, on_notice_closed, |me| {
        me.state.borrow_mut().crash_log_notice.clear();
        me.push();
    });
    on!(crash, on_report, |_me| {
        let _ = open::that_detached(ISSUES_URL);
    });
    on!(crash, on_close, |me| {
        me.state.borrow_mut().crash_showing = false;
        me.push();
    });

    let weak = Rc::downgrade(inner);
    ui.window().on_close_requested(move || {
        if let Some(me) = weak.upgrade() {
            me.flush();
        }
        slint::CloseRequestResponse::HideWindow
    });
}

/// What to do with a finished job's result, on the window's thread.
type Finish = Box<dyn FnOnce(Box<dyn Any + Send>)>;

thread_local! {
    /// Work sent to other threads, waiting for its result: id → what to do with it.
    static WAITING: RefCell<HashMap<u64, Finish>> = RefCell::new(HashMap::new());
    static NEXT_JOB: Cell<u64> = const { Cell::new(0) };
    /// The open window, so a search's progress (which arrives on this thread) can find it.
    /// The worker never touches this: it only asks the event loop to.
    static APP: RefCell<Option<std::rc::Weak<Inner>>> = const { RefCell::new(None) };
}

/// Pause and Cancel for one search, and where its progress goes.
///
/// The worker can't hold the window (`Rc` stays on this thread), so a progress tick is
/// copied and handed back here. `control` is 0 run, 1 pause, 2 cancel.
struct SearchHost {
    control: Arc<AtomicI32>,
    run_id: u64,
}

impl Host for SearchHost {
    fn status(&self, status: &Status) {
        let status = *status;
        let run_id = self.run_id;
        let _ = slint::invoke_from_event_loop(move || {
            let me = APP.with(|slot| slot.borrow().clone().and_then(|weak| weak.upgrade()));
            if let Some(me) = me {
                me.apply_status(run_id, status);
            }
        });
    }

    fn control(&self) -> Control {
        match self.control.load(Ordering::Relaxed) {
            1 => Control::Pause,
            2 => Control::Cancel,
            _ => Control::Run,
        }
    }
}

/// A panic's message.
pub fn panic_text(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        String::new()
    }
}

impl Inner {
    fn ui(&self) -> MainWindow {
        self.ui.upgrade().expect("the window is open")
    }

    /// Runs `f`; if it fails, logs it and shows the "Something went wrong" box (once at a
    /// time; later errors are only logged).
    fn guard(self: &Rc<Self>, f: impl FnOnce()) {
        let Err(payload) = catch_unwind(AssertUnwindSafe(f)) else {
            return;
        };
        let text = panic_text(payload.as_ref());
        log::error!("Unhandled error: {text}");
        let show = {
            let mut s = self.state.borrow_mut();
            !std::mem::replace(&mut s.crash_showing, true)
        };
        if show {
            let ui = self.ui();
            let crash = ui.global::<Crash>();
            let text = dotnet_trim_or(&text, "No details were given.");
            crash.set_error_text(text.into());
            crash.set_log_path(
                palcalc_app::log_file::log_path(&self.options.data_folder)
                    .to_string_lossy()
                    .as_ref()
                    .into(),
            );
        }
        self.push();
        // (not part of `push`)
        self.push_tool();
        self.push_updates();
    }

    /// Runs `job` (on another thread unless [`Background::Inline`]), then on the window's
    /// thread `settle`, which ends any "working" state the job had, and `done` with the
    /// result. A job that crashed shows the crash box instead of calling `done`, so nothing
    /// is left waiting for it.
    fn spawn<T: Send + 'static>(
        self: &Rc<Self>,
        job: impl FnOnce() -> T + Send + 'static,
        settle: impl FnOnce(&mut State) + 'static,
        done: impl FnOnce(&Rc<Inner>, T) + 'static,
    ) {
        let job = move || catch_unwind(AssertUnwindSafe(job));
        let finish = move |me: &Rc<Inner>, result: std::thread::Result<T>| {
            settle(&mut me.state.borrow_mut());
            me.guard(|| match result {
                Ok(result) => done(me, result),
                Err(panic) => resume_unwind(panic),
            });
        };
        match self.options.background {
            Background::Inline | Background::InlineHoldSearch => finish(self, job()),
            Background::Threads => {
                let id = NEXT_JOB.with(|n| {
                    n.set(n.get() + 1);
                    n.get()
                });
                let me = self.clone();
                WAITING.with(|w| {
                    w.borrow_mut().insert(
                        id,
                        Box::new(move |any: Box<dyn Any + Send>| {
                            let result = any.downcast().expect("the job's own result");
                            finish(&me, *result);
                        }),
                    )
                });
                std::thread::spawn(move || {
                    let result = job();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(f) = WAITING.with(|w| w.borrow_mut().remove(&id)) {
                            f(Box::new(result));
                        }
                    });
                });
            }
        }
    }

    // --- Saving settings ---

    fn mark_settings(self: &Rc<Self>) {
        self.state.borrow_mut().settings_dirty = true;
        self.schedule_save();
    }

    /// Cards go to `targets.json` on the same delay as settings.
    fn mark_targets(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            s.remembered.targets = s.target_pals.saved_targets();
            s.remembered.target_groups = s.target_pals.groups.clone();
            s.targets_dirty = true;
        }
        self.schedule_save();
    }

    fn schedule_save(self: &Rc<Self>) {
        if self.options.save_delay.is_zero() {
            self.flush();
            return;
        }
        let weak = Rc::downgrade(self);
        // Starting again restarts the wait, so the write comes once the changes stop.
        self.save_timer
            .start(TimerMode::SingleShot, self.options.save_delay, move || {
                if let Some(me) = weak.upgrade() {
                    me.flush();
                }
            });
    }

    fn flush(&self) {
        self.save_timer.stop();
        {
            let mut s = self.state.borrow_mut();
            if s.settings_dirty {
                s.settings_dirty = false;
                let file = s.remembered.capture_settings(self.db);
                s.store.save_settings(&file);
            }
            if s.targets_dirty {
                s.targets_dirty = false;
                s.remembered.targets = s.target_pals.saved_targets();
                s.remembered.target_groups = s.target_pals.groups.clone();
                let file = s.remembered.capture_targets(self.db);
                s.store.save_targets(&file);
            }
            if s.paths_dirty {
                Self::save_paths_now(&mut s);
            }
            if s.custom_dirty {
                s.custom_dirty = false;
                let State { store, custom, .. } = &mut *s;
                store.save_custom_pals(custom);
            }
        }
        self.push();
    }

    /// Writes `paths.json` now, keeping only cards still in the Target Pals list.
    fn save_paths_now(s: &mut State) {
        let ids: Vec<String> = s.target_pals.cards.iter().map(|c| c.id.clone()).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        s.paths.keep_cards(&ids);
        s.paths_dirty = false;
        let State { store, paths, .. } = s;
        store.save_paths(paths);
    }

    /// Keeps a card's finished search in `paths.json`, or forgets it when that run left
    /// no paths (canceled, none found, or an error): a card's paths last until its next run.
    fn store_card_paths(s: &mut State, card: &str, session: &CardSession) {
        match (&session.solution, s.world.as_deref()) {
            (Some(solution), Some(world)) if !session.rows.is_empty() => {
                let roots: Vec<usize> = session.rows.iter().map(|r| r.root).collect();
                let (solution, pals) = saved_paths::compact(solution, &session.pals, &roots);
                let saved = SavedPaths {
                    world_folder: world.world_folder.to_string_lossy().into_owned(),
                    save_modified_ms: saved_paths::modified_ms(world.last_modified),
                    custom_pals: session.custom_pals,
                    selected: session.selected,
                    outcome: session.outcome.clone(),
                    status: session.status.clone(),
                    elapsed: session.elapsed.clone(),
                    grids: session.grids.clone(),
                    game: session.game.clone(),
                    solution,
                    pals,
                };
                s.paths.cards.insert(card.to_owned(), saved);
            }
            _ => {
                s.paths.cards.remove(card);
            }
        }
        Self::save_paths_now(s);
    }

    /// After a world loads: each card's saved paths from that world come back. Paths from
    /// another world stay in the file for when that world is loaded again. If the save
    /// changed since the search, the outcome says so.
    fn restore_saved_sessions(db: &'static GameData, s: &mut State) {
        let Some(world) = s.world.clone() else {
            return;
        };
        let folder = world.world_folder.to_string_lossy().into_owned();
        let modified = saved_paths::modified_ms(world.last_modified);
        let ids: Vec<String> = s.target_pals.cards.iter().map(|c| c.id.clone()).collect();
        for id in ids {
            let Some(saved) = s.paths.cards.get(&id) else {
                continue;
            };
            if saved.world_folder != folder {
                continue;
            }
            let ctx = palcalc_app::Context {
                db,
                pals: &saved.pals,
                grids: &saved.grids,
            };
            let rows: Vec<ResultRow> = results::rows(&saved.solution, &ctx)
                .into_iter()
                .take(MAX_SHOWN_PATHS)
                .collect();
            let Some(last) = rows.len().checked_sub(1) else {
                continue;
            };
            let mut outcome = saved.outcome.clone();
            if saved.save_modified_ms != modified {
                outcome = format!("{outcome} {OLDER_SAVE_NOTE}");
            } else if saved.custom_pals != s.custom_mark {
                outcome = format!("{outcome} {OLDER_CUSTOM_PALS_NOTE}");
            }
            let session = CardSession {
                ended: Ended::Fine,
                selected: saved.selected.clamp(0, i32::try_from(last).unwrap_or(0)),
                rows,
                outcome,
                status: saved.status.clone(),
                elapsed: saved.elapsed.clone(),
                overall: 100.0,
                solution: Some(saved.solution.clone()),
                pals: saved.pals.clone(),
                grids: saved.grids.clone(),
                game: saved.game.clone(),
                custom_pals: saved.custom_pals,
            };
            s.sessions.insert(id, session);
        }
        if s.target_pals.selected_card().is_some() {
            Self::restore_selected_session(s);
        }
    }

    // --- Loading ---

    /// The start-here checkbox: load the last save, then open the dashboard.
    fn start(self: &Rc<Self>) {
        let wanted = {
            let s = self.state.borrow();
            s.remembered.start_on_dashboard && !is_blank(&s.remembered.save_path)
        };
        if wanted {
            self.state.borrow_mut().open_dashboard_after_load = true;
            self.start_load();
        }
    }

    /// Looks for Steam and Game Pass saves; an empty save box gets the newest.
    fn detect(self: &Rc<Self>) {
        let detect = self.options.detect.clone();
        self.spawn(
            move || catch_unwind(AssertUnwindSafe(|| detect())).unwrap_or_default(),
            |_| {},
            |me, found| {
                {
                    let mut s = me.state.borrow_mut();
                    let loading = s.loading;
                    fill_from_detected(&mut s.remembered.save_path, loading, &found);
                    s.detected = found;
                }
                me.push();
            },
        );
    }

    /// The Load button: reads the save in the box.
    fn start_load(self: &Rc<Self>) {
        let path = {
            let mut s = self.state.borrow_mut();
            if s.loading || s.running.is_some() || is_blank(&s.remembered.save_path) {
                return;
            }
            s.loading = true;
            Self::unload(&mut s);
            s.show_other_tabs = navigation::show_other_tabs(s.show_other_tabs, false, true);
            s.tab = navigation::allowed_tab(s.tab, s.show_other_tabs);
            // The box drops quotes, spaces, and the file name.
            let path = normalize_save_path(Some(&s.remembered.save_path), &self.options.home);
            path.clone_into(&mut s.remembered.save_path);
            path
        };
        self.push();
        self.push_rows();
        let (home, db) = (self.options.home.clone(), self.db);
        let read = path.clone();
        self.spawn(
            move || {
                catch_unwind(AssertUnwindSafe(|| load_save(&read, &home, db))).unwrap_or_else(|p| {
                    Err(format!(
                        "Something went wrong while loading that save. {}",
                        panic_text(p.as_ref())
                    ))
                })
            },
            |s| s.loading = false,
            move |me, mut result| {
                if result
                    .as_ref()
                    .is_err_and(|e| e == SEVERAL_GAME_PASS_WORLDS)
                    && me.select_game_pass_world(&path)
                {
                    result = Err(GAME_PASS_WORLD_SELECTED.into());
                }
                me.finish_load(path, result);
            },
        );
    }

    /// Takes the save off the screen.
    fn unload(s: &mut State) {
        s.error.clear();
        s.world = None;
        s.export_note.clear();
        s.export_failed = false;
        s.rows.clear();
        s.tree.clear();
        s.summary = Summary::default();
        // Paths belong to the save that was on screen. Cards stay, and once a save loads,
        // each card's saved paths from that world come back from paths.json.
        s.sessions.clear();
        Self::show_session(s, CardSession::default());
        s.remembered.world_folder = None;
    }

    /// A picked Game Pass folder with several worlds: adds them to the dropdown, since they
    /// don't have folders of their own to browse to, and puts the newest in the box, so
    /// Load opens it. `false` if they're gone by now.
    fn select_game_pass_world(self: &Rc<Self>, path: &str) -> bool {
        let worlds = game_pass_worlds_in(path).unwrap_or_default();
        let Some(newest) = worlds.first() else {
            return false;
        };
        let mut s = self.state.borrow_mut();
        newest.world_folder.clone_into(&mut s.remembered.save_path);
        for world in worlds {
            if !s
                .detected
                .iter()
                .any(|d| same_path(&d.world_folder, &world.world_folder))
            {
                s.detected.push(world);
            }
        }
        true
    }

    fn finish_load(self: &Rc<Self>, path: String, result: Result<LoadedWorld, String>) {
        let loaded = {
            let mut s = self.state.borrow_mut();
            let loaded = match result {
                Ok(world) => {
                    for warning in &world.warnings {
                        log::warn!("{warning}");
                    }
                    s.loaded_path = path;
                    s.summary = summary(&world);
                    s.rows = pal_rows(&world.contents, self.db, &grids(&s.remembered.game));
                    s.remembered.world_folder = Some(s.summary.world_folder.clone());
                    // The boxes remembered for this world come back.
                    s.tree = fresh_tree(
                        Some(&world.contents),
                        s.remembered.world_folder.as_deref(),
                        &s.remembered.filters,
                    );
                    s.remembered.recent_saves = add_recent(
                        &s.remembered.recent_saves,
                        recent_entry(&world, DateTime::now_utc()),
                    );
                    if !blank_saves::is_blank(&world) {
                        s.recent_saves.note(&world.world_folder);
                    }
                    s.save_pals = world.contents.pals.len();
                    s.world = Some(Rc::new(world));
                    custom_pals::place_pals(self.db, &mut s);
                    Self::restore_saved_sessions(self.db, &mut s);
                    true
                }
                Err(message) => {
                    s.error = message;
                    false
                }
            };
            s.show_other_tabs = navigation::show_other_tabs(s.show_other_tabs, loaded, false);
            s.tab = navigation::allowed_tab(s.tab, s.show_other_tabs);
            if std::mem::take(&mut s.open_dashboard_after_load) && loaded {
                s.tab = navigation::DASHBOARD_TAB;
            }
            loaded
        };
        if loaded {
            self.mark_settings();
        }
        self.push();
        self.push_rows();
        self.push_filters();
        self.push_target();
    }

    /// A save picked from the dropdown loads at once (unless it's the one on screen).
    fn choose(self: &Rc<Self>, index: i32) {
        if self.state.borrow().running.is_some() {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            let (choices, _) = blank_saves::choices(&s);
            let Some(choice) = usize::try_from(index).ok().and_then(|i| choices.get(i)) else {
                return;
            };
            if same_path(&choice.path, &s.remembered.save_path) && (s.world.is_some() || s.loading)
            {
                return;
            }
            choice.path.clone_into(&mut s.remembered.save_path);
        }
        self.start_load();
    }

    /// Browse: the file dialog, then a load of the folder holding the picked file.
    fn browse(self: &Rc<Self>) {
        if self.state.borrow().loading || self.state.borrow().running.is_some() {
            return;
        }
        let pick = self.options.pick.clone();
        self.spawn(
            move || pick(),
            |_| {},
            |me, picked| {
                let Some(file) = picked else {
                    return;
                };
                let folder = normalize_save_path(Some(&file.to_string_lossy()), &me.options.home);
                if folder.is_empty() {
                    return;
                }
                // A search may have started while the dialog was open. It needs its save.
                if me.state.borrow().running.is_some() {
                    return;
                }
                me.state.borrow_mut().remembered.save_path = folder;
                me.push();
                me.start_load();
            },
        );
    }

    /// Help > Theme.
    fn pick_theme(self: &Rc<Self>, choice: i32) {
        let choice = usize::try_from(choice).ok();
        let Some(&theme) = choice.and_then(|i| ThemeChoice::ALL.get(i)) else {
            return;
        };
        self.state.borrow_mut().remembered.theme = theme;
        self.push_theme();
        self.mark_settings();
    }

    fn push_theme(&self) {
        let ui = self.ui();
        let colors = ui.global::<Theme>();
        colors.set_choice(self.state.borrow().remembered.theme as i32);
        colors.invoke_apply();
    }

    /// Help > Debug Logging. Only the log changes; the window shows the new state.
    fn toggle_debug_logging(self: &Rc<Self>) {
        let on = !log_file::debug_logging();
        log::info!("Debug logging turned {}", if on { "on" } else { "off" });
        log_file::set_debug_logging(on);
        self.push();
    }

    /// Help > Check for Updates. Nothing else ever starts a check.
    fn check_for_updates(self: &Rc<Self>) {
        let run = self.start_update_step(updates::Phase::Checking);
        let fetch = self.options.updates.fetch.clone();
        self.spawn(
            move || updates::check(&fetch, env!("CARGO_PKG_VERSION")),
            Self::end_update_step(run),
            move |me, found| {
                let phase = match found {
                    Ok(Some(release)) => updates::Phase::Found(release),
                    Ok(None) => updates::Phase::UpToDate,
                    Err(error) => updates::Phase::Failed {
                        error,
                        page: updates::releases_page(),
                    },
                };
                me.show_update(run, phase);
            },
        );
    }

    /// Update now. The program is only touched once the download is here and checked, and
    /// the window hasn't been closed meanwhile.
    fn download_update(self: &Rc<Self>) {
        let release = match &self.state.borrow().update {
            Some(updates::Phase::Found(release)) => release.clone(),
            _ => return,
        };
        if !self.updates_view().is_some_and(|view| view.can_update) {
            return;
        }
        let run = self.start_update_step(updates::Phase::Downloading(release.clone()));
        let fetch = self.options.updates.fetch.clone();
        let wanted = release.clone();
        self.spawn(
            move || updates::download(&fetch, &wanted),
            Self::end_update_step(run),
            move |me, archive| match archive {
                Ok(archive) => me.install_update(run, release, archive),
                Err(error) => me.show_update(run, updates::Phase::not_updated(release, &error)),
            },
        );
    }

    fn install_update(self: &Rc<Self>, run: u64, release: updates::Release, archive: Vec<u8>) {
        if self.state.borrow().update_run != run {
            return;
        }
        let run = self.start_update_step(updates::Phase::Installing(release.clone()));
        let system = self.options.updates.clone();
        self.spawn(
            move || updates::install(&system, &archive),
            Self::end_update_step(run),
            move |me, installed| {
                let phase = match installed {
                    Ok(()) => {
                        log::info!("Updated to version {}", release.version);
                        updates::Phase::Installed(release)
                    }
                    Err(error) => updates::Phase::not_updated(release, &error),
                };
                me.show_update(run, phase);
            },
        );
    }

    /// Shows a step that is working, and returns the run its answer has to match.
    fn start_update_step(&self, phase: updates::Phase) -> u64 {
        let run = {
            let mut s = self.state.borrow_mut();
            s.update = Some(phase);
            s.update_run += 1;
            s.update_run
        };
        self.push_updates();
        run
    }

    /// Closes the window if the step crashed; [`Self::show_update`] opens it again if not.
    fn end_update_step(run: u64) -> impl FnOnce(&mut State) + 'static {
        move |s| {
            if s.update_run == run {
                s.update = None;
            }
        }
    }

    fn show_update(&self, run: u64, phase: updates::Phase) {
        {
            let mut s = self.state.borrow_mut();
            if s.update_run != run {
                return;
            }
            if let updates::Phase::Failed { error, .. } = &phase {
                log::warn!("Check for Updates: {error}");
            }
            s.update = Some(phase);
        }
        self.push_updates();
    }

    fn close_updates(&self) {
        {
            let mut s = self.state.borrow_mut();
            // The program is being replaced; that can't stop halfway.
            if matches!(s.update, Some(updates::Phase::Installing(_))) {
                return;
            }
            s.update = None;
            s.update_run += 1;
        }
        self.push_updates();
    }

    /// Restart now: everything is saved, the new program starts, and this one closes.
    fn restart_updated(self: &Rc<Self>) {
        self.flush();
        let system = &self.options.updates;
        if let Err(error) = (system.start_program)(&system.program) {
            let run = self.state.borrow().update_run;
            let phase = updates::Phase::Failed {
                error: format!(
                    "The new version is installed, but it didn't start ({error}). Close Rusty PalCalc and open it again."
                ),
                page: String::new(),
            };
            self.show_update(run, phase);
            return;
        }
        self.close_window();
    }

    fn updates_view(&self) -> Option<updates::View> {
        let s = self.state.borrow();
        let phase = s.update.as_ref()?;
        Some(updates::view(
            phase,
            env!("CARGO_PKG_VERSION"),
            self.options.updates.can_install(),
            s.running.is_some() || !s.waiting.is_empty(),
        ))
    }

    fn push_updates(&self) {
        let view = self.updates_view();
        let ui = self.ui();
        let g = ui.global::<Updates>();
        g.set_visible(view.is_some());
        let view = view.unwrap_or_default();
        g.set_message(view.message.into());
        g.set_notes(view.notes.into());
        g.set_failed(view.failed);
        g.set_can_open_page(!view.page.is_empty());
        g.set_can_update(view.can_update);
        g.set_can_restart(view.can_restart);
        g.set_close_label(view.close.into());
    }

    /// Help > Export Crash Log (also on the crash box): asks where, then writes the ZIP
    /// in the background, since a save folder can be big.
    fn export_crash_log(self: &Rc<Self>) {
        let saves = {
            let mut s = self.state.borrow_mut();
            if s.crash_log_exporting {
                return;
            }
            s.crash_log_exporting = true;
            s.recent_saves.folders().to_vec()
        };
        self.push();
        let pick = self.options.pick_crash_log.clone();
        let data_folder = self.options.data_folder.clone();
        let write = move || {
            let mut out = pick()?;
            if out.extension().is_none() {
                out.set_extension("zip");
            }
            let entries = crash_log::entries(&data_folder, &saves, &out);
            log::debug!(
                "Writing a crash log with {} files to {}",
                entries.len(),
                out.display()
            );
            Some(
                crash_log::write_zip(&out, &entries, crash_log::Unreadable::LeaveOut).map(|()| out),
            )
        };
        self.spawn(
            // Its own notice tells of a crash: the crash box may be open already.
            move || {
                catch_unwind(AssertUnwindSafe(write))
                    .unwrap_or_else(|p| Some(Err(std::io::Error::other(panic_text(p.as_ref())))))
            },
            |s| s.crash_log_exporting = false,
            |me, outcome| {
                {
                    let mut s = me.state.borrow_mut();
                    match outcome {
                        None => {}
                        Some(Ok(path)) => {
                            s.crash_log_notice = format!("Crash log saved to {}.", path.display());
                            s.crash_log_failed = false;
                        }
                        Some(Err(e)) => {
                            log::warn!("Couldn't write the crash log: {e}");
                            s.crash_log_notice = format!("{} {e}", crash_log::FAILED);
                            s.crash_log_failed = true;
                        }
                    }
                }
                me.push();
            },
        );
    }

    /// Writes the loaded world's save files to a ZIP, on another thread.
    fn export_save(self: &Rc<Self>) {
        let folder = {
            let mut s = self.state.borrow_mut();
            let Some(world) = s.world.as_ref().filter(|_| !s.loading && !s.save_exporting) else {
                return;
            };
            let folder = world.world_folder.clone();
            s.save_exporting = true;
            s.export_note.clear();
            s.export_failed = false;
            folder
        };
        self.push();
        let pick = self.options.pick_save_zip.clone();
        let exported = folder.clone();
        self.spawn(
            move || {
                let name = save_export::default_file_name(&folder);
                let mut path = pick(&name)?;
                if path.extension().is_none() {
                    path.set_extension("zip");
                }
                Some(match save_export::export(&folder, &path) {
                    Ok(()) => Ok(save_export::done_note(&path)),
                    Err(e) => Err(csv_export::failed_note(&path, &e)),
                })
            },
            |s| s.save_exporting = false,
            move |me, outcome| {
                {
                    let mut s = me.state.borrow_mut();
                    // Another save may have been loaded meanwhile; the note says which file.
                    match outcome {
                        None => {}
                        Some(Ok(note)) => (s.export_note, s.export_failed) = (note, false),
                        Some(Err(note)) => {
                            log::warn!("Export Save of {}: {note}", exported.display());
                            (s.export_note, s.export_failed) = (note, true);
                        }
                    }
                }
                me.push();
            },
        );
    }

    /// Export Save CSV: every Pal in the loaded save, written where the user picks (".csv"
    /// added when the name has no extension, as the original's dialog does). The text is
    /// made here, since the world stays on this thread; the dialog and the write run in
    /// the background.
    fn export_csv(self: &Rc<Self>) {
        let (text, count) = {
            let s = self.state.borrow();
            let Some(world) = s.world.as_ref().filter(|_| !s.loading) else {
                return;
            };
            let grids = grids(&s.remembered.game);
            // Only what's in the save, as in the original: not Pals added by hand.
            let mut contents = world.contents.clone();
            contents.pals.truncate(s.save_pals);
            let text = csv_export::export(
                &contents,
                self.db,
                &grids,
                &csv_export::list_separator(),
                csv_export::NEWLINE,
            );
            let text = format!("{}{text}", csv_export::BOM);
            (text, contents.pals.len())
        };
        let pick = self.options.pick_csv.clone();
        self.spawn(
            move || {
                let mut path = pick()?;
                if path.extension().is_none() {
                    path.set_extension("csv");
                }
                Some(match std::fs::write(&path, text) {
                    Ok(()) => Ok(path),
                    Err(e) => Err(csv_export::failed_note(&path, &e)),
                })
            },
            |_| {},
            move |me, outcome| {
                let Some(outcome) = outcome else {
                    return;
                };
                {
                    let mut s = me.state.borrow_mut();
                    (s.export_note, s.export_failed) = match outcome {
                        Ok(path) => (csv_export::done_note(count, &path), false),
                        Err(note) => (note, true),
                    };
                }
                me.push();
            },
        );
    }

    // --- Edits ---

    fn game_text_edited(self: &Rc<Self>, which: i32, text: &str) {
        let Some(&which) = usize::try_from(which).ok().and_then(|i| GAME_BOXES.get(i)) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            let before = (s.remembered.game.numbers[2], s.remembered.game.numbers[3]);
            s.remembered.game.set_text(which, text);
            let after = (s.remembered.game.numbers[2], s.remembered.game.numbers[3]);
            // A new Palbox size renumbers the slots in the list.
            if before != after {
                let grids = grids(&s.remembered.game);
                let world = s.world.clone();
                if let Some(world) = world {
                    relabel(&mut s.rows, &world.contents, &grids);
                }
            }
        }
        self.push_game_texts();
        self.push_rows();
        self.mark_settings();
        self.push();
    }

    fn farms_toggled(self: &Rc<Self>, checked: bool) {
        self.state
            .borrow_mut()
            .remembered
            .game
            .multiple_breeding_farms = checked;
        self.mark_settings();
        self.push();
    }

    fn search_edited(self: &Rc<Self>, text: &str) {
        text.clone_into(&mut self.state.borrow_mut().search);
        self.push_rows();
        self.push();
    }

    fn select_tab(self: &Rc<Self>, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            s.tab = navigation::allowed_tab(usize::try_from(index).unwrap_or(0), s.show_other_tabs);
        }
        self.push();
    }

    fn next(self: &Rc<Self>) {
        let scroll_to_run = {
            let s = self.state.borrow();
            s.tab == navigation::SOLVE_TAB
                && navigation::buttons(&nav_state(&s, &self.catalogs, self.db)).next_label
                    == "Run Solver First"
        };
        if scroll_to_run {
            self.state.borrow_mut().scroll_run += 1;
            self.push_solve();
            // The page is already tall; bring Run up from below the surgery list.
            self.ui().invoke_scroll_solve();
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            if let Some(tab) = navigation::next_tab(&nav_state(&s, &self.catalogs, self.db)) {
                s.tab = tab;
            }
        }
        self.push();
    }

    // --- Filters ---

    /// A guild's box (`player` < 0) or a player's box.
    fn tree_clicked(self: &Rc<Self>, guild: i32, player: i32) {
        {
            let mut s = self.state.borrow_mut();
            let s = &mut *s;
            if !click_tree(&mut s.tree, guild, player) {
                return;
            }
            let folder = s.remembered.world_folder.clone();
            remember_checked(&mut s.remembered.filters, folder.as_deref(), &s.tree);
        }
        self.filters_changed();
    }

    fn container_clicked(self: &Rc<Self>, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            if !click_container(&mut s.remembered.filters, index) {
                return;
            }
        }
        self.filters_changed();
    }

    fn pal_query_edited(self: &Rc<Self>, wild: bool, text: &str) {
        text.clone_into(&mut self.state.borrow_mut().pal_queries[usize::from(!wild)]);
        self.push_filters();
    }

    fn pal_clicked(self: &Rc<Self>, wild: bool, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            let filters = &mut s.remembered.filters;
            let list = if wild {
                &mut filters.wild_pals
            } else {
                &mut filters.bred_pals
            };
            let Some(entry) = usize::try_from(index).ok().and_then(|i| list.get_mut(i)) else {
                return;
            };
            entry.1 = !entry.1;
        }
        self.filters_changed();
    }

    fn pal_bulk(self: &Rc<Self>, wild: bool, what: i32) {
        let what = match what {
            0 => Bulk::SelectAll,
            1 => Bulk::Clear,
            _ => Bulk::ResetToDefaults,
        };
        {
            let mut s = self.state.borrow_mut();
            let filters = &mut s.remembered.filters;
            let list = if wild {
                &mut filters.wild_pals
            } else {
                &mut filters.bred_pals
            };
            bulk(self.db, list, wild, what);
        }
        self.filters_changed();
    }

    fn filters_changed(self: &Rc<Self>) {
        self.mark_settings();
        self.push_filters();
        self.push_target();
        self.push();
    }

    // --- Target ---

    fn picker_opened(self: &Rc<Self>, which: i32) {
        {
            let mut s = self.state.borrow_mut();
            s.open_picker = which;
            // A fresh list. The previous search must not hide rows the next time it opens.
            s.picker_query.clear();
        }
        self.push_picker();
    }

    /// The search field changed. Filters the open list and leaves the choice alone.
    fn picker_searched(self: &Rc<Self>, text: &str) {
        self.state.borrow_mut().picker_query = text.to_owned();
        self.push_picker();
    }

    /// The list closed. Drops the filter so the next open starts from the full catalog.
    fn picker_dismissed(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            if s.open_picker < 0 && s.picker_query.is_empty() {
                return;
            }
            s.open_picker = -1;
            s.picker_query.clear();
        }
        self.push_picker();
    }

    fn species_picked(self: &Rc<Self>, index: i32) {
        if let Ok(i) = usize::try_from(index) {
            self.state
                .borrow_mut()
                .target
                .pick_species(&self.catalogs, i);
        }
        // Don't rebuild the open list here. The popup is destroyed when it closes, and
        // replacing its rows before `close()` drops the rest of the click.
        self.cards_from_editor();
        self.push_target();
        self.push();
    }

    fn slot_picked(self: &Rc<Self>, which: i32, index: i32) {
        let Ok(i) = usize::try_from(index) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            match which {
                1..=4 => s
                    .target
                    .pick_passive(&self.catalogs, true, (which - 1) as usize, i),
                5..=8 => s
                    .target
                    .pick_passive(&self.catalogs, false, (which - 5) as usize, i),
                9..=14 => s
                    .target
                    .pick_attack(&self.catalogs, (which - 9) as usize, i),
                _ => return,
            }
        }
        self.cards_from_editor();
        self.push_target();
        self.push();
    }

    fn species_cleared(self: &Rc<Self>) {
        self.state.borrow_mut().target.blank_species();
        self.clear_shown();
        self.cards_from_editor();
        self.push_target();
        self.push();
    }

    fn slot_cleared(self: &Rc<Self>, which: i32) {
        {
            let mut s = self.state.borrow_mut();
            match which {
                1..=4 => s.target.blank_passive(true, (which - 1) as usize),
                5..=8 => s.target.blank_passive(false, (which - 5) as usize),
                9..=14 => s.target.blank_attack((which - 9) as usize),
                _ => return,
            }
        }
        self.cards_from_editor();
        self.push_target();
        self.push();
    }

    fn gender_picked(self: &Rc<Self>, index: i32) {
        let gender = match index {
            1 => Gender::Male,
            2 => Gender::Female,
            _ => Gender::Wildcard,
        };
        self.state.borrow_mut().target.set_gender(gender);
        self.target_changed();
    }

    fn iv_edited(self: &Rc<Self>, which: i32, text: &str) {
        if let Ok(i) = usize::try_from(which) {
            self.state.borrow_mut().target.set_iv(i, text);
        }
        self.target_changed();
    }

    /// The Minimum IVs or skills box's Reset: an edit like emptying those boxes by hand.
    fn section_reset(self: &Rc<Self>, clear: fn(&mut TargetEditor)) {
        self.clear_target(clear);
        self.target_changed();
    }

    /// Reset All: the whole form empties, and the paths on screen go with it.
    fn target_reset(self: &Rc<Self>) {
        self.clear_target(TargetEditor::reset);
        self.clear_shown();
        self.target_changed();
    }

    /// Runs one of the Reset buttons' clears and closes the open picker.
    fn clear_target(&self, clear: fn(&mut TargetEditor)) {
        let mut s = self.state.borrow_mut();
        clear(&mut s.target);
        s.open_picker = -1;
        s.picker_query.clear();
    }

    fn skills_tab_picked(self: &Rc<Self>, index: i32) {
        if let Ok(i) = usize::try_from(index)
            && i <= 2
        {
            self.state.borrow_mut().skills_tab = i;
        }
        self.push_target();
    }

    /// Opens the presets window with an empty search.
    fn presets_show(self: &Rc<Self>) {
        let mut s = self.state.borrow_mut();
        s.presets_open = true;
        s.preset_query.clear();
        drop(s);
        self.push_presets();
        self.push_target();
    }

    fn presets_close(self: &Rc<Self>) {
        self.state.borrow_mut().presets_open = false;
        self.push_target();
    }

    fn preset_searched(self: &Rc<Self>, text: &str) {
        text.clone_into(&mut self.state.borrow_mut().preset_query);
        self.push_presets();
    }

    fn preset_apply(self: &Rc<Self>, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            let Some(preset) = usize::try_from(index)
                .ok()
                .and_then(|i| s.remembered.presets.get(i).cloned())
            else {
                return;
            };
            s.target.apply_preset(&self.catalogs, &preset);
            s.presets_open = false;
        }
        self.target_changed();
    }

    fn preset_rename(self: &Rc<Self>, index: i32) {
        let Ok(i) = usize::try_from(index) else {
            return;
        };
        let mut s = self.state.borrow_mut();
        let Some(preset) = s.remembered.presets.get(i) else {
            return;
        };
        s.dialog = TargetDialog::Name {
            title: format!("Rename Preset '{}'", preset.name),
            text: preset.name.clone(),
            action: NameAction::RenamePreset(i),
        };
        drop(s);
        self.push_target();
    }

    fn preset_overwrite(self: &Rc<Self>, index: i32) {
        let Ok(i) = usize::try_from(index) else {
            return;
        };
        let mut s = self.state.borrow_mut();
        let Some(preset) = s.remembered.presets.get(i) else {
            return;
        };
        s.dialog = TargetDialog::Confirm {
            title: "Overwrite Preset".into(),
            message: format!(
                "Overwrite the preset '{}' with the current selection of required and optional passive skills?",
                preset.name
            ),
            label: "Overwrite".into(),
            action: ConfirmAction::OverwritePreset(i),
        };
        drop(s);
        self.push_target();
    }

    fn preset_delete(self: &Rc<Self>, index: i32) {
        let Ok(i) = usize::try_from(index) else {
            return;
        };
        let mut s = self.state.borrow_mut();
        let Some(preset) = s.remembered.presets.get(i) else {
            return;
        };
        s.dialog = TargetDialog::Confirm {
            title: "Delete Preset".into(),
            message: format!("Delete the preset '{}'?", preset.name),
            label: "Delete".into(),
            action: ConfirmAction::DeletePreset(i),
        };
        drop(s);
        self.push_target();
    }

    fn preset_save_new(self: &Rc<Self>) {
        let mut s = self.state.borrow_mut();
        s.dialog = TargetDialog::Name {
            title: "New Preset Name".into(),
            text: String::new(),
            action: NameAction::NewPreset,
        };
        drop(s);
        self.push_target();
    }

    fn presets_clear(self: &Rc<Self>) {
        let mut s = self.state.borrow_mut();
        let message = match (s.remembered.presets.len(), s.remembered.preset_groups.len()) {
            (0, 0) => return,
            (0, _) => "Delete every group?".to_owned(),
            (1, 0) => "Delete your only preset?".to_owned(),
            (1, _) => "Delete your only preset and every group?".to_owned(),
            (n, 0) => format!("Delete all {n} presets?"),
            (n, _) => format!("Delete all {n} presets and every group?"),
        };
        s.dialog = TargetDialog::Confirm {
            title: "Clear All Presets".into(),
            message: message + " The ones you made or changed can't be brought back.",
            label: "Clear All".into(),
            action: ConfirmAction::ClearPresets,
        };
        drop(s);
        self.push_target();
    }

    fn presets_add_builtin(self: &Rc<Self>) {
        let mut s = self.state.borrow_mut();
        let Missing { presets, retired } = builtin_presets::missing(self.db, &s.remembered.presets);
        let mut message = match presets.len() {
            0 => return,
            1 => "Add 1 built-in preset?".to_owned(),
            n => format!("Add {n} built-in presets?"),
        };
        message += match retired.len() {
            _ if s.remembered.presets.is_empty() => "",
            0 => " Your own presets won't change.",
            _ => {
                " Your own presets won't change.\n\nThese older built-in ones, which you haven't changed, will be replaced: "
            }
        };
        if !retired.is_empty() {
            message += &retired.join(", ");
            message.push('.');
        }
        s.dialog = TargetDialog::Confirm {
            title: "Add Built-in Presets".into(),
            message,
            label: "Add".into(),
            action: ConfirmAction::AddBuiltinPresets,
        };
        drop(s);
        self.push_target();
    }

    fn dialog_name_edited(self: &Rc<Self>, text: &str) {
        if let TargetDialog::Name { text: current, .. } = &mut self.state.borrow_mut().dialog {
            text.clone_into(current);
        }
        self.push_target();
    }

    fn dialog_save(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            let TargetDialog::Name { text, action, .. } = s.dialog.clone() else {
                return;
            };
            if !action.error(&s, &text).is_empty() {
                return;
            }
            match action {
                NameAction::NewGroup(list, member) => {
                    let member = member.and_then(|i| list.id(&s, i));
                    groups::add(list.groups_mut(&mut s), &text, member.as_deref());
                    s.dialog = TargetDialog::None;
                    drop(s);
                    return self.groups_changed(list);
                }
                NameAction::RenameGroup(list, i) => {
                    if let Some(group) = list.groups_mut(&mut s).get_mut(i) {
                        text.trim().clone_into(&mut group.name);
                    }
                    s.dialog = TargetDialog::None;
                    drop(s);
                    return self.groups_changed(list);
                }
                NameAction::NewBlankSave => {
                    s.dialog = TargetDialog::None;
                    drop(s);
                    self.push_target();
                    return self.add_blank_save(&text);
                }
                NameAction::NewCustomContainer => {
                    s.dialog = TargetDialog::None;
                    drop(s);
                    self.add_custom_container(&text);
                    return self.push_target();
                }
                NameAction::RenameCustomContainer(i) => {
                    s.dialog = TargetDialog::None;
                    drop(s);
                    self.apply_container_name(i, &text);
                    return self.push_target();
                }
                NameAction::RenamePreset(i) => {
                    let old = GroupedList::Presets.id(&s, i).unwrap_or_default();
                    rename_preset(&mut s.remembered.presets, i, &text);
                    groups::rename_member(&mut s.remembered.preset_groups, &old, text.trim());
                }
                NameAction::NewPreset => {
                    let required = s.target.required_passives(&self.catalogs);
                    let optional = s.target.optional_passives(&self.catalogs);
                    add_preset(&mut s.remembered.presets, &text, required, optional);
                }
            }
            s.dialog = TargetDialog::None;
        }
        self.presets_changed();
    }

    fn dialog_confirm(self: &Rc<Self>) {
        let action = {
            let mut s = self.state.borrow_mut();
            let TargetDialog::Confirm { action, .. } = s.dialog else {
                return;
            };
            s.dialog = TargetDialog::None;
            action
        };
        match action {
            ConfirmAction::DeleteGroup(list, i) => {
                let mut s = self.state.borrow_mut();
                let groups = list.groups_mut(&mut s);
                if i < groups.len() {
                    groups.remove(i);
                }
                drop(s);
                self.groups_changed(list);
            }
            ConfirmAction::ClearPresets => {
                let mut s = self.state.borrow_mut();
                s.remembered.presets.clear();
                s.remembered.preset_groups.clear();
                drop(s);
                self.presets_changed();
            }
            ConfirmAction::AddBuiltinPresets => {
                builtin_presets::add(self.db, &mut self.state.borrow_mut().remembered);
                self.presets_changed();
            }
            ConfirmAction::OverwritePreset(i) => {
                let mut s = self.state.borrow_mut();
                let required = s.target.required_passives(&self.catalogs);
                let optional = s.target.optional_passives(&self.catalogs);
                if let Some(preset) = s.remembered.presets.get_mut(i) {
                    preset.required = required;
                    preset.optional = optional;
                }
                drop(s);
                self.presets_changed();
            }
            ConfirmAction::DeletePreset(i) => {
                let mut s = self.state.borrow_mut();
                if i < s.remembered.presets.len() {
                    let preset = s.remembered.presets.remove(i);
                    groups::leave(&mut s.remembered.preset_groups, &preset.name);
                }
                drop(s);
                self.presets_changed();
            }
            ConfirmAction::ResetSettings => self.apply_reset(),
            ConfirmAction::RemoveBlankSave => self.remove_blank_save(),
            ConfirmAction::DeleteCustomContainer(i) => {
                self.remove_custom_container(i);
                self.push_target();
            }
            ConfirmAction::Close => self.close_window(),
        }
    }

    fn presets_changed(self: &Rc<Self>) {
        self.save_presets();
        self.push_presets();
        self.push_target();
    }

    /// Closes the program without asking. Its searches stop.
    fn close_window(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            s.waiting.clear();
            self.stop_search(&mut s);
        }
        self.push_target();
        self.push();
        if let Err(error) = self.ui().hide() {
            log::error!("The window didn't close: {error}");
        }
    }

    fn dialog_cancel(self: &Rc<Self>) {
        self.state.borrow_mut().dialog = TargetDialog::None;
        self.push_target();
    }

    fn target_changed(self: &Rc<Self>) {
        self.cards_from_editor();
        self.push_picker();
        self.push_target();
        self.push();
    }

    /// Writes the editor onto the open card, or starts a card on the first species pick.
    fn cards_from_editor(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            let State {
                target_pals,
                target,
                ..
            } = &mut *s;
            target_pals.editor_changed(self.db, target, &self.catalogs);
        }
        self.mark_targets();
    }

    // --- Dashboard ---

    /// Puts a card's results on screen, and starts its tree afresh: a card without paths
    /// has no tree stamp, so the last card's tree would stay otherwise.
    fn show_session(s: &mut State, session: CardSession) {
        s.shown = session;
        s.stopped_note = "";
        s.tree_layout = TreeLayout::default();
        s.tree_checked.clear();
        s.tree_press = None;
        s.tree_tip.clear();
        s.tree_over_check = false;
        s.tree_over_link = false;
        s.tree_stamp = None;
        s.tree_view = ViewState::IDENTITY;
        s.tree_user_adjusted = false;
        s.tree_needs_fit = true;
    }

    /// The card on screen is the one with this id.
    fn is_open(s: &State, card: &str) -> bool {
        s.target_pals.selected_card().is_some_and(|c| c.id == card)
    }

    /// A search is running, and the card it's for is the one on screen.
    fn search_is_on_screen(s: &State) -> bool {
        s.running
            .as_ref()
            .is_some_and(|r| Self::is_open(s, &r.card.id))
    }

    /// Keeps a card's results, and shows them if it's the open one. Another card's screen
    /// stays exactly as it is.
    fn store_session(s: &mut State, card: String, session: CardSession) {
        if Self::is_open(s, &card) {
            Self::show_session(s, session.clone());
        }
        s.sessions.insert(card, session);
    }

    fn remember_visible_session(s: &mut State) {
        let Some(id) = s.target_pals.selected_card().map(|c| c.id.clone()) else {
            return;
        };
        // While its search runs, the card shows no results. Those aren't its last ones.
        if Self::search_is_on_screen(s) {
            return;
        }
        s.sessions.insert(id, s.shown.clone());
    }

    /// Shows the open card's last results, or none while its search runs.
    fn restore_selected_session(s: &mut State) {
        if Self::search_is_on_screen(s) {
            Self::show_session(s, CardSession::default());
            return;
        }
        let session = s
            .target_pals
            .selected_card()
            .and_then(|c| s.sessions.get(&c.id).cloned())
            .unwrap_or_default();
        Self::show_session(s, session);
    }

    /// C# `New`: keep the open card, clear the editor, leave a running search alone.
    fn new_target(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            Self::remember_visible_session(&mut s);
            let State {
                target_pals,
                target,
                ..
            } = &mut *s;
            target_pals.new_target(self.db, target, &self.catalogs);
            s.open_picker = -1;
            s.picker_query.clear();
            Self::show_session(&mut s, CardSession::default());
        }
        self.mark_targets();
        self.push_target();
        self.push();
    }

    fn select_card(self: &Rc<Self>, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            Self::remember_visible_session(&mut s);
            let selected = {
                let State {
                    target_pals,
                    target,
                    ..
                } = &mut *s;
                target_pals.select(self.db, index, target, &self.catalogs)
            };
            if !selected {
                return;
            }
            s.open_picker = -1;
            s.picker_query.clear();
            Self::restore_selected_session(&mut s);
        }
        self.mark_targets();
        self.push_target();
        self.push();
    }

    fn delete_card(self: &Rc<Self>, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            Self::remember_visible_session(&mut s);
            let Some(id) = s.target_pals.cards.get(index).map(|c| c.id.clone()) else {
                return;
            };
            let result = {
                let State {
                    target_pals,
                    target,
                    ..
                } = &mut *s;
                target_pals.delete(index, target, &self.catalogs)
            };
            s.sessions.remove(&id);
            if s.paths.cards.remove(&id).is_some() {
                Self::save_paths_now(&mut s);
            }
            s.waiting.retain(|q| q.card.id != id);
            // Its search has nowhere to put its paths any more.
            let searched = s.running.as_ref().is_some_and(|r| r.card.id == id);
            if searched {
                self.stop_search(&mut s);
            }
            if result.load_selected {
                Self::restore_selected_session(&mut s);
            } else if result.cleared_editor {
                Self::show_session(&mut s, CardSession::default());
            }
            s.open_picker = -1;
            s.picker_query.clear();
            if searched {
                s.stopped_note = SEARCH_STOPPED_DELETED;
            }
        }
        self.start_next();
        self.mark_targets();
        self.push_target();
        self.push();
    }

    /// Moves a card or preset into a group, by dragging or from its menu; -1 is no group.
    fn move_to_group(self: &Rc<Self>, list: GroupedList, index: i32, group: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let group = usize::try_from(group).ok();
        let moved = {
            let mut s = self.state.borrow_mut();
            let id = list.id(&s, index);
            id.is_some_and(|id| groups::move_to(list.groups_mut(&mut s), &id, group))
        };
        if moved {
            self.groups_changed(list);
        }
    }

    /// Asks for a new group's name. The card or preset goes into it; -1 for none.
    fn new_group(self: &Rc<Self>, list: GroupedList, member: i32) {
        self.state.borrow_mut().dialog = TargetDialog::Name {
            title: "New Group Name".into(),
            text: String::new(),
            action: NameAction::NewGroup(list, usize::try_from(member).ok()),
        };
        self.push_target();
    }

    fn rename_group(self: &Rc<Self>, list: GroupedList, index: i32) {
        self.with_group(list, index, |i, name| TargetDialog::Name {
            title: format!("Rename Group '{name}'"),
            text: name.to_owned(),
            action: NameAction::RenameGroup(list, i),
        });
    }

    fn delete_group(self: &Rc<Self>, list: GroupedList, index: i32) {
        let things = match list {
            GroupedList::TargetPals => "Target Pals",
            GroupedList::Presets => "presets",
        };
        self.with_group(list, index, |i, name| TargetDialog::Confirm {
            title: format!("Delete group '{name}'?"),
            message: format!("Its {things} are kept. They go back to the top of the list."),
            label: "Delete".into(),
            action: ConfirmAction::DeleteGroup(list, i),
        });
    }

    fn with_group(
        self: &Rc<Self>,
        list: GroupedList,
        index: i32,
        dialog: impl FnOnce(usize, &str) -> TargetDialog,
    ) {
        let Ok(i) = usize::try_from(index) else {
            return;
        };
        {
            let mut s = self.state.borrow_mut();
            let Some(group) = list.groups(&s).get(i) else {
                return;
            };
            s.dialog = dialog(i, &group.name);
        }
        self.push_target();
    }

    /// Shows or hides what's in a group.
    fn toggle_group(self: &Rc<Self>, list: GroupedList, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            // A search in the presets shows every group open.
            if matches!(list, GroupedList::Presets) && !s.preset_query.trim().is_empty() {
                return;
            }
            if let Ok(i) = usize::try_from(index)
                && let Some(group) = list.groups_mut(&mut s).get_mut(i)
            {
                group.collapsed = !group.collapsed;
            }
        }
        self.groups_changed(list);
    }

    fn groups_changed(self: &Rc<Self>, list: GroupedList) {
        match list {
            GroupedList::TargetPals => {
                self.mark_targets();
                self.push_target();
                self.push_dashboard();
            }
            GroupedList::Presets => self.presets_changed(),
        }
    }

    /// The dashboard's Save section was opened or folded away.
    fn save_section_toggled(self: &Rc<Self>, open: bool) {
        self.state.borrow_mut().remembered.save_collapsed = !open;
        self.mark_settings();
    }

    fn start_here_toggled(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            s.remembered.start_on_dashboard = !s.remembered.start_on_dashboard;
        }
        self.mark_settings();
        self.push();
    }

    /// Closing with searches left asks first. True when it did, so the window stays.
    fn ask_before_closing(&self) -> bool {
        {
            let mut s = self.state.borrow_mut();
            // (the crash box covers the question, and closing must always work from there)
            if s.running.is_none() || s.crash_showing {
                return false;
            }
            s.dialog = TargetDialog::Confirm {
                title: CLOSE_TITLE.into(),
                message: close_message(s.waiting.len()),
                label: CLOSE_CONFIRM.into(),
                action: ConfirmAction::Close,
            };
        }
        self.push_target();
        true
    }

    fn ask_reset(self: &Rc<Self>) {
        self.state.borrow_mut().dialog = TargetDialog::Confirm {
            title: RESET_TITLE.into(),
            message: RESET_MESSAGE.into(),
            label: RESET_CONFIRM.into(),
            action: ConfirmAction::ResetSettings,
        };
        self.push_target();
    }

    /// C# `ResetSettingsToDefaults`. Target Pals, their paths, presets, the editor, the
    /// loaded save, and recent saves stay.
    fn apply_reset(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            reset_all_settings(self.db, &mut s.remembered);
            let world = s.world.clone();
            s.tree = fresh_tree(
                world.as_ref().map(|w| &w.contents),
                s.remembered.world_folder.as_deref(),
                &s.remembered.filters,
            );
            s.pal_queries = [String::new(), String::new()];
            s.surgery_query.clear();
        }
        self.push_game_texts();
        self.push_filters();
        self.push_target();
        self.mark_settings();
        self.push();
    }

    /// Clearing the Pal or Reset All takes the paths off the screen. A running search goes
    /// on: only Cancel, or deleting its card, stops it.
    fn clear_shown(&self) {
        Self::show_session(&mut self.state.borrow_mut(), CardSession::default());
    }

    fn save_presets(&self) {
        let mut s = self.state.borrow_mut();
        let file = s.remembered.capture_presets(self.db);
        s.store.save_presets(&file);
    }

    /// The open picker's rows. The search field filters them; the closed box does not.
    fn push_picker(&self) {
        let s = self.state.borrow();
        let which = s.open_picker;
        let items = picker_rows(&s, &self.catalogs, self.db);
        drop(s);
        update_model(&self.picker_model, items);
        self.ui().global::<Target>().set_open_picker(which);
    }

    /// The presets window's list. Apart from `push_target`, because a new list makes the
    /// window build every row again: only when it opens, for a search, or after a change.
    fn push_presets(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let t = ui.global::<Target>();
        t.set_preset_query(s.preset_query.as_str().into());
        let presets = &s.remembered.presets;
        let shown = search_presets(self.db, presets, &s.preset_query);
        t.set_preset_count(
            match (shown.len(), presets.len()) {
                (_, 0) => "No presets yet.".to_owned(),
                (n, all) if n < all => format!("{n} of {all} presets. Click one to use it."),
                (1, _) => "1 preset. Click it to use it.".to_owned(),
                (n, _) => format!("{n} presets. Click one to use it."),
            }
            .into(),
        );
        let passives = |skills: &[PassiveIdx]| {
            let list: Vec<PresetPassive> = skills
                .iter()
                .map(|&skill| PresetPassive {
                    name: passive_name(self.db, skill).into(),
                    rank: self.db.passive(skill).rank,
                })
                .collect();
            ModelRc::new(VecModel::from(list))
        };
        let searching = !s.preset_query.trim().is_empty();
        let groups = &s.remembered.preset_groups;
        let found: Vec<(usize, &str)> = shown
            .iter()
            .map(|&i| (i, presets[i].name.as_str()))
            .collect();
        let rows = groups::rows(groups, &found, searching);
        let items = rows.into_iter().map(|row| match row {
            ListRow::Heading { group, count } => {
                let shown = group.map(|g| &groups[g]);
                PresetItem {
                    index: -1,
                    heading: true,
                    group: group_number(group),
                    name: shown.map_or("No group", |g| g.name.as_str()).into(),
                    collapsed: !searching && shown.is_some_and(|g| g.collapsed),
                    count: count as i32,
                    ..PresetItem::default()
                }
            }
            ListRow::Item { index, group } => {
                let p = &presets[index];
                PresetItem {
                    index: index as i32,
                    group: group_number(group),
                    name: p.name.as_str().into(),
                    summary: preset_summary(self.db, p).into(),
                    required: passives(&p.required),
                    optional: passives(&p.optional),
                    ..PresetItem::default()
                }
            }
        });
        let items: Vec<PresetItem> = items.collect();
        let names: Vec<SharedString> = groups.iter().map(|g| g.name.as_str().into()).collect();
        let missing = builtin_presets::missing(self.db, presets);
        t.set_can_add_builtin(!missing.presets.is_empty());
        t.set_can_clear_presets(!presets.is_empty() || !groups.is_empty());
        drop(s);
        update_model(&self.preset_model, items);
        update_model(&self.preset_group_model, names);
    }

    /// Why each chosen Target skill can't be used, shown on its closed box. Filters, the
    /// Solve tab, and surgery change this too, so [`Self::push`] calls it as well.
    fn push_slot_warnings(&self) {
        let s = self.state.borrow();
        let skills = skills_now(&s, &self.catalogs, self.db);
        let passive = |slot: &palcalc_app::target::Slot| {
            slot.selected.map_or_else(SharedString::new, |i| {
                slot_warning_text(skills.passive_warnings(self.catalogs.passives[i].skill))
            })
        };
        let attack = |slot: &palcalc_app::target::Slot| {
            slot.selected.map_or_else(SharedString::new, |i| {
                slot_warning_text(skills.attack_warnings(self.catalogs.attacks[i].skill))
            })
        };
        let required: Vec<SharedString> = s.target.required.iter().map(passive).collect();
        let optional: Vec<SharedString> = s.target.optional.iter().map(passive).collect();
        let attacks: Vec<SharedString> = s.target.attacks.iter().map(attack).collect();
        drop(s);
        let ui = self.ui();
        let t = ui.global::<Target>();
        t.set_required_warnings(ModelRc::new(VecModel::from(required)));
        t.set_optional_warnings(ModelRc::new(VecModel::from(optional)));
        t.set_attack_warnings(ModelRc::new(VecModel::from(attacks)));
    }

    fn push_target(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let t = ui.global::<Target>();
        let editor = &s.target;
        let v = target_view(editor, &self.catalogs);
        t.set_species_query(editor.species_query.as_str().into());
        t.set_gender_index(match editor.gender {
            Gender::Male => 1,
            Gender::Female => 2,
            _ => 0,
        });
        t.set_required_queries(ModelRc::new(VecModel::from(
            editor
                .required
                .iter()
                .map(|slot| SharedString::from(slot.query.as_str()))
                .collect::<Vec<_>>(),
        )));
        t.set_optional_queries(ModelRc::new(VecModel::from(
            editor
                .optional
                .iter()
                .map(|slot| SharedString::from(slot.query.as_str()))
                .collect::<Vec<_>>(),
        )));
        t.set_attack_queries(ModelRc::new(VecModel::from(
            editor
                .attacks
                .iter()
                .map(|slot| SharedString::from(slot.query.as_str()))
                .collect::<Vec<_>>(),
        )));
        t.set_min_hp(editor.min_hp.as_str().into());
        t.set_min_attack(editor.min_attack.as_str().into());
        t.set_min_defense(editor.min_defense.as_str().into());
        t.set_hp_ok(v.hp_ok);
        t.set_attack_ok(v.attack_ok);
        t.set_defense_ok(v.defense_ok);
        t.set_hp_hint(v.hp_hint.into());
        t.set_attack_hint(v.attack_hint.into());
        t.set_defense_hint(v.defense_hint.into());
        t.set_passive_message(editor.passive_message.as_str().into());
        t.set_attack_message(editor.attack_message.as_str().into());
        t.set_passive_help(PASSIVE_HELP.into());
        t.set_attack_help(ATTACK_HELP.into());
        t.set_skills_tab(s.skills_tab as i32);
        t.set_open_picker(s.open_picker);
        t.set_presets_open(s.presets_open);
        let chosen = Preset {
            name: String::new(),
            required: editor.required_passives(&self.catalogs),
            optional: editor.optional_passives(&self.catalogs),
        };
        t.set_can_save_preset(!chosen.required.is_empty() || !chosen.optional.is_empty());
        t.set_preset_current(format!("Chosen now: {}", preset_summary(self.db, &chosen)).into());
        t.set_readiness(v.readiness.into());
        t.set_summary(v.summary.into());
        t.set_validation(v.validation.into());
        t.set_details(v.details.into());

        let d = ui.global::<Dialog>();
        match &s.dialog {
            TargetDialog::None => {
                d.set_visible(false);
            }
            TargetDialog::Name {
                title,
                text,
                action,
            } => {
                let error = action.error(&s, text);
                d.set_visible(true);
                d.set_asking_name(true);
                d.set_title(title.as_str().into());
                d.set_name_text(text.as_str().into());
                d.set_name_error(if text.trim().is_empty() {
                    SharedString::new()
                } else {
                    error.clone().into()
                });
                d.set_can_save(error.is_empty());
            }
            TargetDialog::Confirm {
                title,
                message,
                label,
                action,
            } => {
                d.set_harmless(matches!(action, ConfirmAction::AddBuiltinPresets));
                d.set_visible(true);
                d.set_asking_name(false);
                d.set_title(title.as_str().into());
                d.set_message(message.as_str().into());
                d.set_confirm_label(label.as_str().into());
            }
        }
        drop(s);
        self.push_slot_warnings();
    }

    // --- Showing ---

    /// Puts the Game Settings boxes on screen where they differ (a box being typed in only
    /// changes when its number was put back in range).
    fn push_game_texts(&self) {
        let ui = self.ui();
        let ls = ui.global::<LoadSave>();
        let s = self.state.borrow();
        let texts = &s.remembered.game.texts;
        let set = |now: SharedString, wanted: &str, write: &dyn Fn(SharedString)| {
            if now.as_str() != wanted {
                write(wanted.into());
            }
        };
        set(ls.get_breeding_seconds(), &texts[0], &|t| {
            ls.set_breeding_seconds(t)
        });
        set(ls.get_incubation_minutes(), &texts[1], &|t| {
            ls.set_incubation_minutes(t)
        });
        set(ls.get_palbox_width(), &texts[2], &|t| {
            ls.set_palbox_width(t)
        });
        set(ls.get_palbox_height(), &texts[3], &|t| {
            ls.set_palbox_height(t)
        });
        ls.set_multiple_farms(s.remembered.game.multiple_breeding_farms);
        ls.set_game_message(game_settings_message(&s.remembered.game).into());
    }

    /// The Pal list as the search box filters it.
    fn push_rows(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let kept: Vec<PalRowItem> = filter_rows(&s.rows, &s.search)
            .into_iter()
            .map(|r| PalRowItem {
                species: r.species.as_str().into(),
                nickname: r.nickname.as_str().into(),
                gender: r.gender.into(),
                level: r.level.to_string().into(),
                passives: r.passives.as_str().into(),
                hp: r.hp.to_string().into(),
                attack: r.attack.to_string().into(),
                defense: r.defense.to_string().into(),
                owner: r.owner.as_str().into(),
                location: r.location.as_str().into(),
            })
            .collect();
        let ls = ui.global::<LoadSave>();
        ls.set_list_status(if s.world.is_some() {
            list_status(s.summary.pal_count, kept.len()).into()
        } else {
            SharedString::new()
        });
        ls.set_rows(ModelRc::new(VecModel::from(kept)));
    }

    /// The Filters tab.
    fn push_filters(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let f = ui.global::<Filters>();
        let world = s.world.as_ref().map(|w| &w.contents);
        let choices = &s.remembered.filters;

        let sources = source_pals(world, &s.tree, choices);
        let summary = filters_summary(world, sources.len());
        f.set_summary(summary.included.into());
        f.set_player_help(summary.player_help.into());

        update_model(&self.tree_model, tree_items(&s.tree));
        update_model(
            &self.container_model,
            container_items(world, &s.tree, choices),
        );

        for (i, wild) in [true, false].into_iter().enumerate() {
            let list = if wild {
                &choices.wild_pals
            } else {
                &choices.bred_pals
            };
            let query = &s.pal_queries[i];
            let options = allow_options(self.db, list, wild);
            let shown: Vec<PalCheckItem> = options
                .iter()
                .enumerate()
                .filter(|(_, o)| o.matches(query))
                .map(|(k, o)| PalCheckItem {
                    index: k as i32,
                    display: o.display.as_str().into(),
                    detail: o.detail.as_str().into(),
                    allowed: list[k].1,
                    portrait: portrait(&o.internal_name),
                })
                .collect();
            let allowed = list.iter().filter(|(_, on)| *on).count();
            let status = allow_status(wild, allowed, list.len(), shown.len());
            if wild {
                f.set_wild_status(status.into());
            } else {
                f.set_bred_status(status.into());
            }
            update_model(&self.pal_models[i], shown);
        }
    }

    // --- Solve ---

    /// The sentences for the boxes and the surgery list, from the current save and `target`
    /// (the one on screen, or another card's).
    /// Takes the fields it needs so a caller can already be borrowing `state`.
    fn solve_view(
        db: &GameData,
        catalogs: &Catalogs,
        s: &State,
        target: &TargetEditor,
    ) -> palcalc_app::solve::SolveView {
        let world = s.world.as_ref();
        let included = searched_pals(s, target, catalogs, db).len();
        let target = target_view(target, catalogs);
        let inputs = SolveInputs {
            has_save: world.is_some(),
            world_name: world.map(|w| w.world_name.as_str()).unwrap_or(""),
            pal_count: world.map(|w| w.contents.pals.len()).unwrap_or(0),
            included,
            target_summary: &target.summary,
            target_valid: target.is_valid,
            cores: solve::cores(),
        };
        solve::view(db, &s.remembered, &inputs, &s.surgery_query)
    }

    /// Every setting a search uses, as it is now. (The save can't change during a search,
    /// and the target is compared by its card.)
    fn settings_stamp(s: &State) -> SettingsStamp {
        let filters = &s.remembered.filters;
        SettingsStamp {
            solver: s.remembered.solver.clone(),
            surgery: s.remembered.surgery.clone(),
            game: s.remembered.game.clone(),
            containers: filters.containers.clone(),
            wild: filters.wild_pals.iter().map(|(_, on)| *on).collect(),
            bred: filters.bred_pals.iter().map(|(_, on)| *on).collect(),
            players: s
                .tree
                .iter()
                .flat_map(|g| g.players.iter().map(|p| p.checked))
                .collect(),
            custom_pals: s.custom_mark,
        }
    }

    fn box_edited(self: &Rc<Self>, which: i32, text: &str) {
        {
            let mut s = self.state.borrow_mut();
            let solver = &mut s.remembered.solver;
            match which {
                0 => solver.set_max_breeding_steps(text),
                1 => solver.set_max_wild_pals(text),
                2 => text.clone_into(&mut solver.max_solver_iterations),
                3 => text.clone_into(&mut solver.max_threads),
                4 => text.clone_into(&mut solver.max_effort_days),
                5 => text.clone_into(&mut solver.max_input_irrelevant_passives),
                6 => text.clone_into(&mut solver.max_bred_irrelevant_passives),
                _ => return,
            }
        }
        self.mark_settings();
        self.push();
    }

    fn cakes_toggled(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            let on = &mut s.remembered.solver.allow_special_cakes_for_passives;
            *on = !*on;
        }
        self.mark_settings();
        self.push();
    }

    fn avoid_philanthropist_toggled(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            let on = &mut s.remembered.solver.avoid_philanthropist;
            *on = !*on;
        }
        self.mark_settings();
        self.push();
    }

    fn reversers_toggled(self: &Rc<Self>) {
        self.flip_surgery(|surgery| surgery.use_gender_reversers = !surgery.use_gender_reversers);
    }

    fn skip_toggled(self: &Rc<Self>) {
        self.flip_surgery(|surgery| surgery.skip_surgery_search = !surgery.skip_surgery_search);
    }

    fn flip_surgery(self: &Rc<Self>, flip: impl FnOnce(&mut SurgeryChoices)) {
        {
            let mut s = self.state.borrow_mut();
            flip(&mut s.remembered.surgery);
        }
        self.mark_settings();
        self.push();
    }

    fn gold_edited(self: &Rc<Self>, text: &str) {
        {
            let mut s = self.state.borrow_mut();
            s.remembered.surgery.set_max_gold_cost(text);
        }
        self.mark_settings();
        self.push();
    }

    fn surgery_query_edited(self: &Rc<Self>, text: &str) {
        {
            let mut s = self.state.borrow_mut();
            text.clone_into(&mut s.surgery_query);
        }
        self.push_solve();
    }

    fn surgery_clicked(self: &Rc<Self>, index: i32) {
        {
            let mut s = self.state.borrow_mut();
            let Some(row) = usize::try_from(index)
                .ok()
                .and_then(|i| s.remembered.surgery.passives.get_mut(i))
            else {
                return;
            };
            row.1 = !row.1;
        }
        self.mark_settings();
        self.push();
    }

    fn surgery_bulk(self: &Rc<Self>, what: i32) {
        {
            let mut s = self.state.borrow_mut();
            surgery_bulk(self.db, &mut s.remembered.surgery, what);
        }
        self.mark_settings();
        self.push();
    }

    /// Stops the running search. A result it still sends is dropped.
    fn stop_search(&self, s: &mut State) {
        if let Some(search) = s.running.take() {
            search.control.store(2, Ordering::Relaxed);
        }
        self.solve_timer.stop();
    }

    /// Run, Add to Queue, or Update Queue: the target on screen goes to the end of the
    /// queue (or keeps its place there), and starts at once when nothing is running.
    fn run_solver(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            if !Self::solve_view(self.db, &self.catalogs, &s, &s.target).can_run {
                return;
            }
            // Run uses the live editor. Make sure that Pal has a card for the paths to land on.
            let State {
                target_pals,
                target,
                ..
            } = &mut *s;
            let Some(card) = target_pals.card_for_editor(self.db, target, &self.catalogs) else {
                return;
            };
            let search = self.capture_search(&s, &s.target, card);
            Self::add_to_queue(&mut s, search);
        }
        self.mark_targets();
        self.start_next();
        self.push();
    }

    /// Queue All: every Target Pal that can be searched for, with the settings as they are
    /// now. Ones already waiting keep their place.
    fn queue_all(self: &Rc<Self>) {
        let cards = self.state.borrow().target_pals.in_shown_order();
        self.queue_cards(&cards);
    }

    /// The same for one group.
    fn queue_group(self: &Rc<Self>, group: i32) {
        let cards = match usize::try_from(group) {
            Ok(group) => self.state.borrow().target_pals.cards_in(Some(group)),
            Err(_) => return,
        };
        self.queue_cards(&cards);
    }

    fn queue_cards(self: &Rc<Self>, cards: &[usize]) {
        {
            let mut s = self.state.borrow_mut();
            for &i in cards {
                let card = s.target_pals.cards[i].clone();
                let search = if s.target_pals.selected == Some(i) {
                    self.capture_search(&s, &s.target, card)
                } else {
                    let mut editor = TargetEditor::default();
                    apply_card(&mut editor, &self.catalogs, &card);
                    self.capture_search(&s, &editor, card)
                };
                Self::add_to_queue(&mut s, search);
            }
        }
        self.start_next();
        self.push();
    }

    /// The search for `target` with everything it needs from the screen. `None` when it
    /// isn't ready to run.
    fn capture_search(
        &self,
        s: &State,
        target: &TargetEditor,
        card: TargetPalCard,
    ) -> Option<QueuedSearch> {
        if !Self::solve_view(self.db, &self.catalogs, s, target).can_run {
            return None;
        }
        let limits = check_settings(&s.remembered, solve::cores()).ok()?;
        Some(QueuedSearch {
            card,
            target: search_target(target, &self.catalogs)?,
            settings: search_settings(&s.remembered, &limits),
            world: s.world.clone()?,
            pals: searched_pals(s, target, &self.catalogs, self.db),
            grids: grids(&s.remembered.game),
            stamp: Self::settings_stamp(s),
        })
    }

    fn add_to_queue(s: &mut State, search: Option<QueuedSearch>) {
        let Some(search) = search else {
            return;
        };
        if Self::is_queued(s, &search.card, &search.stamp) {
            return;
        }
        match s.waiting.iter_mut().find(|q| q.card.id == search.card.id) {
            Some(place) => *place = search,
            None => s.waiting.push_back(search),
        }
    }

    /// This very search is already waiting, or running with nothing waiting after it.
    fn is_queued(s: &State, card: &TargetPalCard, settings: &SettingsStamp) -> bool {
        match s.waiting.iter().find(|q| q.card.id == card.id) {
            Some(waiting) => waiting.card == *card && waiting.stamp == *settings,
            None => s
                .running
                .as_ref()
                .is_some_and(|r| r.card == *card && r.settings == *settings),
        }
    }

    fn queue_move(&self, index: i32, by: i32) {
        {
            let mut s = self.state.borrow_mut();
            let (Ok(from), Ok(to)) = (usize::try_from(index), usize::try_from(index + by)) else {
                return;
            };
            if from >= s.waiting.len() || to >= s.waiting.len() {
                return;
            }
            s.waiting.swap(from, to);
        }
        self.push();
    }

    fn queue_remove(&self, index: i32) {
        if let Ok(index) = usize::try_from(index) {
            self.state.borrow_mut().waiting.remove(index);
        }
        self.push();
    }

    fn queue_clear(&self) {
        self.state.borrow_mut().waiting.clear();
        self.push();
    }

    /// Starts the next waiting search, if none is running. One the solver refuses is noted
    /// on its card, and the one after it starts. True when there's something new to show;
    /// the caller does that.
    fn start_next(self: &Rc<Self>) -> bool {
        let mut changed = false;
        loop {
            let started = {
                let mut s = self.state.borrow_mut();
                if s.running.is_some() {
                    return changed;
                }
                let Some(next) = s.waiting.pop_front() else {
                    return changed;
                };
                let card = next.card.id.clone();
                let started = self.start_search(&mut s, next);
                if let Err(error) = &started {
                    Self::store_session(&mut s, card, CardSession::failed(error));
                }
                started
            };
            changed = true;
            if let Ok(started) = started {
                self.start_clock();
                self.launch(started);
                return true;
            }
        }
    }

    fn launch(self: &Rc<Self>, started: StartedSearch) {
        let StartedSearch {
            solver,
            prepared,
            pals,
            grids,
            game,
            run_id,
            control,
        } = started;
        let search = move |me: &Rc<Inner>| {
            me.spawn(
                move || {
                    let host = SearchHost { control, run_id };
                    // A crash in the solver ends this search, not the ones waiting.
                    catch_unwind(AssertUnwindSafe(|| solver.solve(&prepared, &host)))
                        .unwrap_or_else(|_| Err("The solver stopped unexpectedly.".into()))
                },
                |_| {},
                move |me, result| me.finish_search(run_id, result, pals, grids, game),
            );
        };
        if self.options.background == Background::InlineHoldSearch {
            *self.held_search.borrow_mut() = Some(Box::new(search));
        } else {
            search(self);
        }
    }

    /// Builds the solver's request and marks the search running.
    fn start_search(&self, s: &mut State, next: QueuedSearch) -> Result<StartedSearch, String> {
        let solver = self
            .solver
            .clone()
            .ok_or("The solver's game data didn't load.")?;
        let QueuedSearch {
            card,
            target,
            settings,
            world,
            pals,
            grids,
            stamp,
        } = next;
        let pals: Vec<_> = pals
            .iter()
            .map(|&i| world.contents.pals[i].clone())
            .collect();
        let sources = palcalc_app::source_pals(&pals);
        log::debug!(
            "Search starting for {} ({:?}): {} required and {} optional passives, {} attacks; {} source Pals; {} more waiting",
            self.db.pal(target.pal).name,
            target.gender,
            target.required_passives.len(),
            target.optional_passives.len(),
            target.required_attacks.len(),
            pals.len(),
            s.waiting.len()
        );
        let prepared = solver.request(
            self.db,
            &target,
            &settings,
            &sources,
            Duration::from_millis(150),
        )?;
        let game = settings.game_settings.clone();
        s.solve_run += 1;
        let run_id = s.solve_run;
        let control = Arc::new(AtomicI32::new(0));
        s.running = Some(RunningSearch {
            run_id,
            control: Arc::clone(&control),
            started: Instant::now(),
            paused: false,
            card,
            settings: stamp,
            progress: ProgressText {
                status: "Starting the search...".into(),
                step_detail: String::new(),
                show_step: false,
                overall: 0.0,
                step: 0.0,
                paused: None,
            },
            elapsed: format_elapsed(0),
        });
        s.stopped_note = "";
        // Its old paths leave the screen. Another open card stays as it is.
        if Self::search_is_on_screen(s) {
            Self::show_session(s, CardSession::default());
        }
        Ok(StartedSearch {
            solver,
            prepared,
            pals,
            grids,
            game,
            run_id,
            control,
        })
    }

    fn start_clock(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.solve_timer
            .start(TimerMode::Repeated, Duration::from_millis(500), move || {
                if let Some(me) = weak.upgrade() {
                    me.tick_clock();
                }
            });
    }

    fn tick_clock(&self) {
        {
            let mut s = self.state.borrow_mut();
            let Some(search) = &mut s.running else {
                return;
            };
            let text = format_elapsed(search.started.elapsed().as_secs());
            if search.elapsed == text {
                return;
            }
            search.elapsed = text;
        }
        self.push_solve();
    }

    fn apply_status(self: &Rc<Self>, run_id: u64, status: Status) {
        let me = self.clone();
        self.guard(move || me.show_status(run_id, status));
    }

    fn show_status(&self, run_id: u64, status: Status) {
        {
            let mut s = self.state.borrow_mut();
            let Some(search) = s.running.as_mut().filter(|r| r.run_id == run_id) else {
                return;
            };
            let Some(text) = progress_text(&status, search.paused) else {
                return;
            };
            if let Some(paused) = text.paused {
                search.paused = paused;
            }
            search.progress = text;
            search.elapsed = format_elapsed(search.started.elapsed().as_secs());
        }
        // Only the progress changed, so nothing being edited meanwhile is drawn again.
        self.push_solve();
    }

    fn pause_solver(self: &Rc<Self>) {
        self.pause_or_resume(true);
    }

    fn resume_solver(self: &Rc<Self>) {
        self.pause_or_resume(false);
    }

    fn pause_or_resume(&self, pause: bool) {
        {
            let mut s = self.state.borrow_mut();
            let Some(search) = s.running.as_mut().filter(|r| r.paused != pause) else {
                return;
            };
            // Already canceled, and only waiting for the search to notice.
            if search.control.load(Ordering::Relaxed) == 2 {
                return;
            }
            search.control.store(i32::from(pause), Ordering::Relaxed);
            search.paused = pause;
            search.progress.status = if pause {
                "Paused. Resume to keep searching, or cancel to stop."
            } else {
                "Searching again..."
            }
            .into();
        }
        self.push();
    }

    fn cancel_solver(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            let Some(search) = &mut s.running else {
                return;
            };
            // Cancel is noticed even while paused, so this doesn't have to resume first.
            search.control.store(2, Ordering::Relaxed);
            search.progress.status = "Canceling the search...".into();
            search.progress.step_detail.clear();
            search.progress.show_step = false;
        }
        self.push();
    }

    fn finish_search(
        self: &Rc<Self>,
        run_id: u64,
        result: Result<palcalc_solver::native::Solution, String>,
        pals: Vec<palcalc_savegame::PalInstance>,
        grids: palcalc_app::Grids,
        game: GameSettings,
    ) {
        let (glow, scroll_to_steps);
        {
            let mut s = self.state.borrow_mut();
            let Some(search) = s.running.take_if(|r| r.run_id == run_id) else {
                return;
            };
            let elapsed = format_elapsed(search.started.elapsed().as_secs());
            match &result {
                Ok(solution) => log::debug!(
                    "Search {} after {elapsed}: {} paths",
                    if solution.is_canceled {
                        "canceled"
                    } else {
                        "finished"
                    },
                    solution.paths.len()
                ),
                Err(error) => log::debug!("Search failed after {elapsed}: {error}"),
            }
            let mut session = CardSession {
                elapsed,
                overall: search.progress.overall,
                ..CardSession::default()
            };
            match result {
                Ok(solution) if solution.is_canceled => {
                    session.outcome = CANCELED_OUTCOME.into();
                    session.ended = Ended::Canceled;
                    session.status = "Canceled.".into();
                }
                Ok(solution) if solution.paths.is_empty() => {
                    session.outcome = EMPTY_OUTCOME.into();
                    session.ended = Ended::NoPath;
                    session.status = "Finished with no path.".into();
                    session.overall = 100.0;
                }
                Ok(solution) => {
                    let ctx = palcalc_app::Context {
                        db: self.db,
                        pals: &pals,
                        grids: &grids,
                    };
                    let mut rows = results::rows(&solution, &ctx);
                    let total = rows.len();
                    rows.truncate(MAX_SHOWN_PATHS);
                    session.outcome = found_outcome(total, rows.len());
                    session.status = "Finished.".into();
                    session.overall = 100.0;
                    session.rows = rows;
                    session.solution = Some(solution);
                    session.pals = pals;
                    session.grids = grids;
                    session.game = Some(game);
                    session.custom_pals = search.settings.custom_pals;
                }
                Err(error) => {
                    session = CardSession {
                        elapsed: session.elapsed,
                        overall: session.overall,
                        ..CardSession::failed(&error)
                    };
                }
            }
            // The results belong to the card that started the search.
            let owner = search.card.id.clone();
            let card = s.target_pals.cards.iter().find(|c| c.id == owner);
            if !session.rows.is_empty() && card != Some(&search.card) {
                session.outcome = format!("{} {EDITED_TARGET_NOTE}", session.outcome);
            }
            scroll_to_steps = Self::is_open(&s, &owner) && !session.rows.is_empty();
            Self::store_card_paths(&mut s, &owner, &session);
            Self::store_session(&mut s, owner, session);
            if scroll_to_steps {
                s.scroll_steps += 1;
                // Asked again after push, once the path list is on the page.
                s.scroll_run += 1;
            }
            // Only the finished search's own results are highlighted, not another card's.
            glow = scroll_to_steps && !Self::owned_hint_shown(&s).is_empty();
        }
        self.solve_timer.stop();
        self.push();
        if glow {
            self.start_glow();
        }
        if scroll_to_steps {
            // The steps section is new. Scrolling now still sees the page without it.
            self.scroll_solve_after_layout();
        }
        if self.start_next() {
            self.push();
        }
    }

    /// The owned-Pal note for the results on screen. Worked out from them each time, so
    /// it's also right for another card's results and for ones saved last time.
    fn owned_hint_shown(s: &State) -> &'static str {
        // (the first row, as listed, not the solver's order)
        let first_is_owned = s
            .shown
            .rows
            .first()
            .zip(s.shown.solution.as_ref())
            .is_some_and(|(row, solution)| {
                matches!(
                    solution.steps[row.root].kind,
                    StepKind::Owned(_) | StepKind::CompositeOwned { .. }
                )
            });
        owned_hint(s.shown.rows.len(), first_is_owned)
    }

    /// Fades a border around the results in and out twice. Each tick starts one fade;
    /// `GlowBorder` animates it. The first waits a tick, so the results are drawn by then.
    fn start_glow(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let mut ticks = 0;
        self.glow_timer
            .start(TimerMode::Repeated, GLOW_FADE, move || {
                let Some(me) = weak.upgrade() else {
                    return;
                };
                ticks += 1;
                me.ui().global::<Solve>().set_glow(ticks % 2 == 1);
                if ticks >= 4 {
                    me.glow_timer.stop();
                }
            });
    }

    fn stop_glow(&self) {
        self.glow_timer.stop();
        self.ui().global::<Solve>().set_glow(false);
    }

    /// A finished search adds the steps section. `ensure-visible` before that section is
    /// laid out does nothing, so the scroll waits until the next frame.
    fn scroll_solve_after_layout(&self) {
        let ui = self.ui.clone();
        Timer::single_shot(Duration::from_millis(32), move || {
            if let Some(ui) = ui.upgrade() {
                ui.invoke_scroll_solve();
            }
        });
    }

    fn path_picked(&self, index: i32) {
        let mut s = self.state.borrow_mut();
        if usize::try_from(index)
            .ok()
            .is_some_and(|i| i < s.shown.rows.len())
        {
            s.shown.selected = index;
        }
        // A different path is a new diagram, so Fit runs again.
        s.tree_stamp = None;
        s.tree_needs_fit = true;
        s.tree_user_adjusted = false;
        Self::remember_visible_session(&mut s);
        let selected = s.shown.selected;
        let card = s.target_pals.selected_card().map(|c| c.id.clone());
        if let Some(saved) = card.and_then(|id| s.paths.cards.get_mut(&id)) {
            saved.selected = selected;
            s.paths_dirty = true;
        }
        drop(s);
        self.push_solve();
        self.push();
    }

    /// The Solve tab. Doesn't call [`Self::push`]: `push` calls this.
    fn push_solve(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let shown = Self::solve_view(self.db, &self.catalogs, &s, &s.target);
        let g = ui.global::<Solve>();
        g.set_save_summary(shown.save_summary.as_str().into());
        g.set_target_summary(shown.target_summary.as_str().into());
        g.set_readiness(shown.readiness.as_str().into());
        g.set_settings_help(shown.settings_help.as_str().into());
        g.set_settings_valid(shown.settings_valid);
        g.set_time_assumption(shown.time_assumption.as_str().into());
        let now = Self::settings_stamp(&s);
        let open = s.target_pals.selected_card();
        let queued = open.is_some_and(|card| Self::is_queued(&s, card, &now));
        let waiting = open.and_then(|card| s.waiting.iter().find(|q| q.card.id == card.id));
        // The target on screen isn't the one being searched for.
        let another = s.running.is_some() && !Self::search_is_on_screen(&s);
        let note = if waiting.is_some() {
            if queued { "" } else { QUEUED_NOTE }
        } else {
            match &s.running {
                Some(r) if r.settings != now || (!another && open != Some(&r.card)) => RUNNING_NOTE,
                _ => "",
            }
        };
        g.set_has_running_note(!note.is_empty());
        g.set_running_note(note.into());
        g.set_can_run(shown.can_run && !queued);
        g.set_is_waiting(waiting.is_some());
        g.set_waiting_note(waiting_note(s.waiting.len()).into());
        let paused = s.running.as_ref().is_some_and(|r| r.paused);
        g.set_show_run(s.running.is_none());
        g.set_show_pause(s.running.is_some() && !paused);
        g.set_show_resume(paused);
        g.set_show_cancel(s.running.is_some());
        if let Some(search) = &s.running {
            let progress = &search.progress;
            g.set_show_progress(true);
            g.set_status(
                if another {
                    format!(
                        "{}: {}",
                        species_name(self.db, &search.card),
                        progress.status
                    )
                } else {
                    progress.status.clone()
                }
                .into(),
            );
            g.set_step_detail(progress.step_detail.as_str().into());
            g.set_show_step(progress.show_step);
            g.set_overall(progress.overall);
            g.set_step_progress(progress.step);
            g.set_elapsed(search.elapsed.as_str().into());
        } else {
            let stopped = !s.stopped_note.is_empty();
            let (status, elapsed) = if stopped {
                (s.stopped_note, "")
            } else {
                (s.shown.status.as_str(), s.shown.elapsed.as_str())
            };
            g.set_show_progress(stopped || !elapsed.is_empty());
            g.set_status(status.into());
            g.set_step_detail("".into());
            g.set_show_step(false);
            g.set_overall(s.shown.overall);
            g.set_step_progress(0.0);
            g.set_elapsed(elapsed.into());
        }
        g.set_has_outcome(!s.shown.outcome.is_empty());
        g.set_outcome_is_error(s.shown.ended == Ended::Error);
        let no_path = s.shown.ended == Ended::NoPath;
        g.set_no_path(no_path);
        // The card in place of the tree says it too, and what to try.
        let (title, message) = if no_path {
            (Ended::NoPath.label(), EMPTY_OUTCOME)
        } else {
            (EMPTY_TITLE, EMPTY_MESSAGE)
        };
        let dashboard = ui.global::<Dashboard>();
        dashboard.set_empty_title(title.into());
        dashboard.set_empty_message(message.into());
        g.set_outcome(s.shown.outcome.as_str().into());
        let hint = Self::owned_hint_shown(&s);
        g.set_owned_hint(hint.into());
        if hint.is_empty() {
            // New search, or another card: nothing to point at any more.
            self.stop_glow();
        }
        g.set_has_paths(!s.shown.rows.is_empty());
        g.set_selected(s.shown.selected);
        let path_text = s
            .shown
            .selected
            .try_into()
            .ok()
            .and_then(|i: usize| s.shown.rows.get(i))
            .map(|row| row.path_text.as_str())
            .unwrap_or(SELECT_A_PATH);
        g.set_path_text(path_text.into());
        let solver = &s.remembered.solver;
        g.set_breeding(solver.max_breeding_steps.as_str().into());
        g.set_wild(solver.max_wild_pals.as_str().into());
        g.set_solver_steps(solver.max_solver_iterations.as_str().into());
        g.set_threads(solver.max_threads.as_str().into());
        g.set_days(solver.max_effort_days.as_str().into());
        g.set_input_passives(solver.max_input_irrelevant_passives.as_str().into());
        g.set_bred_passives(solver.max_bred_irrelevant_passives.as_str().into());
        g.set_cakes(solver.allow_special_cakes_for_passives);
        g.set_avoid_philanthropist(solver.avoid_philanthropist);
        g.set_reversers(s.remembered.surgery.use_gender_reversers);
        g.set_skip_surgery(s.remembered.surgery.skip_surgery_search);
        g.set_gold(s.remembered.surgery.max_gold_cost_text.as_str().into());
        g.set_surgery_help(shown.surgery_help.as_str().into());
        g.set_surgery_query(s.surgery_query.as_str().into());
        g.set_surgery_status(shown.surgery_status.as_str().into());
        g.set_scroll_run(s.scroll_run);
        g.set_scroll_steps(s.scroll_steps);
        let surgery: Vec<SurgeryItem> = shown
            .surgery_rows
            .iter()
            .map(|row| SurgeryItem {
                index: row.index as i32,
                name: row.name.as_str().into(),
                detail: row.detail.as_str().into(),
                allowed: row.allowed,
            })
            .collect();
        let paths: Vec<PathItem> = s
            .shown
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| PathItem {
                index: i as i32,
                title: row.title_line.as_str().into(),
                effort: row.effort_label.as_str().into(),
                meta: row.meta_line().into(),
                passives: row.passives_line().into(),
                ivs: row.ivs_line().into(),
            })
            .collect();
        drop(s);
        update_model(&self.surgery_model, surgery);
        update_model(&self.path_model, paths);
    }

    /// Everything else on screen.
    fn push(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let r = &s.remembered;
        let ls = ui.global::<LoadSave>();

        let (choices, selected) = blank_saves::choices(&s);
        let items: Vec<SaveChoiceItem> = choices
            .iter()
            .map(|c| SaveChoiceItem {
                label: c.label.as_str().into(),
                detail: c.detail().into(),
            })
            .collect();
        if !same_items(&ls.get_choices(), &items) {
            ls.set_choices(ModelRc::new(VecModel::from(items)));
        }
        ls.set_selected_choice(selected.map_or(-1, |i| i as i32));
        // A search needs its save until it ends. Everything else can be edited meanwhile.
        let can_change_save = !s.loading && s.running.is_none();
        ls.set_can_edit_path(can_change_save);
        ls.set_can_browse(can_change_save);
        ls.set_can_load(can_change_save && !is_blank(&r.save_path));
        let has_save = s.world.is_some();
        let showing = is_showing_selected_save(
            has_save,
            &r.save_path,
            &s.loaded_path,
            &s.summary.world_folder,
            &self.options.home,
        );
        let (label, tip) = load_button(showing);
        ls.set_load_label(label.into());
        ls.set_load_tip(tip.into());
        ls.set_settings_notice(s.store.notice().into());

        ls.set_loading(s.loading);
        ls.set_error(s.error.as_str().into());
        ls.set_has_save(has_save);
        let sm = &s.summary;
        ls.set_world_name(sm.world_name.as_str().into());
        ls.set_detail_line(sm.detail_line.as_str().into());
        ls.set_counts_line(sm.counts_line.as_str().into());
        ls.set_players_line(sm.players_line.as_str().into());
        ls.set_guilds_line(sm.guilds_line.as_str().into());
        ls.set_global_palbox(sm.global_palbox.into());
        let files: Vec<PlayerFilesItem> = sm
            .player_files
            .iter()
            .map(|f| PlayerFilesItem {
                name: f.name.as_str().into(),
                player_file: f.player_file.into(),
                dps_file: f.dps_file.into(),
            })
            .collect();
        // (push runs on every change; only rebuild the list when it differs)
        if !ls.get_player_files().iter().eq(files.iter().cloned()) {
            ls.set_player_files(ModelRc::new(VecModel::from(files)));
        }
        ls.set_missing_files(sm.missing_files.as_str().into());
        ls.set_world_folder(sm.world_folder.as_str().into());
        ls.set_modified_line(sm.modified_line.as_str().into());
        ls.set_can_filter(has_save && !s.loading);
        let blank = s.world.as_deref().is_some_and(blank_saves::is_blank);
        ls.set_blank(blank);
        if blank {
            let pals = s.world.as_ref().map_or(0, |w| w.contents.pals.len());
            ls.set_counts_line(blank_saves::counts_line(pals).into());
        }
        ls.set_can_export(has_save && !blank && !s.loading);
        ls.set_exporting(s.save_exporting);
        ls.set_export_note(s.export_note.as_str().into());
        ls.set_export_failed(s.export_failed);

        let nav = ui.global::<Nav>();
        let buttons = navigation::buttons(&nav_state(&s, &self.catalogs, self.db));
        nav.set_show_other_tabs(s.show_other_tabs);
        nav.set_current_tab(s.tab as i32);
        nav.set_show_next(buttons.show_next);
        nav.set_next_ready(buttons.next_ready);
        nav.set_next_label(buttons.next_label.into());
        nav.set_show_reset(buttons.show_reset);

        ui.global::<Crash>().set_visible(s.crash_showing);
        let help = ui.global::<HelpMenu>();
        help.set_debug_logging(log_file::debug_logging());
        help.set_exporting(s.crash_log_exporting);
        help.set_notice(s.crash_log_notice.as_str().into());
        help.set_notice_failed(s.crash_log_failed);
        ui.global::<Tools>().set_can_open(has_save && !s.loading);
        drop(s);
        self.push_slot_warnings();
        self.push_about();
        self.push_solve();
        self.push_dashboard();
    }

    /// What a card in the list says about its search (running, waiting, or ended without
    /// paths), and whether it found no path.
    fn card_search(s: &State, card: &TargetPalCard) -> (String, bool) {
        if let Some(search) = s.running.as_ref().filter(|r| r.card.id == card.id) {
            return (edited_since(SEARCHING, search.card != *card), false);
        }
        if let Some(waiting) = s.waiting.iter().find(|q| q.card.id == card.id) {
            return (edited_since(WAITING_CARD, waiting.card != *card), false);
        }
        let ended = if Self::is_open(s, &card.id) {
            s.shown.ended
        } else {
            s.sessions
                .get(&card.id)
                .map_or(Ended::Fine, |session| session.ended)
        };
        (ended.label().into(), ended == Ended::NoPath)
    }

    /// The Breeding Dashboard workspace. Doesn't call [`Self::push`].
    fn push_dashboard(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let d = ui.global::<Dashboard>();
        d.set_save_label(s.summary.save_panel_label.as_str().into());
        d.set_start_here(s.remembered.start_on_dashboard);
        d.set_save_open(!s.remembered.save_collapsed);
        d.set_results_header(format_results_header(s.shown.rows.len()).into());
        drop(s);
        self.refresh_tree();
        if self.state.borrow().tree_needs_fit && !self.state.borrow().tree_layout.nodes.is_empty() {
            self.fit_tree_after_layout();
        }
        let s = self.state.borrow();
        let has_path = !s.tree_layout.nodes.is_empty();
        d.set_has_path(has_path);
        let cards: Vec<TargetCardItem> = s
            .target_pals
            .rows()
            .into_iter()
            .map(|row| {
                let (i, group) = match row {
                    ListRow::Item { index, group } => (index, group),
                    ListRow::Heading { group, count } => {
                        let shown = group.map(|g| &s.target_pals.groups[g]);
                        return TargetCardItem {
                            index: -1,
                            heading: true,
                            group: group_number(group),
                            species: shown.map_or("No group", |g| g.name.as_str()).into(),
                            collapsed: shown.is_some_and(|g| g.collapsed),
                            count: count as i32,
                            ..TargetCardItem::default()
                        };
                    }
                };
                let card = &s.target_pals.cards[i];
                let view = card_view(self.db, card, s.target_pals.selected == Some(i));
                let image = portrait(&card.species_internal);
                let (search, no_path) = Self::card_search(&s, card);
                TargetCardItem {
                    index: i as i32,
                    group: group_number(group),
                    species: view.species_name.into(),
                    passives: view.passives_summary.into(),
                    initials: view.initials.into(),
                    has_portrait: card.pal.is_some(),
                    portrait: image,
                    selected: view.selected,
                    no_path,
                    search: search.into(),
                    ..TargetCardItem::default()
                }
            })
            .collect();
        let groups: Vec<SharedString> = s
            .target_pals
            .groups
            .iter()
            .map(|g| g.name.as_str().into())
            .collect();
        d.set_queue_running(
            s.running
                .as_ref()
                .map(|r| species_name(self.db, &r.card))
                .unwrap_or_default()
                .into(),
        );
        // Whether each one is ready is only checked when it's pressed.
        d.set_can_queue_all(
            s.world.is_some()
                && s.target_pals.cards.iter().any(|c| c.pal.is_some())
                && check_settings(&s.remembered, solve::cores()).is_ok(),
        );
        let queue: Vec<SharedString> = s
            .waiting
            .iter()
            .map(|q| species_name(self.db, &q.card).into())
            .collect();
        let result_items: Vec<ResultTableItem> = s
            .shown
            .rows
            .iter()
            .enumerate()
            .map(|(i, row)| ResultTableItem {
                index: i as i32,
                effort: row.effort_clock.as_str().into(),
                steps: row.steps_count.as_str().into(),
                cakes: row.cakes_count.as_str().into(),
                passives: row.passives_label.as_str().into(),
                locations: row.input_locations.as_str().into(),
            })
            .collect();
        let passives_differ = results::passives_differ(&s.shown.rows);
        drop(s);
        self.ui()
            .global::<Dashboard>()
            .set_show_passives(passives_differ);
        update_model(&self.card_model, cards);
        update_model(&self.group_model, groups);
        update_model(&self.queue_model, queue);
        update_model(&self.result_model, result_items);
    }

    /// Lays out the selected path when the path or the highlight inputs changed, then
    /// fits or clamps the view and copies it onto the canvas.
    fn refresh_tree(&self) {
        {
            let mut s = self.state.borrow_mut();
            let stamp = Self::tree_stamp(&self.catalogs, &s);
            if stamp != s.tree_stamp {
                s.tree_layout = Self::build_tree(self.db, &self.catalogs, &s);
                s.tree_stamp = stamp;
                s.tree_needs_fit = true;
                s.tree_user_adjusted = false;
                // A new path starts with every step unmarked.
                s.tree_checked.clear();
                s.tree_press = None;
                s.tree_tip.clear();
                s.tree_over_check = false;
                s.tree_over_link = false;
            }
            Self::apply_tree_view(&mut s);
        }
        self.push_tree();
    }

    fn tree_stamp(catalogs: &Catalogs, s: &State) -> Option<TreeStamp> {
        let row = usize::try_from(s.shown.selected)
            .ok()
            .and_then(|i| s.shown.rows.get(i))?;
        s.shown.solution.as_ref()?;
        Some(TreeStamp {
            root: row.root,
            required: s.target.required_passives(catalogs),
            optional: s.target.optional_passives(catalogs),
            attacks: s.target.selected_attacks(catalogs),
            grids: grids(&s.remembered.game),
        })
    }

    fn build_tree(db: &'static GameData, catalogs: &Catalogs, s: &State) -> TreeLayout {
        let Some(solution) = s.shown.solution.as_ref() else {
            return TreeLayout::default();
        };
        let Some(row) = usize::try_from(s.shown.selected)
            .ok()
            .and_then(|i| s.shown.rows.get(i))
        else {
            return TreeLayout::default();
        };
        if row.root >= solution.steps.len() {
            return TreeLayout::default();
        }
        let live_grids = grids(&s.remembered.game);
        let ctx = palcalc_app::Context {
            db,
            pals: &s.shown.pals,
            grids: &live_grids,
        };
        let required = s.target.required_passives(catalogs);
        let optional = s.target.optional_passives(catalogs);
        let attacks = s.target.selected_attacks(catalogs);
        let owners = owner_names(s.world.as_deref());
        tree::layout(&TreeInput {
            solution,
            root: row.root,
            ctx: &ctx,
            required_passives: &required,
            optional_passives: &optional,
            required_attacks: &attacks,
            owner_names: &owners,
        })
    }

    /// Fit waits for a real pane. After the user pans or zooms, a resize only clamps.
    fn apply_tree_view(s: &mut State) {
        if s.tree_layout.nodes.is_empty() {
            s.tree_view = ViewState::IDENTITY;
            s.tree_needs_fit = true;
            s.tree_user_adjusted = false;
            return;
        }
        if s.tree_viewport_w <= 1.0 || s.tree_viewport_h <= 1.0 {
            s.tree_needs_fit = true;
            return;
        }
        if s.tree_needs_fit || !s.tree_user_adjusted {
            s.tree_view = ViewState::fit(
                s.tree_layout.width,
                s.tree_layout.height,
                s.tree_viewport_w,
                s.tree_viewport_h,
            );
            s.tree_needs_fit = false;
        } else {
            s.tree_view = s.tree_view.clamp_to(
                s.tree_layout.width,
                s.tree_layout.height,
                s.tree_viewport_w,
                s.tree_viewport_h,
            );
        }
    }

    fn push_tree(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let d = ui.global::<Dashboard>();
        let (pad_x, pad_y) = tree::pad(
            s.tree_layout.width,
            s.tree_layout.height,
            s.tree_viewport_w,
            s.tree_viewport_h,
            s.tree_view.zoom,
        );
        d.set_tree_width(s.tree_layout.width as f32);
        d.set_tree_height(s.tree_layout.height as f32);
        d.set_tree_zoom(s.tree_view.zoom as f32);
        d.set_tree_scroll_x(s.tree_view.scroll_x as f32);
        d.set_tree_scroll_y(s.tree_view.scroll_y as f32);
        d.set_tree_pad_x(pad_x as f32);
        d.set_tree_pad_y(pad_y as f32);
        d.set_tree_zoom_label(tree::zoom_label(s.tree_view.zoom).into());
        let edges = tree::edge_commands(&s.tree_layout.edges);
        let arrows = tree::arrow_commands(&s.tree_layout.edges);
        d.set_tree_edges(
            if edges.is_empty() {
                "M 0 0"
            } else {
                edges.as_str()
            }
            .into(),
        );
        d.set_tree_arrows(
            if arrows.is_empty() {
                "M 0 0"
            } else {
                arrows.as_str()
            }
            .into(),
        );
        let complete = tree::complete_ids(&s.tree_layout, &s.tree_checked);
        let cards: Vec<TreeCardItem> = s
            .tree_layout
            .nodes
            .iter()
            .map(|node| {
                let mut item = tree_card_item(node);
                item.checked = s.tree_checked.contains(&node.id);
                item.complete = complete.contains(&node.id);
                item
            })
            .collect();
        d.set_tree_tip(s.tree_tip.as_str().into());
        d.set_tree_tip_x(s.tree_tip_x);
        d.set_tree_tip_y(s.tree_tip_y);
        d.set_tree_over_check(s.tree_over_check);
        d.set_tree_over_link(s.tree_over_link);
        drop(s);
        update_model(&self.tree_card_model, cards);
    }

    fn tree_point(&self, x: f32, y: f32) -> (f64, f64) {
        let s = self.state.borrow();
        let (pad_x, pad_y) = tree::pad(
            s.tree_layout.width,
            s.tree_layout.height,
            s.tree_viewport_w,
            s.tree_viewport_h,
            s.tree_view.zoom,
        );
        let zoom = s.tree_view.zoom.max(0.01);
        (
            (f64::from(x) - (pad_x - s.tree_view.scroll_x)) / zoom,
            (f64::from(y) - (pad_y - s.tree_view.scroll_y)) / zoom,
        )
    }

    /// The completion circle, time or pin under a tree point.
    fn tree_hit(&self, x: f32, y: f32) -> Option<TreePress> {
        let (tx, ty) = self.tree_point(x, y);
        let layout = &self.state.borrow().tree_layout;
        tree::hit_check(layout, tx, ty)
            .map(TreePress::Check)
            .or_else(|| tree::hit_time(layout, tx, ty).map(|node| TreePress::Time(node.step)))
            .or_else(|| tree::hit_pin(layout, tx, ty).map(|node| TreePress::Pin(node.step)))
    }

    fn tree_press(&self, x: f32, y: f32) -> bool {
        let hit = self.tree_hit(x, y);
        self.state.borrow_mut().tree_press = hit;
        hit.is_some()
    }

    fn tree_release(self: &Rc<Self>, x: f32, y: f32) {
        let pressed = self.state.borrow_mut().tree_press.take();
        if pressed != self.tree_hit(x, y) {
            return;
        }
        match pressed {
            None => {}
            Some(TreePress::Check(id)) => {
                {
                    let mut s = self.state.borrow_mut();
                    if !s.tree_checked.remove(&id) {
                        s.tree_checked.insert(id);
                    }
                }
                self.push_tree();
            }
            Some(TreePress::Time(step)) => self.open_step_time(step),
            Some(TreePress::Pin(step)) => self.open_card_places(step),
        }
    }

    /// Shows where a card's time comes from.
    fn open_step_time(&self, step: usize) {
        {
            let mut s = self.state.borrow_mut();
            let (Some(solver), Some(solution)) = (&self.solver, &s.shown.solution) else {
                return;
            };
            let view = step_time::view(self.db, solver, s.shown.game.as_ref(), solution, step);
            s.step_time = Some(view);
        }
        self.push_step_time();
    }

    fn close_step_time(&self) {
        self.state.borrow_mut().step_time = None;
        self.push_step_time();
    }

    fn push_step_time(&self) {
        let ui = self.ui();
        let g = ui.global::<StepTime>();
        let s = self.state.borrow();
        g.set_visible(s.step_time.is_some());
        let Some(view) = &s.step_time else {
            return;
        };
        g.set_title(view.title.as_str().into());
        g.set_message(view.message.as_str().into());
        let rows = view.rows.iter().map(|row| StepTimeRow {
            label: row.label.as_str().into(),
            value: row.value.as_str().into(),
            note: row.note.as_str().into(),
            total: row.total,
        });
        g.set_rows(ModelRc::new(VecModel::from_iter(rows)));
    }

    /// Shows where an owned card's Pal is, or both Pals of a pair.
    fn open_card_places(self: &Rc<Self>, step: usize) {
        let pals = {
            let s = self.state.borrow();
            let Some(solution) = &s.shown.solution else {
                return;
            };
            let Some(node) = s.tree_layout.nodes.iter().find(|n| n.step == step) else {
                return;
            };
            let grids = grids(&s.remembered.game);
            let world = s.world.as_ref().map(|w| &w.contents);
            let place = |source: usize, title: &str, symbol: &str, owner: &str| {
                let pal = s.shown.pals.get(source)?;
                Some(PalPlace::new(
                    format!("{title} {symbol}").trim_end().to_owned(),
                    owner.to_owned(),
                    &pal.location,
                    &grids,
                    world,
                ))
            };
            let title = node.title_text.as_str();
            match solution.steps.get(step).map(|s| &s.kind) {
                Some(StepKind::Owned(owned)) => {
                    let symbol = &node.gender_symbol;
                    Vec::from_iter(place(owned.source, title, symbol, &node.owner_text))
                }
                Some(StepKind::CompositeOwned { male, female }) => [male, female]
                    .iter()
                    .zip(&node.pair)
                    .filter_map(|(pal, side)| {
                        place(pal.source, title, &side.gender_symbol, &side.owner_text)
                    })
                    .collect(),
                _ => Vec::new(),
            }
        };
        self.open_places(pals);
    }

    /// Shows where a Pal on one of the Tools' cards is.
    fn open_tool_place(self: &Rc<Self>, pal: i32) {
        let place = usize::try_from(pal).ok().and_then(|pal| {
            let s = self.state.borrow();
            s.tool.as_ref()?.prepared.as_ref()?.place(pal)
        });
        self.open_places(Vec::from_iter(place));
    }

    /// Opens the Pal Location window, and reads the map if one of these is at a base.
    fn open_places(self: &Rc<Self>, pals: Vec<PalPlace>) {
        if pals.is_empty() {
            return;
        }
        let pins = map::pins(&pals);
        let has_map = !pins.is_empty();
        let run = {
            let mut s = self.state.borrow_mut();
            s.places = Some(PlacesWindow {
                pals,
                map: has_map.then(|| MapView::new(pins)),
                pictures: None,
            });
            s.places_run += 1;
            s.places_run
        };
        self.push_places();
        if !has_map {
            return;
        }
        self.spawn(
            map_picture::read,
            |_| {},
            move |me, pixels| {
                {
                    let mut s = me.state.borrow_mut();
                    if s.places_run != run {
                        return;
                    }
                    if let Some(window) = &mut s.places {
                        window.pictures = Some(pixels.into_pictures());
                    }
                }
                me.push_map();
            },
        );
    }

    fn close_places(&self) {
        {
            let mut s = self.state.borrow_mut();
            s.places = None;
            s.places_run += 1;
        }
        self.push_places();
    }

    fn move_map(&self, change: impl FnOnce(&mut MapView)) {
        if let Some(map) = self
            .state
            .borrow_mut()
            .places
            .as_mut()
            .and_then(|w| w.map.as_mut())
        {
            change(map);
        }
        self.push_map();
    }

    fn push_places(&self) {
        let ui = self.ui();
        let g = ui.global::<Places>();
        {
            let s = self.state.borrow();
            if let Some(window) = &s.places {
                let rows = window.pals.iter().filter_map(|p| Some(p.grid?.rows)).max();
                g.set_rows(rows.unwrap_or(0));
                g.set_has_map(window.map.is_some());
                let pals = window.pals.iter().map(pal_place_item);
                g.set_pals(ModelRc::new(VecModel::from_iter(pals)));
                let pins = window.map.iter().flat_map(MapView::pins);
                g.set_pins(ModelRc::new(VecModel::from_iter(pins.map(|p| {
                    MapPinItem {
                        x: p.x as f32,
                        y: p.y as f32,
                    }
                }))));
            }
        }
        self.push_map();
        let open = self.state.borrow().places.is_some();
        g.set_visible(open);
    }

    /// The map's pictures and position. Closing the window lets go of the pictures.
    fn push_map(&self) {
        let ui = self.ui();
        let g = ui.global::<Places>();
        let s = self.state.borrow();
        let window = s.places.as_ref();
        let pictures = window.and_then(|w| w.pictures.as_ref());
        let [full, small] = pictures.cloned().unwrap_or_default();
        g.set_reading(pictures.is_none());
        g.set_map(full);
        g.set_small_map(small);
        if let Some(map) = window.and_then(|w| w.map.as_ref()) {
            let (x, y, size) = map.picture();
            g.set_map_x(x as f32);
            g.set_map_y(y as f32);
            g.set_map_size(size as f32);
            let scale = f64::from(ui.window().scale_factor());
            g.set_sharp(map_picture::needs_full(size * scale));
        }
    }

    /// Hover text for the pill, picture, name, time or pin under the pointer, and whether it is
    /// on a completion circle.
    fn tree_hover(&self, x: f32, y: f32) {
        let (tx, ty) = self.tree_point(x, y);
        let (tip, over_check, over_link) = {
            let s = self.state.borrow();
            let link_tip = tree::hit_time(&s.tree_layout, tx, ty)
                .map(|_| tree::TIME_TIP)
                .or_else(|| tree::hit_pin(&s.tree_layout, tx, ty).map(|_| tree::PIN_TIP));
            (
                tree::hit_pill(&s.tree_layout, tx, ty)
                    .or_else(|| tree::hit_dex(&s.tree_layout, tx, ty))
                    .or(link_tip)
                    .unwrap_or("")
                    .to_string(),
                tree::hit_check(&s.tree_layout, tx, ty).is_some(),
                link_tip.is_some(),
            )
        };
        {
            let mut s = self.state.borrow_mut();
            if s.tree_tip == tip
                && s.tree_over_check == over_check
                && (s.tree_tip_x - x).abs() < 0.5
                && (s.tree_tip_y - y).abs() < 0.5
            {
                return;
            }
            s.tree_tip = tip;
            s.tree_over_check = over_check;
            s.tree_over_link = over_link;
            s.tree_tip_x = x;
            s.tree_tip_y = y;
        }
        self.push_tree_hover();
    }

    fn tree_leave(&self) {
        {
            let mut s = self.state.borrow_mut();
            if s.tree_tip.is_empty() && !s.tree_over_check {
                return;
            }
            s.tree_tip.clear();
            s.tree_over_check = false;
            s.tree_over_link = false;
        }
        self.push_tree_hover();
    }

    /// Only the hover text and pointer flag: a mouse move leaves the cards alone.
    fn push_tree_hover(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let d = ui.global::<Dashboard>();
        d.set_tree_tip(s.tree_tip.as_str().into());
        d.set_tree_tip_x(s.tree_tip_x);
        d.set_tree_tip_y(s.tree_tip_y);
        d.set_tree_over_check(s.tree_over_check);
        d.set_tree_over_link(s.tree_over_link);
    }

    fn open_about(&self) {
        self.state.borrow_mut().about_open = true;
        self.push_about();
    }

    fn close_about(&self) {
        let mut s = self.state.borrow_mut();
        s.about_open = false;
        s.licenses_open = false;
        drop(s);
        self.push_about();
    }

    fn open_licenses(&self) {
        let mut s = self.state.borrow_mut();
        s.about_open = true;
        s.licenses_open = true;
        drop(s);
        self.push_about();
    }

    fn close_licenses(&self) {
        self.state.borrow_mut().licenses_open = false;
        self.push_about();
    }

    fn pick_license(&self, index: i32) {
        let index = usize::try_from(index).unwrap_or(0).min(2);
        self.state.borrow_mut().license_index = index;
        self.push_about();
    }

    fn open_link(&self, url: &str) {
        if url.starts_with("https://") {
            let _ = open::that_detached(url);
        }
    }

    /// Opens Search Passive Skills fresh, like the original's new window: empty search,
    /// name order. Group by type stays as it was left.
    fn open_passive_search(&self) {
        let mut s = self.state.borrow_mut();
        s.passive_search_open = true;
        s.passive_search_query.clear();
        s.passive_search_sort = passive_search::Sort::default();
        drop(s);
        self.push_passive_search();
    }

    fn close_passive_search(&self) {
        self.state.borrow_mut().passive_search_open = false;
        self.push_passive_search();
    }

    fn passive_search_typed(&self, text: &str) {
        text.clone_into(&mut self.state.borrow_mut().passive_search_query);
        self.push_passive_search();
    }

    /// A column click sorts the plain list, so it also unchecks Group by type.
    fn passive_search_sorted(self: &Rc<Self>, column: i32) {
        let column = match column {
            0 => passive_search::Column::Tier,
            1 => passive_search::Column::Name,
            2 => passive_search::Column::Description,
            _ => return,
        };
        let mut s = self.state.borrow_mut();
        s.passive_search_sort = s.passive_search_sort.clicked(column);
        let was_grouped = std::mem::take(&mut s.remembered.group_passives);
        drop(s);
        if was_grouped {
            self.mark_settings();
        }
        self.push_passive_search();
    }

    /// Group by type on or off. Off goes back to name order.
    fn passive_search_group_toggled(self: &Rc<Self>) {
        let mut s = self.state.borrow_mut();
        s.remembered.group_passives = !s.remembered.group_passives;
        s.passive_search_sort = passive_search::Sort::default();
        drop(s);
        self.mark_settings();
        self.push_passive_search();
    }

    // --- Tools ---

    /// Opens a tool on a fresh copy of the Filters and Gender Reversers boxes,
    /// and runs it, as the original does.
    fn open_tool(self: &Rc<Self>, tool: Tool) {
        {
            let mut s = self.state.borrow_mut();
            if s.world.is_none() || s.loading {
                return;
            }
            s.tool = Some(ToolWindow {
                tool,
                tree: s.tree.clone(),
                choices: s.remembered.filters.clone(),
                reversers: s.remembered.surgery.use_gender_reversers,
                working: false,
                prepared: None,
                groups: Vec::new(),
                child: None,
                child_open: false,
                child_query: String::new(),
            });
            // A search left from last time would hide cards.
            s.tool_query.clear();
        }
        self.run_tool();
    }

    fn close_tool(&self) {
        {
            let mut s = self.state.borrow_mut();
            s.tool = None;
            s.tool_run += 1;
        }
        self.tool_group_model.set_vec(Vec::new());
        self.push_tool();
    }

    /// Works out the answer on another thread, from the boxes as they are now.
    fn run_tool(self: &Rc<Self>) {
        let (run, job) = {
            let mut s = self.state.borrow_mut();
            let s = &mut *s;
            let (Some(tool), Some(world)) = (&mut s.tool, &s.world) else {
                return;
            };
            tool.working = true;
            s.tool_run += 1;
            let (db, reversers) = (self.db, tool.reversers);
            let grids = grids(&s.remembered.game);
            let contents = world.contents.clone();
            let places = source_pals(Some(&contents), &tool.tree, &tool.choices);
            let kind = tool.tool;
            let job = move || {
                let prepared =
                    breedable_tool::Prepared::new(db, contents, places, grids, reversers);
                let groups = match kind {
                    Tool::FindAllBreedable => breedable_tool::groups(&prepared),
                    Tool::CombosByChild => Vec::new(),
                };
                (prepared, groups)
            };
            (s.tool_run, job)
        };
        self.push_tool();
        let settle = move |s: &mut State| {
            if let Some(tool) = s.tool.as_mut().filter(|_| s.tool_run == run) {
                tool.working = false;
            }
        };
        self.spawn(job, settle, move |me, (prepared, groups)| {
            {
                let mut s = me.state.borrow_mut();
                if s.tool_run != run {
                    return;
                }
                let Some(tool) = &mut s.tool else {
                    return;
                };
                tool.prepared = Some(prepared);
                tool.groups = groups;
            }
            me.tool_group_model.set_vec(Vec::new());
            me.push_tool();
            me.push_tool_groups();
        });
    }

    fn tool_searched(&self, text: &str) {
        text.clone_into(&mut self.state.borrow_mut().tool_query);
        self.push_tool();
        self.push_tool_groups();
    }

    fn tool_show_ivs_toggled(&self) {
        {
            let mut s = self.state.borrow_mut();
            if let Some(tool) = s.tool.as_ref().map(|t| t.tool) {
                s.tool_show_ivs[tool as usize] ^= true;
            }
        }
        self.push_tool();
    }

    /// Combos By Child's list of Pals opened, was searched, or closed.
    fn tool_child_list(&self, open: bool, query: &str) {
        if let Some(tool) = &mut self.state.borrow_mut().tool {
            tool.child_open = open;
            query.clone_into(&mut tool.child_query);
        }
        self.push_tool();
    }

    fn tool_child_chosen(&self, child: Option<usize>) {
        if let Some(tool) = &mut self.state.borrow_mut().tool {
            tool.child = child;
        }
        self.tool_group_model.set_vec(Vec::new());
        self.push_tool();
        self.push_tool_groups();
    }

    fn tool_sorted(&self, index: i32) {
        let Some(&sort) = usize::try_from(index)
            .ok()
            .and_then(|i| combos_tool::Sort::ALL.get(i))
        else {
            return;
        };
        self.state.borrow_mut().tool_sort = sort;
        self.tool_group_model.set_vec(Vec::new());
        self.push_tool();
        self.push_tool_groups();
    }

    /// The boxes only change the next Run, as in the original.
    fn tool_reversers_toggled(&self) {
        if let Some(tool) = &mut self.state.borrow_mut().tool {
            tool.reversers = !tool.reversers;
        }
        self.push_tool();
    }

    fn tool_tree_clicked(&self, guild: i32, player: i32) {
        if let Some(tool) = &mut self.state.borrow_mut().tool {
            click_tree(&mut tool.tree, guild, player);
        }
        self.push_tool();
    }

    fn tool_container_clicked(&self, index: i32) {
        if let Some(tool) = &mut self.state.borrow_mut().tool {
            click_container(&mut tool.choices, index);
        }
        self.push_tool();
    }

    /// The Tools window's boxes.
    fn push_tool(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let t = ui.global::<Tools>();
        t.set_visible(s.tool.is_some());
        let Some(tool) = &s.tool else {
            return;
        };
        let world = s.world.as_ref().map(|w| &w.contents);
        let places = source_pals(world, &tool.tree, &tool.choices);
        let included = places.len();
        t.set_working(tool.working);
        // The boxes no longer match the answer on screen.
        t.set_outdated(
            tool.prepared
                .as_ref()
                .is_some_and(|p| !tool.working && !p.is_for(&places, tool.reversers)),
        );
        t.set_query(s.tool_query.as_str().into());
        t.set_show_ivs(s.tool_show_ivs[tool.tool as usize]);
        let by_child = tool.tool == Tool::CombosByChild;
        t.set_by_child(by_child);
        let child = tool.child.and_then(|i| self.catalogs.species.get(i));
        t.set_child(child.map_or("", |o| o.display.as_str()).into());
        t.set_message(
            if by_child && child.is_none() {
                combos_tool::CHOOSE_CHILD
            } else if !tool.groups.is_empty()
                && breedable_tool::search(&tool.groups, &s.tool_query).is_empty()
            {
                "No Pals match your search."
            } else {
                ""
            }
            .into(),
        );
        t.set_sort(
            combos_tool::Sort::ALL
                .iter()
                .position(|&sort| sort == s.tool_sort)
                .unwrap_or_default() as i32,
        );
        let children = if tool.child_open {
            species_rows(&self.catalogs, &tool.child_query, |o| {
                combos_tool::is_child_option(self.db, o.pal)
            })
        } else {
            Vec::new()
        };
        update_model(&self.tool_child_model, children);
        t.set_child_open(tool.child_open);
        t.set_reversers(tool.reversers);
        t.set_summary(filters_summary(world, included).included.into());
        update_model(&self.tool_tree_model, tree_items(&tool.tree));
        update_model(
            &self.tool_container_model,
            container_items(world, &tool.tree, &tool.choices),
        );
    }

    /// Its cards, only the ones matching the search. Changes them in place where it can, so
    /// typing in the search box doesn't draw every card again.
    fn push_tool_groups(&self) {
        let s = self.state.borrow();
        let Some(tool) = &s.tool else {
            return;
        };
        if tool.tool == Tool::CombosByChild {
            let child = tool.child.and_then(|i| self.catalogs.species.get(i));
            let groups = match (&tool.prepared, child) {
                (Some(prepared), Some(child)) => {
                    combos_tool::groups(prepared, child.pal, s.tool_sort)
                }
                _ => Vec::new(),
            };
            let groups: Vec<ToolGroupItem> = groups
                .iter()
                .map(|group| ToolGroupItem {
                    title: group.title.as_str().into(),
                    bred: true,
                    combos: ModelRc::new(VecModel::from(
                        group
                            .cards
                            .iter()
                            .map(|c| combo_card_item(self.db, c))
                            .collect::<Vec<_>>(),
                    )),
                    ..Default::default()
                })
                .collect();
            self.tool_group_model.set_vec(groups);
            return;
        }
        let groups = breedable_tool::search(&tool.groups, &s.tool_query)
            .into_iter()
            .enumerate()
            .map(|(i, group)| {
                let items: Vec<BreedableCardItem> =
                    group.cards.iter().map(|c| breedable_card_item(c)).collect();
                let shown = self.tool_group_model.row_data(i).map(|g| g.cards);
                let model = shown
                    .as_ref()
                    .and_then(|m| m.as_any().downcast_ref::<VecModel<BreedableCardItem>>());
                let cards = match (model, &shown) {
                    (Some(model), Some(shown)) => {
                        update_model(model, items);
                        shown.clone()
                    }
                    _ => ModelRc::new(VecModel::from(items)),
                };
                ToolGroupItem {
                    title: group.title.as_str().into(),
                    bred: group.cards.iter().any(|c| c.parents.is_some()),
                    cards,
                    combos: ModelRc::default(),
                }
            })
            .collect();
        update_model(&self.tool_group_model, groups);
    }

    fn push_passive_search(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let g = ui.global::<PassiveSearch>();
        g.set_visible(s.passive_search_open);
        if !s.passive_search_open {
            return;
        }
        let rows = &self.passive_rows;
        let item = |i: usize| {
            let row = &rows[i];
            PassiveSearchRow {
                heading: SharedString::new(),
                name: row.name.as_str().into(),
                description: row.description.as_str().into(),
                rank: row.rank,
            }
        };
        let mut found = passive_search::search(rows, &s.passive_search_query);
        let count = found.len();
        let items: Vec<PassiveSearchRow> = if s.remembered.group_passives {
            passive_search::grouped(self.db, rows, &found)
                .into_iter()
                .flat_map(|(title, found)| {
                    let heading = PassiveSearchRow {
                        heading: title.into(),
                        ..Default::default()
                    };
                    std::iter::once(heading).chain(found.into_iter().map(item))
                })
                .collect()
        } else {
            passive_search::sort(rows, &mut found, s.passive_search_sort);
            found.into_iter().map(item).collect()
        };
        update_model(&self.passive_search_model, items);
        g.set_rows(ModelRc::from(self.passive_search_model.clone()));
        g.set_query(s.passive_search_query.as_str().into());
        g.set_sort_column(match s.passive_search_sort.column {
            None => -1,
            Some(passive_search::Column::Tier) => 0,
            Some(passive_search::Column::Name) => 1,
            Some(passive_search::Column::Description) => 2,
        });
        g.set_descending(s.passive_search_sort.descending);
        g.set_grouped(s.remembered.group_passives);
        g.set_count_line(
            match count {
                1 => "1 passive skill".to_owned(),
                n => format!("{n} passive skills"),
            }
            .into(),
        );
    }

    fn push_about(&self) {
        let ui = self.ui();
        let s = self.state.borrow();
        let about = ui.global::<About>();
        about.set_visible(s.about_open);
        about.set_licenses_visible(s.licenses_open);
        about.set_license_index(s.license_index as i32);
        about.set_license_text(license_text(s.license_index).into());
    }

    /// The canvas reports its size from `changed width`. A newly shown tree can
    /// still be 0×0 on the first push, so Fit is asked again after layout.
    fn fit_tree_after_layout(&self) {
        let ui = self.ui.clone();
        Timer::single_shot(Duration::from_millis(32), move || {
            if ui.upgrade().is_some()
                && let Some(inner) = APP
                    .with(|slot| slot.borrow().clone())
                    .and_then(|w| w.upgrade())
            {
                inner.ui().invoke_measure_tree();
            }
        });
    }

    fn tree_viewport(&self, width: f32, height: f32) {
        let width = f64::from(width);
        let height = f64::from(height);
        if width <= 1.0 || height <= 1.0 {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            let changed =
                (width - s.tree_viewport_w).abs() > 0.5 || (height - s.tree_viewport_h).abs() > 0.5;
            s.tree_viewport_w = width;
            s.tree_viewport_h = height;
            if !changed && !s.tree_needs_fit {
                return;
            }
            Self::apply_tree_view(&mut s);
        }
        self.push_tree();
    }

    fn tree_wheel(&self, delta: f32, x: f32, y: f32) {
        self.zoom_tree(
            tree::wheel_factor(f64::from(delta)),
            f64::from(x),
            f64::from(y),
        );
    }

    fn tree_pan(&self, dx: f32, dy: f32) {
        {
            let mut s = self.state.borrow_mut();
            if s.tree_layout.nodes.is_empty()
                || s.tree_viewport_w <= 1.0
                || s.tree_viewport_h <= 1.0
            {
                return;
            }
            s.tree_view = s.tree_view.pan(
                f64::from(dx),
                f64::from(dy),
                s.tree_layout.width,
                s.tree_layout.height,
                s.tree_viewport_w,
                s.tree_viewport_h,
            );
            s.tree_user_adjusted = true;
            s.tree_needs_fit = false;
        }
        self.push_tree();
    }

    fn tree_fit(&self) {
        {
            let mut s = self.state.borrow_mut();
            s.tree_user_adjusted = false;
            s.tree_needs_fit = true;
            Self::apply_tree_view(&mut s);
        }
        self.push_tree();
    }

    fn tree_zoom_in(&self) {
        let (x, y) = {
            let s = self.state.borrow();
            (s.tree_viewport_w / 2.0, s.tree_viewport_h / 2.0)
        };
        self.zoom_tree(1.15, x, y);
    }

    fn tree_zoom_out(&self) {
        let (x, y) = {
            let s = self.state.borrow();
            (s.tree_viewport_w / 2.0, s.tree_viewport_h / 2.0)
        };
        self.zoom_tree(1.0 / 1.15, x, y);
    }

    fn zoom_tree(&self, factor: f64, x: f64, y: f64) {
        {
            let mut s = self.state.borrow_mut();
            if s.tree_layout.nodes.is_empty()
                || s.tree_viewport_w <= 1.0
                || s.tree_viewport_h <= 1.0
            {
                return;
            }
            s.tree_view = s.tree_view.zoom_at(
                factor,
                x,
                y,
                s.tree_layout.width,
                s.tree_layout.height,
                s.tree_viewport_w,
                s.tree_viewport_h,
            );
            s.tree_user_adjusted = true;
            s.tree_needs_fit = false;
        }
        self.push_tree();
    }
}

/// What a press on the tree landed on; letting go there too makes it a click.
#[derive(Debug, Clone, Copy, PartialEq)]
enum TreePress {
    /// A card's completion circle, by the card's id.
    Check(i32),
    /// A card's time, by the step it shows.
    Time(usize),
    /// An owned card's pin, by its step.
    Pin(usize),
}

/// One search handed to the background thread: the request, and the Pals its text names.
struct StartedSearch {
    solver: Arc<SolverData>,
    prepared: Prepared,
    pals: Vec<palcalc_savegame::PalInstance>,
    grids: palcalc_app::Grids,
    game: GameSettings,
    run_id: u64,
    control: Arc<AtomicI32>,
}

/// The passives the Target asks for, required then optional.
fn wanted_passives(target: &TargetEditor, catalogs: &Catalogs) -> Vec<PassiveIdx> {
    let mut wanted = target.required_passives(catalogs);
    wanted.extend(target.optional_passives(catalogs));
    wanted
}

/// The places (in the world's Pals) of the owned Pals the next search uses.
fn searched_pals(
    s: &State,
    target: &TargetEditor,
    catalogs: &Catalogs,
    db: &GameData,
) -> Vec<usize> {
    search_pals(
        db,
        s.world.as_ref().map(|w| &w.contents),
        &s.tree,
        &s.remembered.filters,
        avoids_philanthropist(db, &s.remembered.solver, &wanted_passives(target, catalogs)),
    )
}

/// What the tab bar depends on.
fn nav_state(s: &State, catalogs: &Catalogs, db: &GameData) -> NavState {
    let filters = &s.remembered.filters;
    let sources = searched_pals(s, &s.target, catalogs, db).len();
    let max_wild = read_limits(&s.remembered.solver, processor_count())
        .ok()
        .map(|l| l.max_wild_pals);
    let wild_allowed = filters.wild_pals.iter().filter(|(_, on)| *on).count();
    let target = target_view(&s.target, catalogs);
    NavState {
        show_other_tabs: s.show_other_tabs,
        selected_tab: s.tab,
        has_sources: has_usable_sources(&s.tree, sources, max_wild, wild_allowed),
        target_is_valid: target.is_valid,
        target_has_problem: target.has_problem,
        target_has_pal: target.has_species,
        has_solutions: !s.shown.rows.is_empty(),
        solver_running: s.running.is_some(),
    }
}

/// Which passives and attacks can reach the current target, from the loaded world, the
/// Filters, the Solve tab's limits, and the surgery list.
fn skills_now(s: &State, catalogs: &Catalogs, db: &GameData) -> SkillAvailability {
    let av = Availability {
        db,
        target: s.target.species,
        world: s.world.as_ref().map(|w| &w.contents),
        tree: &s.tree,
        filters: &s.remembered.filters,
        surgery: &s.remembered.surgery,
        solver: &s.remembered.solver,
        wanted: &wanted_passives(&s.target, catalogs),
    };
    skill_availability(&av, catalogs)
}

/// A skill's warning lines as tooltip text: one paragraph per reason (the tooltip reads
/// Markdown), or empty when it can be used.
fn slot_warning_text(warnings: Vec<&str>) -> SharedString {
    warnings.join("\n\n").into()
}

/// The Pals a species picker lists for this search, of the ones it offers.
fn species_rows(
    catalogs: &Catalogs,
    filter: &str,
    offered: impl Fn(&SpeciesOption) -> bool,
) -> Vec<DropItem> {
    catalogs
        .species
        .iter()
        .enumerate()
        // Also the row's own text ("#1  Lamball"), so typing what the list shows works.
        .filter(|(_, o)| {
            offered(o)
                && (o.matches(filter)
                    || palcalc_app::load_save::contains_ignore_case(&o.display, filter))
        })
        .map(|(i, o)| DropItem {
            index: i as i32,
            label: o.display.as_str().into(),
            detail: SharedString::new(),
            warning: false,
            warning_text: SharedString::new(),
        })
        .collect()
}

/// Rows the open Target picker shows. `picker_query` is the search field in the list,
/// not the name already chosen: opening the list starts empty and shows everything.
fn picker_rows(s: &State, catalogs: &Catalogs, db: &GameData) -> Vec<DropItem> {
    let which = s.open_picker;
    if which < 0 {
        return Vec::new();
    }
    let skills = skills_now(s, catalogs, db);
    // The original's picker rule (palcalc-app `target::picker_matches`): untrimmed, and an
    // empty search lists everything.
    let filter = s.picker_query.as_str();
    if which == 0 {
        return species_rows(catalogs, filter, |_| true);
    }
    if (1..=8).contains(&which) {
        return catalogs
            .passives
            .iter()
            .enumerate()
            .filter(|(_, o)| o.matches(filter))
            .map(|(i, o)| {
                let warnings = skills.passive_warnings(o.skill);
                let warning = !warnings.is_empty();
                DropItem {
                    index: i as i32,
                    label: o.name.as_str().into(),
                    detail: SharedString::new(),
                    warning,
                    warning_text: slot_warning_text(warnings),
                }
            })
            .collect();
    }
    if (9..=14).contains(&which) {
        return catalogs
            .attacks
            .iter()
            .enumerate()
            .filter(|(_, o)| o.matches(filter))
            .map(|(i, o)| {
                let warnings = skills.attack_warnings(o.skill);
                let warning = !warnings.is_empty();
                DropItem {
                    index: i as i32,
                    label: o.name.as_str().into(),
                    detail: o.element.as_str().into(),
                    warning,
                    warning_text: slot_warning_text(warnings),
                }
            })
            .collect();
    }
    Vec::new()
}

/// Player id → name, ignoring blanks, first name wins, like C# `LoadSaveViewModel.OwnerNames`.
fn owner_names(world: Option<&LoadedWorld>) -> Vec<(String, String)> {
    let Some(world) = world else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for player in &world.contents.players {
        if player.player_id.trim().is_empty() || player.name.trim().is_empty() {
            continue;
        }
        if names
            .iter()
            .any(|(id, _): &(String, String)| id.eq_ignore_ascii_case(&player.player_id))
        {
            continue;
        }
        names.push((player.player_id.clone(), player.name.clone()));
    }
    names
}

fn pal_place_item(pal: &PalPlace) -> PalPlaceItem {
    let (columns, rows, slot) = pal.grid.map_or((0, 0, 0), |g| {
        (g.columns, g.rows, (g.row - 1) * g.columns + g.column - 1)
    });
    PalPlaceItem {
        name: pal.name.as_str().into(),
        owner: pal.owner.as_str().into(),
        place: pal.place.as_str().into(),
        coords: pal
            .base
            .as_ref()
            .map(|(_, text)| format!("Map {text}"))
            .unwrap_or_default()
            .into(),
        tab: pal
            .grid
            .and_then(|g| g.tab)
            .map(|tab| format!("Tab {tab}"))
            .unwrap_or_default()
            .into(),
        columns,
        rows,
        slot,
    }
}

fn tree_card_item(node: &tree::TreeNode) -> TreeCardItem {
    let image = portrait(&node.internal_name);
    TreeCardItem {
        x: node.x as f32,
        y: node.y as f32,
        width: node.width as f32,
        height: node.height as f32,
        source: match node.source {
            TreeSource::Owned => 0,
            TreeSource::Wild => 1,
            TreeSource::Bred => 2,
            TreeSource::Surgery => 3,
            TreeSource::Composite => 4,
            TreeSource::Other => 5,
        },
        title: node.title_text.as_str().into(),
        gender_symbol: node.gender_symbol.as_str().into(),
        gender_label: node.gender_label.as_str().into(),
        reverser: node.reverser_symbol.as_str().into(),
        owner: node.owner_text.as_str().into(),
        location: node.location_text.as_str().into(),
        detail: node.detail_text.as_str().into(),
        timed: tree::time_rect(node).is_some(),
        placed: node.placed,
        iv_hp: node.iv_hp.as_str().into(),
        iv_attack: node.iv_attack.as_str().into(),
        iv_defense: node.iv_defense.as_str().into(),
        passives: ModelRc::new(VecModel::from(
            node.passives
                .iter()
                .map(|pill| TreePassiveItem {
                    name: pill.name.as_str().into(),
                    role: match pill.role {
                        PassiveRole::Normal => 0,
                        PassiveRole::Required => 1,
                        PassiveRole::Optional => 2,
                        PassiveRole::Random => 3,
                    },
                    tier: match pill.tier {
                        PassiveTier::Silver => 0,
                        PassiveTier::Gold => 1,
                        PassiveTier::Rainbow => 2,
                        PassiveTier::Negative => 3,
                        PassiveTier::Random => 4,
                    },
                    rank: pill.rank,
                    description: pill.description.as_str().into(),
                })
                .collect::<Vec<_>>(),
        )),
        attacks: node.attacks_text.as_str().into(),
        initials: node.initials.as_str().into(),
        has_portrait: image.size().width > 0,
        portrait: image,
        target: node.is_target,
        id: node.id,
        checkable: node.checkable,
        checked: false,
        complete: false,
        pills_top: node.pills_top as f32,
        uses: node.uses,
        pair: ModelRc::new(VecModel::from(
            node.pair
                .iter()
                .map(|side| TreePairItem {
                    gender_label: side.gender_label.as_str().into(),
                    gender_symbol: side.gender_symbol.as_str().into(),
                    owner: side.owner_text.as_str().into(),
                    location: side.location_text.as_str().into(),
                })
                .collect::<Vec<_>>(),
        )),
    }
}

fn license_text(index: usize) -> &'static str {
    match index {
        1 => LICENSE_NOTICES,
        2 => LICENSE_GPL,
        _ => LICENSE_PROGRAM,
    }
}

fn about_line(line: &AboutLine) -> AboutLineItem {
    let text = line
        .parts
        .iter()
        .map(|part| part.text.as_str())
        .collect::<String>();
    AboutLineItem {
        text: text.into(),
        parts: ModelRc::new(VecModel::from(
            line.parts
                .iter()
                .map(|part| AboutPartItem {
                    text: part.text.as_str().into(),
                    url: part.url.as_deref().unwrap_or("").into(),
                })
                .collect::<Vec<_>>(),
        )),
    }
}

fn fill_about(ui: &MainWindow) {
    let content: AboutContent = about::content(env!("CARGO_PKG_VERSION"));
    let about = ui.global::<About>();
    about.set_title(content.title.into());
    about.set_version_label(content.version_label.into());
    about.set_edition_author(content.edition_author.into());
    about.set_author(content.author.into());
    about.set_links(ModelRc::new(VecModel::from(
        content.links.iter().map(about_line).collect::<Vec<_>>(),
    )));
    about.set_disclaimer(ModelRc::new(VecModel::from(
        content
            .disclaimer
            .iter()
            .map(|line| SharedString::from(line.as_str()))
            .collect::<Vec<_>>(),
    )));
    about.set_references(ModelRc::new(VecModel::from(
        content
            .references
            .iter()
            .map(about_line)
            .collect::<Vec<_>>(),
    )));
    about.set_libraries(ModelRc::new(VecModel::from(
        content.libraries.iter().map(about_line).collect::<Vec<_>>(),
    )));
    about.set_translations(ModelRc::new(VecModel::from(
        content
            .translations
            .iter()
            .map(|translation| AboutTranslationItem {
                language: translation.language.as_str().into(),
                translators: ModelRc::new(VecModel::from(
                    translation
                        .translators
                        .iter()
                        .map(about_line)
                        .collect::<Vec<_>>(),
                )),
            })
            .collect::<Vec<_>>(),
    )));
    about.set_translations_note(content.translations_note.into());
    about.set_made_with_slint(content.made_with_slint.into());
    about.set_license_titles(ModelRc::new(VecModel::from(
        about::LICENSE_TITLES
            .iter()
            .map(|title| LicenseItem {
                title: (*title).into(),
            })
            .collect::<Vec<_>>(),
    )));
    about.set_license_text(LICENSE_PROGRAM.into());
}

/// A group as the window counts them: -1 is no group.
fn group_number(group: Option<usize>) -> i32 {
    group.map_or(-1, |g| g as i32)
}

/// Shows `items` in a list: rows that changed are replaced in place when the length is
/// the same (so the list keeps its scroll position), otherwise the list is refilled.
fn update_model<T: Clone + PartialEq + 'static>(model: &VecModel<T>, items: Vec<T>) {
    if model.row_count() == items.len() {
        for (i, item) in items.into_iter().enumerate() {
            if model.row_data(i).as_ref() != Some(&item) {
                model.set_row_data(i, item);
            }
        }
    } else {
        model.set_vec(items);
    }
}

/// A click on a guild's box (`player` -1) or a player's. False when there's no such box.
fn click_tree(tree: &mut [GuildNode], guild: i32, player: i32) -> bool {
    let Some(guild) = usize::try_from(guild).ok().and_then(|g| tree.get_mut(g)) else {
        return false;
    };
    match usize::try_from(player) {
        Err(_) => guild.click(),
        Ok(p) => {
            let Some(node) = guild.players.get_mut(p) else {
                return false;
            };
            node.checked = !node.checked;
        }
    }
    true
}

/// A click on a container's box. False when there's no such box.
fn click_container(choices: &mut FilterChoices, index: i32) -> bool {
    let Some(&key) = usize::try_from(index)
        .ok()
        .and_then(|i| CONTAINER_KEYS.get(i))
    else {
        return false;
    };
    let on = choices.containers.iter().any(|&(k, on)| k == key && on);
    set_container(choices, key, !on);
    true
}

/// The guild and player boxes as rows.
fn tree_items(tree: &[GuildNode]) -> Vec<TreeRowItem> {
    let mut rows = Vec::new();
    for (g, guild) in tree.iter().enumerate() {
        rows.push(TreeRowItem {
            label: guild.label.as_str().into(),
            state: match guild.state() {
                Some(false) => 0,
                Some(true) => 1,
                None => 2,
            },
            guild: g as i32,
            player: -1,
        });
        for (p, player) in guild.players.iter().enumerate() {
            rows.push(TreeRowItem {
                label: player.label.as_str().into(),
                state: i32::from(player.checked),
                guild: g as i32,
                player: p as i32,
            });
        }
    }
    rows
}

/// The container boxes, with how many Pals each has for the checked guilds and players.
fn container_items(
    world: Option<&palcalc_savegame::WorldContents>,
    tree: &[GuildNode],
    choices: &FilterChoices,
) -> Vec<ContainerItem> {
    container_rows(world, &selection(tree, choices), choices)
        .into_iter()
        .map(|c| ContainerItem {
            label: c.label.into(),
            count: c.count_label.into(),
            hint: c.hint.into(),
            included: c.included,
        })
        .collect()
}

fn tool_pal_item(name: &str, owned: Option<&breedable_tool::OwnedCard>) -> ToolPalItem {
    ToolPalItem {
        name: name.into(),
        gender: owned.map_or("", |o| o.gender_symbol.as_str()).into(),
        owner: owned.map_or("", |o| o.owner.as_str()).into(),
        place: owned.map_or("", |o| o.place.as_str()).into(),
        details: owned.map_or("", |o| o.details.as_str()).into(),
        pal: owned.map_or(-1, |o| o.pal as i32),
    }
}

/// "HP 50", "ATK 50", and "DEF 50" on three lines.
fn iv_lines([hp, atk, def]: &[String; 3]) -> SharedString {
    format!("HP {hp}\nATK {atk}\nDEF {def}").into()
}

fn combo_card_item(db: &GameData, card: &combos_tool::Card) -> ComboCardItem {
    let parent = |p: &combos_tool::Parent| ComboParentItem {
        pal: tool_pal_item(&p.name, p.owned.as_ref()),
        portrait: portrait(&p.internal_name),
        needs_reverser: p.needs_reverser,
        faster: p.faster.is_some(),
        faster_rank: p.faster.map_or(0, |skill| db.passive(skill).rank),
        ivs: p
            .owned
            .as_ref()
            .map(|o| iv_lines(&o.ivs))
            .unwrap_or_default(),
        hint: p.hint.into(),
    };
    ComboCardItem {
        parent1: parent(&card.parents[0]),
        parent2: parent(&card.parents[1]),
        child_ivs: card.child_ivs.as_ref().map(iv_lines).unwrap_or_default(),
    }
}

fn breedable_card_item(card: &breedable_tool::Card) -> BreedableCardItem {
    let parent = |i: usize| {
        card.parents
            .as_ref()
            .map_or_else(ToolPalItem::default, |p| {
                tool_pal_item(&p[i].name, p[i].owned.as_ref())
            })
    };
    BreedableCardItem {
        name: card.name.as_str().into(),
        portrait: portrait(&card.internal_name),
        ivs: card.ivs.as_ref().map(iv_lines).unwrap_or_default(),
        has_parents: card.parents.is_some(),
        parent1: parent(0),
        parent2: parent(1),
        owned: tool_pal_item(&card.name, card.owned.as_ref()),
    }
}

/// Whether the dropdown already lists these entries (so an open list isn't rebuilt).
fn same_items(model: &ModelRc<SaveChoiceItem>, items: &[SaveChoiceItem]) -> bool {
    model.row_count() == items.len() && model.iter().zip(items).all(|(a, b)| &a == b)
}

fn dotnet_trim_or(text: &str, fallback: &str) -> String {
    if is_blank(text) {
        fallback.to_owned()
    } else {
        palcalc_app::remembered::dotnet_trim(text).to_owned()
    }
}
