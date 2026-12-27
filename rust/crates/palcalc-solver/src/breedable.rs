//! Which Pals can be bred from the owned ones (C# `BreedableCalculator`), for the Find All
//! Breedable tool: every species, by how many breeding steps it takes to reach it.
//! Passives, attacks, and the search settings other than Gender Reversers don't matter.
//!
//! `tests/breedable_parity.rs` compares every answer with the C# calculator.

use std::collections::HashMap;

use palcalc_data::{BreedingRow, GameData, Gender, PalIdx, RowIdx};

/// An owned Pal, as much of it as the tools read.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnedPal {
    pub pal: PalIdx,
    /// Pals saved without a gender ([`Gender::None`]) are never used, like C#.
    pub gender: Gender,
    /// HP, ATK, DEF.
    pub ivs: [i32; 3],
    /// Has a passive that makes breeding faster (Philanthropist).
    pub breeds_faster: bool,
    /// Where it is. Only settles ties, so the same Pal is named each time.
    pub container_id: String,
    pub index: i32,
}

impl OwnedPal {
    pub(crate) fn total_ivs(&self) -> i32 {
        self.ivs.iter().sum()
    }

    pub(crate) fn iv_ranges(&self) -> IvRanges {
        self.ivs.map(|iv| (iv, iv))
    }

    /// C# `Gender.HasFlag(gender)`, for male or female.
    pub(crate) fn can_be(&self, gender: Gender) -> bool {
        flags(self.gender) & flags(gender) == flags(gender)
    }
}

/// Lowest and highest IV, for HP, ATK, and DEF.
pub type IvRanges = [(i32, i32); 3];

/// C# `IV_Value.Merge` for each stat.
pub(crate) fn merge(a: IvRanges, b: IvRanges) -> IvRanges {
    std::array::from_fn(|i| (a[i].0.min(b[i].0), a[i].1.max(b[i].1)))
}

/// One pair of parents, by species, and the owned Pals to use (places in the list given to
/// [`breedable`]). `None` means that parent has to be bred first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source {
    pub row: RowIdx,
    pub parent1: Option<usize>,
    pub parent2: Option<usize>,
}

/// A species that is owned or can be bred.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub pal: PalIdx,
    /// Breeding steps needed; 0 for an owned species.
    pub steps: i32,
    /// `None` for an owned species.
    pub source: Option<Source>,
    /// The owned one with the best IVs, for an owned species.
    pub owned: Option<usize>,
    /// The IVs of [`Entry::owned`], or what a child of [`Entry::source`] can have.
    pub ivs: IvRanges,
    /// Both genders are owned or can be bred. An owned species has 0 steps either way.
    pub both_genders: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Breedable {
    /// By steps, then the game's own order.
    pub entries: Vec<Entry>,
    /// Species that can't be reached, in the game's own order.
    pub not_reachable: Vec<PalIdx>,
}

/// Flower Gumoss and Gold Chikipi share a name with the common form, so they'd look like
/// duplicates. They are left out of the answers but can still be parents when owned.
pub fn is_hidden(db: &GameData, pal: PalIdx) -> bool {
    matches!(
        db.pal(pal).internal_name.as_str(),
        "PlantSlime_Flower" | "ChickenPal_Gold"
    )
}

/// The usable owned Pals of each species, as places in `owned`.
pub(crate) fn by_species(owned: &[OwnedPal]) -> HashMap<PalIdx, Vec<usize>> {
    let mut found: HashMap<PalIdx, Vec<usize>> = HashMap::new();
    for (i, p) in owned.iter().enumerate() {
        if p.gender != Gender::None {
            found.entry(p.pal).or_default().push(i);
        }
    }
    found
}

/// The owned Pal to use as a parent of this gender, or `None` when there isn't one. With
/// `prefer_faster`, one that breeds faster comes before better IVs, but after the gender.
pub(crate) fn best_owned(
    owned: &[OwnedPal],
    places: impl Iterator<Item = usize>,
    gender: Gender,
    use_gender_reversers: bool,
    prefer_faster: bool,
) -> Option<usize> {
    places
        .filter(|&i| use_gender_reversers || owned[i].can_be(gender))
        .min_by(|&a, &b| {
            let (a, b) = (&owned[a], &owned[b]);
            b.can_be(gender)
                .cmp(&a.can_be(gender))
                .then_with(|| {
                    (prefer_faster && b.breeds_faster).cmp(&(prefer_faster && a.breeds_faster))
                })
                .then_with(|| best_first(a, b))
        })
}

/// Highest IVs first, then by place.
fn best_first(a: &OwnedPal, b: &OwnedPal) -> std::cmp::Ordering {
    b.total_ivs()
        .cmp(&a.total_ivs())
        .then_with(|| a.container_id.cmp(&b.container_id))
        .then_with(|| a.index.cmp(&b.index))
}

/// Whether the row allows its first parent to be `gender` and its second the opposite.
pub(crate) fn allows(row: &BreedingRow, gender: Gender) -> bool {
    let fits = |rule: Gender, gender: Gender| {
        matches!(rule, Gender::Wildcard | Gender::OppositeWildcard) || rule == gender
    };
    fits(row.parent1.gender, gender) && fits(row.parent2.gender, opposite(gender))
}

pub(crate) fn opposite(gender: Gender) -> Gender {
    match gender {
        Gender::Male => Gender::Female,
        _ => Gender::Male,
    }
}

const MALE: u8 = 0b0001;
const FEMALE: u8 = 0b0010;
const BOTH: u8 = MALE | FEMALE;

/// C# `PalGender`'s flag values.
fn flags(gender: Gender) -> u8 {
    match gender {
        Gender::Male => MALE,
        Gender::Female => FEMALE,
        Gender::Wildcard => BOTH,
        Gender::OppositeWildcard => 0b0100,
        Gender::None => 0b1000,
    }
}

/// The genders of a species there are so far, and the steps it took.
#[derive(Clone, Copy)]
struct Available {
    steps: i32,
    genders: u8,
}

struct Finder<'a> {
    db: &'a GameData,
    owned: &'a [OwnedPal],
    by_species: HashMap<PalIdx, Vec<usize>>,
    use_gender_reversers: bool,
}

impl Finder<'_> {
    fn can_pair_as(&self, row: &BreedingRow, gender: Gender, genders1: u8, genders2: u8) -> bool {
        let have = self.use_gender_reversers
            || (genders1 & flags(gender) != 0 && genders2 & flags(opposite(gender)) != 0);
        have && allows(row, gender)
    }

    fn best(&self, pal: PalIdx, gender: Gender) -> Option<usize> {
        let places = self.by_species.get(&pal).map_or(&[][..], Vec::as_slice);
        best_owned(
            self.owned,
            places.iter().copied(),
            gender,
            self.use_gender_reversers,
            false,
        )
    }

    /// The owned Pals for a pair: the gender order with the most right genders, then the
    /// best IVs.
    fn parents(
        &self,
        row: &BreedingRow,
        genders1: u8,
        genders2: u8,
    ) -> (Option<usize>, Option<usize>) {
        let score = |gender: Gender, parent: Option<usize>| match parent {
            Some(i) => (
                i32::from(self.owned[i].can_be(gender)),
                self.owned[i].total_ivs(),
            ),
            None => (0, 0),
        };
        let mut best: Option<((i32, i32), _)> = None;
        for gender in [Gender::Male, Gender::Female] {
            if !self.can_pair_as(row, gender, genders1, genders2) {
                continue;
            }
            let pair = (
                self.best(row.parent1.pal, gender),
                self.best(row.parent2.pal, opposite(gender)),
            );
            let (a, b) = (score(gender, pair.0), score(opposite(gender), pair.1));
            let rank = (a.0 + b.0, a.1 + b.1);
            // Male first wins a tie.
            if best.is_none_or(|(r, _)| rank > r) {
                best = Some((rank, pair));
            }
        }
        best.map_or((None, None), |(_, pair)| pair)
    }
}

/// Every species, by the breeding steps needed to reach it from `owned`.
pub fn breedable(db: &GameData, owned: &[OwnedPal], use_gender_reversers: bool) -> Breedable {
    let find = Finder {
        db,
        owned,
        by_species: by_species(owned),
        use_gender_reversers,
    };
    let mut available: HashMap<PalIdx, Available> = HashMap::new();
    let mut entries: HashMap<PalIdx, Entry> = HashMap::new();
    for (&pal, places) in &find.by_species {
        let genders = places.iter().fold(0, |g, &i| g | flags(owned[i].gender));
        available.insert(pal, Available { steps: 0, genders });
        let best = places
            .iter()
            .copied()
            .min_by(|&a, &b| best_first(&owned[a], &owned[b]))
            .expect("a species in the list has a Pal");
        entries.insert(
            pal,
            Entry {
                pal,
                steps: 0,
                source: None,
                owned: Some(best),
                ivs: owned[best].iv_ranges(),
                both_genders: false,
            },
        );
    }

    // A pair of the same species only breeds that species again.
    let candidates: Vec<RowIdx> = if find.by_species.len() < 2 {
        Vec::new()
    } else {
        (0..db.breeding.len() as u32)
            .map(RowIdx)
            .filter(|&r| db.row(r).parent1.pal != db.row(r).parent2.pal)
            .collect()
    };

    // Each step only uses what there was at the end of the step before. A step can add
    // nothing but the other gender of an owned species, so a step can have no new Pals.
    for steps in 1.. {
        let mut new_sources: HashMap<PalIdx, (RowIdx, (i32, i32, i32))> = HashMap::new();
        let mut new_genders: Vec<PalIdx> = Vec::new();
        for &r in &candidates {
            let row = db.row(r);
            let (Some(a), Some(b)) = (
                available.get(&row.parent1.pal),
                available.get(&row.parent2.pal),
            ) else {
                continue;
            };
            let child = available.get(&row.child);
            if child.is_some_and(|c| c.genders == BOTH || new_genders.contains(&row.child)) {
                continue;
            }
            if !find.can_pair_as(row, Gender::Male, a.genders, b.genders)
                && !find.can_pair_as(row, Gender::Female, a.genders, b.genders)
            {
                continue;
            }
            if child.is_some() {
                new_genders.push(row.child);
                continue;
            }
            // The parents with the fewest steps, then the game's own order.
            let (i, j) = game_order(find.db, row);
            let rank = (a.steps + b.steps, i, j);
            if new_sources
                .get(&row.child)
                .is_none_or(|(_, best)| rank < *best)
            {
                new_sources.insert(row.child, (r, rank));
            }
        }
        if new_sources.is_empty() && new_genders.is_empty() {
            break;
        }

        // Worked out from the genders of this step, before any are added.
        let new_entries: Vec<Entry> = new_sources
            .iter()
            .map(|(&pal, &(r, _))| {
                let row = db.row(r);
                let (parent1, parent2) = find.parents(
                    row,
                    available[&row.parent1.pal].genders,
                    available[&row.parent2.pal].genders,
                );
                let ivs = |place: Option<usize>, pal: PalIdx| match place {
                    Some(i) => owned[i].iv_ranges(),
                    None => entries[&pal].ivs,
                };
                Entry {
                    pal,
                    steps,
                    source: Some(Source {
                        row: r,
                        parent1,
                        parent2,
                    }),
                    owned: None,
                    ivs: merge(ivs(parent1, row.parent1.pal), ivs(parent2, row.parent2.pal)),
                    both_genders: false,
                }
            })
            .collect();
        for entry in new_entries {
            let genders = BOTH;
            available.insert(entry.pal, Available { steps, genders });
            entries.insert(entry.pal, entry);
        }
        for pal in new_genders {
            if let Some(a) = available.get_mut(&pal) {
                a.genders = BOTH;
            }
        }
    }

    let order = |pal: PalIdx| (db.pal(pal).internal_index, pal);
    let mut not_reachable: Vec<PalIdx> = db
        .pal_entries()
        .map(|(pal, _)| pal)
        .filter(|pal| !available.contains_key(pal) && !is_hidden(db, *pal))
        .collect();
    not_reachable.sort_by_key(|&pal| order(pal));
    let mut entries: Vec<Entry> = entries
        .into_values()
        .filter(|e| !is_hidden(db, e.pal))
        .map(|e| Entry {
            both_genders: available[&e.pal].genders & BOTH == BOTH,
            ..e
        })
        .collect();
    entries.sort_by_key(|e| (e.steps, order(e.pal)));
    Breedable {
        entries,
        not_reachable,
    }
}

/// The parents' places in the game's own Pal list, lowest first.
pub(crate) fn game_order(db: &GameData, row: &BreedingRow) -> (i32, i32) {
    let a = db.pal(row.parent1.pal).internal_index;
    let b = db.pal(row.parent2.pal).internal_index;
    (a.min(b), a.max(b))
}
