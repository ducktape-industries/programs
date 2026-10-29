//! The rooms each account wrote in (`PostedIn`), and how they are filled for a chat that kept
//! posts before it kept the list.
use ::program::MockChain;

use super::search::{ADA_KEY, BO_KEY, chain, send};
use super::*;
use crate::state::POSTED_IN;

fn posted_in(chat: &Chat, account: u64) -> Vec<String> {
    let asked = Query::PostedIn {
        account,
        page: PageRequest::every(),
    };
    match chat.ask(asked) {
        Reply::PostedIn(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn listed_in(chain: &MockChain, account: u64) -> Vec<String> {
    let asked = Query::PostedIn {
        account,
        page: PageRequest::every(),
    };
    match chain.query(crate::PROGRAM, &asked).unwrap() {
        Reply::PostedIn(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn forget_posted_in(chain: &MockChain) {
    let mut host = chain.host(crate::PROGRAM).borrow_mut();
    host.state.retain(|key, _| !POSTED_IN.owns(key));
}

#[test]
fn a_post_in_the_timeline_lists_its_room_for_its_author() {
    let mut chat = Chat::with_channel(PostPolicy::Open);
    chat.ok(&ADA, create("random", PostPolicy::Open));
    chat.post(&BO, "m1", "hi", None);
    chat.post(&BO, "m2", "again", None);
    chat.ok(&BO, post("random", "m3", "there", None));
    assert_eq!(posted_in(&chat, 2), ["general", "random"]);
    assert!(posted_in(&chat, 1).is_empty());
    assert!(posted_in(&chat, 3).is_empty());
}

#[test]
fn a_post_lists_a_room_its_author_wrote_in_before_chat_kept_the_list() {
    let chain = chain();
    send(&chain, BO_KEY, &post("general", "g1", "hi", None));
    forget_posted_in(&chain);
    assert!(listed_in(&chain, 2).is_empty());
    send(&chain, BO_KEY, &post("general", "g2", "again", None));
    assert_eq!(listed_in(&chain, 2), ["general"]);
}

#[test]
fn fill_posted_in_walks_on_by_itself_and_lists_each_room_written_in_before() {
    let chain = chain();
    send(&chain, BO_KEY, &post("general", "g1", "hi", None));
    send(&chain, BO_KEY, &post("random", "r1", "there", None));
    send(&chain, ADA_KEY, &post("general", "g2", "hello", None));
    send(&chain, ADA_KEY, &post("random", "r2", "a reply", Some(1)));
    forget_posted_in(&chain);
    let walk = Op::FillPostedIn {
        after: None,
        limit: 2,
    };
    let next: Option<Vec<u8>> = abi::decode(&send(&chain, ADA_KEY, &walk)).unwrap();
    assert!(next.is_some(), "two of three first posts is no last page");
    chain.at(10, 0);
    assert_eq!(
        listed_in(&chain, 1),
        ["general"],
        "a reply is no timeline post"
    );
    assert_eq!(listed_in(&chain, 2), ["general", "random"]);
    forget_posted_in(&chain);
    let again: Option<Vec<u8>> = abi::decode(&send(&chain, BO_KEY, &walk)).unwrap();
    assert_eq!(again, None, "a filled list is walked no more");
    chain.at(20, 0);
    assert!(
        listed_in(&chain, 1).is_empty(),
        "a run after the last books none"
    );
    assert!(listed_in(&chain, 2).is_empty());
}
