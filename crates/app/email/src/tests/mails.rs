//! What a carrier brings, kept once and under its thread, and what its readers do with it.
use ::program::code;

use super::hosted::*;
use crate::*;

fn tagged(own: u8, refers: &[u8]) -> Place {
    Place {
        thread: None,
        own: Some([own; 16]),
        refers: refers.iter().map(|tag| [*tag; 16]).collect(),
    }
}

#[test]
fn a_mail_its_carrier_signed_is_kept_once_whoever_brings_it() {
    let world = World::keyed();
    world.comes(1, Place::default()).unwrap();
    world.comes(1, Place::default()).unwrap();
    let [thread] = world.threads(EDDY, false).try_into().unwrap();
    assert_eq!((thread.id, thread.mails), (1, 1));
    assert_eq!(thread.newest.way, Way::In);
    assert!(world.chain.keeps_blob(&thread.newest.sealed.body[0]));
    assert_eq!(world.mail(2), None);
}

#[test]
fn the_door_learns_whether_a_mail_is_wanted_before_it_carries_its_body() {
    let world = World::keyed();
    let came = |key: u32| Said::Came {
        mailbox: 1,
        sealed: world.sealed(1, key),
        place: Place::default(),
    };
    let wanted = |signed: Signed| {
        world
            .chain
            .query::<Query, Reply>(PROGRAM, &Query::Wanted { signed })
    };
    assert_eq!(wanted(signed(came(1))), Ok(Reply::Wanted(true)));
    let behind = wanted(signed(came(2))).unwrap_err();
    assert_eq!(behind.code, encryption_contract::KEY_BEHIND);
    let forged = Signed {
        signature: vec![1],
        ..signed(came(1))
    };
    assert_eq!(wanted(forged).unwrap_err().code, code::UNAUTHORIZED);
    world.says(came(1)).unwrap();
    assert_eq!(wanted(signed(came(1))), Ok(Reply::Wanted(false)));
}

#[test]
fn the_door_carries_no_statement_of_a_letter_that_would_be_refused() {
    let world = World::keyed();
    let mail = world.writes(EDDY, 1, None);
    let wanted = |said: Said| {
        let signed = signed(said);
        let asked = Query::Wanted { signed };
        world.chain.query::<Query, Reply>(PROGRAM, &asked)
    };
    let took = Said::Took { mail, attempt: 1 };
    let went = Said::Went {
        mail,
        attempt: 1,
        how: Outcome::NotOpened,
    };
    let refused = |said: &Said| wanted(said.clone()).unwrap_err().code;
    assert_eq!(refused(&went), code::WRONG_STATE);
    assert_eq!(wanted(took.clone()), Ok(Reply::Wanted(true)));
    world.says(took.clone()).unwrap();
    assert_eq!(refused(&took), code::WRONG_STATE);
    assert_eq!(wanted(went.clone()), Ok(Reply::Wanted(true)));
    world.says(went.clone()).unwrap();
    assert_eq!(refused(&went), code::WRONG_STATE);
}

#[test]
fn a_mail_larger_than_mail_servers_take_is_refused() {
    let world = World::keyed();
    let sealed = Sealed {
        size: LARGEST + 1,
        ..world.sealed(1, 1)
    };
    let letter = Op::Send {
        mailbox: 1,
        thread: None,
        sealed,
        to_carrier: vec![1; 1168],
    };
    let refused = world.send(EDDY, letter).unwrap_err();
    assert!(refused.message.contains("larger"), "{refused:?}");
}

#[test]
fn a_statement_is_refused_unless_the_domains_carrier_signed_it_to_this_program_here() {
    let world = World::keyed();
    let came = Said::Came {
        mailbox: 1,
        sealed: world.sealed(1, 1),
        place: Place::default(),
    };
    let mut forged = signed(came.clone());
    forged.signature = [&[8; 32], SAID, &forged.statement].concat();
    let refused = world.send(KEVIN, Op::Said { signed: forged }).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    for (network, program) in [("other", PROGRAM), ("net", "ducktape-industries/post")] {
        let statement = abi::encode(&Statement {
            network: network.into(),
            program: program.into(),
            said: came.clone(),
        });
        let elsewhere = Signed {
            signature: [&CARRIER[..], SAID, &statement].concat(),
            statement,
        };
        let said = Op::Said { signed: elsewhere };
        let refused = world.send(KEVIN, said).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    assert_eq!(world.threads(EDDY, false), []);
}

#[test]
fn a_body_that_is_not_whole_is_refused() {
    let world = World::keyed();
    let whole = world.sealed(1, 1);
    let (two, size) = world.body(PART + 1);
    let of_two = Sealed {
        body: two.clone(),
        size,
        ..whole.clone()
    };
    let broken = [
        Sealed {
            size: whole.size + 1,
            ..whole.clone()
        },
        Sealed {
            body: vec![],
            ..whole.clone()
        },
        Sealed {
            body: vec![two[1], two[0]],
            ..of_two.clone()
        },
        Sealed {
            body: vec![two[0]],
            ..of_two.clone()
        },
        Sealed {
            envelope: vec![0; ENVELOPE + 1],
            ..whole.clone()
        },
        Sealed {
            content: vec![0; CONTENT + 1],
            ..whole
        },
    ];
    for (at, sealed) in broken.into_iter().enumerate() {
        let came = Said::Came {
            mailbox: 1,
            sealed,
            place: Place::default(),
        };
        let refused = world.says(came).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{at}: {refused:?}");
    }
    let came = Said::Came {
        mailbox: 1,
        sealed: of_two,
        place: Place::default(),
    };
    world.says(came).unwrap();
}

#[test]
fn a_mail_joins_the_thread_it_refers_to() {
    let world = World::keyed();
    world.comes(1, tagged(1, &[])).unwrap();
    world.comes(2, tagged(2, &[])).unwrap();
    world.comes(3, tagged(3, &[9, 1])).unwrap();
    world.comes(4, tagged(4, &[3])).unwrap();
    let named = Place {
        thread: Some(2),
        ..tagged(5, &[1])
    };
    world.comes(5, named).unwrap();
    let nowhere = Place {
        thread: Some(77),
        ..tagged(6, &[])
    };
    world.comes(6, nowhere).unwrap();
    let threads: Vec<_> = (world.threads(EDDY, false).iter())
        .map(|thread| (thread.id, thread.mails))
        .collect();
    assert_eq!(threads, [(6, 1), (2, 2), (1, 3)], "the newest mail first");
    let Reply::Mails(mails) = world.ask(Query::Mails {
        thread: 1,
        page: PageRequest::first(10),
    }) else {
        panic!("a thread's mails")
    };
    let ids: Vec<_> = (mails.items.iter())
        .map(|mail| mail.read().unwrap().id)
        .collect();
    assert_eq!(ids, [1, 3, 4], "the oldest first");
}

#[test]
fn a_thread_opened_by_its_number_reads_as_its_shelf_lists_it() {
    let world = World::keyed();
    world.comes(1, tagged(1, &[])).unwrap();
    world.send(EDDY, Op::Seen { thread: 1, mail: 1 }).unwrap();
    for reader in [EDDY, ORTHORY] {
        let listed = world.threads(reader, false).remove(0);
        assert_eq!(world.thread(1, reader), Some(listed));
    }
    let away = Op::Archive {
        thread: 1,
        archived: true,
    };
    world.send(EDDY, away).unwrap();
    let archived = world.thread(1, ORTHORY).unwrap();
    assert!(archived.archived);
    assert!(archived.unread(), "archived by someone else, not seen");
    world.send(EDDY, Op::Delete { thread: 1 }).unwrap();
    assert_eq!(world.thread(1, EDDY), None);
}

#[test]
fn an_archived_thread_comes_back_with_its_next_mail() {
    let world = World::keyed();
    world.comes(1, tagged(1, &[])).unwrap();
    let away = Op::Archive {
        thread: 1,
        archived: true,
    };
    let refused = world.send(KEVIN, away.clone()).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.send(EDDY, away).unwrap();
    assert_eq!(world.threads(EDDY, false), []);
    assert_eq!(world.threads(EDDY, true).len(), 1);
    world.comes(2, tagged(2, &[1])).unwrap();
    assert_eq!(world.threads(EDDY, false).len(), 1);
    assert_eq!(world.threads(EDDY, true), []);
}

#[test]
fn a_deleted_thread_leaves_nothing_and_no_replay_brings_it_back() {
    let world = World::keyed();
    world.comes(1, tagged(1, &[])).unwrap();
    let body = world.mail(1).unwrap().sealed.body[0];
    world.chain.end_custody_as_its_putter_does(&body);
    assert!(world.chain.keeps_blob(&body));
    world.send(ORTHORY, Op::Delete { thread: 1 }).unwrap();
    assert!(!world.chain.keeps_blob(&body));
    assert_eq!(world.mail(1), None);
    assert_eq!(world.noticed(EDDY), [""; 0]);
    world.comes(1, tagged(1, &[])).unwrap();
    assert_eq!(world.threads(EDDY, false), []);
    world.comes(2, tagged(2, &[1])).unwrap();
    assert_eq!(world.threads(EDDY, false)[0].id, 2, "a thread of its own");
}

#[test]
fn a_long_thread_is_gone_at_once_and_its_mails_are_cleared_over_later_runs() {
    let mut world = World::keyed();
    world.comes(1, tagged(1, &[])).unwrap();
    for id in 2..=60 {
        world.comes(id, tagged(id, &[1])).unwrap();
    }
    let bodies: Vec<BlobId> = (1..=60)
        .map(|mail| world.mail(mail).unwrap().sealed.body[0])
        .collect();
    for body in &bodies {
        world.chain.end_custody_as_its_putter_does(body);
    }
    let kept = |world: &World| {
        let held = bodies.iter().filter(|body| world.chain.keeps_blob(body));
        held.count()
    };
    world.send(EDDY, Op::Delete { thread: 1 }).unwrap();
    assert!(kept(&world) > 0, "one run goes through a page");
    assert_eq!(world.threads(EDDY, false), []);
    assert_eq!(world.noticed(EDDY), [""; 0]);
    assert_eq!(world.mail(60), None);
    let mails = Query::Mails {
        thread: 1,
        page: PageRequest::first(10),
    };
    let refused = world.chain.query::<Query, Reply>(PROGRAM, &mails);
    assert_eq!(refused.unwrap_err().code, code::NOT_FOUND);
    world.comes(61, tagged(61, &[60])).unwrap();
    assert_eq!(world.threads(EDDY, false)[0].id, 61, "a thread of its own");
    (0..4).for_each(|_| world.blocks(1));
    assert_eq!(kept(&world), 0);
    assert!(world.mail(61).is_some());
}

#[test]
fn whoever_leaves_an_address_with_much_unread_mail_is_told_of_none_of_it_after_later_runs() {
    let mut world = World::keyed();
    for id in 1..=60 {
        world.comes(id, Place::default()).unwrap();
    }
    let all = world.noticed(ORTHORY).len();
    let alone = Op::SetReaders {
        mailbox: 1,
        readers: vec![EDDY],
    };
    world.send(EDDY, alone).unwrap();
    assert!(
        !world.noticed(ORTHORY).is_empty(),
        "one run goes through a page"
    );
    (0..4).for_each(|_| world.blocks(1));
    assert_eq!(world.noticed(ORTHORY), [""; 0]);
    assert_eq!(world.noticed(EDDY).len(), all);
}

#[test]
fn each_reader_is_told_of_a_new_mail_until_they_see_it_or_it_is_answered() {
    let world = World::keyed();
    world.comes(1, tagged(1, &[])).unwrap();
    assert_eq!(world.noticed(EDDY), ["1"]);
    assert_eq!(world.noticed(ORTHORY), ["1"]);
    assert_eq!(world.noticed(KEVIN), [""; 0]);
    world.send(EDDY, Op::Seen { thread: 1, mail: 1 }).unwrap();
    assert_eq!(world.noticed(EDDY), [""; 0]);
    assert_eq!(world.noticed(ORTHORY), ["1"]);
    assert!(!world.threads(EDDY, false)[0].unread());
    world.comes(2, tagged(2, &[1])).unwrap();
    assert_eq!(world.noticed(EDDY), ["2"], "told again");
    assert_eq!(world.noticed(ORTHORY), ["2"], "once a thread");
    assert!(world.threads(EDDY, false)[0].unread());
    world.writes(EDDY, 3, Some(1));
    assert_eq!(world.noticed(EDDY), [""; 0]);
    assert_eq!(world.noticed(ORTHORY), [""; 0]);
}

#[test]
fn a_reader_taken_off_is_told_no_more() {
    let world = World::keyed();
    world.comes(1, Place::default()).unwrap();
    let alone = Op::SetReaders {
        mailbox: 1,
        readers: vec![EDDY],
    };
    world.send(EDDY, alone).unwrap();
    assert_eq!(world.noticed(ORTHORY), [""; 0]);
    assert_eq!(world.noticed(EDDY), ["1"]);
}

#[test]
fn a_notice_names_the_address_and_opens_the_thread() {
    let world = World::keyed();
    world.comes(1, Place::default()).unwrap();
    let (words, _) = world.its_notice(EDDY);
    assert_eq!(
        (words.title.as_str(), words.body.as_str()),
        (SUPPORT, "New mail")
    );
    assert_eq!(words.link, ducklink::path(PROGRAM, &["1", "1"]));
    let its_row = words.filed.map(|filed| filed.item);
    assert_eq!(
        its_row.as_deref(),
        Some("1"),
        "the mailbox, whatever thread"
    );
}

#[test]
fn a_notice_carries_the_newest_mail_as_its_readers_open_it_and_no_body() {
    let world = World::keyed();
    world.comes(1, tagged(1, &[])).unwrap();
    world.comes(2, tagged(2, &[1])).unwrap();
    let (_, noted) = world.its_notice(EDDY);
    assert_eq!(noted.address, SUPPORT);
    assert_eq!(noted.mailbox, 1);
    let sealed = world.threads(EDDY, false)[0].newest.sealed.clone();
    assert_eq!(sealed.id, [2; 32]);
    let body = Vec::new();
    assert_eq!(noted.sealed, Sealed { body, ..sealed });
}

#[test]
fn the_words_of_a_notice_reported_before_it_carried_its_mail_are_answered_still() {
    let world = World::keyed();
    world.comes(1, Place::default()).unwrap();
    let change = Box::new(notifier_trait::Reported(world.its_change(EDDY)));
    let Reply::Words(words) = world.ask(Query::Words { change }) else {
        panic!("a notice's words")
    };
    assert_eq!(words, Some(world.its_notice(EDDY).0));
}
