//! What a signer reads of an op that names a key: the key's own text where all of it can be seen,
//! else its bytes.
use describe::Value;

use crate::{Op, Party, describe as described};

fn key_of(key: &[u8]) -> Value {
    let transfer = Op::Transfer {
        program: "ducktape-industries/forge".into(),
        key: key.to_vec(),
        to: Party::Group(1),
    };
    let said = described(&transfer);
    assert_eq!(said.title, "Transfer · ducktape-industries/forge");
    let [key, to] = said.fields.as_slice() else {
        panic!("a key and whom it goes to: {said:?}");
    };
    assert_eq!((key.label.as_str(), to.label.as_str()), ("key", "to"));
    key.value.clone()
}

#[test]
fn a_key_whose_every_letter_can_be_seen_reads_as_its_text() {
    assert_eq!(key_of(b"k/auth\0\0"), Value::text("k/auth"));
    assert_eq!(key_of(b"k/auth"), Value::text("k/auth"));
    let long = "k/ducktape-system-modules-archive-of-2026";
    assert_eq!(key_of(long.as_bytes()), Value::text(long));
    let korean = "p/shared/디자인";
    assert_eq!(key_of(korean.as_bytes()), Value::text(korean));
}

#[test]
fn a_key_with_a_letter_no_one_sees_reads_as_its_bytes() {
    for key in [
        &b""[..],
        b"\0\0",
        b"k/\0\0\0\0\0\0\0\x07",
        b"k/auth\0\0x",
        b"k/two words",
        "k/\u{202e}htua".as_bytes(),
        "k/au\u{200b}th".as_bytes(),
        &[b'k', b'/', 0xff],
    ] {
        assert_eq!(key_of(key), Value::bytes(key), "{key:?}");
    }
}
