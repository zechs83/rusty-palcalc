//! Combos By Child's cards (C# `ParentCombosToolViewModel`): every pair of parents that
//! breeds the chosen Pal, grouped by how many of the two are owned, in the chosen order.
//! palcalc-solver's `parent_combos` works out the pairs; this sorts them and writes the
//! texts. `tests/combos_parity.rs` compares the groups and their order with the original's.

use std::cmp::Ordering;

use palcalc_data::{GameData, Gender, PalIdx, PassiveIdx, PassiveRef};
use palcalc_solver::breedable::{IvRanges, is_hidden};
use palcalc_solver::parent_combos::{Availability, parent_combos};

use crate::breedable_tool::{OwnedCard, Prepared, iv_texts};
use crate::filters::speeds_breeding;
use crate::target::passive_name;

pub const CHOOSE_CHILD: &str = "Choose a Pal to see every pair of parents that breeds it.";

/// The Sort box, in its order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    HighestIvs,
    AToZ,
    ZToA,
    HighestHp,
    HighestAttack,
    HighestDefense,
    /// Also picks owned Pals with Philanthropist ahead of ones with better IVs.
    MostPhilanthropist,
}

impl Sort {
    pub const ALL: [Sort; 7] = [
        Sort::HighestIvs,
        Sort::AToZ,
        Sort::ZToA,
        Sort::HighestHp,
        Sort::HighestAttack,
        Sort::HighestDefense,
        Sort::MostPhilanthropist,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Sort::HighestIvs => "Highest IVs",
            Sort::AToZ => "A to Z",
            Sort::ZToA => "Z to A",
            Sort::HighestHp => "Highest HP",
            Sort::HighestAttack => "Highest ATK",
            Sort::HighestDefense => "Highest DEF",
            Sort::MostPhilanthropist => "Most Philanthropist",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parent {
    pub name: String,
    /// Picks the portrait.
    pub internal_name: String,
    pub owned: Option<OwnedCard>,
    /// The owned Pal is the other gender, so it needs a Gender Reverser.
    pub needs_reverser: bool,
    /// Its passive that makes breeding faster (Philanthropist).
    pub faster: Option<PassiveIdx>,
    /// How to get a parent that isn't owned; empty for an owned one.
    pub hint: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    /// In name order.
    pub parents: [Parent; 2],
    /// HP, ATK, DEF the child can have, when both parents are owned.
    pub child_ivs: Option<[String; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub title: String,
    pub cards: Vec<Card>,
}

/// Whether the Child list offers this Pal.
pub fn is_child_option(db: &GameData, pal: PalIdx) -> bool {
    !is_hidden(db, pal)
}

/// Every pair that breeds `child`: Ready Now, Breed or Catch One First, then Neither
/// Parent Owned. Empty groups are left out.
pub fn groups(from: &Prepared, child: PalIdx, sort: Sort) -> Vec<Group> {
    let combos = parent_combos(
        from.db,
        &from.owned,
        &from.found,
        from.use_gender_reversers,
        child,
        sort == Sort::MostPhilanthropist,
    );
    let mut groups = Vec::new();
    // (they come with the most owned parents first)
    for combos in combos.chunk_by(|a, b| a.owned_parents() == b.owned_parents()) {
        let mut cards: Vec<(Key, Card)> = combos
            .iter()
            .map(|c| {
                let row = from.db.row(c.row);
                let mut parents = [
                    parent(
                        from,
                        row.parent1.pal,
                        c.parent1,
                        c.parent1_gender,
                        c.availability1,
                    ),
                    parent(
                        from,
                        row.parent2.pal,
                        c.parent2,
                        other(c.parent1_gender),
                        c.availability2,
                    ),
                ];
                if parents[0].name.to_lowercase() > parents[1].name.to_lowercase() {
                    parents.reverse();
                }
                let key = Key {
                    // The child's when both are owned, otherwise the one owned parent's.
                    ivs: c.ivs.or_else(|| {
                        let pal = &from.owned[c.parent1.or(c.parent2)?];
                        Some(pal.ivs.map(|iv| (iv, iv)))
                    }),
                    faster: c.faster_parents(&from.owned),
                    names: format!("{} + {}", parents[0].name, parents[1].name).to_lowercase(),
                };
                let card = Card {
                    parents,
                    child_ivs: c.ivs.map(iv_texts),
                };
                (key, card)
            })
            .collect();
        cards.sort_by(|(a, _), (b, _)| a.order(b, sort));
        let n = cards.len();
        groups.push(Group {
            title: match combos[0].owned_parents() {
                2 => format!("Ready Now ({n})"),
                1 => format!("Breed or Catch One First ({n})"),
                _ => format!("Neither Parent Owned ({n})"),
            },
            cards: cards.into_iter().map(|(_, card)| card).collect(),
        });
    }
    groups
}

/// What the cards are sorted by.
struct Key {
    /// `None` without an owned parent.
    ivs: Option<IvRanges>,
    faster: usize,
    /// "lamball + mau", in lower case.
    names: String,
}

impl Key {
    /// Best first; names settle ties, so the order is the same every time.
    fn order(&self, other: &Key, sort: Sort) -> Ordering {
        let average = || other.average().cmp(&self.average());
        let stat = |i: usize| other.stat(i).cmp(&self.stat(i)).then_with(average);
        let names = || self.names.cmp(&other.names);
        match sort {
            Sort::AToZ => names(),
            Sort::ZToA => names().reverse(),
            Sort::HighestIvs => average().then_with(names),
            Sort::HighestHp => stat(0).then_with(names),
            Sort::HighestAttack => stat(1).then_with(names),
            Sort::HighestDefense => stat(2).then_with(names),
            Sort::MostPhilanthropist => other
                .faster
                .cmp(&self.faster)
                .then_with(average)
                .then_with(names),
        }
    }

    /// Twice the middle of the range, so it stays a whole number. Pairs without an owned
    /// parent come last.
    fn stat(&self, i: usize) -> i32 {
        self.ivs.map_or(-1, |ivs| ivs[i].0 + ivs[i].1)
    }

    /// The same for the average, times three.
    fn average(&self) -> i32 {
        self.ivs
            .map_or(-1, |ivs| ivs.iter().map(|(min, max)| min + max).sum())
    }
}

fn parent(
    from: &Prepared,
    pal: PalIdx,
    place: Option<usize>,
    gender: Gender,
    availability: Availability,
) -> Parent {
    let faster = place.and_then(|i| {
        from.instance(i).passives.iter().find_map(|p| match p {
            PassiveRef::Known(skill) if speeds_breeding(from.db, *skill) => Some(*skill),
            _ => None,
        })
    });
    let needs_reverser = place.is_some_and(|i| from.owned[i].gender != gender);
    let owned = place.map(|i| {
        let mut owned = from.owned(i);
        // The tooltip says in words what the card's symbols mean.
        if let Some(skill) = faster {
            owned.details += &format!("\n\n{}", passive_name(from.db, skill));
        }
        if needs_reverser {
            owned.details += "\n\nNeeds a Gender Reverser";
        }
        owned
    });
    Parent {
        name: from.name(pal),
        internal_name: from.db.pal(pal).internal_name.clone(),
        owned,
        needs_reverser,
        faster,
        hint: match availability {
            Availability::Owned => "",
            Availability::Breedable => "Can be bred",
            Availability::CatchOnly => "Catch only",
            Availability::NotBreedable => "Not breedable from your Pals",
        },
    }
}

fn other(gender: Gender) -> Gender {
    match gender {
        Gender::Male => Gender::Female,
        _ => Gender::Male,
    }
}
