//! Making, listing, and removing blank saves (palcalc-app's `blank_saves` has the rules).

use std::rc::Rc;

use palcalc_app::blank_saves::{name_of, path};
use palcalc_app::load_save::{SaveChoice, save_choices};
use palcalc_app::navigation;
use palcalc_app::remembered::{ordinal_ignore_case, same_path};
use palcalc_app::saves::DetectedSave;
use palcalc_savegame::LoadedWorld;

use super::{ConfirmAction, Inner, NameAction, State, TargetDialog};

pub(super) fn is_blank(world: &LoadedWorld) -> bool {
    name_of(&world.world_folder.to_string_lossy()).is_some()
}

/// The save dropdown, with every blank save after the saves found on this computer.
pub(super) fn choices(s: &State) -> (Vec<SaveChoice>, Option<usize>) {
    let mut found = s.detected.clone();
    found.extend(s.custom.blank_saves.iter().map(|name| DetectedSave {
        world_folder: path(name),
        game_pass: false,
        label: name.clone(),
        last_modified: None,
    }));
    let remembered = &s.remembered;
    save_choices(&remembered.recent_saves, &found, &remembered.save_path)
}

pub(super) fn counts_line(pals: usize) -> String {
    match pals {
        0 => "No Pals added yet".into(),
        1 => "1 Pal added".into(),
        n => format!("{n} Pals added"),
    }
}

impl Inner {
    /// Another save can't be loaded while a search needs this one.
    fn can_change_save(&self) -> bool {
        let s = self.state.borrow();
        !s.loading && s.running.is_none()
    }

    pub(super) fn new_blank_save(self: &Rc<Self>) {
        if !self.can_change_save() {
            return;
        }
        self.state.borrow_mut().dialog = TargetDialog::Name {
            title: "New Blank Save".into(),
            text: String::new(),
            action: NameAction::NewBlankSave,
        };
        self.push_target();
    }

    /// Adds it and loads it.
    pub(super) fn add_blank_save(self: &Rc<Self>, name: &str) {
        if !self.can_change_save() {
            return;
        }
        let name = name.trim();
        {
            let mut s = self.state.borrow_mut();
            let names = &mut s.custom.blank_saves;
            names.push(name.to_owned());
            names.sort_by(|a, b| ordinal_ignore_case(a, b));
            s.custom_dirty = true;
            s.remembered.save_path = path(name);
        }
        self.start_load();
        self.schedule_save();
    }

    pub(super) fn ask_remove_blank_save(self: &Rc<Self>) {
        if !self.can_change_save() {
            return;
        }
        {
            let mut s = self.state.borrow_mut();
            let Some(world) = s.world.clone().filter(|w| is_blank(w)) else {
                return;
            };
            s.dialog = TargetDialog::Confirm {
                title: format!("Remove blank save '{}'?", world.world_name),
                message: "The Pals you added to it, and any breeding paths found with them, are deleted too. Your Target Pals are kept.".into(),
                label: "Remove".into(),
                action: ConfirmAction::RemoveBlankSave,
            };
        }
        self.push_target();
    }

    /// Removes the blank save on screen, with everything kept for it.
    pub(super) fn remove_blank_save(self: &Rc<Self>) {
        if self.can_change_save() {
            let mut s = self.state.borrow_mut();
            let s = &mut *s;
            let Some(world) = s.world.clone().filter(|w| is_blank(w)) else {
                return;
            };
            let folder = path(&world.world_name);
            Self::unload(s);
            s.custom.set_containers(&folder, Vec::new());
            s.custom.blank_saves.retain(|n| *n != world.world_name);
            s.custom_dirty = true;
            s.paths.cards.retain(|_, p| p.world_folder != folder);
            s.paths_dirty = true;
            let remembered = &mut s.remembered;
            remembered
                .recent_saves
                .retain(|e| !same_path(e.path.as_deref().unwrap_or_default(), &folder));
            remembered.save_path.clear();
            s.show_other_tabs = navigation::show_other_tabs(s.show_other_tabs, false, false);
            s.tab = navigation::allowed_tab(s.tab, s.show_other_tabs);
        }
        self.mark_settings();
        self.push();
        self.push_rows();
        self.push_filters();
        self.push_target();
    }
}
