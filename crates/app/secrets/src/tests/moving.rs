//! What a vault of an earlier version still keeps: its node seals it to the readers and deletes the
//! file, its slot goes with the last, and its owner hears to change it.
use ::program::implements::Called;
use ::program::within::Sealed;
use awaits_contract::{Op as Awaits, WorkEnd};
use moves::walked;
use notifier_trait::Reason;

use super::*;
use crate::state::{
    HELD, HELD_BY, HELD_VALUE, HOLDERS, NEXT_VALUE, STORED, STORED_FOR, STORED_VALUE,
};

const VAULT: [u8; 32] = [1; 32];
const OTHER: [u8; 32] = [2; 32];

fn deploy() -> (u64, String) {
    (ALICE, "deploy".to_owned())
}

/// Writes what an earlier version kept of a value held in VAULT's folder.
fn held(world: &World, name: &str, value: u64) {
    let run = world.run();
    let secret = (ALICE, name.to_owned());
    HELD.put(&run, &secret, &VAULT.to_vec());
    HELD_VALUE.put(&run, &secret, &value);
    HELD_BY.insert(&run, &(VAULT.to_vec(), ALICE, name.to_owned()));
    HOLDERS.insert(&run, &VAULT.to_vec());
    NEXT_VALUE.put(&run, &(value + 1));
}

/// Writes what an earlier version kept of a value sealed to a node that had not taken it.
fn awaited(world: &World, node: [u8; 32], value: u64) {
    let run = world.run();
    let kept = Stored {
        node: node.to_vec(),
        sealed: b"sealed to the vault".to_vec(),
    };
    STORED.put(&run, &deploy(), &kept);
    STORED_VALUE.put(&run, &deploy(), &value);
    STORED_FOR.insert(&run, &(node.to_vec(), ALICE, "deploy".to_owned()));
    HOLDERS.insert(&run, &node.to_vec());
    NEXT_VALUE.put(&run, &(value + 1));
}

fn world() -> World {
    let world = World::new();
    SLOTS.with_borrow_mut(|slots| slots.insert(VAULT.to_vec(), 5));
    world.create(ALICE, "deploy").unwrap();
    world
}

fn numbered(value: u64) -> Vec<ValueRef> {
    let (owner, name) = deploy();
    vec![ValueRef { owner, name, value }]
}

fn moved(value: u64, readers: &[u64]) -> Op {
    let copy = |reader: &u64| MovedCopy {
        reader: *reader,
        account_key: account_key(*reader, 1),
        sealed: format!("value {value} for {reader}").into_bytes(),
    };
    let (owner, name) = deploy();
    Op::Moved {
        owner,
        name,
        value,
        copies: readers.iter().map(copy).collect(),
    }
}

fn deleting(world: &World, node: [u8; 32]) -> Vec<ValueRef> {
    let asked = Query::Deleting {
        node: node.to_vec(),
        page: page(),
    };
    match world.ask(asked) {
        Reply::Values(values) => values.items,
        other => panic!("{other:?}"),
    }
}

fn deleted(world: &World, node: [u8; 32], values: Vec<ValueRef>) -> Result<(), Error> {
    let node_key = node.to_vec();
    world.signed(
        &node,
        Op::Deleted {
            node: node_key,
            values,
        },
    )
}

fn has_a_slot(node: [u8; 32]) -> bool {
    SLOTS.with_borrow(|slots| slots.contains_key(node.as_slice()))
}

fn titles(world: &World) -> Vec<String> {
    let query = attribution::Query::LiveNotices {
        recipient: ALICE,
        page: attribution::PageRequest::first(8),
    };
    let read = world.chain.query(NOTICES, &query).unwrap();
    let attribution::Reply::Notices(told) = read else {
        panic!("LiveNotices answers notices");
    };
    let title = |notice: &attribution::Notice| {
        let seq = notice.change.seq;
        let worded = attribution::Query::Worded { seq };
        let read = world.chain.query(NOTICES, &worded).unwrap();
        let attribution::Reply::Worded(Some(worded)) = read else {
            panic!("Worded answers the notice");
        };
        worded.words.unwrap().title
    };
    told.items.iter().map(title).collect()
}

#[test]
fn a_value_moves_to_its_readers_and_the_vault_goes_with_its_last_file() {
    let world = world();
    held(&world, "deploy", 8);
    world.offer("deploy", &[BOB, CAROL]);
    world.keyed(BOB, 1);
    let standing = world.standing("deploy");
    assert_eq!(standing.plain_on, Some(VAULT.to_vec()));
    let value = standing.value.unwrap();
    assert_eq!(
        (value.number, value.put, value.was_in_vault),
        (8, None, true)
    );
    let with_none = world.signed(&VAULT, moved(8, &[])).unwrap_err();
    assert_eq!(with_none.code, code::INVALID_INPUT);
    world.signed(&VAULT, moved(8, &[BOB])).unwrap();
    let copy = world.kept("deploy", BOB).unwrap();
    assert!(world.chain.keeps_blob(&copy.blob));
    world.next_block_ends();
    assert_eq!(deleting(&world, VAULT), [], "its owner has no copy yet");
    assert_eq!(titles(&world), [""; 0], "the vault brings each theirs");
    world.keyed(ALICE, 1);
    world.signed(&VAULT, moved(8, &[ALICE, BOB])).unwrap();
    assert_eq!(world.kept("deploy", BOB), Some(copy));
    let standing = world.standing("deploy");
    let value = standing.value.unwrap();
    assert_eq!((value.number, value.was_in_vault), (8, true));
    assert_eq!(standing.owner.state, CopyState::Opens);
    assert_eq!(standing.plain_on, Some(VAULT.to_vec()), "its file stands");
    assert_eq!(titles(&world), ["Change deploy where it is used"]);
    assert_eq!(deleting(&world, VAULT), numbered(8));
    assert!(has_a_slot(VAULT));
    deleted(&world, VAULT, numbered(8)).unwrap();
    assert!(!has_a_slot(VAULT));
    assert_eq!(world.standing("deploy").plain_on, None);
}

#[test]
fn a_vault_with_another_file_keeps_its_slot_and_one_with_nothing_left_gives_it_back() {
    let world = world();
    world.create(ALICE, "github").unwrap();
    held(&world, "deploy", 8);
    held(&world, "github", 9);
    world.keyed(ALICE, 1);
    world.signed(&VAULT, moved(8, &[ALICE])).unwrap();
    deleted(&world, VAULT, numbered(8)).unwrap();
    assert!(has_a_slot(VAULT), "github's file is there");
    let name = "github".to_owned();
    world.send(ALICE, Op::Remove { name }).unwrap();
    let left = deleting(&world, VAULT);
    assert_eq!(left.len(), 1);
    deleted(&world, VAULT, left).unwrap();
    assert!(!has_a_slot(VAULT));
    SLOTS.with_borrow_mut(|slots| slots.insert(OTHER.to_vec(), 6));
    deleted(&world, OTHER, Vec::new()).unwrap();
    assert!(!has_a_slot(OTHER), "it never kept one");
}

/// A secret that an agent with no signing key made, whose value a vault keeps.
fn an_agents() -> World {
    let world = world();
    world.create(AGENT, "deploy").unwrap();
    let run = world.run();
    let secret = (AGENT, "deploy".to_owned());
    HELD.put(&run, &secret, &VAULT.to_vec());
    HELD_VALUE.put(&run, &secret, &8);
    HELD_BY.insert(&run, &(VAULT.to_vec(), AGENT, "deploy".to_owned()));
    HOLDERS.insert(&run, &VAULT.to_vec());
    drop(run);
    let offered = offer("deploy", vec![BOB, CAROL]);
    world.send(AGENT, offered).unwrap();
    world
}

fn moved_to_bob() -> Op {
    let Op::Moved { copies, .. } = moved(8, &[BOB]) else {
        unreachable!()
    };
    Op::Moved {
        owner: AGENT,
        name: "deploy".into(),
        value: 8,
        copies,
    }
}

#[test]
fn a_value_whose_owner_can_keep_no_key_stays_until_each_reader_who_can_has_a_copy() {
    let world = an_agents();
    world.keyed(BOB, 1);
    world.signed(&VAULT, moved_to_bob()).unwrap();
    assert_eq!(deleting(&world, VAULT), [], "CAROL may still open Secrets");
    let withdraw = Op::Withdraw {
        name: "deploy".into(),
        accounts: vec![CAROL],
    };
    world.send(AGENT, withdraw).unwrap();
    let file = ValueRef {
        owner: AGENT,
        name: "deploy".into(),
        value: 8,
    };
    assert_eq!(deleting(&world, VAULT), [file]);
    let asked = Query::Copy {
        owner: AGENT,
        name: "deploy".into(),
        reader: BOB,
    };
    assert!(matches!(world.ask(asked), Reply::Copy(Some(_))));
}

#[test]
fn only_the_node_that_has_a_value_moves_it_and_only_while_it_is_the_newest() {
    let world = world();
    held(&world, "deploy", 8);
    world.keyed(ALICE, 1);
    world.signed(&OTHER, moved(8, &[ALICE])).unwrap();
    world.signed(&VAULT, moved(7, &[ALICE])).unwrap();
    assert_eq!(world.kept("deploy", ALICE), None);
    world.put("deploy", Some(8), &[ALICE], "nine");
    let own = world.kept("deploy", ALICE).unwrap();
    assert_eq!(own.value, 9);
    world.signed(&VAULT, moved(8, &[ALICE])).unwrap();
    assert_eq!(world.kept("deploy", ALICE), Some(own));
    assert_eq!(deleting(&world, VAULT), numbered(8), "its file still goes");
    assert!(!world.standing("deploy").value.unwrap().was_in_vault);
    let by_a_stranger = Op::Deleted {
        node: VAULT.to_vec(),
        values: numbered(8),
    };
    let refused = world.send(STRANGER, by_a_stranger).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
}

#[test]
fn a_value_no_vault_had_taken_moves_too_and_its_sender_hears_that_it_did() {
    let world = world();
    held(&world, "deploy", 8);
    awaited(&world, VAULT, 9);
    world.keyed(ALICE, 1);
    world.signed(&VAULT, moved(8, &[ALICE])).unwrap();
    assert_eq!(world.kept("deploy", ALICE), None, "a newer one waits");
    sent();
    world.signed(&VAULT, moved(9, &[ALICE])).unwrap();
    let ended = Awaits::End {
        work: abi::encode(&crate::ends::Work::Value(9)),
        outcome: WorkEnd::done("the value of deploy is sealed to its readers"),
    };
    assert_eq!(sent(), [Sent::Awaits(ended)]);
    assert_eq!(world.kept("deploy", ALICE).unwrap().value, 9);
    let both = [numbered(8), numbered(9)].concat();
    assert_eq!(deleting(&world, VAULT), both);
}

#[test]
fn what_a_vault_cannot_read_or_took_with_it_is_a_value_the_secret_lost() {
    let world = world();
    held(&world, "deploy", 8);
    let lost = Op::LostValues {
        values: numbered(8),
    };
    world.signed(&OTHER, lost.clone()).unwrap();
    assert!(world.standing("deploy").value.is_some());
    world.signed(&VAULT, lost).unwrap();
    assert_eq!(world.standing("deploy").value, None);
    assert_eq!(deleting(&world, VAULT), numbered(8));
    held(&world, "deploy", 10);
    let gone = || Op::Lost {
        node: VAULT.to_vec(),
        limit: 50,
    };
    world.send(STRANGER, gone()).unwrap();
    assert!(world.standing("deploy").value.is_some(), "halo places it");
    SLOTS.with_borrow_mut(BTreeMap::clear);
    world.send(STRANGER, gone()).unwrap();
    let standing = world.standing("deploy");
    assert_eq!((standing.value, standing.plain_on), (None, None));
    assert_eq!(deleting(&world, VAULT), []);
}

#[test]
fn an_upgrade_tells_each_owner_whose_value_a_vault_keeps_and_takes_every_ask_away() {
    let world = world();
    world.create(ALICE, "github").unwrap();
    held(&world, "deploy", 8);
    let run = world.run();
    let asks = store::Map::<(Vec<u8>, u64), AskRow>::new("a/");
    let asked_by = store::Map::<u64, Vec<u8>>::new("k/");
    let phone = vec![7; 32];
    for id in [3, 4] {
        let ask = AskRow {
            owner: ALICE,
            name: "deploy".into(),
            to: To::Device { recipient: [7; 32] },
            why: For::Deliver,
            key: phone.clone(),
            by: Some(BOB),
            state: AskState::WaitingOwner,
            at: 1,
            revision: 1,
        };
        asks.put(&run, &(phone.clone(), id), &ask);
        asked_by.put(&run, &id, &phone);
    }
    store::Set::<u64>::new("c/").insert(&run, &3);
    store::Item::<u64>::new("n").put(&run, &5);
    store::Map::<(u64, String), String>::new("u/").put(&run, &deploy(), &"why".to_owned());
    drop(run);
    world.chain.host(PROGRAM).take_emissions();
    walked(|| world.run(), crate::upgrade::MOVES);
    let sent = world.chain.host(PROGRAM).take_emissions();
    let to = |program: &str| {
        let sent = sent.iter().filter(move |sent| sent.target == program);
        sent.map(|sent| sent.payload.clone()).collect::<Vec<_>>()
    };
    let taken_back = approvals_trait::Op::Settle {
        key: "3".into(),
        settled: approvals_trait::Settled::TakenBack,
    };
    let sealed = Sealed::of::<approvals_trait::Op>(&taken_back);
    assert_eq!(to(APPROVALS), [sealed.bytes()]);
    let told = to(NOTICES).into_iter().flat_map(|payload| {
        let told = Called::opened::<notifications_trait::Op, _>(&payload);
        let Some(notifications_trait::Op::Report { reports }) = told else {
            panic!("{told:?}");
        };
        reports
    });
    let mut told: Vec<_> = told.flat_map(|report| report.relations).collect();
    told.dedup();
    let [told] = told.as_slice() else {
        panic!("{told:?}");
    };
    assert_eq!(told.recipient, ALICE);
    assert_eq!(told.reason, Reason::Defined(IN_VAULT.into()));
    let left = |prefix: &str| {
        let kept = world.read().scan(::program::Range::prefix(prefix));
        kept.len()
    };
    for table in crate::asks::TABLES {
        assert_eq!(left(table), 0, "{table}");
    }
}
