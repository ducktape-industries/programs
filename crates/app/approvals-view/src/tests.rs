//! The approval card against a fake host: a signer's verbs send the request's op and then Ran
//! in order, a refused op stops before Ran, and an answered request wears its badge alone. The
//! reader's lists are in `tests/lists.rs`.
use std::cell::RefCell;
use std::rc::Rc;

use approvals::{Answer, Answered, Approval, LinkOp, Query, Reply, State, Target, Tone};
use view::methods::{Description, Field, HostRoute, HostSession, ProgramDescribe, Session, Value};
use view::prelude::{Query as Asked, Submit};
use view::testing::TestAppContext;

use super::*;

mod lists;

const ASKER: u64 = 21;
const ORTHORY: u64 = 15;
fn archive() -> Vec<u8> {
    abi::encode(&::chat::Op::SetChannelArchived {
        channel_id: "builds".into(),
        archived: true,
    })
}

fn request(state: State, answers: Vec<Answer>) -> Approval {
    Approval {
        n: 3,
        asker: ASKER,
        target: Target::Op {
            program: ::chat::PROGRAM.into(),
            payload: archive(),
        },
        why: "Archive the old build room".into(),
        signers: vec![ORTHORY],
        height: 1,
        state,
        answers,
    }
}

fn sends(n: u64) -> Vec<LinkAction> {
    let here = |op: approvals::Op| LinkOp {
        program: approvals::PROGRAM.into(),
        op: abi::encode(&op),
    };
    vec![
        LinkAction {
            label: "Approve".into(),
            sends: vec![
                LinkOp {
                    program: ::chat::PROGRAM.into(),
                    op: archive(),
                },
                here(approvals::Op::Ran { n }),
            ],
        },
        LinkAction {
            label: "Decline".into(),
            sends: vec![here(approvals::Op::Decline { n })],
        },
    ]
}

type Held = Rc<RefCell<Approval>>;

fn page<T>(items: Vec<T>) -> approvals::PageResponse<T> {
    approvals::PageResponse {
        height: 9,
        items,
        next: None,
    }
}

fn answers_of(request: &Approval, signer: u64) -> Vec<approvals::AnsweredRequest> {
    let mut rows = Vec::new();
    for answer in &request.answers {
        if answer.by == signer {
            rows.push(approvals::AnsweredRequest {
                n: request.n,
                asker: request.asker,
                why: request.why.clone(),
                height: answer.height,
                answered: answer.answered.clone(),
            });
        }
    }
    rows
}

fn answer(held: &Held, query: Query) -> Result<Reply, view::prelude::Error> {
    let held = held.borrow();
    let open = held.state == State::Open;
    Ok(match query {
        Query::Approval { n } => Reply::Approval((n == held.n).then(|| held.clone())),
        Query::LinkPreview { .. } => Reply::LinkPreview(Some(Preview {
            title: held.why.clone(),
            caption: format!("Asked by account {ASKER} · open"),
            body: view::preview::PreviewBody::Nothing,
        })),
        Query::LinkStatus { .. } => Reply::LinkStatus((!open).then(|| LinkStatus {
            word: "Ran".into(),
            tone: Tone::Good,
        })),
        Query::LinkActions { reader, .. } => Reply::LinkActions(match open && reader == ORTHORY {
            true => sends(held.n),
            false => Vec::new(),
        }),
        Query::Waiting { signer, .. } => {
            let waits = open && held.signers.contains(&signer);
            Reply::Approvals(page(waits.then(|| held.clone()).into_iter().collect()))
        }
        Query::History { signer, .. } => Reply::History(page(answers_of(&held, signer))),
        other => panic!("unexpected approvals query: {other:?}"),
    })
}

fn opened(held: &Held) -> TestAppContext {
    let read = held.clone();
    opened_by(move |query| answer(&read, query))
}

fn answering(
    asked: impl Fn(Query) -> Result<Reply, view::prelude::Error> + 'static,
) -> TestAppContext {
    let cx = TestAppContext::new();
    cx.host().handle::<Asked<approvals::Approvals>>(asked);
    cx.host().handle::<ProgramDescribe>(|_| {
        Ok(Some(Description {
            title: "Archive a room".into(),
            fields: vec![Field {
                label: "room".into(),
                value: Value::Text("builds".into()),
            }],
        }))
    });
    cx
}

fn sign_in(cx: &TestAppContext, account: u64) {
    cx.host().stream::<HostSession>().send(Session {
        account: Some(account),
        chain_id: "duckpond-725bcad1".into(),
        ..Session::default()
    });
}

fn opened_by(
    asked: impl Fn(Query) -> Result<Reply, view::prelude::Error> + 'static,
) -> TestAppContext {
    let mut cx = answering(asked);
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.host().stream::<HostRoute>().send("3".into());
    cx.run_until_parked();
    cx
}

#[test]
fn a_signer_sees_the_op_in_its_programs_words_and_the_verbs_approvals_offers() {
    let held: Held = Rc::new(RefCell::new(request(State::Open, Vec::new())));
    let cx = opened(&held);
    assert!(
        cx.has_text("Archive the old build room"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.has_text("Archive a room"), "{:?}", cx.texts());
    assert!(
        cx.has_text("Asked by account 21 · open · waits for you"),
        "{:?}",
        cx.texts()
    );
    assert!(cx.find("approval-verb-0").is_some());
    assert!(cx.find("approval-verb-1").is_some());
    assert!(cx.find("approval-badge").is_none());
}

#[test]
fn approve_sends_the_op_to_its_program_and_then_ran_to_approvals() {
    let held: Held = Rc::new(RefCell::new(request(State::Open, Vec::new())));
    let mut cx = opened(&held);
    cx.host()
        .handle::<Submit<::chat::Chat>>(|_| Ok(view::testing::applied(Vec::new())));
    let ran = held.clone();
    cx.host().handle::<Submit<approvals::Approvals>>(move |_| {
        *ran.borrow_mut() = request(
            State::Closed,
            vec![Answer {
                by: ORTHORY,
                height: 2,
                answered: Answered::Ran,
            }],
        );
        Ok(view::testing::applied(Vec::new()))
    });
    cx.simulate_click("approval-verb-0");
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<Submit<::chat::Chat>>().len(), 1);
    assert_eq!(
        cx.host().requests::<Submit<approvals::Approvals>>(),
        [approvals::Op::Ran { n: 3 }]
    );
    assert!(cx.find("approval-badge").is_some(), "{:?}", cx.texts());
    assert!(cx.find("approval-verb-0").is_none());
}

#[test]
fn an_op_its_program_refuses_stops_before_ran_and_says_why() {
    let held: Held = Rc::new(RefCell::new(request(State::Open, Vec::new())));
    let mut cx = opened(&held);
    cx.host().handle::<Submit<::chat::Chat>>(|_| {
        Ok(view::methods::Submitted::Refused {
            frame: [1; 32],
            until: 9,
            refusal: view::host::Error::new("not_owner", "only the room's owner archives it"),
        })
    });
    cx.host()
        .handle::<Submit<approvals::Approvals>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.simulate_click("approval-verb-0");
    cx.run_until_parked();
    assert!(
        cx.host()
            .requests::<Submit<approvals::Approvals>>()
            .is_empty()
    );
    assert!(cx.find("approval-stopped").is_some(), "{:?}", cx.texts());
    assert!(cx.find("approval-verb-0").is_some());
}

#[test]
fn an_answered_request_wears_its_badge_and_offers_nothing() {
    let answered = vec![Answer {
        by: ORTHORY,
        height: 2,
        answered: Answered::Ran,
    }];
    let held: Held = Rc::new(RefCell::new(request(State::Closed, answered)));
    let cx = opened(&held);
    assert!(cx.find("approval-badge").is_some(), "{:?}", cx.texts());
    assert!(cx.has_text("Ran"), "{:?}", cx.texts());
    assert!(cx.find("approval-verb-0").is_none());
}

#[test]
fn a_refused_read_of_the_verbs_shows_the_refusal_not_an_empty_card() {
    let held: Held = Rc::new(RefCell::new(request(State::Open, Vec::new())));
    let read = held.clone();
    let cx = opened_by(move |query| match query {
        Query::LinkActions { .. } => Err(view::host::Error::new(
            "unavailable",
            "approvals is not answering",
        )),
        other => answer(&read, other),
    });
    assert!(cx.find("approval-verb-0").is_none());
    assert!(
        cx.has_text("approvals is not answering"),
        "{:?}",
        cx.texts()
    );
}
