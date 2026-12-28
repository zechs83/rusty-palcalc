//! Named groups for a list, which the original doesn't have: the dashboard's Target Pals
//! (members are card ids) and the Passive Skill Presets (members are preset names). Things
//! in no group come first in the list, then each group under its heading.

use crate::target::validate_name;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    /// Only its heading shows.
    pub collapsed: bool,
    /// They show in the list's own order.
    pub members: Vec<String>,
}

/// One line of a grouped list, top to bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListRow {
    /// A group's heading; `None` is the one over what's in no group, which is only there
    /// when there are groups.
    Heading { group: Option<usize>, count: usize },
    /// `index` is its place in the whole list.
    Item { index: usize, group: Option<usize> },
}

/// Saved groups as they can be used: without blank or repeated names or members `known`
/// doesn't have, and a member two groups claim stays in the first.
pub fn restored(saved: &[Group], known: impl Fn(&str) -> bool) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for group in saved {
        if !name_error(&groups, &group.name, None).is_empty() {
            continue;
        }
        let mut members = group.members.clone();
        members.retain(|id| known(id) && group_of(&groups, id).is_none());
        groups.push(Group {
            name: group.name.trim().to_owned(),
            collapsed: group.collapsed,
            members,
        });
    }
    groups
}

/// The group something is in.
pub fn group_of(groups: &[Group], id: &str) -> Option<usize> {
    groups
        .iter()
        .position(|g| g.members.iter().any(|m| m == id))
}

/// No group, then each group.
pub fn all(groups: &[Group]) -> impl Iterator<Item = Option<usize>> {
    std::iter::once(None).chain((0..groups.len()).map(Some))
}

/// The lines to show for `items` (places in the whole list, and ids). While `searching`,
/// collapsed groups show what was found, and headings with nothing under them are left out.
pub fn rows(groups: &[Group], items: &[(usize, &str)], searching: bool) -> Vec<ListRow> {
    let mut rows = Vec::new();
    for group in all(groups) {
        let mut found: Vec<ListRow> = items
            .iter()
            .filter(|(_, id)| group_of(groups, id) == group)
            .map(|&(index, _)| ListRow::Item { index, group })
            .collect();
        let count = found.len();
        if !groups.is_empty() && (count > 0 || !searching) {
            rows.push(ListRow::Heading { group, count });
        }
        if searching || !group.is_some_and(|g| groups[g].collapsed) {
            rows.append(&mut found);
        }
    }
    rows
}

/// Moves something into a group, or out of every group. `false` when nothing changed.
pub fn move_to(groups: &mut [Group], id: &str, group: Option<usize>) -> bool {
    if group_of(groups, id) == group || group.is_some_and(|g| g >= groups.len()) {
        return false;
    }
    leave(groups, id);
    if let Some(group) = group {
        groups[group].members.push(id.to_owned());
    }
    true
}

pub fn leave(groups: &mut [Group], id: &str) {
    for group in groups {
        group.members.retain(|m| m != id);
    }
}

/// After something got another id.
pub fn rename_member(groups: &mut [Group], old: &str, new: &str) {
    let members = groups.iter_mut().flat_map(|g| &mut g.members);
    for member in members.filter(|m| *m == old) {
        new.clone_into(member);
    }
}

/// Adds a group at the end, with one member when given. The name must have passed
/// [`name_error`].
pub fn add(groups: &mut Vec<Group>, name: &str, member: Option<&str>) {
    groups.push(Group {
        name: name.trim().to_owned(),
        ..Group::default()
    });
    if let Some(id) = member {
        let last = groups.len() - 1;
        move_to(groups, id, Some(last));
    }
}

/// Why a group can't have this name; empty when it can. `except`: the group being renamed.
pub fn name_error(groups: &[Group], name: &str, except: Option<usize>) -> String {
    validate_name(
        groups.iter().map(|g| g.name.as_str()),
        "group",
        name,
        except,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_opens_groups_and_hides_empty_ones() {
        let mut groups = Vec::new();
        add(&mut groups, "Workers", Some("a"));
        add(&mut groups, "Mounts", Some("b"));
        groups[0].collapsed = true;
        let heading = |group, count| ListRow::Heading { group, count };
        let item = |index, group| ListRow::Item { index, group };
        assert_eq!(
            rows(&groups, &[(0, "a"), (1, "b")], false),
            [
                heading(None, 0),
                heading(Some(0), 1),
                heading(Some(1), 1),
                item(1, Some(1))
            ]
        );
        assert_eq!(
            rows(&groups, &[(0, "a")], true),
            [heading(Some(0), 1), item(0, Some(0))]
        );
        assert_eq!(rows(&[], &[(4, "x")], false), [item(4, None)]);
    }
}
