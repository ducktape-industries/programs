//! Who replied in a thread: each person once, by their first reply that is no notice, the same
//! before the replies kept earlier are noted as after, and read a row a person.
use super::{ADA, BO, CY, GENERAL, MockHost, Talk, at, key, room};
use crate::message::Status;
use crate::repliers::{NOTED, REPLIED};
use crate::{MsgRow, Notice, Op, Posting, Principal, Query, Reply};

fn asked(talk: &Talk, roots: &[u64]) -> Vec<(u64, Vec<(Principal, u64)>)> {
    let question = Query::Repliers {
        resource: room(GENERAL),
        roots: roots.to_vec(),
    };
    let Reply::Repliers(answered) = talk.ask(question) else {
        panic!("Repliers answers Repliers");
    };
    let named = |rows: Vec<MsgRow>| rows.into_iter().map(|row| (row.author, row.seq)).collect();
    (answered.into_iter())
        .map(|(root, rows)| (root, named(rows)))
        .collect()
}

fn everything_noted(talk: &Talk) {
    let ctx = talk.store.exec(MockHost::env(crate::PROGRAM));
    while !crate::repliers::note_page(&ctx, 2).unwrap() {}
}

fn a_thread_between_two() -> Talk {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "root", "who knows?", None);
    talk.post(&CY, "aside", "another matter", None);
    talk.post(&BO, "b1", "I do, <@3>", Some(1));
    talk.post(&ADA, "a1", "tell me", Some(1));
    talk.post(&BO, "b2", "well", Some(1));
    talk.post(&CY, "c1", "elsewhere", Some(2));
    talk
}

#[test]
fn each_replier_is_answered_once_by_their_first_reply() {
    let talk = a_thread_between_two();
    let expected = [(1, vec![(BO, 3), (ADA, 4)]), (2, vec![(CY, 6)])];
    let ctx = talk.store.exec(MockHost::env(crate::PROGRAM));
    let noted = REPLIED.all(&ctx).unwrap();
    assert_eq!(asked(&talk, &[1, 2]), expected, "read from the thread");
    everything_noted(&talk);
    assert!(NOTED.whole(&ctx).unwrap());
    assert_eq!(asked(&talk, &[1, 2]), expected, "read from the rows");
    assert_eq!(REPLIED.all(&ctx).unwrap(), noted);
}

#[test]
fn a_notice_in_a_thread_makes_no_replier() {
    let mut talk = a_thread_between_two();
    let notice = Notice {
        kind: "build".into(),
        group: "build-1".into(),
        subject: "Build".into(),
        link: None,
        status: Status::Passed,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let put = Op::Notify {
        at: at(GENERAL, Some(1)),
        message_id: "n1".into(),
        notice,
        by: None,
        text: None,
    };
    talk.ok(&CY, put);
    let expected = [(1, vec![(BO, 3), (ADA, 4)])];
    assert_eq!(asked(&talk, &[1]), expected, "read from the thread");
    everything_noted(&talk);
    assert_eq!(asked(&talk, &[1]), expected, "read from the rows");
}

#[test]
fn a_thread_of_any_length_reads_a_row_a_replier() {
    let mut talk = a_thread_between_two();
    everything_noted(&talk);
    let rows_read = |talk: &Talk| {
        talk.store.borrow_mut().work = ::program::Work::default();
        assert_eq!(asked(talk, &[1]), [(1, vec![(BO, 3), (ADA, 4)])]);
        let work = talk.store.borrow().work;
        work.gets + work.scanned
    };
    let short = rows_read(&talk);
    for n in 0..40 {
        talk.post(&BO, &format!("more-{n}"), "and more", Some(1));
    }
    assert_eq!(rows_read(&talk), short);
}

#[test]
fn the_replies_kept_before_are_noted_a_page_at_a_time() {
    let talk = a_thread_between_two();
    let ctx = talk.store.exec(MockHost::env(crate::PROGRAM));
    let whole = REPLIED.all(&ctx).unwrap();
    assert_eq!(whole.len(), 3);
    for (replier, _) in &whole {
        assert_eq!(replier.0, key(GENERAL));
        REPLIED.remove(&ctx, replier);
    }
    everything_noted(&talk);
    assert_eq!(REPLIED.all(&ctx).unwrap(), whole);
}
