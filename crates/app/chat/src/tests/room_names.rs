//! A room's name is any text that is not blank, on opening and on renaming alike.
use ::program::code;

use super::*;

fn opening(id: &str, name: &str) -> Op {
    Op::CreateChannel {
        channel_id: id.into(),
        name: name.into(),
        post_policy: PostPolicy::Open,
    }
}

fn renaming(id: &str, name: &str) -> Op {
    Op::RenameChannel {
        channel_id: id.into(),
        name: name.into(),
    }
}

#[test]
fn a_room_opens_and_renames_under_any_name_that_is_not_blank() {
    let mut chat = Chat::default();
    chat.ok(&ADA, opening("lets-go", "lets-go"));
    chat.ok(&BO, opening("duck", "🦆 duck pond / anything · at all"));
    chat.ok(&ADA, renaming("lets-go", "한글 이름"));
}

#[test]
fn a_blank_name_is_refused_on_opening_and_on_renaming() {
    let mut chat = Chat::default();
    assert_eq!(
        chat.refused(&ADA, opening("blank", " \t")),
        code::INVALID_INPUT
    );
    chat.ok(&ADA, opening("named", "named"));
    assert_eq!(
        chat.refused(&ADA, renaming("named", "")),
        code::INVALID_INPUT
    );
}
