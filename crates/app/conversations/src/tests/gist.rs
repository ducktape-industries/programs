//! What is said at a place in short: its own messages alone are counted, each writer is named once, and
//! the newest is quoted by the line it begins with.
use messaging_trait::{FirstLine, Gist, Messaging};

use super::blocked::blocks;
use super::started::{noticed, on_block};
use super::*;
use crate::Conversations;

fn gist(talk: &Talk, who: &Principal, (count, writers): (u64, u64)) -> Gist {
    let reads = talk.store.query(talk.env(signer(who), None));
    let place = Address::of(room(GENERAL));
    <Conversations as Messaging>::gist(&reads, place, count, writers).unwrap()
}

fn line(seq: u64, author: Principal, words: &str) -> Option<FirstLine> {
    Some(FirstLine {
        seq,
        author,
        words: words.to_owned(),
    })
}

fn talked_in() -> Talk {
    let mut talk = Talk::with_room(Posting::Anyone);
    blocks(&talk, &[]);
    talk.post(&ADA, "m1", "first", None);
    talk.post(&BO, "m2", "second", None);
    talk.post(&BO, "m3", "<@1> look\nthen the rest", None);
    talk
}

#[test]
fn a_reply_a_notice_and_a_comment_at_a_part_are_none_of_a_places_own_messages() {
    let mut talk = talked_in();
    talk.post(&CY, "m4", "a reply", Some(1));
    talk.ok(&CY, noticed("m5"));
    talk.ok(&CY, on_block("5", "m6"));
    let said = Gist {
        count: 3,
        writers: vec![BO, ADA],
        newest: line(3, BO, "@user1 look"),
    };
    assert_eq!(gist(&talk, &ADA, (100, 3)), said);
}

#[test]
fn a_deleted_message_is_neither_counted_nor_quoted() {
    let mut talk = talked_in();
    talk.ok(&BO, delete(3));
    let said = Gist {
        count: 2,
        writers: vec![BO, ADA],
        newest: line(2, BO, "second"),
    };
    assert_eq!(gist(&talk, &ADA, (100, 3)), said);
    talk.ok(&BO, delete(2));
    talk.ok(&ADA, delete(1));
    assert_eq!(gist(&talk, &ADA, (100, 3)), Gist::default());
}

#[test]
fn it_counts_and_names_no_more_than_it_was_asked_for() {
    let talk = talked_in();
    let said = gist(&talk, &ADA, (2, 1));
    assert_eq!((said.count, said.writers), (2, vec![BO]));
    let said = gist(&talk, &ADA, (100, 0));
    assert_eq!((said.count, said.writers), (3, vec![]));
    assert_eq!(said.newest, line(3, BO, "@user1 look"));
}

#[test]
fn whoever_blocks_a_writer_is_told_of_the_others_and_how_many_messages_stand_there() {
    let talk = talked_in();
    blocks(&talk, &[(3, 2)]);
    let said = Gist {
        count: 3,
        writers: vec![ADA],
        newest: line(1, ADA, "first"),
    };
    assert_eq!(gist(&talk, &CY, (100, 3)), said);
    assert_eq!(gist(&talk, &ADA, (100, 3)).writers, [BO, ADA]);
}

#[test]
fn a_thread_has_none_of_its_own() {
    let talk = talked_in();
    let of_a_thread = messaging_trait::Query::Gist {
        at: at(GENERAL, Some(1)),
        count: 1,
        writers: 1,
    };
    let refused = messaging_trait::answer::<Conversations>(&talk.reads(), of_a_thread);
    let refused = refused.expect_err("a thread is read by Messages");
    assert_eq!(refused.code, ::program::code::INVALID_INPUT);
}
