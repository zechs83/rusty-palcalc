//! Where a Pal is, for the Pal Location window: its slot in the container it's in, and,
//! for Pals at a base or in a viewing cage, the base's spot on the world map. Those are the
//! only Pals the save (and the original) has a map position for: the base's own position,
//! not where the Pal is standing.
//!
//! The two position formulas are C# `MapCoord` (PalCalc.Model/BaseInstance.cs), checked in
//! `tests/csv_export_parity.rs`.

use palcalc_savegame::{BaseInstance, LocationType, PalLocation, WorldContents};

use crate::location::{Grids, SlotGrid, format_tree_location, slot_grid};

/// A place on the map picture: 0 is its left or top edge, 1 its right or bottom one (C#
/// `MapCoord.NormalizedFromWorldCoord`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapPoint {
    pub x: f64,
    pub y: f64,
}

pub fn map_point(world_x: f64, world_y: f64) -> MapPoint {
    MapPoint {
        x: (world_y + 724400.0) / 1448800.0,
        y: (349400.0 - world_x) / 1448800.0,
    }
}

/// "X, Y" as the in-game map labels a world position (C# `MapCoord.UIFromWorldCoord`,
/// `DisplayCoordsText`), each as .NET `N0` writes it.
pub fn map_coord_text(world_x: f64, world_y: f64) -> String {
    let x = (world_y - 158000.0) / 459.0;
    let y = (world_x + 123888.0) / 459.0;
    format!("{}, {}", n0(x), n0(y))
}

/// .NET `ToString("N0")` in US English: rounded half to even (0.5 is "0", 2.5 is "2"),
/// commas between thousands, and "-0" for a small negative number.
fn n0(value: f64) -> String {
    let rounded = value.round_ties_even();
    let digits = format!("{}", rounded.abs() as u64);
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    if value < 0.0 {
        format!("-{grouped}")
    } else {
        grouped
    }
}

/// The base a Pal is at, or whose viewing cage it's in. `None` elsewhere, and when the
/// save doesn't have that base.
pub fn base_of<'a>(world: &'a WorldContents, location: &PalLocation) -> Option<&'a BaseInstance> {
    let id = &location.container_id;
    match location.location_type {
        LocationType::Base => world
            .bases
            .iter()
            .find(|b| b.container_id.as_ref() == Some(id)),
        LocationType::ViewingCage => world.bases.iter().find(|b| b.viewing_cage_ids.contains(id)),
        _ => None,
    }
}

/// One Pal in the Pal Location window.
#[derive(Debug, Clone, PartialEq)]
pub struct PalPlace {
    /// "Lamball ♂", or "♂ Male" for one of a pair.
    pub name: String,
    /// "Owned by …", or empty.
    pub owner: String,
    /// "Palbox, tab 2 at (1,1)", in the tree's words.
    pub place: String,
    pub grid: Option<SlotGrid>,
    /// Its base's spot on the map picture, and the numbers the game shows there.
    pub base: Option<(MapPoint, String)>,
}

impl PalPlace {
    pub fn new(
        name: String,
        owner: String,
        location: &PalLocation,
        grids: &Grids,
        world: Option<&WorldContents>,
    ) -> PalPlace {
        let base = world.and_then(|w| base_of(w, location));
        PalPlace {
            name,
            owner,
            place: format_tree_location(location, grids),
            grid: slot_grid(location, grids),
            base: base.map(|b| {
                let (x, y) = (b.position.x, b.position.y);
                (map_point(x, y), map_coord_text(x, y))
            }),
        }
    }
}

/// The pins for these Pals: one per base, so a pair at the same base has one.
pub fn pins(places: &[PalPlace]) -> Vec<MapPoint> {
    let mut pins = Vec::new();
    for (point, _) in places.iter().filter_map(|p| p.base.as_ref()) {
        if !pins.contains(point) {
            pins.push(*point);
        }
    }
    pins
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original's own cases (PalCalc.Model.Tests/MapCoordTests.cs).
    #[test]
    fn the_original_positions() {
        for (world_x, world_y, x, y) in [
            (349400.0, -724400.0, 0.0, 0.0),
            (-1099400.0, 724400.0, 1.0, 1.0),
            (-737200.0, -362200.0, 0.25, 0.75),
            (-2548200.0, -2173200.0, -1.0, 2.0),
        ] {
            assert_eq!(map_point(world_x, world_y), MapPoint { x, y });
        }
        assert_eq!(map_coord_text(-582888.0, 617000.0), "1,000, -1,000");
    }

    #[test]
    fn numbers_like_dotnet() {
        assert_eq!(n0(0.0), "0");
        assert_eq!(n0(0.5), "0");
        assert_eq!(n0(1.5), "2");
        assert_eq!(n0(2.5), "2");
        assert_eq!(n0(1234.5), "1,234");
        assert_eq!(n0(-1235.5), "-1,236");
        assert_eq!(n0(999.4), "999");
        assert_eq!(n0(-0.3), "-0");
        assert_eq!(n0(1_234_567.0), "1,234,567");
    }

    fn at(location_type: LocationType, container: &str) -> PalLocation {
        PalLocation {
            container_id: container.into(),
            location_type,
            index: 0,
        }
    }

    #[test]
    fn only_base_and_cage_pals_are_on_the_map() {
        let base = |container: &str, x: f64| BaseInstance {
            id: None,
            owner_guild_id: String::new(),
            container_id: Some(container.into()),
            viewing_cage_ids: vec![format!("{container}-cage")],
            position: palcalc_gvas::Vector { x, y: 0.0, z: 0.0 },
        };
        let world = WorldContents {
            bases: vec![base("one", 0.0), base("two", 45900.0)],
            ..WorldContents::default()
        };
        let place = |location: PalLocation| {
            PalPlace::new(
                "Lamball".into(),
                String::new(),
                &location,
                &Grids::default(),
                Some(&world),
            )
        };
        let worker = place(at(LocationType::Base, "two"));
        let caged = place(at(LocationType::ViewingCage, "two-cage"));
        let other = place(at(LocationType::Base, "one"));
        assert_eq!(worker.base.as_ref().unwrap().1, "-344, 370");
        assert_eq!(worker.base, caged.base);
        // One pin for two Pals at the same base.
        assert_eq!(pins(&[worker.clone(), caged]).len(), 1);
        assert_eq!(pins(&[worker, other]).len(), 2);
        // A base the save doesn't have, and a Palbox: a slot, but no pin.
        for location in [
            at(LocationType::Base, "gone"),
            at(LocationType::Palbox, "one"),
        ] {
            let place = place(location);
            assert!(place.base.is_none() && place.grid.is_some());
            assert!(pins(&[place]).is_empty());
        }
    }
}
