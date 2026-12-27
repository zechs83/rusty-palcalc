//! Hash maps for the search. The standard ones use a hash that is safe against input chosen
//! to slow it down, which the solver doesn't need and which took a fifth of its time.
//!
//! The results never depend on a map's order: the standard maps' order is random.

use std::hash::{BuildHasherDefault, Hasher};

pub type HashMap<K, V> = std::collections::HashMap<K, V, BuildHasherDefault<FastHasher>>;
pub type HashSet<K> = std::collections::HashSet<K, BuildHasherDefault<FastHasher>>;

/// Mixes in one number at a time with a multiplication.
#[derive(Debug, Default, Clone, Copy)]
pub struct FastHasher(u64);

impl FastHasher {
    #[inline]
    fn add(&mut self, value: u64) {
        // An odd number with well-spread bits. The shift brings the well-mixed high bits
        // down, so a difference in the high bits of `value` isn't lost.
        const SPREAD: u64 = 0xf135_7aea_2e62_a9c5;
        self.0 = (value ^ self.0 ^ (self.0 >> 29)).wrapping_mul(SPREAD);
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut eight = [0; 8];
            eight[..chunk.len()].copy_from_slice(chunk);
            self.add(u64::from_le_bytes(eight));
        }
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.add(value.into());
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.add(value.into());
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }

    // (the signed ones go through the unsigned ones above)

    /// The map uses the low bits to pick a place and the top ones to tell keys apart, so
    /// the well-mixed high bits go to the bottom.
    #[inline]
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::{BuildHasher, Hash};

    fn hash(key: impl Hash) -> u64 {
        BuildHasherDefault::<FastHasher>::default().hash_one(key)
    }

    #[test]
    fn similar_keys_spread_out() {
        // Pairs of small numbers, like Pal and passive numbers: at most a few share a place
        // in a table four times their count.
        let mut places = vec![0; 1 << 16];
        for a in 0u32..128 {
            for b in 0i64..128 {
                places[(hash((a, b)) & 0xffff) as usize] += 1;
            }
        }
        let most = places.iter().max().unwrap();
        assert!(*most <= 8, "{most} keys in one place");
        assert_ne!(hash("ab"), hash("ba"));
        assert_ne!(hash([0i64, 1]), hash([1i64, 0]));
    }
}
