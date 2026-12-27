//! Every pair of parents that breeds one Pal (C# `ParentCombosCalculator`), for the Combos
//! By Child tool: which parents are owned, and how the others can be had. Passives and
//! attacks don't matter, except that Philanthropist can be preferred.
//!
//! `tests/breedable_parity.rs` compares every answer with the C# calculator.

use std::cmp::Reverse;
use std::collections::HashMap;

use palcalc_data::{GameData, Gender, PalIdx, RowIdx};

use crate::breedable::{
    Breedable, IvRanges, OwnedPal, allows, best_owned, by_species, game_order, is_hidden, merge,
    opposite,
};

/// How a parent can be had (C# `ParentAvailability`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// Owned, in the right gender or with a Gender Reverser.
    Owned,
    /// Can be bred from the owned Pals, in the right gender.
    Breedable,
    /// Only a pair of its own species breeds it, so one has to be caught first.
    CatchOnly,
    /// Other species breed it, but not from the owned Pals.
    NotBreedable,
}

/// One pair of parents.
#[derive(Debug, Clone, PartialEq)]
pub struct Combo {
    pub row: RowIdx,
    /// The gender the row's first parent needs; the second needs the opposite.
    pub parent1_gender: Gender,
    /// The owned Pals to use, as places in the list given to [`parent_combos`].
    pub parent1: Option<usize>,
    pub parent2: Option<usize>,
    pub availability1: Availability,
    pub availability2: Availability,
    /// The IVs the child can have, known only when both parents are owned.
    pub ivs: Option<IvRanges>,
}

impl Combo {
    pub fn owned_parents(&self) -> usize {
        self.count(Availability::Owned)
    }

    fn count(&self, what: Availability) -> usize {
        usize::from(self.availability1 == what) + usize::from(self.availability2 == what)
    }

    /// Owned parents that breed faster; each halves the breeding time.
    pub fn faster_parents(&self, owned: &[OwnedPal]) -> usize {
        [self.parent1, self.parent2]
            .into_iter()
            .flatten()
            .filter(|&i| owned[i].breeds_faster)
            .count()
    }
}

/// Every pair that breeds `child`, most owned parents first. `breedable` is
/// [`crate::breedable::breedable`]'s answer for the same Pals and setting.
/// `prefer_faster` picks owned Pals with Philanthropist ahead of better IVs.
pub fn parent_combos(
    db: &GameData,
    owned: &[OwnedPal],
    breedable: &Breedable,
    use_gender_reversers: bool,
    child: PalIdx,
    prefer_faster: bool,
) -> Vec<Combo> {
    let by_species = by_species(owned);
    let both_genders: HashMap<PalIdx, bool> = breedable
        .entries
        .iter()
        .map(|e| (e.pal, e.both_genders))
        .collect();
    let best = |pal: PalIdx, gender: Gender, except: Option<usize>| {
        let places = by_species.get(&pal).map_or(&[][..], Vec::as_slice);
        best_owned(
            owned,
            places.iter().copied().filter(|&i| Some(i) != except),
            gender,
            use_gender_reversers,
            prefer_faster,
        )
    };
    let availability = |pal: PalIdx, place: Option<usize>| {
        if place.is_some() {
            Availability::Owned
        } else if both_genders.get(&pal) == Some(&true) {
            // Covers a missing gender, and a second Pal of a species with only one owned.
            Availability::Breedable
        } else if catch_only(db, pal) {
            Availability::CatchOnly
        } else {
            Availability::NotBreedable
        }
    };

    let mut combos: Vec<Combo> = Vec::new();
    for &r in db.rows_for_child(child) {
        let row = db.row(r);
        let (pal1, pal2) = (row.parent1.pal, row.parent2.pal);
        // A hidden form's pairs look like duplicates unless that form is owned.
        if [pal1, pal2]
            .iter()
            .any(|p| is_hidden(db, *p) && !by_species.contains_key(p))
        {
            continue;
        }
        let combo = [Gender::Male, Gender::Female]
            .into_iter()
            .filter(|&gender| allows(row, gender))
            .map(|gender| {
                let parent1 = best(pal1, gender, None);
                // A Pal can't breed with itself, so two of one species are needed.
                let except = parent1.filter(|_| pal1 == pal2);
                let parent2 = best(pal2, opposite(gender), except);
                Combo {
                    row: r,
                    parent1_gender: gender,
                    parent1,
                    parent2,
                    availability1: availability(pal1, parent1),
                    availability2: availability(pal2, parent2),
                    ivs: parent1
                        .zip(parent2)
                        .map(|(a, b)| merge(owned[a].iv_ranges(), owned[b].iv_ranges())),
                }
            })
            // The most owned parents, the fewest reversers, the most that breed faster
            // (when preferred), the most that can be bred, then the best IVs. The first
            // wins a tie.
            .min_by_key(|c| {
                let reverser = |place: Option<usize>, gender: Gender| {
                    usize::from(place.is_some_and(|i| !owned[i].can_be(gender)))
                };
                let ivs = |place: Option<usize>| place.map_or(0, |i| owned[i].total_ivs());
                (
                    Reverse(c.owned_parents()),
                    reverser(c.parent1, c.parent1_gender)
                        + reverser(c.parent2, opposite(c.parent1_gender)),
                    Reverse(if prefer_faster {
                        c.faster_parents(owned)
                    } else {
                        0
                    }),
                    Reverse(c.count(Availability::Breedable)),
                    Reverse(ivs(c.parent1) + ivs(c.parent2)),
                )
            });
        combos.extend(combo);
    }
    combos.sort_by_key(|c| (Reverse(c.owned_parents()), game_order(db, db.row(c.row))));
    combos
}

/// Whether a species only ever comes from a pair of itself.
fn catch_only(db: &GameData, pal: PalIdx) -> bool {
    let rows = db.rows_for_child(pal);
    !rows.is_empty()
        && rows
            .iter()
            .map(|&r| db.row(r))
            .all(|row| row.parent1.pal == pal && row.parent2.pal == pal)
}
