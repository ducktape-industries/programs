//! The notifier on a network whose programs answer as they do there: whom it says the person can ask,
//! what it sends for a question, and that a key handed again is posted once.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use agents_trait::AskableAgent;
use messaging_trait::{Address, Message, Resource};
use programs_role::Contract as Programs;
use questions_trait::Opened;
use view::methods::{
    HostSession, Interface, Method, Query as Asked, Session, SlotAskee, SlotQuestions, Submit,
};
use view::testing::{FakeHost, StreamSender, TestNotifier, applied, refused};

use super::*;

const ME: u64 = 7;
const CHAIN: &str = "testnet#0a1b2c3d";
const TALKS: &str = "acme/talks";

/// What the network holds: who takes questions, and the conversation each posted message stands in.
#[derive(Clone)]
struct Net {
    takes_questions: Option<&'static str>,
    posted: Rc<RefCell<BTreeMap<String, Resource>>>,
}

impl Default for Net {
    fn default() -> Self {
        Self {
            takes_questions: Some(TALKS),
            posted: Rc::default(),
        }
    }
}

struct Seat {
    cx: TestNotifier<SidebarNotices>,
    host: FakeHost,
    questions: StreamSender<WatchSlotQuestions>,
    sessions: StreamSender<HostSession>,
}

impl Net {
    fn answers(&self, host: &FakeHost) {
        host.never::<Asked<notifications_trait::Asked>>();
        host.fills(questions_trait::NAME, self.takes_questions);
        host.handle::<Asked<Programs>>(|query| match query {
            programs_role::Query::Program(program) => Ok(programs_role::Reply::Program {
                height: 1,
                entry: Some(programs_role::Entry {
                    program,
                    code: abi::BlobId::Sha256([1; 32]),
                    params: Vec::new(),
                }),
            }),
            other => panic!("unexpected query: {other:?}"),
        });
        host.handle::<Asked<agents_trait::Asked>>(|query| match query {
            agents_trait::Query::Askable { .. } => {
                Ok(agents_trait::Reply::Askable(agents_trait::PageRows {
                    items: vec![AskableAgent {
                        agent: 17,
                        name: "chief".into(),
                    }],
                    next: None,
                }))
            }
            other => panic!("unexpected query: {other:?}"),
        });
        let posted = self.posted.clone();
        host.handle::<Asked<messaging_trait::Asked>>(move |query| match query {
            messaging_trait::Query::Message { message_id, .. } => {
                let posted = posted.borrow();
                let said = posted.get(&message_id).map(|resource| Message {
                    at: Address::of(resource.clone()),
                    ..Message::by(messaging_trait::Principal::Account(ME))
                });
                Ok(messaging_trait::Reply::Message(said))
            }
            other => panic!("unexpected query: {other:?}"),
        });
    }

    /// The seat's notifier on this network, every op of which `answer` answers.
    fn seat(
        &self,
        answer: impl FnMut(SlotOp) -> Option<Result<Submitted, Error>> + 'static,
    ) -> Seat {
        let mut cx = TestNotifier::<SidebarNotices>::new();
        let host = cx.host();
        self.answers(&host);
        host.handle_or_hold::<SlotSend>(answer);
        let questions = host.stream::<WatchSlotQuestions>();
        let sessions = host.stream::<HostSession>();
        cx.start();
        let mut seat = Seat {
            cx,
            host,
            questions,
            sessions,
        };
        seat.is_of(ME);
        seat
    }
}

impl Seat {
    fn is_of(&mut self, account: u64) {
        self.sessions.send(Session {
            signer: "0102".into(),
            account: Some(account),
            connected: true,
            chain_id: CHAIN.into(),
            ..Session::default()
        });
        self.cx.run_until_parked();
    }

    fn asks(&mut self, open: &[SlotQuestion]) {
        self.questions.send(SlotQuestions {
            open: open.to_vec(),
        });
        self.cx.run_until_parked();
    }

    fn ends(&self) -> Vec<(String, SlotEnd)> {
        let ends = self.host.requests::<EndSlotErrand>().into_iter();
        ends.map(|done| (done.key, done.end)).collect()
    }

    fn sent(&self) -> Vec<SlotOp> {
        self.host.requests::<SlotSend>()
    }
}

fn question(text: &str) -> SlotQuestion {
    SlotQuestion {
        key: "k1".into(),
        account: 17,
        text: text.into(),
    }
}

fn opened(talk: u64) -> Submitted {
    let at = asked_in(talk);
    applied(abi::encode(&Opened { at }))
}

fn sent_by<P: Interface>(op: &SlotOp) -> P::Op {
    let sent = Submit::<P>::decode_request(&view::wire::encode(&op.call));
    sent.expect("an op of the trait")
}

#[test]
fn the_app_is_told_whom_the_person_can_ask_once_it_says_it_asks() {
    let mut seat = Net::default().seat(|_| None);
    assert!(
        seat.host.requests::<SetSlotAskable>().is_empty(),
        "an app that draws no questions is told of nobody to ask"
    );
    seat.asks(&[]);
    let chief = SlotAskee {
        account: 17,
        name: "chief".into(),
    };
    assert_eq!(
        seat.host.requests::<SetSlotAskable>(),
        [SlotAskable::These(vec![chief])]
    );
}

#[test]
fn a_network_that_takes_no_questions_says_nobody_and_one_that_cannot_be_read_says_why() {
    let quiet = Net {
        takes_questions: None,
        ..Net::default()
    };
    let mut seat = quiet.seat(|_| None);
    seat.asks(&[]);
    assert_eq!(
        seat.host.requests::<SetSlotAskable>(),
        [SlotAskable::Nobody]
    );
    let mut seat = Net::default().seat(|_| None);
    (seat.host).refuse::<Asked<agents_trait::Asked>>("unauthorized", "only members read this");
    seat.asks(&[]);
    let told = seat.host.requests::<SetSlotAskable>();
    assert!(
        matches!(&told[..], [SlotAskable::Unread(why)] if !why.is_empty()),
        "{told:?}"
    );
}

#[test]
fn a_question_is_asked_once_and_answered_with_what_it_opened() {
    let mut seat = Net::default().seat(|_| Some(Ok(opened(31))));
    seat.asks(&[question("  where is the spec? ")]);
    seat.asks(&[question("  where is the spec? ")]);
    let sent = seat.sent();
    let [op] = &sent[..] else {
        panic!("asked once: {sent:?}");
    };
    assert_eq!(op.key, "k1");
    assert_eq!(op.call.target, TALKS);
    let asked = questions_trait::Op::Ask {
        agent: 17,
        message_id: "ask-k1".into(),
        blocks: messaging_trait::parse_message("where is the spec?"),
        talk: questions_trait::Talk::Going,
    };
    assert_eq!(sent_by::<questions_trait::Asked>(op), asked);
    let done = SlotEnd::Done {
        link: "duck://testnet-0a1b2c3d/@acme/talks/31".into(),
        place: String::new(),
    };
    assert_eq!(seat.ends(), [("k1".to_owned(), done)]);
}

#[test]
fn a_question_with_no_words_goes_on_in_the_conversation_with_that_agent() {
    let mut seat = Net::default().seat(|_| Some(Ok(opened(4))));
    seat.asks(&[question("")]);
    let opens = questions_trait::Op::Ask {
        agent: 17,
        message_id: "ask-k1".into(),
        blocks: Vec::new(),
        talk: questions_trait::Talk::Going,
    };
    assert_eq!(sent_by::<questions_trait::Asked>(&seat.sent()[0]), opens);
}

fn asked_in(talk: u64) -> Resource {
    Resource::new(TALKS, "talk", &talk.to_string())
}

#[track_caller]
fn assert_opened(seat: &Seat, talk: u64) {
    let ends = seat.ends();
    let [(_, SlotEnd::Done { link, .. })] = &ends[..] else {
        panic!("found, not refused: {ends:?}");
    };
    let ends_so = format!("/talks/{talk}");
    assert!(link.ends_with(&ends_so), "{link}");
}

#[test]
fn a_question_already_posted_under_its_key_is_found_and_nothing_is_sent() {
    let net = Net::default();
    (net.posted.borrow_mut()).insert("ask-k1".into(), asked_in(31));
    let mut seat = net.seat(|_| Some(Ok(refused("consent_refused", "declined"))));
    seat.asks(&[question("where is the spec?")]);
    assert!(seat.sent().is_empty());
    assert_opened(&seat, 31);
}

#[test]
fn a_question_that_lands_as_it_is_sent_again_is_found_by_its_key() {
    let net = Net::default();
    let posted = net.posted.clone();
    let mut seat = net.seat(move |_| {
        (posted.borrow_mut()).insert("ask-k1".into(), asked_in(31));
        Some(Ok(refused("already_exists", "it is posted")))
    });
    seat.asks(&[question("where is the spec?")]);
    assert_opened(&seat, 31);
}

#[test]
fn what_cannot_be_looked_for_is_in_doubt_and_nothing_is_sent() {
    let mut seat = Net::default().seat(|_| None);
    (seat.host).refuse::<Asked<messaging_trait::Asked>>("not_connected", "the node is away");
    seat.asks(&[question("where is the spec?")]);
    assert_eq!(seat.ends(), [("k1".to_owned(), SlotEnd::InDoubt)]);
    assert!(seat.sent().is_empty());
}

#[test]
fn an_errand_whose_op_the_notifier_before_sent_is_in_doubt() {
    let out_already = || Error::new(refusal::NEEDS_GESTURE, "its op was sent");
    let mut seat = Net::default().seat(move |_| Some(Err(out_already())));
    seat.asks(&[question("where is the spec?")]);
    assert_eq!(seat.ends(), [("k1".to_owned(), SlotEnd::InDoubt)]);
}

#[test]
fn an_errand_ends_in_doubt_with_the_seat_of_who_pressed_it_and_goes_only_as_it_is_sent_again() {
    let mut seat = Net::default().seat(|_| None);
    seat.asks(&[question("where is the spec?")]);
    assert_eq!(seat.sent().len(), 1);
    seat.is_of(ME + 1);
    assert_eq!(seat.ends(), [("k1".to_owned(), SlotEnd::InDoubt)]);
    seat.asks(&[question("where is the spec?")]);
    assert_eq!(seat.sent().len(), 1, "another account sends nothing");
    seat.is_of(ME);
    assert_eq!(seat.ends().len(), 1, "it ends once");
    seat.asks(&[]);
    seat.asks(&[question("where is the spec?")]);
    assert_eq!(seat.sent().len(), 2);
}

#[test]
fn a_question_whose_end_is_not_known_is_in_doubt_and_goes_again_only_as_the_person_sends_it() {
    let doubt = || Submitted::InDoubt {
        frame: [0; 32],
        until: 0,
    };
    let mut seat = Net::default().seat(move |_| Some(Ok(doubt())));
    seat.asks(&[question("where is the spec?")]);
    assert_eq!(seat.ends(), [("k1".to_owned(), SlotEnd::InDoubt)]);
    assert_eq!(seat.sent().len(), 1);
    seat.asks(&[]);
    seat.asks(&[question("where is the spec?")]);
    assert_eq!(seat.sent().len(), 2);
}

#[test]
fn what_a_program_refuses_is_said_to_the_person() {
    let refusal = || refused("unauthorized", "only members post here");
    let mut seat = Net::default().seat(move |_| Some(Ok(refusal())));
    seat.asks(&[question("where is the spec?")]);
    let ends = seat.ends();
    assert!(
        matches!(&ends[..], [(_, SlotEnd::Refused(why))] if !why.is_empty()),
        "{ends:?}"
    );
}
