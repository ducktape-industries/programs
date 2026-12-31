//! What the card says of an op before it goes: people and agents by name, and a number nobody has yet, which an
//! earlier step of the same press fills in, as the new account whatever stands there.
use confirming_trait::{Confirming as _, Sending, Words, in_language};

use super::*;
use crate::{Answering, Change, Opening, Party, ResourceAddress, Rights, Script};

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
    let asks = "앞으로 acme/runner가 새 계정을 대신해 작업을 실행하도록 할까요?";
    assert_eq!(korean, asks);
}

#[test]
fn an_invite_says_for_how_long_whoever_has_it_can_come_in() {
    let store = memory();
    let key = vec![9; 32];
    let within = |op: &Op, language| said(&store, op, language).unwrap().follows;
    let longest = Op::Invite { key: key.clone() };
    assert_eq!(within(&longest, "en"), ["It works once, within 3 days."]);
    let chosen = [
        (3 * 24 * 60, "It works once, within 3 days."),
        (24 * 60, "It works once, within a day."),
        (60, "It works once, within an hour."),
        (90, "It works once, within 90 minutes."),
    ];
    for (minutes, words) in chosen {
        let key = key.clone();
        assert_eq!(within(&Op::InviteFor { key, minutes }, "en"), [words]);
    }
    let hour = Op::InviteFor { key, minutes: 60 };
    assert_eq!(
        within(&hour, "ko"),
        ["1시간 안에 한 번만 사용할 수 있습니다."]
    );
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
    let korean = said(&store, &op, "ko").unwrap();
    assert_eq!(korean.facts[1].label, "링크 만료일");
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
fn an_op_of_the_role_says_what_the_older_one_says_that_does_the_same() {
    let store = memory();
    let bob = Party::Account(create(&store, b"bob", "Bob"));
    let make = Op::CreateAgent {
        name: "Porter".into(),
    };
    let account = run(&store, &signed(&store, b"bob"), make).unwrap();
    let sets = |change| Op::SetAccount {
        account,
        changes: vec![change],
    };
    let answers = |answering| sets(Change::Answers(answering));
    let place = ResourceAddress {
        program: "acme/drive".into(),
        kind: "file".into(),
        id: "/shared/ticket.txt".into(),
    };
    for (older, of_the_role) in [
        (
            Op::SetName {
                account,
                name: "Ferry".into(),
            },
            sets(Change::Name("Ferry".into())),
        ),
        (
            Op::SetOwnership {
                account,
                ownership: Ownership::Owner,
            },
            answers(Answering::Whole(Ownership::Owner)),
        ),
        (
            Op::NarrowTo {
                account,
                party: bob.clone(),
            },
            answers(Answering::NarrowedTo(bob.clone())),
        ),
        (
            Op::AnswerParty {
                account,
                party: bob.clone(),
                answered: false,
            },
            answers(Answering::One {
                party: bob,
                answered: false,
            }),
        ),
        (
            Op::Resume { account },
            Op::Pause {
                account,
                paused: false,
            },
        ),
        (
            Op::AddEphemeralKey {
                key: vec![7; 32],
                place: place.clone(),
                rights: Rights::Read,
                until: 1_798_675_200_000,
                proof: Vec::new(),
            },
            Op::SetEphemeralKey {
                key: vec![7; 32],
                opens: Some(Opening {
                    place,
                    rights: Rights::Read,
                    until: 1_798_675_200_000,
                    proof: Vec::new(),
                }),
            },
        ),
        (
            Op::RemoveEphemeralKey { key: vec![7; 32] },
            Op::SetEphemeralKey {
                key: vec![7; 32],
                opens: None,
            },
        ),
    ] {
        let words = said(&store, &older, "en");
        assert!(words.is_some());
        assert_eq!(said(&store, &of_the_role, "en"), words);
    }
}

#[test]
fn an_agent_made_whole_says_each_thing_it_starts_with() {
    let store = memory();
    let ada = create(&store, b"ada", "Ada");
    let script = Script {
        calls: "acme/runner".into(),
        config: "/agents/porter.md".into(),
    };
    let makes = |changes| Op::MakeAgent {
        name: "Porter".into(),
        manager: Some(ada),
        changes,
    };
    let answers = Change::Answers(Answering::Whole(Ownership::Anyone));
    let whole = makes(vec![Change::Script(Some(script)), answers.clone()]);
    let words = said(&store, &whole, "en").unwrap();
    assert_eq!(words.title, "Makes an agent called Porter");
    assert_eq!(
        words.follows,
        [
            "Ada manages Porter from now on.",
            "acme/runner runs Porter from now on.",
            "Porter answers anyone here.",
        ]
    );
    assert!(words.is_whole);
    let korean = said(&store, &whole, "ko").unwrap();
    assert_eq!(korean.follows.len(), 3);
    for question in korean.follows {
        assert!(question.ends_with('?'), "{question}");
    }
    let with_a_bio = makes(vec![answers, Change::Bio(Some("Carries things".into()))]);
    assert!(!said(&store, &with_a_bio, "en").unwrap().is_whole);
}

#[test]
fn an_op_with_no_words_of_its_own_leaves_the_card_to_its_fields() {
    let store = memory();
    assert_eq!(said(&store, &Op::CarryOn, "en"), None);
}

#[test]
fn the_cards_body_names_every_op_even_where_the_other_program_has_no_words() {
    use super::entrusted::{SHOP, Sale, every_program_runs_the_shop};
    use crate::{Doing, WholeOp};
    let store = memory();
    every_program_runs_the_shop(&store);
    let account = create(&store, ALICE, "Alice");
    let step = |sale| WholeOp {
        program: SHOP.into(),
        op: abi::encode(&sale),
    };
    let first = step(Sale::SellOut);
    let ops = vec![first.clone(), step(Sale::OrderIn)];
    for op in [
        Op::ActAs {
            account,
            by: None,
            what: Doing::Ops(ops.clone()),
        },
        Op::DoAgreed {
            account,
            by: 3,
            ops,
        },
        Op::ActFor {
            account,
            program: first.program,
            op: first.op,
        },
    ] {
        for lang in ["en", "ko"] {
            let words = said(&store, &op, lang).unwrap();
            let body = words.follows.join(" ");
            assert!(body.contains("sell out"), "{words:?}");
            if !matches!(op, Op::ActFor { .. }) {
                assert!(body.contains("order in"), "{words:?}");
            }
            assert!(!words.is_whole);
        }
    }
}
