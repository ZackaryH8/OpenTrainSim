//! A quick hash for keys that are ids, which the default hasher spends most of a lookup on.
//! It does not withstand keys chosen to collide; the ids of a route are random.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// A map whose keys are ids, such as [`Guid`](crate::Guid)s.
pub type IdMap<K, V> = HashMap<K, V, BuildHasherDefault<IdHasher>>;

/// Mixes in eight bytes at a time.
#[derive(Debug, Clone, Copy, Default)]
pub struct IdHasher(u64);

impl Hasher for IdHasher {
    fn finish(&self) -> u64 {
        // The product's high bits are the well mixed ones, and tables use the low ones too.
        self.0.rotate_left(26)
    }

    fn write(&mut self, bytes: &[u8]) {
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            self.write_u64(u64::from_le_bytes(*word));
        }
        for &byte in rest {
            self.write_u64(byte.into());
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x517c_c1b7_2722_0a95);
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

#[cfg(test)]
mod tests {
    use std::hash::{BuildHasher, BuildHasherDefault};

    use super::*;
    use crate::{End, Guid};

    #[test]
    fn keys_that_differ_little_hash_apart() {
        let hasher = BuildHasherDefault::<IdHasher>::default();
        let mut low = std::collections::HashSet::new();
        for id in 0..256 {
            for end in [End::Start, End::Finish] {
                low.insert(hasher.hash_one((Guid([id, 0]), end)) & 0xffff);
                low.insert(hasher.hash_one((Guid([0, id + 1]), end)) & 0xffff);
            }
        }
        // Of 1024 keys in 65536 places, chance alone has about 8 share one.
        assert!(low.len() > 980, "{}", low.len());
    }
}
