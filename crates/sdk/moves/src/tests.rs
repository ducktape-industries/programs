//! A program's moves over the mock host: one page a run, in order, each booked once, and work that
//! asks a role kept unstarted while a program that brings the role waits to land.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Env, Error, ExecCtx, MockHost};
use programs_contract::{Change, Entry, Pending, Query, Reply};
use store::{Kind, Map, Owned, PageResponse};

use super::{
    Move, MoveReached, after_landing, carry_on, clear, first_unfinished, founded, land,
    page_beside_owned_rows,
};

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

#[test]
fn work_that_asks_an_unfilled_role_is_one_run_booked_for_the_block_after() {
    let host = MockHost::default();
    let works = |env: &Env| {
        let mut worked = false;
        let work = |_: &ExecCtx| {
            worked = true;
            Ok(())
        };
        land(&host.exec(env.clone()), &["tree"], &Op::CarryOn, work).unwrap();
        worked
    };
    let unfilled = Env {
        height: 7,
        ..MockHost::env(PROGRAM)
    };
    assert!(!works(&unfilled));
    assert!(!works(&unfilled));
    assert_eq!(booked(&host), [8]);
    let filled = Env {
        roles: MockHost::roles_with("tree", "owner/tree"),
        ..unfilled.clone()
    };
    let nothing_books = Env {
        roles: abi::Roles::default(),
        ..unfilled
    };
    assert!(works(&filled));
    assert!(works(&nothing_books));
    assert!(booked(&host).is_empty());
}

fn comes(height: u64, program: &str, roles: &[&str]) -> Pending {
    let entry = Entry {
        program: program.into(),
        code: program::blob_id(abi::HashKind::Sha256, "program", program.as_bytes()).unwrap(),
        params: Vec::new(),
    };
    let roles: Vec<String> = roles.iter().map(|role| (*role).to_owned()).collect();
    let change = match roles.is_empty() {
        true => Change::Set(entry),
        false => Change::Publish { entry, roles },
    };
    Pending {
        height,
        change,
        by: None,
    }
}

fn lists(host: &MockHost, changes: Vec<Pending>) {
    let answer = move |env: Env, asked: &[u8]| {
        let Ok(Query::Scheduled { page }) = abi::decode(asked) else {
            panic!("only the changes still to land are asked for")
        };
        let at = page.after.map_or(0, |after| usize::from(after[0]));
        let next = (at + 1 < changes.len()).then(|| vec![at as u8 + 1]);
        Ok(abi::encode(&Reply::Scheduled(PageResponse {
            height: env.height,
            items: changes.get(at).cloned().into_iter().collect(),
            next,
        })))
    };
    let programs = MockHost::role(abi::role::PROGRAMS);
    host.borrow_mut()
        .siblings
        .insert(programs, Box::new(answer));
}

fn works_after_landing(host: &MockHost, env: Env) -> bool {
    let mut worked = false;
    let work = |_: &ExecCtx| {
        worked = true;
        Ok(())
    };
    after_landing(&host.exec(env), &["tree"], &Op::CarryOn, work).unwrap();
    worked
}

fn unfilled(height: u64) -> Env {
    Env {
        height,
        ..MockHost::env(PROGRAM)
    }
}

#[test]
fn work_stays_unstarted_while_a_due_change_that_brings_its_role_waits() {
    let host = MockHost::default();
    let tree = |height| comes(height, "owner/tree", &["leaf", "tree"]);
    let behind_another = vec![comes(7, "owner/tree", &[]), tree(8), comes(30, "a", &[])];
    lists(&host, vec![tree(7)]);
    assert!(!works_after_landing(&host, unfilled(8)));
    assert!(!works_after_landing(&host, unfilled(8)));
    assert_eq!(booked(&host), [9]);
    lists(&host, behind_another);
    assert!(!works_after_landing(&host, unfilled(9)));
    assert_eq!(booked(&host), [10]);
    let filled = Env {
        roles: MockHost::roles_with("tree", "owner/tree"),
        ..unfilled(10)
    };
    assert!(works_after_landing(&host, filled));
    assert!(booked(&host).is_empty());
}

#[test]
fn work_begins_without_its_role_once_no_due_change_brings_it() {
    let host = MockHost::default();
    assert!(works_after_landing(&host, unfilled(8)), "no roster answers");
    let others = vec![comes(7, "a", &["leaf"]), comes(9, "owner/tree", &["tree"])];
    for changes in [Vec::new(), others] {
        lists(&host, changes);
        assert!(works_after_landing(&host, unfilled(8)));
    }
    assert!(booked(&host).is_empty());
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
struct Note(u64);

impl Kind for Note {
    const KIND: &'static str = "ledger.note";
}

const NOTES: Map<u64, Owned<Note>> = Map::new("note/");

fn beside_a_note(page: super::Page) {
    let host = with_rows(1);
    let ctx = at(&host, 2);
    NOTES.put(&ctx, &1, &Note(1));
    let name = "notes";
    page_beside_owned_rows(&ctx, &Move { name, page }, None).unwrap();
}

#[test]
fn a_walk_over_the_programs_own_rows_passes_beside_a_row_someone_owns() {
    beside_a_note(|ctx, after| copy(ctx, after, &NEW));
}

#[test]
#[should_panic(expected = "notes writes or removes a row someone owns")]
fn a_walk_that_removes_a_row_someone_owns_fails_its_test() {
    beside_a_note(|ctx, _| Ok(clear(ctx, NOTES.prefix(), 10)));
}

#[test]
#[should_panic(expected = "notes writes or removes a row someone owns")]
fn a_walk_that_makes_a_row_its_programs_own_fails_its_test() {
    beside_a_note(|ctx, _| {
        NOTES.put(ctx, &2, &Note(2));
        Ok(None)
    });
}
