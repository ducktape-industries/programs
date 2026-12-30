//! Whether a key is current: worked out as it is asked, from who opens the thing now and what became of
//! the account keys its copies are for.
use super::*;

#[test]
fn a_key_that_a_lost_device_could_have_takes_nothing_more_in_that_very_block() {
    let world = World::with_a_key();
    OWN.with_borrow_mut(|all| all.get_mut(&BOB).unwrap().left = 1);
    assert_eq!(world.stands("mail"), (1, false), "with nothing heard yet");
    assert_eq!(refused(world.keeps("mail", 1)), KEY_BEHIND);
}

#[test]
fn a_key_no_device_opens_any_more_takes_nothing_and_the_next_needs_no_press() {
    let world = World::with_a_box();
    world.has("own", &[ALICE]);
    world.first_key("own", &[ALICE]);
    world.keyed(ALICE, 2);
    assert_eq!(
        world.states(ALICE, "own"),
        [(ALICE, CopyState::UnderEarlierKey)]
    );
    assert_eq!(world.stands("own"), (1, false));
    let next = Work::NewKey { takes_back: true };
    assert_eq!(world.work(ALICE, "own"), Some(next));
    let made = next_key("own", Some(1), vec![copy(ALICE, 2)]);
    world.send(ALICE, made).unwrap();
    assert_eq!(world.stands("own"), (2, true));
}

#[test]
fn one_of_two_who_started_anew_gets_a_copy_from_the_other_and_the_key_stands() {
    let world = World::with_a_key();
    world.keyed(BOB, 2);
    assert_eq!(world.stands("mail"), (1, true));
    assert_eq!(world.work(ALICE, "mail"), Some(Work::Copies));
    let anew = vec![copy(BOB, 2)];
    world.copied(ALICE, "mail", 1, anew).unwrap();
    assert_eq!(
        world.states(BOB, "mail"),
        [(ALICE, CopyState::Opens), (BOB, CopyState::Opens)]
    );
    assert_eq!(world.work(ALICE, "mail"), None);
}

#[test]
fn a_key_whose_every_copy_failed_takes_nothing_more() {
    let world = World::with_a_key();
    world.failed(BOB, "mail", 1);
    assert_eq!(world.stands("mail"), (1, true));
    world.failed(ALICE, "mail", 1);
    assert_eq!(world.stands("mail"), (1, false));
}

#[test]
fn each_who_opens_a_thing_and_its_program_read_how_the_others_stand_and_a_stranger_does_not() {
    let world = World::with_a_box();
    world.change("mail", &[CAROL, STRANGER], &[]);
    world.first_key("mail", &[ALICE, BOB]);
    world.failed(BOB, "mail", 1);
    let stand = [
        (ALICE, CopyState::Opens),
        (BOB, CopyState::Failed),
        (CAROL, CopyState::NoCopy),
        (STRANGER, CopyState::NoKey),
    ];
    assert_eq!(world.states(BOB, "mail"), stand);
    world.change("mail", &[], &[STRANGER]);
    let asked = |id: &str| Query::Openers {
        thing: the(id),
        page: page(),
    };
    assert_eq!(
        refused(world.ask(STRANGER, asked("mail"))),
        code::UNAUTHORIZED
    );
    let none = world.ask(STRANGER, asked("nothing")).unwrap();
    assert_eq!(none, Reply::Openers(None));
    let by = |program: &str| -> Result<Reply, Error> {
        let asker = Origin::Program(program.into());
        world.chain.query_as(asker, PROGRAM, &asked("mail"))
    };
    assert!(by(BOXES).is_ok(), "its own program reads who opens it");
    assert_eq!(refused(by(HEARS)), code::UNAUTHORIZED);
}

#[test]
fn an_account_reads_what_it_opens_with_its_copy_of_each_newest_key() {
    let world = World::with_a_key();
    world.has("empty", &[BOB]);
    let asked = Query::Things { page: page() };
    let Reply::Things(things) = world.ask(BOB, asked.clone()).unwrap() else {
        panic!("Things answers a page");
    };
    let mail = Held {
        thing: the("mail"),
        bound_to: BOXES.into(),
        version: 1,
        public: public(1),
        state: CopyState::Opens,
        copy: Some(copy(BOB, 1)),
    };
    assert_eq!(things.items, [mail], "one with no key yet is left out");
    let Reply::Things(none) = world.ask(STRANGER, asked).unwrap() else {
        panic!("Things answers a page");
    };
    assert!(none.items.is_empty());
}

#[test]
fn a_thing_of_more_openers_than_mls_is_asked_of_at_once_stands_by_all_of_them() {
    let world = World::with_a_box();
    let many: Vec<u64> = (1000..1230).chain([ALICE]).collect();
    OWN.with_borrow_mut(|all| {
        let own = Own { newest: 1, left: 0 };
        all.extend(many.iter().map(|account| (*account, own)));
    });
    world.has("list", &many);
    world.first_key("list", &[ALICE]);
    for some in many.chunks(COPIES_IN_AN_OP) {
        world.copied(ALICE, "list", 1, copies(some)).unwrap();
    }
    assert_eq!(world.stands("list"), (1, true));
    OWN.with_borrow_mut(|all| all.get_mut(&1229).unwrap().left = 1);
    assert_eq!(world.stands("list"), (1, false));
}
