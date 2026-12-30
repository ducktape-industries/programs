// speech on a MockChain with the scheduler, awaits and access roles, the test playing the node
// that serves its sessions: a sealed offer handed to it, answered, failed or lost, a session kept
// from strangers, a ring answered, declined or run out, and the setup the node is handed.
use ::program::{AccountNumber, Error, MockChain, MockHost, Origin, Scheme, code};
use attribution::Notice;
use notifications_trait::Strength;
use serde_json::{Value, json};
use valset::{Genesis as Founding, Member, Valset};

use crate::*;

mod places;
mod two_writers;

const NODE: [u8; 32] = [1; 32];
const EDDY: &[u8] = b"eddy-key";
const CHIEF: &[u8] = b"chief-key";
const STRANGER: &[u8] = b"stranger-key";
const OTHER: [u8; 32] = [2; 32];
const TO: [u8; RECIPIENT] = [9; RECIPIENT];
const SERVICE: &str = "speech";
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
    world_with(SETUP)
}

fn world_with(setup: &str) -> World {
    let seat = attribution::PROGRAM;
    let roles = MockHost::roles_with(notifications_trait::NAME, seat);
    let mut chain = MockChain::founded(roles);
    chain.seat::<attribution::Attribution>(seat);
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<Valset>("valset");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat_awaiting::<Speech>(PROGRAM);
    for program in [PROGRAM, conversations::PROGRAM] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        chain
            .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
            .unwrap();
    }
    let member = Member {
        key: NODE.to_vec(),
        address: None,
        halo: "node.example.org:9100".into(),
    };
    let genesis = Founding {
        validators: vec![member],
        member_cap: 8,
        queries: validators_role::QueryPolicy::Signed,
    };
    chain.init("valset", &genesis).unwrap();
    let eddy = account(&chain, EDDY, "Eddy");
    let chief = agent(&chain, EDDY, CHIEF, "Chief");
    let stranger = account(&chain, STRANGER, "Stranger");
    for node in [NODE, OTHER] {
        let register = halo::Op::Register { owner: eddy };
        let itself = Origin::Signed(node.to_vec());
        chain.submit(itself, halo::PROGRAM, &register).unwrap();
        let claim = halo::Op::Claim {
            node: node.to_vec(),
        };
        let owner = Origin::Signed(EDDY.to_vec());
        chain.submit(owner, halo::PROGRAM, &claim).unwrap();
    }
    let config = Config {
        service: SERVICE.into(),
        owner: eddy,
        setup: setup.into(),
    };
    chain.init(PROGRAM, &config).unwrap();
    let serve = Op::Serve {
        node: NODE.to_vec(),
        endpoint: Some(endpoint()),
    };
    chain
        .submit(Origin::Signed(EDDY.to_vec()), PROGRAM, &serve)
        .unwrap();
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
            node: NODE.to_vec(),
            offer: sealed("offer"),
            to: TO.to_vec(),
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

    fn in_flight(&self) -> Vec<Row> {
        let asked = Query::Pending {
            node: NODE.to_vec(),
            page: PageRequest::every(),
        };
        let Reply::Pending(rows) = self.chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Pending answers Pending");
        };
        rows.items
    }

    fn sent(&self) -> (Row, Asked) {
        let [row] = self.in_flight().try_into().expect("one ask in flight");
        assert_eq!(row.node, NODE.to_vec());
        let asked: Asked = abi::decode(&row.ask).unwrap();
        (row, asked)
    }

    fn reply(&self, row: &Row, answer: Result<Created, &str>) -> Result<Vec<u8>, Error> {
        let answer = match answer {
            Ok(created) => halo_queue::Answer::Output(abi::encode(&created)),
            Err(reason) => halo_queue::Answer::Failed(reason.into()),
        };
        let answer = Op::Answer { id: row.id, answer };
        self.send(&NODE, &answer)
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

fn sealed(text: &str) -> Vec<u8> {
    [SEALED, text.as_bytes()].concat()
}

fn endpoint() -> Endpoint {
    Endpoint {
        url: "https://api.example.org/v1/live/sessions".into(),
        sealed: sealed("key"),
    }
}

fn opened() -> Created {
    Created {
        live: "sess_1".into(),
        sealed: sealed("answer"),
    }
}

#[test]
fn the_owner_opens_a_session_handed_sealed_to_its_node_with_the_programs_own_client_events() {
    let mut world = world();
    world.open(EDDY, "talk", None).unwrap();
    assert_eq!(
        world.session("talk").unwrap().standing,
        Standing::Connecting
    );
    let (row, asked) = world.sent();
    assert_eq!(asked.id, "talk");
    assert_eq!(asked.offer, sealed("offer"));
    assert_eq!(asked.to, TO.to_vec());
    assert_eq!(asked.endpoint, endpoint());
    let setup: Value = serde_json::from_str(&asked.setup).unwrap();
    assert_eq!(setup["model"], "gpt-live-1");
    let body: Value = serde_json::from_slice(&body(&asked.setup, "v=0 offer").unwrap()).unwrap();
    assert_eq!(
        body["transport"],
        json!({ "type": "webrtc", "sdp": "v=0 offer" })
    );
    assert_eq!(body["session"], setup);
    let channel = &setup["client"]["data_channel"];
    assert_eq!(channel["allowed_client_events"], json!(CLIENT_EVENTS));
    let allowed = channel["allowed_server_events"].as_array().unwrap();
    for event in SERVER_EVENTS {
        assert!(allowed.contains(&json!({ "type": event })), "{event}");
    }
    let selected =
        json!({ "type": "response.event", "response_event": "response.output_item.done" });
    assert!(allowed.contains(&selected), "{allowed:?}");
    let unselected = allowed
        .iter()
        .filter(|event| event["type"] == "response.event")
        .all(|event| event["response_event"].is_string());
    assert!(
        unselected,
        "a response.event without a response_event selector is a 400: {allowed:?}"
    );
    let selector_elsewhere = allowed
        .iter()
        .filter(|event| event["type"] != "response.event")
        .any(|event| event.get("response_event").is_some());
    assert!(
        !selector_elsewhere,
        "a selector on another type is a 400: {allowed:?}"
    );
    world.after(1);
    let theirs = Op::Answer {
        id: row.id,
        answer: halo_queue::Answer::Output(abi::encode(&opened())),
    };
    let other = world.send(&OTHER, &theirs).unwrap_err();
    assert_eq!(other.code, code::UNAUTHORIZED);
    world.reply(&row, Ok(opened())).unwrap();
    let session = world.session("talk").unwrap();
    assert_eq!(session.by, world.eddy);
    assert_eq!(
        session.standing,
        Standing::Answered {
            live: "sess_1".into(),
            sealed: sealed("answer")
        }
    );
    assert!(world.in_flight().is_empty());
}

#[test]
fn a_node_failure_is_kept_with_its_words() {
    let mut world = world();
    world.open(EDDY, "talk", None).unwrap();
    let (row, _) = world.sent();
    world.after(1);
    let words = "the service answered 401: Incorrect API key";
    world.reply(&row, Err(words)).unwrap();
    let Standing::Refused { reason } = world.session("talk").unwrap().standing else {
        panic!("a failed ask refuses the session");
    };
    assert!(reason.ends_with(words), "{reason}");
    let close = Op::Close {
        session: "talk".into(),
    };
    world.send(EDDY, &close).unwrap();
    let after = world.session("talk").unwrap().standing;
    assert_eq!(after, Standing::Refused { reason });
}

#[test]
fn a_persons_next_session_closes_the_one_before_and_an_ended_one_ends_once() {
    let mut world = world();
    world.open(EDDY, "one", None).unwrap();
    let (row, _) = world.sent();
    world.after(1);
    world.reply(&row, Ok(opened())).unwrap();
    world.after(1);
    world.open(EDDY, "two", None).unwrap();
    let closed = Standing::Closed {
        at: seconds(world.time),
    };
    assert_eq!(world.session("one").unwrap().standing, closed);
    assert_eq!(world.session("two").unwrap().standing, Standing::Connecting);
    world.after(3);
    let close = Op::Close {
        session: "one".into(),
    };
    world.send(EDDY, &close).unwrap();
    assert_eq!(world.session("one").unwrap().standing, closed);
    assert_eq!(world.session("two").unwrap().standing, Standing::Connecting);
}

#[test]
fn a_session_still_connecting_as_its_person_opens_the_next_takes_its_ask_back() {
    let mut world = world();
    world.open(EDDY, "one", None).unwrap();
    world.after(1);
    world.open(EDDY, "two", None).unwrap();
    let one = world.session("one").unwrap().standing;
    assert!(matches!(one, Standing::Closed { .. }), "{one:?}");
    assert_eq!(
        world.in_flight().len(),
        1,
        "the node is asked for one alone"
    );
}

#[test]
fn an_ask_outlives_a_thousand_blocks_and_its_node_still_answers_it() {
    let mut world = world();
    world.open(EDDY, "talk", None).unwrap();
    let (row, _) = world.sent();
    let by_hand = world.send(EDDY, &Op::Lapse { id: row.id }).unwrap_err();
    assert_eq!(by_hand.code, code::UNAUTHORIZED);
    world.after(1_000);
    assert_eq!(world.sent().0, row);
    world.reply(&row, Ok(opened())).unwrap();
    let standing = world.session("talk").unwrap().standing;
    assert!(
        matches!(standing, Standing::Answered { .. }),
        "{standing:?}"
    );
}

#[test]
fn a_node_that_left_speech_refuses_the_sessions_it_was_asked_for() {
    let world = world();
    world.open(EDDY, "talk", None).unwrap();
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 8,
    };
    let left = world.send(STRANGER, &lost).unwrap();
    assert!(!abi::decode::<bool>(&left).unwrap());
    assert!(world.in_flight().is_empty());
    let Standing::Refused { reason } = world.session("talk").unwrap().standing else {
        panic!("a session whose node left is refused");
    };
    assert!(reason.contains("no longer runs"), "{reason}");
}

#[test]
fn halo_tells_speech_of_a_node_that_left_it_and_the_sessions_it_was_asked_for_are_refused() {
    let world = world();
    world.open(EDDY, "talk", None).unwrap();
    let told = placed_trait::takes_less(NODE.to_vec());
    let halo = Origin::Program(halo::PROGRAM.into());
    world.chain.submit_raw(halo, PROGRAM, told).unwrap();
    assert!(world.in_flight().is_empty());
    let standing = world.session("talk").unwrap().standing;
    assert!(matches!(standing, Standing::Refused { .. }), "{standing:?}");
}

#[test]
fn a_plain_offer_a_node_that_serves_no_sessions_or_a_short_key_is_refused() {
    let world = world();
    let open = |node: [u8; 32], offer: Vec<u8>, to: Vec<u8>| Op::Open {
        session: "talk".into(),
        room: "dm-17-18".into(),
        with: world.chief,
        node: node.to_vec(),
        offer,
        to,
        answers: None,
    };
    let plain = world
        .send(EDDY, &open(NODE, b"v=0 offer".to_vec(), TO.to_vec()))
        .unwrap_err();
    assert_eq!(plain.code, code::INVALID_INPUT);
    let unserved = world
        .send(EDDY, &open(OTHER, sealed("offer"), TO.to_vec()))
        .unwrap_err();
    assert_eq!(unserved.code, code::NOT_FOUND);
    let short = world
        .send(EDDY, &open(NODE, sealed("offer"), vec![9; 31]))
        .unwrap_err();
    assert_eq!(short.code, code::INVALID_INPUT);
    assert!(world.in_flight().is_empty());
    assert!(world.session("talk").is_none());
}

fn serving(world: &World) -> Vec<Vec<u8>> {
    let asked = Query::Serving {
        page: PageRequest::first(8),
    };
    let Reply::Serving(page) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Serving answers Serving");
    };
    page.items.into_iter().map(|served| served.node).collect()
}

#[test]
fn a_computer_off_halos_list_opens_no_sessions_any_more_and_one_without_its_slot_is_still_named() {
    let world = world();
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 8,
    };
    world.send(STRANGER, &lost).unwrap();
    assert_eq!(serving(&world), [NODE.to_vec()]);
    let its_key = Origin::Signed(NODE.to_vec());
    world
        .chain
        .submit(its_key, halo::PROGRAM, &halo::Op::Leave)
        .unwrap();
    world.send(STRANGER, &lost).unwrap();
    assert!(serving(&world).is_empty());
}

#[test]
fn the_owner_alone_names_the_nodes_that_open_sessions() {
    let world = world();
    let serve = |endpoint| Op::Serve {
        node: OTHER.to_vec(),
        endpoint,
    };
    let stranger = world.send(CHIEF, &serve(Some(endpoint()))).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let unsealed = Endpoint {
        url: "https://api.example.org".into(),
        sealed: b"key".to_vec(),
    };
    let refused = world.send(EDDY, &serve(Some(unsealed))).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    world.send(EDDY, &serve(Some(endpoint()))).unwrap();
    assert_eq!(serving(&world), [NODE.to_vec(), OTHER.to_vec()]);
    world.send(EDDY, &serve(None)).unwrap();
    assert_eq!(serving(&world), [NODE.to_vec()]);
}

#[test]
fn a_session_is_handed_to_its_node_by_the_programs_own_open_alone() {
    let world = world();
    let relay = Op::Relay {
        node: NODE.to_vec(),
        asked: Asked {
            id: "talk".into(),
            setup: "{}".into(),
            offer: sealed("offer"),
            to: TO.to_vec(),
            endpoint: endpoint(),
        },
    };
    let by_hand = world.send(EDDY, &relay).unwrap_err();
    assert_eq!(by_hand.code, code::UNAUTHORIZED);
    assert!(world.in_flight().is_empty());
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
    assert_eq!(ring.answer, Some(RingAnswer::Session("talk".into())));
    assert_eq!(world.session("talk").unwrap().answers, Some("back".into()));
    assert!(world.ringing(world.eddy).is_empty());
}

#[test]
fn a_ring_ends_its_agents_call_with_what_the_person_did() {
    use ::program::awaiting::{Step, start};
    use awaits_role::{Op as Told, WorkWent};
    let told = |world: &World, key: &[u8], op: &Op| -> Vec<Told> {
        let env = ::program::Env {
            origin: Origin::Signed(key.to_vec()),
            sender: Some(::program::Principal::Account(match key == CHIEF {
                true => world.chief,
                false => world.eddy,
            })),
            cause: ::program::Cause::Call { ticket: 5 },
            ..world.chain.env(PROGRAM)
        };
        let host = world.chain.host(PROGRAM);
        host.take_emissions();
        let ran = start::<Speech>(host.exec(env), &abi::encode(op));
        assert!(!matches!(ran, Step::Done(Err(_))));
        let sent = host.take_emissions().into_iter();
        let told = sent.filter(|message| message.target == awaits::PROGRAM);
        told.map(|message| abi::decode(&message.payload).unwrap())
            .collect()
    };
    let world = world();
    let ring = Op::Ring {
        ring: "back".into(),
        to: world.eddy,
        room: "dm-17-18".into(),
        reason: "done".into(),
    };
    let about = ducklink::path(PROGRAM, &["dm-17-18", "back"]);
    let work = abi::encode(&"back".to_owned());
    let later = Told::Later {
        ticket: 5,
        work: work.clone(),
        about,
    };
    assert_eq!(told(&world, CHIEF, &ring), [later]);
    let decline = Op::Decline {
        ring: "back".into(),
    };
    let said = told(&world, EDDY, &decline);
    let [
        Told::End {
            work: ended,
            outcome,
        },
    ] = said.as_slice()
    else {
        panic!("{said:?}");
    };
    assert_eq!((ended, outcome.went), (&work, WorkWent::Failed));
}

#[test]
fn a_ring_nobody_could_answer_never_rings() {
    let world = world();
    let openers = |accounts| Op::SetOpeners { accounts };
    world.send(EDDY, &openers(vec![world.chief])).unwrap();
    let may_not_open = world.ring(CHIEF, "back", world.stranger).unwrap_err();
    assert_eq!(may_not_open.code, code::UNAUTHORIZED);
    world.ring(CHIEF, "owner", world.eddy).unwrap();
    let serves_no_more = Op::Serve {
        node: NODE.to_vec(),
        endpoint: None,
    };
    world.send(EDDY, &serves_no_more).unwrap();
    let nobody_serves = world.ring(CHIEF, "back", world.eddy).unwrap_err();
    assert_eq!(nobody_serves.code, code::WRONG_STATE);
    assert!(nobody_serves.message.contains("Serving"));
    assert!(world.ring_row("back").is_none());
    assert_eq!(world.ringing(world.eddy), vec!["owner".to_owned()]);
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
        Some(RingAnswer::Declined)
    );
    assert_eq!(world.ringing(world.eddy), vec!["two".to_owned()]);
    world.after(RING_MS / 1000);
    assert_eq!(world.ringing(world.eddy), vec!["two".to_owned()]);
    world.after(1);
    assert_eq!(
        world.ring_row("two").unwrap().answer,
        Some(RingAnswer::RanOut)
    );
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
fn a_ring_link_reads_as_its_reason_in_its_own_room() {
    let world = world();
    world.ring(CHIEF, "back", world.eddy).unwrap();
    let path = |parts: &[&str]| {
        parts
            .iter()
            .map(|part| part.to_string())
            .collect::<Vec<_>>()
    };
    let mut expected = vec![
        (path(&["dm-17-18", "back"]), Some("done".to_owned())),
        (path(&["dm-1-2", "back"]), None),
        (path(&["dm-17-18", "gone"]), None),
        (path(&["back"]), None),
    ];
    expected.sort();
    let paths: Vec<Vec<String>> = expected.iter().map(|(path, _)| path.clone()).collect();
    let labels = conformance::labels::read_by::<Speech>(&paths, 3, |body| {
        world.chain.query_bytes(PROGRAM, body)
    });
    assert_eq!(labels, expected);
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
fn a_session_closed_while_it_connects_takes_its_ask_back_and_stays_closed() {
    for answer in [
        Ok(opened()),
        Err("the service answered 401: Incorrect API key"),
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
        assert!(world.in_flight().is_empty());
        world.after(1);
        assert!(world.reply(&row, answer).is_err());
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
    assert!(stranger.message.ends_with(" to send this op"), "{stranger}");
    let not_an_object = world.send(EDDY, &setup("[1]")).unwrap_err();
    assert_eq!(not_an_object.code, code::INVALID_INPUT);
    let replaced = r#"{"model":"gpt-live-1","instructions":"Be brief."}"#;
    world.send(EDDY, &setup(replaced)).unwrap();
    let Reply::Setup(kept) = world.chain.query(PROGRAM, &Query::Setup).unwrap() else {
        panic!("Setup answers Setup");
    };
    assert_eq!(kept, replaced);
}

fn texts(value: &Value, into: &mut Vec<String>) {
    match value {
        Value::String(text) => into.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| texts(item, into)),
        Value::Object(fields) => fields.values().for_each(|field| texts(field, into)),
        _ => {}
    }
}

#[test]
fn a_network_that_sets_nothing_speaks_with_a_setup_that_is_nobodys_and_names_the_agent_called() {
    let world = world_with("");
    let Reply::Setup(first) = world.chain.query(PROGRAM, &Query::Setup).unwrap() else {
        panic!("Setup answers Setup");
    };
    assert_eq!(first, FIRST_SETUP.trim_end());
    let first: Value = serde_json::from_str(&first).unwrap();
    assert!(
        first.get("audio").is_none(),
        "the voice is the service's own"
    );
    let mut written = Vec::new();
    texts(&first, &mut written);
    assert!(
        !written.iter().any(|text| text.contains("hief")),
        "{written:?}"
    );
    world.open(EDDY, "talk", None).unwrap();
    let (_, asked) = world.sent();
    let session: Value = serde_json::from_str(&asked.setup).unwrap();
    let told = session["instructions"].as_str().unwrap();
    assert!(told.starts_with("You are Chief, "), "{told}");
    let mut sent = Vec::new();
    texts(&session, &mut sent);
    assert!(!sent.iter().any(|text| text.contains(AGENT)), "{sent:?}");
    let functions: Vec<&str> = session["delegation"]["responses"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|function| function["name"].as_str())
        .collect();
    assert_eq!(functions, ["ask_agent", HANG_UP]);
}

#[test]
fn the_agent_a_session_talks_with_closes_it_as_the_person_asked() {
    let mut world = world();
    world.open(EDDY, "talk", None).unwrap();
    let (row, _) = world.sent();
    world.after(1);
    world.reply(&row, Ok(opened())).unwrap();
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

fn group_of(world: &World, members: Vec<AccountNumber>) -> u64 {
    let create = ownership::Op::CreateGroup {
        name: "owners".into(),
        manager: ownership_role::Party::Account(world.eddy),
        members,
    };
    let made = (world.chain)
        .submit(Origin::Signed(EDDY.to_vec()), ownership::PROGRAM, &create)
        .unwrap();
    abi::decode(&made).unwrap()
}

#[test]
fn speech_no_account_was_named_for_is_managed_by_the_networks_owners() {
    let mut world = world();
    world.chain.seat_awaiting::<Speech>(PROGRAM);
    world.chain.init(PROGRAM, &()).unwrap();
    let budget = Op::SetBudget { cents: Some(500) };
    assert_eq!(
        world.send(EDDY, &budget).unwrap_err().code,
        code::WRONG_STATE
    );
    let old = world.chain.query::<_, Reply>(PROGRAM, &Query::Spending);
    assert_eq!(old.unwrap_err().code, code::WRONG_STATE);
    let owners = ownership::Op::NameOwners {
        group: group_of(&world, vec![world.chief]),
    };
    let vote = Origin::Program("valset".into());
    (world.chain)
        .submit(vote, ownership::PROGRAM, &owners)
        .unwrap();
    let no_owner = world.send(EDDY, &budget).unwrap_err();
    assert_eq!(no_owner.code, code::UNAUTHORIZED);
    let its_member = format!("account {}", world.chief);
    assert!(no_owner.message.contains(&its_member), "{no_owner}");
    world.send(CHIEF, &budget).unwrap();
    let Reply::Spent(spent) = world.chain.query(PROGRAM, &Query::Spent).unwrap() else {
        panic!("Spent answers Spent");
    };
    assert_eq!(spent.budget_cents, Some(500));
}

#[test]
fn the_app_hears_every_server_event_speech_view_reads() {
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
    assert!(RESPONSE_EVENTS.contains(&"response.output_item.done"));
    let sent_by_the_view = [
        "session.commentary.append",
        "session.thinking.append",
        "session.close",
        "response.item.create",
        "response.create",
    ];
    for event in sent_by_the_view {
        assert!(CLIENT_EVENTS.contains(&event), "{event} may not be sent");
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
    assert!(refused.message.ends_with("SetOpener"), "{refused}");
    assert_eq!(world.in_flight().len(), asked);
    world.open(EDDY, "owner", None).unwrap();
    world.send(EDDY, &openers(vec![world.chief])).unwrap();
    world.open(CHIEF, "listed", None).unwrap();
    let Reply::Openers(kept) = world.chain.query(PROGRAM, &Query::Openers).unwrap() else {
        panic!("Openers answers Openers");
    };
    assert_eq!(kept, Some(vec![world.chief]));
}

fn noticed(world: &World, account: AccountNumber) -> Vec<(String, Strength)> {
    let asked = attribution::Query::LiveNotices {
        recipient: account,
        page: PageRequest::first(8),
    };
    let held = world.chain.query(attribution::PROGRAM, &asked).unwrap();
    let attribution::Reply::Notices(page) = held else {
        panic!("LiveNotices answers Notices");
    };
    let told = |notice: Notice| (notice.change.source.object.id().to_owned(), notice.strength);
    page.items.into_iter().map(told).collect()
}

#[test]
fn a_ring_is_told_to_the_one_rung_at_ring_strength_until_it_is_declined_or_runs_out() {
    let mut world = world();
    let ringing = |id: &str| vec![(id.to_owned(), Strength::Ring)];
    world.ring(CHIEF, "one", world.eddy).unwrap();
    assert_eq!(noticed(&world, world.eddy), ringing("one"));
    assert!(noticed(&world, world.chief).is_empty());
    let decline = Op::Decline { ring: "one".into() };
    world.send(EDDY, &decline).unwrap();
    assert!(noticed(&world, world.eddy).is_empty());
    world.ring(CHIEF, "two", world.eddy).unwrap();
    assert_eq!(noticed(&world, world.eddy), ringing("two"));
    world.after(RING_MS / 1000);
    world.after(1);
    assert!(noticed(&world, world.eddy).is_empty());
}

#[test]
fn a_ring_no_object_can_be_named_by_is_refused_as_it_is_asked() {
    let world = world();
    let refused = world.ring(CHIEF, "a/b", world.eddy).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(world.ring_row("a/b"), None);
}

#[test]
fn a_ring_is_named_for_conversations_while_it_rings() {
    let world = world();
    world.ring(CHIEF, "back", world.eddy).unwrap();
    let asked = Query::Label {
        kind: crate::told::RING.into(),
        id: "back".into(),
    };
    let Reply::Label(Some(named)) = world.chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Label names a ring that rings");
    };
    assert_eq!(named.title, "done");
    assert_eq!(named.path, ["dm-17-18", "back"]);
    let decline = Op::Decline {
        ring: "back".into(),
    };
    world.send(EDDY, &decline).unwrap();
    let ended: Reply = world.chain.query(PROGRAM, &asked).unwrap();
    assert_eq!(ended, Reply::Label(None));
}

#[test]
fn a_rings_notice_reads_as_its_caller_and_why_and_answers_it() {
    let world = world();
    world.ring(CHIEF, "back", world.eddy).unwrap();
    let asked = attribution::Query::LiveNotices {
        recipient: world.eddy,
        page: attribution::PageRequest::first(1),
    };
    let seat = world
        .chain
        .env(PROGRAM)
        .role(notifications_trait::NAME)
        .unwrap()
        .clone();
    let read = world.chain.query(&seat, &asked).unwrap();
    let attribution::Reply::Notices(notices) = read else {
        panic!("LiveNotices answers Notices");
    };
    let seq = notices.items[0].change.seq;
    let read = (world.chain).query(&seat, &attribution::Query::Worded { seq });
    let attribution::Reply::Worded(Some(worded)) = read.unwrap() else {
        panic!("Worded answers the notice");
    };
    let words = worded.words.unwrap();
    assert!(words.title.ends_with(" is calling"), "{}", words.title);
    assert_eq!(words.body, "done");
    assert_eq!(words.link, ducklink::path(PROGRAM, &["dm-17-18", "back"]));
}
