//! A quickchat whose words are encrypted: which has a key and who alone opens it, the one opened for a
//! message, and what it is named by.
use encryption_role::{Key, Public, ROLE, Sealed};
use sealed_questions_trait::{Query as Asks, Reply as Said};
use sealed_words::{Holds, Part, Text};
use store::PageRows;

use super::*;

const KEEPS_KEYS: &str = "acme/keys";

/// The program that keeps keys, whose newest of whatever it is asked about is the version `key`.
fn keeps_keys(host: &MockHost, key: Option<u32>) {
    let answer: ::program::Sibling = Box::new(move |_, asked| {
        Ok(abi::encode(&match abi::decode(asked).unwrap() {
            encryption_role::Query::Openers { .. } => encryption_role::Reply::Openers(None),
            encryption_role::Query::Key { .. } => {
                encryption_role::Reply::Key(key.map(|version| Key {
                    version,
                    is_current: true,
                    bound_to: PROGRAM.into(),
                    public: Some(Public {
                        scheme: "a scheme".into(),
                        key: vec![7; 32],
                    }),
                }))
            }
            encryption_role::Query::Brought { .. } => encryption_role::Reply::Brought(PageRows {
                items: Vec::new(),
                next: None,
            }),
        }))
    });
    host.borrow_mut().siblings.insert(KEEPS_KEYS.into(), answer);
}

fn with_keys() -> MockHost {
    let host = two_people_and_two_agents();
    keeps_keys(&host, Some(1));
    host
}

fn sends(host: &MockHost, account: u64, op: Op) -> Result<(), Error> {
    let env = env().signed(format!("key-{account}").into_bytes(), Some(account));
    let roles = MockHost::roles_and(env.roles.clone(), ROLE, KEEPS_KEYS);
    host.attempt(|| Quickchat::execute(&host.exec(Env { roles, ..env }), op))
}

fn opened(host: &MockHost, account: u64, op: Op) -> QuickchatId {
    sends(host, account, op).unwrap();
    abi::decode(&host.borrow().output).unwrap()
}

/// The keys that were asked for since they were last read, by the quickchat and who opens it.
fn keys_made(host: &MockHost) -> Vec<(String, Vec<u64>)> {
    let to = ProgramId::from(KEEPS_KEYS);
    let sent = host.take_emitted().into_iter();
    sent.filter(|emitted| emitted.message.target == to)
        .map(|emitted| {
            let op = abi::decode(&emitted.message.payload).unwrap();
            let encryption_role::Op::Create { kind, id, openers } = op else {
                panic!("only a key is asked for: {op:?}");
            };
            assert_eq!(kind, QUICKCHAT);
            (id, openers)
        })
        .collect()
}

fn a_name(item: &str, version: u32) -> String {
    let text = Text::new(item, [3; 32], b"What the menus cost");
    let mut part = Part::blank(Holds::Words, &text, false).unwrap();
    part.sealed = Some(Sealed {
        version,
        bytes: vec![9; 24],
    });
    part.token()
}

fn names(host: &MockHost, quickchats: &[QuickchatId]) -> Vec<(QuickchatId, Option<String>)> {
    let asked = Query::Names {
        quickchats: quickchats.to_vec(),
        page: first(quickchats.len() as u64),
    };
    match ask(host, asked) {
        Reply::Names(names) => names.items,
        other => panic!("{other:?}"),
    }
}

fn local_title(host: &MockHost, quickchat: QuickchatId) -> bool {
    let asked = Asks::LocalTitles {
        paths: vec![vec![quickchat.to_string()]],
        page: first(1),
    };
    let env = Env {
        origin: Origin::Root,
        ..env()
    };
    let roles = MockHost::roles_and(env.roles.clone(), ROLE, KEEPS_KEYS);
    let ctx = host.query(Env { roles, ..env });
    let Said::LocalTitles(mut titles) =
        sealed_questions_trait::answer::<Quickchat>(&ctx, asked).unwrap();
    assert!(titles.next.is_none());
    assert_eq!(titles.items.len(), 1);
    titles.items.pop().unwrap()
}

fn open_for(message_id: &str, is_aside: bool) -> Op {
    Op::OpenFor {
        agent: TECH,
        message_id: message_id.into(),
        is_aside,
    }
}

#[test]
fn a_persons_quickchat_has_a_key_that_they_alone_open_and_an_agents_has_none() {
    let host = with_keys();
    let going = opened(&host, ORTHORY, Op::GoOn { agent: TECH });
    assert_eq!(keys_made(&host), [(going.to_string(), vec![ORTHORY])]);
    let agents = opened(&host, TECH, Op::GoOn { agent: SCOUT });
    assert_eq!(keys_made(&host), []);
    sends(&host, TECH, Op::MakeKey { quickchat: agents }).unwrap();
    assert_eq!(keys_made(&host), []);
}

#[test]
fn one_from_before_there_were_keys_gets_its_own_as_its_opener_goes_on_or_asks_for_it() {
    let host = two_people_and_two_agents();
    let going = go_on(&host, ORTHORY, TECH);
    let older = open(&host, ORTHORY, TECH);
    host.take_emitted();
    keeps_keys(&host, None);
    assert_eq!(opened(&host, ORTHORY, Op::GoOn { agent: TECH }), going);
    assert_eq!(keys_made(&host), [(going.to_string(), vec![ORTHORY])]);
    let make = Op::MakeKey { quickchat: older };
    sends(&host, ORTHORY, make.clone()).unwrap();
    assert_eq!(keys_made(&host), [(older.to_string(), vec![ORTHORY])]);
    for not_its_opener in [TECH, EDDY] {
        let refused = sends(&host, not_its_opener, make.clone()).unwrap_err();
        assert_eq!(refused.code, ::program::code::UNAUTHORIZED);
    }
}

#[test]
fn one_opened_for_a_message_is_the_same_each_time_that_message_asks() {
    let host = with_keys();
    let first_one = opened(&host, ORTHORY, open_for("ask-1", false));
    assert_eq!(opened(&host, ORTHORY, open_for("ask-1", false)), first_one);
    assert_eq!(keys_made(&host), [(first_one.to_string(), vec![ORTHORY])]);
    let anothers = opened(&host, EDDY, open_for("ask-1", false));
    let aside = opened(&host, ORTHORY, open_for("tidy-1", true));
    assert_eq!([first_one, anothers, aside], [1, 2, 3]);
    assert_eq!(ids(&mine(&host, ORTHORY, first(10))), [first_one]);
    assert_eq!(ids(&mine(&host, TECH, first(10))), [3, 2, 1]);
    assert_eq!(going(&host, ORTHORY, TECH), None);
    assert_eq!(opened(&host, ORTHORY, open_for("tidy-1", true)), aside);
    for op in [
        open_for("tidy-1", false),
        open_for("ask-1", true),
        Op::OpenFor {
            agent: SCOUT,
            message_id: "ask-1".into(),
            is_aside: false,
        },
    ] {
        let refused = sends(&host, ORTHORY, op).unwrap_err();
        assert_eq!(refused.code, ::program::code::INVALID_INPUT);
    }
    assert_eq!(ids(&mine(&host, ORTHORY, first(10))), [first_one]);
    assert!(ids(&mine(&host, SCOUT, first(10))).is_empty());
    let to_nobody = Op::OpenFor {
        agent: EDDY,
        message_id: "ask-2".into(),
        is_aside: false,
    };
    let refused = sends(&host, ORTHORY, to_nobody).unwrap_err();
    assert_eq!(refused.code, ::program::code::NOT_FOUND);
}

#[test]
fn a_sealed_post_leaves_its_title_for_the_device_not_the_public_placeholder() {
    for encrypted in [false, true] {
        let host = with_keys();
        let id = opened(&host, ORTHORY, Op::GoOn { agent: TECH });
        keeps_conversations(&host, encrypted);
        let shown = post(vec![said(conversations::SEALED)], false);
        wrote(&host, id, ORTHORY, shown);
        let title = row(&host, id).title;
        let expected = (!encrypted).then_some(conversations::SEALED);
        assert_eq!(title.as_ref().map(|title| title.text.as_str()), expected);
        assert_eq!(names(&host, &[id]), [(id, None)]);
    }
}

#[test]
fn a_page_of_names_advances_by_the_ids_asked_for_even_if_it_names_none_of_them() {
    let host = with_keys();
    let id = opened(&host, ORTHORY, Op::GoOn { agent: TECH });
    let ask_names = |after| Query::Names {
        quickchats: vec![id + 1, id],
        page: PageRequest::resume(after, 1),
    };
    let Reply::Names(empty) = ask(&host, ask_names(None)) else {
        panic!()
    };
    assert!(empty.items.is_empty());
    let after = empty.next.expect("the next id");
    assert_eq!(
        ask(&host, ask_names(Some(after.clone()))),
        Reply::Names(PageRows {
            items: vec![(id, None)],
            next: None
        })
    );
    let changed = Query::Names {
        quickchats: vec![id, id + 1],
        page: PageRequest::resume(Some(after), 1),
    };
    let refused = Quickchat::query(
        &host.query(Env {
            origin: Origin::Root,
            ..env()
        }),
        changed,
    );
    assert!(refused.is_err());
}

#[test]
fn an_encrypted_one_is_named_encrypted_by_either_and_the_openers_name_stands() {
    let host = with_keys();
    let quickchat = opened(&host, ORTHORY, Op::GoOn { agent: TECH });
    let name = |words: String| Op::Name { quickchat, words };
    let the_agents = a_name("21/name/a1", 1);
    let refused = sends(&host, TECH, name(the_agents.clone())).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE, "{refused:?}");

    keeps_conversations(&host, true);
    let plain_name = Op::Retitle {
        quickchat,
        title: "What the menus cost".into(),
    };
    for who in [ORTHORY, TECH] {
        let refused = sends(&host, who, plain_name.clone()).unwrap_err();
        assert_eq!(refused.code, ::program::code::WRONG_STATE, "{refused:?}");
    }
    assert_eq!(names(&host, &[quickchat]), [(quickchat, None)]);
    assert!(local_title(&host, quickchat));
    sends(&host, TECH, name(the_agents.clone())).unwrap();
    assert_eq!(
        names(&host, &[quickchat, 9]),
        [(quickchat, Some(the_agents.clone()))]
    );
    assert!(local_title(&host, quickchat));
    let the_openers = a_name("15/name/b2", 1);
    let refused = sends(&host, TECH, name(the_openers.clone())).unwrap_err();
    assert_eq!(refused.code, ::program::code::INVALID_INPUT);
    sends(&host, ORTHORY, name(the_openers.clone())).unwrap();
    keeps_conversations(&host, false);
    let plain = retitle(&host, ORTHORY, quickchat, "What the menus cost").unwrap_err();
    assert_eq!(plain.code, ::program::code::WRONG_STATE);
    let late = sends(&host, TECH, name(a_name("21/name/c3", 1))).unwrap_err();
    assert_eq!(late.code, ::program::code::WRONG_STATE, "{late:?}");
    let strangers = sends(&host, EDDY, name(a_name("21/name/d4", 1))).unwrap_err();
    assert_eq!(strangers.code, ::program::code::UNAUTHORIZED);
    assert_eq!(names(&host, &[quickchat]), [(quickchat, Some(the_openers))]);
    assert_eq!(row(&host, quickchat).title, None);
    assert_eq!(label(&host, quickchat).title, "Quickchat with account 21");
}

#[test]
fn the_openers_title_from_before_encryption_still_belongs_to_them() {
    let host = two_people_and_two_agents();
    let quickchat = say(
        &host,
        ORTHORY,
        TECH,
        "menus",
        "How much did the menus cost?",
    );
    retitle(&host, ORTHORY, quickchat, "Spring opening").unwrap();
    keeps_keys(&host, Some(1));
    keeps_conversations(&host, true);
    let name = |words| Op::Name { quickchat, words };
    let refused = sends(&host, TECH, name(a_name("21/name/agent", 1))).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
    assert_eq!(names(&host, &[quickchat]), [(quickchat, None)]);
    assert!(!local_title(&host, quickchat));
    let renamed = a_name("15/name/person", 1);
    sends(&host, ORTHORY, name(renamed)).unwrap();
    assert!(local_title(&host, quickchat));
    assert_eq!(row(&host, quickchat).title.unwrap().text, "Spring opening");
}

#[test]
fn a_name_that_its_person_could_not_open_is_refused() {
    let host = with_keys();
    let quickchat = opened(&host, ORTHORY, Op::GoOn { agent: TECH });
    keeps_conversations(&host, true);
    let beside_words = format!("The menus {}", a_name("15/name/a1", 1));
    let under_the_agent = a_name("21/name/a1", 1);
    let under_an_older_key = a_name("15/name/a1", 0);
    let refused = [
        (
            "What the menus cost".to_owned(),
            ::program::code::INVALID_INPUT,
        ),
        (beside_words, ::program::code::INVALID_INPUT),
        (under_the_agent, ::program::code::INVALID_INPUT),
        (under_an_older_key, encryption_role::KEY_BEHIND),
    ];
    for (words, code) in refused {
        let name = Op::Name { quickchat, words };
        assert_eq!(sends(&host, ORTHORY, name).unwrap_err().code, code);
    }
    assert_eq!(names(&host, &[quickchat]), [(quickchat, None)]);
}
