//! An update offered again after its vote passed and left it out: its row and its pane say so, and why.
use super::*;

fn schedules(step: Step) -> Motion {
    let op = Op::Schedule {
        blocks: NOTICE,
        changes: vec![step],
    };
    Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&op),
    }
}

fn passed(code: u8, outcome: valset::Outcome) -> VoteStands {
    let came = valset::PassedVote {
        asked_by: Some(READER),
        at: Some(NOW_AT_3_40_PM - 86_400_000 / 2),
        decision: valset::Decision {
            height: HEIGHT - 60,
            outcome,
        },
        answered: HEIGHT - 60,
        left_out: Vec::new(),
    };
    VoteStands {
        passed: Some(came),
        ..vote_on(&schedules(to("identity", code, 5)))
    }
}

fn refused() -> valset::Outcome {
    valset::Outcome::Refused {
        code: abi::reason::INVALID_INPUT.into(),
        why: "its order is unknown".into(),
    }
}

fn left_out() -> VoteStands {
    let applied = passed(IDENTITY, valset::Outcome::Applied);
    let came = applied.passed.clone().map(|came| valset::PassedVote {
        left_out: vec!["identity".to_owned()],
        ..came
    });
    VoteStands {
        passed: came,
        ..applied
    }
}

const ITS_CODE: (&str, u8, &str) = ("identity", IDENTITY, "its code does not load");

#[test]
fn an_update_its_vote_left_out_says_why_and_can_be_voted_for_again() {
    let whole = || passed(IDENTITY, refused());
    for (passed, unlanded, why) in [
        (whole(), None, "its order is unknown"),
        (whole(), Some(ITS_CODE), "its code does not load"),
        (left_out(), None, "no reason was given"),
        (left_out(), Some(ITS_CODE), "its code does not load"),
    ] {
        let why = format!("Why: {why}");
        for touch in [false, true] {
            let mut cx = network(Network {
                passed: vec![passed.clone()],
                refused: unlanded.into_iter().collect(),
                touch,
                ..Network::default()
            });
            reads(&cx, &["Not updated"]);
            press(&mut cx, "app-identity");
            let says = "It was not updated, and runs as it did before.";
            reads(&cx, &[says, why.as_str()]);
            assert!(cx.find("apps-update").is_some(), "{:?}", cx.texts());
        }
    }
}

#[test]
fn a_vote_that_left_out_another_code_says_nothing_of_the_one_offered_now() {
    let mut cx = network(Network {
        passed: vec![passed(WEB, refused())],
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    has_none(&cx, &["apps-did-not-change"]);
}

#[test]
fn a_later_vote_that_was_carried_out_ends_what_an_earlier_one_left_out() {
    let mut cx = network(Network {
        passed: vec![
            passed(IDENTITY, valset::Outcome::Applied),
            passed(IDENTITY, refused()),
        ],
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    has_none(&cx, &["apps-did-not-change"]);
}
