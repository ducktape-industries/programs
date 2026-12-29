//! What a run remembers of the row it read last holds only as long as the row's bytes stand, and each
//! row of a conversation is written only as what it holds moves.
use ::program::MockHost;

use super::*;
use crate::ToolKind;
use crate::state::{LAST_TURNS, REPLIES};

#[test]
fn a_row_changed_behind_a_runs_back_is_read_as_it_stands() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    LAST_TURNS.put(&ctx, &1, &7);
    let own = NOW.get(&ctx, &1).unwrap().unwrap();
    assert_eq!(LAST_TURNS.get(&ctx, &1).unwrap(), Some(7));

    let another_runs = Now {
        last_turn: Some(8),
        ..own.clone()
    };
    NOW.put(&ctx, &1, &another_runs);
    assert_eq!(LAST_TURNS.get(&ctx, &1).unwrap(), Some(8));
    REPLIES.put(&ctx, &1, &3);
    assert_eq!(LAST_TURNS.get(&ctx, &1).unwrap(), Some(8));

    NOW.put(&ctx, &1, &own);
    assert_eq!(REPLIES.get(&ctx, &1).unwrap(), None, "its write was undone");
    REPLIES.put(&ctx, &1, &4);
    let both = Now {
        replies: Some(4),
        ..own
    };
    assert_eq!(NOW.get(&ctx, &1).unwrap(), Some(both));

    NOW.remove(&ctx, &1);
    assert_eq!(LAST_TURNS.get(&ctx, &1).unwrap(), None);
}

#[test]
fn two_conversations_read_in_turn_are_each_their_own() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    for id in [1, 2] {
        LAST_TURNS.put(&ctx, &id, &id);
    }
    for id in [1, 2, 1, 2] {
        assert_eq!(LAST_TURNS.get(&ctx, &id).unwrap(), Some(id));
    }
}

#[test]
fn a_change_reads_the_row_once_and_one_that_changes_nothing_writes_nothing() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    REPLIES.put(&ctx, &1, &3);
    let work_of = |replies: u64| {
        host.borrow_mut().work = Default::default();
        REPLIES.put(&ctx, &1, &replies);
        let work = host.borrow().work;
        (work.gets, work.sets)
    };
    assert_eq!(work_of(4), (1, 1));
    assert_eq!(work_of(4), (1, 0));
}

fn opened(id: u64) -> ThreadRow {
    ThreadRow {
        id,
        agent: 9,
        manager: 17,
        place: "chat/general".into(),
        title: format!("conversation {id}"),
        opened: 1,
        closed: false,
        frames: 0,
        last_input: 0,
        seen: 0,
        last_stop: None,
        asking: Asking::Idle,
        open_calls: 0,
        held: 0,
        sealed: 0,
        base: 1,
        tail_from: 1,
        summary: None,
        context: Context::Measured(0),
        compact_before: None,
        last_height: 0,
        last_time: 7,
    }
}

#[test]
fn a_step_writes_one_row_and_a_close_the_one_that_no_step_moves() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    let begun = opened(1);
    Threads.put(&ctx, &1, &begun);
    assert_eq!(Threads.get(&ctx, &1).unwrap(), Some(begun.clone()));
    let written_by = |row: &ThreadRow| {
        host.borrow_mut().work = Default::default();
        Threads.put(&ctx, &1, row);
        assert_eq!(Threads.get(&ctx, &1).unwrap().as_ref(), Some(row));
        host.borrow().work.sets
    };
    let lasting_row = || ctx.get(LASTING.key(&1_u64));
    let opened_as = lasting_row();
    let stepped = ThreadRow { frames: 1, ..begun };
    assert_eq!(written_by(&stepped), 1);
    assert_eq!(lasting_row(), opened_as);
    assert_eq!(written_by(&stepped), 0, "nothing moved");
    let closed = ThreadRow {
        closed: true,
        ..stepped
    };
    assert_eq!(written_by(&closed), 1);
    assert_ne!(lasting_row(), opened_as);
}

#[test]
fn a_turn_is_written_as_it_calls_and_let_go_once() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    Threads.put(&ctx, &1, &opened(1));
    let called = Turn {
        tools: 1,
        latest: Does {
            words: "builds".into(),
            kind: Some(ToolKind::Runs),
            icon: None,
        },
    };
    set_turn(&ctx, 1, &called).unwrap();
    assert_eq!(turn(&ctx, 1).unwrap(), Some(called));
    let deletes_of_clearing = || {
        host.borrow_mut().work = Default::default();
        clear_turn(&ctx, 1).unwrap();
        host.borrow().work.deletes
    };
    assert_eq!(deletes_of_clearing(), 1);
    assert_eq!(turn(&ctx, 1).unwrap(), None);
    assert_eq!(deletes_of_clearing(), 0, "there is none to let go of");
}
