//! The addresses that appear under an ending with their first mail, each a mailbox of its own that has
//! the readers and the key of the ending's.
use ::program::code;

use super::hosted::*;
use crate::*;

const MINA: &str = "mina+orders@example.org";
const JOON: &str = "joon+orders@example.org";

fn named(world: &World) -> Vec<(MailboxId, String)> {
    let page = PageRequest::first(10);
    let Reply::Names(names) = world.ask(Query::Names { mailbox: 1, page }) else {
        panic!("the addresses under an ending")
    };
    let names = names.items.iter().map(|name| name.read().unwrap());
    names.map(|name| (name.mailbox, name.address)).collect()
}

fn found(world: &World, asked: Query) -> Option<Mailbox> {
    match world.ask(asked) {
        Reply::Mailbox(found) => found.map(|mailbox| mailbox.read().unwrap()),
        other => panic!("{other:?}"),
    }
}

fn mailbox(world: &World, mailbox: MailboxId) -> Mailbox {
    found(world, Query::Mailbox { mailbox }).unwrap()
}

fn takes(world: &World, address: &str) -> Option<MailboxId> {
    let address = address.into();
    found(world, Query::Takes { address }).map(|mailbox| mailbox.id)
}

fn threads(world: &World, mailbox: MailboxId, reader: u64) -> Vec<Thread> {
    let asked = Query::Threads {
        mailbox,
        archived: false,
        reader,
        page: PageRequest::first(10),
    };
    let Reply::Threads(threads) = world.ask(asked) else {
        panic!("the threads of a mailbox")
    };
    let threads = threads.items.iter().map(|thread| thread.read().unwrap());
    threads.collect()
}

#[test]
fn an_address_that_has_the_ending_gets_a_mailbox_of_its_own_with_its_first_mail() {
    let world = World::ending();
    let at_mina = || Query::AtAddress {
        address: MINA.into(),
    };
    assert_eq!(takes(&world, MINA), Some(1));
    assert_eq!(found(&world, at_mina()), None);
    for (address, id) in [(MINA, 1), (JOON, 2), (MINA, 3), (MINA, 3)] {
        world.comes_to(address, id).unwrap();
    }
    assert_eq!(takes(&world, MINA), Some(2));
    assert_eq!(named(&world), [(2, MINA.into()), (3, JOON.into())]);
    let (ending, mina) = (mailbox(&world, 1), mailbox(&world, 2));
    assert_eq!(found(&world, at_mina()), Some(mina.clone()));
    assert_eq!((mina.address.as_str(), mina.home()), (MINA, 1));
    assert_eq!(
        (mina.readers, mina.key, mina.taking),
        (ending.readers, ending.key, Taking::Mail)
    );
    let mails = |mailbox| {
        let threads = threads(&world, mailbox, EDDY);
        threads.iter().map(|thread| thread.id).collect::<Vec<_>>()
    };
    assert_eq!((mails(2), mails(3)), (vec![3, 1], vec![2]));
    world.comes_to(ENDING, 4).unwrap();
    assert_eq!(mails(1), [4, 3, 2, 1], "an ending lists what came under it");
    let whose = |thread: &Thread| (thread.mailbox, thread.address.0.clone(), thread.home());
    let whose: Vec<_> = threads(&world, 1, EDDY).iter().map(whose).collect();
    assert_eq!(
        whose,
        [
            (1, ENDING.into(), 1),
            (2, MINA.into(), 1),
            (3, JOON.into(), 1),
            (2, MINA.into(), 1),
        ],
        "each says the address it came to and whose key opens it"
    );
    let listed = Query::Mailboxes {
        reader: Some(EDDY),
        page: PageRequest::first(10),
    };
    let Reply::Mailboxes(listed) = world.ask(listed) else {
        panic!("the mailboxes an account reads")
    };
    assert_eq!(listed.items.len(), 1);
}

#[test]
fn mail_to_an_address_nobody_has_and_no_ending_takes_is_refused() {
    let world = World::ending();
    assert_eq!(takes(&world, SUPPORT), None);
    let refused = world.comes_to(SUPPORT, 1).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
    let refused = world.comes_to("Mina+orders@example.org", 1).unwrap_err();
    assert_eq!(
        refused.code,
        code::INVALID_INPUT,
        "it is sealed in lower case"
    );
    assert_eq!(named(&world), []);
}

#[test]
fn a_carrier_that_names_the_endings_mailbox_and_no_address_keeps_its_mail_for_now() {
    let world = World::ending();
    let came = |mailbox, id| Said::Came {
        mailbox,
        sealed: world.sealed(id, 1),
        place: Place::default(),
    };
    let signed = signed(came(1, 1));
    let wanted = world
        .chain
        .query::<_, Reply>(PROGRAM, &Query::Wanted { signed });
    let refused = [wanted.unwrap_err(), world.says(came(1, 1)).unwrap_err()];
    assert_eq!(refused.map(|refused| refused.code), [code::WRONG_STATE; 2]);
    assert_eq!(threads(&world, 1, EDDY), []);
    world.comes_to(MINA, 1).unwrap();
    world.says(came(2, 2)).unwrap();
    assert_eq!(threads(&world, 2, EDDY).len(), 2, "it has one address");
}

#[test]
fn an_address_that_appeared_is_opened_no_more_and_says_whose_readers_it_has() {
    let world = World::ending();
    world.comes_to(MINA, 1).unwrap();
    let refused = world.send(EDDY, open(MINA, &[KEVIN])).unwrap_err();
    assert_eq!(refused.code, code::ALREADY_EXISTS);
    assert!(refused.message.contains("mailbox 1"), "{refused:?}");
}

#[test]
fn an_address_somebody_opened_keeps_its_own_readers_whatever_it_ends_in() {
    let world = World::ending();
    world.send(EDDY, open(MINA, &[KEVIN])).unwrap();
    assert_eq!(takes(&world, MINA), Some(2));
    let refused = world.comes_to(MINA, 1).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "it has no key yet");
    assert_eq!(mailbox(&world, 2).within.0, None);
    assert_eq!(named(&world), []);
}

#[test]
fn a_change_of_the_endings_readers_is_one_of_every_address_under_it() {
    let world = World::ending();
    world.comes_to(MINA, 1).unwrap();
    world.comes_to(JOON, 2).unwrap();
    let noticed = |account| {
        let mut threads = world.noticed(account);
        threads.sort();
        threads
    };
    assert_eq!(noticed(ORTHORY), ["1", "2"]);
    let read_by = |mailbox, readers: &[u64]| Op::SetReaders {
        mailbox,
        readers: readers.to_vec(),
    };
    let refused = world.send(EDDY, read_by(2, &[EDDY])).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("mailbox 1"), "{refused:?}");
    let own_key = Op::SetKey {
        mailbox: 2,
        public: vec![2; 1216],
        post: 1,
    };
    let refused = world.send(EDDY, own_key).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    world.send(EDDY, read_by(1, &[EDDY, KEVIN])).unwrap();
    assert_eq!(noticed(ORTHORY), [""; 0]);
    assert_eq!(noticed(EDDY), ["1", "2"]);
    for of in [2, 3] {
        let mailbox = mailbox(&world, of);
        assert_eq!(mailbox.readers, [EDDY, KEVIN]);
        assert_eq!(mailbox.taking, Taking::NewKeyOwed);
        assert!(threads(&world, of, EDDY)[0].unread());
        assert!(
            !threads(&world, of, KEVIN)[0].unread(),
            "it came before them"
        );
    }
    let refused = world.comes_to(MINA, 3).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
}

#[test]
fn every_address_a_reader_reads_is_one_list_a_page_at_a_time() {
    let world = World::ending();
    world.send(EDDY, open(SUPPORT, &[ORTHORY, EDDY])).unwrap();
    let key = Op::SetKey {
        mailbox: 2,
        public: vec![2; 1216],
        post: world.posts(EDDY),
    };
    world.send(EDDY, key).unwrap();
    for (address, id) in [
        (SUPPORT, 1),
        (MINA, 2),
        (SUPPORT, 3),
        (JOON, 4),
        (ENDING, 5),
    ] {
        world.comes_to(address, id).unwrap();
    }
    let pages = |reader, archived, limit| {
        let pages = world.all_threads(reader, archived, limit);
        let ids = |page: &Vec<Thread>| page.iter().map(|thread| thread.id).collect::<Vec<_>>();
        pages.iter().map(ids).collect::<Vec<_>>()
    };
    assert_eq!(pages(EDDY, false, 2), [vec![5, 4], vec![3, 2], vec![1]]);
    assert_eq!(pages(EDDY, false, 10), [vec![5, 4, 3, 2, 1]]);
    assert_eq!(pages(KEVIN, false, 10), [vec![0; 0]]);
    let away = Op::Archive {
        thread: 3,
        archived: true,
    };
    world.send(EDDY, away).unwrap();
    world.send(EDDY, Op::Close { mailbox: 3 }).unwrap();
    assert_eq!(pages(EDDY, false, 10), [vec![5, 4, 1]]);
    assert_eq!(pages(EDDY, true, 10), [vec![3]]);
}

#[test]
fn a_reader_counts_what_is_new_at_an_ending_and_at_each_address_under_it() {
    let world = World::ending();
    for (address, id) in [(MINA, 1), (JOON, 2), (MINA, 3), (ENDING, 4)] {
        world.comes_to(address, id).unwrap();
    }
    assert_eq!(world.unread(EDDY, &[1, 2, 3]), [4, 2, 1]);
    world.send(EDDY, Op::Seen { thread: 1, mail: 1 }).unwrap();
    assert_eq!(world.unread(EDDY, &[1, 2, 3]), [3, 1, 1]);
    assert_eq!(world.unread(ORTHORY, &[1, 2, 3]), [4, 2, 1]);
    let away = Op::Archive {
        thread: 2,
        archived: true,
    };
    world.send(EDDY, away).unwrap();
    world.send(EDDY, Op::Delete { thread: 3 }).unwrap();
    assert_eq!(world.unread(ORTHORY, &[1, 2, 3]), [2, 1, 0]);
    assert_eq!(world.unread(KEVIN, &[1, 2, 3]), [0, 0, 0]);
}

#[test]
fn a_letter_goes_out_from_the_address_it_was_written_at() {
    let world = World::ending();
    world.comes_to(MINA, 1).unwrap();
    world.comes_to(JOON, 2).unwrap();
    let letter = Op::Send {
        mailbox: 2,
        thread: Some(1),
        sealed: world.sealed(3, 1),
        to_carrier: vec![3; 1168],
    };
    let refused = world.send(KEVIN, letter.clone()).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.send(EDDY, letter).unwrap();
    assert_eq!(world.mail(3).unwrap().mailbox, 2);
    assert_eq!(named(&world)[0], (2, MINA.into()), "its newest mail");
}

#[test]
fn its_notice_carries_a_mail_bound_to_its_own_address_and_opened_with_the_endings_keys() {
    let world = World::ending();
    world.comes_to(MINA, 1).unwrap();
    let (_, noted) = world.its_notice(EDDY);
    assert_eq!(noted.address, MINA);
    assert_eq!(noted.mailbox, 1);
}
