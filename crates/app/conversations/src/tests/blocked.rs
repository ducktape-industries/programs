//! A row by an author its reader blocks is left out of that reader's answers and lights nothing
//! for them, and stays for everyone else.
use ::program::{MockHost, Program as _};
use identity_contract::mock::{HostIdentity as _, Roster};

use super::{ADA, BO, CY, GENERAL, Talk, at, room, roster, signer};
use crate::{Posting, Principal, Query, ReadPosition, Reply};
use store::PageRequest;

pub(super) fn blocks(talk: &Talk, blocks: &[(u64, u64)]) {
    let people = Roster {
        keys: (1u64..=3).map(|n| (n.to_be_bytes().to_vec(), n)).collect(),
        profiles: roster().into_iter().map(|p| (p.number, p)).collect(),
    };
    talk.store.moderated_identity(people, blocks, &[]);
}

fn room_of_bo() -> Talk {
    let mut talk = Talk::with_room(Posting::Anyone);
    blocks(&talk, &[]);
    talk.seat(GENERAL, &BO, true);
    talk
}

fn bo_blocks_ada() -> Talk {
    let talk = room_of_bo();
    blocks(&talk, &[(2, 1)]);
    talk
}

pub(super) fn ask_as(talk: &Talk, who: &Principal, query: Query) -> Reply {
    let reads = talk.store.query(talk.env(signer(who), None));
    crate::Conversations::query(&reads, query).unwrap()
}

fn roots(talk: &Talk, who: &Principal, page: PageRequest) -> Vec<String> {
    let asked = Query::Roots {
        at: at(GENERAL, None),
        viewer: vec![],
        page,
    };
    match ask_as(talk, who, asked) {
        Reply::Roots(page) => page.items.into_iter().map(|row| row.message_id).collect(),
        other => panic!("Roots answers roots: {other:?}"),
    }
}

fn unread(talk: &Talk, who: &Principal) -> bool {
    unread_past(talk, who, 0)
}

fn unread_past(talk: &Talk, who: &Principal, seq: u64) -> bool {
    let asked = Query::Unread {
        places: vec![(at(GENERAL, None), ReadPosition::at(seq))],
    };
    match ask_as(talk, who, asked) {
        Reply::Unread(lit) => lit[0],
        other => panic!("Unread answers one bool a place: {other:?}"),
    }
}

#[test]
fn a_blocked_authors_rows_leave_the_blockers_reads_alone() {
    let mut talk = bo_blocks_ada();
    talk.post(&CY, "c1", "hello plan", None);
    talk.post(&ADA, "a1", "a plan", None);
    talk.post(&ADA, "a2", "a reply", Some(1));
    talk.post(&CY, "c2", "another reply", Some(1));
    assert_eq!(roots(&talk, &BO, PageRequest::every()), ["c1"]);
    assert_eq!(roots(&talk, &CY, PageRequest::every()), ["a1", "c1"]);

    let thread = |who| {
        let asked = Query::Thread {
            resource: room(GENERAL),
            root_seq: 1,
            viewer: vec![],
            page: PageRequest::every(),
        };
        match ask_as(&talk, who, asked) {
            Reply::Thread { replies, .. } => {
                let ids = replies.items.into_iter().map(|row| row.message_id);
                ids.collect::<Vec<_>>()
            }
            other => panic!("Thread answers a thread: {other:?}"),
        }
    };
    assert_eq!(thread(&BO), ["c2"]);
    assert_eq!(thread(&CY), ["a2", "c2"]);

    let found = |who| {
        let asked = Query::TextSearch {
            text: "plan".into(),
            viewer: vec![],
            resource: None,
            page: PageRequest::every(),
        };
        match ask_as(&talk, who, asked) {
            Reply::TextHits(page) => page.items.len(),
            other => panic!("a search answers hits: {other:?}"),
        }
    };
    assert_eq!((found(&BO), found(&CY)), (1, 2));

    let by_id = Query::MessageById {
        message_id: "a1".into(),
    };
    assert_eq!(ask_as(&talk, &BO, by_id.clone()), Reply::Message(None));
    assert_ne!(ask_as(&talk, &CY, by_id), Reply::Message(None));
}

#[test]
fn a_page_answers_what_it_read_and_goes_on_past_blocked_rows() {
    let mut talk = bo_blocks_ada();
    talk.post(&CY, "c1", "first", None);
    for id in ["a1", "a2", "a3"] {
        talk.post(&ADA, id, "again", None);
    }
    let between = Query::RootsBetween {
        at: at(GENERAL, None),
        viewer: vec![],
        from: 0,
        before: None,
        limit: 2,
    };
    let Reply::Roots(newest) = ask_as(&talk, &BO, between) else {
        panic!("a range of roots answers roots");
    };
    assert!(newest.items.is_empty());
    assert!(newest.next.is_some(), "older messages remain");
    let older = PageRequest {
        after: newest.next,
        limit: Some(2),
    };
    assert_eq!(roots(&talk, &BO, older), ["c1"]);
}

#[test]
fn a_threads_newest_replies_leave_a_blocked_author_out_and_go_on_past_them() {
    let mut talk = bo_blocks_ada();
    talk.post(&CY, "c1", "question", None);
    talk.post(&CY, "c2", "answer", Some(1));
    for id in ["a1", "a2"] {
        talk.post(&ADA, id, "again", Some(1));
    }
    let read = |who: &Principal, page: PageRequest| {
        let asked = Query::RepliesBetween {
            resource: room(GENERAL),
            root_seq: 1,
            viewer: vec![],
            from: 0,
            before: None,
            page,
        };
        match ask_as(&talk, who, asked) {
            Reply::Thread { replies, .. } => {
                let ids = replies.items.into_iter().map(|row| row.message_id);
                (ids.collect::<Vec<_>>(), replies.next)
            }
            other => panic!("a thread answers a thread: {other:?}"),
        }
    };
    let (newest, next) = read(&BO, PageRequest::first(2));
    assert!(newest.is_empty(), "{newest:?}");
    assert!(next.is_some(), "an older reply remains");
    let older = PageRequest {
        after: next,
        limit: Some(2),
    };
    assert_eq!(read(&BO, older), (vec!["c2".to_owned()], None));
    assert_eq!(read(&CY, PageRequest::first(2)).0, ["a2", "a1"]);
}

#[test]
fn a_blocked_authors_post_lights_nothing_for_the_blocker() {
    let mut talk = bo_blocks_ada();
    talk.post(&ADA, "a1", "hello", None);
    assert!(!unread(&talk, &BO));
    talk.post(&CY, "c1", "hello", None);
    talk.post(&ADA, "a2", "hello", None);
    assert!(unread(&talk, &BO), "CY's post under ADA's still lights");
    assert!(!unread_past(&talk, &BO, 2), "nothing of CY's is newer");
}

#[test]
fn a_block_puts_out_what_the_blocked_author_had_lit() {
    let mut talk = room_of_bo();
    talk.post(&CY, "c1", "hello", None);
    talk.post(&ADA, "a1", "hello", None);
    assert!(unread_past(&talk, &BO, 1));
    blocks(&talk, &[(2, 1)]);
    assert!(!unread_past(&talk, &BO, 1));
    blocks(&talk, &[]);
    assert!(unread_past(&talk, &BO, 1), "unblocked, it lights again");
}

#[test]
fn a_thread_is_read_to_the_newest_reply_its_reader_is_shown() {
    let mut talk = room_of_bo();
    talk.post(&BO, "b1", "a question", None);
    talk.post(&CY, "c1", "an answer", Some(1));
    talk.post(&ADA, "a1", "another", Some(1));
    talk.post(&ADA, "a2", "and another", Some(1));
    assert!(unread_past(&talk, &BO, 2));
    blocks(&talk, &[(2, 1)]);
    assert!(
        !unread_past(&talk, &BO, 2),
        "CY's answer is the newest shown"
    );
    blocks(&talk, &[]);
    talk.post(&CY, "c2", "a topic", None);
    talk.post(&ADA, "a3", "on it", Some(5));
    let threads = |talk: &Talk, who: &Principal| {
        let asked = Query::Roots {
            at: at(GENERAL, None),
            viewer: vec![],
            page: PageRequest::every(),
        };
        let Reply::Roots(page) = ask_as(talk, who, asked) else {
            panic!("Roots answers roots");
        };
        let thread = |row: crate::MsgRow| (row.seq, row.last_reply_seq, row.reply_count);
        page.items.into_iter().map(thread).collect::<Vec<_>>()
    };
    let everyone = [(5, Some(6), 1), (1, Some(4), 3)];
    assert_eq!(threads(&talk, &BO), everyone);
    blocks(&talk, &[(2, 1)]);
    assert_eq!(threads(&talk, &BO), [(5, None, 1), (1, Some(2), 3)]);
    assert_eq!(threads(&talk, &CY), everyone);
}

#[test]
fn a_blocked_authors_reply_leaves_the_threads_first_message_unread() {
    let mut talk = Talk::with_room(Posting::Anyone);
    blocks(&talk, &[(2, 1)]);
    talk.post(&CY, "c1", "<@2> look", None);
    assert!(unread(&talk, &BO), "a mention reaches who follows nothing");
    talk.post(&ADA, "a1", "on it", Some(1));
    assert!(unread(&talk, &BO), "CY's mention is still unread");
    assert!(!unread_past(&talk, &BO, 1), "and read, it is out");
}

#[test]
fn an_answer_with_no_message_asks_identity_nothing() {
    let host = MockHost::default();
    let ask = |query: Query| {
        let env = MockHost::env(crate::PROGRAM).signed(vec![2], Some(2));
        crate::Conversations::query(&host.query(env), query)
            .expect("answered on a network that runs no identity")
    };
    let program = "rooms".to_owned();
    assert_eq!(
        ask(Query::KeptAs {
            program: program.clone()
        }),
        Reply::KeptAs(program)
    );
    let message_id = "none".to_owned();
    assert_eq!(ask(Query::MessageById { message_id }), Reply::Message(None));
}
