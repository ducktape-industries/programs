//! The program's own path, run natively: a write acts as the sender the host resolved, and a key
//! that holds no account writes nothing until it holds one.
use ::program::Env;

use super::*;

const LONE_KEY: [u8; 32] = [2; 32];

fn keyed(account: Option<u64>) -> Env {
    Env {
        time: 1000,
        ..MockHost::env(crate::PROGRAM).signed(LONE_KEY, account)
    }
}

fn every_op() -> Vec<Op> {
    vec![
        post(GENERAL, "m2", "hi", None),
        Op::PostText {
            at: at(GENERAL, None),
            message_id: "m3".into(),
            text: "hi".into(),
        },
        edit(1, "edited"),
        delete(1),
        react(1, "👍", true),
        react(1, "👍", false),
        Op::Save {
            resource: room(GENERAL),
            seq: 1,
            saved: true,
        },
        Op::Listen {
            resource: room(GENERAL),
            listening: true,
        },
        Op::SetNotices {
            resource: room(GENERAL),
            notices: Some(crate::Notices::Off),
        },
        Op::Follow {
            resource: room(GENERAL),
            account: 2,
            following: true,
        },
        Op::Take {
            resource: room(GENERAL),
            thread: None,
        },
    ]
}

#[test]
fn a_write_acts_as_its_sender() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "m1", "hello", None);
    talk.ok(&FORGE, post(GENERAL, "forge:m2", "from forge", None));
    assert_eq!(talk.message(1).author, ADA);
    assert_eq!(talk.message(2).author, FORGE);
}

#[test]
fn a_key_writes_only_once_it_holds_an_account() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "m1", "hello", None);
    for op in every_op() {
        let why = format!("{op:?}");
        let ctx = talk.store.exec(keyed(None));
        let refused = talk
            .store
            .refused(|| crate::Conversations::execute(&ctx, op))
            .code;
        assert_eq!(refused, code::UNAUTHORIZED, "{why}");
    }
    let ctx = talk.store.exec(keyed(Some(2)));
    crate::Conversations::execute(&ctx, post(GENERAL, "m2", "now I can", None)).unwrap();
    assert_eq!(talk.message(2).author, Principal::Account(2));
}
