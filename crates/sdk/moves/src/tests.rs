//! A program's moves over the mock host: one page a run, in order, each booked once.
use borsh::BorshSerialize;
use program::{Error, ExecCtx, MockHost};
use store::Map;

use super::{Move, MoveReached, carry_on, clear, first_unfinished, founded};

const PROGRAM: &str = "owner/ledger";
const OLD: Map<u64, u64> = Map::new("old/");
const NEW: Map<u64, u64> = Map::new("new/");
const SEEN: Map<u64, u64> = Map::new("seen/");

#[derive(BorshSerialize)]
enum Op {
    CarryOn,
}

fn copy(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    to: &Map<u64, u64>,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = OLD.batch(ctx, after.as_deref(), 2)?;
    for (key, value) in &batch.rows {
        to.put(ctx, key, value);
    }
    Ok(batch.next)
}

const MOVES: &[Move] = &[
    Move {
        name: "new",
        page: |ctx, after| copy(ctx, after, &NEW),
    },
    Move {
        name: "seen",
        page: |ctx, after| copy(ctx, after, &SEEN),
    },
];

fn at(host: &MockHost, height: u64) -> ExecCtx {
    let mut env = MockHost::env(PROGRAM);
    env.height = height;
    host.exec(env)
}

fn with_rows(rows: u64) -> MockHost {
    let host = MockHost::default();
    let ctx = at(&host, 1);
    for key in 0..rows {
        OLD.put(&ctx, &key, &(key * 10));
    }
    host
}

fn booked(host: &MockHost) -> Vec<u64> {
    let sent = host.take_emissions().into_iter();
    let scheduled = sent.map(|message| {
        assert_eq!(message.target, MockHost::role(abi::role::SCHEDULER));
        assert!(!message.reply, "a refused booking has to fail the upgrade");
        match abi::decode(&message.payload).unwrap() {
            scheduler_contract::Op::Schedule {
                height,
                target,
                payload,
            } => {
                assert_eq!(target, PROGRAM);
                assert_eq!(payload, abi::encode(&Op::CarryOn));
                height
            }
            other => panic!("{other:?}"),
        }
    });
    scheduled.collect()
}

#[test]
fn each_run_moves_one_page_and_books_the_next_until_every_move_is_done() {
    let host = with_rows(5);
    let mut height = 2;
    loop {
        carry_on(&at(&host, height), MOVES, &Op::CarryOn).unwrap();
        match booked(&host).as_slice() {
            [] => break,
            [next] => {
                assert_eq!(*next, height + 1);
                height = *next;
            }
            more => panic!("{more:?} booked at {height}"),
        }
    }
    let ctx = at(&host, height);
    let whole: Vec<_> = (0..5).map(|key| (key, key * 10)).collect();
    assert_eq!(NEW.all(&ctx).unwrap(), whole);
    assert_eq!(SEEN.all(&ctx).unwrap(), whole);
    assert_eq!(height, 7);
}

#[test]
fn an_upgrade_while_a_run_is_booked_books_no_second_one() {
    let host = with_rows(5);
    carry_on(&at(&host, 2), MOVES, &Op::CarryOn).unwrap();
    carry_on(&at(&host, 2), MOVES, &Op::CarryOn).unwrap();
    assert_eq!(booked(&host), [3]);
}

#[test]
fn a_move_a_later_build_adds_is_the_only_one_it_runs() {
    let host = with_rows(1);
    carry_on(&at(&host, 2), &MOVES[..1], &Op::CarryOn).unwrap();
    assert!(booked(&host).is_empty());
    let ctx = at(&host, 9);
    NEW.remove(&ctx, &0);
    carry_on(&ctx, MOVES, &Op::CarryOn).unwrap();
    assert_eq!(NEW.all(&ctx).unwrap(), []);
    assert_eq!(SEEN.all(&ctx).unwrap(), [(0, 0)]);
}

#[test]
fn a_network_founded_with_the_build_moves_nothing() {
    let host = with_rows(3);
    let ctx = at(&host, 2);
    founded(&ctx, MOVES);
    assert!(first_unfinished(&ctx, MOVES).unwrap().is_none());
    carry_on(&ctx, MOVES, &Op::CarryOn).unwrap();
    assert_eq!(NEW.all(&ctx).unwrap(), []);
    let end = super::REACHED.get(&ctx, &"new".to_owned()).unwrap();
    assert_eq!(end, Some(MoveReached::End));
}

#[test]
fn a_cleared_table_goes_a_page_a_run_and_leaves_its_neighbours() {
    const CLEARS: &[Move] = &[Move {
        name: "old let go",
        page: |ctx, _| Ok(clear(ctx, "old/", 2)),
    }];
    let host = with_rows(3);
    NEW.put(&at(&host, 1), &1, &1);
    carry_on(&at(&host, 2), CLEARS, &Op::CarryOn).unwrap();
    assert_eq!(booked(&host), [3]);
    carry_on(&at(&host, 3), CLEARS, &Op::CarryOn).unwrap();
    assert!(booked(&host).is_empty());
    let ctx = at(&host, 4);
    assert_eq!(OLD.all(&ctx).unwrap(), []);
    assert_eq!(NEW.all(&ctx).unwrap(), [(1, 1)]);
}

#[test]
fn a_network_without_a_scheduler_moves_a_page_an_upgrade_and_keeps_its_place() {
    let host = with_rows(3);
    let mut alone = MockHost::env(PROGRAM);
    alone.roles = abi::Roles::default();
    let run = |env: &program::Env| carry_on(&host.exec(env.clone()), MOVES, &Op::CarryOn);
    run(&alone).unwrap();
    assert!(booked(&host).is_empty());
    assert_eq!(NEW.all(&at(&host, 1)).unwrap().len(), 2);
    for _ in 0..3 {
        run(&alone).unwrap();
    }
    assert_eq!(SEEN.all(&at(&host, 1)).unwrap().len(), 3);
}
