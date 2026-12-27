//! The Breeding Dashboard & Tree workspace (C# `TargetPalListViewModel`,
//! `SavedTargetPalViewModel`, and `MainWindowViewModel.ResetSettingsToDefaults`):
//! the Target Pals cards, their labels, and putting every setting back to its default.
//!
//! Cards are saved in `data/targets.json`. Which card is selected, and each card's last
//! search, stay in memory for this session only. At launch no card is selected, so the
//! shared Target editor still starts empty.

use palcalc_data::{AttackIdx, GameData, Gender, PalIdx, PassiveIdx};

use crate::filters;
use crate::remembered::{
    GameSettingsBoxes, Remembered, SavedTarget, SolverBoxes, SurgeryChoices, TargetGender,
    TargetGroup,
};
use crate::target::{Catalogs, Slot, TargetEditor, passive_name, validate_name};

/// Empty-tree title on the dashboard (C# `BreedingTreeViewModel.EmptyTitle`).
pub const EMPTY_TITLE: &str = "No breeding path yet";
/// Empty-tree message (C# `BreedingTreeViewModel.EmptyMessage`).
pub const EMPTY_MESSAGE: &str = "Pick a Target Pal on the right and press Run. The fastest path opens here when the search finishes.";
/// Shown after the card that owned a running search is deleted.
pub const SEARCH_STOPPED_DELETED: &str = "Search stopped because its Target Pal was deleted.";

/// What a card says while its search runs or waits.
pub const SEARCHING: &str = "Searching";
pub const WAITING_CARD: &str = "Waiting";

/// How a card's last search ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ended {
    /// With paths, or there was no search yet.
    #[default]
    Fine,
    Canceled,
    NoPath,
    Error,
}

impl Ended {
    /// What the card says about it. Empty when there's nothing to point out.
    pub fn label(self) -> &'static str {
        match self {
            Ended::Fine => "",
            Ended::Canceled => "Canceled",
            Ended::NoPath => "No path found",
            Ended::Error => "Stopped by an error",
        }
    }
}

pub const CLOSE_TITLE: &str = "Close Rusty PalCalc?";
pub const CLOSE_CONFIRM: &str = "Close";

/// Asked when closing with a search running and `waiting` more in the queue.
pub fn close_message(waiting: usize) -> String {
    match waiting {
        0 => "A search is still running. Closing stops it.".to_owned(),
        1 => "A search is still running and 1 more is waiting. Closing stops them, and the queue isn't saved.".to_owned(),
        n => format!("A search is still running and {n} more are waiting. Closing stops them, and the queue isn't saved."),
    }
}

/// `state`, and whether the card was changed after its search was added.
pub fn edited_since(state: &str, edited: bool) -> String {
    if edited {
        format!("{state} (edited since)")
    } else {
        state.to_owned()
    }
}

pub const RESET_TITLE: &str = "Reset all settings?";
pub const RESET_MESSAGE: &str = "This puts Game Settings, the solver and surgery settings, Filters (containers, allowed Pals, and guild and player checks), and Start here next time back to their defaults.\n\nYour Target Pals, their breeding paths, your Passive Skill Presets, and your recent saves are kept.";
pub const RESET_CONFIRM: &str = "Reset settings";

/// One card in the Target Pals list. A card can lose its species without being removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetPalCard {
    pub id: String,
    pub pal: Option<PalIdx>,
    /// Kept so a card whose species was cleared can still name what it used to be.
    pub species_internal: String,
    pub gender: TargetGender,
    pub required: Vec<PassiveIdx>,
    pub optional: Vec<PassiveIdx>,
    pub attacks: Vec<AttackIdx>,
    pub iv_hp: i32,
    pub iv_attack: i32,
    pub iv_defense: i32,
}

/// What one card shows in the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardView {
    pub id: String,
    pub species_name: String,
    pub passives_summary: String,
    pub initials: String,
    pub selected: bool,
}

/// One line of the Target Pals list, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListRow {
    /// A group's heading; `None` is the one over the cards in no group, which is only
    /// there when there are groups.
    Heading {
        group: Option<usize>,
        cards: usize,
    },
    Card {
        index: usize,
        group: Option<usize>,
    },
}

/// The in-memory Target Pals list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetPals {
    pub cards: Vec<TargetPalCard>,
    /// Index of the open card, or none (launch, after New, or an empty list).
    pub selected: Option<usize>,
    /// Cards in none of them come first. The original has no groups.
    pub groups: Vec<TargetGroup>,
    next_id: u64,
}

impl Default for TargetPals {
    fn default() -> Self {
        TargetPals {
            cards: Vec::new(),
            selected: None,
            groups: Vec::new(),
            next_id: 1,
        }
    }
}

impl TargetPals {
    /// Puts saved cards back. Nothing is selected and the editor is left alone
    /// (C# `TargetPalListViewModel.Restore`).
    pub fn restore(db: &GameData, saved: &[SavedTarget]) -> TargetPals {
        let mut list = TargetPals::default();
        for target in saved {
            if list.cards.iter().any(|c| c.id == target.id) {
                continue;
            }
            list.cards.push(card_from_saved(db, target));
        }
        // New cards count on from the highest saved counter id, so a restart doesn't
        // hand out an id a saved card already has. Other ids (older GUIDs) can't clash
        // with a counter often; `new_id` skips any that do.
        let highest = list
            .cards
            .iter()
            .filter_map(|c| u64::from_str_radix(&c.id, 16).ok())
            .max()
            .unwrap_or(0);
        list.next_id = list.next_id.max(highest.saturating_add(1));
        list
    }

    /// Puts the saved groups back, after [`Self::restore`]. Cards that are gone are left
    /// out, and a card two groups claim stays in the first.
    pub fn restore_groups(&mut self, saved: &[TargetGroup]) {
        self.groups.clear();
        for group in saved {
            let names = self.groups.iter().map(|g| g.name.as_str());
            if !validate_name(names, "group", &group.name, None).is_empty() {
                continue;
            }
            let mut cards = group.cards.clone();
            cards
                .retain(|id| self.cards.iter().any(|c| c.id == *id) && self.group_of(id).is_none());
            self.groups.push(TargetGroup {
                name: group.name.trim().to_owned(),
                collapsed: group.collapsed,
                cards,
            });
        }
    }

    /// The group a card is in.
    pub fn group_of(&self, id: &str) -> Option<usize> {
        self.groups
            .iter()
            .position(|g| g.cards.iter().any(|c| c == id))
    }

    /// The cards of one group, or of none, by index.
    pub fn cards_in(&self, group: Option<usize>) -> Vec<usize> {
        (0..self.cards.len())
            .filter(|&i| self.group_of(&self.cards[i].id) == group)
            .collect()
    }

    /// Every card in the order the list shows them, collapsed groups included.
    pub fn in_shown_order(&self) -> Vec<usize> {
        let groups = std::iter::once(None).chain((0..self.groups.len()).map(Some));
        groups.flat_map(|group| self.cards_in(group)).collect()
    }

    pub fn rows(&self) -> Vec<ListRow> {
        let mut rows = Vec::new();
        for group in std::iter::once(None).chain((0..self.groups.len()).map(Some)) {
            let cards = self.cards_in(group);
            if !self.groups.is_empty() {
                rows.push(ListRow::Heading {
                    group,
                    cards: cards.len(),
                });
            }
            if !group.is_some_and(|g| self.groups[g].collapsed) {
                rows.extend(cards.iter().map(|&index| ListRow::Card { index, group }));
            }
        }
        rows
    }

    /// Moves a card into a group, or out of every group. `false` when nothing changed.
    pub fn move_to_group(&mut self, index: usize, group: Option<usize>) -> bool {
        let Some(id) = self.cards.get(index).map(|c| c.id.clone()) else {
            return false;
        };
        if self.group_of(&id) == group || group.is_some_and(|g| g >= self.groups.len()) {
            return false;
        }
        self.leave_groups(&id);
        if let Some(group) = group {
            self.groups[group].cards.push(id);
        }
        true
    }

    fn leave_groups(&mut self, id: &str) {
        for group in &mut self.groups {
            group.cards.retain(|c| c != id);
        }
    }

    /// Adds a group at the end, with one card in it when given. The name must have passed
    /// [`Self::group_name_error`].
    pub fn add_group(&mut self, name: &str, card: Option<usize>) {
        self.groups.push(TargetGroup {
            name: name.trim().to_owned(),
            ..TargetGroup::default()
        });
        if let Some(card) = card {
            self.move_to_group(card, Some(self.groups.len() - 1));
        }
    }

    /// Why a group can't have this name; empty when it can. `except`: the group being renamed.
    pub fn group_name_error(&self, name: &str, except: Option<usize>) -> String {
        let names = self.groups.iter().map(|g| g.name.as_str());
        validate_name(names, "group", name, except)
    }

    /// Cards that still have a species, in list order, for `targets.json`.
    pub fn saved_targets(&self) -> Vec<SavedTarget> {
        self.cards.iter().filter_map(card_to_saved).collect()
    }

    pub fn selected_card(&self) -> Option<&TargetPalCard> {
        self.selected.and_then(|i| self.cards.get(i))
    }

    fn new_id(&mut self) -> String {
        // C# uses Guid.NewGuid().ToString("N"): 32 hex digits. The value itself is
        // only a key; a counter is enough and stays the same across a test run. It
        // must never match a card already in the list (restored ones included):
        // cards share search results by id, and loading drops a repeated id.
        loop {
            let id = format!("{:032x}", self.next_id);
            self.next_id += 1;
            if !self.cards.iter().any(|c| c.id == id) {
                return id;
            }
        }
    }

    /// Writes the editor onto the open card, if there is one.
    pub fn remember_current(&mut self, db: &GameData, editor: &TargetEditor, catalogs: &Catalogs) {
        let Some(i) = self.selected else {
            return;
        };
        let id = self.cards[i].id.clone();
        self.cards[i] = capture_card(db, editor, catalogs, id);
    }

    /// First species pick with no card selected starts a card (C# `OnTargetChanged`).
    /// While a card is open, editor changes rewrite that card in place.
    pub fn editor_changed(&mut self, db: &GameData, editor: &TargetEditor, catalogs: &Catalogs) {
        if self.selected.is_some() {
            self.remember_current(db, editor, catalogs);
            return;
        }
        if editor.species.is_some() {
            self.add_from_editor(db, editor, catalogs);
        }
    }

    fn add_from_editor(&mut self, db: &GameData, editor: &TargetEditor, catalogs: &Catalogs) {
        let id = self.new_id();
        self.cards.push(capture_card(db, editor, catalogs, id));
        self.selected = Some(self.cards.len() - 1);
    }

    /// C# `New`: keep the open card, clear the editor, leave a running search alone.
    /// Returns true when the visible search session should be cleared.
    pub fn new_target(
        &mut self,
        db: &GameData,
        editor: &mut TargetEditor,
        catalogs: &Catalogs,
    ) -> bool {
        self.remember_current(db, editor, catalogs);
        if self.selected.is_none() && editor.species.is_some() {
            self.add_from_editor(db, editor, catalogs);
        }
        self.selected = None;
        editor.reset();
        true
    }

    /// C# `Select`. Same card is a no-op. Returns true when the editor and session
    /// should be loaded from the card.
    pub fn select(
        &mut self,
        db: &GameData,
        index: usize,
        editor: &mut TargetEditor,
        catalogs: &Catalogs,
    ) -> bool {
        if index >= self.cards.len() || self.selected == Some(index) {
            return false;
        }
        self.remember_current(db, editor, catalogs);
        self.selected = Some(index);
        apply_card(editor, catalogs, &self.cards[index]);
        true
    }

    /// C# `Delete`. Stopping the card's search is up to the caller.
    pub fn delete(
        &mut self,
        index: usize,
        editor: &mut TargetEditor,
        catalogs: &Catalogs,
    ) -> DeleteResult {
        if index >= self.cards.len() {
            return DeleteResult {
                load_selected: false,
                cleared_editor: false,
            };
        }
        let was_selected = self.selected == Some(index);
        // The next card to open: the one after it in its group, or else the one before.
        let id = self.cards[index].id.clone();
        let group = self.cards_in(self.group_of(&id));
        let place = group.iter().position(|&i| i == index);
        let neighbor = place.and_then(|p| {
            let near = group.get(p + 1).or_else(|| group.get(p.checked_sub(1)?));
            near.map(|&i| if i > index { i - 1 } else { i })
        });
        self.leave_groups(&id);
        self.cards.remove(index);
        if let Some(sel) = self.selected {
            if sel > index {
                self.selected = Some(sel - 1);
            } else if sel == index {
                self.selected = None;
            }
        }
        let mut load_selected = false;
        let mut cleared_editor = false;
        if was_selected {
            if self.cards.is_empty() {
                editor.reset();
                cleared_editor = true;
            } else {
                let neighbor = neighbor.unwrap_or_else(|| index.min(self.cards.len() - 1));
                self.selected = Some(neighbor);
                apply_card(editor, catalogs, &self.cards[neighbor]);
                load_selected = true;
            }
        }
        DeleteResult {
            load_selected,
            cleared_editor,
        }
    }

    /// Before a search is added: make sure the editor has a card, brought up to date
    /// (C# `EnsureCardForCurrentTarget`). `None` without a Pal.
    pub fn card_for_editor(
        &mut self,
        db: &GameData,
        editor: &TargetEditor,
        catalogs: &Catalogs,
    ) -> Option<TargetPalCard> {
        editor.species?;
        if self.selected.is_none() {
            self.add_from_editor(db, editor, catalogs);
        } else {
            self.remember_current(db, editor, catalogs);
        }
        self.selected_card().cloned()
    }
}

/// What `delete` did, so the window can reload a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeleteResult {
    pub load_selected: bool,
    pub cleared_editor: bool,
}

/// Labels for one card (C# `SavedTargetPalViewModel.RefreshDisplay`).
pub fn card_view(db: &GameData, card: &TargetPalCard, selected: bool) -> CardView {
    let species_name = species_name(db, card);
    CardView {
        id: card.id.clone(),
        initials: initials(&species_name, Some(card.species_internal.as_str())),
        species_name,
        passives_summary: passives_summary(db, card),
        selected,
    }
}

/// The name a card goes by, also in the queue and while it's searched for.
pub fn species_name(db: &GameData, card: &TargetPalCard) -> String {
    match card.pal {
        Some(pal) => {
            let p = db.pal(pal);
            if !p.name.trim().is_empty() {
                p.name.clone()
            } else if !p.internal_name.trim().is_empty() {
                p.internal_name.clone()
            } else {
                "Unknown pal".into()
            }
        }
        None if card.species_internal.trim().is_empty() => "No species yet".into(),
        None => card.species_internal.clone(),
    }
}

fn passives_summary(db: &GameData, card: &TargetPalCard) -> String {
    let names: Vec<String> = card
        .required
        .iter()
        .chain(card.optional.iter())
        .map(|&p| passive_name(db, p))
        .filter(|n| !n.is_empty())
        .collect();
    let mut text = if !names.is_empty() {
        format!("Passives: {}", names.join(", "))
    } else if let Some(ivs) = iv_hint(card.iv_hp, card.iv_attack, card.iv_defense) {
        format!("No passives · {ivs}")
    } else {
        "No passives".into()
    };
    let attacks: Vec<String> = card
        .attacks
        .iter()
        .map(|&a| attack_name(db, a))
        .filter(|n| !n.is_empty())
        .collect();
    if !attacks.is_empty() {
        text.push_str(" · Attacks: ");
        text.push_str(&attacks.join(", "));
    }
    text
}

fn attack_name(db: &GameData, skill: AttackIdx) -> String {
    let a = db.attack(skill);
    if a.name.trim().is_empty() {
        a.internal_name.clone()
    } else {
        a.name.clone()
    }
}

fn iv_hint(hp: i32, attack: i32, defense: i32) -> Option<String> {
    let mut parts = Vec::new();
    if hp > 0 {
        parts.push(format!("HP {hp}"));
    }
    if attack > 0 {
        parts.push(format!("Attack {attack}"));
    }
    if defense > 0 {
        parts.push(format!("Defense {defense}"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("IVs {}", parts.join(", ")))
    }
}

/// C# `PalIconLookup.Initials`: one word → first letter; two or more → first two initials.
pub fn initials(display_name: &str, internal_name: Option<&str>) -> String {
    let source = if display_name.trim().is_empty() {
        internal_name.unwrap_or("")
    } else {
        display_name
    };
    if source.trim().is_empty() {
        return "?".into();
    }
    let words: Vec<&str> = source
        .split([' ', '-', '_'])
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        return "?".into();
    }
    if words.len() == 1 {
        return words[0]
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".into());
    }
    let a = words[0].chars().next().unwrap_or('?').to_uppercase();
    let b = words[1].chars().next().unwrap_or('?').to_uppercase();
    format!("{a}{b}")
}

/// Snapshot of the editor for a card (C# `CaptureSnapshot`). Invalid IV text stores 0.
pub fn capture_card(
    db: &GameData,
    editor: &TargetEditor,
    catalogs: &Catalogs,
    id: String,
) -> TargetPalCard {
    let pal = editor.species;
    let species_internal = pal
        .map(|p| db.pal(p).internal_name.clone())
        .unwrap_or_default();
    TargetPalCard {
        id,
        pal,
        species_internal,
        gender: gender_of(editor.gender),
        required: editor.required_passives(catalogs),
        optional: editor.optional_passives(catalogs),
        attacks: editor.selected_attacks(catalogs),
        iv_hp: iv_or_zero(&editor.min_hp),
        iv_attack: iv_or_zero(&editor.min_attack),
        iv_defense: iv_or_zero(&editor.min_defense),
    }
}

/// Loads a card into the shared editor (C# `ApplySnapshot`).
pub fn apply_card(editor: &mut TargetEditor, catalogs: &Catalogs, card: &TargetPalCard) {
    editor.reset();
    editor.gender = match card.gender {
        TargetGender::Male => Gender::Male,
        TargetGender::Female => Gender::Female,
        TargetGender::Any => Gender::Wildcard,
    };
    editor.min_hp = iv_text(card.iv_hp);
    editor.min_attack = iv_text(card.iv_attack);
    editor.min_defense = iv_text(card.iv_defense);
    fill_passive(&mut editor.required, catalogs, &card.required);
    fill_passive(&mut editor.optional, catalogs, &card.optional);
    fill_attacks(editor, catalogs, &card.attacks);
    if let Some(pal) = card.pal {
        editor.species = Some(pal);
        if let Some(i) = catalogs.species_index(pal) {
            editor.species_query = catalogs.species[i].display.clone();
        }
    }
}

fn fill_passive(slots: &mut [Slot; 4], catalogs: &Catalogs, skills: &[PassiveIdx]) {
    let mut i = 0;
    for &skill in skills {
        if i >= slots.len() {
            break;
        }
        if let Some(index) = catalogs.passive_index(skill) {
            slots[i].selected = Some(index);
            slots[i].query = catalogs.passives[index].name.clone();
            i += 1;
        }
    }
}

fn fill_attacks(editor: &mut TargetEditor, catalogs: &Catalogs, skills: &[AttackIdx]) {
    let mut i = 0;
    for &skill in skills {
        if i >= editor.attacks.len() {
            break;
        }
        if let Some(index) = catalogs.attack_index(skill) {
            editor.attacks[i].selected = Some(index);
            editor.attacks[i].query = catalogs.attacks[index].name.clone();
            i += 1;
        }
    }
}

fn iv_or_zero(text: &str) -> i32 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    trimmed
        .parse::<i32>()
        .ok()
        .filter(|v| (0..=100).contains(v))
        .unwrap_or(0)
}

fn iv_text(value: i32) -> String {
    if value <= 0 {
        String::new()
    } else {
        value.to_string()
    }
}

fn gender_of(gender: Gender) -> TargetGender {
    match gender {
        Gender::Male => TargetGender::Male,
        Gender::Female => TargetGender::Female,
        _ => TargetGender::Any,
    }
}

fn card_from_saved(db: &GameData, target: &SavedTarget) -> TargetPalCard {
    TargetPalCard {
        id: target.id.clone(),
        pal: Some(target.pal),
        species_internal: db.pal(target.pal).internal_name.clone(),
        gender: target.gender,
        required: target.required.clone(),
        optional: target.optional.clone(),
        attacks: target.attacks.clone(),
        iv_hp: target.iv_hp,
        iv_attack: target.iv_attack,
        iv_defense: target.iv_defense,
    }
}

fn card_to_saved(card: &TargetPalCard) -> Option<SavedTarget> {
    Some(SavedTarget {
        id: card.id.clone(),
        pal: card.pal?,
        gender: card.gender,
        required: card.required.clone(),
        optional: card.optional.clone(),
        attacks: card.attacks.clone(),
        iv_hp: card.iv_hp,
        iv_attack: card.iv_attack,
        iv_defense: card.iv_defense,
    })
}

/// C# `MainWindowViewModel.ResetSettingsToDefaults`. Target Pals, presets, the loaded
/// save, recent saves, and the Target editor stay as they are.
pub fn reset_all_settings(db: &GameData, remembered: &mut Remembered) {
    remembered.game = GameSettingsBoxes::default();
    // Solver steps first: lowering breeding steps never bumps it, so the default sticks.
    remembered.solver = SolverBoxes::default();
    remembered.surgery = SurgeryChoices::new(db);
    filters::reset_to_defaults(db, &mut remembered.filters);
    remembered.start_on_dashboard = false;
    remembered.group_passives = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Five cards with ids a to e: a and d in no group, b and e in Combat, c in Workers.
    fn grouped() -> TargetPals {
        let mut list = TargetPals::default();
        for id in ["a", "b", "c", "d", "e"] {
            list.cards.push(TargetPalCard {
                id: id.into(),
                pal: None,
                species_internal: String::new(),
                gender: TargetGender::Any,
                required: Vec::new(),
                optional: Vec::new(),
                attacks: Vec::new(),
                iv_hp: 0,
                iv_attack: 0,
                iv_defense: 0,
            });
        }
        list.add_group(" Combat ", Some(4));
        assert!(list.move_to_group(1, Some(0)));
        list.add_group("Workers", Some(2));
        list
    }

    #[test]
    fn groups_come_after_the_other_cards() {
        let mut list = grouped();
        let (none, combat, workers) = (None, Some(0), Some(1));
        let card = |index, group| ListRow::Card { index, group };
        let heading = |group, cards| ListRow::Heading { group, cards };
        assert_eq!(list.in_shown_order(), [0, 3, 1, 4, 2]);
        list.groups[0].collapsed = true;
        let shown = [
            heading(none, 2),
            card(0, none),
            card(3, none),
            heading(combat, 2),
            heading(workers, 1),
            card(2, workers),
        ];
        assert_eq!(list.rows(), shown);
        assert_eq!(list.in_shown_order(), [0, 3, 1, 4, 2]);
        // Nothing to move, or nowhere to move it.
        assert!(!list.move_to_group(1, combat));
        assert!(!list.move_to_group(0, none));
        assert!(!list.move_to_group(0, Some(7)));
        assert!(!list.move_to_group(9, combat));
        assert!(list.move_to_group(1, none));
        assert_eq!(list.in_shown_order(), [0, 1, 3, 4, 2]);
        // Without groups there are no headings.
        list.groups.clear();
        assert!(
            list.rows()
                .iter()
                .all(|r| matches!(r, ListRow::Card { .. }))
        );
    }

    #[test]
    fn group_names_differ() {
        let list = grouped();
        assert_eq!(list.groups[0].name, "Combat");
        assert!(!list.group_name_error(" ", None).is_empty());
        assert!(!list.group_name_error("combat", None).is_empty());
        assert!(list.group_name_error("combat", Some(0)).is_empty());
        assert!(!list.group_name_error("combat", Some(1)).is_empty());
        assert!(list.group_name_error("Mounts", None).is_empty());
    }

    #[test]
    fn deleting_opens_the_next_card_of_the_group() {
        let catalogs = Catalogs::new(GameData::embedded());
        for (delete, opens) in [(1, "e"), (4, "b"), (0, "d"), (3, "a"), (2, "d")] {
            let mut list = grouped();
            list.selected = Some(delete);
            list.delete(delete, &mut TargetEditor::default(), &catalogs);
            assert_eq!(list.selected_card().unwrap().id, opens, "{delete}");
            assert_eq!(list.in_shown_order().len(), 4);
            assert_eq!(
                list.groups.iter().map(|g| g.cards.len()).sum::<usize>(),
                if delete == 0 || delete == 3 { 3 } else { 2 }
            );
        }
    }

    #[test]
    fn damaged_groups_are_put_right() {
        let mut list = grouped();
        let group = |name: &str, cards: &[&str]| TargetGroup {
            name: name.into(),
            collapsed: true,
            cards: cards.iter().map(|&c| c.into()).collect(),
        };
        list.restore_groups(&[
            group(" Combat", &["b", "gone"]),
            group("", &["a"]),
            group("COMBAT", &["c"]),
            group("Workers", &["b", "d"]),
        ]);
        let mut want = [group("Combat", &["b"]), group("Workers", &["d"])];
        assert_eq!(list.groups, want);
        want[1].collapsed = false;
        list.restore_groups(&want);
        assert_eq!(list.groups, want);
    }

    #[test]
    fn groups_are_saved_with_the_cards() {
        let db = GameData::embedded();
        let mut remembered = Remembered::new(db);
        assert!(!remembered.capture_targets(db).to_json().contains("groups"));
        remembered.target_groups = grouped().groups;
        remembered.target_groups[1].collapsed = true;
        let text = remembered.capture_targets(db).to_json();
        let read =
            crate::files::TargetPalsFile::from_json(&crate::json::parse(text.as_bytes()).unwrap());
        let mut again = Remembered::new(db);
        again.restore(
            db,
            &Default::default(),
            &read.unwrap().unwrap(),
            &Default::default(),
        );
        assert_eq!(again.target_groups, remembered.target_groups);
    }
    use crate::remembered::Remembered;
    use palcalc_data::GameData;

    fn catalogs() -> (&'static GameData, Catalogs) {
        let db = GameData::embedded();
        let catalogs = Catalogs::new(db);
        (db, catalogs)
    }

    fn lamball(catalogs: &Catalogs) -> usize {
        catalogs
            .species
            .iter()
            .position(|s| s.name == "Lamball")
            .expect("Lamball")
    }

    fn cattiva(catalogs: &Catalogs) -> usize {
        catalogs
            .species
            .iter()
            .position(|s| s.name == "Cattiva")
            .expect("Cattiva")
    }

    #[test]
    fn picking_a_species_adds_a_card_and_new_keeps_it() {
        let (db, catalogs) = catalogs();
        let mut list = TargetPals::default();
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, lamball(&catalogs));
        list.editor_changed(db, &editor, &catalogs);
        assert_eq!(list.cards.len(), 1);
        assert_eq!(list.selected, Some(0));
        let view = card_view(db, &list.cards[0], true);
        assert_eq!(view.species_name, "Lamball");
        assert_eq!(view.passives_summary, "No passives");
        assert_eq!(view.initials, "L");

        list.new_target(db, &mut editor, &catalogs);
        assert_eq!(list.cards.len(), 1);
        assert_eq!(list.selected, None);
        assert!(editor.species.is_none());
    }

    #[test]
    fn restore_selects_nothing() {
        let (db, catalogs) = catalogs();
        let pal = catalogs.species[lamball(&catalogs)].pal;
        let saved = SavedTarget {
            id: "abc".into(),
            pal,
            gender: TargetGender::Any,
            required: vec![],
            optional: vec![],
            attacks: vec![],
            iv_hp: 0,
            iv_attack: 0,
            iv_defense: 0,
        };
        let list = TargetPals::restore(db, &[saved]);
        assert_eq!(list.cards.len(), 1);
        assert_eq!(list.selected, None);
        assert_eq!(card_view(db, &list.cards[0], false).species_name, "Lamball");
    }

    #[test]
    fn a_new_card_after_a_restart_gets_its_own_id() {
        let (db, catalogs) = catalogs();
        // A first launch makes one card and saves it.
        let mut first = TargetPals::default();
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, lamball(&catalogs));
        first.editor_changed(db, &editor, &catalogs);
        let saved = first.saved_targets();
        assert_eq!(saved.len(), 1);

        // After a restart that card comes back, and a new one is made.
        let mut list = TargetPals::restore(db, &saved);
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, cattiva(&catalogs));
        list.editor_changed(db, &editor, &catalogs);
        assert_eq!(list.cards.len(), 2);
        assert_ne!(
            list.cards[0].id, list.cards[1].id,
            "the new card's id is its own"
        );

        // Saving and loading again keeps both cards.
        let again = TargetPals::restore(db, &list.saved_targets());
        assert_eq!(again.cards.len(), 2);

        // An id from elsewhere (an older GUID) that happens to match the counter is
        // skipped too.
        let mut odd = TargetPals::restore(db, &saved);
        odd.cards[0].id = format!("{:032x}", odd.next_id);
        let fresh = odd.new_id();
        assert_ne!(fresh, odd.cards[0].id);
    }

    #[test]
    fn delete_selects_the_neighbor_or_clears() {
        let (db, catalogs) = catalogs();
        let mut list = TargetPals::default();
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, lamball(&catalogs));
        list.editor_changed(db, &editor, &catalogs);
        list.new_target(db, &mut editor, &catalogs);
        editor.pick_species(&catalogs, cattiva(&catalogs));
        list.editor_changed(db, &editor, &catalogs);
        assert_eq!(list.cards.len(), 2);

        // The selected card is Cattiva. Deleting Lamball leaves that selection alone.
        let other = list.delete(0, &mut editor, &catalogs);
        assert!(!other.load_selected);
        assert_eq!(list.cards.len(), 1);
        assert_eq!(list.selected, Some(0));
        assert_eq!(
            editor.species,
            Some(catalogs.species[cattiva(&catalogs)].pal)
        );

        let last = list.delete(0, &mut editor, &catalogs);
        assert!(last.cleared_editor);
        assert!(list.cards.is_empty());
        assert!(editor.species.is_none());
    }

    #[test]
    fn iv_and_attack_labels() {
        let (db, catalogs) = catalogs();
        let mut editor = TargetEditor::default();
        editor.pick_species(&catalogs, lamball(&catalogs));
        editor.set_iv(0, "70");
        let card = capture_card(db, &editor, &catalogs, "1".into());
        assert_eq!(
            card_view(db, &card, false).passives_summary,
            "No passives · IVs HP 70"
        );
    }

    #[test]
    fn initials_follow_csharp() {
        assert_eq!(initials("Lamball", None), "L");
        assert_eq!(initials("Mystery Beast", None), "MB");
        assert_eq!(initials("", Some("SheepBall")), "S");
        assert_eq!(initials("", None), "?");
    }

    #[test]
    fn reset_keeps_targets_and_presets() {
        let db = GameData::embedded();
        let mut remembered = Remembered::new(db);
        remembered.start_on_dashboard = true;
        remembered.group_passives = true;
        remembered.game.texts[0] = "45".into();
        remembered.solver.max_wild_pals = "4".into();
        remembered.targets.push(SavedTarget {
            id: "keep".into(),
            pal: Catalogs::new(db).species[0].pal,
            gender: TargetGender::Any,
            required: vec![],
            optional: vec![],
            attacks: vec![],
            iv_hp: 0,
            iv_attack: 0,
            iv_defense: 0,
        });
        reset_all_settings(db, &mut remembered);
        assert!(!remembered.start_on_dashboard);
        assert!(!remembered.group_passives);
        assert_eq!(remembered.game, GameSettingsBoxes::default());
        assert_eq!(remembered.solver.max_wild_pals, "1");
        assert_eq!(remembered.solver.max_breeding_steps, "10");
        assert_eq!(remembered.solver.max_effort_days, "");
        assert_eq!(remembered.solver.max_input_irrelevant_passives, "3");
        assert_eq!(remembered.targets.len(), 1);
        assert_eq!(remembered.targets[0].id, "keep");
    }
}
