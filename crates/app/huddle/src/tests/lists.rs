//! The lists of an account's calls and of a call's door: each a page at a time, reading what stands
//! and not every call or knock there ever was.
use super::*;
use crate::Which;
use ::program::Work;
use store::{PageRequest, PageRows};

fn calls_of(line: &Line, which: Which, after: Option<Vec<u8>>) -> PageRows<Listed> {
    let asked = Query::CallsOf {
        account: BO,
        which,
        page: PageRequest { after, limit: None },
    };
    match Huddle::query(&line.reads(), asked) {
        Ok(Reply::CallsOf(page)) => page,
        other => panic!("not a page of calls: {other:?}"),
    }
}

fn every_call_of(line: &Line, which: Which) -> Vec<String> {
    let mut ids = Vec::new();
    let mut after = None;
    loop {
        let page = calls_of(line, which, after);
        ids.extend(page.items.into_iter().map(|listed| listed.id));
        after = page.next;
        if after.is_none() {
            return ids;
        }
    }
}

fn asked_into(calls: u64) -> Line {
    let mut line = Line::default();
    for n in 0..calls {
        line.now = n;
        let start = Op::Start {
            call: format!("call-{n}"),
            invited: vec![BO],
        };
        line.ok(100 + n, start);
    }
    line
}

#[test]
fn a_ring_from_an_older_call_than_the_newest_is_listed() {
    let calls = 40;
    let mut line = asked_into(calls);
    line.now = 1_000;
    let again = Op::Invite {
        call: "call-0".into(),
        accounts: vec![BO],
    };
    line.ok(100, again);
    assert_eq!(every_call_of(&line, Which::Ringing), ["call-0"]);
    let newest_first: Vec<String> = (0..calls).rev().map(|n| format!("call-{n}")).collect();
    assert_eq!(every_call_of(&line, Which::Open), newest_first);
    assert!(every_call_of(&line, Which::LetIn).is_empty());
}

#[test]
fn a_page_of_calls_reads_a_page_of_them() {
    let line = asked_into(40);
    line.store.borrow_mut().work = Work::default();
    let page = calls_of(&line, Which::Open, None);
    assert_eq!(page.items.len() as u64, store::LISTED);
    assert!(page.next.is_some());
    assert_eq!(line.store.borrow().work.scanned, store::LISTED + 1);
}

#[test]
fn a_door_reads_who_waits_and_not_who_was_answered() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    for who in 10..60 {
        line.knock(who).expect("a knock");
        let away = Op::TurnAway {
            call: CALL.into(),
            account: who,
        };
        line.ok(ADA, away);
    }
    line.knock(CY).expect("a knock");
    line.store.borrow_mut().work = Work::default();
    let at_door = Query::AtDoor { call: CALL.into() };
    let Ok(Reply::AtDoor(waiting)) = Huddle::query(&line.reads(), at_door) else {
        panic!("who waits at the door");
    };
    let waiting: Vec<u64> = waiting.iter().map(|knocker| knocker.account).collect();
    assert_eq!(waiting, [CY]);
    assert_eq!(line.store.borrow().work.scanned, 1);
    let knock_of = |account| {
        let call = CALL.into();
        match Huddle::query(&line.reads(), Query::KnockOf { call, account }) {
            Ok(Reply::KnockOf(standing)) => standing,
            other => panic!("not where a knock stands: {other:?}"),
        }
    };
    assert_eq!(knock_of(CY), Some(Standing::Waiting));
    assert_eq!(knock_of(10), Some(Standing::TurnedAway));
    assert_eq!(knock_of(BO), None);
}
