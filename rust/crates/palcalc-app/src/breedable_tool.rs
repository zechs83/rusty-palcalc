//! Find All Breedable's cards (C# `BreedableToolViewModel`): every Pal that can be bred
//! from the chosen ones, grouped by breeding steps, with the parents to use and where they
//! are. palcalc-solver's `breedable` works out the answer; this writes the texts.

use palcalc_data::{GameData, PalIdx, PassiveRef};
use palcalc_savegame::{PalInstance, WorldContents};
use palcalc_solver::breedable::{Breedable, Entry, IvRanges, OwnedPal, breedable};

use crate::clean;
use crate::csv_export::{english, owner_text};
use crate::filters::speeds_breeding;
use crate::load_save::contains_ignore_case;
use crate::location::{Grids, format_tree_location};
use crate::map::PalPlace;
use crate::remembered::dotnet_trim;
use crate::tree::gender_symbol;

/// An owned Pal on a card: a parent to use, or the best one of an owned species.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedCard {
    /// Its place in the save's Pals, for [`Prepared::place`].
    pub pal: usize,
    pub gender_symbol: String,
    /// "Owned by …", or empty (Global Palbox).
    pub owner: String,
    pub place: String,
    /// HP, ATK, DEF.
    pub ivs: [String; 3],
    /// Name, gender, IVs, and place, one per line, for the tooltip.
    pub details: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parent {
    pub name: String,
    /// `None` when this parent has to be bred first.
    pub owned: Option<OwnedCard>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    /// Picks the portrait.
    pub internal_name: String,
    /// HP, ATK, DEF: "50", or "0–50" for a range. `None` for a Pal that can't be reached.
    pub ivs: Option<[String; 3]>,
    /// The owned one with the best IVs, for an owned species.
    pub owned: Option<OwnedCard>,
    /// The two parents, for a Pal that can be bred.
    pub parents: Option<[Parent; 2]>,
}

impl Card {
    /// Whether the search box shows this card. An empty search shows every one.
    pub fn matches(&self, query: &str) -> bool {
        contains_ignore_case(&self.name, dotnet_trim(query))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// "Already Owned"; the title adds how many cards there are.
    pub label: String,
    pub cards: Vec<Card>,
}

/// A group's title and cards while searching. Groups without a match are left out.
pub struct Found<'a> {
    pub title: String,
    pub cards: Vec<&'a Card>,
}

/// The cards that match the search box, with "(3 of 283)" in the titles; without a search,
/// every card and "(283)".
pub fn search<'a>(groups: &'a [Group], query: &str) -> Vec<Found<'a>> {
    let searching = !dotnet_trim(query).is_empty();
    groups
        .iter()
        .filter_map(|group| {
            let cards: Vec<&Card> = group.cards.iter().filter(|c| c.matches(query)).collect();
            let (label, shown, all) = (&group.label, cards.len(), group.cards.len());
            let title = if searching {
                format!("{label} ({shown} of {all})")
            } else {
                format!("{label} ({all})")
            };
            (shown > 0).then_some(Found { title, cards })
        })
        .collect()
}

/// One save Pal as the tools take it.
pub fn owned_pal(db: &GameData, p: &PalInstance) -> OwnedPal {
    OwnedPal {
        pal: p.pal,
        gender: p.gender,
        ivs: [p.iv_hp, p.iv_shot, p.iv_defense],
        breeds_faster: p
            .passives
            .iter()
            .any(|s| matches!(s, PassiveRef::Known(skill) if speeds_breeding(db, *skill))),
        container_id: p.location.container_id.clone(),
        index: p.location.index,
    }
}

/// The chosen Pals and what can be bred from them: the slow part of both tools, kept so
/// Combos By Child can answer for another child without doing it again.
pub struct Prepared {
    pub(crate) db: &'static GameData,
    world: WorldContents,
    /// The chosen Pals, in `world.pals`.
    places: Vec<usize>,
    grids: Grids,
    pub(crate) use_gender_reversers: bool,
    /// The Pals at `places`, in that order, as the calculators take them.
    pub(crate) owned: Vec<OwnedPal>,
    pub(crate) found: Breedable,
}

impl Prepared {
    pub fn new(
        db: &'static GameData,
        world: WorldContents,
        places: Vec<usize>,
        grids: Grids,
        use_gender_reversers: bool,
    ) -> Prepared {
        let owned: Vec<OwnedPal> = places
            .iter()
            .map(|&i| owned_pal(db, &world.pals[i]))
            .collect();
        let found = breedable(db, &owned, use_gender_reversers);
        Prepared {
            db,
            world,
            places,
            grids,
            use_gender_reversers,
            owned,
            found,
        }
    }

    /// Whether this was worked out from these Pals and this Gender Reversers box, so
    /// running again would give the same answer.
    pub fn is_for(&self, places: &[usize], use_gender_reversers: bool) -> bool {
        self.places == places && self.use_gender_reversers == use_gender_reversers
    }
}

/// Find All Breedable's answer: Already Owned, one group for each number of steps, then
/// Not Reachable. Empty groups are left out.
pub fn groups(text: &Prepared) -> Vec<Group> {
    let (db, found) = (text.db, &text.found);
    let mut groups: Vec<Group> = Vec::new();
    for entries in found.entries.chunk_by(|a, b| a.steps == b.steps) {
        groups.push(Group {
            label: match entries[0].steps {
                0 => "Already Owned".into(),
                1 => "1 Step".into(),
                steps => format!("{steps} Steps"),
            },
            cards: entries.iter().map(|e| text.card(e)).collect(),
        });
    }
    if !found.not_reachable.is_empty() {
        groups.push(Group {
            label: "Not Reachable".into(),
            cards: found
                .not_reachable
                .iter()
                .map(|&pal| Card {
                    name: text.name(pal),
                    internal_name: db.pal(pal).internal_name.clone(),
                    ivs: None,
                    owned: None,
                    parents: None,
                })
                .collect(),
        });
    }
    groups
}

impl Prepared {
    fn card(&self, entry: &Entry) -> Card {
        Card {
            name: self.name(entry.pal),
            internal_name: self.db.pal(entry.pal).internal_name.clone(),
            ivs: Some(iv_texts(entry.ivs)),
            owned: entry.owned.map(|i| self.owned(i)),
            parents: entry.source.map(|source| {
                let row = self.db.row(source.row);
                [
                    self.parent(row.parent1.pal, source.parent1),
                    self.parent(row.parent2.pal, source.parent2),
                ]
            }),
        }
    }

    fn parent(&self, pal: PalIdx, owned: Option<usize>) -> Parent {
        Parent {
            name: self.name(pal),
            owned: owned.map(|i| self.owned(i)),
        }
    }

    pub(crate) fn name(&self, pal: PalIdx) -> String {
        let info = self.db.pal(pal);
        clean(&english(&info.localized_names, &info.name))
    }

    /// `i` is a place in the list given to the calculator.
    pub(crate) fn owned(&self, i: usize) -> OwnedCard {
        let pal = self.instance(i);
        let owner = owner_text(&self.world, pal)
            .map(|o| format!("Owned by {o}"))
            .unwrap_or_default();
        let place = format_tree_location(&pal.location, &self.grids);
        let gender_symbol = gender_symbol(pal.gender);
        let mut details = vec![
            format!("{} {gender_symbol}", self.name(pal.pal)),
            format!(
                "HP {}, ATK {}, DEF {}",
                pal.iv_hp, pal.iv_shot, pal.iv_defense
            ),
        ];
        details.extend((!owner.is_empty()).then(|| owner.clone()));
        details.push(place.clone());
        OwnedCard {
            pal: self.places[i],
            gender_symbol,
            owner,
            place,
            ivs: [pal.iv_hp, pal.iv_shot, pal.iv_defense].map(|iv| iv.to_string()),
            details: details.join("\n\n"),
        }
    }

    /// The Pal Location window's text, slot, and base for an [`OwnedCard`]'s Pal.
    pub fn place(&self, pal: usize) -> Option<PalPlace> {
        let i = self.places.iter().position(|&at| at == pal)?;
        let card = self.owned(i);
        let pal = self.instance(i);
        Some(PalPlace::new(
            format!("{} {}", self.name(pal.pal), card.gender_symbol),
            card.owner,
            &pal.location,
            &self.grids,
            Some(&self.world),
        ))
    }

    /// The save's record of the Pal at `i` in the list given to the calculator.
    pub(crate) fn instance(&self, i: usize) -> &PalInstance {
        &self.world.pals[self.places[i]]
    }
}

pub(crate) fn iv_texts(ivs: IvRanges) -> [String; 3] {
    ivs.map(|(min, max)| {
        if min == max {
            min.to_string()
        } else {
            format!("{min}–{max}")
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use palcalc_data::Gender;
    use palcalc_savegame::{LocationType, PalLocation};

    fn pal(db: &GameData, name: &str, gender: Gender, index: i32, iv: i32) -> PalInstance {
        PalInstance {
            pal: db.pal_by_internal_name(name).expect(name),
            instance_id: None,
            external_container_id: None,
            nickname: None,
            level: 1,
            owner_player_id: None,
            location: PalLocation {
                container_id: "box".into(),
                location_type: LocationType::Palbox,
                index,
            },
            gender,
            passives: vec![],
            rank: 1,
            attacks: vec![],
            equipped_attacks: vec![],
            is_on_expedition: false,
            iv_hp: iv,
            iv_shot: iv,
            iv_defense: iv,
            iv_melee: 0,
        }
    }

    fn run(db: &'static GameData, world: WorldContents, places: &[usize]) -> Vec<Group> {
        groups(&Prepared::new(
            db,
            world,
            places.to_vec(),
            Grids::default(),
            false,
        ))
    }

    #[test]
    fn groups_and_cards() {
        let db = GameData::embedded();
        let world = WorldContents {
            pals: vec![
                // Left out of `places` below, so it's never named.
                pal(db, "SheepBall", Gender::Male, 5, 100),
                pal(db, "SheepBall", Gender::Male, 0, 10),
                pal(db, "SheepBall", Gender::Male, 1, 50),
                pal(db, "PinkCat", Gender::Female, 2, 30),
            ],
            ..Default::default()
        };
        let groups = run(db, world, &[1, 2, 3]);
        assert_eq!(groups[0].label, "Already Owned");
        assert_eq!(groups[0].cards.len(), 2);
        let lamball = groups[0].cards.iter().find(|c| c.name == "Lamball");
        let lamball = lamball.expect("Lamball is owned");
        assert_eq!(lamball.ivs, Some(["50", "50", "50"].map(String::from)));
        let owned = lamball.owned.as_ref().expect("the best one");
        assert!(
            owned
                .details
                .starts_with("Lamball ♂\n\nHP 50, ATK 50, DEF 50\n\n")
        );
        assert!(owned.details.ends_with(&owned.place));
        assert!(lamball.parents.is_none());

        assert_eq!(groups[1].label, "1 Step");
        let child = &groups[1].cards[0];
        assert!(child.owned.is_none());
        let parents = child.parents.as_ref().expect("a bred Pal has parents");
        assert!(parents.iter().all(|p| p.owned.is_some()));

        let last = groups.last().unwrap();
        assert_eq!(last.label, "Not Reachable");
        assert!(
            last.cards
                .iter()
                .all(|c| c.ivs.is_none() && c.parents.is_none())
        );
        let titled: usize = groups.iter().map(|g| g.cards.len()).sum();
        assert!(titled > 200);

        assert!(lamball.matches(" LAMB "));
        assert!(!lamball.matches("cattiva"));

        let all = search(&groups, "  ");
        assert_eq!(all.len(), groups.len(), "an empty search shows everything");
        assert_eq!(all[0].title, "Already Owned (2)");
        let found = search(&groups, "lamball");
        assert_eq!(found[0].title, "Already Owned (1 of 2)");
        assert_eq!(found[0].cards[0].name, "Lamball");
        assert_eq!(found.len(), 1, "groups without a match are left out");
        assert!(search(&groups, "zzzz").is_empty());
    }

    #[test]
    fn no_pals() {
        let groups = run(GameData::embedded(), WorldContents::default(), &[]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].label, "Not Reachable");
    }
}
