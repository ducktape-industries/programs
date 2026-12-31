//! Who spoke last in a thread or at a part, and the posts started at a top level: no reply, no
//! notice and no deleted message is one, and an upgrade notes both for the messages kept before.
use ::program::Program as _;

use super::search::{ADA_KEY, chain, send};
use super::*;
use crate::started::STARTED;
use crate::state::{SPOKEN, SPOKEN_BY_TIP};

fn started(talk: &Talk, at: Address, after: u64, before: Option<u64>, limit: u64) -> Vec<u64> {
    let asked = Query::Started {
        at,
        after,
        before,
        limit,
    };
    let Reply::Started(started) = talk.ask(asked) else {
        panic!("the posts started at a place")
    };
    started
}

fn spoken(talk: &Talk, at: Address) -> (Option<u64>, Vec<(Option<u64>, u64)>) {
    let asked = Query::Speakers {
        at,
        page: PageRequest::first(10),
    };
    let Reply::Speakers(said) = talk.ask(asked) else {
        panic!("who spoke at a place")
    };
    let said = said.read().expect("this build reads what it wrote");
    let speakers = said.speakers.items.into_iter();
    let newest = speakers.map(|speaker| (speaker.account, speaker.seq));
    (said.opened, newest.collect())
}

fn at_block(id: &str) -> Address {
    Address::at(room(GENERAL), vec![Part::new("block", id)])
}

pub(super) fn on_block(id: &str, message: &str) -> Op {
    Op::Post {
        at: at_block(id),
        message_id: message.into(),
        blocks: parse_message("on the block"),
        in_timeline: false,
    }
}

pub(super) fn noticed(message: &str) -> Op {
    Op::Notify {
        at: Address::of(room(GENERAL)),
        message_id: message.into(),
        notice: crate::Notice {
            kind: "task".into(),
            group: message.into(),
            subject: "a task".into(),
            link: None,
            status: crate::message::Status::Note,
            detail: String::new(),
            concerns: Vec::new(),
        },
        by: None,
        text: None,
    }
}

#[test]
fn a_top_level_starts_with_its_own_posts_alone_and_a_deleted_one_no_more() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let top = || Address::of(room(GENERAL));
    talk.post(&BO, "m1", "first", None);
    talk.post(&CY, "m2", "a reply", Some(1));
    talk.post(&BO, "m3", "second", None);
    talk.ok(&BO, noticed("m4"));
    talk.ok(&BO, on_block("5", "m5"));
    talk.post(&CY, "m6", "third", None);
    assert_eq!(started(&talk, top(), 0, None, 10), [6, 3, 1]);
    assert_eq!(started(&talk, top(), 0, None, 2), [6, 3]);
    assert_eq!(started(&talk, top(), 1, None, 10), [6, 3]);
    assert_eq!(started(&talk, top(), 1, Some(6), 10), [3]);
    assert!(started(&talk, top(), 6, None, 10).is_empty());
    assert!(started(&talk, top(), 6, Some(3), 10).is_empty());
    assert_eq!(started(&talk, at_block("5"), 0, None, 10), [5]);
    talk.ok(&BO, delete(3));
    assert_eq!(started(&talk, top(), 0, None, 10), [6, 1]);
}

#[test]
fn a_thread_names_its_opening_and_each_speakers_newest_word_in_it() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "m1", "how about it?", None);
    talk.post(&BO, "m2", "yes", Some(1));
    talk.post(&CY, "m3", "no", Some(1));
    talk.post(&BO, "m4", "still yes", Some(1));
    let in_thread = (Some(1), vec![(Some(2), 4), (Some(3), 3)]);
    assert_eq!(spoken(&talk, at(GENERAL, Some(1))), in_thread);
    assert_eq!(spoken(&talk, at(GENERAL, Some(4))), in_thread);
}

#[test]
fn a_part_opens_with_its_oldest_message_and_one_nobody_spoke_at_with_none() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&BO, "m1", "on the room", None);
    talk.ok(&BO, on_block("5", "m2"));
    talk.ok(&CY, on_block("5", "m3"));
    let at_five = (Some(2), vec![(Some(3), 3), (Some(2), 2)]);
    assert_eq!(spoken(&talk, at_block("5")), at_five);
    assert_eq!(spoken(&talk, at_block("6")), (None, Vec::new()));
}

#[test]
fn a_threads_posts_are_not_started_at_it() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&BO, "m1", "first", None);
    let of_a_thread = Query::Started {
        at: at(GENERAL, Some(1)),
        after: 0,
        before: None,
        limit: 5,
    };
    assert!(crate::Conversations::query(&talk.reads(), of_a_thread).is_err());
}

#[test]
fn an_upgrade_notes_who_spoke_and_what_started_for_the_messages_kept_before() {
    let chain = chain();
    send(&chain, ADA_KEY, &post(GENERAL, "m1", "first", None));
    send(&chain, ADA_KEY, &post(GENERAL, "m2", "a reply", Some(1)));
    send(&chain, ADA_KEY, &post(GENERAL, "m3", "second", None));
    let run = || chain.host(crate::PROGRAM).exec(chain.env(crate::PROGRAM));
    let kept = || {
        let ctx = run();
        let spoken = SPOKEN.all(&ctx).unwrap();
        let by_tip = SPOKEN_BY_TIP.all(&ctx).unwrap();
        (spoken, by_tip, STARTED.all(&ctx).unwrap())
    };
    let whole = kept();
    assert_eq!(whole.2.len(), 2);
    for (key, _) in &whole.0 {
        SPOKEN.remove(&run(), key);
    }
    for key in &whole.1 {
        SPOKEN_BY_TIP.remove(&run(), key);
    }
    for key in &whole.2 {
        STARTED.remove(&run(), key);
    }
    moves::walked(run, crate::upgrade::MOVES);
    assert_eq!(kept(), whole);
}
