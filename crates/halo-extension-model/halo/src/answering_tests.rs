//! A model node's runs against a fake host: a call whose account is gone, expired or never connected
//! is given back unsent, one cut after it was sent fails, one whose run broke fails with why, and one
//! a restart left is lost.
use abi::BlobId;
use abi::role::halo::http::{Head, Method};
use abi::role::halo::{self, Event, SecretAsk, Seeding};
use contract::{Answer, Ask, Attempt, Call, Delivery, Evidence, Op, Report, Use};
use program::awaiting::{Step, resume, start};
use program::{Called, Error, MockHost, code};
use store::{Map, Set};

use crate::accounts::{Account, Auth, Grant};
use crate::{ModelHalo, RESTARTED};

const NODE: [u8; 32] = [7; 32];
const CALLS: Map<u64, (Call, u64)> = Map::new("queue/call/");
const ASSIGNED: Set<(Vec<u8>, u64)> = Set::new("queue/assigned/");
const NOW: u64 = 1_000;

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
        service: String::new(),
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

struct Node {
    accounts: Vec<Account>,
    opens: Error,
    asked: Vec<String>,
    landed: Vec<Op>,
}

impl Node {
    fn holding(accounts: Vec<Account>) -> Node {
        Node {
            accounts,
            opens: Error::new(code::WRONG_STATE, "the connection closed"),
            asked: Vec::new(),
            landed: Vec::new(),
        }
    }

    fn answered(&mut self, asked: &Called) -> Result<Vec<u8>, Error> {
        self.asked.push(asked.target.clone());
        match asked.target.as_str() {
            halo::PLACEMENT => Ok(abi::encode(&halo::Placement {
                id: 1,
                node: NODE.to_vec(),
                program: contract::PROGRAM.into(),
                code: BlobId::Sha256([0; 32]),
                grants: Vec::new(),
                folder: None,
                by: 0,
                since: 0,
            })),
            halo::BLOBS_READ => Ok(abi::encode(&Vec::<Option<abi::Blob>>::new())),
            halo::SECRETS => {
                let SecretAsk::Get { name } = abi::decode(&asked.payload).unwrap() else {
                    panic!("a call only reads this node's secrets");
                };
                let accounts = (name == crate::accounts::ACCOUNTS)
                    .then(|| serde_json::to_vec(&self.accounts).unwrap());
                Ok(abi::encode(&accounts))
            }
            halo::HTTP_OPEN => Err(self.opens.clone()),
            halo::LAND => {
                let (_, op): (String, Vec<u8>) = abi::decode(&asked.payload).unwrap();
                self.landed.push(abi::decode(&op).unwrap());
                Ok(Vec::new())
            }
            _ => Ok(abi::encode(&())),
        }
    }

    fn runs(&mut self, event: &Event) -> Result<(), Error> {
        let host = MockHost::default();
        let rows = Box::new(|_, asked: &[u8]| {
            let asked: abi::Scan = abi::decode(asked).unwrap();
            let assignment = (0u8, attempt(), 0u64, None::<String>, false, true);
            let held = [
                (CALLS.key(&1u64), abi::encode(&(call(), 1u64))),
                (model::ASSIGNMENTS.key(&1u64), abi::encode(&assignment)),
            ];
            let rows = (held.into_iter())
                .filter(|(key, _)| *key == asked.lo)
                .map(|(key, value)| halo::Row { key, value })
                .collect();
            Ok(abi::encode(&halo::Rows { rows, next: None }))
        });
        host.borrow_mut()
            .siblings
            .insert(contract::PROGRAM.into(), rows);
        let env = || program::Env {
            height: 10,
            time: NOW,
            ..MockHost::env(contract::PROGRAM)
        };
        let mut step = start::<ModelHalo>(host.exec(env()), &abi::encode(event));
        loop {
            let parked = match step {
                Step::Done(done) => return done,
                Step::Parked(parked) => parked,
            };
            let calls = host.take_calls();
            let [asked] = calls.as_slice() else {
                panic!("{calls:?}");
            };
            let answer = self.answered(asked);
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
        assert_eq!(*said, attempt());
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
fn a_call_whose_access_expired_is_given_back_unsent_and_its_account_stays() {
    let expired = Grant {
        header: "authorization".into(),
        prefix: "Bearer ".into(),
        access: "old".into(),
        expires_at: NOW,
        refresh: "r".into(),
        token_url: "https://auth.example/token".into(),
        client_id: "client".into(),
        scopes: Vec::new(),
        form: false,
        refused: None,
        client_secret: None,
        proof: None,
    };
    let mut node = Node::holding(vec![account(Auth::Grant(expired))]);
    let report = node.reported(&assigned());
    assert!(matches!(report, Report::Unsent { gone: false, .. }));
    assert!(!node.asked.iter().any(|asked| asked == halo::HTTP_OPEN));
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
    node.opens = Error::new(code::WRONG_STATE, "the connection closed");
    let cut = Answer::Failed("the connection closed".into());
    let report = node.reported(&assigned());
    assert!(matches!(report, Report::Answer(answer, _) if answer == cut));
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
