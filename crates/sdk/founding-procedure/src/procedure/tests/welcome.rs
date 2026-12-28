use super::*;

#[derive(Default, Debug, PartialEq, Eq)]
pub(super) enum Welcome {
    #[default]
    NotDelivered,
    Asking,
    Posting,
    Posted,
    Failed,
    Silent,
    Retrying,
    Closed,
    PostedWhileWorking,
    Waiting,
    Booked,
    Streaming,
}

const THREAD: u64 = 7;

impl Welcome {
    pub(super) fn advance(&mut self) {
        *self = match self {
            Self::NotDelivered => panic!("harness writes nothing: no notice tagged chief"),
            Self::Retrying => Self::Asking,
            Self::Waiting | Self::Booked | Self::Streaming => Self::Asking,
            Self::Asking => Self::Posting,
            Self::Posting => Self::Posted,
            other => panic!("unexpected wait after {other:?}"),
        };
    }

    pub(super) fn notified(&mut self, op: &[u8]) {
        let conversations::Op::Notify { notice, text, .. } = decoded(op) else {
            panic!("the procedure sends conversations only the founded notice");
        };
        let [chief] = notice.concerns.as_slice() else {
            panic!("the founded notice concerns chief alone");
        };
        let tag = format!("<@{chief}>");
        let tags_chief = text.is_some_and(|text| text.contains(&tag));
        if !tags_chief {
            return;
        }
        *self = match std::mem::take(self) {
            Self::NotDelivered => Self::Asking,
            Self::Silent => Self::Retrying,
            other => panic!("a founded notice after {other:?}"),
        };
    }

    fn thread(&self, agent: u64) -> Option<harness::ThreadRow> {
        if *self == Self::NotDelivered {
            return None;
        }
        let asking = match self {
            Self::Asking => harness::Asking::Asked { upto: 1 },
            _ => harness::Asking::Idle,
        };
        Some(harness::ThreadRow {
            id: THREAD,
            agent,
            manager: FOUNDER_ACCOUNT,
            place: String::new(),
            title: String::new(),
            opened: 1,
            closed: *self == Self::Closed,
            frames: 1,
            last_input: 1,
            seen: 1,
            last_stop: None,
            asking,
            open_calls: u32::from(matches!(self, Self::Posting | Self::PostedWhileWorking)),
            held: 0,
            sealed: 0,
            base: 1,
            tail_from: 1,
            summary: None,
            context: harness::Context::Measured(0),
            compact_before: None,
            last_height: 1,
            last_time: 0,
        })
    }

    pub(super) fn harness(&self, asked: harness::Query) -> Vec<u8> {
        abi::encode(&match asked {
            harness::Query::ThreadAt { agent, place } => {
                assert_eq!(place, "chat/founders");
                harness::Reply::Thread(self.thread(agent))
            }
            harness::Query::LastTurn { thread } => {
                assert_eq!(thread, THREAD);
                let answered = matches!(
                    self,
                    Self::Posting
                        | Self::Posted
                        | Self::Silent
                        | Self::Retrying
                        | Self::PostedWhileWorking
                        | Self::Waiting
                        | Self::Booked
                        | Self::Streaming
                );
                harness::Reply::LastTurn(answered.then_some(2))
            }
            harness::Query::Wakes { thread } => {
                assert_eq!(thread, THREAD);
                let wakes = match self {
                    Self::Asking => vec![harness::Wake::Turn],
                    Self::Posting | Self::PostedWhileWorking => {
                        vec![harness::Wake::Calls { open: 1 }]
                    }
                    Self::Waiting => vec![harness::Wake::UnderWay {
                        ticket: 1,
                        program: "ducktape-industries/forge".into(),
                        about: None,
                        since: 2,
                    }],
                    Self::Booked => vec![harness::Wake::Booking { entry: 2 }],
                    Self::Streaming => vec![harness::Wake::Stream { watch: 3 }],
                    _ => Vec::new(),
                };
                harness::Reply::Wakes(wakes)
            }
            harness::Query::FinalErrors { .. } => {
                let failure = (*self == Self::Failed).then(|| harness::FinalError {
                    thread: THREAD,
                    text: "No model account available".into(),
                    frame: 2,
                    height: 2,
                    time: 0,
                    since: 2,
                    count: 1,
                });
                let mut errors = page(failure.into_iter().collect());
                errors.height = 2;
                harness::Reply::FinalErrors(errors)
            }
            other => panic!("unexpected harness query {other:?}"),
        })
    }

    pub(super) fn conversations(&self, query: &[u8]) -> Vec<u8> {
        let conversations::Query::HasPosted { resource, .. } = decoded(query) else {
            panic!("expected a check of chief's first post");
        };
        assert_eq!(
            resource,
            conversations::Resource::new(chat::PROGRAM, "room", "founders")
        );
        let posted = matches!(self, Self::Posted | Self::PostedWhileWorking);
        abi::encode(&conversations::Reply::HasPosted(posted))
    }
}

#[test]
fn waits_past_delivery_and_model_output_until_the_welcome_is_posted() {
    let fake = Fake::default();
    run(&fake, new()).unwrap();
    assert_eq!(fake.chain.borrow().welcome, Welcome::Posted);
}

#[test]
fn reports_the_failed_model_request_to_the_founder() {
    let fake = Fake::default();
    fake.chain.borrow_mut().welcome = Welcome::Failed;
    assert_eq!(
        run(&fake, new()).unwrap_err(),
        "The AI didn't answer: No model account available"
    );
    let shown = fake.shown.borrow();
    assert_eq!(shown[1].progress, Progress::Failed);
    assert_eq!(shown[1].caption, "chief hasn't greeted you yet");
    let mut parts = shown[1].parts.iter();
    let failed = parts.find(|part| part.progress == Progress::Failed);
    assert_eq!(failed.unwrap().title, "chief's first message");
}

#[test]
fn finishing_without_posting_in_founders_is_not_a_welcome() {
    let fake = Fake::default();
    fake.chain.borrow_mut().welcome = Welcome::Silent;
    assert!(run(&fake, new()).is_err());
}

#[test]
fn a_failed_turn_restarts_only_on_an_explicit_retry_and_a_post_survives_resume() {
    let fake = Fake::default();
    let retry = format!("{} Retry", harness::PROGRAM);
    let retries = || {
        let sent = ops(&fake, harness::PROGRAM);
        sent.iter().filter(|op| **op == retry).count()
    };
    fake.chain.borrow_mut().welcome = Welcome::Failed;
    run(&fake, new()).unwrap_err();
    run(&fake, resume(Action::Continue)).unwrap_err();
    assert_eq!(retries(), 0);
    run(&fake, resume(Action::Retry)).unwrap();
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(retries(), 1);
    assert_eq!(fake.chain.borrow().welcome, Welcome::Posted);
}

#[test]
fn retry_waits_through_the_previous_idle_turn_and_sends_only_one_new_notice() {
    let fake = Fake::default();
    fake.chain.borrow_mut().welcome = Welcome::Silent;
    run(&fake, new()).unwrap_err();
    run(&fake, resume(Action::Continue)).unwrap_err();
    assert!(ops(&fake, "ducktape-industries/conversations").is_empty());
    run(&fake, resume(Action::Retry)).unwrap();
    assert_eq!(fake.chain.borrow().welcome, Welcome::Posted);
    run(&fake, resume(Action::Continue)).unwrap();
    assert_eq!(
        ops(&fake, "ducktape-industries/conversations"),
        ["ducktape-industries/conversations Notify"]
    );
}

#[test]
fn a_closed_conversation_without_a_post_stops_instead_of_waiting() {
    let fake = Fake::default();
    fake.chain.borrow_mut().welcome = Welcome::Closed;
    assert!(run(&fake, new()).unwrap_err().contains("closed"));
}

#[test]
fn a_post_can_arrive_while_the_call_is_still_open() {
    let fake = Fake::default();
    fake.chain.borrow_mut().welcome = Welcome::PostedWhileWorking;
    run(&fake, new()).unwrap();
    assert!(ops(&fake, "ducktape-industries/conversations").is_empty());
}

#[test]
fn an_idle_row_with_an_outstanding_wake_is_not_a_silent_turn() {
    for work in [Welcome::Waiting, Welcome::Booked, Welcome::Streaming] {
        let fake = Fake::default();
        fake.chain.borrow_mut().welcome = work;
        run(&fake, new()).unwrap();
        assert_eq!(fake.chain.borrow().welcome, Welcome::Posted);
        assert!(ops(&fake, "ducktape-industries/conversations").is_empty());
    }
}
