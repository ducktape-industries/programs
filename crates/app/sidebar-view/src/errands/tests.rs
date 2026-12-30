//! The notifier on a network whose programs answer as they do there: whom it says the person can ask,
//! what it sends for a question and a report, and that a key handed again is posted once.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use agents_trait::AskableAgent;
use messaging_trait::Message;
use programs::Programs;
use questions_trait::Opened;
use resource_trait::{Described, Label, What};
use rooms_trait::PageRows;
use view::methods::{
    HostSession, Interface, Method, Query as Asked, Session, SlotAskee, SlotQuestions, SlotReports,
    Submit,
};
use view::testing::{FakeHost, StreamSender, TestNotifier, applied, refused};

use super::*;

const ME: u64 = 7;
const CHAIN: &str = "testnet#0a1b2c3d";
const QA_ROOM: &str = "channel-qa";
const TALKS: &str = "acme/talks";
const ROOMS: &str = "acme/rooms";

/// What the network holds: who takes questions, its rooms, where its profile sends reports, and the
/// conversation each posted message stands in.
#[derive(Clone)]
struct Net {
    takes_questions: Option<&'static str>,
    rooms: Vec<(&'static str, &'static str)>,
    reports: Option<&'static str>,
    posted: Rc<RefCell<BTreeMap<String, Resource>>>,
}

impl Default for Net {
    fn default() -> Self {
        Self {
            takes_questions: Some(TALKS),
            rooms: vec![(QA_ROOM, "qa"), ("channel-other", "qa-notes")],
            reports: None,
            posted: Rc::default(),
        }
    }
}

struct Seat {
    cx: TestNotifier<SidebarNotices>,
    host: FakeHost,
    questions: StreamSender<WatchSlotQuestions>,
    reports: StreamSender<WatchSlotReports>,
    sessions: StreamSender<HostSession>,
}

impl Net {
    fn answers(&self, host: &FakeHost) {
        host.never::<Asked<notifications_trait::Asked>>();
        host.fills(questions_trait::NAME, self.takes_questions);
        host.fills(rooms_trait::NAME, Some(ROOMS));
        host.handle::<Asked<Programs>>(|query| match query {
            programs::Query::Program(program) => Ok(programs::Reply::Program {
                height: 1,
                entry: Some(programs::Entry {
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
        let rooms = self.rooms.clone();
        host.handle::<Asked<rooms_trait::Asked>>(move |query| match query {
            rooms_trait::Query::Named { starts, .. } => {
                assert_eq!(starts, "qa");
                let items = rooms.iter().map(|(id, name)| RoomName {
                    id: (*id).into(),
                    name: (*name).into(),
                });
                Ok(rooms_trait::Reply::Rooms(PageRows {
                    items: items.collect(),
                    next: None,
                }))
            }
            other => panic!("unexpected query: {other:?}"),
        });
        let reports = self.reports;
        host.handle::<Asked<profile_trait::Asked>>(move |query| match query {
            profile_trait::Query::Entries { names } => {
                assert_eq!(names, ["reports"]);
                let link = reports.map(|link| Value::Text(link.into()));
                Ok(profile_trait::Reply::Entries(vec![link]))
            }
            other => panic!("unexpected query: {other:?}"),
        });
        let posted = self.posted.clone();
        host.handle::<Asked<questions_trait::Asked>>(move |query| {
            let questions_trait::Query::Put { message_id } = query;
            let posted = posted.borrow();
            let at = posted.get(&message_id).cloned();
            Ok(questions_trait::Reply::Put(at.map(opened_at)))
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
        host.handle::<Asked<resource_trait::Asked>>(|query| {
            let resource_trait::Query::Describe { what } = query else {
                panic!("unexpected query: {query:?}");
            };
            let (at, title) = match what {
                What::Link { tail } => {
                    assert_eq!(tail, ["3"]);
                    (Resource::new("guild/bugs", "board", "3"), "Bugs")
                }
                What::Object { kind, id, .. } => {
                    let title = if id == QA_ROOM { "qa" } else { "Bugs" };
                    (Resource::new("", &kind, &id), title)
                }
            };
            Ok(resource_trait::Reply::Described(Some(Described {
                at: Address::of(at),
                seq: None,
                label: Some(Label {
                    title: title.into(),
                    path: Vec::new(),
                }),
            })))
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
        let reports = host.stream::<WatchSlotReports>();
        let sessions = host.stream::<HostSession>();
        cx.start();
        let mut seat = Seat {
            cx,
            host,
            questions,
            reports,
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

    fn reports(&mut self, open: &[SlotReport]) {
        self.reports.send(SlotReports {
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

fn report() -> SlotReport {
    SlotReport {
        key: "k2".into(),
        title: "Chat stopped".into(),
        details: "app 1.2.3".into(),
    }
}

fn there(place: &str) -> SlotEnd {
    SlotEnd::Done {
        link: String::new(),
        place: place.into(),
    }
}

fn opened_at(at: Resource) -> Opened {
    Opened {
        path: vec![at.id.clone()],
        at,
    }
}

fn opened(talk: u64) -> Submitted {
    applied(abi::encode(&opened_at(asked_in(talk))))
}

fn sent_by<P: Interface>(op: &SlotOp) -> P::Op {
    let sent = Submit::<P>::decode_request(&view::wire::encode(&op.call));
    sent.expect("an op of the trait")
}

fn posts_to(op: &SlotOp) -> (Address, String, Vec<Block>) {
    match sent_by::<messaging_trait::Asked>(op) {
        messaging_trait::Op::Post(Post {
            at,
            message_id,
            said: Said::Blocks(blocks),
            author: None,
        }) => (at, message_id, blocks),
        other => panic!("a report is posted in a thread of its own: {other:?}"),
    }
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
    let opens = questions_trait::Op::Open { agent: 17 };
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
    (seat.host).refuse::<Asked<questions_trait::Asked>>("not_connected", "the node is away");
    (seat.host).refuse::<Asked<messaging_trait::Asked>>("not_connected", "the node is away");
    seat.asks(&[question("where is the spec?")]);
    seat.reports(&[report()]);
    let doubts = ["k1", "k2"].map(|key| (key.to_owned(), SlotEnd::InDoubt));
    assert_eq!(seat.ends(), doubts);
    assert!(seat.sent().is_empty());
}

#[test]
fn an_errand_whose_op_the_notifier_before_sent_is_in_doubt() {
    let out_already = || Error::new(refusal::NEEDS_GESTURE, "its op was sent");
    let mut seat = Net::default().seat(move |_| Some(Err(out_already())));
    seat.asks(&[question("where is the spec?")]);
    seat.reports(&[report()]);
    let doubts = ["k1", "k2"].map(|key| (key.to_owned(), SlotEnd::InDoubt));
    assert_eq!(seat.ends(), doubts);
}

#[test]
fn an_errand_ends_in_doubt_with_the_seat_of_who_pressed_it_and_goes_only_as_it_is_sent_again() {
    let mut seat = Net::default().seat(|_| None);
    seat.asks(&[question("where is the spec?")]);
    seat.reports(&[report()]);
    assert_eq!(seat.sent().len(), 2);
    seat.is_of(ME + 1);
    let doubts = ["k1", "k2"].map(|key| (key.to_owned(), SlotEnd::InDoubt));
    assert_eq!(seat.ends(), doubts);
    seat.asks(&[question("where is the spec?")]);
    assert_eq!(seat.sent().len(), 2, "another account sends none of them");
    seat.is_of(ME);
    assert_eq!(seat.ends().len(), 2, "each ends once");
    seat.asks(&[]);
    seat.asks(&[question("where is the spec?")]);
    assert_eq!(seat.sent().len(), 3);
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
fn a_report_goes_to_the_one_open_qa_room_and_says_where_it_went() {
    let mut seat = Net::default().seat(|_| Some(Ok(applied(Vec::new()))));
    seat.reports(&[report()]);
    let (at, message_id, blocks) = posts_to(&seat.sent()[0]);
    assert_eq!(at, Address::of(rooms_trait::room(ROOMS, QA_ROOM)));
    assert_eq!(message_id, "report-k2");
    let details = Block::Code {
        lang: None,
        text: "app 1.2.3".into(),
    };
    assert_eq!(blocks, [Block::paragraph("Chat stopped"), details]);
    assert_eq!(seat.ends(), [("k2".to_owned(), there("#qa"))]);
}

#[test]
fn a_report_goes_where_the_networks_profile_sends_it_before_any_room() {
    let net = Net {
        reports: Some("duck://testnet-0a1b2c3d/@guild/bugs/3"),
        ..Net::default()
    };
    let mut seat = net.seat(|_| Some(Ok(applied(Vec::new()))));
    seat.reports(&[report()]);
    let (at, _, _) = posts_to(&seat.sent()[0]);
    assert_eq!(at, Address::of(Resource::new("guild/bugs", "board", "3")));
    assert_eq!(seat.ends(), [("k2".to_owned(), there("Bugs"))]);
}

#[test]
fn a_report_with_no_one_place_to_go_is_refused_and_nothing_is_sent() {
    let rooms = [vec![], vec![("a", "qa"), ("b", "app/qa")]];
    for rooms in rooms {
        let net = Net {
            rooms,
            ..Net::default()
        };
        let mut seat = net.seat(|_| None);
        seat.reports(&[report()]);
        let ends = seat.ends();
        assert!(
            matches!(&ends[..], [(_, SlotEnd::Refused(why))] if why.contains("#qa")),
            "{ends:?}"
        );
        assert!(seat.sent().is_empty());
    }
}

#[test]
fn a_report_already_posted_under_its_key_is_not_posted_again() {
    let net = Net::default();
    (net.posted.borrow_mut()).insert("report-k2".into(), rooms_trait::room(ROOMS, QA_ROOM));
    let mut seat = net.seat(|_| None);
    seat.reports(&[report()]);
    assert!(seat.sent().is_empty());
    assert_eq!(seat.ends(), [("k2".to_owned(), there("#qa"))]);
}

#[test]
fn what_a_program_refuses_is_said_to_the_person() {
    let refusal = || refused("unauthorized", "only members post here");
    let mut seat = Net::default().seat(move |_| Some(Ok(refusal())));
    seat.reports(&[report()]);
    let ends = seat.ends();
    assert!(
        matches!(&ends[..], [(_, SlotEnd::Refused(why))] if !why.is_empty()),
        "{ends:?}"
    );
}
