//! What a reader and an owner are told, once each, in which words, and until when.
use notifications_contract::{Notice, Strength, Words};

use super::*;

fn notices(world: &World, recipient: u64) -> Vec<Notice> {
    let query = notifications_contract::Query::LiveNotices {
        recipient,
        page: notifications_contract::PageRequest::first(8),
    };
    match world.chain.query(NOTICES, &query).unwrap() {
        notifications_contract::Reply::Notices(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn words(world: &World, notice: &Notice) -> Words {
    let seq = notice.change.seq;
    let query = notifications_contract::Query::Worded { seq };
    let read = world.chain.query(NOTICES, &query).unwrap();
    let notifications_contract::Reply::Worded(Some(worded)) = read else {
        panic!("Worded answers the notice");
    };
    worded.words.expect("secrets words its notices")
}

fn titles(world: &World, recipient: u64) -> Vec<String> {
    let notices = notices(world, recipient);
    let titles = notices.iter().map(|notice| words(world, notice).title);
    titles.collect()
}

fn shared() -> World {
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    world.keyed(ALICE, 1);
    world.offer("deploy", &[BOB]);
    world.put("deploy", None, &[ALICE], "one");
    world
}

/// identity announces, through the subscriptions role, that a key of the account's left it.
fn says_a_key_left(world: &World, account: u64) {
    let left = identity_contract::OpenersLeft {
        account,
        height: world.env().height,
        programs: vec![(PROGRAM.into(), 1)],
    };
    let op = Op::Announced(announcement(identity_contract::PROGRAM, abi::encode(&left)));
    let role = Origin::Program(HEARS.into());
    world.chain.submit(role, PROGRAM, &op).unwrap();
}

fn announcement(program: &str, event: Vec<u8>) -> subscriptions_contract::Announcement {
    subscriptions_contract::Announcement {
        n: 1,
        addresses: vec![ducklink::path(program, &["account", "32"]).unwrap()],
        kind: identity_contract::OPENERS_LEFT_KIND.into(),
        by: None,
        height: 1,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    }
}

#[test]
fn an_account_let_in_is_told_once_whose_secret_it_opens_until_it_is_let_out() {
    let world = World::new();
    world.create(ALICE, "anthropic/key").unwrap();
    world.offer("anthropic/key", &[BOB]);
    world.offer("anthropic/key", &[BOB]);
    let told = notices(&world, BOB);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].strength, Strength::Alert);
    let read = words(&world, &told[0]);
    assert_eq!(read.title, "account 31 lets you open anthropic/key");
    assert_eq!(read.body, "label of anthropic/key");
    let link = "@ducktape-industries/secrets/secret/31/anthropic/key";
    assert_eq!(read.link.as_deref(), Some(link));
    world.withdraw("anthropic/key", BOB);
    assert!(notices(&world, BOB).is_empty());
    world.offer("anthropic/key", &[BOB]);
    assert_eq!(notices(&world, BOB).len(), 1, "let in anew it is told anew");
}

#[test]
fn an_owner_hears_that_a_reader_waits_for_a_copy_until_one_comes() {
    let world = shared();
    assert!(notices(&world, ALICE).is_empty(), "bob has no key yet");
    world.keyed(BOB, 1);
    world.next_block_ends();
    assert_eq!(titles(&world, ALICE), ["account 32 waits for deploy"]);
    let again = Op::TellOwners {
        account: BOB,
        after: None,
    };
    world.send(STRANGER, again).unwrap();
    assert_eq!(notices(&world, ALICE).len(), 1, "nobody rings them twice");
    let value = world.standing("deploy").value.unwrap().number;
    let copy = world.copy(BOB, 1, "one");
    world.hand(ALICE, "deploy", value, copy).unwrap();
    assert!(notices(&world, ALICE).is_empty());
}

#[test]
fn a_reader_taken_off_while_it_waits_is_waited_for_no_more() {
    let world = shared();
    world.keyed(BOB, 1);
    world.next_block_ends();
    assert_eq!(notices(&world, ALICE).len(), 1);
    world.withdraw("deploy", BOB);
    assert!(notices(&world, ALICE).is_empty());
}

#[test]
fn an_owner_hears_to_change_a_value_a_key_that_left_could_open_until_a_new_one_is_put() {
    let world = shared();
    world.keyed(BOB, 1);
    let value = world.standing("deploy").value.unwrap().number;
    let copy = world.copy(BOB, 1, "one");
    world.hand(ALICE, "deploy", value, copy).unwrap();
    says_a_key_left(&world, BOB);
    world.next_block_ends();
    assert!(notices(&world, ALICE).is_empty(), "identity knows of none");
    world.leaves(BOB, 1);
    says_a_key_left(&world, BOB);
    world.next_block_ends();
    assert_eq!(titles(&world, ALICE), ["Change deploy where it is used"]);
    let told = notices(&world, ALICE);
    let body = words(&world, &told[0]).body;
    assert!(body.contains("account 32's"), "{body}");
    says_a_key_left(&world, BOB);
    world.next_block_ends();
    assert_eq!(notices(&world, ALICE), told, "told once");
    world.put("deploy", Some(value), &[ALICE], "two");
    assert!(notices(&world, ALICE).is_empty());
}

#[test]
fn an_owner_hears_of_a_key_that_left_their_own_account_too() {
    let world = shared();
    world.leaves(ALICE, 1);
    says_a_key_left(&world, ALICE);
    world.next_block_ends();
    let told = notices(&world, ALICE);
    let body = words(&world, &told[0]).body;
    assert!(body.contains("left your account"), "{body}");
}

#[test]
fn a_removed_secret_leaves_no_notice_behind() {
    let world = shared();
    world.leaves(ALICE, 1);
    world.keyed(BOB, 1);
    says_a_key_left(&world, ALICE);
    world.next_block_ends();
    assert_eq!(notices(&world, ALICE).len(), 2);
    let name = "deploy".to_owned();
    world.send(ALICE, Op::Remove { name }).unwrap();
    assert!(notices(&world, ALICE).is_empty());
    assert!(notices(&world, BOB).is_empty());
}

#[test]
fn an_activity_is_taken_from_the_role_alone_and_only_identitys_word_of_a_key_tells_anyone() {
    let world = shared();
    world.next_block_ends();
    world.leaves(ALICE, 1);
    let left = identity_contract::OpenersLeft {
        account: ALICE,
        height: 1,
        programs: vec![(PROGRAM.into(), 1)],
    };
    let from = |program: &str| Op::Announced(announcement(program, abi::encode(&left)));
    let by_hand = world
        .send(STRANGER, from(identity_contract::PROGRAM))
        .unwrap_err();
    assert_eq!(by_hand.code, code::UNAUTHORIZED);
    let role = Origin::Program(HEARS.into());
    let of_chat = from("ducktape-industries/chat");
    world.chain.submit(role, PROGRAM, &of_chat).unwrap();
    world.next_block_ends();
    assert!(notices(&world, ALICE).is_empty());
}

#[test]
fn more_secrets_than_a_page_are_told_of_a_page_a_block() {
    let world = World::new();
    world.keyed(ALICE, 1);
    let many = crate::following::PAGE + 2;
    for at in 0..many {
        let name = format!("key {at}");
        world.create(ALICE, &name).unwrap();
        world.put(&name, None, &[ALICE], &name);
    }
    world.leaves(ALICE, 1);
    says_a_key_left(&world, ALICE);
    world.blocks(3);
    let query = notifications_contract::Query::LiveNotices {
        recipient: ALICE,
        page: notifications_contract::PageRequest::first(100),
    };
    let read = world.chain.query(NOTICES, &query).unwrap();
    let notifications_contract::Reply::Notices(told) = read else {
        panic!("LiveNotices answers notices");
    };
    assert_eq!(told.items.len() as u64, many);
}

#[test]
fn the_program_hears_identity_from_its_first_block() {
    let world = World::new();
    world.chain.init(PROGRAM, &()).unwrap();
    let address = ducklink::path(identity_contract::PROGRAM, &[]).unwrap();
    let deliver = crate::waiting::announced_as();
    let hears = subscriptions_contract::Op::SubscribeToPublic {
        address,
        deliver: deliver.clone(),
    };
    assert_eq!(sent(), [Sent::Heard(hears)]);
    let activity = announcement(identity_contract::PROGRAM, Vec::new());
    let handed = [deliver, abi::encode(&activity)].concat();
    assert_eq!(handed, abi::encode(&Op::Announced(activity)));
}
