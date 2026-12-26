//! The links a thread's messages write: listed newest message first, following an edit and a
//! delete, each thread apart, and noted a page a block for the messages kept before they were.
use ::program::Program as _;

use super::search::{ADA_KEY, chain, send};
use super::{BO, GENERAL, Talk, at, delete, edit, post, room};
use crate::thread_links::{INDEXING, LinksIndexing, THREAD_LINKS};
use crate::{Address, PageRequest, Posting, Query, Reply};

const TASK: &str = "duck://net-725bcad1/@ducktape-industries/task/7";
const PAGE: &str = "duck://net-725bcad1/@ducktape-industries/pages/9";

fn links_of(root: u64) -> Query {
    Query::ThreadLinks {
        at: at(GENERAL, Some(root)),
        page: PageRequest::first(10),
    }
}

fn links(talk: &Talk, root: u64) -> Vec<(u64, String)> {
    let Reply::ThreadLinks(page) = talk.ask(links_of(root)) else {
        panic!("a thread's links")
    };
    page.items
}

fn wrote(seq: u64, link: &str) -> (u64, String) {
    (seq, link.to_owned())
}

#[test]
fn a_threads_links_are_its_messages_own_and_follow_their_edits_and_deletes() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&BO, "root", "how about it?", None);
    talk.post(&BO, "elsewhere", &format!("another matter {PAGE}"), None);
    talk.post(&BO, "asked", &format!("opened {TASK}"), Some(1));
    talk.post(
        &BO,
        "spec",
        &format!("{PAGE} and https://example.com"),
        Some(1),
    );
    assert_eq!(links(&talk, 1), [wrote(4, PAGE), wrote(3, TASK)]);
    assert_eq!(links(&talk, 2), [wrote(2, PAGE)]);
    talk.ok(&BO, edit(4, &format!("{TASK} instead")));
    assert_eq!(links(&talk, 1), [wrote(4, TASK), wrote(3, TASK)]);
    talk.ok(&BO, delete(4));
    assert_eq!(links(&talk, 1), [wrote(3, TASK)]);
}

#[test]
fn a_threads_links_are_asked_by_its_first_message() {
    let talk = Talk::with_room(Posting::Anyone);
    let of_a_room = Query::ThreadLinks {
        at: Address::of(room(GENERAL)),
        page: PageRequest::first(10),
    };
    assert!(crate::Conversations::query(&talk.reads(), of_a_room).is_err());
}

#[test]
fn an_upgrade_notes_the_links_of_the_messages_kept_before_a_page_at_a_time() {
    let chain = chain();
    for n in 1..=3 {
        let op = post(GENERAL, &format!("m{n}"), &format!("{TASK}{n}"), None);
        send(&chain, ADA_KEY, &op);
    }
    let noted = || {
        let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
        THREAD_LINKS.all(&ctx).unwrap()
    };
    let whole = noted();
    assert_eq!(whole.len(), 3);
    {
        let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
        for row in &whole {
            THREAD_LINKS.remove(&ctx, row);
        }
        INDEXING.remove(&ctx);
    }
    let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    assert!(crate::thread_links::index_page(&ctx, 2).unwrap());
    assert_eq!(noted().len(), 2, "one page of two messages");
    while crate::thread_links::index_page(&ctx, 2).unwrap() {}
    assert_eq!(noted(), whole);
    assert_eq!(INDEXING.get(&ctx).unwrap(), Some(LinksIndexing::Done));
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let chain = chain();
    send(&chain, ADA_KEY, &post(GENERAL, "m1", TASK, None));
    let run = || chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    let whole = THREAD_LINKS.all(&run()).unwrap();
    for row in &whole {
        THREAD_LINKS.remove(&run(), row);
    }
    moves::walked(run, crate::upgrade::MOVES);
    assert_eq!(THREAD_LINKS.all(&run()).unwrap(), whole);
}
