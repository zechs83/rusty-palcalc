//! The world map behind the pins in the Pal Location window, and its camp icon (in
//! `ui/places.slint`). The map is a smaller copy of the original's 8192-pixel one, made with
//!
//! ```text
//! magick PalCalc.UI/Resources/Map.jpeg -strip -filter Lanczos -resize 4096x4096 \
//!     -sampling-factor 4:2:0 -interlace none -quality 85 \
//!     rust/crates/rusty-palcalc/assets/map.jpg
//! ```
//!
//! It takes about 50 MB once read, so it's read when the window opens and dropped when it
//! closes.

use slint::{Image, Rgb8Pixel, SharedPixelBuffer};

const MAP: &[u8] = include_bytes!("../assets/map.jpg");
/// Slint doesn't smooth a picture that's shrunk a lot, so the zoomed-out map uses a copy of
/// this many pixels across.
const SMALL: u32 = 1024;

/// The map as read, before it becomes pictures on the window's thread.
pub struct MapPixels {
    full: SharedPixelBuffer<Rgb8Pixel>,
    small: SharedPixelBuffer<Rgb8Pixel>,
}

fn buffer(picture: &image::RgbImage) -> SharedPixelBuffer<Rgb8Pixel> {
    SharedPixelBuffer::clone_from_slice(picture.as_raw(), picture.width(), picture.height())
}

pub fn read() -> MapPixels {
    let full = image::load_from_memory_with_format(MAP, image::ImageFormat::Jpeg)
        .expect("the map picture reads")
        .into_rgb8();
    let small = image::imageops::thumbnail(&full, SMALL, SMALL);
    MapPixels {
        full: buffer(&full),
        small: buffer(&small),
    }
}

impl MapPixels {
    /// The full map, and the one to draw when zoomed out.
    pub fn into_pictures(self) -> [Image; 2] {
        [self.full, self.small].map(Image::from_rgb8)
    }
}

/// Whether a map drawn this many screen pixels wide should use the full picture.
pub fn needs_full(drawn: f64) -> bool {
    drawn > f64::from(SMALL) * 1.4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_reads() {
        let map = read();
        assert_eq!((map.full.width(), map.full.height()), (4096, 4096));
        assert_eq!((map.small.width(), map.small.height()), (SMALL, SMALL));
        // The sea around the islands, which `ui/places.slint` continues past the edges.
        let sea = map.full.as_slice()[0];
        assert_eq!((sea.r, sea.g, sea.b), (0x0E, 0x17, 0x20));
    }

    /// When the original's map changes (a game update), remake `assets/map.jpg` with the
    /// command above, check a base or two against the game, and put the new size here.
    #[test]
    fn made_from_the_current_original() {
        let original = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../PalCalc.UI/Resources/Map.jpeg"
        );
        assert_eq!(std::fs::metadata(original).unwrap().len(), 3_394_376);
    }
}
