//! A model node's runs against a fake host: a call whose account is gone, expired or never connected
//! is given back unsent, one cut after it was sent fails, one whose run broke fails with why, one a
//! restart left is lost, a streamed one writes what its provider says and never its silence, and is
//! cut where one event goes on past what a block carries, and a picture a call names by its blobs is
//! read on this node and sent whole. A turn whose asker wants only what it acts on lands so, and is
//! said on its attempt's feed as it forms, to the listeners model admits. A talk whose words an app told is
//! answered round after round with no app there. One the chain ended meanwhile is answered by nobody.
use std::cell::Cell;
use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;

use abi::open::{Later, Open};
use abi::role::halo::http::{self, Head, Method, Opened};
use abi::role::halo::{self, BlobsRead, Event, LaneAsk, QueryHere, SecretAsk, Seeding};
use abi::{BLOCK_BYTES, Blob, BlobId, Scheme};
use contract::{Answer, Ask, Attempt, Call, Delivery, End, Evidence, Op, Report, Use};
use model_wire::pace::Pace;
use program::awaiting::{Step, resume, start};
use program::{Called, Error, MockHost, code};
use serde_json::{Value, json};
use store::{Map, Set};

use crate::accounts::{Account, Auth, Grant};
use crate::{ModelHalo, RESTARTED, adapters_here};

mod adapting;
mod forming;
mod hearing;
mod talking;

/// A key that something can be sealed to, which not every 32 bytes are.
const NODE: [u8; 32] = [9; 32];
const CALLS: Map<u64, (Call, u64)> = Map::new("queue/call/");
const ASSIGNED: Set<(Vec<u8>, u64)> = Set::new("queue/assigned/");
const NOW: u64 = 1_000;
const BODY: BlobId = BlobId::Sha256([1; 32]);

fn attempt() -> Attempt {
    let account = model::registered(&("anthropic".to_owned(), "a".to_owned()), Some(7));
    Attempt {
        call: 1,
        turn: 1,
        account,
    }
}

fn call() -> Call {
    let ask = Ask {
        account: "a".into(),
        provider: "anthropic".into(),
        head: Head {
            method: Method::Get,
            target: model_wire::LISTED.into(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        own: Later(None),
    };
    Call {
        id: 1,
        requester: "harness".into(),
        ask: abi::encode(&ask),
        node: NODE.to_vec(),
        delivery: Delivery::Whole,
        assigned: 5,
    }
}

fn account(auth: Auth) -> Account {
    Account {
        registration: Some(7),
        name: "a".into(),
        provider: "anthropic".into(),
        base: "https://api.anthropic.com".into(),
        auth,
        headers: Vec::new(),
    }
}

fn keyed() -> Account {
    account(Auth::Key {
        header: "x-api-key".into(),
        value: "k".into(),
    })
}

fn placement(grants: Vec<halo::Capability>) -> Vec<u8> {
    abi::encode(&halo::Placement {
        id: 1,
        node: NODE.to_vec(),
        program: contract::PROGRAM.into(),
        code: BlobId::Sha256([0; 32]),
        grants,
        folder: None,
        by: 0,
        since: 0,
    })
}

struct Cut {
    after: u64,
    fails: Option<&'static str>,
}

struct Node {
    attempt: Attempt,
    call: Call,
    blobs: BTreeMap<BlobId, Vec<u8>>,
    unreadable: Option<BlobId>,
    sent: Vec<u8>,
    status: u16,
    says: Option<VecDeque<Vec<u8>>>,
    /// How many pieces of its answer came, a millisecond apart.
    came: u64,
    cut: Option<Cut>,
    tells_pace: bool,
    accounts: Vec<Account>,
    grants: Vec<halo::Capability>,
    opens: Error,
    asked: Vec<String>,
    landed: Vec<Op>,
    /// The landing the chain refuses, by how many landed before it.
    refuses: Option<usize>,
    refusal: Error,
    /// The landing the chain answers that whoever asked has had enough, by how many landed before it.
    enough: Option<usize>,
    /// How many pieces of the answer come before a landing is answered.
    lands_after: u64,
    lane: Vec<LaneAsk>,
    has_feeds: bool,
    /// How many pieces of the answer come before the chain ends the call.
    over_after: Option<u64>,
    open: Rc<Cell<bool>>,
    /// The program whose code answers nothing here.
    fails: Option<&'static str>,
    /// What a run of an encrypted talk is answered.
    talks: Option<talking::Talks>,
}

impl Node {
    fn holding(accounts: Vec<Account>) -> Node {
        Node {
            attempt: attempt(),
            call: call(),
            blobs: BTreeMap::new(),
            unreadable: None,
            sent: Vec::new(),
            status: 200,
            says: None,
            came: 0,
            cut: None,
            tells_pace: true,
            accounts,
            grants: vec![halo::Capability::Secrets],
            opens: Error::new(code::WRONG_STATE, "the connection closed"),
            asked: Vec::new(),
            landed: Vec::new(),
            refuses: None,
            refusal: Error::new(code::WRONG_STATE, "the report is refused"),
            enough: None,
            lands_after: 0,
            lane: Vec::new(),
            has_feeds: true,
            over_after: None,
            open: Rc::new(Cell::new(true)),
            fails: None,
            talks: None,
        }
    }

    fn streaming_a_turn_of_openai(says: &[Value]) -> Node {
        Node::streaming(says, Vec::new())
    }

    fn asking(provider: &str, base: &str, target: &str, request: &model_wire::Request) -> Node {
        let account = Account {
            provider: provider.into(),
            base: base.into(),
            ..keyed()
        };
        let ask = Ask {
            account: "a".into(),
            provider: provider.into(),
            head: Head {
                method: Method::Post,
                target: target.into(),
                headers: Vec::new(),
            },
            body: vec![BODY],
            own: Later(None),
        };
        Node {
            attempt: Attempt {
                account: model::registered(&(provider.to_owned(), "a".to_owned()), Some(7)),
                ..attempt()
            },
            call: Call {
                ask: abi::encode(&ask),
                ..call()
            },
            blobs: BTreeMap::from([(BODY, serde_json::to_vec(request).unwrap())]),
            ..Node::holding(vec![account])
        }
    }

    fn streaming(says: &[Value], messages: Vec<model_wire::Message>) -> Node {
        let request = model_wire::Request {
            model: "gpt-test".into(),
            messages,
            ..model_wire::Request::default()
        };
        let mut node = Node::asking(
            "openai",
            "https://api.openai.com/v1",
            model_wire::TURN,
            &request,
        );
        node.call.delivery = Delivery::Batches {
            deliver: Vec::new(),
        };
        let says = says.iter().map(|event| format!("data: {event}\n\n"));
        node.says = Some(says.map(String::into_bytes).collect());
        node
    }

    fn answered(&mut self, asked: &Called) -> Result<Vec<u8>, Error> {
        self.asked.push(asked.target.clone());
        if asked.target == halo::QUERY_HERE {
            let QueryHere { program, .. } = abi::decode(&asked.payload).unwrap();
            if self.fails == Some(&*program) {
                return Err(Error::new(code::WRONG_STATE, "the program trapped"));
            }
        }
        if let Some(answer) = adapters_here::answered(asked) {
            return answer;
        }
        if let Some(talks) = &mut self.talks
            && let Some(answer) = talks.answered((&self.call, &self.attempt), asked)
        {
            return answer;
        }
        match asked.target.as_str() {
            halo::PLACEMENT => Ok(placement(self.grants.clone())),
            halo::BLOBS_READ => {
                let ask: BlobsRead = abi::decode(&asked.payload).unwrap();
                let out_of_reach = self.unreadable.is_some_and(|id| ask.ids.contains(&id));
                if out_of_reach {
                    return Err(Error::new(code::WRONG_STATE, "no storage answers"));
                }
                let read = ask.ids.iter().map(|id| {
                    let body = self.blobs.get(id)?.clone();
                    let kind = "part".into();
                    Some(Blob { kind, body })
                });
                Ok(abi::encode(&read.collect::<Vec<_>>()))
            }
            halo::SECRETS => {
                let SecretAsk::Get { name } = abi::decode(&asked.payload).unwrap() else {
                    panic!("a call only reads this node's secrets");
                };
                let accounts = (name == crate::accounts::ACCOUNTS)
                    .then(|| serde_json::to_vec(&self.accounts).unwrap());
                Ok(abi::encode(&accounts))
            }
            halo::HTTP_WHILE | halo::HTTP_NEXT if self.over_after == Some(self.came) => {
                self.open.set(false);
                Err(Error::new(code::STALE, "the row it was sent for is gone"))
            }
            halo::HTTP_WHILE if self.says.is_some() => {
                self.sent.clone_from(&asked.payload);
                Ok(abi::encode(&Opened {
                    status: self.status,
                    headers: Vec::new(),
                    stream: 1,
                }))
            }
            halo::HTTP_WHILE => Err(self.opens.clone()),
            halo::HTTP_NEXT => {
                if let Some(cut) = self.cut.as_ref().filter(|cut| cut.after == self.came) {
                    self.fails = cut.fails;
                    return Err(self.opens.clone());
                }
                let said = self.says.as_mut().and_then(VecDeque::pop_front);
                self.came += u64::from(said.is_some());
                Ok(abi::encode(&said))
            }
            halo::HTTP_PACE if self.tells_pace => Ok(abi::encode(&Open::of(&http::Pace {
                head_us: 1,
                newest_us: Some(self.came * 1_000),
            }))),
            halo::HTTP_PACE => Err(Error::new(
                code::UNSUPPORTED,
                "this halo serves no http.pace",
            )),
            halo::LAND => {
                let refused = self.refuses.take_if(|before| *before == self.landed.len());
                if refused.is_some() {
                    return Err(self.refusal.clone());
                }
                let (_, op): (String, Vec<u8>) = abi::decode(&asked.payload).unwrap();
                let enough = self.enough == Some(self.landed.len());
                let op = abi::decode(&op).unwrap();
                if let Some(talks) = &mut self.talks {
                    talks.hears_that_landed(&op);
                }
                self.landed.push(op);
                Ok(abi::encode(&enough))
            }
            halo::LANE if !self.has_feeds => Err(Error::new(
                code::INVALID_INPUT,
                "this lane ask does not decode",
            )),
            halo::LANE => {
                self.lane.push(abi::decode(&asked.payload).unwrap());
                Ok(Vec::new())
            }
            _ => Ok(abi::encode(&())),
        }
    }

    fn runs(&mut self, event: &Event) -> Result<(), Error> {
        let host = MockHost::default();
        let assignment = (0u8, self.attempt.clone(), 0u64, None::<String>, false, true);
        let held = [
            (CALLS.key(&1u64), abi::encode(&(self.call.clone(), 1u64))),
            (model::ASSIGNMENTS.key(&1u64), abi::encode(&assignment)),
        ];
        let open = self.open.clone();
        let rows = Box::new(move |_, asked: &[u8]| {
            let asked: abi::Scan = abi::decode(asked).unwrap();
            let rows = (held.clone().into_iter())
                .filter(|(key, _)| open.get() && *key == asked.lo)
                .map(|(key, value)| halo::Row { key, value })
                .collect();
            Ok(abi::encode(&halo::Rows { rows, next: None }))
        });
        host.borrow_mut()
            .siblings
            .insert(contract::PROGRAM.into(), rows);
        host.borrow_mut().verifier = Some(Box::new(talking::verifies));
        let env = || program::Env {
            height: 10,
            time: NOW,
            ..MockHost::env(contract::PROGRAM)
        };
        let mut step = start::<ModelHalo>(host.exec(env()), &abi::encode(event));
        let mut waiting = VecDeque::new();
        loop {
            let parked = match step {
                Step::Done(done) => return done,
                Step::Parked(parked) => parked,
            };
            for asked in host.take_calls() {
                let after = match asked.target == halo::LAND {
                    true => self.lands_after,
                    false => 0,
                };
                waiting.push_back((self.came + after, asked));
            }
            let due = waiting.iter().position(|(due, _)| *due <= self.came);
            let Some((_, asked)) = waiting.remove(due.unwrap_or_default()) else {
                panic!("a run waits on nothing it asked");
            };
            let answer = self.answered(&asked);
            step = resume(parked, env(), asked.ticket, answer);
        }
    }

    fn reported(&mut self, event: &Event) -> Report {
        self.runs(event).unwrap();
        let landed = std::mem::take(&mut self.landed);
        let [
            Op::Report {
                attempt: said,
                report,
            },
        ] = landed.as_slice()
        else {
            panic!("{landed:?}");
        };
        assert_eq!(*said, self.attempt);
        report.clone()
    }
}

fn written() -> Vec<(Vec<u8>, Option<Vec<u8>>)> {
    vec![(ASSIGNED.key(&(NODE.to_vec(), 1u64)), Some(Vec::new()))]
}

fn assigned() -> Event {
    Event::Changed {
        id: halo_queue::FOLLOWED,
        since: 4,
        height: 5,
        writes: written(),
    }
}

#[test]
fn a_call_whose_account_this_node_holds_no_more_is_given_back_unsent_and_its_account_is_gone() {
    let mut node = Node::holding(Vec::new());
    let Report::Unsent { why, gone: true } = node.reported(&assigned()) else {
        panic!("a call nothing was sent for goes to another account");
    };
    assert!(why.contains("holds no anthropic account a"), "{why}");
}

#[test]
fn a_call_whose_account_this_node_may_not_read_is_given_back_unsent_and_its_account_stays() {
    let mut node = Node::holding(vec![keyed()]);
    node.grants = Vec::new();
    let Report::Unsent { why, gone: false } = node.reported(&assigned()) else {
        panic!("an account is held still where the owner took secrets back");
    };
    assert!(why.contains("keep no secrets"), "{why}");
    assert!(!node.asked.iter().any(|asked| asked == halo::SECRETS));
}

fn grant_until(expires_at: u64) -> Grant {
    Grant {
        header: "authorization".into(),
        prefix: "Bearer ".into(),
        access: "old".into(),
        expires_at,
        refresh: "r".into(),
        token_url: "https://auth.example/token".into(),
        client_id: "client".into(),
        scopes: Vec::new(),
        form: false,
        refused: None,
        renewal: None,
        tried_early: false,
    }
}

#[test]
fn a_chatgpt_turn_refused_days_before_expiry_names_the_access_and_leaves_renewal_to_the_login() {
    let mut node = Node::streaming_a_turn_of_openai(&[]);
    let expires = NOW + 8 * 86_400_000;
    node.accounts[0].base = "https://chatgpt.com/backend-api/codex".into();
    node.accounts[0].auth = Auth::Grant(grant_until(expires));
    node.status = 401;
    let expired = json!({"error": {
        "code": "token_expired",
        "message": "Your authentication token has expired. Please try refreshing it."
    }});
    node.says = Some(VecDeque::from([expired.to_string().into_bytes()]));
    let report = node.reported(&assigned());
    assert!(matches!(report, Report::RefusedAccess { ends, .. } if ends == expires));
    assert_eq!(
        node.asked
            .iter()
            .filter(|name| *name == halo::HTTP_WHILE)
            .count(),
        1
    );
}

#[test]
fn a_call_whose_access_expired_is_given_back_unsent_and_its_account_stays() {
    let mut node = Node::holding(vec![account(Auth::Grant(grant_until(NOW)))]);
    let report = node.reported(&assigned());
    assert!(matches!(report, Report::Unsent { gone: false, .. }));
    assert!(!node.asked.iter().any(|asked| asked == halo::HTTP_WHILE));
}

#[test]
fn a_call_no_connection_opened_for_is_given_back_and_one_cut_after_it_was_sent_fails() {
    let mut node = Node::holding(vec![keyed()]);
    node.opens = Error::new(code::NOT_FOUND, "no route to the provider");
    let unsent = Report::Unsent {
        why: "no route to the provider".into(),
        gone: false,
    };
    assert_eq!(node.reported(&assigned()), unsent);
    node.opens = Error::new(code::UNAUTHORIZED, "the placement grants no http");
    let barred = node.reported(&assigned());
    assert!(matches!(barred, Report::Unsent { gone: false, .. }));
    node.opens = Error::new(code::WRONG_STATE, "the connection closed");
    let cut = Answer::Failed("the connection closed".into());
    let report = node.reported(&assigned());
    assert!(matches!(report, Report::Answer(answer, _) if answer == cut));
}

#[test]
fn a_call_the_chain_ended_is_answered_by_nobody() {
    let mut unopened = Node::holding(vec![keyed()]);
    unopened.over_after = Some(0);
    unopened.runs(&assigned()).unwrap();
    assert!(unopened.asked.iter().any(|asked| asked == halo::HTTP_WHILE));
    assert!(unopened.landed.is_empty(), "{:?}", unopened.landed);

    let mut streaming = Node::streaming_a_turn_of_openai(&a_long_silent_thought());
    streaming.over_after = Some(300);
    streaming.runs(&assigned()).unwrap();
    assert_eq!(streaming.came, 300);
    let only_words = (streaming.landed.iter()).all(|op| {
        let Op::Report { report, .. } = op else {
            return false;
        };
        matches!(report, Report::Events(_))
    });
    assert!(only_words, "{:?}", streaming.landed);
}

#[test]
fn a_call_whose_run_broke_fails_with_why_and_is_never_asked_again_as_one_a_restart_left_is() {
    let mut node = Node::holding(vec![keyed()]);
    let broke = Event::Unanswered {
        id: halo_queue::FOLLOWED,
        since: 4,
        height: 5,
        why: "the answer made this run trap".into(),
        writes: written(),
    };
    let unconfirmed = Evidence {
        outcome: Use::Unconfirmed,
        at: NOW,
        windows: Vec::new(),
    };
    let why = Answer::Failed("the answer made this run trap".into());
    assert_eq!(
        node.reported(&broke),
        Report::Answer(why, unconfirmed.clone())
    );
    let restarted = Event::Seeded {
        id: halo_queue::FOLLOWED,
        since: 9,
        height: 9,
        entries: vec![(ASSIGNED.key(&(NODE.to_vec(), 1u64)), Vec::new())],
        after: Seeding::Load,
    };
    let lost = Answer::Lost(RESTARTED.into());
    assert_eq!(node.reported(&restarted), Report::Answer(lost, unconfirmed));
}

fn reasoning(summary: &str) -> Value {
    json!({
        "type": "reasoning", "id": "rs_1",
        "summary": [{ "type": "summary_text", "text": summary }],
    })
}

fn thought(piece: &str) -> Value {
    json!({
        "type": "response.reasoning_summary_text.delta",
        "output_index": 0, "summary_index": 0, "delta": piece,
    })
}

fn a_long_silent_thought() -> Vec<Value> {
    let running = json!({
        "type": "response.in_progress",
        "response": { "id": "resp_1", "model": "gpt-test", "status": "in_progress" },
    });
    let silence = [thought(""), running].into_iter().cycle().take(600);
    let opened = json!({
        "type": "response.output_item.added", "output_index": 0,
        "item": { "type": "reasoning", "id": "rs_1", "summary": [] },
    });
    let done = json!({
        "type": "response.output_item.done", "output_index": 0, "item": reasoning("Hm."),
    });
    let completed = json!({
        "type": "response.completed",
        "response": {
            "id": "resp_1", "model": "gpt-test", "status": "completed",
            "output": [reasoning("Hm.")],
            "usage": { "input_tokens": 1, "output_tokens": 1 },
        },
    });
    let mut says = vec![opened];
    says.extend(silence);
    says.extend([thought("Hm."), done, completed]);
    says
}

fn pace_in(output: &[u8]) -> Option<Pace> {
    let response: http::Response = abi::decode(output).unwrap();
    assert_eq!(response.status, 200);
    Pace::of(&response.headers)
}

#[test]
fn an_answer_stands_without_its_pace_on_a_halo_that_cannot_tell_it() {
    let mut node = Node::streaming_a_turn_of_openai(&a_long_silent_thought());
    node.tells_pace = false;
    node.runs(&assigned()).unwrap();
    let Some(Op::Report {
        report: Report::Completed { output, .. },
        ..
    }) = node.landed.last()
    else {
        panic!("{:?}", node.landed);
    };
    assert_eq!(pace_in(output), None);
}

#[test]
fn a_model_that_streams_silence_writes_only_what_it_says() {
    let mut node = Node::streaming_a_turn_of_openai(&a_long_silent_thought());
    node.runs(&assigned()).unwrap();
    let mut said = Vec::new();
    let mut ended = None;
    for op in &node.landed {
        let Op::Report { report, .. } = op else {
            panic!("{op:?}");
        };
        let events = match report {
            Report::Events(events) => events,
            Report::Completed {
                last,
                events,
                output,
                ..
            } => {
                ended = Some((*events, pace_in(output)));
                last
            }
            other => panic!("{other:?}"),
        };
        said.extend(events.iter().map(|event| {
            let data = model_wire::event_data(&event.data).expect("an event says something");
            serde_json::from_str::<model_wire::Event>(&data).unwrap()
        }));
    }
    let [
        model_wire::Event::Block { .. },
        model_wire::Event::Delta { text, .. },
        model_wire::Event::End { .. },
        model_wire::Event::Reply(_),
    ] = said.as_slice()
    else {
        panic!("{} events: {said:?}", said.len());
    };
    let pace = Pace {
        first_us: 1_000,
        whole_us: 604_000,
        on: abi::hex(&NODE),
    };
    assert_eq!((text.as_str(), ended), ("Hm.", Some((4, Some(pace)))));
    assert!(
        node.landed.len() <= 5,
        "600 silent events add no write: {} ops",
        node.landed.len()
    );
}

#[test]
fn a_model_whose_event_never_ends_is_read_no_further_than_a_block_carries() {
    const PIECE: usize = 1 << 20;
    let mut node = Node::streaming_a_turn_of_openai(&[]);
    let pieces = 2 * BLOCK_BYTES / PIECE;
    node.says = Some(vec![vec![b'a'; PIECE]; pieces].into());
    node.runs(&assigned()).unwrap();
    let read = pieces - node.says.unwrap().len();
    assert_eq!(read, BLOCK_BYTES / PIECE + 1);
    let [
        Op::Report {
            report:
                Report::End {
                    events: 0,
                    end: End::Cut(why),
                    ..
                },
            ..
        },
    ] = node.landed.as_slice()
    else {
        panic!("{:?}", node.landed);
    };
    assert!(why.contains("more than a block carries"), "{why}");
}

#[test]
fn a_picture_a_call_names_by_its_blobs_is_sent_whole_and_one_no_node_gives_it_as_words() {
    let named = |blobs: &[BlobId]| model_wire::Shown::Kept {
        media: "image/png".into(),
        blobs: blobs.iter().map(|id| abi::hex(id.digest())).collect(),
    };
    let [first, second, gone, far] = [2, 3, 4, 5].map(|byte| BlobId::Sha256([byte; 32]));
    let shown = model_wire::UserBlock::Result {
        call: "v1".into(),
        failed: false,
        content: vec![named(&[first, second]), named(&[gone]), named(&[far])],
    };
    let message = model_wire::Message::User {
        blocks: vec![shown],
    };
    let mut node = Node::streaming(&[], vec![message]);
    node.blobs.insert(first, b"a picture ".to_vec());
    node.blobs.insert(second, b"in two chunks".to_vec());
    node.unreadable = Some(far);
    node.runs(&assigned()).unwrap();
    let sent = String::from_utf8_lossy(&node.sent);
    let whole = "data:image/png;base64,YSBwaWN0dXJlIGluIHR3byBjaHVua3M=";
    assert!(sent.contains(whole), "{sent}");
    for (blob, why) in [
        (gone, "this node does not hold it"),
        (far, "this node could not read it: no storage answers"),
    ] {
        let said = format!(
            "picture blob {}: not shown, as {why}",
            abi::hex(blob.digest())
        );
        assert!(sent.contains(&said), "{sent}");
    }
}

#[test]
fn a_drawing_from_a_reference_no_node_gives_is_answered_without_asking_its_provider() {
    let reference = model_wire::UserBlock::Kept {
        media: "image/png".into(),
        blobs: vec![abi::hex(BlobId::Sha256([4; 32]).digest())],
    };
    let message = model_wire::Message::User {
        blocks: vec![reference],
    };
    let mut node = Node::streaming(&[], vec![message]);
    let mut request: model_wire::Request = serde_json::from_slice(&node.blobs[&BODY]).unwrap();
    let image = Box::new(model_wire::Image::default());
    request.server_tools = vec![model_wire::ServerTool::ImageGeneration(image)];
    node.blobs
        .insert(BODY, serde_json::to_vec(&request).unwrap());
    node.runs(&assigned()).unwrap();
    assert!(node.sent.is_empty(), "the provider is asked");
    assert!(!node.landed.is_empty(), "the call is never answered");
}
