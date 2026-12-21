//! The scrambling of add-on pack content.
//!
//! Spec: `tsc-spec/specs/formats/pack-encryption.md`.
//!
//! Every pack with paid content has a `_.sbn` next to its models: a blueprint that is itself
//! scrambled, and that holds the pack's `EncryptionKey`. The vertex and index blobs of the
//! pack's models are scrambled with that key. Both use RC4; they differ in where the RC4 key
//! comes from.

use serz::Element;
use serz::lookup::text;

use crate::Error;

/// RC4, as the system's cryptographic service provider does it.
#[derive(Clone)]
pub struct Rc4 {
    state: [u8; 256],
    i: u8,
    j: u8,
}

impl Rc4 {
    /// `key` must not be empty.
    pub fn new(key: &[u8]) -> Self {
        let mut state: [u8; 256] = std::array::from_fn(|i| i as u8);
        let mut j = 0u8;
        for i in 0..256 {
            j = j
                .wrapping_add(state[i])
                .wrapping_add(key[i % key.len().max(1)]);
            state.swap(i, j.into());
        }
        Self { state, i: 0, j: 0 }
    }

    /// Scrambles or unscrambles the next bytes of the stream, which are the same operation.
    pub fn apply(&mut self, data: &mut [u8]) {
        for byte in data {
            self.i = self.i.wrapping_add(1);
            self.j = self.j.wrapping_add(self.state[usize::from(self.i)]);
            self.state.swap(self.i.into(), self.j.into());
            let sum = self.state[usize::from(self.i)].wrapping_add(self.state[usize::from(self.j)]);
            *byte ^= self.state[usize::from(sum)];
        }
    }
}

/// The stream that scrambles the blobs of a model: RC4 with the MD5 of the pack's key as its key.
///
/// The blobs are one continuous stream, vertex buffers in order and then the index buffer,
/// starting at the first byte of the first one.
pub fn model_stream(pack_key: &[u8]) -> Rc4 {
    Rc4::new(&md5(pack_key))
}

/// Strings that, by the seed, pick what goes in front of the seed in the key of a `.sbn` file.
const SEED_PHRASES: [&str; 10] = [
    "removed-from-history",
    "removed-from-history",
    "removed-from-history",
    "removed-from-history",
    "removed-from-history",
    "removed-from-history",
    "removed-from-history",
    "removed-from-history",
    "removed-from-history",
    "removed-from-history",
];

/// The number a file name stands for, which picks the phrase and goes into the key.
fn name_seed(name: &str) -> u32 {
    let hash = name.bytes().fold(0i32, |hash, byte| {
        i32::from(byte as i8).wrapping_add(hash.wrapping_mul(37))
    });
    hash.wrapping_abs() as u32
}

/// Unscrambles a `.sbn` file, whose key depends only on its name (without the folder).
pub fn decrypt_sbn(bytes: &[u8], name: &str) -> Vec<u8> {
    let seed = name_seed(name);
    let mut input = SEED_PHRASES[seed as usize % SEED_PHRASES.len()]
        .as_bytes()
        .to_vec();
    input.extend(seed.to_le_bytes());
    let mut data = bytes.to_vec();
    Rc4::new(&md5(&input)).apply(&mut data);
    data
}

/// The `EncryptionKey` in the blueprint of a pack: the content of its `_.bin`, or of its `_.sbn`
/// after [`decrypt_sbn`].
pub fn read_pack_key(blueprint: &[u8]) -> Result<Vec<u8>, Error> {
    let document = serz::read(blueprint)?.ok_or(Error::Empty)?;
    key_in(&document.root)
}

fn key_in(root: &Element) -> Result<Vec<u8>, Error> {
    let mut pending = vec![root];
    while let Some(element) = pending.pop() {
        if &*element.name == "cDLCBlueprint" {
            return text(element, "EncryptionKey")
                .filter(|key| !key.is_empty())
                .map(|key| key.as_bytes().to_vec())
                .ok_or(Error::Missing("EncryptionKey"));
        }
        pending.extend(children(element));
    }
    Err(Error::Missing("cDLCBlueprint"))
}

fn children(element: &Element) -> impl Iterator<Item = &Element> {
    element.children.iter().filter_map(|node| match node {
        serz::Node::Element(child) => Some(child),
        _ => None,
    })
}

/// MD5 (RFC 1321).
pub fn md5(data: &[u8]) -> [u8; 16] {
    const SHIFT: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let table: [u32; 64] =
        std::array::from_fn(|i| ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32);
    let mut state: [u32; 4] = [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];

    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend(((data.len() as u64).wrapping_mul(8)).to_le_bytes());

    for block in padded.chunks_exact(64) {
        let words: [u32; 16] = std::array::from_fn(|i| {
            u32::from_le_bytes([
                block[4 * i],
                block[4 * i + 1],
                block[4 * i + 2],
                block[4 * i + 3],
            ])
        });
        let [mut a, mut b, mut c, mut d] = state;
        for i in 0..64 {
            let (mix, word) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let next = b.wrapping_add(
                a.wrapping_add(mix)
                    .wrapping_add(table[i])
                    .wrapping_add(words[word])
                    .rotate_left(SHIFT[i]),
            );
            (a, d, c, b) = (d, c, b, next);
        }
        state = [
            state[0].wrapping_add(a),
            state[1].wrapping_add(b),
            state[2].wrapping_add(c),
            state[3].wrapping_add(d),
        ];
    }
    let mut out = [0; 16];
    for (chunk, word) in out.chunks_exact_mut(4).zip(state) {
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests;
