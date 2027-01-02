//! The view against a fake host that keeps a book of requests: one request's card, what each verb
//! sends and what a refusal says. The lists are in `tests/lists.rs`, a request beside them in
//! `tests/linked.rs`, many answered at once in `tests/many.rs`, hundreds listed in `tests/grown.rs`.
use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::rc::Rc;

use abi::BlobId;
use abi::bulk::{Bulk, Step};
use abi::open::{Later, Open};
use approvals::{
    Answer, Called, LinkAction, LinkOp, LinkStatus, Moved, OpenRequest, PageRequest, PageResponse,
    PassedOn, PastAnswer as AnsweredRequest, ProgramOp, Query, Reply, Request as Approval,
    Response as Answered, State, Subject as Target, Suggestion, Tone,
};
use identity_role::{Category, Ground, Kind, Known, Profile, Query as Asked, Standing};
use view::methods::{
    BlobSection, BulkStep, Bulked, Call, ChainFacts, ClipboardWrite, Description, Facts, FactsPage,
    Field, FrameLayout, Framing, FramingGiven, Haptic, HostHaptic, HostRoute, HostSession,
    NamedSubmit, OpBulk, ProgramDescribe, Sectioned, Session, Submitted, Value,
};
use view::prelude::Query as Asks;
use view::testing::TestAppContext;
use view::wire::Node;

use super::*;

type Identities = Asks<identity_role::Contract>;

mod always;
mod decisions;
mod grown;
mod guarded;
mod items;
mod linked;
mod lists;
mod many;
mod named;
mod narrow;
mod origin;
mod passed_on;
mod reader;
mod sheet;
mod signed;
mod titled;
mod two_writers;
mod unseen;

const CHAIN: &str = "example#0a1b2c3d";
const REQUEST_3: &str = "duck://example-0a1b2c3d/@ducktape-industries/approvals/3";
/// The program that fills the identity role on the reader's network.
const PEOPLE: &str = "people";
const TECH: u64 = 21;
const CHIEF: u64 = 17;
const ORTHORY: u64 = 15;
const EDDY: u64 = 18;
const CODE: [u8; 32] = [7; 32];
const NOON: u64 = 1_800_014_400_000;
const BLOCK_MS: u64 = 1_000;

type Refusals = Rc<RefCell<BTreeMap<u64, (u32, Error)>>>;

#[derive(Clone, Default)]
struct Book {
    without_moved: Option<u64>,
    requests: Rc<RefCell<Vec<Approval>>>,
    origins: Rc<RefCell<BTreeMap<u64, String>>>,
    refuses: Refusals,
    called: Rc<RefCell<BTreeMap<u64, Vec<Called>>>>,
    passed: Rc<RefCell<BTreeMap<u64, Vec<PassedOn>>>>,
    // the program whose choices are asked runs no more, and only declining one is left
    is_stopped: Rc<Cell<bool>>,
    guards: Rc<RefCell<Vec<identity_role::Key>>>,
    // the asker is an agent the reader may agree ahead to
    offers_always: Rc<Cell<bool>>,
    agreed: Rc<RefCell<Vec<u64>>>,
}

fn archive(room: &str, archived: bool) -> ProgramOp {
    let op = ::chat::Op::SetChannelArchived {
        channel_id: room.into(),
        archived,
    };
    ProgramOp {
        program: ::chat::PROGRAM.into(),
        payload: abi::encode(&op),
    }
}

fn rename(room: &str, name: &str) -> ProgramOp {
    let op = ::chat::Op::RenameChannel {
        channel_id: room.into(),
        name: name.into(),
    };
    ProgramOp {
        program: ::chat::PROGRAM.into(),
        payload: abi::encode(&op),
    }
}

fn one(op: ProgramOp) -> Target {
    Target::Op {
        program: op.program,
        payload: op.payload,
    }
}

fn asked(n: u64, why: &str, target: Target) -> Approval {
    Approval {
        n,
        asker: TECH,
        target,
        why: why.into(),
        signers: vec![ORTHORY],
        height: n,
        state: State::Open,
        answers: Vec::new(),
    }
}

fn answered(request: Approval, by: u64, height: u64, answered: Answered) -> Approval {
    let mut answers = request.answers;
    answers.push(Answer {
        by,
        height,
        answered,
    });
    Approval {
        state: State::Closed,
        answers,
        ..request
    }
}

fn here(op: approvals::Op) -> LinkOp {
    LinkOp {
        program: approvals::PROGRAM.into(),
        op: abi::encode(&op),
    }
}

fn actions(request: &Approval) -> Vec<LinkAction> {
    let n = request.n;
    let ran = here(approvals::Op::Ran { n });
    let sends = match &request.target {
        Target::Ops(ops) => {
            let ran = ProgramOp {
                program: ran.program,
                payload: ran.op,
            };
            let (program, op) = approvals::as_one(ops.iter().cloned().chain([ran]));
            vec![LinkOp { program, op }]
        }
        Target::Choice {
            program, approve, ..
        } => vec![LinkOp {
            program: program.clone(),
            op: approve.clone(),
        }],
        Target::Op { program, payload } => {
            let (program, op) = (program.clone(), payload.clone());
            vec![LinkOp { program, op }, ran]
        }
        Target::Decision(d) => {
            let Some(point) = d.quick() else {
                return Vec::new();
            };
            return [true, false]
                .into_iter()
                .map(|yes| LinkAction {
                    label: point.side(yes).says.clone(),
                    sends: vec![here(approvals::Op::AnswerDecision {
                        n,
                        answer: approvals::DecisionAnswer::single(yes),
                    })],
                })
                .collect();
        }
        Target::Vote { .. } => panic!("no test asks a vote"),
    };
    vec![
        LinkAction {
            label: approvals::APPROVE.into(),
            sends,
        },
        LinkAction {
            label: approvals::DECLINE.into(),
            sends: vec![here(approvals::Op::Decline { n })],
        },
    ]
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: 9,
        items,
        next: None,
    }
}

fn paged<T>(rows: impl Iterator<Item = T>, asked: PageRequest) -> PageResponse<T> {
    let after = asked.after.map(|after| abi::decode(&after).unwrap());
    let above: u64 = after.unwrap_or_default();
    let limit = asked.limit.unwrap_or(store::LISTED);
    let mut rows = rows.skip(above as usize);
    let items = rows.by_ref().take(limit as usize).collect();
    let more = rows.next().is_some();
    PageResponse {
        next: more.then(|| abi::encode(&(above + limit))),
        ..page(items)
    }
}

fn time_of(height: u64) -> u64 {
    NOON + height * BLOCK_MS
}

fn numbered(path: &[String]) -> u64 {
    path[0].parse().expect("a request's path is its number")
}

fn waits_for(request: &Approval, signer: u64) -> bool {
    let open = request.state == State::Open;
    let has_answered = request.answers.iter().any(|answer| answer.by == signer);
    open && request.signers.contains(&signer) && !has_answered
}

impl Book {
    fn of(requests: Vec<Approval>) -> Book {
        Book {
            requests: Rc::new(RefCell::new(requests)),
            ..Book::default()
        }
    }

    fn ask(&self, request: Approval) {
        self.requests.borrow_mut().push(request);
    }

    fn came_from(self, n: u64, link: &str) -> Book {
        self.origins.borrow_mut().insert(n, link.to_owned());
        self
    }

    fn refuse(&self, n: u64, step: u32, code: &str, message: &str) {
        let refusal = Error::new(code, message);
        self.refuses.borrow_mut().insert(n, (step, refusal));
    }

    fn relent(&self, n: u64) {
        self.refuses.borrow_mut().remove(&n);
    }

    fn close(&self, n: u64, with: Answered) {
        self.answer_as(ORTHORY, n, with);
    }

    fn answer_as(&self, by: u64, n: u64, with: Answered) {
        self.moves(n, |request| answered(request, by, 40 + n, with));
    }

    fn refuse_what_passed(&self, n: u64, why: &str) {
        self.moves(n, |request| Approval {
            state: State::Decided {
                refused: Some(why.to_owned()),
            },
            ..request
        });
    }

    fn pass_on(&self, n: u64, to: Vec<u64>) {
        let pass = PassedOn {
            by: ORTHORY,
            height: 40 + n,
            to: to.clone(),
        };
        self.passed.borrow_mut().entry(n).or_default().push(pass);
        self.moves(n, |request| Approval {
            signers: to,
            ..request
        });
    }

    fn take_back(&self, n: u64) {
        self.moves(n, |request| Approval {
            state: State::Withdrawn,
            ..request
        });
    }

    fn moves(&self, n: u64, moved: impl FnOnce(Approval) -> Approval) {
        let mut requests = self.requests.borrow_mut();
        let request = requests.iter_mut().find(|it| it.n == n);
        let request = request.expect("a request the book holds");
        *request = moved(request.clone());
    }

    fn record(&self, op: &[u8]) -> Option<u64> {
        match abi::decode(op).expect("an op of approvals") {
            approvals::Op::Ran { n } => {
                self.close(n, Answered::Ran);
                Some(n)
            }
            approvals::Op::RanAs { n, called } => {
                self.called.borrow_mut().entry(n).or_insert(called);
                self.close(n, Answered::Ran);
                Some(n)
            }
            approvals::Op::PassOn { n, to } => {
                self.pass_on(n, to);
                Some(n)
            }
            approvals::Op::Decline { n } => {
                self.close(n, Answered::Declined);
                Some(n)
            }
            approvals::Op::AnswerDecision { n, answer } => {
                use approvals::DecisionAnswer;
                self.close(
                    n,
                    match answer {
                        DecisionAnswer::Points { yes } => Answered::Decided { yes },
                        DecisionAnswer::Words { text } => Answered::Wrote { text },
                        DecisionAnswer::Cleared => Answered::Cleared,
                    },
                );
                Some(n)
            }
            other => panic!("the view sends no {other:?}"),
        }
    }

    fn answer(&self, query: Query) -> Result<Reply, Error> {
        let requests = self.requests.borrow();
        let held = |n: u64| requests.iter().find(|it| it.n == n).cloned();
        Ok(match query {
            Query::Request { n } => Reply::Request(held(n).map(Open::from)),
            Query::DecisionContext { n } => Reply::Context(approvals::DecisionContext {
                work: Some("Desk shifts".into()),
                next: requests.iter().find_map(|a| match &a.target {
                    Target::Decision(d) if d.instead_of == Some(n) => Some(a.n),
                    _ => None,
                }),
            }),
            Query::LinkStatus { path } => {
                let request = held(numbered(&path)).expect("a request the book holds");
                let (word, tone) = match request.answers.last().map(|last| &last.answered) {
                    Some(Answered::Declined) => ("Declined", Tone::Danger),
                    _ => ("Approved", Tone::Good),
                };
                Reply::LinkStatus((request.state != State::Open).then(|| LinkStatus {
                    word: word.into(),
                    tone,
                }))
            }
            Query::LinkActions { path, reader } => {
                let request = held(numbered(&path)).expect("a request the book holds");
                let as_a_signer = waits_for(&request, reader).then(|| actions(&request));
                let takes_back = request.state == State::Open && request.asker == reader;
                let as_the_asker = takes_back.then(|| LinkAction {
                    label: "Withdraw".into(),
                    sends: vec![here(approvals::Op::Withdraw { n: request.n })],
                });
                let as_a_signer = as_a_signer.map(|mut answers| {
                    let always =
                        self.offers_always.get() && !matches!(request.target, Target::Decision(_));
                    if always {
                        answers.push(always::third(&answers[0]));
                    }
                    answers
                });
                let as_a_signer = (as_a_signer.into_iter().flatten())
                    .filter(|it| !(self.is_stopped.get() && it.label == approvals::APPROVE));
                Reply::LinkActions(as_a_signer.chain(as_the_asker).collect())
            }
            Query::WaitingFor { signer, page } => {
                let waits = requests.iter().filter(|it| waits_for(it, signer));
                let rows = waits.map(|it| OpenRequest {
                    n: it.n,
                    asker: it.asker,
                    why: it.why.clone(),
                    height: it.height,
                });
                Reply::Requests(paged(rows, page).into())
            }
            Query::Numbered {
                requests: asked,
                page,
            } => {
                let origins = self.origins.borrow();
                let rows = asked.into_iter().filter_map(|n| {
                    let request = held(n)?;
                    let answered = request.answers.last().map(|last| last.height);
                    let height = answered.unwrap_or(request.height);
                    let row = Suggestion {
                        n,
                        target: request.target,
                        from: origins.get(&n).cloned(),
                        moved: (self.without_moved != Some(n)).then_some(Moved {
                            height,
                            time: time_of(height),
                        }),
                        called: Later(self.called.borrow().get(&n).cloned().unwrap_or_default()),
                        passed_on: Later(self.passed.borrow().get(&n).cloned().unwrap_or_default()),
                    };
                    Some(Open::from(row))
                });
                Reply::Suggestions(paged(rows, page).into())
            }
            Query::LinkOrigins(asked) => {
                let origins = self.origins.borrow();
                let of = |path: Vec<String>| (path.clone(), origins.get(&numbered(&path)).cloned());
                Reply::LinkOrigins(page(asked.paths.into_iter().map(of).collect()))
            }
            Query::Answers { signer, page } => {
                let mut rows: Vec<AnsweredRequest> = Vec::new();
                for request in requests.iter() {
                    let own = request.answers.iter().filter(|it| it.by == signer);
                    rows.extend(own.map(|answer| AnsweredRequest {
                        n: request.n,
                        asker: request.asker,
                        why: request.why.clone(),
                        height: answer.height,
                        answered: answer.answered.clone(),
                    }));
                }
                rows.sort_by_key(|row| (Reverse(row.height), Reverse(row.n)));
                Reply::Answers(paged(rows.into_iter().map(Open::from), page).into())
            }
            other => panic!("unexpected approvals query: {other:?}"),
        })
    }

    fn run(&self, steps: Vec<BulkStep>) -> Bulked {
        let (frame, until) = ([1; 32], 9);
        let last = steps.last().expect("a step");
        let n = match last.target == approvals::PROGRAM {
            true => match abi::decode(&last.body).expect("an op of approvals") {
                approvals::Op::Ran { n } | approvals::Op::RanAs { n, .. } => n,
                other => panic!("a frame ends with Ran, not {other:?}"),
            },
            false => (self.settles(&last.target, &last.body))
                .expect("a frame ends with its record or a choice's op"),
        };
        if let Some((step, refusal)) = self.refuses.borrow().get(&n).cloned() {
            return Bulked::Refused {
                frame,
                until,
                step,
                refusal,
            };
        }
        for step in &steps {
            self.runs(&step.target, &step.body);
        }
        Bulked::Applied {
            frame,
            until,
            outputs: vec![Vec::new(); steps.len()],
        }
    }

    /// The choice that this op of its own program approves.
    fn settles(&self, target: &str, op: &[u8]) -> Option<u64> {
        let requests = self.requests.borrow();
        let settled = requests.iter().find(|request| match &request.target {
            Target::Choice {
                program, approve, ..
            } => program == target && approve == op,
            _ => false,
        });
        settled.map(|request| request.n)
    }

    fn runs(&self, target: &str, op: &[u8]) {
        if target == approvals::PROGRAM {
            self.record(op);
            return;
        }
        if let Some(by) = agreed_ahead_to(target, op) {
            self.agreed.borrow_mut().push(by);
            return;
        }
        if let Some(n) = self.settles(target, op) {
            self.close(n, Answered::Approved);
        }
    }

    fn runs_alone(&self, call: &Call) -> Submitted {
        self.runs(&call.target, &call.body);
        view::testing::applied(Vec::new())
    }
}

/// Whom an op of whoever fills the identity role has its sender agree ahead to.
fn agreed_ahead_to(target: &str, op: &[u8]) -> Option<u64> {
    match abi::decode(op).ok().filter(|_| target == PEOPLE)? {
        identity_role::Op::AgreeAheadTo { by } => Some(by),
        _ => None,
    }
}

fn field(label: &str, value: Value) -> Field {
    Field {
        label: label.into(),
        value,
    }
}

fn described(bytes: &[u8]) -> Option<Description> {
    let (title, fields) = match abi::decode(bytes).ok()? {
        ::chat::Op::SetChannelArchived { channel_id, .. } => (
            "Archive a room",
            vec![field("room", Value::Text(channel_id))],
        ),
        ::chat::Op::RenameChannel { channel_id, name } => (
            "Rename a room",
            vec![
                field("room", Value::Text(channel_id)),
                field("name", Value::Text(name)),
            ],
        ),
        _ => return None,
    };
    Some(Description {
        title: title.into(),
        fields,
    })
}

/// Everyone on the network, with somebody else's name for eddy where a test gives one.
fn everyone(eddy: &str) -> Vec<Known> {
    let agent = || Kind::Program {
        script: None,
        manager: ORTHORY,
        category: Category::Agent,
        standing: Standing::Active,
    };
    let everyone = [
        (TECH, "tech", agent()),
        (CHIEF, "chief", agent()),
        (ORTHORY, "orthory", Kind::User),
        (EDDY, eddy, Kind::User),
    ];
    let known = everyone.into_iter().map(|(number, name, kind)| {
        Known::from(Profile {
            number,
            name: name.into(),
            kind,
        })
    });
    known.collect()
}

fn who_is_who(cx: &TestAppContext, book: &Book, everyone: Vec<Known>) {
    let read = book.clone();
    cx.host().handle::<Identities>(move |query| {
        let found = match &query {
            Asked::Guards { .. } => {
                let guards = read.guards.borrow().clone();
                Some(identity_role::Reply::Guards(page(guards)))
            }
            Asked::ActsAs {
                among,
                on: Ground::Agreed(by),
            } => {
                let has_agreed = read.agreed.borrow().contains(by);
                let agreed = among.iter().copied().filter(|_| has_agreed);
                Some(identity_role::Reply::MayActFor(agreed.collect()))
            }
            _ => identity_role::mock::found(&everyone, &query),
        };
        Ok(found.unwrap_or_else(|| panic!("unexpected identity query: {query:?}")))
    });
}

fn hosting(book: &Book) -> TestAppContext {
    let cx = TestAppContext::new();
    let read = book.clone();
    cx.host()
        .handle::<Asks<approvals::Approvals>>(move |query| read.answer(query));
    who_is_who(&cx, book, everyone("eddy"));
    cx.host().fills(abi::role::IDENTITY, Some(PEOPLE));
    cx.host().handle::<Asks<::chat::Chat>>(|query| match query {
        ::chat::Query::LinkPreviews(asked) => {
            let named = |path: Vec<String>| (path.clone(), Some(format!("#{}", path.join(" "))));
            let labels = asked.paths.into_iter().map(named).collect();
            Ok(::chat::Reply::LinkPreviews(page(labels)))
        }
        other => panic!("unexpected chat query: {other:?}"),
    });
    cx.host()
        .handle::<Asks<programs_role::Contract>>(|query| match query {
            programs_role::Query::Program(name) => Ok(programs_role::Reply::Program {
                height: 1,
                entry: Some(programs_role::Entry {
                    program: name,
                    code: BlobId::Sha256(CODE),
                    params: Vec::new(),
                }),
            }),
            other => panic!("unexpected programs query: {other:?}"),
        });
    cx.host().handle::<BlobSection>(|_| {
        let schema = ::program::schema::interface::<::chat::Chat>();
        Ok(Some(Sectioned {
            section: Some(abi::encode(&schema)),
        }))
    });
    cx.host()
        .handle::<ProgramDescribe>(|(_, bytes)| Ok(described(&bytes)));
    cx.host().handle::<Asks<confirming_trait::Asked>>(|_| {
        let sends_nothing = Vec::new();
        Ok(confirming_trait::Reply::Sheet(sends_nothing))
    });
    cx.host().handle::<ChainFacts>(|ask| {
        let height = ask.before.expect("the block after") - 1;
        Ok(FactsPage {
            blocks: vec![Facts {
                height,
                time: time_of(height),
                ..Facts::default()
            }],
            listed_from: None,
        })
    });
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps| Ok(sent.run(steps)));
    let sent = book.clone();
    cx.host().handle::<NamedSubmit>(move |call| {
        if call.target == approvals::PROGRAM {
            sent.record(&call.body);
        }
        Ok(view::testing::applied(Vec::new()))
    });
    cx
}

fn in_another_view(book: &Book) -> TestAppContext {
    let cx = hosting(book);
    cx.host().stream::<FramingGiven>().hold(Framing {
        layout: FrameLayout::Flow,
        ..Framing::default()
    });
    cx
}

fn sign_in(cx: &TestAppContext, account: u64) {
    cx.host().stream::<HostSession>().send(Session {
        account: Some(account),
        chain_id: CHAIN.into(),
        ..Session::default()
    });
}

fn opened(book: &Book, n: u64) -> TestAppContext {
    let mut cx = opening(book, n);
    cx.run_until_parked();
    cx
}

fn opening(book: &Book, n: u64) -> TestAppContext {
    let mut cx = in_another_view(book);
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.host().stream::<HostRoute>().send(n.to_string());
    cx
}

fn shows(cx: &TestAppContext, key: &str) -> bool {
    cx.find(key).is_some()
}

/// The words under `node` a person sees: a line that waits for a name is in the tree at no opacity.
fn seen_under(cx: &TestAppContext, node: &Node) -> Vec<String> {
    let style = node.style().map(|style| &cx.styles()[style]);
    if style.is_some_and(|style| style.opacity == Some(0.)) {
        return Vec::new();
    }
    let own = match node {
        Node::Text(text) => Some(text.content.clone()),
        _ => None,
    };
    let within = node.children().iter();
    let within = within.flat_map(|child| seen_under(cx, child));
    own.into_iter().chain(within).collect()
}

fn seen_in(cx: &TestAppContext, key: &str) -> Vec<String> {
    seen_under(cx, cx.node(key))
}

fn press(cx: &mut TestAppContext, key: &str) {
    cx.simulate_click(key);
    cx.run_until_parked();
}

fn step(op: ProgramOp) -> BulkStep {
    BulkStep {
        target: op.program,
        body: op.payload,
        fills: Vec::new(),
    }
}

fn ran(n: u64) -> BulkStep {
    let ran = here(approvals::Op::Ran { n });
    step(ProgramOp {
        program: ran.program,
        payload: ran.op,
    })
}

fn builds() -> Book {
    let archive = one(archive("builds", true));
    Book::of(vec![asked(3, "Archive the old build room", archive)])
}

#[test]
fn copy_link_copies_the_link_that_opens_the_request_and_its_button_stays() {
    let mut cx = opened(&builds(), 3);
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    press(&mut cx, "approval-copy");
    assert_eq!(cx.host().requests::<ClipboardWrite>(), [REQUEST_3]);
    assert_eq!(cx.answers(), [(1, say!(copied))]);
    let named = cx.interactivity("approval-copy").aria.label.as_deref();
    assert_eq!(named, Some(say!(copy_link)));
}

#[test]
fn a_signer_sees_the_op_in_its_programs_words_and_the_verbs_approvals_offers() {
    let cx = opened(&builds(), 3);
    let texts = cx.texts();
    assert!(cx.has_text("Archive the old build room"), "{texts:?}");
    assert!(cx.has_text("Archive a room"), "{texts:?}");
    assert!(cx.has_text("builds"), "{texts:?}");
    assert!(cx.has_text("Asked by tech · waits for you"), "{texts:?}");
    assert!(shows(&cx, "approval-verb-0"));
    assert!(shows(&cx, "approval-verb-1"));
    assert!(!shows(&cx, "approval-badge"));
}

#[test]
fn a_request_waits_for_whom_it_asks_and_not_for_its_asker() {
    let mut cx = in_another_view(&builds());
    cx.open::<Requests>();
    sign_in(&cx, TECH);
    cx.host().stream::<HostRoute>().send("3".to_owned());
    cx.run_until_parked();
    let texts = cx.texts();
    assert!(
        cx.has_text("Asked by tech · waits for orthory"),
        "{texts:?}"
    );
    assert!(cx.has_text("Withdraw"), "{texts:?}");
    assert!(!shows(&cx, "approval-verb-1"), "{texts:?}");
}

#[test]
fn a_request_waits_for_you_before_what_you_may_answer_is_read() {
    let book = builds();
    let mut cx = in_another_view(&book);
    cx.open::<Requests>();
    cx.host().stream::<HostRoute>().send("3".to_owned());
    cx.run_until_parked();
    cx.host()
        .handle_or_hold::<Asks<approvals::Approvals>>(move |query| match query {
            approvals::Query::LinkActions { .. } => None,
            query => Some(book.answer(query)),
        });
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    let texts = cx.texts();
    assert!(cx.has_text("Asked by tech · waits for you"), "{texts:?}");
    assert!(!shows(&cx, "approval-verb-0"), "{texts:?}");
}

#[test]
fn a_korean_reader_presses_and_reads_approvals_own_words_in_korean() {
    let mut cx = opened(&builds(), 3);
    cx.simulate_locale(&["ko-KR"]);
    cx.run_until_parked();
    let texts = cx.texts();
    assert!(cx.has_text("승인"), "{texts:?}");
    assert!(cx.has_text("거절"), "{texts:?}");
    press(&mut cx, "approval-verb-0");
    let texts = cx.texts();
    assert!(cx.has_text("승인함"), "{texts:?}");
    assert!(!cx.has_text(approvals::ended::APPROVED), "{texts:?}");
}

#[test]
fn a_choice_whose_program_runs_no_more_waits_for_whom_it_asks() {
    let op = archive("builds", true);
    let choice = Target::Choice {
        program: op.program,
        key: "7".into(),
        approve: op.payload,
        decline: vec![0],
    };
    let book = Book::of(vec![asked(3, "Use a secret once", choice)]);
    book.is_stopped.set(true);
    let cx = opened(&book, 3);
    let texts = cx.texts();
    assert!(cx.has_text(approvals::DECLINE), "{texts:?}");
    assert!(!cx.has_text(approvals::APPROVE), "{texts:?}");
    let waits = |text: &String| text.ends_with(say!(waits_for_you));
    assert!(texts.iter().any(waits), "{texts:?}");
}

#[test]
fn approve_sends_the_op_and_its_record_as_one() {
    let mut cx = opened(&builds(), 3);
    press(&mut cx, "approval-verb-0");
    let sent = cx.host().requests::<OpBulk>();
    assert_eq!(sent, [vec![step(archive("builds", true)), ran(3)]]);
    assert!(cx.host().requests::<NamedSubmit>().is_empty());
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    assert!(cx.has_text("Asked by tech"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-signature"));
    assert!(!shows(&cx, "approval-verb-0"));
    assert_eq!(cx.host().requests::<HostHaptic>(), [Haptic::Done]);
}

#[test]
fn a_refused_op_leaves_the_request_waiting_and_says_why_in_the_programs_own_words() {
    let book = builds();
    book.refuse(
        3,
        0,
        "unauthorized",
        "step 0: only the room's owner archives it",
    );
    let mut cx = opened(&book, 3);
    press(&mut cx, "approval-verb-0");
    assert!(shows(&cx, "approval-stopped"), "{:?}", cx.texts());
    let said = cx.texts().iter().any(|text| {
        let named = text
            .to_lowercase()
            .contains("only the room's owner archives it");
        named && !text.contains("step")
    });
    assert!(said, "{:?}", cx.texts());
    assert!(cx.has_text("Try again"));
    assert!(!shows(&cx, "approval-badge"));
    assert!(cx.host().requests::<NamedSubmit>().is_empty());
    assert_eq!(cx.host().requests::<HostHaptic>(), [Haptic::Failed]);
    book.relent(3);
    press(&mut cx, "approval-verb-0");
    assert_eq!(
        cx.host().requests::<HostHaptic>(),
        [Haptic::Failed, Haptic::Done]
    );
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-stopped"));
}

#[test]
fn an_op_that_waits_on_another_program_goes_first_and_its_record_once_it_applied() {
    let book = builds();
    let waits = "step 0 waits on another program's answer, which a bulk does not hold";
    book.refuse(3, 0, error::code::UNSUPPORTED, waits);
    let mut cx = opened(&book, 3);
    press(&mut cx, "approval-verb-0");
    let in_turn = the_op_then_its_record(archive("builds", true), 3);
    assert_eq!(cx.host().requests::<NamedSubmit>(), in_turn);
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
}

fn the_op_then_its_record(op: ProgramOp, n: u64) -> [Call; 2] {
    [step(op), ran(n)].map(|step| Call {
        target: step.target,
        body: step.body,
    })
}

#[test]
fn a_network_that_runs_no_bulk_yet_takes_the_op_then_its_record() {
    let mut cx = opened(&builds(), 3);
    cx.host().runs_no_bulk();
    press(&mut cx, "approval-verb-0");
    let in_turn = the_op_then_its_record(archive("builds", true), 3);
    assert_eq!(cx.host().requests::<NamedSubmit>(), in_turn);
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
}

#[test]
fn an_op_the_app_asks_about_itself_there_goes_at_the_next_press_with_no_bulk_before_it() {
    let book = builds();
    let mut cx = opened(&book, 3);
    cx.host().runs_no_bulk();
    cx.host()
        .refuse::<NamedSubmit>(refusal::NEEDS_GESTURE, "needs a press or key");
    press(&mut cx, "approval-verb-0");
    assert!(
        cx.has_text(say!(app_asks_you_about_this)),
        "{:?}",
        cx.texts()
    );
    let sent = book.clone();
    cx.host().handle::<NamedSubmit>(move |call| {
        if call.target == approvals::PROGRAM {
            sent.record(&call.body);
        }
        Ok(view::testing::applied(Vec::new()))
    });
    press(&mut cx, "approval-verb-0");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
}

#[test]
fn a_no_on_the_apps_own_question_leaves_the_request_as_it_stood() {
    let book = builds();
    let mut cx = opened(&book, 3);
    let stood = cx.texts();
    cx.host()
        .refuse::<OpBulk>(refusal::CONSENT_REFUSED, "the person did not confirm");
    press(&mut cx, "approval-verb-0");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
    assert_eq!(cx.texts(), stood);
    assert!(cx.host().requests::<HostHaptic>().is_empty());
    let sent = book.clone();
    cx.host().handle::<OpBulk>(move |steps| Ok(sent.run(steps)));
    press(&mut cx, "approval-verb-0");
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
}

#[test]
fn an_op_refused_when_sent_alone_leaves_no_record() {
    let book = builds();
    book.refuse(3, 0, error::code::UNSUPPORTED, "step 0 waits");
    let mut cx = opened(&book, 3);
    cx.host().handle::<NamedSubmit>(|call| {
        assert_ne!(call.target, approvals::PROGRAM, "no record of a refused op");
        Ok(Submitted::Refused {
            frame: [1; 32],
            until: 9,
            refusal: Error::new("unavailable", "no node serves it"),
        })
    });
    press(&mut cx, "approval-verb-0");
    assert_eq!(cx.host().requests::<NamedSubmit>().len(), 1);
    assert!(shows(&cx, "approval-stopped"), "{:?}", cx.texts());
    assert!(shows(&cx, "approval-verb-0"));
}

#[test]
fn a_choice_sends_its_programs_op_alone() {
    let op = archive("builds", true);
    let choice = Target::Choice {
        program: op.program.clone(),
        key: "7".into(),
        approve: op.payload.clone(),
        decline: vec![0],
    };
    let mut cx = opened(&Book::of(vec![asked(3, "Use a secret once", choice)]), 3);
    press(&mut cx, "approval-verb-0");
    let sent = Call {
        target: op.program,
        body: op.payload,
    };
    assert_eq!(cx.host().requests::<NamedSubmit>(), [sent]);
    assert!(cx.host().requests::<OpBulk>().is_empty());
}

#[test]
fn an_op_that_ran_without_its_record_is_told_so_and_only_the_record_goes_again() {
    let book = builds();
    book.refuse(3, 0, error::code::UNSUPPORTED, "step 0 waits");
    let mut cx = opened(&book, 3);
    cx.host().handle::<NamedSubmit>(|call| {
        Ok(match call.target == approvals::PROGRAM {
            true => Submitted::Refused {
                frame: [1; 32],
                until: 9,
                refusal: Error::new("unavailable", "the node is restarting"),
            },
            false => view::testing::applied(Vec::new()),
        })
    });
    press(&mut cx, "approval-verb-0");
    let texts = cx.texts();
    let told = |text: &String| text.starts_with("The op ran, but your answer is not recorded:");
    assert!(texts.iter().any(told), "{texts:?}");
    assert!(cx.has_text("Record it"), "{texts:?}");
    assert!(
        !shows(&cx, "approval-verb-1"),
        "an op that ran is not declined"
    );
    let sent = book.clone();
    cx.host().handle::<NamedSubmit>(move |call| {
        assert_eq!(call.target, approvals::PROGRAM, "the op ran once");
        sent.record(&call.body);
        Ok(view::testing::applied(Vec::new()))
    });
    press(&mut cx, "approval-verb-0");
    assert_eq!(cx.host().requests::<OpBulk>().len(), 1);
    assert_eq!(cx.host().requests::<NamedSubmit>().len(), 3);
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
}

#[test]
fn what_is_signed_is_on_the_screen_whole_with_the_program_it_runs_on() {
    let book = builds();
    let mut cx = in_another_view(&book);
    cx.host().handle::<ProgramDescribe>(|_| {
        Ok(Some(Description {
            title: "Claim a node".into(),
            fields: vec![
                field("key", Value::Key(vec![0xab; 32])),
                field("commit", Value::Hash(vec![0xcd; 20])),
                field("until", Value::Time(61_007)),
                field("short", Value::bytes(&[0xef; 32])),
                field("long", Value::bytes(&[0x12; 100])),
            ],
        }))
    });
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.host().stream::<HostRoute>().send("3".into());
    cx.run_until_parked();
    let texts = cx.texts();
    let on = format!("on {}", ::chat::PROGRAM);
    let (key, commit, short) = ("ab".repeat(32), "cd".repeat(20), "ef".repeat(32));
    assert!(cx.has_text(&design::fingerprint(&[0xab; 32])));
    let until = "1 Jan 1970, 00:01:01.007";
    for said in [on.as_str(), &key, &commit, &short, until, "In full"] {
        assert!(cx.has_text(said), "{said}: {texts:?}");
    }
    let full = |text: &String| text.starts_with('{') && text.contains("builds");
    let full = texts.iter().find(|text| full(text)).cloned();
    let full = full.unwrap_or_else(|| panic!("{texts:?}"));

    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    let taken = [("0", key), ("1", commit), ("3", short), ("in-full", full)];
    for (at, whole) in taken {
        press(&mut cx, &format!("approval-copy-3-{at}"));
        let last = cx.host().requests::<ClipboardWrite>().pop();
        assert_eq!(last, Some(whole), "{at}");
    }
    let answered: Vec<&str> = cx.answers().into_iter().map(|(_, said)| said).collect();
    assert_eq!(answered, [say!(copied); 4]);
    for read_and_no_more in ["approval-copy-3-2", "approval-copy-3-4"] {
        assert!(!shows(&cx, read_and_no_more), "{read_and_no_more}");
    }
}

#[test]
fn a_computers_name_and_fingerprint_leave_the_key_whole_on_the_request() {
    use identity_role::Reference;
    let path = "/office/archive/accounts/team/invoices, paid";
    for touch in [false, true] {
        let book = builds();
        let mut cx = hosting(&book);
        let mut people = everyone("mina");
        people.push(Known::from(Profile {
            number: 88,
            name: "studio".into(),
            kind: Kind::Program {
                script: None,
                manager: ORTHORY,
                category: Category::Computer,
                standing: Standing::Active,
            },
        }));
        cx.host().handle::<Identities>(move |mut query| {
            if let Asked::ActsAs { .. } = &query {
                return Ok(identity_role::Reply::MayActFor(Vec::new()));
            }
            if let Asked::Who { are } = &mut query {
                for who in are {
                    if *who == Reference::Key(vec![7; 32]) {
                        *who = Reference::Account(88);
                    }
                }
            }
            Ok(identity_role::mock::found(&people, &query).expect("identity query"))
        });
        cx.host().handle::<ProgramDescribe>(move |_| {
            Ok(Some(Description {
                title: "Change access".into(),
                fields: vec![
                    field("Agent", Value::Account(CHIEF)),
                    field("Computer", Value::Key(vec![7; 32])),
                    field("Allow read and write", Value::text(path)),
                ],
            }))
        });
        cx.open::<Requests>();
        cx.simulate_touch(touch);
        cx.simulate_resize(if touch { 390. } else { 1200. }, 700.);
        sign_in(&cx, ORTHORY);
        cx.run_until_parked();
        press(&mut cx, "approval-waiting-3");
        let key = format!("{} · studio", design::fingerprint(&[7; 32]));
        for said in ["chief", &key, "Allow read and write", path] {
            assert!(cx.has_text(said), "{said}: {:?}", cx.texts());
        }
        cx.host().handle::<ClipboardWrite>(|_| Ok(()));
        press(&mut cx, "approval-copy-3-1");
        assert_eq!(cx.host().requests::<ClipboardWrite>(), ["07".repeat(32)]);
        press(&mut cx, "approval-verb-1");
        assert!(cx.host().requests::<OpBulk>().is_empty());
        let sent = cx.host().requests::<NamedSubmit>();
        assert_eq!(sent[0].body, here(approvals::Op::Decline { n: 3 }).op);
    }
}

#[test]
fn an_op_nothing_reads_shows_its_program_and_its_bytes() {
    let book = builds();
    let mut cx = in_another_view(&book);
    cx.host().handle::<ProgramDescribe>(|_| Ok(None));
    cx.host().handle::<BlobSection>(|_| Ok(None));
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.host().stream::<HostRoute>().send("3".into());
    cx.run_until_parked();
    let texts = cx.texts();
    let bytes = abi::hex(&archive("builds", true).payload);
    assert!(shows(&cx, "approval-op-unread"), "{texts:?}");
    assert!(cx.has_text(&format!("on {}", ::chat::PROGRAM)), "{texts:?}");
    assert!(cx.has_text(&bytes), "{texts:?}");
}

fn several() -> (Book, Vec<ProgramOp>) {
    let ops = vec![
        archive("alpha", true),
        archive("beta", true),
        rename("gamma", "delta"),
    ];
    let target = Target::Ops(ops.clone());
    let request = asked(3, "Tidy the rooms", target);
    (Book::of(vec![request]), ops)
}

#[test]
fn several_changes_show_the_key_and_path_of_each_beside_an_unrelated_op() {
    let (book, _) = several();
    let mut cx = hosting(&book);
    cx.host().handle::<ProgramDescribe>(|(_, bytes)| {
        for (room, key) in [("alpha", 3), ("beta", 4)] {
            if bytes == archive(room, true).payload {
                return Ok(Some(Description {
                    title: "Change access".into(),
                    fields: vec![
                        field("Computer", Value::Key(vec![key; 32])),
                        field("Allow read only", Value::text(format!("/office/{room}"))),
                    ],
                }));
            }
        }
        Ok(described(&bytes))
    });
    cx.open::<Requests>();
    cx.simulate_resize(390., 700.);
    sign_in(&cx, ORTHORY);
    cx.run_until_parked();
    press(&mut cx, "approval-waiting-3");
    for (room, key) in [("alpha", 3), ("beta", 4)] {
        assert!(cx.has_text(&design::fingerprint(&[key; 32])));
        assert!(cx.has_text(&abi::hex(&[key; 32])));
        assert!(cx.has_text(&format!("/office/{room}")));
    }
    assert!(cx.has_text("delta"), "{:?}", cx.texts());
}

#[test]
fn several_ops_are_all_written_out_and_go_as_the_one_op_approvals_offers() {
    let (book, ops) = several();
    let mut cx = opened(&book, 3);
    let texts = cx.texts();
    for said in [
        "All 3 go through together, or none of them does.",
        "Operation 3",
        "Rename a room",
        "Operations 1 to 2, alike",
        "alpha",
        "beta",
        "gamma",
        "delta",
    ] {
        assert!(cx.has_text(said), "{said}: {texts:?}");
    }
    press(&mut cx, "approval-verb-0");
    let steps: Vec<BulkStep> = ops.into_iter().map(step).chain([ran(3)]).collect();
    assert_eq!(cx.host().requests::<OpBulk>(), [steps]);
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
}

#[test]
fn several_ops_a_network_runs_no_bulk_for_are_refused_in_words_and_none_is_sent_apart() {
    let (book, _) = several();
    let mut cx = opened(&book, 3);
    let why = cx.host().runs_no_bulk();
    press(&mut cx, "approval-verb-0");
    let texts = cx.texts();
    let said = |text: &String| text.starts_with(&why);
    assert!(texts.iter().any(said), "{texts:?}");
    assert!(cx.host().requests::<NamedSubmit>().is_empty());
}

#[test]
fn one_op_refused_of_several_names_it_and_none_is_sent_apart() {
    let (book, _) = several();
    book.refuse(3, 1, error::code::UNSUPPORTED, "step 1: the room is sealed");
    let mut cx = opened(&book, 3);
    press(&mut cx, "approval-verb-0");
    let texts = cx.texts();
    let said = texts.iter().any(|text| {
        let named = text.starts_with("Refused at Archive a room · room beta:");
        named && text.ends_with("None of the 3 landed.")
    });
    assert!(said, "{texts:?}");
    assert!(cx.host().requests::<NamedSubmit>().is_empty());
}

#[test]
fn an_answered_request_wears_its_badge_and_offers_nothing() {
    let book = builds();
    book.close(3, Answered::Ran);
    let cx = opened(&book, 3);
    assert!(shows(&cx, "approval-badge"), "{:?}", cx.texts());
    assert!(cx.has_text("Approved"), "{:?}", cx.texts());
    assert!(!shows(&cx, "approval-verb-0"));
}

#[test]
fn a_request_whose_vote_passed_and_was_refused_says_why() {
    let book = builds();
    book.close(3, Answered::Ran);
    let why = "node 47bec812 does not take the grant process: bubblewrap is not installed there";
    let cx = opened(&book, 3);
    assert!(!shows(&cx, "approval-refused-why"));
    book.refuse_what_passed(3, why);
    let cx = opened(&book, 3);
    let said = format!("This was approved, and the workspace refused it: {why}");
    assert!(cx.has_text(&said), "{:?}", cx.texts());
}

#[test]
fn a_refused_read_of_the_verbs_shows_the_refusal_not_an_empty_card() {
    let book = builds();
    let mut cx = in_another_view(&book);
    let unavailable = "approvals is not answering";
    cx.host()
        .handle::<Asks<approvals::Approvals>>(move |query| match query {
            Query::LinkActions { .. } => Err(Error::new("unavailable", unavailable)),
            other => book.answer(other),
        });
    cx.open::<Requests>();
    sign_in(&cx, ORTHORY);
    cx.host().stream::<HostRoute>().send("3".into());
    cx.run_until_parked();
    assert!(!shows(&cx, "approval-verb-0"));
    assert!(cx.has_text(unavailable), "{:?}", cx.texts());
}

#[test]
fn the_one_op_of_several_is_the_kernels_bulk() {
    let (_, ops) = several();
    let (program, op) = approvals::as_one(ops.clone());
    assert_eq!(program, abi::bulk::PROGRAM);
    let steps = ops.into_iter().map(|op| Step {
        target: op.program,
        payload: op.payload,
        fills: Vec::new(),
    });
    let steps = steps.collect();
    assert_eq!(abi::decode::<Bulk>(&op).unwrap(), Bulk { steps });
}
