//! What a device brings for a thing: the next version of its key, copies, the key before and those from
//! before the thing was here, each taken from somebody who opens the thing and for nobody else.
use identity_contract::mock::HostIdentity as _;

use super::*;

fn versions_of(world: &World, account: u64) -> Vec<u32> {
    let read = world.versions(account, "mail").unwrap();
    read.iter().map(|version| version.version).collect()
}

#[test]
fn a_things_first_key_opens_for_those_its_program_names_and_for_nobody_else() {
    let world = World::with_a_box();
    let before = world.key("mail").unwrap();
    assert_eq!((before.version, before.is_current), (0, false));
    assert_eq!(before.public, None);
    world.first_key("mail", &[ALICE, BOB]);
    let key = Key {
        version: 1,
        is_current: true,
        bound_to: BOXES.into(),
        public: Some(public(1)),
    };
    assert_eq!(world.key("mail"), Some(key));
    let first = Version {
        version: 1,
        public: public(1),
        copy: Some(copy(BOB, 1)),
        backs: Vec::new(),
    };
    assert_eq!(world.versions(BOB, "mail").unwrap(), [first]);
    for nobody in [CAROL, STRANGER] {
        assert_eq!(refused(world.versions(nobody, "mail")), code::UNAUTHORIZED);
    }
}

#[test]
fn what_somebody_else_has_sent_as_an_opener_is_refused_since_they_know_its_key() {
    let world = World::with_a_box();
    let ops = [
        next_key("mail", None, copies(&[ALICE, BOB])),
        Op::Copies {
            thing: the("mail"),
            version: 1,
            copies: copies(&[BOB]),
            back: None,
        },
        Op::CopyFailed {
            thing: the("mail"),
            version: 1,
        },
        Op::Bring {
            thing: the("mail"),
            name: "1".into(),
            sealed: sealed(1),
        },
    ];
    let host = world.chain.host(PROGRAM);
    let as_alice = host.sent_for(ALICE, STRANGER, world.env());
    let ctx = host.exec(as_alice);
    for op in ops {
        let refused = host.refused(|| Encryption::execute(&ctx, op));
        assert_eq!(refused.code, code::UNAUTHORIZED);
        assert!(refused.message.contains("in person"), "{refused}");
    }
    assert_eq!(world.stands("mail"), (0, false));
}

#[test]
fn a_key_is_refused_whole_for_anyone_its_program_does_not_name_and_for_what_no_device_opens() {
    let world = World::with_a_box();
    let sent = |by, copies| refused(world.send(by, next_key("mail", None, copies)));
    assert_eq!(sent(STRANGER, copies(&[ALICE])), code::UNAUTHORIZED);
    assert_eq!(sent(ALICE, copies(&[ALICE, CAROL])), code::UNAUTHORIZED);
    assert_eq!(
        sent(ALICE, copies(&[BOB])),
        code::INVALID_INPUT,
        "without its sender's own copy nobody would see that they know the key"
    );
    assert_eq!(sent(ALICE, copies(&[ALICE, BOB, BOB])), code::INVALID_INPUT);
    let to_a_later_key = vec![copy(ALICE, 1), copy(BOB, 2)];
    assert_eq!(sent(ALICE, to_a_later_key), code::STALE);
    let short = KeyCopy {
        sealed: vec![1; COPY - 1],
        ..copy(ALICE, 1)
    };
    assert_eq!(sent(ALICE, vec![short]), code::INVALID_INPUT);
    let too_many: Vec<KeyCopy> = (1000..1051).map(|account| copy(account, 1)).collect();
    assert_eq!(sent(ALICE, too_many), code::INVALID_INPUT);
    let of_no_box = next_key("nothing", None, copies(&[ALICE]));
    assert_eq!(refused(world.send(ALICE, of_no_box)), code::NOT_FOUND);
    let back_to_none = with_back(next_key("mail", None, copies(&[ALICE])));
    assert_eq!(
        refused(world.send(ALICE, back_to_none)),
        code::INVALID_INPUT
    );
    assert_eq!(world.stands("mail"), (0, false));
}

#[test]
fn a_key_says_the_scheme_it_is_sealed_to_by_and_one_nobody_here_knows_is_refused() {
    let world = World::with_a_box();
    for public in [
        Public {
            scheme: "another".into(),
            ..public(1)
        },
        Public {
            key: vec![1; PUBLIC - 1],
            ..public(1)
        },
    ] {
        let next = Op::NewKey {
            thing: the("mail"),
            over: None,
            public,
            copies: copies(&[ALICE]),
            back: None,
        };
        assert_eq!(refused(world.send(ALICE, next)), code::INVALID_INPUT);
    }
}

#[test]
fn of_two_devices_that_make_the_same_version_the_first_stands() {
    let world = World::with_a_key();
    let second = next_key("mail", None, copies(&[BOB, ALICE]));
    assert_eq!(refused(world.send(BOB, second)), code::WRONG_STATE);
    assert_eq!(world.key("mail").unwrap().public, Some(public(1)));
}

#[test]
fn whoever_is_let_in_reads_back_from_the_newest_key_to_the_first() {
    let world = World::with_a_key();
    world.change("mail", &[CAROL], &[BOB]);
    let next = with_back(next_key("mail", Some(1), copies(&[ALICE, CAROL])));
    world.send(ALICE, next).unwrap();
    assert_eq!(world.stands("mail"), (2, true));
    let read = world.versions(CAROL, "mail").unwrap();
    assert_eq!(versions_of(&world, CAROL), [2, 1], "the newest first");
    assert_eq!(read[0].copy, Some(copy(CAROL, 1)));
    assert_eq!(read[0].backs, [vec![1; UNDER_A_KEY]]);
    assert_eq!((&read[1].copy, read[1].backs.len()), (&None, 0));
    assert_eq!(refused(world.versions(BOB, "mail")), code::UNAUTHORIZED);
}

#[test]
fn a_key_whose_maker_did_not_have_the_one_before_gets_it_from_one_who_opens_both() {
    let world = World::with_a_box();
    world.first_key("mail", &[ALICE]);
    world.change("mail", &[], &[BOB]);
    world.change("mail", &[BOB, CAROL], &[]);
    world.loses_a_device(ALICE);
    world.keyed(ALICE, 2);
    let made = next_key("mail", Some(1), vec![copy(BOB, 1), copy(ALICE, 2)]);
    world.send(BOB, made).unwrap();
    let asked = Work::Backs { versions: vec![2] };
    assert_eq!(world.work(ALICE, "mail"), Some(Work::Copies), "Carol first");
    world.copied(ALICE, "mail", 2, copies(&[CAROL])).unwrap();
    assert_eq!(world.work(ALICE, "mail"), Some(asked));
    assert_eq!(world.work(BOB, "mail"), None, "who never had the first");
    let brought = |version, back: usize| Op::Copies {
        thing: the("mail"),
        version,
        copies: Vec::new(),
        back: Some(vec![9; back]),
    };
    assert_eq!(
        refused(world.send(ALICE, brought(1, UNDER_A_KEY))),
        code::INVALID_INPUT,
        "nothing is before the first"
    );
    assert_eq!(
        refused(world.send(ALICE, brought(2, UNDER_A_KEY - 1))),
        code::INVALID_INPUT
    );
    world.send(ALICE, brought(2, UNDER_A_KEY)).unwrap();
    assert_eq!(world.work(ALICE, "mail"), None);
    let read = world.versions(CAROL, "mail").unwrap();
    assert_eq!(read[0].backs, [vec![9; UNDER_A_KEY]]);
}

#[test]
fn copies_go_to_who_opens_it_now_under_the_current_key_and_one_that_is_there_stays() {
    let world = World::with_a_box();
    world.first_key("mail", &[ALICE]);
    let to_carol = world.copied(ALICE, "mail", 1, copies(&[CAROL]));
    assert_eq!(refused(to_carol), code::UNAUTHORIZED);
    let of_no_version = world.copied(ALICE, "mail", 2, copies(&[BOB]));
    assert_eq!(refused(of_no_version), code::NOT_FOUND);
    let of_nothing = world.copied(ALICE, "mail", 1, Vec::new());
    assert_eq!(refused(of_nothing), code::INVALID_INPUT);
    world.copied(ALICE, "mail", 1, copies(&[BOB])).unwrap();
    let another = KeyCopy {
        sealed: vec![7; COPY],
        ..copy(BOB, 1)
    };
    world
        .copied(ALICE, "mail", 1, vec![another.clone()])
        .unwrap();
    let kept = |world: &World| world.versions(BOB, "mail").unwrap()[0].copy.clone();
    assert_eq!(kept(&world), Some(copy(BOB, 1)));
    world.failed(BOB, "mail", 1);
    world
        .copied(ALICE, "mail", 1, vec![another.clone()])
        .unwrap();
    assert_eq!(
        kept(&world),
        Some(another),
        "one that didn't open is replaced"
    );
    world.change("mail", &[CAROL], &[BOB]);
    let late = world.copied(ALICE, "mail", 1, copies(&[CAROL]));
    assert_eq!(refused(late), KEY_BEHIND);
}

#[test]
fn a_key_from_before_stands_beside_what_others_bring_under_its_name() {
    let world = World::with_a_key();
    let bring = |name: &str, sealed: Sealed| Op::Bring {
        thing: the("mail"),
        name: name.into(),
        sealed,
    };
    world.send(ALICE, bring("key/1", sealed(1))).unwrap();
    let false_one = Sealed {
        version: 1,
        bytes: vec![0; UNDER_A_KEY],
    };
    world.send(BOB, bring("key/1", false_one.clone())).unwrap();
    let asked = Query::Brought {
        thing: the("mail"),
        page: page(),
    };
    let Reply::Brought(read) = world.ask(BOB, asked.clone()).unwrap() else {
        panic!("Brought answers what was brought");
    };
    let kept = |by, sealed| Brought {
        name: "key/1".into(),
        by,
        sealed,
    };
    assert_eq!(read.items, [kept(ALICE, sealed(1)), kept(BOB, false_one)]);
    assert_eq!(refused(world.ask(CAROL, asked)), code::UNAUTHORIZED);
    let by_a_stranger = world.send(CAROL, bring("key/1", sealed(1)));
    assert_eq!(refused(by_a_stranger), code::UNAUTHORIZED);
    let short = Sealed {
        version: 1,
        bytes: vec![0; UNDER_A_KEY - 1],
    };
    for (name, sealed) in [
        ("", sealed(1)),
        (&*"n".repeat(129), sealed(1)),
        ("a", short),
    ] {
        let refusal = world.send(ALICE, bring(name, sealed));
        assert_eq!(refused(refusal), code::INVALID_INPUT);
    }
    world.change("mail", &[], &[BOB]);
    let under_what_bob_has = world.send(ALICE, bring("key/2", sealed(1)));
    assert_eq!(refused(under_what_bob_has), KEY_BEHIND);
}
