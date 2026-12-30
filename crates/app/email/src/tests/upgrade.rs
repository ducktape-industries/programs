//! What an upgrade makes of the rows earlier builds kept.
use ::program::{BlobId, ExecCtx, Program, Upgrade};
use store::Set;

use super::hosted::*;
use crate::state::{LISTED, THREADS, UNSEEN};
use crate::*;

const BEFORE: [&str; 3] = ["l/", "n/", "f/"];

fn kept_before(rows: &ExecCtx) -> usize {
    let scan = |prefix: &str| rows.scan(::program::Range::prefix(prefix)).len();
    BEFORE.into_iter().map(scan).sum()
}

/// The rows of every thread that has a notice as earlier builds kept them.
fn as_before(rows: &ExecCtx, noted: impl Iterator<Item = ThreadId>) {
    for (at, _) in LISTED.all(rows).unwrap() {
        LISTED.remove(rows, &at);
    }
    for unseen in UNSEEN.all(rows).unwrap() {
        UNSEEN.remove(rows, &unseen);
    }
    let before: Set<(MailboxId, ThreadId)> = Set::new("n/");
    for thread in noted {
        before.insert(rows, &(1, thread));
    }
}

fn walks(world: &mut World) {
    world.upgraded();
    (0..12).for_each(|_| world.blocks(1));
}

#[test]
fn every_thread_is_listed_under_its_ending_and_counted_for_whoever_has_it_to_see() {
    let mut world = World::ending();
    for id in 1..=60 {
        let address = format!("shop-{}+orders@example.org", id % 3);
        world.comes_to(&address, id).unwrap();
    }
    world.send(EDDY, Op::Seen { thread: 7, mail: 7 }).unwrap();
    world
        .send(
            ORTHORY,
            Op::Archive {
                thread: 8,
                archived: true,
            },
        )
        .unwrap();
    let rows = world.rows();
    as_before(&rows, (1..=60).filter(|id| *id != 8));
    for before in ["l/", "f/"] {
        rows.set(format!("{before}a row").into_bytes(), vec![1]);
    }
    let told = [EDDY, ORTHORY].map(|reader| world.noticed(reader));
    walks(&mut world);
    let listed = world.threads(EDDY, false);
    let listed: Vec<ThreadId> = listed.iter().map(|thread| thread.id).collect();
    let inbox: Vec<ThreadId> = (1..=60).rev().filter(|id| *id != 8).collect();
    assert_eq!(listed, inbox[..50]);
    assert_eq!(world.unread(EDDY, &[1]), [58]);
    assert_eq!(world.unread(ORTHORY, &[1]), [59]);
    let rows = world.rows();
    assert_eq!(kept_before(&rows), 0);
    let still = [EDDY, ORTHORY].map(|reader| world.noticed(reader));
    assert_eq!(still, told);
}

#[test]
fn an_address_closed_while_threads_are_listed_anew_keeps_none_of_them() {
    let mut world = World::keyed();
    for id in 1..=60 {
        world.comes(id, Place::default()).unwrap();
    }
    world.upgraded();
    world.send(EDDY, Op::Close { mailbox: 1 }).unwrap();
    (0..16).for_each(|_| world.blocks(1));
    let rows = world.rows();
    assert_eq!(THREADS.all(&rows).unwrap(), []);
    assert_eq!(LISTED.all(&rows).unwrap(), []);
    assert_eq!(UNSEEN.all(&rows).unwrap(), []);
}

#[test]
fn whoever_leaves_before_a_thread_is_counted_anew_is_told_of_it_no_longer() {
    let mut world = World::keyed();
    for id in 1..=40 {
        world.comes(id, Place::default()).unwrap();
    }
    as_before(&world.rows(), 1..=40);
    world.upgraded();
    let alone = Op::SetReaders {
        mailbox: 1,
        readers: vec![EDDY],
    };
    world.send(EDDY, alone).unwrap();
    (0..12).for_each(|_| world.blocks(1));
    assert_eq!(world.noticed(ORTHORY), [""; 0]);
    assert_eq!(world.noticed(EDDY).len(), 40);
}

#[test]
fn email_landing_in_the_block_that_fills_encryption_tells_it_of_its_addresses_from_the_block_after()
{
    let mut world = World::opened();
    world.knows_no_mailbox();
    world.told_of_keys();
    let landing = world.rows();
    let role = encryption_contract::ROLE;
    assert!(landing.env().roles.get(role).is_none());
    Email::upgraded(Upgrade::new(landing, BlobId::Sha256([0; 32]))).unwrap();
    assert_eq!(world.told_of_keys(), []);
    world.send(EDDY, Op::CarryOn).unwrap();
    (0..4).for_each(|_| world.blocks(1));
    let opened = encryption_contract::Op::Create {
        kind: MAILBOX.to_owned(),
        id: "1".to_owned(),
        openers: vec![ORTHORY, EDDY],
    };
    assert_eq!(world.told_of_keys(), [opened]);
}
