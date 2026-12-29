//! The copies of a value: who may bring one, under which key, what a newer value and a reader taken
//! off do to them, and that no blob outlives the copy that holds it.
use super::*;
use crate::following::PAGE;

fn shared(world: &World, readers: &[u64]) {
    world.create(ALICE, "deploy").unwrap();
    for account in [ALICE, BOB, CAROL] {
        world.keyed(account, 1);
    }
    world.offer("deploy", readers);
}

fn number(world: &World) -> u64 {
    world.standing("deploy").value.unwrap().number
}

fn put(over: Option<u64>, copies: Vec<SealedCopy>) -> Op {
    Op::Put {
        name: "deploy".into(),
        over,
        copies,
    }
}

#[test]
fn each_reader_has_the_copy_put_for_it_and_nobody_else_has_one() {
    let world = World::new();
    shared(&world, &[BOB]);
    let copies = world.put("deploy", None, &[ALICE, BOB], "one");
    let value = number(&world);
    for copy in &copies {
        let kept = world.kept("deploy", copy.reader).unwrap();
        assert_eq!(kept.blob, copy.blob);
        assert_eq!(kept.value, value);
        assert_eq!(kept.account_key, account_key(copy.reader, 1));
        assert_eq!(kept.len, "one for 31 under 1".len() as u64);
        assert!(world.chain.keeps_blob(&copy.blob));
    }
    assert_eq!(world.kept("deploy", CAROL), None);
}

#[test]
fn a_value_is_put_over_the_one_its_putter_saw_and_no_other() {
    let world = World::new();
    shared(&world, &[]);
    world.put("deploy", None, &[ALICE], "one");
    let first = number(&world);
    let late = put(None, vec![world.copy(ALICE, 1, "late")]);
    let refused = world.send(ALICE, late).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    world.put("deploy", Some(first), &[ALICE], "two");
    assert!(number(&world) > first);
}

#[test]
fn a_put_with_a_copy_nobody_may_have_is_refused_whole() {
    let world = World::new();
    shared(&world, &[BOB]);
    let mine = || world.copy(ALICE, 1, "one");
    let of_another_kind = SealedCopy {
        blob: world.chain.put_blob("picture", b"a duck".to_vec()).unwrap(),
        ..mine()
    };
    let not_there = SealedCopy {
        blob: BlobId::Sha256([9; 32]),
        ..mine()
    };
    for (copies, refused_as) in [
        (vec![], code::INVALID_INPUT),
        (vec![mine(), mine()], code::INVALID_INPUT),
        (vec![mine(), world.copy(CAROL, 1, "one")], code::WRONG_STATE),
        (vec![mine(), world.copy(BOB, 2, "one")], code::WRONG_STATE),
        (vec![of_another_kind], code::INVALID_INPUT),
        (vec![not_there], code::NOT_FOUND),
    ] {
        let refused = world.send(ALICE, put(None, copies)).unwrap_err();
        assert_eq!(refused.code, refused_as, "{}", refused.message);
        assert_eq!(world.standing("deploy").value, None);
    }
    let of_nobodys = Op::Put {
        name: "deploy".into(),
        over: None,
        copies: vec![world.copy(BOB, 1, "one")],
    };
    let refused = world.send(BOB, of_nobodys).unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND, "bob has no such secret");
}

#[test]
fn a_value_comes_with_its_owners_copy_save_for_an_owner_who_can_have_none() {
    let world = World::new();
    shared(&world, &[BOB]);
    let for_bob_alone = || put(None, vec![world.copy(BOB, 1, "one")]);
    let refused = world.send(ALICE, for_bob_alone()).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert_eq!(world.standing("deploy").value, None);
    world.leaves(ALICE, 1);
    let refused = world.send(ALICE, for_bob_alone()).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "she could keep a key");

    world.create(AGENT, "deploy").unwrap();
    world.send(AGENT, offer("deploy", vec![BOB])).unwrap();
    world.send(AGENT, for_bob_alone()).unwrap();
}

#[test]
fn the_owner_brings_any_reader_a_copy_and_a_reader_its_own_alone() {
    let world = World::new();
    shared(&world, &[BOB, CAROL]);
    world.put("deploy", None, &[ALICE], "one");
    let value = number(&world);
    let for_carol = || world.copy(CAROL, 1, "one");
    let refused = world.hand(BOB, "deploy", value, for_carol()).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    world.hand(ALICE, "deploy", value, for_carol()).unwrap();
    assert!(world.kept("deploy", CAROL).is_some());
    let own = world.copy(BOB, 1, "one");
    world.hand(BOB, "deploy", value, own).unwrap();
    assert!(world.kept("deploy", BOB).is_some());
    world.withdraw("deploy", CAROL);
    let refused = world.hand(CAROL, "deploy", value, for_carol()).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE, "taken off, it brings none");
    world.put("deploy", Some(value), &[ALICE], "two");
    let of_the_first = world.copy(BOB, 1, "one");
    let refused = world.hand(BOB, "deploy", value, of_the_first).unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
}

#[test]
fn a_copy_under_a_newer_key_takes_the_place_of_the_one_before_and_a_second_under_one_key_does_not()
{
    let world = World::new();
    shared(&world, &[BOB]);
    let copies = world.put("deploy", None, &[ALICE, BOB], "one");
    let value = number(&world);
    let second = world.copy(BOB, 1, "another");
    world.hand(BOB, "deploy", value, second).unwrap();
    assert_eq!(world.kept("deploy", BOB).unwrap().blob, copies[1].blob);
    world.leaves(BOB, 1);
    world.keyed(BOB, 2);
    let anew = world.copy(BOB, 2, "one");
    world.hand(BOB, "deploy", value, anew.clone()).unwrap();
    assert_eq!(world.kept("deploy", BOB).unwrap().blob, anew.blob);
    assert!(!world.chain.keeps_blob(&copies[1].blob));
    assert!(world.chain.keeps_blob(&anew.blob));
}

#[test]
fn a_reader_taken_off_loses_its_copy_at_once_and_may_be_brought_one_again() {
    let world = World::new();
    shared(&world, &[BOB]);
    let copies = world.put("deploy", None, &[ALICE, BOB], "one");
    let value = number(&world);
    world.withdraw("deploy", BOB);
    assert_eq!(world.kept("deploy", BOB), None);
    assert!(!world.chain.keeps_blob(&copies[1].blob));
    assert!(world.chain.keeps_blob(&copies[0].blob));
    world.offer("deploy", &[BOB]);
    assert_eq!(world.kept("deploy", BOB), None);
    let again = world.copy(BOB, 1, "one");
    world.hand(ALICE, "deploy", value, again).unwrap();
    assert!(world.kept("deploy", BOB).is_some());
}

#[test]
fn no_copy_of_an_earlier_value_is_answered_and_their_blobs_go_a_page_a_block() {
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    world.keyed(ALICE, 1);
    let many: Vec<u64> = (1000..1000 + PAGE + 5).collect();
    for account in &many {
        world.chain.hold(account.to_be_bytes(), *account);
        world.keyed(*account, 1);
    }
    world.offer("deploy", &many);
    let readers: Vec<u64> = [ALICE].into_iter().chain(many).collect();
    let copies = world.put("deploy", None, &readers, "one");
    let value = number(&world);
    world.put("deploy", Some(value), &[ALICE], "two");
    let kept = |world: &World| {
        let kept = copies
            .iter()
            .filter(|copy| world.chain.keeps_blob(&copy.blob));
        kept.count()
    };
    assert_eq!(world.kept("deploy", readers[50]), None);
    assert!(kept(&world) > 0);
    world.blocks(3);
    assert_eq!(kept(&world), 0);
    assert!(world.kept("deploy", ALICE).is_some());
}

#[test]
fn a_removed_secret_keeps_its_name_till_its_last_reader_and_copy_are_gone() {
    let world = World::new();
    shared(&world, &[BOB]);
    let many: Vec<u64> = (2000..2000 + PAGE + 5).collect();
    for account in &many {
        world.chain.hold(account.to_be_bytes(), *account);
    }
    world.offer("deploy", &many);
    let copies = world.put("deploy", None, &[ALICE, BOB], "one");
    let name = "deploy".to_owned();
    world.send(ALICE, Op::Remove { name }).unwrap();
    assert_eq!(world.kept("deploy", ALICE), None);
    let held = world.create(ALICE, "deploy").unwrap_err();
    assert_eq!(held.code, code::ALREADY_EXISTS);
    world.blocks(3);
    assert!(
        copies
            .iter()
            .all(|copy| !world.chain.keeps_blob(&copy.blob))
    );
    world.create(ALICE, "deploy").unwrap();
    assert!(offered_to(&world, "deploy").is_empty());
    assert_eq!(world.standing("deploy").value, None);
}
