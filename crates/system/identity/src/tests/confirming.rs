//! What the card says of an op before it goes: people and agents by name, and a number nobody has yet, which an
//! earlier step of the same press fills in, as the new account whatever stands there.
use confirming_trait::{Confirming as _, Sending, Words, in_language};

use super::*;
use crate::{Party, ResourceAddress, Rights, Script};

fn said(store: &MockHost, op: &Op, language: &str) -> Option<Words> {
    let sending = Sending {
        op: abi::encode(op),
        by: None,
        once_approved: false,
        block_time: None,
    };
    let ctx = store.query(env(Origin::Root, None, 100));
    let said = Identity::words(&ctx, sending).unwrap();
    in_language(&said, language).cloned()
}

fn title(store: &MockHost, op: &Op) -> String {
    said(store, op, "en").unwrap().title
}

#[test]
fn an_account_still_to_be_made_is_the_new_one_whatever_number_stands_for_it() {
    let store = memory();
    create(&store, b"ada", "Ada");
    let runs = |account| Op::SetScript {
        account,
        script: Some(Script {
            calls: "acme/runner".into(),
            config: "/agents/porter.md".into(),
        }),
    };
    let words = said(&store, &runs(0), "en");
    assert_eq!(words, said(&store, &runs(u64::MAX), "en"));
    let words = words.unwrap();
    assert_eq!(words.title, "acme/runner runs the new account from now on");
    assert_eq!(words.facts[0].value, "/agents/porter.md");
    let alone = Op::SetOwnership {
        account: 0,
        ownership: Ownership::Owner,
    };
    let said_first = title(&store, &alone);
    assert_eq!(said_first, "The new account answers its manager alone");
    let korean = said(&store, &runs(0), "ko").unwrap().title;
    assert_eq!(korean, "앞으로 acme/runner가 새 계정을 움직입니다");
}

#[test]
fn whom_an_agent_answers_is_said_by_name() {
    let store = memory();
    let ada = create(&store, b"ada", "Ada");
    let bob = create(&store, b"bob", "Bob");
    let make = Op::CreateAgent {
        name: "Porter".into(),
    };
    let made = said(&store, &make, "en").unwrap();
    assert_eq!(made.title, "Makes an agent called Porter");
    let account = run(&store, &signed(&store, b"ada"), make).unwrap();
    let now = store.query(env(Origin::Root, None, 100));
    let answers = crate::rules::answers(&now, account).unwrap();
    assert_eq!(answers, Some(Ownership::Anyone));
    assert!(made.follows[1].starts_with("It answers anyone here"));
    let answers = |ownership| Op::SetOwnership { account, ownership };
    let these = Ownership::Listed(vec![Party::Account(ada), Party::Account(bob)]);
    for (op, said) in [
        (answers(Ownership::Anyone), "Porter answers anyone here"),
        (
            answers(Ownership::Owner),
            "Porter answers its manager alone",
        ),
        (
            answers(these),
            "Porter answers only its manager and Ada and Bob",
        ),
        (
            Op::NarrowTo {
                account,
                party: Party::Account(bob),
            },
            "Porter answers only its manager and Bob",
        ),
    ] {
        assert_eq!(title(&store, &op), said);
    }
}

#[test]
fn a_link_says_what_it_opens_and_until_when() {
    let store = memory();
    let op = Op::AddEphemeralKey {
        key: vec![7; 32],
        place: ResourceAddress {
            program: "acme/drive".into(),
            kind: "file".into(),
            id: "/shared/ticket.txt".into(),
        },
        rights: Rights::Read,
        until: 1_798_675_200_000,
        proof: Vec::new(),
    };
    let words = said(&store, &op, "en").unwrap();
    assert_eq!(
        words.title,
        "Whoever has the link can read /shared/ticket.txt"
    );
    let facts = words.facts.iter();
    let facts = facts.map(|fact| (fact.label.as_str(), fact.value.as_str()));
    assert_eq!(
        facts.collect::<Vec<_>>(),
        [
            ("What it opens", "acme/drive · file /shared/ticket.txt"),
            ("Open until", "2026-12-31"),
        ]
    );
}

#[test]
fn an_account_whose_name_another_took_too_is_said_with_its_number() {
    let store = memory();
    let ada = create(&store, b"ada", "Ada");
    let other = create(&store, b"eve", "ada");
    let bob = create(&store, b"bob", "Bob");
    let make = Op::CreateAgent {
        name: "Porter".into(),
    };
    let account = run(&store, &signed(&store, b"bob"), make).unwrap();
    let hands = |manager| title(&store, &Op::SetManager { account, manager });
    assert_eq!(
        hands(other),
        format!("ada (account {other}) manages Porter from now on")
    );
    assert_eq!(
        hands(ada),
        format!("Ada (account {ada}) manages Porter from now on")
    );
    assert_eq!(hands(bob), "Bob manages Porter from now on");
}

#[test]
fn an_op_with_no_words_of_its_own_leaves_the_card_to_its_fields() {
    let store = memory();
    assert_eq!(said(&store, &Op::CarryOn, "en"), None);
}
