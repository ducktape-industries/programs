use super::*;
use crate::{Answer, PageRequest};

const CACHE: &str = "<@2> **Which cache?** #ask\n1. **64 MB**\n2. 128 MB";
const DISK: &str = "<@2> **Which disk?** #ask\n1. **SSD**\n2. HDD";

fn answered(chat: &Chat, account: u64, page: PageRequest) -> (Vec<Answer>, Option<Vec<u8>>) {
    let Reply::Answered(page) = chat.ask(Query::Answered { account, page }) else {
        panic!("Answered answers Answered");
    };
    (page.items, page.next)
}

fn every(chat: &Chat, account: u64) -> Vec<Answer> {
    answered(chat, account, PageRequest::every()).0
}

fn seqs(answers: &[Answer]) -> Vec<(u64, u64, Vec<u64>)> {
    (answers.iter())
        .map(|answer| {
            let asks = answer.asks.iter().map(|ask| ask.seq).collect();
            (answer.thread, answer.answer.seq, asks)
        })
        .collect()
}

fn two_answered() -> Chat {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "cache", CACHE, None);
    chat.post(&BO, "small", "64 MB", Some(1));
    chat.post(&ADA, "root", "Disks next", None);
    chat.post(&ADA, "disk", DISK, Some(3));
    chat.post(&CY, "aside", "SSD, surely", Some(3));
    chat.post(&BO, "ssd", "SSD", Some(3));
    chat
}

#[test]
fn each_reply_that_answers_asks_is_listed_newest_answer_first() {
    let chat = two_answered();
    let answers = every(&chat, 2);
    assert_eq!(seqs(&answers), [(3, 6, vec![4]), (1, 2, vec![1])]);
    assert_eq!(answers[0].root.as_ref().map(|root| root.seq), Some(3));
    assert_eq!(answers[0].answer.text, "SSD");
    assert!(every(&chat, 3).is_empty(), "a reply to no ask of theirs");
    assert!(every(&chat, 1).is_empty(), "the asker answered nothing");
}

#[test]
fn answered_asks_read_a_page_at_a_time() {
    let chat = two_answered();
    let first = PageRequest {
        after: None,
        limit: Some(1),
    };
    let (answers, next) = answered(&chat, 2, first);
    assert_eq!(seqs(&answers), [(3, 6, vec![4])]);
    assert!(next.is_some(), "the older answer is on the next page");
    let rest = PageRequest {
        after: next,
        limit: Some(1),
    };
    let (answers, _) = answered(&chat, 2, rest);
    assert_eq!(seqs(&answers), [(1, 2, vec![1])]);
}

#[test]
fn an_ask_back_answers_nothing_and_one_reply_answers_every_open_ask_of_its_author() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.post(&ADA, "cache", CACHE, None);
    chat.post(&ADA, "disk", DISK, Some(1));
    chat.post(
        &BO,
        "why",
        "<@1> **Why?** #ask\n1. **cost**\n2. speed",
        Some(1),
    );
    assert!(
        every(&chat, 2).is_empty(),
        "asking the asker back answers nothing"
    );
    chat.post(&BO, "both", "64 MB and SSD", Some(1));
    assert_eq!(seqs(&every(&chat, 2)), [(1, 4, vec![1, 2])]);
}

#[test]
fn fill_answered_notes_the_asks_answered_before_chat_kept_them() {
    let mut chat = two_answered();
    chat.post(
        &ADA,
        "swap",
        "<@2> **Which swap?** #ask\n1. **none**\n2. 4 GB",
        Some(3),
    );
    let kept = every(&chat, 2);
    {
        let ctx = chat.next(&ADA);
        for (key, _) in crate::state::ANSWERS.all(&ctx).unwrap() {
            crate::state::ANSWERS.remove(&ctx, &key);
        }
    }
    assert!(every(&chat, 2).is_empty());
    let fill = || Op::FillAnswered {
        after: None,
        limit: 100,
    };
    chat.ok(&CY, fill());
    assert_eq!(every(&chat, 2), kept, "the open swap ask stays out");
    let once = chat.store.borrow().state.clone();
    chat.ok(&CY, fill());
    assert_eq!(
        chat.store.borrow().state,
        once,
        "a filled chat notes nothing more"
    );
}
