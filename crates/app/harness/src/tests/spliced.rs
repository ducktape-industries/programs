//! A request's spliced parts join into JSON whatever a read's blob holds: a blob that is not JSON
//! string text is left out, and the part in its place names it.
use super::*;
use ::program::{BlobId, HashKind, MockHost};

fn spliced(body: &[u8]) -> (BlobId, String) {
    let host = MockHost::default();
    let exec = host.exec(MockHost::env(PROGRAM));
    let blob = exec
        .blob_put_on(HashKind::Sha256, "read", body.to_vec(), b"read".to_vec())
        .unwrap();
    let message = json!({ "text": crate::reading::shown(1, &blob) }).to_string();
    let marks = [(crate::reading::mark(&blob), blob)];
    let parts = crate::turns::spliced(&exec, 7, b"last", message, &marks).unwrap();
    let held = host.borrow();
    let bytes: Vec<u8> = parts
        .iter()
        .flat_map(|part| held.blobs[part].body.clone())
        .collect();
    let joined: Value = serde_json::from_slice(&bytes).expect("the parts join into one JSON value");
    let text = joined["text"].as_str().expect("the text").to_owned();
    (blob, text)
}

#[test]
fn a_read_whose_blob_is_json_string_text_joins_whole() {
    let (_, text) = spliced(br#"{\"eof\":true}\nnext"#);
    assert_eq!(text, "read at h1: {\"eof\":true}\nnext");
}

#[test]
fn a_read_whose_blob_is_not_json_string_text_is_left_out_and_named() {
    for body in [
        b"raw\ncontrol".as_slice(),
        b"a \"quote\", 1".as_slice(),
        b"cut \\u00".as_slice(),
    ] {
        let (blob, text) = spliced(body);
        let hex = abi::hex(blob.digest());
        assert!(
            text.starts_with(&format!(
                "read at h1: (request part {hex} left out: it is not JSON string text at line "
            )),
            "{text}"
        );
    }
}
