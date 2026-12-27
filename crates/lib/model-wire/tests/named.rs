//! A picture a request names by the blobs that hold its bytes: each blob is asked for once, the
//! picture is put back as the image a request that carried it would hold, as words where a blob is
//! missing, and never spelled while it is still named.
use std::collections::BTreeMap;

use model_wire::adapt::{self, Ask, Credential, Provider};
use model_wire::{Class, Message, PDF, Request, Shown, UserBlock, named};

const PNG: &str = "image/png";

fn blobs(blobs: &[&str]) -> Vec<String> {
    blobs.iter().map(|blob| (*blob).to_owned()).collect()
}

fn asking(content: Vec<Shown>, given: UserBlock) -> Request {
    let result = UserBlock::Result {
        call: "v1".to_owned(),
        failed: false,
        content,
    };
    Request {
        messages: vec![Message::User {
            blocks: vec![result, given],
        }],
        ..Request::default()
    }
}

fn naming() -> Request {
    let content = vec![
        Shown::Text {
            text: "report.pdf".to_owned(),
        },
        Shown::Kept {
            media: PDF.to_owned(),
            blobs: blobs(&["aa", "bb"]),
        },
        Shown::Kept {
            media: PNG.to_owned(),
            blobs: blobs(&["cc"]),
        },
    ];
    let given = UserBlock::Kept {
        media: PNG.to_owned(),
        blobs: blobs(&["aa"]),
    };
    asking(content, given)
}

#[test]
fn a_named_picture_is_put_back_from_its_blobs_in_turn_and_as_words_where_one_is_missing() {
    let mut request = naming();
    let asked: Vec<String> = named::kept(&request).into_iter().collect();
    assert_eq!(asked, ["aa", "bb", "cc"]);
    let read = BTreeMap::from([
        ("aa".to_owned(), Ok(b"one".to_vec())),
        ("bb".to_owned(), Ok(b"two".to_vec())),
        (
            "cc".to_owned(),
            Err("this node does not hold it".to_owned()),
        ),
    ]);
    named::show(&mut request, &read);
    let content = vec![
        Shown::Text {
            text: "report.pdf".to_owned(),
        },
        Shown::Image {
            media: PDF.to_owned(),
            data: "b25ldHdv".to_owned(),
        },
        Shown::Text {
            text: "picture blob cc: not shown, as this node does not hold it".to_owned(),
        },
    ];
    let given = UserBlock::Image {
        media: PNG.to_owned(),
        data: "b25l".to_owned(),
    };
    assert_eq!(request, asking(content, given));
    assert!(named::kept(&request).is_empty());
}

#[test]
fn a_picture_still_named_is_not_spelled_for_any_provider() {
    for provider in [Provider::Anthropic, Provider::Codex] {
        let failure = adapt::spell(provider, &Ask::Turn, &naming(), Credential::Key).unwrap_err();
        assert_eq!(failure.class, Class::Wire, "{provider:?}");
    }
}

#[test]
fn a_named_picture_is_written_as_its_media_and_blobs() {
    let shown = Shown::Kept {
        media: PNG.to_owned(),
        blobs: blobs(&["aa"]),
    };
    let written = serde_json::json!({ "kind": "kept", "media": PNG, "blobs": ["aa"] });
    assert_eq!(serde_json::to_value(&shown).unwrap(), written);
    assert_eq!(
        serde_json::to_value(UserBlock::from(shown)).unwrap(),
        written
    );
}
