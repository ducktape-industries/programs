//! Each account's saved messages: saved and taken back out by the account itself, listed newest
//! saved first, and by room.
use super::*;

fn save(seq: u64, saved: bool) -> Op {
    Op::SaveMessage {
        channel_id: "general".into(),
        seq,
        saved,
    }
}

fn saved(chat: &Chat, account: u64) -> Vec<crate::SavedMessage> {
    let asked = Query::Saved {
        account,
        page: PageRequest::every(),
    };
    match chat.ask(asked) {
        Reply::Saved(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn saved_at(chat: &Chat, account: u64) -> Vec<(u64, u64)> {
    let rows = saved(chat, account).into_iter();
    rows.map(|saved| (saved.message.seq, saved.saved_at))
        .collect()
}

fn saved_in(chat: &Chat, account: u64) -> Vec<u64> {
    let asked = Query::SavedIn {
        account,
        channel_id: "general".into(),
        page: PageRequest::every(),
    };
    match chat.ask(asked) {
        Reply::SavedIn(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_saved_message_lists_for_its_saver_alone_newest_saved_first() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&BO, "m1", "first", None);
    chat.post(&BO, "m2", "second", None);
    chat.ok(&ADA, save(2, true));
    chat.ok(&ADA, save(1, true));
    assert_eq!(saved_at(&chat, 1), [(1, 5000), (2, 4000)]);
    assert_eq!(saved_in(&chat, 1), [1, 2]);
    assert!(saved(&chat, 2).is_empty());
    assert!(saved_in(&chat, 2).is_empty());
}

#[test]
fn saving_again_keeps_the_first_save_and_unsaving_takes_it_out() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&BO, "m1", "first", None);
    chat.ok(&ADA, save(1, true));
    chat.ok(&ADA, save(1, true));
    assert_eq!(saved_at(&chat, 1), [(1, 3000)]);
    chat.ok(&ADA, save(1, false));
    assert!(saved(&chat, 1).is_empty());
    assert!(saved_in(&chat, 1).is_empty());
    chat.ok(&ADA, save(1, false));
    assert!(saved(&chat, 1).is_empty());
}

#[test]
fn saving_a_message_chat_does_not_hold_is_refused() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    assert_eq!(chat.refused(&ADA, save(7, true)), code::NOT_FOUND);
    assert!(saved(&chat, 1).is_empty());
}

#[test]
fn a_deleted_message_stays_saved_as_its_tombstone() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&BO, "m1", "first", None);
    chat.ok(&ADA, save(1, true));
    chat.ok(&BO, delete(1));
    let rows = saved(&chat, 1);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].message.deleted);
}
