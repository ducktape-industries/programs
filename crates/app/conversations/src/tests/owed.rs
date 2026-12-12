//! Owed responses: a turn leaves its taker a line, which closes only by the taker's own Responded
//! where the message was said, EndedUnanswered, the message's deletion or its place closing.
use ::program::{MockChain, Origin};
use identity_contract::mock::Profiles as _;
use identity_contract::{Kind, Profile};

use super::rooms::open_on;
use super::{at, room};
use crate::{Address, Notice, Op, OwedResponse, PageRequest, Posting, Principal, Query, Reply};

const ADA: &[u8] = b"ada-key";
const SCOUT: &[u8] = b"scout-key";
const OTHER: &[u8] = b"other-key";
const GENERAL: &str = "general";

fn chain() -> MockChain {
    let mut chain = MockChain::default();
    chain.seat::<attribution::Attribution>(attribution::PROGRAM);
    chain.seat::<crate::Conversations>(crate::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.register(attribution::PROGRAM, 900);
    chain.register(crate::PROGRAM, 901);
    super::rooms::seat(&mut chain);
    chain.hold(ADA.to_vec(), 1);
    chain.profile(Profile {
        number: 1,
        name: "Ada".into(),
        kind: Kind::User,
    });
    for (key, number) in [(SCOUT, 4), (OTHER, 5)] {
        chain.hold(key.to_vec(), number);
        chain.profile(Profile {
            number,
            name: format!("Agent {number}"),
            kind: Kind::Program {
                script: None,
                manager: 1,
                category: identity_contract::Category::Agent,
                standing: identity_contract::Standing::Active,
            },
        });
    }
    open_general(&chain, Posting::Anyone);
    chain
}

fn open_general(chain: &MockChain, posting: Posting) {
    open_on(chain, GENERAL, super::open(posting), Principal::Account(1));
}

fn sends(chain: &MockChain, key: &[u8], op: &Op) -> bool {
    chain
        .submit(Origin::Signed(key.to_vec()), crate::PROGRAM, op)
        .is_ok()
}

fn say(chain: &MockChain, key: &[u8], id: &str, text: &str, thread: Option<u64>) {
    let op = Op::PostText {
        at: at(GENERAL, thread),
        message_id: id.into(),
        text: text.into(),
    };
    assert!(sends(chain, key, &op));
}

fn owed(chain: &MockChain, account: u64) -> Vec<OwedResponse> {
    let asked = Query::OwedResponses {
        account,
        page: PageRequest {
            after: None,
            limit: Some(50),
        },
    };
    let Reply::OwedResponses(page) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("OwedResponses answers its own reply")
    };
    page.items
}

fn misplaced(chain: &MockChain, account: u64, owed: Vec<u64>, at: Address) -> Vec<u64> {
    let asked = Query::Misplaced { account, owed, at };
    let Reply::Misplaced(ids) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("Misplaced answers its own reply")
    };
    ids
}

fn responded(owed: Vec<u64>, at: Option<Address>) -> Op {
    Op::Responded { owed, at }
}

fn only_line(chain: &MockChain, account: u64) -> OwedResponse {
    let mut lines = owed(chain, account);
    assert_eq!(lines.len(), 1, "{lines:?}");
    lines.remove(0)
}

#[test]
fn a_tag_owes_its_agent_an_answer_until_it_answers_where_it_was_called() {
    let chain = chain();
    say(&chain, ADA, "m1", "look at this <@4>", None);
    let line = only_line(&chain, 4);
    assert_eq!(line.at, at(GENERAL, None));
    assert_eq!(line.message_id, "m1");
    assert_eq!(line.author, Principal::Account(1));
    assert!(owed(&chain, 5).is_empty());
    assert!(owed(&chain, 1).is_empty());

    let in_its_thread = at(GENERAL, Some(line.seq));
    assert!(misplaced(&chain, 4, vec![line.id], in_its_thread.clone()).is_empty());
    assert!(misplaced(&chain, 4, vec![line.id], at(GENERAL, None)).is_empty());

    say(&chain, SCOUT, "a1", "on it", Some(line.seq));
    assert_eq!(only_line(&chain, 4).id, line.id);

    assert!(sends(
        &chain,
        SCOUT,
        &responded(vec![line.id], Some(in_its_thread))
    ));
    assert!(owed(&chain, 4).is_empty());
}

#[test]
fn an_answer_anywhere_but_the_calls_discussion_is_refused_and_closes_nothing() {
    let chain = chain();
    say(&chain, ADA, "m1", "first", None);
    say(&chain, ADA, "m2", "second", None);
    let first = owed_seq(&chain, "m1");
    let second = owed_seq(&chain, "m2");
    say(&chain, ADA, "r1", "and this <@4>", Some(first));
    let line = only_line(&chain, 4);
    assert_eq!(line.at, at(GENERAL, Some(first)));

    assert_eq!(
        misplaced(&chain, 4, vec![line.id], at(GENERAL, None)),
        [line.id]
    );
    assert_eq!(
        misplaced(&chain, 4, vec![line.id], at(GENERAL, Some(second))),
        [line.id]
    );
    assert!(misplaced(&chain, 4, vec![line.id], at(GENERAL, Some(first))).is_empty());

    assert!(!sends(
        &chain,
        SCOUT,
        &responded(vec![line.id], Some(at(GENERAL, None)))
    ));
    assert_eq!(only_line(&chain, 4).id, line.id);
}

fn owed_seq(chain: &MockChain, message_id: &str) -> u64 {
    let asked = Query::MessageById {
        message_id: message_id.into(),
    };
    let Reply::Message(Some(row)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("{message_id} is kept")
    };
    row.seq
}

#[test]
fn only_the_account_that_owes_a_line_closes_it() {
    let chain = chain();
    say(&chain, ADA, "m1", "look at this <@4>", None);
    let line = only_line(&chain, 4);

    assert!(sends(&chain, OTHER, &responded(vec![line.id], None)));
    assert!(sends(&chain, OTHER, &Op::EndedUnanswered { owed: line.id }));
    assert_eq!(only_line(&chain, 4).id, line.id);

    assert!(sends(&chain, SCOUT, &responded(vec![line.id], None)));
    assert!(owed(&chain, 4).is_empty());
}

#[test]
fn ending_a_line_unanswered_says_so_in_its_discussion_and_owes_nothing_new() {
    let chain = chain();
    say(&chain, ADA, "m1", "look at this <@4>", None);
    let line = only_line(&chain, 4);

    assert!(sends(&chain, SCOUT, &Op::EndedUnanswered { owed: line.id }));
    assert!(owed(&chain, 4).is_empty());
    assert!(owed(&chain, 1).is_empty());

    let asked = Query::MessageById {
        message_id: mark(line.id),
    };
    let Reply::Message(Some(notice)) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("the notice is written")
    };
    assert_eq!(notice.thread, Some(line.seq));
    assert_eq!(notice.author, Principal::Account(4));
    assert!(notice.notice().is_some());
}

#[test]
fn a_line_ended_where_its_agent_may_no_longer_post_closes_without_a_notice() {
    let chain = chain();
    say(&chain, ADA, "m1", "look at this <@4>", None);
    let line = only_line(&chain, 4);
    open_general(&chain, Posting::Asked);
    only_line(&chain, 4);

    assert!(sends(&chain, SCOUT, &Op::EndedUnanswered { owed: line.id }));
    assert!(owed(&chain, 4).is_empty());
    let asked = Query::MessageById {
        message_id: mark(line.id),
    };
    let Reply::Message(written) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("MessageById answers a message")
    };
    assert!(written.is_none(), "{written:?}");
}

#[test]
fn a_notice_owes_nothing() {
    let chain = chain();
    let notify = Op::Notify {
        at: at(GENERAL, None),
        message_id: "n1".into(),
        notice: Notice {
            kind: "pod".into(),
            group: "builds-1".into(),
            subject: "pod builds-1".into(),
            link: None,
            status: crate::message::Status::Failed,
            detail: String::new(),
            concerns: vec![4],
        },
        by: None,
        text: Some("<@4>".into()),
    };
    assert!(sends(&chain, ADA, &notify));
    assert!(owed(&chain, 4).is_empty());
}

#[test]
fn a_deleted_call_and_a_closed_place_close_their_lines() {
    let chain = chain();
    say(&chain, ADA, "m1", "look at this <@4>", None);
    let line = only_line(&chain, 4);
    let delete = Op::Delete {
        resource: room(GENERAL),
        seq: line.seq,
    };
    assert!(sends(&chain, ADA, &delete));
    assert!(owed(&chain, 4).is_empty());

    say(&chain, ADA, "m2", "and this <@4>", None);
    only_line(&chain, 4);
    open_general(&chain, Posting::Closed);
    assert!(owed(&chain, 4).is_empty());
}

fn mark(id: u64) -> String {
    crate::namespace::id(crate::PROGRAM, &format!("ended-unanswered-4-{id}"))
}

fn reached(chain: &MockChain, message_id: String) -> Vec<u64> {
    let asked = Query::Reached {
        message_id,
        page: PageRequest {
            after: None,
            limit: Some(50),
        },
    };
    let Reply::Reached(page) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("Reached answers its own reply")
    };
    page.items
}

#[test]
fn ending_a_line_unanswered_between_two_agents_passes_the_turn_to_neither() {
    let chain = chain();
    let direct = super::rooms::dm_on(&chain, 5, 4);
    let op = Op::PostText {
        at: at(&direct, None),
        message_id: "d1".into(),
        text: "over to you".into(),
    };
    assert!(sends(&chain, OTHER, &op));
    let line = only_line(&chain, 4);

    assert!(sends(&chain, SCOUT, &Op::EndedUnanswered { owed: line.id }));
    assert!(owed(&chain, 4).is_empty());
    assert!(owed(&chain, 5).is_empty());
    assert!(reached(&chain, mark(line.id)).is_empty());
}

#[test]
fn the_mark_holds_an_id_no_sender_can_take_first() {
    let chain = chain();
    say(&chain, ADA, "m1", "look at this <@4>", None);
    let line = only_line(&chain, 4);
    let squat = Op::PostText {
        at: at(GENERAL, None),
        message_id: mark(line.id),
        text: "mine first".into(),
    };
    assert!(!sends(&chain, ADA, &squat));
    assert!(sends(&chain, SCOUT, &Op::EndedUnanswered { owed: line.id }));
    assert!(owed(&chain, 4).is_empty());
}

fn owed_for(chain: &MockChain, account: u64, message_id: &str) -> Option<OwedResponse> {
    let asked = Query::OwedFor {
        account,
        message_id: message_id.into(),
    };
    let Reply::Owed(owed) = chain.query(crate::PROGRAM, &asked).unwrap() else {
        panic!("OwedFor answers its own reply")
    };
    owed
}

#[test]
fn the_line_a_message_left_is_found_by_its_message_id_while_it_is_open() {
    let chain = chain();
    say(&chain, ADA, "m1", "look at this <@4>", None);
    let line = only_line(&chain, 4);
    assert_eq!(owed_for(&chain, 4, "m1"), Some(line.clone()));
    assert_eq!(owed_for(&chain, 5, "m1"), None);
    assert_eq!(owed_for(&chain, 4, "nothing"), None);
    assert!(sends(&chain, SCOUT, &responded(vec![line.id], None)));
    assert_eq!(owed_for(&chain, 4, "m1"), None);
}
