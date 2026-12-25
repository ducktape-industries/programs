//! When the calls of ops that ask people end: once each one asked joined, declined, was let in or can
//! answer no more, and never before.
use awaits_contract::{Op as Told, WorkEnd, WorkWent};

use super::*;

const TICKET: u64 = 7;

impl Line {
    #[track_caller]
    fn called(&mut self, who: u64, op: Op) {
        let cause = Cause::Call { ticket: TICKET };
        self.send_as(cause, 0, who, op).unwrap();
        let link = ducklink::path(PROGRAM, &["call", CALL]);
        let said = std::mem::take(&mut *self.said.borrow_mut());
        let [Told::Later { ticket, about, .. }] = said.as_slice() else {
            panic!("{said:?}");
        };
        assert_eq!((*ticket, about), (TICKET, &link));
    }

    fn ends(&self) -> Vec<WorkEnd> {
        let said = std::mem::take(&mut *self.said.borrow_mut());
        let ends = said.into_iter().map(|told| match told {
            Told::End { outcome, .. } => outcome,
            other => panic!("{other:?}"),
        });
        ends.collect()
    }
}

fn ringing(invited: &[u64]) -> Line {
    let mut line = Line::default();
    line.called(
        ADA,
        Op::Start {
            call: CALL.into(),
            invited: invited.to_vec(),
        },
    );
    line
}

#[test]
fn a_call_that_rang_two_ends_once_both_answered() {
    let mut line = ringing(&[BO, CY]);
    line.ok(BO, Op::Join { call: CALL.into() });
    assert_eq!(line.ends(), []);
    line.ok(CY, Op::Decline { call: CALL.into() });
    let ends = line.ends();
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0].went, WorkWent::Failed);
    assert_eq!(
        ends[0].said,
        format!("1 of 2 are done; account {CY} declined")
    );
}

fn came(account: u64) -> String {
    format!(
        "account {account} joined, and the call goes on until everyone in it, you too, sends Leave"
    )
}

#[test]
fn a_ring_everyone_answered_says_who_joined_and_that_the_call_goes_on() {
    let mut line = ringing(&[BO, CY]);
    line.ok(BO, Op::Join { call: CALL.into() });
    line.ok(CY, Op::Join { call: CALL.into() });
    let both = [BO, CY].map(came).join("; ");
    assert_eq!(line.ends(), [WorkEnd::done(both)]);
}

#[test]
fn a_ring_nobody_answers_ends_as_it_runs_out() {
    let mut line = ringing(&[BO]);
    line.now += RING_SECS + 1;
    line.run_due();
    let nobody = format!("account {BO} did not answer");
    assert_eq!(line.ends(), [WorkEnd::failed(nobody)]);
}

#[test]
fn a_ring_ends_with_its_call() {
    let mut line = ringing(&[BO]);
    line.ok(ADA, Op::End { call: CALL.into() });
    let ends = line.ends();
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0].went, WorkWent::Withdrawn);
}

#[test]
fn a_knock_ends_as_it_is_let_in_or_turned_away() {
    for (lets_in, went) in [(true, WorkWent::Done), (false, WorkWent::Failed)] {
        let mut line = Line::default();
        line.start(ADA, &[]);
        line.called(DEE, Op::Knock { call: CALL.into() });
        match lets_in {
            true => line.admit(ADA, DEE).unwrap(),
            false => line.turn_away(ADA, DEE).unwrap(),
        }
        let ends = line.ends();
        assert_eq!(ends.len(), 1);
        assert_eq!(ends[0].went, went);
    }
}

#[test]
fn a_knock_ends_as_its_person_is_invited() {
    let mut line = Line::default();
    line.start(ADA, &[]);
    line.called(DEE, Op::Knock { call: CALL.into() });
    let invite = Op::Invite {
        call: CALL.into(),
        accounts: vec![DEE],
    };
    line.ok(ADA, invite);
    let ends = line.ends();
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0].went, WorkWent::Done);
    line.ok(DEE, Op::Join { call: CALL.into() });
    assert_eq!(line.ends(), []);
}

#[test]
fn a_ring_ends_as_it_is_answered_though_an_old_knock_stands_and_someone_rings_again() {
    let old_knocks: [fn(&mut Line); 3] = [
        |line| {
            line.now += KNOCK_SECS + 1;
            line.run_due();
        },
        |line| line.turn_away(ADA, DEE).unwrap(),
        |line| {
            line.admit(ADA, DEE).unwrap();
            line.ok(DEE, Op::Decline { call: CALL.into() });
        },
    ];
    for old in old_knocks {
        let mut line = Line::default();
        line.start(ADA, &[]);
        line.knock(DEE).unwrap();
        old(&mut line);
        let invite = || Op::Invite {
            call: CALL.into(),
            accounts: vec![DEE],
        };
        line.called(ADA, invite());
        line.ok(ADA, invite());
        assert_eq!(line.ends(), [], "it rings still");
        line.ok(DEE, Op::Join { call: CALL.into() });
        assert_eq!(line.ends(), [WorkEnd::done(came(DEE))]);
    }
}

#[test]
fn what_a_person_signs_tells_awaits_nothing() {
    let mut line = Line::default();
    line.start(ADA, &[BO]);
    line.ok(BO, Op::Join { call: CALL.into() });
    line.knock(DEE).unwrap();
    line.admit(ADA, DEE).unwrap();
    assert_eq!(line.said.take(), []);
}
