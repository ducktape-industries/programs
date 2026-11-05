// voice on a MockChain with egress, the scheduler, awaits and access roles, the test playing the
// node that serves the voice service: a session opened, refused or kept from strangers, a ring
// answered, declined or run out, and the setup the service is sent.
use ::program::{AccountNumber, Error, MockChain, MockHost, Origin, Scheme, code};
use abi::role::egress::{Answer as Answered, Op as Egress, Request, RequestRow, http};
use serde_json::{Value, json};
use valset::{Genesis as Founding, Member, Valset};

use crate::*;

const NODE: [u8; 32] = [1; 32];
const EDDY: &[u8] = b"eddy-key";
const CHIEF: &[u8] = b"chief-key";
const STRANGER: &[u8] = b"stranger-key";
const SERVICE: &str = "openai";
const SETUP: &str = r#"{"model":"gpt-live-1","delegation":{"type":"client"},"client":{"data_channel":{"allowed_client_events":"all"}}}"#;

struct World {
    chain: MockChain,
    height: u64,
    time: u64,
    eddy: AccountNumber,
    chief: AccountNumber,
    stranger: AccountNumber,
}

fn account(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
    let create = identity::Op::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    chain
        .submit(Origin::Signed(key.to_vec()), identity::PROGRAM, &create)
        .unwrap();
    let asked = identity::Query::OfKey { key: key.to_vec() };
    let identity::Reply::Number(Some(number)) = chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!("the key acts as the account it created");
    };
    number
}

fn agent(chain: &MockChain, manager: &[u8], key: &[u8], name: &str) -> AccountNumber {
    let as_manager = Origin::Signed(manager.to_vec());
    let create = identity::Op::CreateAgent { name: name.into() };
    let made = chain
        .submit(as_manager.clone(), identity::PROGRAM, &create)
        .unwrap();
    let number: AccountNumber = abi::decode(&made).unwrap();
    chain.host(identity::PROGRAM).borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    let add = identity::Op::AddKey {
        scheme: Scheme::Ed25519,
        label: None,
        consent: identity::Consent {
            key: key.to_vec(),
            account: number,
            expires_at: u64::MAX,
            proof: vec![0; 64],
        },
    };
    chain.submit(as_manager, identity::PROGRAM, &add).unwrap();
    number
}

fn world() -> World {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<Valset>("valset");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat_awaiting::<egress::Egress>(egress::PROGRAM);
    chain.seat_awaiting::<Voice>(PROGRAM);
    let member = Member {
        key: NODE.to_vec(),
        address: None,
        halo: "node.example.org:9100".into(),
    };
    let genesis = Founding {
        validators: vec![member],
        member_cap: 8,
        queries: abi::role::validators::QueryPolicy::Signed,
    };
    chain.init("valset", &genesis).unwrap();
    let eddy = account(&chain, EDDY, "Eddy");
    let chief = agent(&chain, EDDY, CHIEF, "Chief");
    let stranger = account(&chain, STRANGER, "Stranger");
    let as_eddy = Origin::Signed(EDDY.to_vec());
    let register = Egress::Register {
        service: SERVICE.into(),
    };
    let assign = Egress::Assign {
        service: SERVICE.into(),
        nodes: vec![NODE.to_vec()],
    };
    let serve = Egress::Serve {
        services: vec![SERVICE.into()],
    };
    chain
        .submit(as_eddy.clone(), egress::PROGRAM, &register)
        .unwrap();
    chain.submit(as_eddy, egress::PROGRAM, &assign).unwrap();
    chain
        .submit(Origin::Signed(NODE.to_vec()), egress::PROGRAM, &serve)
        .unwrap();
    let config = Config {
        service: SERVICE.into(),
        owner: eddy,
        setup: SETUP.into(),
    };
    chain.init(PROGRAM, &config).unwrap();
    chain.at(2, 1_000_000);
    World {
        chain,
        height: 2,
        time: 1_000_000,
        eddy,
        chief,
        stranger,
    }
}

impl World {
    fn after(&mut self, blocks: u64) {
        self.height += blocks;
        self.time += blocks * 1000;
        self.chain.at(self.height, self.time);
    }

    fn send(&self, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
        self.chain.submit(Origin::Signed(key.to_vec()), PROGRAM, op)
    }

    fn open(&self, key: &[u8], session: &str, answers: Option<&str>) -> Result<Vec<u8>, Error> {
        self.open_with(key, session, answers, self.chief)
    }

    fn open_with(
        &self,
        key: &[u8],
        session: &str,
        answers: Option<&str>,
        with: AccountNumber,
    ) -> Result<Vec<u8>, Error> {
        let open = Op::Open {
            session: session.into(),
            room: "dm-17-18".into(),
            with,
            offer: "v=0 offer".into(),
            answers: answers.map(str::to_owned),
        };
        self.send(key, &open)
    }

    fn ring(&self, key: &[u8], id: &str, to: AccountNumber) -> Result<Vec<u8>, Error> {
        let ring = Op::Ring {
            ring: id.into(),
            to,
            room: "dm-17-18".into(),
            reason: "done".into(),
        };
        self.send(key, &ring)
    }

    fn in_flight(&self) -> Vec<RequestRow> {
        let asked = egress::Query::Assigned { key: NODE.to_vec() };
        let egress::Reply::Requests(rows) = self.chain.query(egress::PROGRAM, &asked).unwrap()
        else {
            panic!("assigned answers Requests");
        };
        rows
    }

    fn sent(&self) -> (RequestRow, Value) {
        let [row] = self.in_flight().try_into().expect("one request in flight");
        let Request::Http {
            service,
            head,
            body,
        } = &row.request
        else {
            panic!("an http request");
        };
        assert_eq!(service, SERVICE);
        assert_eq!(
            (head.method, head.target.as_str()),
            (http::Method::Post, CREATE_SESSION_PATH)
        );
        let [part] = body.as_slice() else {
            panic!("one body part");
        };
        let blob = self.chain.host(PROGRAM).borrow().blobs[part].clone();
        let json = serde_json::from_slice(&blob.body).unwrap();
        (row, json)
    }

    fn reply(&self, row: &RequestRow, status: u16, body: Value) {
        let response = http::Response {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: serde_json::to_vec(&body).unwrap(),
        };
        let answer = Egress::Answer {
            id: row.id,
            answer: Answered::Output(abi::encode(&response)),
        };
        let node = Origin::Signed(NODE.to_vec());
        self.chain.submit(node, egress::PROGRAM, &answer).unwrap();
    }

    fn session(&self, id: &str) -> Option<Session> {
        let asked = Query::Session { id: id.into() };
        let Reply::Session(row) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Session answers Session");
        };
        row
    }

    fn ring_row(&self, id: &str) -> Option<Ring> {
        let Reply::Ring(row) = self
            .chain
            .query(PROGRAM, &Query::Ring { id: id.into() })
            .unwrap()
        else {
            panic!("Ring answers Ring");
        };
        row
    }

    fn ringing(&self, account: AccountNumber) -> Vec<String> {
        let asked = Query::Ringing {
            account,
            page: PageRequest::first(8),
        };
        let Reply::Rings(rows) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Ringing answers Rings");
        };
        let rows = rows.items;
        rows.into_iter().map(|listed| listed.id).collect()
    }
}

fn opened() -> Value {
    json!({
        "session": { "id": "sess_1" },
        "transport": { "type": "webrtc", "sdp": "v=0 answer" },
    })
}

#[test]
fn the_owner_opens_a_session_with_the_programs_own_client_events_and_keeps_the_answer() {
    let mut world = world();
    world.open(EDDY, "talk", None).unwrap();
    assert_eq!(
        world.session("talk").unwrap().standing,
        Standing::Connecting
    );
    let (row, sent) = world.sent();
    assert_eq!(
        sent["transport"],
        json!({ "type": "webrtc", "sdp": "v=0 offer" })
    );
    assert_eq!(sent["session"]["model"], "gpt-live-1");
    let channel = &sent["session"]["client"]["data_channel"];
    assert_eq!(channel["allowed_client_events"], json!(CLIENT_EVENTS));
    let server: Vec<Value> = SERVER_EVENTS
        .iter()
        .map(|event| json!({ "type": event }))
        .collect();
    assert_eq!(channel["allowed_server_events"], json!(server));
    world.after(1);
    world.reply(&row, 201, opened());
    let session = world.session("talk").unwrap();
    assert_eq!(session.by, world.eddy);
    assert_eq!(
        session.standing,
        Standing::Open {
            live: "sess_1".into(),
            answer: "v=0 answer".into()
        }
    );
}

#[test]
fn a_service_refusal_is_kept_with_its_status_and_words() {
    let mut world = world();
    world.open(EDDY, "talk", None).unwrap();
    let (row, _) = world.sent();
    world.after(1);
    world.reply(
        &row,
        401,
        json!({ "error": { "message": "Incorrect API key" } }),
    );
    let standing = world.session("talk").unwrap().standing;
    assert_eq!(
        standing,
        Standing::Refused {
            reason: "the service answered 401: Incorrect API key".into()
        }
    );
}

#[test]
fn a_session_opens_only_with_an_agent() {
    let world = world();
    for with in [world.stranger, world.eddy, 404] {
        let refused = world.open_with(EDDY, "person", None, with).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT, "{with}");
    }
    assert!(world.in_flight().is_empty());
    assert!(world.session("person").is_none());
    world.open_with(EDDY, "person", None, world.chief).unwrap();
    assert_eq!(world.session("person").unwrap().with, world.chief);
}

#[test]
fn a_session_id_is_opened_once_and_closed_only_by_its_opener() {
    let mut world = world();
    world.open(EDDY, "talk", None).unwrap();
    let again = world.open(EDDY, "talk", None).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
    let close = Op::Close {
        session: "talk".into(),
    };
    let stranger = world.send(STRANGER, &close).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    world.after(3);
    world.send(EDDY, &close).unwrap();
    let at = seconds(world.time);
    assert_eq!(
        world.session("talk").unwrap().standing,
        Standing::Closed { at }
    );
}

#[test]
fn an_agent_rings_a_person_who_answers_it_with_a_session() {
    let world = world();
    world.ring(CHIEF, "back", world.eddy).unwrap();
    assert_eq!(world.ringing(world.eddy), vec!["back".to_owned()]);
    let not_theirs = world.open(CHIEF, "talk", Some("back")).unwrap_err();
    assert_eq!(not_theirs.code, code::UNAUTHORIZED);
    world.open(EDDY, "talk", Some("back")).unwrap();
    let ring = world.ring_row("back").unwrap();
    assert_eq!(ring.by, world.chief);
    assert_eq!(ring.answer, Some(Answer::Session("talk".into())));
    assert_eq!(world.session("talk").unwrap().answers, Some("back".into()));
    assert!(world.ringing(world.eddy).is_empty());
}

#[test]
fn only_an_agent_rings() {
    let world = world();
    let refused = world.ring(STRANGER, "back", world.eddy).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(world.ring_row("back").is_none());
    assert!(world.ringing(world.eddy).is_empty());
}

#[test]
fn a_ring_declined_or_run_out_rings_no_more() {
    let mut world = world();
    world.ring(CHIEF, "one", world.eddy).unwrap();
    world.ring(CHIEF, "two", world.eddy).unwrap();
    let decline = Op::Decline { ring: "one".into() };
    let by_the_ringer = world.send(CHIEF, &decline).unwrap_err();
    assert_eq!(by_the_ringer.code, code::UNAUTHORIZED);
    world.send(EDDY, &decline).unwrap();
    assert_eq!(
        world.ring_row("one").unwrap().answer,
        Some(Answer::Declined)
    );
    assert_eq!(world.ringing(world.eddy), vec!["two".to_owned()]);
    world.after(RING_BLOCKS);
    assert_eq!(world.ringing(world.eddy), vec!["two".to_owned()]);
    world.after(1);
    assert_eq!(world.ring_row("two").unwrap().answer, Some(Answer::RanOut));
    assert!(world.ringing(world.eddy).is_empty());
    let late = world.open(EDDY, "talk", Some("two")).unwrap_err();
    assert_eq!(late.code, code::WRONG_STATE);
}

#[test]
fn ringing_pages_through_the_rings_still_ringing_whatever_others_ended() {
    let mut world = world();
    world.ring(CHIEF, "older", world.eddy).unwrap();
    world.after(1);
    world.ring(CHIEF, "newer", world.eddy).unwrap();
    world
        .send(
            EDDY,
            &Op::Decline {
                ring: "newer".into(),
            },
        )
        .unwrap();
    world.after(1);
    world.ring(CHIEF, "newest", world.eddy).unwrap();
    let mut ids = Vec::new();
    let mut page = PageRequest::first(1);
    loop {
        let asked = Query::Ringing {
            account: world.eddy,
            page: page.clone(),
        };
        let Reply::Rings(rows) = world.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Ringing answers Rings");
        };
        assert!(rows.items.len() <= 1);
        ids.extend(rows.items.into_iter().map(|listed| listed.id));
        let Some(next) = rows.next else {
            break;
        };
        page.after = Some(next);
    }
    assert_eq!(ids, vec!["older".to_owned(), "newest".to_owned()]);
}

#[test]
fn only_the_programs_own_scheduled_run_marks_a_ring_run_out() {
    let world = world();
    world.ring(CHIEF, "back", world.eddy).unwrap();
    let expire = Op::Expire {
        ring: "back".into(),
    };
    let by_hand = world.send(CHIEF, &expire).unwrap_err();
    assert_eq!(by_hand.code, code::UNAUTHORIZED);
    assert_eq!(world.ringing(world.eddy), vec!["back".to_owned()]);
}

#[test]
fn a_session_closed_while_the_service_answers_stays_closed() {
    for (status, body) in [
        (201, opened()),
        (401, json!({ "error": { "message": "Incorrect API key" } })),
    ] {
        let mut world = world();
        world.open(EDDY, "talk", None).unwrap();
        let (row, _) = world.sent();
        world.after(1);
        let close = Op::Close {
            session: "talk".into(),
        };
        world.send(EDDY, &close).unwrap();
        let at = seconds(world.time);
        world.after(1);
        world.reply(&row, status, body);
        assert_eq!(
            world.session("talk").unwrap().standing,
            Standing::Closed { at }
        );
    }
}

#[test]
fn the_setup_is_a_json_object_its_owner_replaces() {
    let world = world();
    let setup = |text: &str| Op::SetSetup { setup: text.into() };
    let stranger = world.send(CHIEF, &setup("{}")).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let not_an_object = world.send(EDDY, &setup("[1]")).unwrap_err();
    assert_eq!(not_an_object.code, code::INVALID_INPUT);
    let replaced = r#"{"model":"gpt-live-1","instructions":"Be brief."}"#;
    world.send(EDDY, &setup(replaced)).unwrap();
    let Reply::Setup(kept) = world.chain.query(PROGRAM, &Query::Setup).unwrap() else {
        panic!("Setup answers Setup");
    };
    assert_eq!(kept, replaced);
}

#[test]
fn the_agent_a_session_talks_with_closes_it_as_the_person_asked() {
    let mut world = world();
    world.open(EDDY, "talk", None).unwrap();
    let (row, _) = world.sent();
    world.after(1);
    world.reply(&row, 201, opened());
    assert_eq!(world.session("talk").unwrap().with, world.chief);
    world.after(1);
    let close = Op::Close {
        session: "talk".into(),
    };
    world.send(CHIEF, &close).unwrap();
    let at = seconds(world.time);
    assert_eq!(
        world.session("talk").unwrap().standing,
        Standing::Closed { at }
    );
}

fn spent(world: &World) -> Spending {
    let Reply::Spending(spending) = world.chain.query(PROGRAM, &Query::Spending).unwrap() else {
        panic!("Spending answers Spending");
    };
    spending
}

#[test]
fn the_opener_bills_a_session_with_its_reported_seconds_and_the_total_keeps_every_session() {
    let world = world();
    world.open(EDDY, "one", None).unwrap();
    world.open(EDDY, "two", None).unwrap();
    let bill = |session: &str, seconds| Op::Bill {
        session: session.into(),
        seconds,
    };
    world.send(EDDY, &bill("one", 30)).unwrap();
    world.send(EDDY, &bill("one", 75)).unwrap();
    world.send(EDDY, &bill("two", 20)).unwrap();
    assert_eq!(spent(&world).billed_seconds, 95);
    let not_theirs = world.send(CHIEF, &bill("one", 1)).unwrap_err();
    assert_eq!(not_theirs.code, code::UNAUTHORIZED);
    let unknown = world.send(EDDY, &bill("none", 1)).unwrap_err();
    assert_eq!(unknown.code, code::NOT_FOUND);
    assert_eq!(spent(&world).billed_seconds, 95);
}

#[test]
fn the_setup_owner_sets_the_budget_and_spending_names_them() {
    let world = world();
    assert_eq!(
        spent(&world),
        Spending {
            owner: world.eddy,
            budget_cents: None,
            billed_seconds: 0
        }
    );
    let budget = |cents| Op::SetBudget { cents };
    let stranger = world.send(CHIEF, &budget(Some(500))).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    world.send(EDDY, &budget(Some(1000))).unwrap();
    assert_eq!(spent(&world).budget_cents, Some(1000));
    world.send(EDDY, &budget(None)).unwrap();
    assert_eq!(spent(&world).budget_cents, None);
}

#[test]
fn the_app_hears_every_server_event_voice_view_reads() {
    let read_by_the_view = [
        "session.input_transcript.delta",
        "session.output_transcript.delta",
        "session.delegation.created",
        "session.usage.updated",
        "session.closed",
        "error",
    ];
    for event in read_by_the_view {
        assert!(SERVER_EVENTS.contains(&event), "{event} is not allowed");
    }
}

#[test]
fn once_the_owner_names_openers_only_they_and_the_owner_open_a_session() {
    let world = world();
    world.open(CHIEF, "before", None).unwrap();
    let openers = |accounts| Op::SetOpeners { accounts };
    let stranger = world.send(CHIEF, &openers(vec![world.chief])).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    world.send(EDDY, &openers(Vec::new())).unwrap();
    let asked = world.in_flight().len();
    let refused = world.open(CHIEF, "after", None).unwrap_err();
    assert_eq!(refused.code, code::UNAUTHORIZED);
    assert_eq!(world.in_flight().len(), asked);
    world.open(EDDY, "owner", None).unwrap();
    world.send(EDDY, &openers(vec![world.chief])).unwrap();
    world.open(CHIEF, "listed", None).unwrap();
    let Reply::Openers(kept) = world.chain.query(PROGRAM, &Query::Openers).unwrap() else {
        panic!("Openers answers Openers");
    };
    assert_eq!(kept, Some(vec![world.chief]));
}
