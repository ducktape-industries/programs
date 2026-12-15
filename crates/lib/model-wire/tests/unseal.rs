//! A request's sealed screenshots: each named once, put back opened only where it was taken for the
//! program, agent and node the request names, else as words, and never spelled while still sealed.
use std::collections::BTreeMap;

use model_wire::adapt::{self, Ask, Credential, Provider};
use model_wire::unseal::{self, Unsealed};
use model_wire::{Class, Message, Request, Shown, UserBlock};

const PNG: &str = "image/png";
const HARNESS: &str = "harness";
const NODE: &str = "ab";

fn sealed(blob: &str) -> Shown {
    Shown::SealedImage {
        media: PNG.to_owned(),
        blob: blob.to_owned(),
        agent: 7,
        node: NODE.to_owned(),
    }
}

fn carrying() -> Request {
    let result = UserBlock::Result {
        call: "s1".to_owned(),
        failed: false,
        content: vec![
            Shown::Text {
                text: "screenshot".to_owned(),
            },
            sealed("aa"),
            sealed("bb"),
            sealed("cc"),
        ],
    };
    let given = UserBlock::SealedImage {
        media: PNG.to_owned(),
        blob: "aa".to_owned(),
        agent: 7,
        node: NODE.to_owned(),
    };
    Request {
        messages: vec![Message::User {
            blocks: vec![result, given],
        }],
        ..Request::default()
    }
}

fn opened() -> BTreeMap<String, Unsealed> {
    let shot = |node: &str| Unsealed::Shot {
        bound: unseal::bound(HARNESS, 7, node),
        data: "cGl4".to_owned(),
    };
    BTreeMap::from([
        ("aa".to_owned(), shot(NODE)),
        (
            "bb".to_owned(),
            Unsealed::Words("not this node's".to_owned()),
        ),
        ("cc".to_owned(), shot("cd")),
    ])
}

fn elsewhere(blob: &str) -> String {
    format!(
        "screenshot {blob}: not shown, as it was taken for another program, agent or node than this call's"
    )
}

#[test]
fn each_sealed_image_is_named_once_and_put_back_opened_only_where_it_was_taken_for_the_call() {
    let mut request = carrying();
    let named: Vec<String> = unseal::sealed(&request).into_iter().collect();
    assert_eq!(named, ["aa", "bb", "cc"]);
    unseal::unseal(&mut request, HARNESS, &opened());
    assert!(unseal::sealed(&request).is_empty());
    let image = || Shown::Image {
        media: PNG.to_owned(),
        data: "cGl4".to_owned(),
    };
    let expected = vec![
        UserBlock::Result {
            call: "s1".to_owned(),
            failed: false,
            content: vec![
                Shown::Text {
                    text: "screenshot".to_owned(),
                },
                image(),
                Shown::Text {
                    text: "not this node's".to_owned(),
                },
                Shown::Text {
                    text: elsewhere("cc"),
                },
            ],
        },
        UserBlock::Image {
            media: PNG.to_owned(),
            data: "cGl4".to_owned(),
        },
    ];
    assert_eq!(request.messages, [Message::User { blocks: expected }]);
}

#[test]
fn a_shot_another_program_asks_to_see_is_put_back_as_words() {
    let mut request = carrying();
    unseal::unseal(&mut request, "speech", &opened());
    let Message::User { blocks } = &request.messages[0] else {
        unreachable!()
    };
    assert_eq!(
        blocks[1],
        UserBlock::Text {
            text: elsewhere("aa")
        }
    );
}

#[test]
fn a_sealed_image_left_unopened_is_not_spelled_for_any_provider() {
    for provider in [Provider::Anthropic, Provider::Codex] {
        let failure = adapt::spell(provider, &Ask::Turn, &carrying(), Credential::Key).unwrap_err();
        assert_eq!(failure.class, Class::Wire, "{provider:?}");
    }
}

#[test]
fn a_binding_names_its_program_apart_from_its_agent_and_node() {
    use model_wire::unseal::{bound, bound_as, program_of};
    let sealed = bound("harness", 7, "ab");
    let (program, rest) = program_of(&sealed).unwrap();
    assert_eq!(program, "harness");
    assert_eq!(
        bound_as("ducktape-industries/harness", rest),
        bound("ducktape-industries/harness", 7, "ab")
    );
    assert_eq!(program_of(b"harness"), None);
}
