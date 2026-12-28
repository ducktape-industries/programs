//! What a run remembers of the row it read last holds only as long as the row's bytes stand.
use ::program::MockHost;

use super::*;
use crate::state::{LAST_TURNS, REPLIES};

#[test]
fn a_row_changed_behind_a_runs_back_is_read_as_it_stands() {
    let host = MockHost::default();
    let ctx = host.exec(MockHost::env("harness"));
    LAST_TURNS.put(&ctx, &1, &7);
    let own = STORED.get(&ctx, &1).unwrap().unwrap();
    assert_eq!(LAST_TURNS.get(&ctx, &1).unwrap(), Some(7));

    let another_runs = Stored {
        last_turn: Some(8),
        ..own.clone()
    };
    STORED.put(&ctx, &1, &another_runs);
    assert_eq!(LAST_TURNS.get(&ctx, &1).unwrap(), Some(8));
    REPLIES.put(&ctx, &1, &3);
    assert_eq!(LAST_TURNS.get(&ctx, &1).unwrap(), Some(8));

    STORED.put(&ctx, &1, &own);
    assert_eq!(REPLIES.get(&ctx, &1).unwrap(), None, "its write was undone");
    REPLIES.put(&ctx, &1, &4);
    let both = Stored {
        replies: Some(4),
        ..own
    };
    assert_eq!(STORED.get(&ctx, &1).unwrap(), Some(both));

    STORED.remove(&ctx, &1);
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
