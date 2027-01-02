//! News a room asked to hear stands line by line under the name of the program it is of, while a
//! program's own posts fold.
use super::*;

const CHATS_ACCOUNT: u64 = 9;
const FEEDS_ACCOUNT: u64 = 41;

pub(super) fn a_program(number: u64, name: &str) -> identity::Account {
    let mut program = person(number, name);
    program.control = identity::Control::System {
        program: name.into(),
    };
    program
}

fn told_by_chat(message_id: impl Fn(u64) -> String) -> TestAppContext {
    let talk = Talk::new();
    let lines = [(1, "Open Day"), (2, "Laser cutter induction")].map(|(seq, text)| MsgRow {
        message_id: message_id(seq),
        ..row(seq, CHATS_ACCOUNT, text)
    });
    *talk.rows.borrow_mut() = lines.to_vec();
    let (cx, ..) = open_on(talk, |cx| {
        let chat = a_program(CHATS_ACCOUNT, chat::PROGRAM);
        let feeds = a_program(FEEDS_ACCOUNT, "ducktape-industries/feeds");
        roster(cx, vec![person(7, "eddy"), chat, feeds]);
    });
    cx
}

#[test]
fn news_a_room_asked_to_hear_never_folds() {
    let heard = |seq| chat::heard_id(chat::PROGRAM, FEEDS_ACCOUNT, seq, "open-days");
    let cx = told_by_chat(heard);
    for line in [
        "Open Day",
        "Laser cutter induction",
        "ducktape-industries/feeds",
    ] {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
    let its_own = |seq| chat::namespace::id(chat::PROGRAM, &format!("joined:open-days:{seq}"));
    let cx = told_by_chat(its_own);
    assert!(!cx.has_text("Open Day"), "{:?}", cx.texts());
}
