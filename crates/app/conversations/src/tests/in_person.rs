//! What somebody else had sent as a person is no message of theirs.
use ::program::{Cause, Env};

use super::*;

const ADAS: u64 = 1;
const HELPER: u64 = 5;

fn a_room() -> (Talk, Env) {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "m1", "hello", None);
    let env = Env {
        time: 1000,
        ..MockHost::env(crate::PROGRAM)
    };
    let sent = talk.store.sent_for(ADAS, HELPER, env);
    (talk, sent)
}

#[test]
fn nobody_else_writes_a_message_as_a_person() {
    let (talk, sent) = a_room();
    let ctx = talk.store.exec(sent);
    let words = [
        post(GENERAL, "m2", "I agree", None),
        Op::PostText {
            at: at(GENERAL, None),
            message_id: "m3".into(),
            text: "I agree".into(),
        },
        edit(1, "I agree"),
        Op::Notify {
            at: at(GENERAL, None),
            message_id: "m4".into(),
            notice: crate::Notice {
                kind: "change".into(),
                group: "g".into(),
                subject: "s".into(),
                link: None,
                status: crate::message::Status::Note,
                detail: String::new(),
                concerns: Vec::new(),
            },
            by: None,
            text: Some("I agree".into()),
        },
    ];
    for op in words {
        let why = format!("{op:?}");
        let refused = talk
            .store
            .refused(|| crate::Conversations::execute(&ctx, op));
        assert_eq!(refused.code, code::UNAUTHORIZED, "{why}");
    }
    crate::Conversations::execute(&ctx, react(1, "👍", true)).unwrap();
}

#[test]
fn an_account_a_program_acts_for_writes_as_itself() {
    let (talk, sent) = a_room();
    let nobody_had_it_sent = Env {
        cause: Cause::Call { ticket: 1 },
        ..sent
    };
    let ctx = talk.store.exec(nobody_had_it_sent);
    crate::Conversations::execute(&ctx, post(GENERAL, "m2", "I agree", None)).unwrap();
    assert_eq!(talk.message(2).author, ADA);
}
