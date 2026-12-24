//! Who wrote at a place: each writer once, threads counted, whatever the number of messages, and a
//! deleted message counting for nobody.
use super::search::{ADA_KEY, chain, send};
use super::{ADA, BO, CY, GENERAL, MockHost, Talk, at, delete, post};
use crate::writers::WROTE;
use crate::{PageRequest, Posting, Principal, Query, Reply, Writer};

fn asked(after: Option<Vec<u8>>, limit: u64) -> Query {
    Query::Writers {
        at: at(GENERAL, None),
        page: PageRequest {
            after,
            limit: Some(limit),
        },
    }
}

fn wrote(who: Principal, first: u64) -> Writer {
    Writer { who, first }
}

fn everything_noted(talk: &Talk) {
    let ctx = talk.store.exec(MockHost::env(crate::PROGRAM));
    while !crate::writers::note_page(&ctx, 2).unwrap() {}
}

#[test]
fn each_writer_is_answered_once_with_its_first_standing_message() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&BO, "m1", "how about it?", None);
    talk.post(&ADA, "m2", "yes", Some(1));
    talk.post(&BO, "m3", "good", Some(1));
    talk.post(&CY, "m4", "me too", None);
    talk.ok(&CY, delete(4));
    let before = talk.ask(asked(None, 10));
    everything_noted(&talk);
    let after = talk.ask(asked(None, 10));
    assert_eq!(before, after, "read from the messages, then from the rows");
    let Reply::Writers(page) = after else {
        panic!("writers answer Writers");
    };
    assert_eq!(page.items, [wrote(ADA, 2), wrote(BO, 1)]);
    talk.ok(&BO, delete(1));
    let Reply::Writers(page) = talk.ask(asked(None, 10)) else {
        panic!("writers answer Writers");
    };
    assert_eq!(page.items, [wrote(ADA, 2), wrote(BO, 3)]);
}

#[test]
fn a_page_of_writers_reads_a_row_a_writer_however_much_each_wrote() {
    let mut talk = Talk::with_room(Posting::Anyone);
    for n in 0..30 {
        talk.post(&ADA, &format!("a{n}"), "again", None);
        talk.post(&BO, &format!("b{n}"), "and again", None);
    }
    everything_noted(&talk);
    talk.store.borrow_mut().work = ::program::Work::default();
    let Reply::Writers(first) = talk.ask(asked(None, 1)) else {
        panic!("writers answer Writers");
    };
    assert_eq!(first.items, [wrote(ADA, 1)]);
    assert!(talk.store.borrow().work.scanned <= 4);
    let Reply::Writers(second) = talk.ask(asked(first.next, 1)) else {
        panic!("writers answer Writers");
    };
    assert_eq!(second.items, [wrote(BO, 2)]);
    assert_eq!(second.next, None);
}

#[test]
fn the_messages_kept_before_are_noted_a_page_at_a_time() {
    let chain = chain();
    for n in 1..=3 {
        send(
            &chain,
            ADA_KEY,
            &post(GENERAL, &format!("m{n}"), "hi", None),
        );
    }
    let ctx = chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    let whole = WROTE.all(&ctx).unwrap();
    assert_eq!(whole.len(), 3);
    for row in &whole {
        WROTE.remove(&ctx, row);
    }
    assert!(!crate::writers::note_page(&ctx, 2).unwrap());
    assert_eq!(WROTE.all(&ctx).unwrap().len(), 2);
    assert!(crate::writers::note_page(&ctx, 2).unwrap());
    assert_eq!(WROTE.all(&ctx).unwrap(), whole);
}
