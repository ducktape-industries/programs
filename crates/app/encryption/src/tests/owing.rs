//! Whose devices are asked for what a thing lacks, as those who open it, their own keys and its versions
//! change, and that whatever is looked at a page at a time ends.
use super::*;
use crate::state::{LOOKED, OWED};

const FIRST: Work = Work::NewKey { takes_back: false };
const NEXT: Work = Work::NewKey { takes_back: true };

#[test]
fn everyone_who_opens_a_thing_is_asked_for_its_first_key_and_nobody_once_it_is_there() {
    let world = World::with_a_box();
    let first = [("mail".to_owned(), None, FIRST)];
    assert_eq!(world.owed(ALICE), first);
    assert_eq!(world.owed(BOB), first);
    assert!(world.owed(CAROL).is_empty() & world.owed(STRANGER).is_empty());
    world.first_key("mail", &[ALICE, BOB]);
    assert!(world.owed(ALICE).is_empty() & world.owed(BOB).is_empty());
}

#[test]
fn whoever_has_the_key_is_asked_for_a_copy_to_one_let_in_once_that_one_has_a_key_too() {
    let world = World::with_a_box();
    world.first_key("mail", &[ALICE]);
    assert_eq!(world.work(ALICE, "mail"), Some(Work::Copies));
    assert_eq!(world.work(BOB, "mail"), None, "who has none to copy");
    world.copied(ALICE, "mail", 1, copies(&[BOB])).unwrap();
    assert_eq!(world.work(ALICE, "mail"), None);
    world.change("mail", &[STRANGER], &[]);
    assert_eq!(
        world.work(BOB, "mail"),
        None,
        "nobody could copy it to them"
    );
    world.keyed(STRANGER, 1);
    assert_eq!(world.work(BOB, "mail"), Some(Work::Copies));
}

#[test]
fn one_let_out_is_asked_for_nothing_and_the_others_for_the_next_key() {
    let world = World::with_a_key();
    world.change("mail", &[], &[BOB]);
    assert_eq!(world.work(BOB, "mail"), None);
    assert_eq!(world.work(ALICE, "mail"), Some(NEXT));
}

#[test]
fn an_account_that_lost_a_device_has_the_next_key_of_all_it_opens_asked_for() {
    let world = World::with_a_key();
    world.loses_a_device(BOB);
    assert_eq!(world.work(ALICE, "mail"), Some(NEXT));
    assert_eq!(world.work(BOB, "mail"), Some(NEXT));
}

#[test]
fn whose_copy_failed_makes_the_next_key_and_each_account_is_asked_for_that_once() {
    let world = World::with_a_key();
    world.failed(BOB, "mail", 1);
    assert_eq!(world.work(BOB, "mail"), Some(NEXT));
    assert_eq!(world.work(ALICE, "mail"), None);
    let by_bob = next_key("mail", Some(1), copies(&[BOB, ALICE]));
    world.send(BOB, by_bob).unwrap();
    world.failed(ALICE, "mail", 2);
    assert_eq!(world.work(ALICE, "mail"), Some(NEXT));
    let by_alice = next_key("mail", Some(2), copies(&[ALICE, BOB]));
    world.send(ALICE, by_alice).unwrap();
    world.failed(BOB, "mail", 3);
    assert_eq!(
        world.work(BOB, "mail"),
        None,
        "two that open nothing of each other's stop"
    );
}

#[test]
fn where_every_copy_failed_the_others_are_asked_for_the_next_key_too() {
    let world = World::with_a_box();
    world.first_key("mail", &[ALICE]);
    world.failed(ALICE, "mail", 1);
    assert_eq!(world.work(BOB, "mail"), Some(NEXT));
}

#[test]
fn an_account_with_more_things_than_a_run_looks_at_has_them_all_looked_at_and_it_ends() {
    let world = World::with_a_box();
    let many = 60;
    for at in 0..many {
        let id = format!("box {at:02}");
        world.has(&id, &[ALICE, STRANGER]);
        world.first_key(&id, &[ALICE]);
    }
    OWN.with_borrow_mut(|all| all.insert(STRANGER, Own { newest: 1, left: 0 }));
    world.announced(HEARS, KEYRING, STRANGER).unwrap();
    let asked = |world: &World| {
        let ctx = world.chain.host(PROGRAM).query(world.env());
        let rows = OWED.all(&ctx).unwrap().into_iter();
        let copies = rows.filter(|(_, work)| *work == Work::Copies).count();
        (copies, LOOKED.all(&ctx).unwrap().len())
    };
    assert_eq!(asked(&world), (0, 1));
    world.blocks(2);
    let (first, _) = asked(&world);
    assert!((first > 0) & (first < many), "{first} in the first run");
    world.blocks(3);
    assert_eq!(asked(&world), (many, 0));
}

#[test]
fn carry_on_sent_by_anybody_does_one_page_and_books_no_other() {
    let world = World::with_a_box();
    for at in 0..30 {
        world.has(&format!("box {at:02}"), &[STRANGER]);
    }
    world.announced(HEARS, KEYRING, STRANGER).unwrap();
    let left = |world: &World| {
        let ctx = world.chain.host(PROGRAM).query(world.env());
        LOOKED.all(&ctx).unwrap().len()
    };
    world.send(CAROL, Op::CarryOn).unwrap();
    assert_eq!(left(&world), 1);
    world.blocks(2);
    assert_eq!(left(&world), 0, "the run that was booked goes on after it");
}

#[test]
fn only_what_the_role_hands_over_is_heard_of_the_program_at_the_role_mls() {
    let world = World::with_a_box();
    let refusal = world.announced(BOXES, KEYRING, BOB);
    assert_eq!(refused(refusal), code::UNAUTHORIZED);
    world.announced(HEARS, BOXES, BOB).unwrap();
    let ctx = world.chain.host(PROGRAM).query(world.env());
    assert!(LOOKED.all(&ctx).unwrap().is_empty(), "another's word");
}
