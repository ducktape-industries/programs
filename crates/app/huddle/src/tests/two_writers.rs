//! Two people acting on one call at once, or one person on two devices: what is already so writes
//! nothing, and an answer that differs is refused with who gave the first and what it was.
use identity_contract::{Kind, Profile};

use super::*;

fn named() -> Line {
    let line = Line::default();
    let people = [(ADA, "Ada"), (BO, "Bo"), (CY, "Cy"), (DEE, "Dee")];
    let people = people.map(|(number, name)| Profile {
        number,
        name: name.into(),
        kind: Kind::User,
    });
    line.store.identity(Roster::from(people.to_vec()));
    line
}

fn join() -> Op {
    Op::Join { call: CALL.into() }
}

fn leave() -> Op {
    Op::Leave { call: CALL.into() }
}

fn decline() -> Op {
    Op::Decline { call: CALL.into() }
}

fn invite(account: u64) -> Op {
    Op::Invite {
        call: CALL.into(),
        accounts: vec![account],
    }
}

/// Ada and Bo in the call, and Cy at its door.
fn cy_knocks() -> Line {
    let mut line = named();
    line.start(ADA, &[BO]);
    line.ok(BO, join());
    line.knock(CY).unwrap();
    line
}

#[track_caller]
fn writes_nothing(line: &mut Line, who: u64, op: Op) {
    let before = line.state();
    line.ok(who, op);
    assert_eq!(line.state(), before);
}

#[track_caller]
fn why(sent: Result<(), Error>) -> String {
    sent.expect_err("refused").message
}

#[test]
fn out_or_ended_already_is_left_and_ended_again_without_a_word() {
    let mut line = named();
    line.start(ADA, &[BO, CY]);
    writes_nothing(&mut line, DEE, leave());
    line.ok(BO, join());
    line.ok(BO, leave());
    writes_nothing(&mut line, BO, leave());
    writes_nothing(&mut line, BO, Op::LeaveHere { call: CALL.into() });
    line.ok(ADA, Op::End { call: CALL.into() });
    line.now = 5;
    writes_nothing(&mut line, ADA, Op::End { call: CALL.into() });
    writes_nothing(&mut line, ADA, leave());
    writes_nothing(&mut line, CY, decline());
    writes_nothing(&mut line, ADA, take_out(CY));
    assert_eq!(line.call().ended, Some(0), "it ended once");
    assert_eq!(
        line.refused(BO, Op::End { call: CALL.into() }),
        code::UNAUTHORIZED
    );
}

#[test]
fn a_ring_answered_on_one_device_is_answered_on_the_other() {
    let mut line = named();
    line.start(ADA, &[BO, CY]);
    line.ok(BO, decline());
    writes_nothing(&mut line, BO, decline());
    line.ok(BO, join());
    assert_eq!(line.call().joined, [ADA, BO], "the later answer stands");
    let said = why(line.send(BO, decline()));
    assert_eq!(said, "you are in the call already: leave it");
    line.ok(ADA, take_out(CY));
    writes_nothing(&mut line, CY, decline());
}

#[test]
fn two_who_answer_one_knock_alike_answer_it_once() {
    let mut line = cy_knocks();
    line.admit(ADA, CY).unwrap();
    let let_in = line.state();
    line.admit(BO, CY).unwrap();
    assert_eq!(line.state(), let_in);
    line.ok(CY, join());
    let joined = line.state();
    line.admit(BO, CY).unwrap();
    assert_eq!(line.state(), joined);

    let mut line = cy_knocks();
    line.turn_away(ADA, CY).unwrap();
    let turned_away = line.state();
    line.turn_away(BO, CY).unwrap();
    assert_eq!(line.state(), turned_away);
}

#[test]
fn two_who_answer_one_knock_apart_are_told_who_answered_and_what() {
    let mut line = cy_knocks();
    line.admit(ADA, CY).unwrap();
    assert_eq!(why(line.turn_away(BO, CY)), "Ada let Cy in already");
    line.ok(CY, join());
    assert_eq!(why(line.turn_away(BO, CY)), "Cy is in the call already");

    let mut line = cy_knocks();
    line.turn_away(BO, CY).unwrap();
    assert_eq!(why(line.admit(ADA, CY)), "Bo turned Cy away already");
    line.knock(CY).unwrap();
    line.admit(ADA, CY).unwrap();
    assert_eq!(why(line.turn_away(BO, CY)), "Ada let Cy in already");
}

#[test]
fn a_knock_answered_as_it_is_withdrawn_lets_no_one_in() {
    let mut line = cy_knocks();
    line.ok(CY, leave());
    let withdrawn = line.state();
    assert_eq!(
        why(line.turn_away(ADA, CY)),
        "Cy is not at the door. Nobody waits there now"
    );
    assert_eq!(line.state(), withdrawn);
    assert_eq!(
        why(line.admit(ADA, CY)),
        "Cy is not at the door: invite them instead. Nobody waits there now"
    );
    assert_eq!(line.state(), withdrawn);
}

#[test]
fn one_asked_in_while_they_knock_is_let_in_by_whoever_asked() {
    let mut line = cy_knocks();
    line.ok(ADA, invite(CY));
    assert_eq!(why(line.turn_away(BO, CY)), "Ada let Cy in already");
    let asked = line.state();
    line.admit(BO, CY).unwrap();
    assert_eq!(line.state(), asked, "asked in once");
    line.ok(CY, join());

    let mut line = cy_knocks();
    line.turn_away(BO, CY).unwrap();
    line.ok(ADA, invite(CY));
    assert_eq!(line.ringing(CY), [CALL], "the later word stands");
    assert_eq!(why(line.turn_away(BO, CY)), "Ada let Cy in already");
}

#[test]
fn one_who_leaves_as_the_caller_takes_them_out_is_out_in_either_order() {
    for leaves_first in [true, false] {
        let mut line = named();
        let open = Op::StartPublic {
            call: CALL.into(),
            title: None,
        };
        line.ok(ADA, open);
        line.ok(BO, join());
        let mut acts = [(BO, leave()), (ADA, take_out(BO))];
        if !leaves_first {
            acts.reverse();
        }
        for (who, op) in acts {
            line.ok(who, op);
        }
        assert_eq!(why(line.send(BO, join())), "Ada took you out of the call");
        writes_nothing(&mut line, ADA, take_out(BO));
        line.ok(ADA, invite(BO));
        line.ok(BO, join());
    }
}

#[test]
fn a_join_that_lands_as_the_last_one_leaves_is_told_the_call_ended() {
    let mut line = named();
    let open = Op::StartPublic {
        call: CALL.into(),
        title: None,
    };
    line.ok(ADA, open);
    line.ok(ADA, leave());
    assert_eq!(
        why(line.send(BO, join())),
        "the call has ended: start another"
    );
}
