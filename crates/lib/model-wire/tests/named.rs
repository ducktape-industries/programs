//! A picture a request names by the blobs that hold its bytes: each blob is asked for once, the
//! picture is put back as the image a request that carried it would hold, as words where a blob is
//! missing, and never spelled while it is still named. A request that draws is refused over one missing.
use std::collections::BTreeMap;

use model_wire::adapt::{self, Ask, Credential, Provider};
use model_wire::{
    Class, Image, ImageMask, Message, PDF, Request, ServerTool, Shown, UserBlock, named,
};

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
    named::show(&mut request, &read).unwrap();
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

fn drawing(reference: UserBlock, mask: ImageMask) -> Request {
    let image = Image {
        input_image_mask: Some(mask),
        ..Image::default()
    };
    Request {
        server_tools: vec![ServerTool::ImageGeneration(Box::new(image))],
        messages: vec![Message::User {
            blocks: vec![reference],
        }],
        ..Request::default()
    }
}

fn a_named_drawing() -> Request {
    let reference = UserBlock::Kept {
        media: PNG.to_owned(),
        blobs: blobs(&["aa"]),
    };
    let mask = ImageMask {
        media: PNG.to_owned(),
        blobs: blobs(&["bb"]),
        ..ImageMask::default()
    };
    drawing(reference, mask)
}

#[test]
fn a_drawings_reference_and_mask_are_put_back_as_the_bytes_of_their_blobs() {
    let mut request = a_named_drawing();
    let asked: Vec<String> = named::kept(&request).into_iter().collect();
    assert_eq!(asked, ["aa", "bb"]);
    let failure = adapt::spell(Provider::Codex, &Ask::Turn, &request, Credential::Key).unwrap_err();
    assert_eq!(failure.class, Class::Wire);
    let read = BTreeMap::from([
        ("aa".to_owned(), Ok(b"one".to_vec())),
        ("bb".to_owned(), Ok(b"two".to_vec())),
    ]);
    named::show(&mut request, &read).unwrap();
    let reference = UserBlock::Image {
        media: PNG.to_owned(),
        data: "b25l".to_owned(),
    };
    let mask = ImageMask {
        media: PNG.to_owned(),
        data: "dHdv".to_owned(),
        ..ImageMask::default()
    };
    assert_eq!(request, drawing(reference, mask));
}

#[test]
fn a_drawing_is_refused_over_a_reference_or_a_mask_that_can_not_be_read() {
    for missing in ["aa", "bb"] {
        let mut request = a_named_drawing();
        let mut read = BTreeMap::from([
            ("aa".to_owned(), Ok(b"one".to_vec())),
            ("bb".to_owned(), Ok(b"two".to_vec())),
        ]);
        let why = "this node does not hold it".to_owned();
        read.insert(missing.to_owned(), Err(why));
        let refused = named::show(&mut request, &read).unwrap_err();
        assert_eq!(refused.class, Class::Wire);
        let why = format!("picture blob {missing}: not shown, as this node does not hold it");
        assert_eq!(refused.message, why);
    }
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
