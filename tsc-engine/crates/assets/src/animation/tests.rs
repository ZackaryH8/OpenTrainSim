use super::*;

/// One node `door`: two translation keys and three rotation keys.
fn file(duration: f32) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend(0.4f32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut name = b"open".to_vec();
    name.resize(64, 0xAA);
    name[4] = 0;
    bytes.extend(name);
    bytes.extend(duration.to_le_bytes());
    bytes.extend(1u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    bytes.extend(1u32.to_le_bytes());

    let mut node = b"door".to_vec();
    node.resize(32, 0);
    bytes.extend(node);
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(3u32.to_le_bytes());
    bytes.extend([0u8; 8]);
    for step in [0.5f32, 0.0, 0.0] {
        bytes.extend(step.to_le_bytes());
    }
    for base in [1.0f32, 2.0, 3.0] {
        bytes.extend(base.to_le_bytes());
    }
    bytes.extend([0u8; 4]);

    bytes.extend(0u32.to_le_bytes());
    bytes.extend((1u32 << 21).to_le_bytes());
    // Identity, identity, then a quarter turn about x. Words are x, y, z.
    let half = |v: f32| (v * 16384.0 + 16384.0).round() as u16;
    let full = |v: f32| (v * 32768.0 + 32768.0).round().min(65535.0) as u16;
    let s = std::f32::consts::FRAC_1_SQRT_2;
    for (x, w_negative) in [(0.0, false), (0.0, false), (s, false)] {
        let a = half(x) | if w_negative { 0x8000 } else { 0 };
        for word in [a, half(0.0), full(0.0)] {
            bytes.extend(word.to_le_bytes());
        }
    }
    bytes.extend([0xEE; 2]);
    bytes
}

#[test]
fn reads_names_and_keys() {
    let animation = read_animation(&file(0.1)).unwrap();
    assert_eq!(animation.name, "open");
    assert_eq!(animation.tracks.len(), 1);
    let track = &animation.tracks[0];
    assert_eq!(track.node, "door");
    assert_eq!(track.translations, [[1.0, 2.0, 3.0], [1.5, 2.0, 3.0]]);
    assert_eq!(track.rotations.len(), 3);
    assert!((track.rotations[2].quaternion[0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
    assert!(!track.mirrored);
}

#[test]
fn the_top_bits_choose_the_sign_of_w_and_negation() {
    assert!(rotation(0x8000 | 16384, 16384, 32768).quaternion[3] <= 0.0);
    assert!(rotation(16384, 16384, 32768).quaternion[3] >= 0.0);
    assert!(!rotation(16384, 16384, 32768).negate);
    assert!(rotation(16384, 0x8000 | 16384, 32768).negate);
}

#[test]
fn translations_take_x_from_the_top_bits() {
    let mut bytes = file(1.0);
    // Key 1 of the translations: x = 2, y = 1, z = 3.
    let at = HEADER + RECORD + 4;
    let raw = (2u32 << 21) | (1 << 10) | 3;
    bytes[at..at + 4].copy_from_slice(&raw.to_le_bytes());
    // Steps of 1 and bases of 0 on every axis.
    let record = HEADER;
    for i in 0..3 {
        bytes[record + 48 + 4 * i..][..4].copy_from_slice(&1.0f32.to_le_bytes());
        bytes[record + 60 + 4 * i..][..4].copy_from_slice(&0.0f32.to_le_bytes());
    }
    let animation = read_animation(&bytes).unwrap();
    assert_eq!(animation.tracks[0].translations[1], [2.0, 1.0, 3.0]);
}

#[test]
fn a_flipped_first_key_is_blended_negated() {
    let key = |negate| RotationKey {
        quaternion: [0.0, 0.0, 0.0, 1.0],
        negate,
    };
    let held = rotation_at(&[key(true), key(false)], 0, 0.0).unwrap();
    assert_eq!(held, [0.0, 0.0, 0.0, -1.0]);
    // Halfway: -0.5 + 0.5 cancels, which the game also gets.
    let halfway = rotation_at(&[key(true), key(false)], 0, 0.5).unwrap();
    assert_eq!(halfway, [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn a_time_just_short_of_a_key_is_on_it() {
    assert_eq!(key_at(1.0 / 30.0 - 0.00001), (1, 0.0));
    let (key, fraction) = key_at(1.5 / 30.0);
    assert_eq!(key, 1);
    assert!((fraction - 0.5).abs() < 1e-4);
}

#[test]
fn samples_between_keys_and_holds_the_ends() {
    let animation = read_animation(&file(1.0 / 30.0)).unwrap();
    let at = |time| animation.sample(time).next().unwrap();
    assert_eq!(at(0.0).translation, Some([1.0, 2.0, 3.0]));
    assert_eq!(at(5.0).translation, Some([1.5, 2.0, 3.0]));
    let middle = at(0.5 / 30.0).translation.unwrap();
    assert!((middle[0] - 1.25).abs() < 1e-5);
}

#[test]
fn a_cut_short_file_is_an_error() {
    let bytes = file(0.1);
    assert!(read_animation(&bytes[..40]).is_err());
    assert!(read_animation(&bytes[..bytes.len() - 8]).is_err());
}
