//! A post goes to conversations at the open conversation's address, a reply at its thread's.
use super::*;
use crate::composer::{Send, Target};

fn post(cx: &mut TestAppContext, view: &Entity<Conversation>, thread: Option<u64>, body: &str) {
    let send = Send {
        body: body.into(),
        quote: None,
        to_channel: false,
    };
    cx.update(view, |chat, _, cx| {
        let target = Target::Post {
            channel: place(),
            thread,
        };
        chat.drafts.entry(target.key()).or_default();
        cx.notify();
        chat.post_now(target, send, cx);
    });
    cx.run_until_parked();
}

#[test]
fn a_post_lands_at_the_conversation_and_a_reply_in_its_thread() {
    let (mut cx, view, talk) = opened();
    post(&mut cx, &view, None, "to the block");
    post(&mut cx, &view, Some(2), "to the thread");
    let posted = talk.posted.borrow();
    let ats: Vec<Address> = posted
        .iter()
        .filter_map(|op| match op {
            conversations::Op::Post { at, .. } => Some(at.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        ats,
        [at(), crate::place::in_thread(&place(), Some(2))],
        "each post names its place, a reply its root's thread"
    );
}

#[test]
fn a_messages_edit_policy_is_asked_of_conversations_which_keeps_its_id() {
    let (_cx, view, _) = opened();
    let item = view.read(|chat| chat.message_item(crate::Pane::Timeline, 1));
    let program = item.map(|item| item.program);
    assert_eq!(program.as_deref(), Some(conversations::PROGRAM));
}
