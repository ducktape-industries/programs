//! The canvas program natively over `program::MockHost`, as the host runs it.
use ::program::{MockHost, Program, code};

use crate::{Canvas, Entry, Op, PROGRAM, Query, Reply};

fn push(host: &MockHost, room: &str, diff: &str) -> u64 {
    let op = Op::Push {
        room: room.into(),
        diff: diff.into(),
    };
    host.attempt(|| Canvas::execute(&host.exec(MockHost::env(PROGRAM)), op))
        .unwrap();
    borsh::from_slice(&host.take_output()).unwrap()
}

fn ask(host: &MockHost, query: Query) -> Reply {
    Canvas::query(&host.query(MockHost::env(PROGRAM)), query).unwrap()
}

fn since(host: &MockHost, room: &str, after: u64) -> Reply {
    ask(
        host,
        Query::Since {
            room: room.into(),
            after,
        },
    )
}

fn entry(clock: u64, diff: &str) -> Entry {
    Entry {
        clock,
        diff: diff.into(),
    }
}

#[test]
fn pushes_take_the_next_clocks_and_read_back_in_order() {
    let host = MockHost::default();
    assert_eq!(push(&host, "main", r#"{"a":1}"#), 1);
    assert_eq!(push(&host, "main", r#"{"b":2}"#), 2);
    assert_eq!(
        since(&host, "main", 0),
        Reply::Entries(vec![entry(1, r#"{"a":1}"#), entry(2, r#"{"b":2}"#)])
    );
    assert_eq!(
        since(&host, "main", 1),
        Reply::Entries(vec![entry(2, r#"{"b":2}"#)])
    );
    assert_eq!(since(&host, "main", 2), Reply::Entries(Vec::new()));
    let clock = ask(
        &host,
        Query::Clock {
            room: "main".into(),
        },
    );
    assert_eq!(clock, Reply::Clock(2));
}

#[test]
fn rooms_keep_their_own_clocks_and_logs() {
    let host = MockHost::default();
    push(&host, "main", "1");
    push(&host, "mainly", "2");
    assert_eq!(push(&host, "main", "3"), 2);
    assert_eq!(
        since(&host, "main", 0),
        Reply::Entries(vec![entry(1, "1"), entry(2, "3")])
    );
    assert_eq!(
        since(&host, "mainly", 0),
        Reply::Entries(vec![entry(1, "2")])
    );
    let fresh = ask(
        &host,
        Query::Clock {
            room: "elsewhere".into(),
        },
    );
    assert_eq!(fresh, Reply::Clock(0));
    assert_eq!(since(&host, "elsewhere", 0), Reply::Entries(Vec::new()));
}

#[test]
fn a_room_with_no_name_takes_no_push() {
    let host = MockHost::default();
    let op = Op::Push {
        room: String::new(),
        diff: "{}".into(),
    };
    let refusal = host.refused(|| Canvas::execute(&host.exec(MockHost::env(PROGRAM)), op));
    assert_eq!(refusal.code, code::INVALID_INPUT);
}

#[test]
fn a_key_that_holds_no_account_pushes_nothing() {
    let host = MockHost::default();
    let unheld = MockHost::env(PROGRAM).signed([2u8; 32], None);
    let op = Op::Push {
        room: "main".into(),
        diff: "{}".into(),
    };
    let refusal = host.refused(|| Canvas::execute(&host.exec(unheld), op));
    assert_eq!(refusal.code, code::UNAUTHORIZED);
}
