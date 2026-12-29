use ::program::{MockHost, Principal, Program};

use super::*;
use crate::owed::{RECORDS, RECORDS_AT, Record};
use crate::{Envelope, HeardWhy, Spot};

const TECH: u64 = 21;

fn chat_renamed() -> MockHost {
    let host = MockHost::default();
    let kept = MockHost::default();
    let ctx = kept.exec(MockHost::env(conversations::PROGRAM));
    <conversations::Conversations as Program>::renamed(&ctx, "chat", chat::PROGRAM).unwrap();
    host.sibling::<conversations::Conversations>(conversations::PROGRAM, &kept);
    host.renamed("chat", chat::PROGRAM);
    host
}

fn kept_as_chat() -> String {
    let mut old = chat::room("general");
    old.program = "chat".into();
    old.key()
}

fn read_now() -> String {
    chat::room("general").key()
}

fn record(root_key: String) -> Record {
    Record {
        agent: TECH,
        root_key,
        channel: "general".into(),
        root: Some(4),
        seq: 5,
        discussion: Some(4),
        in_room: false,
        message_id: "m5".into(),
        envelope: Envelope {
            author: Principal::Account(15),
            name: "orthory".into(),
            client: None,
            why: HeardWhy::Thread,
            place: Spot {
                resource: chat::room("general"),
                post: None,
                label: None,
            },
            seq: Some(5),
            thread: Some(4),
            threads: true,
            text: "anyone?".into(),
            names: None,
        },
        held_by: Some(7),
        closed: None,
        asked: false,
    }
}

#[test]
fn rows_kept_under_chats_kept_name_move_to_the_key_harness_reads_now_and_nothing_else_moves() {
    let host = chat_renamed();
    let ctx = host.exec(MockHost::env("harness"));
    crate::place_names::taken(&ctx).unwrap();
    let last = crate::posted::LAST_ANSWERED;
    let answers = crate::answering::ANSWERS;
    last.put(&ctx, &(kept_as_chat(), Some(4)), &(TECH, 5));
    last.put(&ctx, &(read_now(), Some(9)), &(TECH, 9));
    answers.put(&ctx, &(kept_as_chat(), None, TECH), &3);
    RECORDS.put(&ctx, &1, &record(kept_as_chat()));
    RECORDS_AT.insert(&ctx, &(TECH, kept_as_chat(), 5, 1));
    let mut blocks = 0;
    while respell_page(&ctx, 1).unwrap() {
        blocks += 1;
        assert!(blocks < 16, "each page moves on");
    }
    assert_eq!(last.get(&ctx, &(kept_as_chat(), Some(4))).unwrap(), None);
    assert_eq!(
        last.get(&ctx, &(read_now(), Some(4))).unwrap(),
        Some((TECH, 5)),
        "an untagged reply in thread 4 finds the agent that answered it last"
    );
    assert_eq!(
        last.get(&ctx, &(read_now(), Some(9))).unwrap(),
        Some((TECH, 9))
    );
    assert_eq!(
        answers.get(&ctx, &(kept_as_chat(), None, TECH)).unwrap(),
        None
    );
    assert_eq!(
        answers.get(&ctx, &(read_now(), None, TECH)).unwrap(),
        Some(3)
    );
    let moved = RECORDS.get(&ctx, &1).unwrap().unwrap();
    assert_eq!(moved.root_key, read_now());
    assert!(!RECORDS_AT.has(&ctx, &(TECH, kept_as_chat(), 5, 1)));
    assert!(RECORDS_AT.has(&ctx, &(TECH, read_now(), 5, 1)));
    assert!(
        !respell_page(&ctx, 1).unwrap(),
        "once done it changes nothing"
    );
}

#[test]
fn the_newer_answerer_of_a_part_kept_under_both_spellings_stays() {
    let host = chat_renamed();
    let ctx = host.exec(MockHost::env("harness"));
    let last = crate::posted::LAST_ANSWERED;
    last.put(&ctx, &(kept_as_chat(), Some(4)), &(TECH, 5));
    last.put(&ctx, &(read_now(), Some(4)), &(17, 8));
    while respell_page(&ctx, 8).unwrap() {}
    assert_eq!(
        last.get(&ctx, &(read_now(), Some(4))).unwrap(),
        Some((17, 8))
    );
    assert!(respell_page(&ctx, 0).is_err());
}
