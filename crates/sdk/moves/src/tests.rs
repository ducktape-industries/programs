//! A program's moves over the mock host: one page a run, in order, the next asked for in its turn, and
//! work that asks other programs kept unstarted while what it asks waits to land.
use abi::section::schema::interface;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::schema::{SECTION, Table, walking};
use program::{BlobId, Env, Error, ExecCtx, MockHost, code, section};
use programs_role::{Came, Change, Course, Entry, Open, Pending, Query, Reply, Which};
use store::{Item, Kind, Map, Owned, PageResponse, PageRows};

use super::again::{CLEARED_TO, from_the_start};
use super::{
    Move, MoveReached, after_landing, carry_on, clear, first_unfinished, founded, land, more,
    page_beside_owned_rows, row, take, upgraded,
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
    Move::new("new", |ctx, after| copy(ctx, after, &NEW)).refilling(&[NEW.table()]),
    Move::new("seen", |ctx, after| copy(ctx, after, &SEEN)).into(&[SEEN.table()]),
];

fn at(host: &MockHost, height: u64) -> ExecCtx {
    let mut env = MockHost::env(PROGRAM);
    env.height = height;
    env.time = height;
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

#[derive(Debug, PartialEq)]
enum Next {
    InTurn,
    At(u64),
}

fn booked(host: &MockHost) -> Vec<Next> {
    let sent = host.take_emissions().into_iter();
    let scheduled = sent.map(|message| {
        assert_eq!(message.target, MockHost::role(abi::role::SCHEDULER));
        assert!(!message.reply, "a refused booking has to fail the upgrade");
        let scheduler_role::Op::Book {
            when,
            target,
            payload,
            told: None,
        } = abi::decode(&message.payload).unwrap()
        else {
            panic!("a move only books its next run");
        };
        assert_eq!(
            (target.as_str(), payload),
            (PROGRAM, abi::encode(&Op::CarryOn))
        );
        match when {
            scheduler_role::When::Height(height) => Next::At(height),
            scheduler_role::When::InTurn => Next::InTurn,
            other => panic!("{other:?}"),
        }
    });
    scheduled.collect()
}

#[test]
fn each_run_moves_one_page_and_asks_for_the_next_until_every_move_is_done() {
    let host = with_rows(5);
    let mut runs = 1;
    carry_on(&at(&host, 2), MOVES, &Op::CarryOn).unwrap();
    while booked(&host) == [Next::InTurn] {
        carry_on(&at(&host, 2), MOVES, &Op::CarryOn).unwrap();
        runs += 1;
    }
    let ctx = at(&host, 2);
    let whole: Vec<_> = (0..5).map(|key| (key, key * 10)).collect();
    assert_eq!(NEW.all(&ctx).unwrap(), whole);
    assert_eq!(SEEN.all(&ctx).unwrap(), whole);
    assert_eq!(runs, 6);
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
fn a_walk_behind_the_rest_holds_up_none_listed_after_it_and_goes_on_from_its_place() {
    const LONG: Move = Move::new("new", |ctx, after| copy(ctx, after, &NEW)).behind_the_rest();
    let host = with_rows(5);
    carry_on(&at(&host, 2), &[LONG], &Op::CarryOn).unwrap();
    let both = &[
        LONG,
        Move::new("seen", |ctx, after| copy(ctx, after, &SEEN)),
    ];
    let ctx = at(&host, 2);
    let whole: Vec<_> = (0..5).map(|key| (key, key * 10)).collect();
    for _ in 0..3 {
        carry_on(&ctx, both, &Op::CarryOn).unwrap();
    }
    assert_eq!(SEEN.all(&ctx).unwrap(), whole);
    assert_eq!(NEW.all(&ctx).unwrap(), whole[..2], "kept at its place");
    for _ in 0..2 {
        carry_on(&ctx, both, &Op::CarryOn).unwrap();
    }
    assert_eq!(NEW.all(&ctx).unwrap(), whole);
}

#[test]
fn an_update_in_the_middle_of_a_walk_goes_on_from_its_place_and_moves_no_row_twice() {
    let host = with_rows(5);
    let earlier = code_naming(&host, &["seen"]);
    carry_on(&at(&host, 2), &MOVES[1..], &Op::CarryOn).unwrap();
    let ctx = at(&host, 3);
    assert_eq!(SEEN.all(&ctx).unwrap(), [(0, 0), (1, 10)]);
    SEEN.remove(&ctx, &0);
    upgraded(&ctx, MOVES, earlier).unwrap();
    let ctx = at(&host, walks_from(&host, 3));
    let whole: Vec<_> = (0..5).map(|key| (key, key * 10)).collect();
    assert_eq!(NEW.all(&ctx).unwrap(), whole, "a walk put ahead of it");
    assert_eq!(SEEN.all(&ctx).unwrap(), whole[1..]);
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
    const CLEARS: &[Move] = &[Move::new("old let go", |ctx, after| {
        Ok(clear(ctx, &[OLD.prefix()], after, 2))
    })
    .out_of(&[OLD.prefix()])];
    let host = with_rows(3);
    NEW.put(&at(&host, 1), &1, &1);
    carry_on(&at(&host, 2), CLEARS, &Op::CarryOn).unwrap();
    assert_eq!(booked(&host), [Next::InTurn]);
    carry_on(&at(&host, 3), CLEARS, &Op::CarryOn).unwrap();
    assert!(booked(&host).is_empty());
    let ctx = at(&host, 4);
    assert_eq!(OLD.all(&ctx).unwrap(), []);
    assert_eq!(NEW.all(&ctx).unwrap(), [(1, 1)]);
}

#[test]
fn a_page_that_clears_goes_on_after_the_last_row_removed_and_never_from_the_front() {
    const CLEARS: &[Move] = &[Move::new("old and new let go", |ctx, after| {
        Ok(clear(ctx, &[OLD.prefix(), NEW.prefix()], after, 2))
    })];
    let host = with_rows(5);
    NEW.put(&at(&host, 1), &1, &1);
    carry_on(&at(&host, 2), CLEARS, &Op::CarryOn).unwrap();
    let behind_the_walk = (0, 7);
    OLD.put(&at(&host, 2), &behind_the_walk.0, &behind_the_walk.1);
    let mut height = 3;
    while booked(&host) == [Next::InTurn] {
        carry_on(&at(&host, height), CLEARS, &Op::CarryOn).unwrap();
        height += 1;
    }
    let ctx = at(&host, height);
    assert_eq!(OLD.all(&ctx).unwrap(), [behind_the_walk]);
    assert_eq!(NEW.all(&ctx).unwrap(), []);
}

#[test]
fn a_page_runs_on_through_short_tables_and_keeps_to_one_row_where_a_table_is_one() {
    const ONE: Item<u64> = Item::new("one");
    const ONE_MORE: Item<u64> = Item::new("one-more");
    let host = with_rows(1);
    let ctx = at(&host, 2);
    ONE.put(&ctx, &1);
    ONE_MORE.put(&ctx, &2);
    NEW.put(&ctx, &1, &1);
    let tables = [OLD.prefix(), "one", NEW.prefix()];
    let page = take(&ctx, &tables, None, 2);
    let from: Vec<&str> = page.rows.iter().map(|(table, _)| *table).collect();
    assert_eq!(from, [OLD.prefix(), "one"]);
    assert!(clear(&ctx, &tables, page.next, 2).is_none());
    assert_eq!(NEW.all(&ctx).unwrap(), []);
    assert_eq!(ONE_MORE.get(&ctx).unwrap(), Some(2));
}

#[test]
fn a_walk_an_earlier_build_left_with_no_place_goes_on_from_the_front() {
    const CLEARS: &[Move] = &[Move::new("old let go", |ctx, after| {
        assert_eq!(row(after.clone()), None);
        Ok(clear(ctx, &[OLD.prefix()], after, 5))
    })];
    let host = with_rows(3);
    let no_place = MoveReached::Cursor(Vec::new());
    super::REACHED.put(&at(&host, 2), &"old let go".to_owned(), &no_place);
    carry_on(&at(&host, 2), CLEARS, &Op::CarryOn).unwrap();
    assert_eq!(OLD.all(&at(&host, 3)).unwrap(), []);
}

#[test]
fn a_page_that_answers_more_is_told_from_the_first_page() {
    const TWICE: &[Move] = &[Move::new("twice", |ctx, after| {
        let already_ran = after.is_some();
        NEW.put(ctx, &u64::from(already_ran), &7);
        Ok(more(!already_ran))
    })];
    let host = with_rows(0);
    carry_on(&at(&host, 2), TWICE, &Op::CarryOn).unwrap();
    assert_eq!(NEW.all(&at(&host, 3)).unwrap(), [(0, 7)]);
    carry_on(&at(&host, 3), TWICE, &Op::CarryOn).unwrap();
    assert_eq!(NEW.all(&at(&host, 4)).unwrap(), [(0, 7), (1, 7)]);
}

#[test]
fn a_walk_that_begins_again_clears_on_from_its_last_row_and_takes_what_was_written_behind_it() {
    let new = &MOVES[..1];
    let place = |ctx: &ExecCtx| CLEARED_TO.get(ctx, &"new".to_owned()).unwrap();
    let host = with_rows(1);
    let ctx = at(&host, 2);
    for key in 0..450 {
        NEW.put(&ctx, &key, &7);
    }
    from_the_start(&ctx, new);
    carry_on(&ctx, new, &Op::CarryOn).unwrap();
    assert_eq!(place(&ctx), Some(NEW.key(&199u64)));
    let behind_the_walk = 3;
    NEW.put(&at(&host, 3), &behind_the_walk, &7);
    carry_on(&at(&host, 3), new, &Op::CarryOn).unwrap();
    assert_eq!(place(&at(&host, 3)), Some(NEW.key(&399u64)));
    carry_on(&at(&host, 4), new, &Op::CarryOn).unwrap();
    let ctx = at(&host, 5);
    assert_eq!(NEW.all(&ctx).unwrap(), [(0, 0)]);
    assert_eq!(place(&ctx), None);
}

#[test]
fn a_place_the_code_in_between_could_not_keep_is_not_gone_on_from() {
    let new = &MOVES[..1];
    let host = with_rows(1);
    let clears_from_the_front = code_naming(&host, &["new"]);
    let ctx = at(&host, 2);
    for key in 0..250 {
        NEW.put(&ctx, &key, &7);
    }
    from_the_start(&ctx, new);
    CLEARED_TO.put(&ctx, &"new".to_owned(), &NEW.key(&99u64));
    upgraded(&ctx, new, clears_from_the_front).unwrap();
    carry_on(&ctx, new, &Op::CarryOn).unwrap();
    assert_eq!(NEW.all(&ctx).unwrap().len(), 50);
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
    assert_eq!(booked(&host), [Next::At(8)]);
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

fn comes(height: u64, program: &str, roles: &[&str]) -> Course {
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
    Course {
        height,
        change,
        by: None,
        asked: None,
        source: None,
        came: Came::Waits { after: Vec::new() },
    }
}

fn lists(host: &MockHost, they_land_as_one: bool, changes: Vec<Course>) {
    programs_answers(host, they_land_as_one, changes, Vec::new());
}

fn roster_answers(host: &MockHost, newest_first: Vec<Course>) {
    programs_answers(host, true, Vec::new(), newest_first);
}

fn programs_answers(
    host: &MockHost,
    they_land_as_one: bool,
    changes: Vec<Course>,
    newest_first: Vec<Course>,
) {
    fills_programs(host, move |_, query| {
        let Query::Changes { of, page } = query else {
            panic!("{query:?} is not asked of a program that knows what changes there are");
        };
        let page = match of {
            Which::Landed => PageRows {
                items: newest_first.iter().map(Open::of).collect(),
                next: None,
            },
            Which::Waiting => {
                let at = page.after.map_or(0, |after| usize::from(after[0]));
                PageRows {
                    items: changes.get(at).map(Open::of).into_iter().collect(),
                    next: (at + 1 < changes.len()).then(|| vec![at as u8 + 1]),
                }
            }
            Which::Unlanded => panic!("what did not land is no concern of a walk's"),
        };
        Ok(Reply::Changes {
            as_one: they_land_as_one,
            page,
        })
    });
}

/// A program in the role from before `Changes`, beside which each change lands by itself.
fn an_older_one_lists(host: &MockHost, changes: Vec<Course>) {
    fills_programs(host, move |height, query| match query {
        Query::Scheduled { .. } => Ok(Reply::Scheduled(PageResponse {
            height,
            items: changes.iter().map(as_it_waits).collect(),
            next: None,
        })),
        _ => Err(Error::new(code::INVALID_INPUT, "no such question")),
    });
}

fn as_it_waits(course: &Course) -> Pending {
    Pending {
        height: course.height,
        change: course.change.clone(),
        by: course.by,
    }
}

fn fills_programs(host: &MockHost, says: impl Fn(u64, Query) -> Result<Reply, Error> + 'static) {
    let answer = move |env: Env, asked: &[u8]| {
        let query = abi::decode(asked).unwrap();
        says(env.height, query).map(|reply| abi::encode(&reply))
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
    lists(&host, true, vec![tree(7)]);
    assert!(!works_after_landing(&host, unfilled(8)));
    assert!(!works_after_landing(&host, unfilled(8)));
    assert_eq!(booked(&host), [Next::At(9)]);
    lists(&host, true, behind_another);
    assert!(!works_after_landing(&host, unfilled(9)));
    assert_eq!(booked(&host), [Next::At(10)]);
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
        lists(&host, true, changes);
        assert!(works_after_landing(&host, unfilled(8)));
    }
    assert!(booked(&host).is_empty());
}

#[test]
fn where_each_change_lands_by_itself_work_waits_for_all_that_are_due() {
    let host = MockHost::default();
    let lands = |height| {
        let mut worked = false;
        let work = |_: &ExecCtx| {
            worked = true;
            Ok(())
        };
        land(&at(&host, height), &[], &Op::CarryOn, work).unwrap();
        worked
    };
    assert!(lands(7), "no roster answers");
    lists(&host, true, vec![comes(7, "a", &[])]);
    assert!(lands(7));
    assert!(works_after_landing(&host, unfilled(8)));
    lists(&host, false, vec![comes(7, "a", &[]), comes(30, "b", &[])]);
    assert!(lands(0), "nothing older runs beside a founding");
    assert!(booked(&host).is_empty());
    assert!(!lands(7));
    assert_eq!(booked(&host), [Next::At(8)]);
    assert!(!works_after_landing(&host, unfilled(8)));
    assert_eq!(booked(&host), [Next::At(9)]);
    lists(&host, false, vec![comes(30, "b", &[])]);
    assert!(works_after_landing(&host, unfilled(9)));
    assert!(booked(&host).is_empty());
}

#[test]
fn beside_an_older_programs_role_a_walk_rests_until_every_due_change_is_over() {
    let host = with_rows(1);
    let older = code_naming(&host, &[]);
    let new = &MOVES[..1];
    let is_walked = |ctx: &ExecCtx| first_unfinished(ctx, new).unwrap().is_none();
    an_older_one_lists(&host, vec![comes(7, "a", &[]), comes(30, "b", &[])]);
    let ctx = at(&host, 7);
    upgraded(&ctx, new, older).unwrap();
    land(&ctx, &[], &Op::CarryOn, |ctx| {
        carry_on(ctx, new, &Op::CarryOn)
    })
    .unwrap();
    assert!(!is_walked(&ctx));
    carry_on(&at(&host, 8), new, &Op::CarryOn).unwrap();
    assert!(!is_walked(&at(&host, 8)));
    assert_eq!(booked(&host), [Next::At(8), Next::At(9)]);
    an_older_one_lists(&host, vec![comes(30, "b", &[])]);
    carry_on(&at(&host, 9), new, &Op::CarryOn).unwrap();
    assert!(is_walked(&at(&host, 9)));
    assert!(booked(&host).is_empty());
}

#[test]
fn a_walk_that_is_part_of_landing_moves_beside_older_code_and_never_again() {
    const SINCE: Item<u64> = Item::new("since");
    const WITH_ONE: &[Move] = &[
        Move::new("new", |ctx, after| copy(ctx, after, &NEW)),
        Move::new("since", |ctx, _| {
            SINCE.put(ctx, &ctx.env().height);
            Ok(None)
        })
        .into(&[SINCE.table()])
        .part_of_landing(),
    ];
    let host = with_rows(1);
    let older = code(&host, OLDER);
    lists(&host, false, Vec::new());
    let ctx = at(&host, 7);
    upgraded(&ctx, WITH_ONE, older).unwrap();
    land(&ctx, &[], &Op::CarryOn, |ctx| {
        carry_on(ctx, WITH_ONE, &Op::CarryOn)
    })
    .unwrap();
    assert_eq!(SINCE.get(&ctx).unwrap(), Some(7));
    assert!(NEW.all(&ctx).unwrap().is_empty());
    let round = [
        (8, vec![comes(7, "a", &[])], Some("new")),
        (9, Vec::new(), None),
    ];
    for (height, still_waits, unfinished) in round {
        programs_answers(&host, false, still_waits, vec![landed(7, older)]);
        let ctx = at(&host, height);
        carry_on(&ctx, WITH_ONE, &Op::CarryOn).unwrap();
        let first = first_unfinished(&ctx, WITH_ONE).unwrap();
        assert_eq!(first.map(|(each, _)| each.name), unfinished);
        assert_eq!(SINCE.get(&ctx).unwrap(), Some(7));
    }
}

#[test]
fn a_walk_rests_while_a_due_change_waits_to_land() {
    let host = with_rows(1);
    let new = &MOVES[..1];
    let walks = |height| {
        let ctx = at(&host, height);
        carry_on(&ctx, new, &Op::CarryOn).unwrap();
        first_unfinished(&ctx, new).unwrap().is_none()
    };
    lists(&host, true, vec![comes(7, "a", &[]), comes(30, "b", &[])]);
    assert!(!walks(8));
    assert!(!walks(8));
    assert_eq!(booked(&host), [Next::At(9)]);
    lists(&host, true, vec![comes(30, "b", &[])]);
    assert!(walks(9));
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
    page_beside_owned_rows(&ctx, &Move::new("notes", page), None).unwrap();
}

#[test]
fn a_walk_over_the_programs_own_rows_passes_beside_a_row_someone_owns() {
    beside_a_note(|ctx, after| copy(ctx, after, &NEW));
}

#[test]
#[should_panic(expected = "notes writes or removes a row someone owns")]
fn a_walk_that_removes_a_row_someone_owns_fails_its_test() {
    beside_a_note(|ctx, after| Ok(clear(ctx, &[NOTES.prefix()], after, 10)));
}

#[test]
#[should_panic(expected = "notes writes or removes a row someone owns")]
fn a_walk_that_makes_a_row_its_programs_own_fails_its_test() {
    beside_a_note(|ctx, _| {
        NOTES.put(ctx, &2, &Note(2));
        Ok(None)
    });
}

fn code(host: &MockHost, tables: &[Table]) -> BlobId {
    put(host, interface::<(), (), ()>(PROGRAM, &[], tables))
}

fn code_naming(host: &MockHost, walks: &[&str]) -> BlobId {
    let tables = &[OLD.table(), super::REACHED.table()];
    let schema = interface::<(), (), ()>(PROGRAM, &[], tables);
    put(host, walking(schema, PROGRAM, walks))
}

fn put(host: &MockHost, schema: borsh::schema::BorshSchemaContainer) -> BlobId {
    let name = SECTION.as_bytes();
    let body = [&[name.len() as u8], name, &abi::encode(&schema)].concat();
    let mut size = Vec::new();
    let mut left = body.len();
    while left > 0x7f {
        size.push(left as u8 | 0x80);
        left >>= 7;
    }
    size.push(left as u8);
    let module = [section::MODULE, &[section::CUSTOM], &size, &body].concat();
    let ctx = at(host, 1);
    ctx.blob_put(abi::HashKind::Sha256, "program", module)
        .unwrap()
}

fn walks_from(host: &MockHost, mut height: u64) -> u64 {
    loop {
        let ctx = at(host, height);
        if first_unfinished(&ctx, MOVES).unwrap().is_none() {
            return height;
        }
        carry_on(&ctx, MOVES, &Op::CarryOn).unwrap();
        height += 1;
    }
}

fn older_code_changes_the_rows(host: &MockHost) {
    let ctx = at(host, 20);
    OLD.remove(&ctx, &0);
    OLD.put(&ctx, &8, &80);
}

const OLDER: &[Table] = &[OLD.table()];
const NEWER: &[Table] = &[
    OLD.table(),
    NEW.table(),
    SEEN.table(),
    super::REACHED.table(),
];

#[test]
fn what_older_code_wrote_after_the_walks_ended_is_walked_once_this_code_is_back() {
    let host = with_rows(3);
    let older = code(&host, OLDER);
    upgraded(&at(&host, 2), MOVES, older).unwrap();
    walks_from(&host, 2);
    older_code_changes_the_rows(&host);
    upgraded(&at(&host, 21), MOVES, older).unwrap();
    let height = walks_from(&host, 21);
    let ctx = at(&host, height);
    assert_eq!(NEW.all(&ctx).unwrap(), [(1, 10), (2, 20), (8, 80)]);
    assert_eq!(SEEN.all(&ctx).unwrap(), [(0, 0), (1, 10), (2, 20), (8, 80)]);
}

#[test]
fn an_upgrade_from_code_that_keeps_what_a_walk_fills_walks_nothing_again() {
    let host = with_rows(3);
    let newer = code(&host, NEWER);
    walks_from(&host, 2);
    upgraded(&at(&host, 9), MOVES, newer).unwrap();
    assert!(first_unfinished(&at(&host, 9), MOVES).unwrap().is_none());
}

#[test]
fn only_the_walk_whose_table_the_code_before_did_not_keep_begins_again() {
    let host = with_rows(3);
    let between = code(&host, &[OLD.table(), NEW.table(), super::REACHED.table()]);
    walks_from(&host, 2);
    upgraded(&at(&host, 9), MOVES, between).unwrap();
    let ctx = at(&host, 9);
    let (again, _) = first_unfinished(&ctx, MOVES).unwrap().unwrap();
    assert_eq!(again.name, "seen");
}

#[test]
fn a_table_let_go_is_let_go_again_after_code_that_keeps_it() {
    const LETS_GO: &[Move] = &[Move::new("old let go", |ctx, after| {
        Ok(clear(ctx, &[OLD.prefix()], after, 9))
    })
    .out_of(&[OLD.prefix()])];
    let host = with_rows(1);
    let keeps_it = code(&host, &[OLD.table(), super::REACHED.table()]);
    carry_on(&at(&host, 2), LETS_GO, &Op::CarryOn).unwrap();
    OLD.put(&at(&host, 3), &5, &50);
    upgraded(&at(&host, 4), LETS_GO, keeps_it).unwrap();
    carry_on(&at(&host, 4), LETS_GO, &Op::CarryOn).unwrap();
    assert_eq!(OLD.all(&at(&host, 5)).unwrap(), []);
}

const WHOLE: Item<bool> = Item::new("whole");
const MARKED: &[Move] = &[
    Move::new("new", |ctx, after| copy(ctx, after, &NEW)),
    Move::new("seen", |ctx, after| {
        let next = copy(ctx, after, &SEEN)?;
        WHOLE.put(ctx, &next.is_none());
        Ok(next)
    })
    .whole_at(WHOLE.table(), |ctx| WHOLE.put(ctx, &true))
    .refilling(&[SEEN.table()]),
];

fn begins_again(host: &MockHost, before: BlobId) -> Vec<&'static str> {
    let ctx = at(host, 9);
    let ended = (MARKED.iter()).map(|each| (each.name.to_owned(), MoveReached::End));
    for (walk, end) in ended {
        super::REACHED.put(&ctx, &walk, &end);
    }
    WHOLE.put(&ctx, &true);
    upgraded(&ctx, MARKED, before).unwrap();
    let names = MARKED.iter().map(|each| each.name);
    names
        .filter(|name| !super::REACHED.has(&ctx, &(*name).to_owned()))
        .collect()
}

#[test]
fn code_that_names_its_walks_is_asked_by_name_and_any_other_by_its_tables() {
    let host = with_rows(1);
    let names_both = code_naming(&host, &super::names::<2>(MARKED));
    assert!(begins_again(&host, names_both).is_empty());
    let names_one = code_naming(&host, &["seen"]);
    assert_eq!(begins_again(&host, names_one), ["new"]);
    let keeps_all = [
        OLD.table(),
        SEEN.table(),
        WHOLE.table(),
        super::REACHED.table(),
    ];
    let names_none = code(&host, &keeps_all);
    assert_eq!(begins_again(&host, names_none), ["new"]);
    let keeps_no_mark = code(&host, &[SEEN.table(), super::REACHED.table()]);
    assert_eq!(begins_again(&host, keeps_no_mark), ["new", "seen"]);
}

#[test]
fn what_says_an_index_is_whole_goes_as_the_code_lands_and_not_at_its_walks_turn() {
    let host = with_rows(3);
    WHOLE.put(&at(&host, 2), &true);
    begins_again(&host, code_naming(&host, &[]));
    let ctx = at(&host, 9);
    assert_eq!(WHOLE.get(&ctx).unwrap(), None);
    let (first, _) = first_unfinished(&ctx, MARKED).unwrap().unwrap();
    assert_eq!(first.name, "new", "another walk's turn");
}

#[test]
fn a_founding_writes_what_says_an_index_is_whole_as_its_walks_end_does() {
    let host = with_rows(0);
    let ctx = at(&host, 2);
    founded(&ctx, MARKED);
    assert_eq!(WHOLE.get(&ctx).unwrap(), Some(true));
}

#[test]
fn a_walk_that_ended_at_a_founding_that_wrote_no_mark_begins_again() {
    let host = with_rows(1);
    let ctx = at(&host, 9);
    for each in MARKED {
        super::REACHED.put(&ctx, &each.name.to_owned(), &MoveReached::End);
    }
    let names_both = code_naming(&host, &super::names::<2>(MARKED));
    upgraded(&ctx, MARKED, names_both).unwrap();
    let (first, _) = first_unfinished(&ctx, MARKED).unwrap().unwrap();
    assert_eq!(first.name, "seen");
}

#[test]
fn an_upgrade_named_from_the_code_that_runs_asks_what_ran_before_it() {
    let host = with_rows(3);
    let (older, newer) = (code(&host, OLDER), code(&host, NEWER));
    walks_from(&host, 2);
    older_code_changes_the_rows(&host);
    roster_answers(&host, vec![landed(20, older), landed(10, newer)]);
    let ctx = at(&host, 30);
    upgraded(&ctx, MOVES, newer).unwrap();
    carry_on(&ctx, MOVES, &Op::CarryOn).unwrap();
    let height = walks_from(&host, 31);
    assert_eq!(
        NEW.all(&at(&host, height)).unwrap(),
        [(1, 10), (2, 20), (8, 80)]
    );
}

fn landed(time: u64, before: BlobId) -> Course {
    let entry = Entry {
        program: PROGRAM.into(),
        code: before,
        params: Vec::new(),
    };
    Course {
        height: time,
        change: Change::Set(entry),
        by: None,
        asked: None,
        source: None,
        came: Came::Landed {
            time,
            before: Some(before),
        },
    }
}

#[test]
fn a_network_that_calls_no_upgrade_learns_of_the_older_code_from_what_landed() {
    let host = with_rows(3);
    let (older, newer) = (code(&host, OLDER), code(&host, NEWER));
    roster_answers(&host, vec![landed(10, older)]);
    walks_from(&host, 2);
    older_code_changes_the_rows(&host);
    let back_and_here = vec![landed(30, older), landed(20, newer), landed(10, older)];
    roster_answers(&host, back_and_here);
    carry_on(&at(&host, 31), MOVES, &Op::CarryOn).unwrap();
    let height = walks_from(&host, 32);
    let ctx = at(&host, height);
    assert_eq!(NEW.all(&ctx).unwrap(), [(1, 10), (2, 20), (8, 80)]);
    carry_on(&ctx, MOVES, &Op::CarryOn).unwrap();
    assert!(first_unfinished(&ctx, MOVES).unwrap().is_none());
}

#[test]
fn a_program_outside_this_repository_keeps_its_own_list_of_walks() {
    let host = with_rows(2);
    let run = || at(&host, 2);
    super::walked_with(run, MOVES, "ledger: new\nledger: seen\n");
    assert_eq!(NEW.all(&run()).unwrap(), [(0, 0), (1, 10)]);
}

#[test]
#[should_panic(expected = "ledger's moves are not the walks")]
fn a_walk_missing_from_the_programs_own_list_stops_the_test() {
    let host = with_rows(2);
    super::walked_with(|| at(&host, 2), MOVES, "ledger: seen\n");
}

#[test]
#[should_panic(expected = "walking again over rows already walked leaves \"count")]
fn a_walk_that_counts_twice_fails_its_test() {
    const COUNT: Item<u64> = Item::new("count");
    const COUNTS: &[Move] = &[Move::new("rows counted", |ctx, _| {
        COUNT.update(ctx, |count| *count += OLD.all(ctx).unwrap().len() as u64)?;
        Ok(None)
    })];
    let host = with_rows(2);
    super::walked_unlisted(|| at(&host, 2), COUNTS);
}

#[test]
fn each_older_code_that_ran_since_is_asked_and_not_the_last_alone() {
    let host = with_rows(3);
    let (older, newer) = (code(&host, OLDER), code(&host, NEWER));
    roster_answers(&host, vec![landed(10, older)]);
    walks_from(&host, 2);
    let through_two = vec![landed(30, newer), landed(25, older), landed(20, newer)];
    roster_answers(&host, through_two);
    older_code_changes_the_rows(&host);
    upgraded(&at(&host, 31), MOVES, newer).unwrap();
    let height = walks_from(&host, 31);
    assert_eq!(
        NEW.all(&at(&host, height)).unwrap(),
        [(1, 10), (2, 20), (8, 80)]
    );
}
