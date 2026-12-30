//! Who opens a thing: said by its program alone, in the op that changes it, and started over with a name
//! that was there before.
use super::*;

#[test]
fn a_program_says_it_of_its_own_things_and_nobody_else_does() {
    let world = World::with_a_box();
    let make = |id: &str| Op::Create {
        kind: "box".into(),
        id: id.into(),
        openers: vec![STRANGER],
    };
    assert_eq!(
        refused(world.send(STRANGER, make("mail"))),
        code::UNAUTHORIZED
    );
    let change = Op::Openers {
        kind: "box".into(),
        id: "mail".into(),
        joined: vec![STRANGER],
        left: Vec::new(),
    };
    assert_eq!(refused(world.send(STRANGER, change)), code::UNAUTHORIZED);
    let by_another = Origin::Program(KEYRING.into());
    world
        .chain
        .submit(by_another, PROGRAM, &make("mail"))
        .unwrap();
    let theirs = Query::Key {
        thing: Resource::new(KEYRING, "box", "mail"),
    };
    let Reply::Key(Some(theirs)) = world.ask(STRANGER, theirs).unwrap() else {
        panic!("a program makes a key for a thing of its own");
    };
    assert_eq!(theirs.bound_to, KEYRING);
    assert_eq!(world.states(ALICE, "mail").len(), 2, "and no other's");
}

#[test]
fn a_change_of_openers_names_a_thing_that_was_made_and_each_account_once() {
    let world = World::with_a_box();
    let change = |id: &str, joined: &[u64], left: &[u64]| {
        let change = BoxOp::Change(id.into(), joined.to_vec(), left.to_vec());
        refused(world.boxes(change))
    };
    assert_eq!(change("nothing", &[ALICE], &[]), code::NOT_FOUND);
    assert_eq!(change("mail", &[CAROL], &[CAROL]), code::INVALID_INPUT);
    let within = world.boxes(BoxOp::Make("mail/1".into(), vec![ALICE]));
    assert_eq!(refused(within), code::INVALID_INPUT);
}

#[test]
fn whoever_is_in_already_or_out_already_changes_nothing() {
    let world = World::with_a_key();
    world.change("mail", &[BOB], &[CAROL]);
    assert_eq!(world.stands("mail"), (1, true));
    world.keeps("mail", 1).unwrap();
}

#[test]
fn once_somebody_is_let_out_nothing_is_kept_under_a_key_they_had_from_that_op_on() {
    let world = World::with_a_key();
    world.keeps("mail", 1).unwrap();
    world.change("mail", &[], &[BOB]);
    assert_eq!(refused(world.keeps("mail", 1)), KEY_BEHIND);
    assert_eq!(world.stands("mail"), (1, false));
    let next = with_back(next_key("mail", Some(1), copies(&[ALICE])));
    world.send(ALICE, next).unwrap();
    assert_eq!(refused(world.keeps("mail", 1)), KEY_BEHIND);
    world.keeps("mail", 2).unwrap();
}

#[test]
fn nothing_is_kept_before_there_is_a_key_nor_for_a_thing_that_has_none() {
    let world = World::with_a_box();
    assert_eq!(refused(world.keeps("mail", 1)), encryption_role::NO_KEY);
    assert_eq!(refused(world.keeps("nothing", 1)), encryption_role::NO_KEY);
}

#[test]
fn whoever_asks_of_a_thing_no_program_made_here_is_answered_nothing_and_not_shut_out() {
    let world = World::with_a_box();
    let (thing, page) = (the("nothing"), page());
    let brought = Query::Brought {
        thing: thing.clone(),
        page: page.clone(),
    };
    assert_eq!(world.versions(CAROL, "nothing").unwrap(), []);
    let Reply::Brought(read) = world.ask(CAROL, brought).unwrap() else {
        panic!("Brought answers what was brought");
    };
    assert_eq!(read.items, []);
    let openers = world.ask(CAROL, Query::Openers { thing, page }).unwrap();
    assert_eq!(openers, Reply::Openers(None));
}

#[test]
fn a_thing_made_anew_hands_no_key_of_the_old_one_on_then_or_later() {
    let world = World::with_a_key();
    world.has("mail", &[BOB, CAROL]);
    assert_eq!(world.stands("mail"), (1, false));
    assert_eq!(refused(world.versions(ALICE, "mail")), code::UNAUTHORIZED);
    let first = Work::NewKey { takes_back: false };
    assert_eq!(world.work(BOB, "mail"), Some(first));
    assert_eq!(world.work(ALICE, "mail"), None);
    let next = next_key("mail", Some(1), copies(&[BOB, CAROL]));
    let with_the_old = world.send(BOB, with_back(next.clone()));
    assert_eq!(refused(with_the_old), code::INVALID_INPUT);
    world.send(BOB, next).unwrap();
    assert_eq!(world.stands("mail"), (2, true));
    assert_eq!(
        world.work(BOB, "mail"),
        None,
        "nobody is asked for it later"
    );
    let later = Op::Copies {
        thing: the("mail"),
        version: 2,
        copies: Vec::new(),
        back: Some(vec![1; UNDER_A_KEY]),
    };
    assert_eq!(refused(world.send(BOB, later)), code::INVALID_INPUT);
    let read = world.versions(BOB, "mail").unwrap();
    assert_eq!(read[1].copy, Some(copy(BOB, 1)), "what opened stays open");
}

#[test]
fn a_program_that_brings_its_things_over_twice_puts_out_who_left_in_between() {
    let world = World::with_a_box();
    let opened_by = |openers: &[u64]| {
        let op = BoxOp::OpenedBy("old".into(), openers.to_vec());
        world.boxes(op).unwrap();
    };
    opened_by(&[ALICE, BOB]);
    world.first_key("old", &[ALICE, BOB]);
    opened_by(&[BOB, ALICE]);
    assert_eq!(
        world.stands("old"),
        (1, true),
        "the same ones change nothing"
    );
    opened_by(&[ALICE, CAROL]);
    assert_eq!(refused(world.keeps("old", 1)), KEY_BEHIND);
    let accounts: Vec<u64> = (world.states(ALICE, "old").iter())
        .map(|(account, _)| *account)
        .collect();
    assert_eq!(accounts, [ALICE, CAROL]);
}

#[test]
fn a_thing_of_more_openers_than_a_page_is_brought_over_whole() {
    let world = World::with_a_box();
    let many: Vec<u64> = (1000..1250).collect();
    let op = |openers: &[u64]| BoxOp::OpenedBy("list".into(), openers.to_vec());
    world.boxes(op(&many)).unwrap();
    world.boxes(op(&many[..249])).unwrap();
    let ctx = world.chain.host(PROGRAM).query(world.env());
    let open = crate::state::OPENERS.all(&ctx).unwrap().into_iter();
    let open = open.filter(|((_, _, id), _)| id == "list");
    assert_eq!(open.count(), 249);
}

#[test]
fn a_program_that_is_renamed_finds_its_things_and_they_stay_bound_to_its_first_name() {
    let mut world = World::with_a_key();
    let named = "crates";
    world.chain.rename(BOXES, named).unwrap();
    world.chain.seat::<Boxes>(named);
    world.chain.register(named, 950);
    let now = Resource::new(named, "box", "mail");
    let key = Query::Key { thing: now.clone() };
    let Reply::Key(Some(key)) = world.ask(BOB, key).unwrap() else {
        panic!("a renamed program has its keys");
    };
    assert_eq!((key.version, key.bound_to.as_str()), (1, BOXES));
    let change = BoxOp::Change("mail".into(), Vec::new(), vec![BOB]);
    world.chain.submit(signed(ALICE), named, &change).unwrap();
    let Reply::Owed(owed) = world.ask(ALICE, Query::Owed { page: page() }).unwrap() else {
        panic!("Owed answers a page");
    };
    assert_eq!((&owed.items[0].thing, owed.items.len()), (&now, 1));
    assert_eq!(owed.items[0].bound_to, BOXES);
}
