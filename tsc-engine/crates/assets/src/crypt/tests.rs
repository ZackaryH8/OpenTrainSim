use super::*;
use crate::testing::{element, text};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn md5_matches_rfc_1321() {
    assert_eq!(hex(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e");
    assert_eq!(hex(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
    let long = b"12345678901234567890123456789012345678901234567890123456789012345678901234567890";
    assert_eq!(hex(&md5(long)), "57edf4a22be3c955ac49da2e2107b67a");
}

#[test]
fn rc4_matches_known_vector() {
    let mut data = *b"Plaintext";
    Rc4::new(b"Key").apply(&mut data);
    assert_eq!(hex(&data), "bbf316e8d940af0ad3");
}

#[test]
fn rc4_continues_across_calls() {
    let (mut whole, mut parts) = ([7u8; 10], [7u8; 10]);
    Rc4::new(b"k").apply(&mut whole);
    let mut stream = Rc4::new(b"k");
    let (a, b) = parts.split_at_mut(3);
    stream.apply(a);
    stream.apply(b);
    assert_eq!(whole, parts);
}

#[test]
fn sbn_seed_of_the_pack_blueprint_name() {
    // Measured on a game pack whose `_.bin` and `_.sbn` both exist.
    assert_eq!(name_seed("_.sbn"), 180_536_504);
}

#[test]
fn sbn_unscrambles_itself() {
    let data = b"SERZ some blueprint".to_vec();
    let phrases = Phrases::find(&crate::phrases::tests::row()).unwrap();
    let scrambled = decrypt_sbn(&data, "_.sbn", &phrases);
    assert_ne!(scrambled, data);
    assert_eq!(decrypt_sbn(&scrambled, "_.sbn", &phrases), data);
}

#[test]
fn finds_the_key_in_a_blueprint() {
    let tree = element(
        "cBlueprintLoader",
        vec![element(
            "Blueprint",
            vec![element(
                "cDLCBlueprint",
                vec![text("EncryptionKey", "abc123")],
            )],
        )],
    );
    let serz::Node::Element(root) = tree else {
        panic!()
    };
    assert_eq!(key_in(&root).unwrap(), b"abc123");
    assert!(matches!(key_in(&element_root("x")), Err(Error::Missing(_))));
}

fn element_root(name: &str) -> Element {
    let serz::Node::Element(root) = element(name, vec![]) else {
        panic!()
    };
    root
}
