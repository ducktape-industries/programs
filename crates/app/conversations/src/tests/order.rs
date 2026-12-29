//! The rooms each account wrote in (`PostedIn`), and how they are filled for a chat that kept
//! posts before it kept the list.
use ::program::MockChain;

use super::search::{BO_KEY, chain, send};
use super::switches::notify_at;
use super::*;
use crate::state::POSTED_IN;

fn posted_in(chat: &Talk, account: u64) -> Vec<crate::Resource> {
    let asked = Query::PostedIn {
        account,
        page: PageRequest::every(),
    };
    match chat.ask(asked) {
        Reply::PostedIn(page) => page.items,
        other => panic!("{other:?}"),
    }
}

fn listed_in(chain: &MockChain, account: u64) -> Vec<crate::Resource> {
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
fn a_single_resource_check_uses_the_timeline_author_not_a_replier() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    let posted = |chat: &Talk, account, id| {
        chat.ask(Query::HasPosted {
            account,
            resource: room(id),
        })
    };
    assert_eq!(posted(&chat, 2, "general"), Reply::HasPosted(false));
    chat.post(&BO, "m1", "hi", None);
    chat.post(&ADA, "m2", "reply", Some(1));
    assert_eq!(posted(&chat, 2, "general"), Reply::HasPosted(true));
    assert_eq!(posted(&chat, 2, "random"), Reply::HasPosted(false));
    assert_eq!(posted(&chat, 1, "general"), Reply::HasPosted(false));
}

#[test]
fn a_notice_an_account_sent_is_no_post_of_its_own() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.ok(&BO, notify_at(at(GENERAL, None), "n1"));
    assert!(posted_in(&chat, 2).is_empty());
    chat.post(&BO, "m1", "hi", None);
    assert_eq!(posted_in(&chat, 2), [room("general")]);
}

#[test]
fn a_post_in_the_timeline_lists_its_room_for_its_author() {
    let mut chat = Talk::with_room(Posting::Anyone);
    chat.open_room("random", Posting::Anyone);
    chat.post(&BO, "m1", "hi", None);
    chat.post(&BO, "m2", "again", None);
    chat.ok(&BO, post("random", "m3", "there", None));
    assert_eq!(posted_in(&chat, 2), [room("general"), room("random")]);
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
    assert_eq!(listed_in(&chain, 2), [room("general")]);
}
