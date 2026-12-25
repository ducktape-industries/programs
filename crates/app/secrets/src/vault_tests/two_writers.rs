//! One ask answered from two places: the first answer stands, the same one again writes nothing,
//! and the other one, or one that comes after the ask is gone, is refused saying what became of it.

use super::*;

fn waiting() -> MockHost {
    let host = world();
    github(&host);
    stored(&host, VAULT).unwrap();
    held(&host, VAULT, None).unwrap();
    deliver(&host, PHONE).unwrap();
    told(&host);
    host
}

fn refused(result: Result<(), Error>, says: &str) {
    let error = result.unwrap_err();
    assert!(error.message.contains(says), "{}", error.message);
}

fn answered(host: &MockHost) -> AskState {
    let sealed = b"sealed".to_vec();
    let answer = Op::Answer {
        id: 0,
        sealed: sealed.clone(),
    };
    by_node(host, VAULT, answer).unwrap();
    AskState::Answered { sealed }
}

#[test]
fn a_late_decline_undoes_no_approval_and_wipes_no_value_already_sent() {
    let host = waiting();
    let decline = || by(&host, ORTHORY, Op::Decline { id: 0 });
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    told(&host);
    refused(decline(), "was approved already");
    assert_eq!(state(&host, 0), AskState::Admitted);
    let sent = answered(&host);
    refused(decline(), "was approved already");
    assert_eq!(state(&host, 0), sent, "the device still takes its value");
    let (choices, _) = told(&host);
    assert!(choices.is_empty(), "nothing is settled again");
}

#[test]
fn the_same_answer_again_applies_and_writes_nothing() {
    let host = waiting();
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    answered(&host);
    let before = asks(&host);
    by(&host, ORTHORY, Op::Approve { id: 0 }).unwrap();
    assert_eq!(asks(&host), before);
    let host = waiting();
    by(&host, ORTHORY, Op::Decline { id: 0 }).unwrap();
    told(&host);
    let before = asks(&host);
    by(&host, ORTHORY, Op::Decline { id: 0 }).unwrap();
    assert_eq!(asks(&host), before, "its asker hears no second decline");
    assert!(choices_alone(&host).is_empty());
}

#[test]
fn an_answer_to_an_ask_closed_meanwhile_says_it_is_gone_and_a_second_close_applies() {
    let host = waiting();
    let close = || signed(&host, &PHONE, Some(ORTHORY), Op::Close { id: 0 });
    close().unwrap();
    for answer in [Op::Approve { id: 0 }, Op::Decline { id: 0 }] {
        refused(by(&host, ORTHORY, answer), "ask 0 is gone");
    }
    close().unwrap();
    by(&host, ORTHORY, Op::Close { id: 0 }).unwrap();
    assert_eq!(asks(&host), []);
    refused(by(&host, ORTHORY, Op::Close { id: 1 }), "no ask 1");
}
