//! Where a Pal is, for the Pal Location window: its slot in the container it's in, and,
//! for Pals at a base or in a viewing cage, the base's spot on the world map. Those are the
//! only Pals the save (and the original) has a map position for: the base's own position,
//! not where the Pal is standing.
//!
//! The two position formulas are C# `MapCoord` (PalCalc.Model/BaseInstance.cs), checked in
//! `tests/csv_export_parity.rs`.

use palcalc_savegame::{BaseInstance, LocationType, PalLocation, WorldContents};

use crate::location::{Grids, SlotGrid, format_tree_location, slot_grid};
use crate::tree::{ViewState, pad};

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

/// The zoom and position of the map in its window. The picture is square and measures
/// [`MAP_SIZE`] at zoom 1; the frame is measured in the window's pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct MapView {
    view: ViewState,
    frame: (f64, f64),
    pins: Vec<MapPoint>,
    /// The user zoomed or dragged, so a resize keeps their view.
    moved: bool,
}

const MAP_SIZE: f64 = 1000.0;
/// How far a single pin is zoomed in, from the whole map (as in the original).
const PIN_ZOOM: f64 = 3.5;
/// The picture is drawn at most twice its own size (4096 pixels).
const MOST_ZOOM: f64 = 8.192;

impl MapView {
    pub fn new(pins: Vec<MapPoint>) -> MapView {
        MapView {
            view: ViewState::IDENTITY,
            frame: (0.0, 0.0),
            pins,
            moved: false,
        }
    }

    pub fn pins(&self) -> &[MapPoint] {
        &self.pins
    }

    /// The zoom that shows the whole map.
    fn whole_zoom(&self) -> f64 {
        (self.frame.0.min(self.frame.1) / MAP_SIZE).min(MOST_ZOOM)
    }

    /// The window was laid out or changed size.
    pub fn resize(&mut self, width: f64, height: f64) {
        self.frame = (width.max(1.0), height.max(1.0));
        if self.moved {
            self.view.zoom = self.view.zoom.max(self.whole_zoom());
            self.view = self
                .view
                .clamp_to(MAP_SIZE, MAP_SIZE, self.frame.0, self.frame.1);
        } else {
            self.show_pins();
        }
    }

    pub fn show_whole(&mut self) {
        self.moved = true;
        self.look_at(MapPoint { x: 0.5, y: 0.5 }, self.whole_zoom());
    }

    /// Zoomed in on the pin, or far enough out to show them all.
    pub fn show_pins(&mut self) {
        self.moved = false;
        let span = |of: fn(&MapPoint) -> f64| {
            let least = self.pins.iter().map(of).fold(f64::INFINITY, f64::min);
            let most = self.pins.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
            (least, most)
        };
        let (left, right) = span(|p| p.x);
        let (top, bottom) = span(|p| p.y);
        let whole = self.whole_zoom();
        if self.pins.is_empty() {
            self.look_at(MapPoint { x: 0.5, y: 0.5 }, whole);
            return;
        }
        // Pins far apart take up to 70% of the frame.
        let apart = (right - left).max(bottom - top).max(0.0001);
        let zoom = whole * PIN_ZOOM.min(0.7 / apart).max(1.0);
        let middle = MapPoint {
            x: (left + right) / 2.0,
            y: (top + bottom) / 2.0,
        };
        self.look_at(middle, zoom.min(MOST_ZOOM));
    }

    /// Puts a point in the middle, or as near it as the map's edges allow.
    fn look_at(&mut self, point: MapPoint, zoom: f64) {
        let (width, height) = self.frame;
        self.view = ViewState::clamp_scroll(
            zoom,
            point.x * MAP_SIZE * zoom - width / 2.0,
            point.y * MAP_SIZE * zoom - height / 2.0,
            MAP_SIZE,
            MAP_SIZE,
            width,
            height,
        );
    }

    /// Zooms around a point of the frame, or its middle.
    pub fn zoom(&mut self, factor: f64, around: Option<(f64, f64)>) {
        let (width, height) = self.frame;
        let (x, y) = around.unwrap_or((width / 2.0, height / 2.0));
        let limits = (self.whole_zoom(), MOST_ZOOM);
        self.moved = true;
        self.view = self
            .view
            .zoom_within(limits, factor, x, y, MAP_SIZE, MAP_SIZE, width, height);
    }

    pub fn pan(&mut self, dx: f64, dy: f64) {
        self.moved = true;
        self.view = self
            .view
            .pan(dx, dy, MAP_SIZE, MAP_SIZE, self.frame.0, self.frame.1);
    }

    /// Where the picture sits in the frame: its left, its top, and its size.
    pub fn picture(&self) -> (f64, f64, f64) {
        let (pad_x, pad_y) = pad(
            MAP_SIZE,
            MAP_SIZE,
            self.frame.0,
            self.frame.1,
            self.view.zoom,
        );
        (
            pad_x - self.view.scroll_x,
            pad_y - self.view.scroll_y,
            MAP_SIZE * self.view.zoom,
        )
    }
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

    /// Where a point of the map is in the frame.
    fn seen(view: &MapView, point: MapPoint) -> (f64, f64) {
        let (x, y, size) = view.picture();
        (x + point.x * size, y + point.y * size)
    }

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01
    }

    #[test]
    fn the_map_opens_on_the_pin_and_stays_in_its_frame() {
        let pin = MapPoint { x: 0.4, y: 0.6 };
        let mut view = MapView::new(vec![pin]);
        view.resize(600.0, 500.0);
        assert!(near(seen(&view, pin), (300.0, 250.0)));
        assert!((view.picture().2 - 1750.0).abs() < 0.01, "3.5 times 500");
        // Until the user moves it, a new size centers the pin again.
        view.resize(800.0, 700.0);
        assert!(near(seen(&view, pin), (400.0, 350.0)));

        // The point under the pointer stays there while zooming.
        let at = (100.0, 650.0);
        let (x, y, size) = view.picture();
        let under = MapPoint {
            x: (at.0 - x) / size,
            y: (at.1 - y) / size,
        };
        view.zoom(1.5, Some(at));
        assert!(near(seen(&view, under), at));

        // No drag or zoom shows anything past the map's edges.
        for (dx, dy) in [(1e6, 0.0), (0.0, 1e6), (-1e6, -1e6)] {
            view.pan(dx, dy);
            let (x, y, size) = view.picture();
            assert!(x <= 0.0 && y <= 0.0 && x + size >= 800.0 && y + size >= 700.0);
        }
        for _ in 0..40 {
            view.zoom(1.2, None);
        }
        assert!((view.picture().2 - 8192.0).abs() < 0.01);
        for _ in 0..40 {
            view.zoom(0.5, None);
        }
        // Zoomed out, the whole square map is in the middle of the wider frame.
        let whole = view.picture();
        assert!(near((whole.0, whole.1), (50.0, 0.0)) && (whole.2 - 700.0).abs() < 0.01);
        view.show_pins();
        view.show_whole();
        assert_eq!(view.picture(), whole);
    }

    #[test]
    fn pins_near_an_edge_or_far_apart_are_all_shown() {
        for pins in [
            vec![MapPoint { x: 0.01, y: 0.99 }],
            vec![MapPoint { x: 0.1, y: 0.2 }, MapPoint { x: 0.9, y: 0.5 }],
            vec![MapPoint { x: 0.5, y: 0.5 }, MapPoint { x: 0.51, y: 0.5 }],
            vec![],
        ] {
            let mut view = MapView::new(pins.clone());
            view.resize(620.0, 580.0);
            for pin in pins {
                let (x, y) = seen(&view, pin);
                assert!((0.0..=620.0).contains(&x) && (0.0..=580.0).contains(&y));
            }
            assert!(view.picture().2 >= 580.0);
        }
    }
}
