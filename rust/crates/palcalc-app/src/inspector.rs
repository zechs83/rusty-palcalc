//! The Save Inspector: every container in the save, by guild, player, and base, with its
//! Pals in their slots, and a search over all of them (C# `SearchViewModel`,
//! `OwnerTreeViewModel`, and `SearchSettingsViewModel`). The save is only looked at; Pals
//! people add by hand are in [`crate::custom_pals`].
//!
//! Differences from the original: "All Pals" lists every match in one place, a container
//! whose owner isn't known is listed under "Other" instead of being left out, an empty IV
//! box asks for nothing in both modes (the original's Max IVs starts at 0, which hides
//! nearly every Pal), and attacks that share a name count as one.

use std::collections::{HashMap, HashSet};

use palcalc_data::{AttackIdx, AttackRef, GameData, Gender, PalIdx, PassiveIdx, PassiveRef};
use palcalc_savegame::{LocationType, PalInstance, PlayerInstance, WorldContents};

use crate::custom_pals;
use crate::location::{Grids, format_tree_location};
use crate::map::{PalPlace, map_coord_text};
use crate::remembered::{eq_ignore_case, is_blank, ordinal_ignore_case};
use crate::sources::{format_owner, guild_label, player_label};
use crate::target::AttackOption;
use crate::tree::{gender_symbol, passive_description};

/// How many passives and attacks can be asked for at once.
pub const SKILL_BOXES: usize = 4;

/// The Gender box's lines.
pub const GENDERS: [(&str, Gender); 3] = [
    ("Any", Gender::Wildcard),
    ("Male", Gender::Male),
    ("Female", Gender::Female),
];

/// The search boxes. A Pal has to match all of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Search {
    pub pal: Option<PalIdx>,
    /// Any gender when it's [`Gender::Wildcard`].
    pub gender: Gender,
    pub passives: [Option<PassiveIdx>; SKILL_BOXES],
    /// Attacks it knows or has learned by its level.
    pub attacks: [Option<AttackIdx>; SKILL_BOXES],
    /// The IVs are the most a Pal may have, not the least.
    pub max_ivs: bool,
    /// HP, attack, and defense as typed. An empty box asks for nothing.
    pub ivs: [String; 3],
}

impl Default for Search {
    fn default() -> Self {
        Search {
            pal: None,
            gender: Gender::Wildcard,
            passives: Default::default(),
            attacks: Default::default(),
            max_ivs: false,
            ivs: Default::default(),
        }
    }
}

/// Something other than 0 to 100 in an IV box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadIv;

/// The number in an IV box, or `None` when it's empty.
pub fn read_iv(text: &str) -> Result<Option<i32>, BadIv> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match text.parse() {
        Ok(iv @ 0..=100) => Ok(Some(iv)),
        _ => Err(BadIv),
    }
}

impl Search {
    /// Nothing is asked for, so every Pal matches.
    pub fn is_empty(&self) -> bool {
        self.pal.is_none()
            && self.gender == Gender::Wildcard
            && self.passives.iter().all(Option::is_none)
            && self.attacks.iter().all(Option::is_none)
            && self.iv_limits().iter().all(Option::is_none)
    }

    /// A box that can't be read asks for nothing; the window marks it.
    fn iv_limits(&self) -> [Option<i32>; 3] {
        self.ivs.each_ref().map(|text| read_iv(text).ok().flatten())
    }

    pub fn matches(&self, db: &GameData, pal: &PalInstance) -> bool {
        let ivs = [pal.iv_hp, pal.iv_shot, pal.iv_defense];
        let iv_ok = |(iv, limit): (i32, Option<i32>)| {
            limit.is_none_or(|limit| {
                if self.max_ivs {
                    iv <= limit
                } else {
                    iv >= limit
                }
            })
        };
        self.pal.is_none_or(|wanted| pal.pal == wanted)
            && (self.gender == Gender::Wildcard || pal.gender == self.gender)
            && ivs.into_iter().zip(self.iv_limits()).all(iv_ok)
            && self
                .passives
                .iter()
                .flatten()
                .all(|&wanted| pal.passives.contains(&PassiveRef::Known(wanted)))
            && (self.attacks.iter().all(Option::is_none) || {
                let known = known_attacks(db, pal);
                self.attacks.iter().flatten().all(|&wanted| {
                    let name = &db.attack(wanted).name;
                    known
                        .iter()
                        .any(|a| matches!(a, AttackRef::Known(a) if db.attack(*a).name == *name))
                })
            })
    }
}

/// The attacks a Pal can use: the save's, then the ones its level gives it (C#
/// `AvailableActiveSkills`).
pub fn known_attacks(db: &GameData, pal: &PalInstance) -> Vec<AttackRef> {
    let mut attacks = pal.attacks.clone();
    for (attack, level) in db.attack_leveling(pal.pal) {
        if level <= pal.level && !attacks.contains(&attack) {
            attacks.push(attack);
        }
    }
    attacks
}

/// Every attack in the game data by name, once per name (the Target pickers only list the
/// ones that can be inherited). Of attacks that share a name, it's the one that can be
/// inherited, so a custom Pal with it can pass it on.
pub fn attack_options(db: &GameData) -> Vec<AttackOption> {
    let mut options: Vec<AttackOption> = db
        .attacks
        .iter()
        .enumerate()
        .filter(|(_, a)| !is_blank(&a.name))
        .map(|(i, a)| AttackOption {
            skill: AttackIdx(i as u32),
            name: a.name.clone(),
            element: a
                .element
                .map(|e| db.element(e).name.clone())
                .unwrap_or_default(),
        })
        .collect();
    options.sort_by(|a, b| {
        let cannot_inherit = |o: &AttackOption| !db.attack(o.skill).can_inherit;
        ordinal_ignore_case(&a.name, &b.name)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| cannot_inherit(a).cmp(&cannot_inherit(b)))
    });
    options.dedup_by(|b, a| a.name == b.name);
    options
}

/// One container with Pals in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Container {
    pub id: String,
    pub location_type: LocationType,
    /// Its Pals' places in the world's list, in slot order.
    pub pals: Vec<usize>,
}

/// One tab of a container, or all of it when it has no tabs.
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    /// "Tab 2", or empty.
    pub title: String,
    pub columns: i32,
    /// Each slot's Pal (its place in the world's list), or `None` for an empty slot.
    pub slots: Vec<Option<usize>>,
}

/// A line of the container list, with the ones under it.
#[derive(Debug, Clone, PartialEq)]
struct Node {
    /// Stays the same when the list is built again, to remember what's folded or chosen.
    key: String,
    label: String,
    kind: NodeKind,
}

#[derive(Debug, Clone, PartialEq)]
enum NodeKind {
    /// Its place in [`Inspector::containers`].
    Container(usize),
    /// A guild, player, or base.
    Group(Vec<Node>),
}

/// A line of the container list as it's shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: String,
    /// "Palbox (12)": how many Pals match.
    pub label: String,
    pub depth: usize,
    /// A guild, player, or base, which a click folds.
    pub is_group: bool,
    pub folded: bool,
    pub matches: usize,
}

/// The key of the "All Pals" line.
pub const ALL_PALS: &str = "all";

/// Slots past this one are damaged data: the largest storage has 9,600.
const MOST_SLOTS: usize = 12_000;

/// The save's containers, worked out once when the window opens.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inspector {
    containers: Vec<Container>,
    nodes: Vec<Node>,
}

/// The key of a custom container's line.
pub fn custom_key(name: &str) -> String {
    format!("custom:{name}")
}

impl Inspector {
    /// `custom` are the containers people made, whose usable Pals are in the world's list.
    pub fn new(world: &WorldContents, custom: &[custom_pals::Container]) -> Inspector {
        let mut builder = Builder::new(world);
        let mut nodes = builder.nodes();
        nodes.extend(builder.custom(custom));
        Inspector {
            containers: builder.containers,
            nodes,
        }
    }

    /// The lines on screen: All Pals, then each container under its owner. `matches` has
    /// one entry for each of the world's Pals.
    pub fn rows(&self, matches: &[bool], searching: bool, folded: &HashSet<String>) -> Vec<Row> {
        let all = matches.iter().filter(|m| **m).count();
        let title = if searching { "All matches" } else { "All Pals" };
        let mut rows = vec![Row {
            key: ALL_PALS.into(),
            label: format!("{title} ({all})"),
            depth: 0,
            is_group: false,
            folded: false,
            matches: all,
        }];
        for node in &self.nodes {
            self.add_rows(node, 0, matches, folded, &mut rows);
        }
        rows
    }

    /// Adds a line and the ones under it, and returns how many Pals match in them.
    fn add_rows(
        &self,
        node: &Node,
        depth: usize,
        matches: &[bool],
        folded: &HashSet<String>,
        rows: &mut Vec<Row>,
    ) -> usize {
        let at = rows.len();
        let is_folded = folded.contains(&node.key);
        rows.push(Row {
            key: node.key.clone(),
            label: String::new(),
            depth,
            is_group: matches!(node.kind, NodeKind::Group(_)),
            folded: is_folded,
            matches: 0,
        });
        let count = match &node.kind {
            NodeKind::Container(i) => {
                let pals = &self.containers[*i].pals;
                pals.iter().filter(|&&pal| matches[pal]).count()
            }
            NodeKind::Group(children) => {
                let count = children
                    .iter()
                    .map(|child| self.add_rows(child, depth + 1, matches, folded, rows))
                    .sum();
                if is_folded {
                    rows.truncate(at + 1);
                }
                count
            }
        };
        rows[at].matches = count;
        rows[at].label = format!("{} ({count})", node.label);
        count
    }

    /// The container a line stands for.
    pub fn container(&self, key: &str) -> Option<&Container> {
        fn find<'a>(nodes: &'a [Node], key: &str) -> Option<&'a Node> {
            nodes.iter().find_map(|node| match &node.kind {
                _ if node.key == key => Some(node),
                NodeKind::Group(children) => find(children, key),
                NodeKind::Container(_) => None,
            })
        }
        match find(&self.nodes, key)?.kind {
            NodeKind::Container(i) => self.containers.get(i),
            NodeKind::Group(_) => None,
        }
    }
}

struct Builder<'a> {
    world: &'a WorldContents,
    containers: Vec<Container>,
    /// Container ID to its place, until something in the list has it.
    unlisted: HashMap<&'a str, usize>,
}

impl<'a> Builder<'a> {
    fn new(world: &'a WorldContents) -> Builder<'a> {
        let mut containers: Vec<Container> = Vec::new();
        let mut places = HashMap::new();
        for (i, pal) in world.pals.iter().enumerate() {
            // (its container's name could be the ID of one in the save)
            if pal.location.location_type == LocationType::Custom {
                continue;
            }
            let id = pal.location.container_id.as_str();
            let at = *places.entry(id).or_insert_with(|| {
                containers.push(Container {
                    id: id.to_owned(),
                    location_type: pal.location.location_type,
                    pals: Vec::new(),
                });
                containers.len() - 1
            });
            containers[at].pals.push(i);
        }
        for container in &mut containers {
            container
                .pals
                .sort_by_key(|&i| world.pals[i].location.index);
        }
        Builder {
            world,
            containers,
            unlisted: places,
        }
    }

    fn take(&mut self, id: Option<&str>, label: impl Into<String>) -> Option<Node> {
        let id = id?;
        let at = self.unlisted.remove(id)?;
        Some(Node {
            key: format!("container:{id}"),
            label: label.into(),
            kind: NodeKind::Container(at),
        })
    }

    fn nodes(&mut self) -> Vec<Node> {
        let world = self.world;
        let mut nodes = Vec::new();
        nodes.extend(self.take(
            Some(palcalc_savegame::GPS_CONTAINER_ID),
            type_label(LocationType::GlobalPalStorage),
        ));
        for guild in &world.guilds {
            let mut children: Vec<Node> = world
                .players
                .iter()
                .filter(|p| {
                    guild
                        .member_ids
                        .iter()
                        .any(|m| eq_ignore_case(m, &p.player_id))
                })
                .filter_map(|p| self.player(p))
                .collect();
            children.extend(self.bases(|owner| eq_ignore_case(owner, &guild.id)));
            nodes.extend(group(
                format!("guild:{}", guild.id),
                format!("Guild '{}'", guild_label(guild)),
                children,
            ));
        }
        // Players and bases of no guild in the save, then containers of no one at all.
        let mut rest: Vec<Node> = world
            .players
            .iter()
            .filter_map(|p| self.player(p))
            .collect();
        rest.extend(self.bases(|_| true));
        let mut ids: Vec<(usize, &str)> = self.unlisted.iter().map(|(id, at)| (*at, *id)).collect();
        ids.sort_unstable();
        for (at, id) in ids {
            let label = type_label(self.containers[at].location_type);
            rest.extend(self.take(Some(id), label));
        }
        nodes.extend(group("other".into(), "Other".into(), rest));
        nodes
    }

    /// The containers people made, empty ones too.
    fn custom(&mut self, custom: &[custom_pals::Container]) -> Option<Node> {
        let mut children = Vec::new();
        for container in custom {
            let pals = (self.world.pals.iter().enumerate()).filter(|(_, pal)| {
                pal.location.location_type == LocationType::Custom
                    && pal.location.container_id == container.name
            });
            children.push(Node {
                key: custom_key(&container.name),
                label: container.name.clone(),
                kind: NodeKind::Container(self.containers.len()),
            });
            self.containers.push(Container {
                id: container.name.clone(),
                location_type: LocationType::Custom,
                pals: pals.map(|(i, _)| i).collect(),
            });
        }
        group("custom".into(), "Custom Containers".into(), children)
    }

    fn player(&mut self, player: &PlayerInstance) -> Option<Node> {
        let children = [
            (&player.party_container_id, LocationType::PlayerParty),
            (&player.palbox_container_id, LocationType::Palbox),
            (
                &player.dimensional_pal_storage_container_id,
                LocationType::DimensionalPalStorage,
            ),
        ]
        .into_iter()
        .filter_map(|(id, kind)| self.take(id.as_deref(), type_label(kind)))
        .collect();
        group(
            format!("player:{}", player.player_id),
            format!("Player '{}'", player_label(player)),
            children,
        )
    }

    /// Bases from west to east, then north to south, as the original orders them.
    fn bases(&mut self, wanted: impl Fn(&str) -> bool) -> Vec<Node> {
        let mut bases: Vec<(usize, _)> = self
            .world
            .bases
            .iter()
            .enumerate()
            .filter(|(_, b)| wanted(&b.owner_guild_id))
            .collect();
        bases.sort_by(|(_, a), (_, b)| {
            (a.position.y.total_cmp(&b.position.y)).then(a.position.x.total_cmp(&b.position.x))
        });
        bases
            .into_iter()
            .filter_map(|(i, base)| {
                let mut children =
                    Vec::from_iter(self.take(base.container_id.as_deref(), "Assigned to Base"));
                let mut cages: Vec<&String> = base.viewing_cage_ids.iter().collect();
                cages.sort();
                children.extend(cages.into_iter().filter_map(|id| {
                    let short = id.split('-').next().unwrap_or(id);
                    self.take(Some(id), format!("Viewing Cage ({short})"))
                }));
                let coords = map_coord_text(base.position.x, base.position.y);
                group(format!("base:{i}"), format!("Base ({coords})"), children)
            })
            .collect()
    }
}

/// `None` when there's nothing in it.
fn group(key: String, label: String, children: Vec<Node>) -> Option<Node> {
    (!children.is_empty()).then_some(Node {
        key,
        label,
        kind: NodeKind::Group(children),
    })
}

fn type_label(kind: LocationType) -> &'static str {
    match kind {
        LocationType::PlayerParty => "Party",
        LocationType::Palbox => "Palbox",
        LocationType::Base => "Assigned to Base",
        LocationType::ViewingCage => "Viewing Cage",
        // (these are listed by name; see `Builder::custom`)
        LocationType::Custom => "Custom Container",
        LocationType::DimensionalPalStorage => "Dimensional Pal Storage",
        LocationType::GlobalPalStorage => "Global Palbox",
    }
}

/// A container's slots, in tabs when it has them. While searching, tabs without a match
/// are left out.
pub fn tabs(
    container: &Container,
    world: &WorldContents,
    grids: &Grids,
    matches: &[bool],
    searching: bool,
) -> Vec<Tab> {
    let kind = container.location_type;
    let Some((columns, rows)) = grids.usable(kind).or_else(|| Grids::default().usable(kind)) else {
        return Vec::new();
    };
    let mut slots: Vec<Option<usize>> = Vec::new();
    // Damaged data: a slot that can't be, or that another Pal has. They go last.
    let mut misplaced = Vec::new();
    for &pal in &container.pals {
        match usize::try_from(world.pals[pal].location.index) {
            Ok(slot) if slot < MOST_SLOTS && slots.get(slot).is_none_or(Option::is_none) => {
                if slots.len() <= slot {
                    slots.resize(slot + 1, None);
                }
                slots[slot] = Some(pal);
            }
            _ => misplaced.push(Some(pal)),
        }
    }
    slots.append(&mut misplaced);
    let per_tab = rows.map_or(slots.len(), |rows| (columns * rows) as usize);
    let row = columns as usize;
    slots
        .chunks(per_tab.max(1))
        .enumerate()
        .filter(|(_, slots)| {
            rows.is_none() || !searching || slots.iter().flatten().any(|&pal| matches[pal])
        })
        .map(|(i, slots)| {
            let mut slots = slots.to_vec();
            // Whole rows, and whole tabs.
            let full = if rows.is_some() {
                per_tab
            } else {
                slots.len().div_ceil(row) * row
            };
            slots.resize(full, None);
            Tab {
                title: rows.map(|_| format!("Tab {}", i + 1)).unwrap_or_default(),
                columns,
                slots,
            }
        })
        .collect()
}

fn pal_label(db: &GameData, pal: PalIdx) -> &str {
    let info = db.pal(pal);
    if is_blank(&info.name) {
        &info.internal_name
    } else {
        &info.name
    }
}

/// The Pals that match, by name, then the highest IVs together, then the save's order.
pub fn all_matches(db: &GameData, world: &WorldContents, matches: &[bool]) -> Vec<usize> {
    let mut pals: Vec<usize> = (0..world.pals.len()).filter(|&i| matches[i]).collect();
    pals.sort_by(|&a, &b| {
        let (a, b) = (&world.pals[a], &world.pals[b]);
        let total = |p: &PalInstance| p.iv_hp + p.iv_shot + p.iv_defense;
        ordinal_ignore_case(pal_label(db, a.pal), pal_label(db, b.pal))
            .then_with(|| total(b).cmp(&total(a)))
    });
    pals
}

/// "Lamball ♂".
pub fn pal_title(db: &GameData, pal: &PalInstance) -> String {
    format!("{} {}", pal_label(db, pal.pal), gender_symbol(pal.gender))
}

/// One of a Pal's passives.
#[derive(Debug, Clone, PartialEq)]
pub struct DetailsPassive {
    pub name: String,
    pub rank: i32,
    /// What it does, as in the breeding tree's tooltips. Empty for one the game data
    /// doesn't have.
    pub description: String,
}

/// What the window says about one Pal.
#[derive(Debug, Clone, PartialEq)]
pub struct Details {
    /// "Lamball ♂".
    pub name: String,
    pub internal_name: String,
    pub nickname: String,
    pub level: i32,
    /// Stars from condensing, 0 to 4.
    pub stars: i32,
    /// HP, attack, and defense.
    pub ivs: [i32; 3],
    pub passives: Vec<DetailsPassive>,
    pub equipped: Vec<String>,
    /// Every attack it can use, the equipped ones too.
    pub attacks: Vec<String>,
    pub on_expedition: bool,
    /// "Owned by …", or empty when nobody is known to own it.
    pub owner: String,
    /// "Palbox, tab 2 at (1,1)".
    pub place: String,
}

pub fn details(db: &GameData, world: &WorldContents, grids: &Grids, pal: &PalInstance) -> Details {
    let names = |attacks: &[AttackRef]| attacks.iter().map(|a| db.attack_ref_name(a)).collect();
    Details {
        name: pal_title(db, pal),
        internal_name: db.pal(pal.pal).internal_name.clone(),
        nickname: pal.nickname.clone().unwrap_or_default().trim().to_owned(),
        level: pal.level,
        stars: (pal.rank - 1).clamp(0, 4),
        ivs: [pal.iv_hp, pal.iv_shot, pal.iv_defense],
        passives: pal
            .passives
            .iter()
            .map(|p| {
                let (rank, description) = match p {
                    PassiveRef::Known(i) => {
                        let passive = db.passive(*i);
                        (passive.rank, passive_description(passive))
                    }
                    _ => (0, String::new()),
                };
                DetailsPassive {
                    name: db.passive_ref_name(p),
                    rank,
                    description,
                }
            })
            .collect(),
        equipped: names(&pal.equipped_attacks),
        attacks: names(&known_attacks(db, pal)),
        on_expedition: pal.is_on_expedition,
        owner: match format_owner(pal, Some(world)) {
            owner if owner == "—" => String::new(),
            _ if pal.location.location_type == LocationType::GlobalPalStorage => String::new(),
            owner => format!("Owned by {owner}"),
        },
        place: format_tree_location(&pal.location, grids),
    }
}

/// The Pal Location window's text, slot, and base for a Pal.
pub fn place(db: &GameData, world: &WorldContents, grids: &Grids, pal: usize) -> Option<PalPlace> {
    let pal = world.pals.get(pal)?;
    let details = details(db, world, grids, pal);
    Some(PalPlace::new(
        details.name,
        details.owner,
        &pal.location,
        grids,
        Some(world),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use palcalc_gvas::Vector;
    use palcalc_savegame::{BaseInstance, GuildInstance, PalLocation};

    fn pal(
        db: &GameData,
        name: &str,
        container: &str,
        kind: LocationType,
        index: i32,
    ) -> PalInstance {
        PalInstance {
            pal: db.pal_by_internal_name(name).expect(name),
            instance_id: None,
            external_container_id: None,
            nickname: None,
            level: 1,
            owner_player_id: None,
            location: PalLocation {
                container_id: container.into(),
                location_type: kind,
                index,
            },
            gender: Gender::Male,
            passives: vec![],
            rank: 1,
            attacks: vec![],
            equipped_attacks: vec![],
            is_on_expedition: false,
            iv_hp: 50,
            iv_shot: 60,
            iv_defense: 70,
            iv_melee: 0,
        }
    }

    fn player(id: &str) -> PlayerInstance {
        PlayerInstance {
            player_id: id.into(),
            instance_id: String::new(),
            name: format!("Player {id}"),
            level: 1,
            party_container_id: Some(format!("{id}-party")),
            palbox_container_id: Some(format!("{id}-box")),
            dimensional_pal_storage_container_id: Some(format!("{id}-dps")),
        }
    }

    fn base(guild: &str, id: &str, y: f64) -> BaseInstance {
        BaseInstance {
            id: None,
            owner_guild_id: guild.into(),
            container_id: Some(id.into()),
            viewing_cage_ids: vec![format!("{id}cage-1234")],
            position: Vector { x: 0.0, y, z: 0.0 },
        }
    }

    fn world(db: &GameData) -> WorldContents {
        use LocationType::*;
        let pals = vec![
            pal(db, "SheepBall", "A-box", Palbox, 31),
            pal(db, "PinkCat", "A-box", Palbox, 0),
            pal(db, "SheepBall", "A-party", PlayerParty, 1),
            pal(db, "SheepBall", "east", Base, 2),
            pal(db, "SheepBall", "west", Base, 0),
            pal(db, "PinkCat", "westcage-1234", ViewingCage, 0),
            pal(db, "SheepBall", "B-box", Palbox, 0),
            pal(
                db,
                "SheepBall",
                palcalc_savegame::GPS_CONTAINER_ID,
                GlobalPalStorage,
                0,
            ),
            pal(db, "SheepBall", "lost", Base, 0),
        ];
        WorldContents {
            pals,
            players: vec![player("A"), player("B")],
            guilds: vec![GuildInstance {
                id: "g".into(),
                name: Some("Ranchers".into()),
                internal_name: "ranchers".into(),
                owner_id: "A".into(),
                member_ids: vec!["a".into()],
            }],
            bases: vec![
                base("g", "east", 158_000.0 + 45_900.0),
                base("g", "west", 158_000.0),
            ],
            containers: vec![],
        }
    }

    fn lines(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| format!("{}{}", "  ".repeat(r.depth), r.label))
            .collect()
    }

    #[test]
    fn containers_are_listed_under_their_owner() {
        let db = GameData::embedded();
        let world = world(db);
        let inspector = Inspector::new(&world, &[]);
        let every = vec![true; world.pals.len()];
        let rows = inspector.rows(&every, false, &HashSet::new());
        assert_eq!(
            lines(&rows),
            [
                "All Pals (9)",
                "Global Palbox (1)",
                "Guild 'Ranchers' (6)",
                "  Player 'Player A' (3)",
                "    Party (1)",
                "    Palbox (2)",
                "  Base (0, 270) (2)",
                "    Assigned to Base (1)",
                "    Viewing Cage (westcage) (1)",
                "  Base (100, 270) (1)",
                "    Assigned to Base (1)",
                "Other (2)",
                "  Player 'Player B' (1)",
                "    Palbox (1)",
                "  Assigned to Base (1)",
            ]
        );
        // Every Pal is in one container, and folding a line hides the ones under it.
        let listed: usize = rows
            .iter()
            .filter_map(|r| inspector.container(&r.key))
            .map(|c| c.pals.len())
            .sum();
        assert_eq!(listed, world.pals.len());
        let guild = rows[2].key.clone();
        assert!(rows[2].is_group && inspector.container(&guild).is_none());
        let folded = inspector.rows(&every, true, &HashSet::from([guild]));
        assert_eq!(folded[0].label, "All matches (9)");
        assert_eq!(folded[2].label, "Guild 'Ranchers' (6)");
        assert_eq!(folded[3].label, "Other (2)");
    }

    #[test]
    fn slots_and_tabs() {
        let db = GameData::embedded();
        let mut world = world(db);
        let grids = Grids::default();
        let inspector = Inspector::new(&world, &[]);
        let every = vec![true; world.pals.len()];
        let palbox = inspector.container("container:A-box").unwrap();
        let shown = tabs(palbox, &world, &grids, &every, false);
        assert_eq!(shown.len(), 2);
        assert_eq!((shown[1].title.as_str(), shown[1].columns), ("Tab 2", 6));
        assert!(shown.iter().all(|t| t.slots.len() == 30));
        assert_eq!((shown[0].slots[0], shown[1].slots[1]), (Some(1), Some(0)));
        // While searching, only the tabs with a match.
        let mut one = vec![false; world.pals.len()];
        one[0] = true;
        let shown = tabs(palbox, &world, &grids, &one, true);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].title, "Tab 2");
        // No tabs: one block of whole rows, shown even without a match.
        let party = inspector.container("container:A-party").unwrap();
        let shown = tabs(party, &world, &grids, &one, true);
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].title.as_str(), shown[0].slots.len()), ("", 5));

        // Damaged slots: a Pal in a taken, negative, or impossible slot still shows.
        for (i, slot) in [(0, 0), (1, 0), (2, -5), (3, i32::MAX)] {
            world.pals[i].location = PalLocation {
                container_id: "A-box".into(),
                location_type: LocationType::Palbox,
                index: slot,
            };
        }
        let inspector = Inspector::new(&world, &[]);
        let palbox = inspector.container("container:A-box").unwrap();
        let shown = tabs(palbox, &world, &grids, &every, false);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].slots.iter().flatten().count(), 4);
    }

    #[test]
    fn every_box_has_to_match() {
        let db = GameData::embedded();
        let swift = db.passive_by_internal_name("MoveSpeed_up_3").unwrap();
        let mut lamball = pal(db, "SheepBall", "box", LocationType::Palbox, 0);
        lamball.passives = vec![PassiveRef::Known(swift)];
        let empty = Search::default();
        assert!(empty.is_empty() && empty.matches(db, &lamball));

        let mut search = Search {
            pal: Some(lamball.pal),
            gender: Gender::Male,
            ..Search::default()
        };
        search.passives[2] = Some(swift);
        assert!(!search.is_empty() && search.matches(db, &lamball));
        lamball.gender = Gender::Female;
        assert!(!search.matches(db, &lamball));
        search.gender = Gender::Wildcard;
        lamball.passives.clear();
        assert!(!search.matches(db, &lamball));

        // IVs: the least, then the most. Empty boxes and ones that can't be read don't count.
        let ivs = |max_ivs, ivs: [&str; 3]| Search {
            max_ivs,
            ivs: ivs.map(str::to_owned),
            ..Search::default()
        };
        assert!(ivs(false, ["50", " 60 ", ""]).matches(db, &lamball));
        assert!(!ivs(false, ["", "61", ""]).matches(db, &lamball));
        assert!(ivs(true, ["50", "", "70"]).matches(db, &lamball));
        assert!(!ivs(true, ["", "", "69"]).matches(db, &lamball));
        assert!(ivs(true, ["", "", ""]).is_empty());
        assert!(ivs(false, ["101", "x", "-1"]).is_empty());
        assert_eq!(read_iv("101"), Err(BadIv));
    }

    #[test]
    fn attacks_come_from_the_save_and_the_level() {
        let db = GameData::embedded();
        let mut lamball = pal(db, "SheepBall", "box", LocationType::Palbox, 0);
        let learned = db.attack_leveling(lamball.pal);
        let (late, level) = learned.iter().max_by_key(|(_, level)| *level).unwrap();
        let AttackRef::Known(attack) = late else {
            panic!("a known attack");
        };
        let mut search = Search::default();
        search.attacks[0] = Some(*attack);
        assert!(!search.matches(db, &lamball), "not at level 1");
        lamball.level = *level;
        assert!(search.matches(db, &lamball));
        lamball.level = 1;
        lamball.attacks.push(late.clone());
        assert!(search.matches(db, &lamball), "taught early");

        // The picker lists every name once.
        let options = attack_options(db);
        assert!(options.len() > 200);
        assert!(options.windows(2).all(|w| w[0].name != w[1].name));
    }

    #[test]
    fn best_ivs_first_in_all_matches() {
        let db = GameData::embedded();
        let mut world = world(db);
        world.pals[4].iv_hp = 100;
        let swift = db.passive_by_internal_name("MoveSpeed_up_3").unwrap();
        world.pals[4].passives = vec![
            PassiveRef::Known(swift),
            PassiveRef::Unrecognized("New_One".into()),
        ];
        let mut wanted = vec![false; world.pals.len()];
        for i in [0, 1, 4] {
            wanted[i] = true;
        }
        // Cattiva, then Lamball.
        assert_eq!(all_matches(db, &world, &wanted), [1, 4, 0]);
        let d = details(db, &world, &Grids::default(), &world.pals[4]);
        assert_eq!((d.name.as_str(), d.ivs), ("Lamball ♂", [100, 60, 70]));
        assert_eq!(d.owner, "Owned by Ranchers");
        assert_eq!(d.place, "A base, slot (1,1)");
        assert_eq!(d.passives[0].name, "Swift");
        assert!(d.passives[0].description.contains("30%"));
        assert_eq!(d.passives[1].description, "");
        let shown = place(db, &world, &Grids::default(), 4).unwrap();
        assert!(shown.base.is_some() && shown.grid.is_some());
    }
}
