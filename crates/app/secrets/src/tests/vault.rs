//! What the vault of an earlier version left: no update lands while a computer still has a value or a
//! file, and one that lands lets go of every row and slot of a vault, and of every ask.
use ::program::Range;
use ::program::within::Sealed;
use awaits_role::{Op as Awaits, WorkEnd};
use moves::walked;
use store::{Item, Map, Set};

use super::*;
use crate::vault::{DELETING, HELD_BY, STORED, STORED_FOR, STORED_VALUE};

const AN_OLDER_BUILD: BlobId = BlobId::Sha256([1; 32]);
const VAULT: [u8; 32] = [5; 32];
/// Two computers that left, one listed before VAULT in every table and one after.
const GONE: [[u8; 32]; 2] = [[4; 32], [6; 32]];

fn deploy() -> (u64, String) {
    (ALICE, "deploy".to_owned())
}

/// Writes what an earlier version kept of a value on `node`, in a file there.
fn held(world: &World, node: [u8; 32]) {
    let run = world.run();
    HELD_BY.insert(&run, &(node.to_vec(), ALICE, "deploy".to_owned()));
    Map::<(u64, String), Vec<u8>>::new("h/").put(&run, &deploy(), &node.to_vec());
    Map::<(u64, String), u64>::new("l/").put(&run, &deploy(), &8);
    Set::<Vec<u8>>::new("v/").insert(&run, &node.to_vec());
}

/// Writes what an earlier version kept of value 9, sealed to `node`, which had not taken it.
fn awaited(world: &World, node: [u8; 32]) {
    let run = world.run();
    let kept = Stored {
        node: node.to_vec(),
        sealed: b"sealed to the vault".to_vec(),
    };
    STORED.put(&run, &deploy(), &kept);
    STORED_VALUE.put(&run, &deploy(), &9);
    STORED_FOR.insert(&run, &(node.to_vec(), ALICE, "deploy".to_owned()));
}

fn deleting(world: &World, node: [u8; 32]) {
    DELETING.insert(
        &world.run(),
        &(node.to_vec(), ALICE, "deploy".to_owned(), 7),
    );
}

fn placed(node: [u8; 32], id: u64) {
    SLOTS.with_borrow_mut(|slots| slots.insert(node.to_vec(), id));
}

fn rows(world: &World) -> Vec<(Vec<u8>, Vec<u8>)> {
    let every = world.read().scan(Range::new(Vec::new(), None));
    every.into_iter().map(|row| (row.key, row.value)).collect()
}

fn left_of_vaults(world: &World) -> usize {
    let tables = crate::vault::TABLES.iter().chain(&["p/"]);
    let rows = tables.map(|table| world.read().scan(Range::prefix(table)).len());
    rows.sum()
}

fn upgraded(world: &World) -> Result<(), Error> {
    world.chain.upgrade(PROGRAM, AN_OLDER_BUILD)
}

fn walks_end(world: &World) {
    for _ in crate::upgrade::MOVES {
        world.send(STRANGER, Op::CarryOn).unwrap();
    }
}

#[test]
fn no_update_lands_while_a_computer_has_a_value_or_a_file_and_one_does_once_it_is_gone() {
    let kinds: [fn(&World, [u8; 32]); 3] = [held, awaited, deleting];
    for has in kinds {
        let world = World::new();
        world.create(ALICE, "deploy").unwrap();
        for node in GONE {
            has(&world, node);
        }
        has(&world, VAULT);
        placed(VAULT, 5);
        let before = rows(&world);
        let refused = upgraded(&world).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        let computer = abi::hex(&VAULT);
        assert!(refused.message.contains(&computer), "{}", refused.message);
        assert!(refused.message.contains("id 5"), "{}", refused.message);
        assert_eq!(rows(&world), before);
        SLOTS.with_borrow_mut(BTreeMap::clear);
        upgraded(&world).unwrap();
        walks_end(&world);
        assert_eq!(left_of_vaults(&world), 0);
        assert_eq!(world.standing("deploy").value, None);
    }
}

#[test]
fn whoever_awaits_that_a_computer_that_left_takes_a_value_hears_that_it_did_not() {
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    awaited(&world, GONE[0]);
    sent();
    upgraded(&world).unwrap();
    walks_end(&world);
    let told = sent().into_iter();
    let told: Vec<Sent> = told
        .filter(|sent| matches!(sent, Sent::Awaits(_)))
        .collect();
    let why =
        "the value of deploy was not taken: the computer it was sealed to runs no vault any more";
    let ended = Awaits::End {
        work: abi::encode(&crate::ends::Work::Value(9)),
        outcome: WorkEnd::failed(why),
    };
    assert_eq!(told, [Sent::Awaits(ended)]);
}

#[test]
fn a_computer_with_nothing_left_gives_its_slot_back_and_word_that_it_did_changes_nothing() {
    let world = World::new();
    placed(VAULT, 5);
    placed(GONE[0], 6);
    upgraded(&world).unwrap();
    walks_end(&world);
    assert!(SLOTS.with_borrow(BTreeMap::is_empty));
    let before = rows(&world);
    #[allow(deprecated)]
    let lost = Op::Lost {
        node: VAULT.to_vec(),
        limit: 50,
    };
    let itself = Origin::Program(PROGRAM.into());
    world.chain.submit(itself, PROGRAM, &lost).unwrap();
    let halo = Origin::Program(halo_contract::PROGRAM.into());
    let less = placed_trait::takes_less(VAULT.to_vec());
    world.chain.submit_raw(halo, PROGRAM, less).unwrap();
    assert_eq!(rows(&world), before);
}

#[test]
fn an_upgrade_over_what_asks_and_vaults_kept_takes_every_row_of_them_away() {
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    held(&world, GONE[0]);
    awaited(&world, GONE[1]);
    deleting(&world, GONE[1]);
    let run = world.run();
    let asks = Map::<(Vec<u8>, u64), AskRow>::new("a/");
    let asked_by = Map::<u64, Vec<u8>>::new("k/");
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
    Set::<u64>::new("c/").insert(&run, &3);
    Item::<u64>::new("n").put(&run, &5);
    Map::<(u64, String), String>::new("u/").put(&run, &deploy(), &"why".to_owned());
    drop(run);
    world.chain.host(PROGRAM).take_emissions();
    walked(|| world.run(), crate::upgrade::MOVES);
    let sent = world.chain.host(PROGRAM).take_emissions();
    let to_approvals = sent.iter().filter(|sent| sent.target == APPROVALS);
    let to_approvals: Vec<_> = to_approvals.map(|sent| sent.payload.clone()).collect();
    let taken_back = approvals_trait::Op::Settle {
        key: "3".into(),
        settled: approvals_trait::Settled::TakenBack,
    };
    let sealed = Sealed::of::<approvals_trait::Op>(&taken_back);
    assert_eq!(to_approvals, [sealed.bytes()]);
    for table in crate::asks::TABLES {
        let left = world.read().scan(Range::prefix(table));
        assert_eq!(left.len(), 0, "{table}");
    }
    assert_eq!(left_of_vaults(&world), 0);
}
