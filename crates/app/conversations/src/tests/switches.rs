//! A program's switches over its resources' conversations: with Threads off every way a thread
//! reply comes is refused, with NotifyParent on a new message at a part leaves one activity notice
//! one part above it, and a program that turned neither keeps the behaviour from before.
use messaging_trait::Messaging;

use super::*;
use crate::message::Status;
use crate::{Block, Carried, Conversations, MsgRow, Notice, Switch};

const DEFAULTS: [(Switch, bool); 2] = [(Switch::NotifyParent, false), (Switch::Threads, true)];

fn part(parts: &[(&str, &str)]) -> Address {
    let anchor = parts.iter().map(|(kind, id)| Part::new(kind, id)).collect();
    Address::at(room(GENERAL), anchor)
}

fn block(id: &str) -> Address {
    part(&[("block", id)])
}

fn under(at: &Address, root: u64) -> Address {
    let mut anchor = at.anchor.clone();
    anchor.push(Part::new(MESSAGE, &root.to_string()));
    Address::at(at.resource.clone(), anchor)
}

fn post_at(at: Address, id: &str) -> Op {
    Op::Post {
        at,
        message_id: id.into(),
        blocks: parse_message(id),
        in_timeline: false,
    }
}

fn notice() -> Notice {
    Notice {
        kind: "build".into(),
        group: "build-1".into(),
        subject: "Build".into(),
        link: None,
        status: Status::Passed,
        detail: String::new(),
        concerns: Vec::new(),
    }
}

pub(super) fn notify_at(at: Address, id: &str) -> Op {
    Op::Notify {
        at,
        message_id: id.into(),
        notice: notice(),
        by: None,
        text: None,
    }
}

fn switches(talk: &Talk, program: &str) -> Vec<(Switch, bool)> {
    let Reply::Switches(switches) = talk.ask(Query::Switches {
        program: program.into(),
    }) else {
        panic!("Switches answers each switch");
    };
    switches
}

fn timeline(talk: &Talk, at: Address) -> Vec<MsgRow> {
    let Reply::Roots(page) = talk.ask(Query::Roots {
        at,
        viewer: vec![],
        page: PageRequest::every(),
    }) else {
        panic!("Roots answers a page");
    };
    page.items
}

fn seqs(rows: &[MsgRow]) -> Vec<u64> {
    rows.iter().map(|row| row.seq).collect()
}

fn turn(talk: &mut Talk, switch: Switch, on: bool) {
    talk.ok(&ROOM_PROGRAM, Op::Switch { switch, on });
}

fn activity(row: &MsgRow) -> &Notice {
    match row.blocks.as_slice() {
        [Block::Notice(notice)] => notice,
        other => panic!("an activity row is one notice, not {other:?}"),
    }
}

fn link_of(at: &Address, seq: u64) -> String {
    let path = crate::link::path(at, Some(seq));
    let segments: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::path(crate::PROGRAM, &segments).expect("a message's link")
}

#[test]
fn a_program_that_turned_no_switch_keeps_the_behaviour_from_before() {
    let mut talk = Talk::with_room(Posting::Anyone);
    assert_eq!(switches(&talk, ROOMS), DEFAULTS);
    talk.ok(&BO, post_at(block("5"), "five"));
    talk.ok(&CY, post_at(under(&block("5"), 1), "under-five"));
    talk.post(&ADA, "top", "on the room", None);
    talk.post(&BO, "answer", "in a thread", Some(3));
    assert_eq!(seqs(&timeline(&talk, Address::of(room(GENERAL)))), vec![3]);
    assert_eq!(seqs(&timeline(&talk, block("5"))), vec![1]);
    assert_eq!(talk.message(3).reply_count, 1);
}

#[test]
fn a_switch_is_its_sending_programs_own_and_never_a_signers() {
    let mut talk = Talk::with_room(Posting::Anyone);
    let threads_off = Op::Switch {
        switch: Switch::Threads,
        on: false,
    };
    assert_eq!(talk.refused(&ADA, threads_off.clone()), code::UNAUTHORIZED);
    assert_eq!(switches(&talk, ROOMS), DEFAULTS);
    talk.ok(&FORGE, threads_off);
    assert_eq!(
        switches(&talk, "forge"),
        [(Switch::NotifyParent, false), (Switch::Threads, false)]
    );
    assert_eq!(switches(&talk, ROOMS), DEFAULTS);
    turn(&mut talk, Switch::NotifyParent, true);
    assert_eq!(
        switches(&talk, ROOMS),
        [(Switch::NotifyParent, true), (Switch::Threads, true)]
    );
    turn(&mut talk, Switch::NotifyParent, false);
    assert_eq!(switches(&talk, ROOMS), DEFAULTS);
}

#[test]
fn with_threads_off_a_thread_reply_is_refused_however_it_comes() {
    let mut talk = Talk::with_room(Posting::Anyone);
    talk.post(&ADA, "root", "a root", None);
    talk.ok(&BO, post_at(block("5"), "comment"));
    turn(&mut talk, Switch::Threads, false);
    let relay = |write| Op::Relay {
        resource: room(GENERAL),
        author: CY,
        write,
    };
    let replies = [
        (BO, post(GENERAL, "r1", "in a thread", Some(1))),
        (
            BO,
            Op::PostText {
                at: at(GENERAL, Some(1)),
                message_id: "r2".into(),
                text: "in a thread".into(),
            },
        ),
        (CY, post_at(under(&block("5"), 2), "r3")),
        (ROOM_PROGRAM, notify_at(at(GENERAL, Some(1)), "r4")),
        (
            ROOM_PROGRAM,
            relay(Carried::Post {
                thread: Some("root".into()),
                message_id: "r5".into(),
                blocks: parse_message("relayed"),
            }),
        ),
        (
            ROOM_PROGRAM,
            relay(Carried::Notify {
                thread: Some("root".into()),
                message_id: "r6".into(),
                notice: notice(),
                text: None,
            }),
        ),
    ];
    for (who, reply) in replies {
        assert_eq!(
            talk.refused(&who, reply.clone()),
            code::INVALID_INPUT,
            "{reply:?}"
        );
    }
    assert_eq!(talk.message(1).reply_count, 0);
    talk.post(&BO, "top", "at the top", None);
    talk.ok(&CY, post_at(block("5"), "another"));
    talk.ok(&ROOM_PROGRAM, notify_at(block("5"), "noticed"));
    assert_eq!(seqs(&timeline(&talk, block("5"))), vec![5, 4, 2]);
}

#[test]
fn a_message_at_a_part_is_told_among_the_five_around_its_number_one_part_above() {
    let mut talk = Talk::with_room(Posting::Anyone);
    turn(&mut talk, Switch::NotifyParent, true);
    for n in 0..4 {
        talk.post(&ADA, &format!("before-{n}"), "on the room", None);
    }
    talk.ok(&BO, post_at(block("5"), "comment"));
    for n in 0..4 {
        talk.post(&ADA, &format!("after-{n}"), "on the room", None);
    }
    let above = Address::of(room(GENERAL));
    let page = PageRequest::first(5);
    let around =
        <Conversations as Messaging>::messages(&talk.reads(), above, Some(5), None, page).unwrap();
    let links = around.items.iter().map(|said| said.notice()?.link.clone());
    let told: Vec<String> = links.flatten().collect();
    assert_eq!(told, [link_of(&block("5"), 5)]);
}

#[test]
fn with_notify_parent_on_a_message_at_a_part_leaves_one_activity_notice_one_part_above() {
    let mut talk = Talk::with_room(Posting::Anyone);
    turn(&mut talk, Switch::NotifyParent, true);
    talk.post(&ADA, "top", "on the room", None);
    talk.post(&CY, "answer", "in a thread", Some(1));
    talk.ok(&BO, post_at(block("5"), "comment"));
    talk.ok(&ROOM_PROGRAM, notify_at(block("6"), "noticed"));
    let room_rows = timeline(&talk, Address::of(room(GENERAL)));
    assert_eq!(seqs(&room_rows), vec![6, 4, 1]);
    let (noticed, commented) = (&room_rows[0], &room_rows[1]);
    assert_eq!(commented.author, BO);
    assert_eq!(commented.thread, None);
    let said = activity(commented);
    assert_eq!(said.kind, "activity");
    assert_eq!(said.status, Status::Note);
    assert!(said.subject.is_empty());
    let link = link_of(&block("5"), 3);
    assert_eq!(crate::notice_text(said), link);
    assert!(said.concerns.is_empty());
    assert_eq!(said.link, Some(link_of(&block("5"), 3)));
    assert_eq!(noticed.author, ROOM_PROGRAM);
    assert_eq!(activity(noticed).link, Some(link_of(&block("6"), 5)));
    assert_eq!(seqs(&timeline(&talk, block("5"))), vec![3]);

    let deep = part(&[("block", "7"), ("cell", "1")]);
    talk.ok(&CY, post_at(deep.clone(), "deep"));
    assert_eq!(seqs(&timeline(&talk, deep.clone())), vec![7]);
    let one_part_above = timeline(&talk, block("7"));
    assert_eq!(seqs(&one_part_above), vec![8]);
    assert_eq!(activity(&one_part_above[0]).link, Some(link_of(&deep, 7)));
    assert_eq!(
        seqs(&timeline(&talk, Address::of(room(GENERAL)))),
        vec![6, 4, 1]
    );
}
