//! The Save Inspector window (palcalc-app's `inspector` has the rules).

use std::collections::HashSet;
use std::rc::Rc;

use palcalc_app::inspector::{self, ALL_PALS, Details, GENDERS, SKILL_BOXES, Search};
use palcalc_app::search::grids;
use palcalc_app::target::AttackOption;
use palcalc_app::tree::passive_description;
use palcalc_data::{GameData, Gender};
use palcalc_savegame::{LocationType, WorldContents};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use super::{Inner, custom_pals, species_rows, update_model};
use crate::portraits::portrait;
use crate::{
    DropItem, Inspector, InspectorDetails, InspectorPal, InspectorPassive, InspectorRow,
    MainWindow, SlotItem, SlotTab,
};

/// The editor's first picker, after the search's: see `inspector_picked`.
const EDITOR_PICKERS: usize = 1 + 2 * SKILL_BOXES;

/// Slots across in a custom container.
const CUSTOM_COLUMNS: i32 = 8;

/// The lists the window shows, kept so a change redraws only what's different.
pub(super) struct Models {
    /// Every attack, for the pickers.
    pub(super) attacks: Vec<AttackOption>,
    rows: Rc<VecModel<InspectorRow>>,
    chosen: Rc<VecModel<SharedString>>,
    chosen_descriptions: Rc<VecModel<SharedString>>,
    picker: Rc<VecModel<DropItem>>,
    pals: Rc<VecModel<InspectorPal>>,
    tabs: Rc<VecModel<SlotTab>>,
}

impl Models {
    pub(super) fn new(db: &GameData) -> Models {
        Models {
            attacks: inspector::attack_options(db),
            rows: Rc::default(),
            chosen: Rc::default(),
            chosen_descriptions: Rc::default(),
            picker: Rc::default(),
            pals: Rc::default(),
            tabs: Rc::default(),
        }
    }

    pub(super) fn connect(&self, ui: &MainWindow) {
        let g = ui.global::<Inspector>();
        g.set_rows(ModelRc::from(self.rows.clone()));
        g.set_chosen(ModelRc::from(self.chosen.clone()));
        g.set_chosen_descriptions(ModelRc::from(self.chosen_descriptions.clone()));
        g.set_picker_items(ModelRc::from(self.picker.clone()));
        g.set_pals(ModelRc::from(self.pals.clone()));
        g.set_tabs(ModelRc::from(self.tabs.clone()));
    }
}

/// The open window.
pub(super) struct Window {
    contents: inspector::Inspector,
    search: Search,
    /// Which of the world's Pals match the search.
    matches: Vec<bool>,
    folded: HashSet<String>,
    /// The chosen line's key.
    pub(super) shown: String,
    /// The save's Pal whose details are shown, by its place in the world's list.
    pub(super) selected: Option<usize>,
    /// The custom Pal in the editor, which takes the details' place.
    pub(super) editing: Option<custom_pals::Editing>,
    /// Custom Pals changed since the window opened, so what's behind it is out of date.
    pub(super) pals_changed: bool,
    /// Bumped to scroll back to the top.
    view_run: i32,
    /// The open picker, or -1 (from [`EDITOR_PICKERS`] the editor's), and what's typed in it.
    open_picker: i32,
    picker_query: String,
}

impl Inner {
    /// Opens on all of the save's Pals with an empty search, as the original's new window.
    pub(super) fn open_inspector(&self) {
        {
            let mut s = self.state.borrow_mut();
            let Some(world) = s.world.clone().filter(|_| !s.loading) else {
                return;
            };
            s.inspector = Some(Window {
                contents: inspector::Inspector::new(&world.contents, custom_pals::containers(&s)),
                search: Search::default(),
                matches: vec![true; world.contents.pals.len()],
                folded: HashSet::new(),
                shown: ALL_PALS.into(),
                selected: None,
                editing: None,
                pals_changed: false,
                view_run: 0,
                open_picker: -1,
                picker_query: String::new(),
            });
        }
        self.push_inspector_boxes();
        self.push_inspector();
    }

    pub(super) fn close_inspector(&self) {
        let window = self.state.borrow_mut().inspector.take();
        let models = &self.inspector;
        models.pals.set_vec(Vec::new());
        models.tabs.set_vec(Vec::new());
        self.push_inspector();
        if window.is_some_and(|w| w.pals_changed) {
            self.push_filters();
            self.push_target();
            self.push();
        }
    }

    /// Changes the window, if it's open.
    fn inspect(&self, change: impl FnOnce(&mut Window)) {
        if let Some(window) = &mut self.state.borrow_mut().inspector {
            change(window);
        }
    }

    /// Changes the search and looks again.
    fn inspector_search(&self, change: impl FnOnce(&mut Search)) {
        {
            let mut s = self.state.borrow_mut();
            let s = &mut *s;
            let (Some(window), Some(world)) = (&mut s.inspector, &s.world) else {
                return;
            };
            change(&mut window.search);
            window.view_run += 1;
            window.look(self.db, &world.contents);
            // Its details close when it's no longer a match, as in the original.
            window.selected = window.selected.filter(|&pal| window.matches[pal]);
        }
        self.push_inspector();
    }

    /// A container's line shows it; a guild's, player's, or base's folds it.
    pub(super) fn inspector_row_clicked(&self, index: i32) {
        self.inspect(|window| {
            let rows = window.rows();
            let Some(row) = usize::try_from(index).ok().and_then(|i| rows.get(i)) else {
                return;
            };
            if row.is_group {
                if !window.folded.remove(&row.key) {
                    window.folded.insert(row.key.clone());
                }
            } else if window.shown != row.key {
                window.show(row.key.clone());
            }
        });
        self.push_inspector();
    }

    pub(super) fn inspector_picker(&self, which: i32, query: &str) {
        self.inspect(|window| {
            window.open_picker = which;
            query.clone_into(&mut window.picker_query);
        });
        self.push_inspector_picker();
    }

    /// The search field in the open picker's list.
    pub(super) fn inspector_picker_searched(&self, text: &str) {
        self.inspect(|window| text.clone_into(&mut window.picker_query));
        self.push_inspector_picker();
    }

    /// A choice in a picker, or `None` to clear it: the Pal (0), then the passives, then
    /// the attacks. Then the editor's, in the same order.
    pub(super) fn inspector_picked(self: &Rc<Self>, which: i32, index: Option<i32>) {
        let index = index.and_then(|i| usize::try_from(i).ok());
        let Ok(which) = usize::try_from(which) else {
            return;
        };
        if let Some(which) = which.checked_sub(EDITOR_PICKERS) {
            return self.custom_picked(which, index);
        }
        self.inspector_search(|search| match which {
            0 => search.pal = index.and_then(|i| Some(self.catalogs.species.get(i)?.pal)),
            1..=SKILL_BOXES => {
                search.passives[which - 1] =
                    index.and_then(|i| Some(self.catalogs.passives.get(i)?.skill));
            }
            _ => {
                if let Some(attack) = search.attacks.get_mut(which - 1 - SKILL_BOXES) {
                    *attack = index.and_then(|i| Some(self.inspector.attacks.get(i)?.skill));
                }
            }
        });
    }

    pub(super) fn inspector_gender_picked(&self, index: i32) {
        let gender = usize::try_from(index).ok().and_then(|i| GENDERS.get(i));
        self.inspector_search(|s| s.gender = gender.map_or(Gender::Wildcard, |g| g.1));
    }

    pub(super) fn inspector_iv_mode_picked(&self, index: i32) {
        self.inspector_search(|s| s.max_ivs = index == 1);
    }

    pub(super) fn inspector_iv_edited(&self, which: i32, text: &str) {
        self.inspector_search(|s| {
            if let Some(iv) = usize::try_from(which).ok().and_then(|i| s.ivs.get_mut(i)) {
                text.clone_into(iv);
            }
        });
    }

    pub(super) fn inspector_reset(&self) {
        self.inspector_search(|s| *s = Search::default());
        self.push_inspector_boxes();
    }

    /// Shows a Pal's details, or closes them on a second click. A custom one opens in the
    /// editor.
    pub(super) fn inspector_pal_clicked(&self, pal: i32) {
        let custom = {
            let mut s = self.state.borrow_mut();
            let s = &mut *s;
            let (Some(window), Some(world)) = (&mut s.inspector, &s.world) else {
                return;
            };
            let pal = usize::try_from(pal).ok();
            let found = pal.and_then(|pal| world.contents.pals.get(pal));
            let custom = found
                .map(|found| &found.location)
                .filter(|at| at.location_type == LocationType::Custom)
                .map(|at| (at.container_id.clone(), at.index as usize));
            if custom.is_none() {
                window.editing = None;
                window.selected = pal.filter(|_| found.is_some() && window.selected != pal);
            }
            custom
        };
        match custom {
            Some((container, pal)) => self.edit_custom(&container, pal),
            None => {
                self.push_editor();
                self.push_inspector_details();
            }
        }
    }

    pub(super) fn inspector_show_place(self: &Rc<Self>) {
        let place = {
            let s = self.state.borrow();
            let selected = s.inspector.as_ref().and_then(|w| w.selected);
            selected.zip(s.world.as_ref()).and_then(|(pal, world)| {
                inspector::place(self.db, &world.contents, &grids(&s.remembered.game), pal)
            })
        };
        self.open_places(Vec::from_iter(place));
    }

    /// The boxes people type in, only when they're emptied from here.
    fn push_inspector_boxes(&self) {
        let ui = self.ui();
        let g = ui.global::<Inspector>();
        g.set_iv_hp(SharedString::new());
        g.set_iv_attack(SharedString::new());
        g.set_iv_defense(SharedString::new());
    }

    pub(super) fn push_inspector(&self) {
        let ui = self.ui();
        let g = ui.global::<Inspector>();
        let models = &self.inspector;
        {
            let s = self.state.borrow();
            let (Some(window), Some(world)) = (&s.inspector, &s.world) else {
                g.set_visible(false);
                return;
            };
            let blank = super::blank_saves::is_blank(world);
            let (world, search) = (&world.contents, &window.search);
            let searching = !search.is_empty();
            let rows = window.rows();
            let count = rows.first().map_or(0, |all| all.matches);
            let items = rows.iter().map(|row| InspectorRow {
                label: row.label.as_str().into(),
                depth: row.depth as i32,
                group: row.is_group,
                folded: row.folded,
                selected: row.key == window.shown,
                faded: row.matches == 0,
            });
            update_model(&models.rows, items.collect());

            let name = |name: Option<&str>| SharedString::from(name.unwrap_or_default());
            let species = search.pal.map(|pal| self.db.pal(pal).name.as_str());
            let mut chosen = vec![name(species)];
            chosen.extend(
                (search.passives.iter()).map(|p| name(p.map(|p| self.db.passive(p).name.as_str()))),
            );
            chosen.extend(
                (search.attacks.iter()).map(|a| name(a.map(|a| self.db.attack(a).name.as_str()))),
            );
            chosen.extend(custom_pals::editor_names(self.db, &s));
            let mut descriptions = vec![SharedString::new(); chosen.len()];
            let own = custom_pals::editor_passives(self.db, &s);
            for (first, passives) in [(1, search.passives), (EDITOR_PICKERS + 1, own)] {
                for (i, passive) in passives.iter().enumerate() {
                    if let Some(p) = passive {
                        descriptions[first + i] = passive_description(self.db.passive(*p)).into();
                    }
                }
            }
            update_model(&models.chosen, chosen);
            update_model(&models.chosen_descriptions, descriptions);
            let gender = GENDERS.iter().position(|g| g.1 == search.gender);
            g.set_gender(gender.unwrap_or_default() as i32);
            g.set_iv_mode(i32::from(search.max_ivs));

            let bad_iv = search.ivs.iter().any(|iv| inspector::read_iv(iv).is_err());
            g.set_searching(searching);
            g.set_status_warns(bad_iv || (searching && count == 0));
            g.set_status(
                match count {
                    _ if bad_iv => "IVs go from 0 to 100.".to_owned(),
                    _ if !searching => match world.pals.len() - s.save_pals {
                        0 => format!("{} Pals in this save", s.save_pals),
                        1 if s.save_pals == 0 => "1 custom Pal".to_owned(),
                        n if s.save_pals == 0 => format!("{n} custom Pals"),
                        n => format!("{} Pals in this save, and {n} custom", s.save_pals),
                    },
                    0 => "No matches found".to_owned(),
                    1 => "1 Pal matches".to_owned(),
                    n => format!("{n} Pals match"),
                }
                .into(),
            );

            let grids = grids(&s.remembered.game);
            let picture = |pal: usize| portrait(&self.db.pal(world.pals[pal].pal).internal_name);
            let all = window.shown == ALL_PALS;
            g.set_all(all);
            g.set_view_run(window.view_run);
            let pals = if all {
                inspector::all_matches(self.db, world, &window.matches)
                    .into_iter()
                    .map(|i| {
                        let d = inspector::details(self.db, world, &grids, &world.pals[i]);
                        let passives: Vec<&str> =
                            d.passives.iter().map(|p| p.name.as_str()).collect();
                        let tips: Vec<String> = (d.passives.iter())
                            .map(|p| match p.description.as_str() {
                                "" => p.name.clone(),
                                text => format!("{}: {text}", p.name),
                            })
                            .collect();
                        let owner = d.owner.trim_start_matches("Owned by ");
                        InspectorPal {
                            pal: i as i32,
                            name: d.name.as_str().into(),
                            picture: picture(i),
                            level: d.level.to_string().into(),
                            ivs: d.ivs.map(|iv| iv.to_string()).join(" / ").into(),
                            passives: passives.join(", ").into(),
                            passives_tip: tips.join("\n\n").into(),
                            place: if owner.is_empty() {
                                d.place.into()
                            } else {
                                format!("{owner}: {}", d.place).into()
                            },
                        }
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let custom = custom_pals::shown_container(&s);
            g.set_custom(custom.is_some());
            let container = window.contents.container(&window.shown);
            let mut tabs = container.map_or_else(Vec::new, |container| {
                inspector::tabs(container, world, &grids, &window.matches, searching)
            });
            g.set_message(
                if (all && pals.is_empty()) || (!all && custom.is_none() && tabs.is_empty()) {
                    if searching {
                        "No matches found"
                    } else if blank {
                        "No Pals yet. Make a custom container, then click + in it to add one."
                    } else {
                        "This save doesn't contain any Pals."
                    }
                } else {
                    ""
                }
                .into(),
            );
            update_model(&models.pals, pals);
            let slot = |pal: &Option<usize>| match *pal {
                None => SlotItem {
                    pal: -1,
                    custom: -1,
                    ..SlotItem::default()
                },
                Some(i) => SlotItem {
                    pal: i as i32,
                    custom: -1,
                    name: inspector::pal_title(self.db, &world.pals[i]).into(),
                    picture: picture(i),
                    faded: !window.matches[i],
                    expedition: world.pals[i].is_on_expedition,
                    ..SlotItem::default()
                },
            };
            if let Some(custom) = custom {
                // Each Pal in it, usable or not. The + slot comes after them.
                let place = |i: usize| {
                    let found = container?.pals.iter();
                    found
                        .copied()
                        .find(|&pal| world.pals[pal].location.index == i as i32)
                };
                tabs = vec![inspector::Tab {
                    title: String::new(),
                    columns: CUSTOM_COLUMNS,
                    slots: (0..custom.pals.len()).map(place).collect(),
                }];
            }
            let tabs = tabs.iter().enumerate().map(|(i, tab)| {
                let mut slots: Vec<SlotItem> = tab.slots.iter().map(slot).collect();
                if custom.is_some() {
                    for (i, slot) in slots.iter_mut().enumerate() {
                        slot.custom = i as i32;
                    }
                    slots.push(SlotItem {
                        pal: -1,
                        custom: -1,
                        add: true,
                        ..SlotItem::default()
                    });
                }
                // Changed in place, so typing in a box doesn't draw every slot again.
                let shown = models.tabs.row_data(i).map(|shown| shown.slots);
                let model = shown
                    .as_ref()
                    .and_then(|m| m.as_any().downcast_ref::<VecModel<SlotItem>>());
                let slots = match (model, &shown) {
                    (Some(model), Some(shown)) => {
                        update_model(model, slots);
                        shown.clone()
                    }
                    _ => ModelRc::new(VecModel::from(slots)),
                };
                SlotTab {
                    title: tab.title.as_str().into(),
                    columns: tab.columns,
                    slots,
                }
            });
            let tabs = tabs.collect();
            update_model(&models.tabs, tabs);
        }
        self.push_inspector_picker();
        self.push_editor();
        self.push_inspector_details();
        g.set_visible(true);
    }

    fn push_inspector_picker(&self) {
        let s = self.state.borrow();
        let Some(window) = &s.inspector else {
            return;
        };
        let (open, query) = (window.open_picker, window.picker_query.as_str());
        let item = |i: usize, label: &str, detail: &str| DropItem {
            index: i as i32,
            label: label.into(),
            detail: detail.into(),
            ..DropItem::default()
        };
        let items = match usize::try_from(open) {
            Err(_) => Vec::new(),
            Ok(0) => species_rows(&self.catalogs, query, |_| true),
            Ok(1..=SKILL_BOXES) => (self.catalogs.passives.iter().enumerate())
                .filter(|(_, o)| o.matches(query))
                .map(|(i, o)| item(i, &o.name, ""))
                .collect(),
            Ok(which @ EDITOR_PICKERS..) => {
                self.custom_picker_rows(&s, which - EDITOR_PICKERS, query)
            }
            Ok(_) => (self.inspector.attacks.iter().enumerate())
                .filter(|(_, o)| o.matches(query))
                .map(|(i, o)| item(i, &o.name, &o.element))
                .collect(),
        };
        update_model(&self.inspector.picker, items);
        self.ui().global::<Inspector>().set_open_picker(open);
    }

    fn push_inspector_details(&self) {
        let ui = self.ui();
        let g = ui.global::<Inspector>();
        let s = self.state.borrow();
        let selected = s.inspector.as_ref().and_then(|w| w.selected);
        let shown = selected.zip(s.world.as_ref());
        if let Some((pal, world)) = shown {
            let world = &world.contents;
            let grids = grids(&s.remembered.game);
            g.set_details(details_item(&inspector::details(
                self.db,
                world,
                &grids,
                &world.pals[pal],
            )));
        }
        g.set_details_open(shown.is_some());
        // The list also marks the custom Pal in the editor.
        let editing = s.inspector.as_ref().and_then(|w| w.editing.as_ref());
        let edited = editing.zip(s.world.as_ref()).and_then(|(editing, world)| {
            (world.contents.pals[s.save_pals..].iter())
                .position(|pal| editing.is(pal))
                .map(|i| s.save_pals + i)
        });
        let marked = shown.map(|(pal, _)| pal).or(edited);
        g.set_selected(marked.map_or(-1, |pal| pal as i32));
    }
}

impl Window {
    /// Shows a line's container from the top.
    pub(super) fn show(&mut self, key: String) {
        self.shown = key;
        self.view_run += 1;
        self.selected = None;
        self.editing = None;
    }

    /// Finds the Pals that match.
    fn look(&mut self, db: &GameData, world: &WorldContents) {
        self.matches = (world.pals.iter())
            .map(|pal| self.search.matches(db, pal))
            .collect();
    }

    /// After custom Pals changed. The search stays.
    pub(super) fn refresh(
        &mut self,
        db: &GameData,
        world: &WorldContents,
        custom: &[palcalc_app::custom_pals::Container],
    ) {
        self.contents = inspector::Inspector::new(world, custom);
        self.look(db, world);
    }

    fn rows(&self) -> Vec<inspector::Row> {
        self.contents
            .rows(&self.matches, !self.search.is_empty(), &self.folded)
    }
}

fn details_item(d: &Details) -> InspectorDetails {
    let mut about = format!("Level {}", d.level);
    if d.stars > 0 {
        about.push(' ');
        about.push_str(&"★".repeat(d.stars as usize));
    }
    if d.on_expedition {
        about.push_str(" · On Expedition");
    }
    let list = |names: &[String]| -> SharedString {
        if names.is_empty() {
            "None".into()
        } else {
            names.join(", ").into()
        }
    };
    let [hp, attack, defense] = d.ivs.map(|iv| iv.to_string().into());
    let passives = d.passives.iter().map(|p| InspectorPassive {
        name: p.name.as_str().into(),
        rank: p.rank,
        description: p.description.as_str().into(),
    });
    InspectorDetails {
        name: d.name.as_str().into(),
        nickname: d.nickname.as_str().into(),
        picture: portrait(&d.internal_name),
        about: about.into(),
        owner: d.owner.as_str().into(),
        place: d.place.as_str().into(),
        hp,
        attack,
        defense,
        passives: ModelRc::new(VecModel::from_iter(passives)),
        equipped: list(&d.equipped),
        attacks: list(&d.attacks),
    }
}
