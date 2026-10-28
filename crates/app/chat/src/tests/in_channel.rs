//! A reply posted also in the channel: one message, under its thread and in the timeline.
use super::*;

fn also(id: &str, text: &str, thread: u64) -> Op {
    Op::PostAlsoInChannel {
        channel_id: "general".into(),
        message_id: id.into(),
        blocks: parse_message(text),
        thread,
    }
}

fn timeline(chat: &Chat) -> Vec<crate::MsgRow> {
    let Reply::Roots(page) = chat.ask(Query::Roots {
        channel_id: "general".into(),
        viewer: vec![],
        page: PageRequest::every(),
    }) else {
        panic!("Roots answers a page");
    };
    page.items
}

fn thread(chat: &Chat, root: u64) -> Vec<crate::MsgRow> {
    let Reply::Thread { replies, .. } = chat.ask(Query::Thread {
        channel_id: "general".into(),
        root_seq: root,
        viewer: vec![],
        page: PageRequest::every(),
    }) else {
        panic!("Thread answers its replies");
    };
    replies.items
}

fn seqs(rows: &[crate::MsgRow]) -> Vec<u64> {
    rows.iter().map(|row| row.seq).collect()
}

fn in_timeline(chat: &Chat, seqs: Vec<u64>) -> Vec<u64> {
    let Reply::InTimeline(shown) = chat.ask(Query::InTimeline {
        channel_id: "general".into(),
        seqs,
    }) else {
        panic!("InTimeline answers seqs");
    };
    shown
}

fn head(chat: &Chat) -> u64 {
    let Reply::Channel(Some(info)) = chat.ask(Query::Channel {
        channel_id: "general".into(),
    }) else {
        panic!("general is open");
    };
    info.head_seq
}

fn row_in(rows: Vec<crate::MsgRow>, seq: u64) -> crate::MsgRow {
    rows.into_iter().find(|row| row.seq == seq).unwrap()
}

#[test]
fn a_reply_also_in_the_channel_is_one_message_under_its_root_and_in_the_timeline() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "the plan", None);
    chat.post(&BO, "quiet", "only in the thread", Some(1));
    chat.ok(&BO, also("loud", "everyone look", 1));
    assert_eq!(head(&chat), 3);
    assert_eq!(seqs(&thread(&chat, 1)), vec![2, 3]);
    assert_eq!(seqs(&timeline(&chat)), vec![3, 1]);
    assert_eq!(chat.message(3).thread, Some(1));
    assert_eq!(chat.message(1).reply_count, 2);
    assert_eq!(chat.message(1).last_reply_seq, Some(3));
    assert_eq!(in_timeline(&chat, vec![1, 2, 3, 9]), vec![1, 3]);
}

#[test]
fn an_edit_a_reaction_and_a_delete_are_the_same_in_both_places() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "the plan", None);
    chat.ok(&BO, also("loud", "everyone look", 1));
    chat.ok(
        &BO,
        Op::EditMessage {
            channel_id: "general".into(),
            seq: 2,
            blocks: parse_message("everyone, look now"),
            base_rev: Some(0),
        },
    );
    chat.ok(&CY, react(2, "👍", true));
    let shown = row_in(timeline(&chat), 2);
    assert_eq!(shown.text, "everyone, look now");
    assert_eq!(shown.reactions.len(), 1);
    assert_eq!(shown, row_in(thread(&chat, 1), 2));
    chat.ok(&BO, delete(2));
    let shown = row_in(timeline(&chat), 2);
    assert!(shown.deleted);
    assert_eq!(shown, row_in(thread(&chat, 1), 2));
}

#[test]
fn a_reply_to_a_reply_lands_under_the_root_and_in_the_timeline() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "the plan", None);
    chat.post(&BO, "quiet", "only in the thread", Some(1));
    chat.ok(&CY, also("loud", "see this", 2));
    assert_eq!(chat.message(3).thread, Some(1));
    assert_eq!(seqs(&thread(&chat, 1)), vec![2, 3]);
    assert_eq!(seqs(&timeline(&chat)), vec![3, 1]);
}

#[test]
fn a_reply_to_nothing_is_refused_and_writes_nothing() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "root", "the plan", None);
    assert_eq!(
        chat.refused(&BO, also("lost", "hello?", 7)),
        code::NOT_FOUND
    );
    assert_eq!(seqs(&timeline(&chat)), vec![1]);
}
