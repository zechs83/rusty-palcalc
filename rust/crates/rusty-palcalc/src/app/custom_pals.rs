//! Pals added by hand in the Save Inspector (palcalc-app's `custom_pals` has the rules).
//!
//! The usable ones are the last of the loaded world's Pals, after the save's own
//! (`State::save_pals` of them), so Filters, searches, and the Tools treat them alike.
//! A search that's waiting keeps the world it was added with.

use std::rc::Rc;

use palcalc_app::custom_pals::{
    ATTACK_BOXES, Container, CustomPal, PASSIVE_BOXES, fingerprint, instances, name_error, set_box,
};
use palcalc_app::inspector::{ALL_PALS, custom_key, read_iv};
use palcalc_app::remembered::ordinal_ignore_case;
use palcalc_data::{AttackRef, GameData, PassiveIdx, PassiveRef};
use palcalc_savegame::PalInstance;
use slint::{ComponentHandle, SharedString};

use super::{ConfirmAction, Inner, NameAction, State, TargetDialog, species_rows};
use crate::portraits::portrait;
use crate::{DropItem, Inspector};

/// The Pal in the editor.
#[derive(Clone, PartialEq)]
pub(super) struct Editing {
    pub(super) container: String,
    /// Its place there.
    pub(super) pal: usize,
    /// HP, attack, and defense as typed.
    ivs: [String; 3],
}

impl Editing {
    pub(super) fn is(&self, pal: &PalInstance) -> bool {
        pal.location.container_id == self.container && pal.location.index == self.pal as i32
    }
}

/// The world's containers, by name.
pub(super) fn containers(s: &State) -> &[Container] {
    s.world.as_ref().map_or(&[], |world| {
        s.custom.containers(&world.world_folder.to_string_lossy())
    })
}

/// The custom container on screen.
pub(super) fn shown_container(s: &State) -> Option<&Container> {
    let shown = &s.inspector.as_ref()?.shown;
    containers(s).iter().find(|c| custom_key(&c.name) == *shown)
}

/// The Pal in the editor.
fn edited(s: &State) -> Option<&CustomPal> {
    let editing = s.inspector.as_ref()?.editing.as_ref()?;
    let container = containers(s).iter().find(|c| c.name == editing.container)?;
    container.pals.get(editing.pal)
}

/// Puts the usable custom Pals after the save's own.
pub(super) fn place_pals(db: &GameData, s: &mut State) {
    let pals = instances(db, containers(s));
    s.custom_mark = fingerprint(&pals);
    let Some(world) = &mut s.world else {
        return;
    };
    if world.contents.pals[s.save_pals..] != pals {
        let all = &mut Rc::make_mut(world).contents.pals;
        all.truncate(s.save_pals);
        all.extend(pals);
    }
}

/// The passives in the editor's boxes that the game data has.
pub(super) fn editor_passives(db: &GameData, s: &State) -> [Option<PassiveIdx>; PASSIVE_BOXES] {
    let mut passives = [None; PASSIVE_BOXES];
    let names = edited(s).map_or(&[][..], |pal| pal.passives.as_slice());
    for (passive, name) in passives.iter_mut().zip(names) {
        if let Some(name) = name
            && let PassiveRef::Known(p) = db.standard_passive_by_internal_name(name)
        {
            *passive = Some(p);
        }
    }
    passives
}

/// The names in the editor's boxes: the Pal, the passives, then the attacks. One the game
/// data doesn't have is shown as it's stored.
pub(super) fn editor_names(db: &GameData, s: &State) -> Vec<SharedString> {
    let mut names = vec![SharedString::new(); 1 + PASSIVE_BOXES + ATTACK_BOXES];
    let Some(pal) = edited(s) else {
        return names;
    };
    if let Some(species) = &pal.species {
        names[0] = pal
            .pal(db)
            .map_or(species.as_str(), |p| db.pal(p).name.as_str())
            .into();
    }
    let passives = pal.passives.iter().take(PASSIVE_BOXES).enumerate();
    for (i, name) in passives.filter_map(|(i, p)| Some((i, p.as_ref()?))) {
        names[1 + i] = match db.standard_passive_by_internal_name(name) {
            PassiveRef::Known(p) => db.passive(p).name.as_str().into(),
            _ => name.as_str().into(),
        };
    }
    let attacks = pal.attacks.iter().take(ATTACK_BOXES).enumerate();
    for (i, name) in attacks.filter_map(|(i, a)| Some((i, a.as_ref()?))) {
        names[1 + PASSIVE_BOXES + i] = match db.attack_by_internal_name(name) {
            AttackRef::Known(a) => db.attack(a).name.as_str().into(),
            _ => name.as_str().into(),
        };
    }
    names
}

impl NameAction {
    /// The error for a custom container's name.
    pub(super) fn custom_container_error(s: &State, name: &str, except: Option<usize>) -> String {
        name_error(containers(s), name, except)
    }
}

impl Inner {
    /// Changes the world's containers and shows the result. The rest of the window follows
    /// when the Inspector closes.
    fn change_custom(self: &Rc<Self>, change: impl FnOnce(&mut Vec<Container>)) {
        {
            let mut s = self.state.borrow_mut();
            let s = &mut *s;
            let Some(world) = &s.world else {
                return;
            };
            let folder = world.world_folder.to_string_lossy().into_owned();
            let before = s.custom.containers(&folder);
            let mut after = before.to_vec();
            change(&mut after);
            after.sort_by(|a, b| ordinal_ignore_case(&a.name, &b.name));
            if after == before {
                return;
            }
            s.custom.set_containers(&folder, after);
            s.custom_dirty = true;
            place_pals(self.db, s);
            if let (Some(window), Some(world)) = (&mut s.inspector, &s.world) {
                window.refresh(self.db, &world.contents, s.custom.containers(&folder));
                window.pals_changed = true;
            }
        }
        self.push_inspector();
        self.schedule_save();
    }

    /// Changes the Pal in the editor.
    fn change_edited(self: &Rc<Self>, change: impl FnOnce(&mut CustomPal)) {
        let editing = {
            let s = self.state.borrow();
            s.inspector.as_ref().and_then(|w| w.editing.clone())
        };
        let Some(editing) = editing else {
            return;
        };
        self.change_custom(|containers| {
            let container = containers.iter_mut().find(|c| c.name == editing.container);
            if let Some(pal) = container.and_then(|c| c.pals.get_mut(editing.pal)) {
                change(pal);
            }
        });
    }

    /// Opens a Pal in the editor, or closes it on a second click.
    pub(super) fn edit_custom(&self, container: &str, pal: usize) {
        {
            let mut s = self.state.borrow_mut();
            let made = containers(&s).iter().find(|c| c.name == container);
            let Some(found) = made.and_then(|c| c.pals.get(pal)) else {
                return;
            };
            // (an empty box is 0, so 0 is an empty box)
            let ivs = [found.iv_hp, found.iv_attack, found.iv_defense].map(|iv| match iv {
                0 => String::new(),
                iv => iv.to_string(),
            });
            let Some(window) = &mut s.inspector else {
                return;
            };
            let same = |e: &Editing| e.container == container && e.pal == pal;
            window.selected = None;
            window.editing = if window.editing.as_ref().is_some_and(same) {
                None
            } else {
                Some(Editing {
                    container: container.to_owned(),
                    pal,
                    ivs,
                })
            };
        }
        self.push_editor_ivs();
        self.push_inspector();
    }

    /// A slot of the custom container on screen.
    pub(super) fn custom_slot_clicked(&self, pal: i32) {
        let name = shown_container(&self.state.borrow()).map(|c| c.name.clone());
        if let (Some(name), Ok(pal)) = (name, usize::try_from(pal)) {
            self.edit_custom(&name, pal);
        }
    }

    /// The + slot: a new Pal, open in the editor with the keyboard in its Pal box.
    pub(super) fn add_custom_pal(self: &Rc<Self>) {
        let shown = shown_container(&self.state.borrow()).map(|c| (c.name.clone(), c.pals.len()));
        let Some((name, count)) = shown else {
            return;
        };
        self.change_custom(|containers| {
            if let Some(container) = containers.iter_mut().find(|c| c.name == name) {
                container.pals.push(CustomPal::default());
            }
        });
        self.edit_custom(&name, count);
        let ui = self.ui();
        let g = ui.global::<Inspector>();
        g.set_new_pal_run(g.get_new_pal_run() + 1);
    }

    pub(super) fn remove_custom_pal(self: &Rc<Self>) {
        let editing = match &mut self.state.borrow_mut().inspector {
            Some(window) => window.editing.take(),
            None => None,
        };
        let Some(editing) = editing else {
            return;
        };
        self.change_custom(|containers| {
            let container = containers.iter_mut().find(|c| c.name == editing.container);
            if let Some(container) = container
                && editing.pal < container.pals.len()
            {
                container.pals.remove(editing.pal);
            }
        });
    }

    /// A choice in one of the editor's pickers, or `None` to clear it: the Pal (0), then
    /// the passives, then the attacks.
    pub(super) fn custom_picked(self: &Rc<Self>, which: usize, index: Option<usize>) {
        let name = index.and_then(|i| {
            Some(match which {
                0 => &self.db.pal(self.catalogs.species.get(i)?.pal).internal_name,
                1..=PASSIVE_BOXES => {
                    let passive = self.catalogs.passives.get(i)?.skill;
                    &self.db.passive(passive).internal_name
                }
                _ => {
                    let attack = self.inspector.attacks.get(i)?.skill;
                    &self.db.attack(attack).internal_name
                }
            })
        });
        let name = name.cloned();
        self.change_edited(|pal| match which {
            0 => pal.species = name,
            1..=PASSIVE_BOXES => set_box(&mut pal.passives, which - 1, name),
            _ => set_box(&mut pal.attacks, which - 1 - PASSIVE_BOXES, name),
        });
    }

    /// What one of the editor's pickers lists: not what its other boxes already have.
    pub(super) fn custom_picker_rows(&self, s: &State, which: usize, query: &str) -> Vec<DropItem> {
        if which == 0 {
            return species_rows(&self.catalogs, query, |_| true);
        }
        let Some(pal) = edited(s) else {
            return Vec::new();
        };
        let is_passive = which <= PASSIVE_BOXES;
        let (boxes, at) = if is_passive {
            (&pal.passives, which - 1)
        } else {
            (&pal.attacks, which - 1 - PASSIVE_BOXES)
        };
        let taken = |name: &str| {
            let mut boxes = boxes.iter().enumerate();
            boxes.any(|(i, other)| i != at && other.as_deref() == Some(name))
        };
        let item = |i: usize, label: &str, detail: &str| DropItem {
            index: i as i32,
            label: label.into(),
            detail: detail.into(),
            ..DropItem::default()
        };
        if is_passive {
            (self.catalogs.passives.iter().enumerate())
                .filter(|(_, o)| !taken(&self.db.passive(o.skill).internal_name))
                .filter(|(_, o)| o.matches(query))
                .map(|(i, o)| item(i, &o.name, ""))
                .collect()
        } else {
            (self.inspector.attacks.iter().enumerate())
                .filter(|(_, o)| !taken(&self.db.attack(o.skill).internal_name))
                .filter(|(_, o)| o.matches(query))
                .map(|(i, o)| item(i, &o.name, &o.element))
                .collect()
        }
    }

    pub(super) fn custom_gender_picked(self: &Rc<Self>, index: i32) {
        self.change_edited(|pal| pal.female = index == 1);
    }

    /// An IV box. A number that can't be is pointed out, and the last good one stays.
    pub(super) fn custom_iv_edited(self: &Rc<Self>, which: i32, text: &str) {
        let Ok(which) = usize::try_from(which) else {
            return;
        };
        if let Some(window) = &mut self.state.borrow_mut().inspector
            && let Some(editing) = &mut window.editing
            && let Some(iv) = editing.ivs.get_mut(which)
        {
            text.clone_into(iv);
        }
        if let Ok(iv) = read_iv(text) {
            self.change_edited(|pal| {
                if let Some(place) = pal.iv_mut(which) {
                    *place = iv.unwrap_or(0);
                }
            });
        }
        self.push_editor();
    }

    // --- Containers ---

    pub(super) fn new_custom_container(self: &Rc<Self>) {
        self.state.borrow_mut().dialog = TargetDialog::Name {
            title: "New Custom Container".into(),
            text: String::new(),
            action: NameAction::NewCustomContainer,
        };
        self.push_target();
    }

    pub(super) fn rename_custom_container(self: &Rc<Self>) {
        self.with_shown_container(|i, container| TargetDialog::Name {
            title: "Rename Custom Container".into(),
            text: container.name.clone(),
            action: NameAction::RenameCustomContainer(i),
        });
    }

    pub(super) fn delete_custom_container(self: &Rc<Self>) {
        self.with_shown_container(|i, container| TargetDialog::Confirm {
            title: format!("Delete custom container '{}'?", container.name),
            message: match container.pals.len() {
                0 => "It's empty.".into(),
                1 => "The Pal in it is deleted too. Your save isn't changed.".into(),
                n => format!("The {n} Pals in it are deleted too. Your save isn't changed."),
            },
            label: "Delete".into(),
            action: ConfirmAction::DeleteCustomContainer(i),
        });
    }

    fn with_shown_container(
        self: &Rc<Self>,
        dialog: impl FnOnce(usize, &Container) -> TargetDialog,
    ) {
        {
            let mut s = self.state.borrow_mut();
            let Some(shown) = shown_container(&s) else {
                return;
            };
            let at = containers(&s).iter().position(|c| c.name == shown.name);
            s.dialog = dialog(at.unwrap_or_default(), shown);
        }
        self.push_target();
    }

    /// A new container opens, ready for its first Pal.
    pub(super) fn add_custom_container(self: &Rc<Self>, name: &str) {
        let name = name.trim().to_owned();
        self.show_custom_container(&name);
        self.change_custom(|containers| {
            containers.push(Container {
                name,
                pals: Vec::new(),
            });
        });
    }

    pub(super) fn apply_container_name(self: &Rc<Self>, index: usize, name: &str) {
        let name = name.trim();
        let old = containers(&self.state.borrow())
            .get(index)
            .map(|c| c.name.clone());
        let Some(old) = old else {
            return;
        };
        let editing = match &mut self.state.borrow_mut().inspector {
            Some(window) => window.editing.take_if(|e| e.container == old),
            None => None,
        };
        self.show_custom_container(name);
        if let Some(window) = &mut self.state.borrow_mut().inspector {
            window.editing = editing.map(|e| Editing {
                container: name.to_owned(),
                ..e
            });
        }
        self.change_custom(|containers| {
            if let Some(container) = containers.get_mut(index) {
                name.clone_into(&mut container.name);
            }
        });
    }

    pub(super) fn remove_custom_container(self: &Rc<Self>, index: usize) {
        if let Some(window) = &mut self.state.borrow_mut().inspector {
            window.show(ALL_PALS.into());
        }
        self.change_custom(|containers| {
            if index < containers.len() {
                containers.remove(index);
            }
        });
    }

    fn show_custom_container(&self, name: &str) {
        if let Some(window) = &mut self.state.borrow_mut().inspector {
            window.show(custom_key(name));
        }
    }

    // --- Showing ---

    /// The boxes people type in, only when another Pal is opened.
    fn push_editor_ivs(&self) {
        let s = self.state.borrow();
        let editing = s.inspector.as_ref().and_then(|w| w.editing.as_ref());
        let [hp, attack, defense] = editing.map(|e| e.ivs.clone()).unwrap_or_default();
        drop(s);
        let ui = self.ui();
        let g = ui.global::<Inspector>();
        g.set_own_iv_hp(hp.into());
        g.set_own_iv_attack(attack.into());
        g.set_own_iv_defense(defense.into());
    }

    /// The editor, apart from its pickers' names (`editor_names`).
    pub(super) fn push_editor(&self) {
        let ui = self.ui();
        let g = ui.global::<Inspector>();
        let s = self.state.borrow();
        let editing = s.inspector.as_ref().and_then(|w| w.editing.as_ref());
        let (Some(pal), Some(editing)) = (edited(&s), editing) else {
            g.set_editor_open(false);
            g.set_editing(-1);
            return;
        };
        let bad_iv = editing.ivs.iter().any(|iv| read_iv(iv).is_err());
        let species = pal.pal(self.db);
        let note = match (&pal.species, species) {
            _ if bad_iv => "IVs go from 0 to 100.",
            (None, _) => "Choose a Pal to use this one in searches.",
            (Some(_), None) => {
                "The game data doesn't have this Pal, so it isn't used. Choose another."
            }
            _ => "",
        };
        g.set_editor_note(note.into());
        g.set_editor_picture(species.map_or_else(slint::Image::default, |p| {
            portrait(&self.db.pal(p).internal_name)
        }));
        g.set_editor_container(editing.container.as_str().into());
        g.set_own_gender(i32::from(pal.female));
        let here = shown_container(&s).is_some_and(|c| c.name == editing.container);
        g.set_editing(if here { editing.pal as i32 } else { -1 });
        g.set_editor_open(true);
    }
}
