//! Egress request, callback, election and expiry contracts on a MockChain.
use ::program::{
    Awaiting, Blob, Ctx, Error, HashKind, MockChain, MockHost, Origin, Program, QueryCtx,
    Reply as Wanted, Roles, Scheme, blob_id, code,
};
use borsh::{BorshDeserialize, BorshSerialize};
use scheduler_contract::{self as scheduler, Entry};
use store::Item;
use valset::{Genesis, Member, Valset};

use crate::*;

mod batches;
mod catalog;
mod crosspond;
mod election;
mod failover;
mod injecting;
mod order;
mod owned;
mod servers;
mod terms;
mod unregister;
mod upgrade;

const ADA: [u8; 32] = [1; 32];
const BO: [u8; 32] = [2; 32];
const STRANGER: [u8; 32] = [9; 32];
const OWNER: &[u8] = b"owner-key";
const OTHER: &[u8] = b"other-key";
const ASKER: &str = "asker";
const SERVICE: &str = "ccs";
const MESSAGES: &str = "https://api.anthropic.com/v1/messages";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Ask {
    Call(Request, Option<u64>),
    Emit(Request),
    Stream(Request, Option<u64>),
    Heard(Event),
    CallAs(AccountNumber, Request),
    Batch(Request),
    HeardBatch(Vec<Event>),
    CallInjectingAs(AccountNumber, Request, Vec<Inject>),
    Tell(Box<Op>),
}

fn heard_tag() -> u8 {
    let event = Event {
        id: 0,
        seq: 0,
        data: Vec::new(),
    };
    abi::encode(&Ask::Heard(event))[0]
}

const REFUSED_EVENT: &[u8] = b"refuse me";

type Answers = Vec<Result<Vec<u8>, Error>>;

const ANSWERS: Item<Answers> = Item::new("answers");
const HEARD: Item<Vec<Event>> = Item::new("heard");
const BATCHES: Item<Vec<Vec<Event>>> = Item::new("batches");

struct Asker;

impl Program for Asker {
    const NAME: &'static str = ASKER;
    type Op = Ask;
    type Query = ();
    type Reply = (Answers, Vec<Event>);

    fn query(ctx: &QueryCtx, (): ()) -> Result<(Answers, Vec<Event>), Error> {
        let answers = ANSWERS.get(ctx)?.unwrap_or_default();
        Ok((answers, HEARD.get(ctx)?.unwrap_or_default()))
    }
}

impl Awaiting for Asker {
    async fn execute(ctx: Ctx, ask: Ask) -> Result<(), Error> {
        let egress = ctx.env().role(abi::role::EGRESS)?.clone();
        let whole = Delivery::Whole;
        let request = match ask {
            Ask::Call(request, wait) => Op::Request {
                request,
                delivery: whole,
                wait,
            },
            Ask::Stream(request, wait) => Op::Request {
                request,
                delivery: Delivery::Events {
                    deliver: vec![heard_tag()],
                },
                wait,
            },
            Ask::Heard(event) => {
                if ctx.env().sending_program()? != egress {
                    return Err(::program::unauthorized(
                        "an event comes from the egress role",
                    ));
                }
                if event.data == REFUSED_EVENT {
                    return Err(::program::invalid("the asker refuses this event"));
                }
                let mut heard = HEARD.get(&ctx)?.unwrap_or_default();
                heard.push(event);
                HEARD.put(&ctx, &heard);
                return Ok(());
            }
            Ask::Batch(request) => Op::Request {
                request,
                delivery: Delivery::Batches {
                    deliver: abi::encode(&Ask::HeardBatch(Vec::new()))[..1].to_vec(),
                },
                wait: None,
            },
            Ask::HeardBatch(events) => {
                if ctx.env().sending_program()? != egress {
                    return Err(::program::unauthorized(
                        "a batch comes from the egress role",
                    ));
                }
                let mut batches = BATCHES.get(&ctx)?.unwrap_or_default();
                batches.push(events);
                BATCHES.put(&ctx, &batches);
                return Ok(());
            }
            Ask::CallAs(account, request) => {
                let request = Op::Request {
                    request,
                    delivery: whole,
                    wait: None,
                };
                let answer = ctx
                    .call_raw_as(account, egress, abi::encode(&request))
                    .await;
                let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
                answers.push(answer);
                ANSWERS.put(&ctx, &answers);
                return Ok(());
            }
            Ask::CallInjectingAs(account, request, inject) => {
                let request = Op::RequestInjecting {
                    request,
                    delivery: whole,
                    wait: None,
                    inject,
                };
                let answer = ctx
                    .call_raw_as(account, egress, abi::encode(&request))
                    .await;
                let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
                answers.push(answer);
                ANSWERS.put(&ctx, &answers);
                return Ok(());
            }
            Ask::Tell(op) => {
                return ctx.call_raw(egress, abi::encode(&*op)).await.map(drop);
            }
            Ask::Emit(request) => {
                let request = Op::Request {
                    request,
                    delivery: whole,
                    wait: None,
                };
                ctx.emit(egress, &request, Wanted::None);
                return Ok(());
            }
        };
        let answer = ctx.call_raw(egress, abi::encode(&request)).await;
        let refused = answer.as_deref() == Ok(b"refuse me".as_slice());
        if refused {
            return Err(::program::invalid("the asker refuses this answer"));
        }
        let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
        answers.push(answer);
        ANSWERS.put(&ctx, &answers);
        Ok(())
    }
}

fn chain() -> MockChain {
    chain_with(MockHost::roles())
}

fn chain_with(roles: Roles) -> MockChain {
    let chain = founded(roles);
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    for service in crate::RESERVED {
        let open = Op::Servers {
            service: service.to_string(),
            servers: Servers::Anyone,
        };
        chain.submit(vote.clone(), PROGRAM, &open).unwrap();
        if service != HTTP {
            let endpoint = endpoint_needing(&chain, service, Vec::new());
            chain.submit(vote.clone(), PROGRAM, &endpoint).unwrap();
        }
    }
    chain
}

fn endpoint_needing(chain: &MockChain, service: &str, needs: Vec<Capability>) -> Op {
    let wasm = [b"\0asm", service.as_bytes()].concat();
    let code = chain.put_blob("program", wasm).unwrap();
    let base = (!RESERVED.contains(&service)).then(|| "https://ccs.example".to_owned());
    Op::Endpoint {
        service: service.into(),
        endpoint: Some(Endpoint { code, needs, base }),
    }
}

fn only(chain: &MockChain, service: &str, node: [u8; 32]) {
    let assign = Op::Assign {
        service: service.into(),
        nodes: vec![node.to_vec()],
    };
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    chain.submit(vote, PROGRAM, &assign).unwrap();
}

fn registered(chain: &MockChain) {
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(chain, OWNER, &register).unwrap();
    let endpoint = endpoint_needing(chain, SERVICE, Vec::new());
    submit(chain, OWNER, &endpoint).unwrap();
}

fn founded(roles: Roles) -> MockChain {
    let mut chain = MockChain::founded(roles);
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<Valset>("valset");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<HoldsEveryBlobAsCode>("blobs");
    chain.seat::<::programs::Programs>(::programs::PROGRAM);
    chain.seat_awaiting::<Egress>(PROGRAM);
    chain.seat_awaiting::<Asker>(ASKER);
    let members = [ADA, BO].map(|key| Member {
        key: key.to_vec(),
        address: None,
        halo: "node.example.org:9100".into(),
    });
    let genesis = Genesis {
        validators: members.to_vec(),
        member_cap: 8,
        queries: valset_contract::QueryPolicy::Signed,
    };
    chain.init("valset", &genesis).unwrap();
    rostered(&chain);
    for (key, name) in [(OWNER, "Owner"), (OTHER, "Other")] {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        chain
            .submit(Origin::Signed(key.to_vec()), identity::PROGRAM, &create)
            .unwrap();
    }
    chain
}

fn rostered(chain: &MockChain) {
    use ::program::section::{CUSTOM, MODULE};
    let name = b"ducktape.build";
    let mut body = vec![name.len() as u8];
    body.extend(name);
    let mut module = MODULE.to_vec();
    module.extend([1, 1, 0, CUSTOM, body.len() as u8]);
    module.extend(body);
    let entry = |program: &str| ::programs::Entry {
        program: program.into(),
        code: chain
            .put_blob(::programs::CODE_KIND, module.clone())
            .unwrap(),
        params: Vec::new(),
    };
    let genesis = ::programs::Genesis {
        programs: vec![entry(PROGRAM), entry("valset")],
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        founder: None,
        params: Vec::new(),
    };
    chain.init(::programs::PROGRAM, &genesis).unwrap();
}

fn owner_account(chain: &MockChain) -> AccountNumber {
    let asked = identity::Query::OfKey {
        key: OWNER.to_vec(),
    };
    let identity::Reply::Number(Some(owner)) = chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!("the owner key has an account")
    };
    owner
}

fn register_node(chain: &MockChain, node: [u8; 32]) {
    let register = halo::Op::Register {
        owner: owner_account(chain),
    };
    chain
        .submit(Origin::Signed(node.to_vec()), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim {
        node: node.to_vec(),
    };
    chain
        .submit(Origin::Signed(OWNER.to_vec()), halo::PROGRAM, &claim)
        .unwrap();
    let attach = halo::Op::Attach {
        node: node.to_vec(),
        attached: true,
    };
    chain
        .submit(Origin::Signed(OWNER.to_vec()), halo::PROGRAM, &attach)
        .unwrap();
}

fn place(chain: &MockChain, node: [u8; 32], grants: Vec<Capability>) {
    let by_the_vote = Origin::Program("valset".into());
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: "valset".into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let granted = halo::Op::Grants {
        program: PROGRAM.into(),
        grants: Some(halo::Grants {
            grants,
            targets: Vec::new(),
        }),
    };
    chain
        .submit(by_the_vote.clone(), halo::PROGRAM, &granted)
        .unwrap();
    let place = halo::Op::PlaceOn {
        node: node.to_vec(),
        program: PROGRAM.into(),
        folder: None,
    };
    chain.submit(by_the_vote, halo::PROGRAM, &place).unwrap();
}

fn unplace(chain: &MockChain, id: u64) {
    let by_the_vote = Origin::Program("valset".into());
    chain
        .submit(by_the_vote, halo::PROGRAM, &halo::Op::Unplace { id })
        .unwrap();
}

fn coded(chain: &MockChain, code: BlobId) -> Vec<String> {
    let asked = Query::Coded {
        code,
        page: PageRequest::first(10),
    };
    let Reply::Coded(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
}

fn submit(chain: &MockChain, key: &[u8], op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, op)
}

fn runs_egress(chain: &MockChain, key: [u8; 32]) {
    let asked = halo::Query::Placements {
        node: key.to_vec(),
        after: None,
        limit: None,
    };
    let halo::Reply::Placements { placements, .. } = chain.query(halo::PROGRAM, &asked).unwrap()
    else {
        panic!("halo answers Placements")
    };
    if placements.is_empty() {
        register_node(chain, key);
        place(chain, key, vec![Capability::Submit, Capability::Http]);
    }
}

fn relay(note: &[u8]) -> Request {
    Request::Relay {
        note: note.to_vec(),
    }
}

fn http_request(service: &str, target: &str, body: Vec<BlobId>) -> Request {
    Request::Http {
        service: service.into(),
        head: http::Head {
            method: http::Method::Post,
            target: target.into(),
            headers: vec![("anthropic-version".into(), "2023-06-01".into())],
        },
        body,
    }
}

fn ask(chain: &MockChain, request: Request) {
    ask_waiting(chain, request, None);
}

fn ask_waiting(chain: &MockChain, request: Request, wait: Option<u64>) {
    chain
        .submit(
            Origin::Signed(STRANGER.to_vec()),
            ASKER,
            &Ask::Call(request, wait),
        )
        .unwrap();
}

fn entry(chain: &MockChain, id: scheduler::EntryId) -> Option<Entry> {
    let asked = scheduler::Query::Entry { id };
    let scheduler::Reply::Entry(entry) = chain.query(::scheduler::PROGRAM, &asked).unwrap() else {
        panic!()
    };
    entry
}

fn request_row(chain: &MockChain, id: u64) -> Option<RequestRow> {
    let Reply::Request(row) = chain.query(PROGRAM, &Query::Request { id }).unwrap() else {
        panic!()
    };
    row
}

fn assigned(chain: &MockChain, key: [u8; 32]) -> Vec<RequestRow> {
    let asked = Query::Assigned {
        key: key.to_vec(),
        page: PageRequest::every(),
    };
    let Reply::Assigned(rows) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    rows.items
}

fn answer(chain: &MockChain, key: [u8; 32], id: u64, answer: Answer) -> Result<Vec<u8>, Error> {
    submit(chain, &key, &Op::Answer { id, answer })
}

fn answers(chain: &MockChain) -> Answers {
    chain
        .query::<_, (Answers, Vec<Event>)>(ASKER, &())
        .unwrap()
        .0
}

fn heard(chain: &MockChain) -> Vec<Event> {
    chain
        .query::<_, (Answers, Vec<Event>)>(ASKER, &())
        .unwrap()
        .1
}

fn stream(chain: &MockChain, request: Request, wait: Option<u64>) {
    chain
        .submit(
            Origin::Signed(STRANGER.to_vec()),
            ASKER,
            &Ask::Stream(request, wait),
        )
        .unwrap();
}

fn serving(chain: &MockChain, service: &str) -> Vec<Vec<u8>> {
    let asked = Query::ServingPage {
        service: service.into(),
        page: PageRequest::every(),
    };
    let Reply::ServingPage(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!()
    };
    page.items
}

#[test]
fn the_election_takes_turns_and_only_the_elected_node_answers() {
    let chain = chain();
    runs_egress(&chain, ADA);
    runs_egress(&chain, BO);
    only(&chain, HTTP, ADA);
    for _ in 0..3 {
        ask(&chain, relay(b"ping"));
    }
    ask(&chain, http_request(HTTP, MESSAGES, Vec::new()));
    let ada: Vec<u64> = assigned(&chain, ADA).iter().map(|row| row.id).collect();
    let bo: Vec<u64> = assigned(&chain, BO).iter().map(|row| row.id).collect();
    assert_eq!((ada, bo), (vec![1, 3, 4], vec![2]));
    let row = &assigned(&chain, BO)[0];
    assert_eq!(
        (row.requester.as_str(), &row.request, row.made),
        (ASKER, &relay(b"ping"), 1)
    );

    let same_block = answer(&chain, BO, 2, Answer::Output(Vec::new())).unwrap_err();
    assert_eq!(same_block.code, code::WRONG_STATE);
    chain.at(2, 0);
    let wrong = answer(&chain, ADA, 2, Answer::Output(Vec::new())).unwrap_err();
    assert_eq!(wrong.code, code::UNAUTHORIZED);
    answer(&chain, BO, 2, Answer::Output(b"pong".to_vec())).unwrap();
    answer(&chain, ADA, 4, Answer::Failed("upstream timed out".into())).unwrap();
    let [pong, failed] = answers(&chain).try_into().unwrap();
    assert_eq!(pong.unwrap(), b"pong");
    let failed = failed.unwrap_err();
    assert_eq!(
        (failed.code.as_str(), failed.message.as_str()),
        (
            code::WRONG_STATE,
            "node 0101010101010101010101010101010101010101010101010101010101010101 failed request 4: upstream timed out"
        )
    );
    assert!(assigned(&chain, BO).is_empty());
    let twice = answer(&chain, BO, 2, Answer::Output(Vec::new())).unwrap_err();
    assert_eq!(twice.code, code::NOT_FOUND);
}

#[test]
fn a_declined_answer_keeps_its_tag_is_refused_and_leaves_the_request_with_its_node() {
    let declined = Answer::Declined("not mine".into());
    assert_eq!(
        abi::encode(&declined),
        abi::encode(&(2u8, "not mine".to_owned()))
    );
    let chain = chain();
    runs_egress(&chain, ADA);
    runs_egress(&chain, BO);
    ask(&chain, relay(b"ping"));
    chain.at(2, 0);
    let refused = answer(&chain, ADA, 1, declined).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(assigned(&chain, ADA).len(), 1);
    assert!(assigned(&chain, BO).is_empty());
    answer(&chain, ADA, 1, Answer::Output(b"pong".to_vec())).unwrap();
    let [pong] = answers(&chain).try_into().unwrap();
    assert_eq!(pong.unwrap(), b"pong");
}

#[test]
fn a_registered_service_takes_no_key_until_its_owner_assigns_some() {
    let chain = chain();
    let register = Op::Register {
        service: SERVICE.into(),
    };
    registered(&chain);
    let again = submit(&chain, OTHER, &register).unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
    for reserved in RESERVED {
        let taken = Op::Register {
            service: reserved.into(),
        };
        assert_eq!(
            submit(&chain, OWNER, &taken).unwrap_err().code,
            code::INVALID_INPUT,
            "{reserved}"
        );
    }
    let by_node = submit(&chain, &ADA, &register).unwrap_err();
    assert_eq!(by_node.code, code::UNAUTHORIZED);

    runs_egress(&chain, ADA);
    runs_egress(&chain, BO);
    assert!(
        serving(&chain, SERVICE).is_empty(),
        "nobody is assigned yet, so no key serves"
    );
    ask(&chain, http_request("nope", "/v1/messages", Vec::new()));
    let [unregistered] = answers(&chain).try_into().unwrap();
    assert_eq!(unregistered.unwrap_err().code, code::NOT_FOUND);

    let assign = Op::Assign {
        service: SERVICE.into(),
        nodes: vec![ADA.to_vec(), STRANGER.to_vec()],
    };
    let not_owner = submit(&chain, OTHER, &assign).unwrap_err();
    assert_eq!(not_owner.code, code::UNAUTHORIZED);
    submit(&chain, OWNER, &assign).unwrap();
    assert_eq!(serving(&chain, SERVICE), [ADA.to_vec()]);
    for _ in 0..2 {
        ask(&chain, http_request(SERVICE, "/v1/messages", Vec::new()));
    }
    assert_eq!(assigned(&chain, ADA).len(), 2);
    assert!(assigned(&chain, BO).is_empty());
    let Reply::Service(Some(row)) = chain
        .query(
            PROGRAM,
            &Query::Service {
                name: SERVICE.into(),
            },
        )
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(row.nodes, [ADA.to_vec(), STRANGER.to_vec()]);

    let full_url = http_request(SERVICE, MESSAGES, Vec::new());
    let relayed_as_http = http_request(RELAY, "/", Vec::new());
    let path_to_http = http_request(HTTP, "/v1/messages", Vec::new());
    for request in [full_url, relayed_as_http, path_to_http] {
        ask(&chain, request);
    }
    let refused = &answers(&chain)[2..];
    assert!(
        refused
            .iter()
            .all(|answer| answer.as_ref().unwrap_err().code == code::INVALID_INPUT),
        "{refused:?}"
    );
}

#[test]
fn a_node_answers_while_it_runs_egress_and_only_a_program_calls() {
    let chain = chain();
    ask(&chain, relay(b""));
    let [unserved] = answers(&chain).try_into().unwrap();
    assert_eq!(unserved.unwrap_err().code, code::NOT_FOUND);
    runs_egress(&chain, STRANGER);
    assert_eq!(serving(&chain, RELAY), [STRANGER.to_vec()]);
    unplace(&chain, 0);
    assert!(serving(&chain, RELAY).is_empty());
    runs_egress(&chain, ADA);
    assert_eq!(serving(&chain, RELAY), [ADA.to_vec()]);
    let direct = Op::Request {
        request: relay(b""),
        delivery: Delivery::Whole,
        wait: None,
    };
    let signed = submit(&chain, &ADA, &direct).unwrap_err();
    assert_eq!(signed.code, code::UNAUTHORIZED);
    let emitted = chain
        .submit(
            Origin::Signed(STRANGER.to_vec()),
            ASKER,
            &Ask::Emit(relay(b"")),
        )
        .unwrap_err();
    assert_eq!(emitted.code, code::WRONG_STATE);
    assert!(assigned(&chain, ADA).is_empty());
}

#[test]
fn an_assign_list_admits_only_the_keys_it_names() {
    let chain = chain();
    registered(&chain);
    let assign = Op::Assign {
        service: SERVICE.into(),
        nodes: vec![STRANGER.to_vec()],
    };
    submit(&chain, OWNER, &assign).unwrap();
    runs_egress(&chain, STRANGER);
    assert_eq!(serving(&chain, SERVICE), [STRANGER.to_vec()]);
    ask(&chain, http_request(SERVICE, "/v1/messages", Vec::new()));
    let [row] = assigned(&chain, STRANGER).try_into().unwrap();
    chain.at(2, 0);
    answer(&chain, STRANGER, row.id, Answer::Output(b"pong".to_vec())).unwrap();
    let [pong] = answers(&chain).try_into().unwrap();
    assert_eq!(pong.unwrap(), b"pong");

    let unassigned = [8u8; 32];
    runs_egress(&chain, unassigned);
    assert_eq!(serving(&chain, SERVICE), [STRANGER.to_vec()]);
    let cost = |chain: &MockChain| {
        let before = chain.host(PROGRAM).borrow().work;
        assert_eq!(serving(chain, SERVICE), [STRANGER.to_vec()]);
        let after = chain.host(PROGRAM).borrow().work;
        (after.gets - before.gets, after.scanned - before.scanned)
    };
    let few = cost(&chain);
    for spam in 10u8..40 {
        runs_egress(&chain, [spam; 32]);
    }
    assert_eq!(
        cost(&chain),
        few,
        "keys nobody assigned add no work to an election"
    );
}

#[test]
fn an_open_service_is_answered_wherever_egress_runs_with_its_endpoints_grants() {
    let chain = chain();
    let register = Op::Register {
        service: SERVICE.into(),
    };
    submit(&chain, OWNER, &register).unwrap();
    let open = Op::Servers {
        service: SERVICE.into(),
        servers: Servers::Anyone,
    };
    submit(&chain, OWNER, &open).unwrap();
    runs_egress(&chain, STRANGER);
    runs_egress(&chain, ADA);
    assert!(
        serving(&chain, SERVICE).is_empty(),
        "no node can answer a service that names no endpoint"
    );
    let needs = vec![Capability::Process, Capability::Http];
    let unheld = Op::Endpoint {
        service: SERVICE.into(),
        endpoint: Some(Endpoint {
            code: BlobId::Sha256([5; 32]),
            needs: needs.clone(),
            base: None,
        }),
    };
    assert_eq!(
        submit(&chain, OWNER, &unheld).unwrap_err().code,
        code::NOT_FOUND
    );
    let endpoint = endpoint_needing(&chain, SERVICE, needs.clone());
    submit(&chain, OWNER, &endpoint).unwrap();
    let Op::Endpoint {
        endpoint: Some(Endpoint { code: wasm, .. }),
        ..
    } = endpoint
    else {
        unreachable!()
    };
    assert_eq!(coded(&chain, wasm), [SERVICE]);
    for lacking in [vec![Capability::Submit], vec![Capability::Http]] {
        place(&chain, STRANGER, lacking);
        assert!(serving(&chain, SERVICE).is_empty());
    }
    place(&chain, STRANGER, needs);
    assert_eq!(serving(&chain, SERVICE), [ADA.to_vec(), STRANGER.to_vec()]);
    let cleared = Op::Endpoint {
        service: SERVICE.into(),
        endpoint: None,
    };
    assert_eq!(
        submit(&chain, &STRANGER, &cleared).unwrap_err().code,
        code::UNAUTHORIZED
    );
    submit(&chain, OWNER, &cleared).unwrap();
    assert!(serving(&chain, SERVICE).is_empty());
    assert!(coded(&chain, wasm).is_empty());
}

#[test]
fn a_request_that_names_a_wait_schedules_its_own_expiry_and_an_answer_cancels_it() {
    let chain = chain();
    runs_egress(&chain, ADA);
    ask_waiting(&chain, relay(b""), Some(64));
    let row = request_row(&chain, 1).expect("the request is open");
    let expiry = entry(&chain, row.expiry).expect("the request scheduled its expiry");
    assert_eq!(
        (
            expiry.scheduler.as_str(),
            expiry.target.as_str(),
            expiry.height
        ),
        (PROGRAM, PROGRAM, 65)
    );
    assert_eq!(expiry.payload, abi::encode(&Op::Expire { id: 1 }));
    chain.at(2, 0);
    answer(&chain, ADA, 1, Answer::Output(b"pong".to_vec())).unwrap();
    assert_eq!(entry(&chain, row.expiry), None);
    let [pong] = answers(&chain).try_into().unwrap();
    assert_eq!(pong.unwrap(), b"pong");
    chain.at(66, 0);
    assert_eq!(answers(&chain).len(), 1);
}

#[test]
fn a_request_that_names_no_wait_is_open_a_thousand_blocks_on_and_its_late_answer_reaches_the_caller()
 {
    let chain = chain();
    runs_egress(&chain, ADA);
    ask(&chain, relay(b""));
    chain.at(1_001, 0);
    assert!(answers(&chain).is_empty(), "no number of blocks ends it");
    assert_eq!(serving(&chain, RELAY), [ADA.to_vec()]);
    answer(&chain, ADA, 1, Answer::Output(b"pong".to_vec())).unwrap();
    let [pong] = answers(&chain).try_into().unwrap();
    assert_eq!(pong.unwrap(), b"pong");
}

#[test]
fn an_unanswered_request_expires_by_its_own_run_and_a_late_answer_is_refused() {
    let chain = chain();
    runs_egress(&chain, ADA);
    ask_waiting(&chain, relay(b""), Some(3));
    let row = request_row(&chain, 1).expect("the request is open");
    assert_eq!(entry(&chain, row.expiry).unwrap().height, 4);
    chain.at(4, 0);
    assert!(answers(&chain).is_empty());
    assert!(request_row(&chain, 1).is_some());
    chain.at(5, 0);
    let [expired] = answers(&chain).try_into().unwrap();
    let expired = expired.unwrap_err();
    assert_eq!(expired.code.as_str(), EXPIRED);
    assert_eq!(request_row(&chain, 1), None);
    assert!(assigned(&chain, ADA).is_empty());
    assert_eq!(entry(&chain, row.expiry), None, "the expiry ran");
    let late = answer(&chain, ADA, 1, Answer::Output(Vec::new())).unwrap_err();
    assert_eq!(late.code, code::NOT_FOUND);
    assert_eq!(chain.frames(), 0);
}

#[test]
fn an_expire_not_from_the_requests_own_scheduled_run_is_refused() {
    let chain = chain();
    runs_egress(&chain, ADA);
    ask_waiting(&chain, relay(b""), Some(64));
    let expire = Op::Expire { id: 1 };
    let signed = submit(&chain, &STRANGER, &expire).unwrap_err();
    assert_eq!(signed.code, code::UNAUTHORIZED);
    let sent = chain
        .submit(Origin::Program(ASKER.into()), PROGRAM, &expire)
        .unwrap_err();
    assert_eq!(sent.code, code::UNAUTHORIZED);
    let scheduled_by = |program: &str| {
        let schedule = scheduler::Op::Schedule {
            height: 2,
            target: PROGRAM.into(),
            payload: abi::encode(&expire),
        };
        let id = chain
            .submit(
                Origin::Program(program.into()),
                ::scheduler::PROGRAM,
                &schedule,
            )
            .unwrap();
        abi::decode::<scheduler::EntryId>(&id).unwrap()
    };
    let by_asker = scheduled_by(ASKER);
    let other_entry = scheduled_by(PROGRAM);
    chain.at(3, 0);
    for id in [by_asker, other_entry] {
        let ran = entry(&chain, id).unwrap().receipt.expect("the run ran");
        let abi::Outcome::Rejected(refusal) = ran.outcome else {
            panic!("entry {id} expired the request");
        };
        assert_eq!(refusal.reason, code::UNAUTHORIZED);
    }
    assert!(request_row(&chain, 1).is_some());
    assert!(answers(&chain).is_empty());
}

#[test]
fn a_named_wait_is_at_least_one_block_and_alone_needs_the_scheduler_role() {
    let chain = chain();
    runs_egress(&chain, ADA);
    ask_waiting(&chain, relay(b""), Some(0));
    let unscheduled: Roles = MockHost::roles()
        .iter()
        .filter(|(role, _)| *role != abi::role::SCHEDULER)
        .collect();
    let bare = chain_with(unscheduled);
    runs_egress(&bare, ADA);
    ask_waiting(&bare, relay(b""), Some(3));
    ask(&bare, relay(b""));
    let [no_wait] = answers(&chain).try_into().unwrap();
    assert_eq!(no_wait.unwrap_err().code, code::INVALID_INPUT);
    let [unbound] = answers(&bare).try_into().unwrap();
    assert_eq!(unbound.unwrap_err().code, code::UNSUPPORTED);
    assert!(assigned(&chain, ADA).is_empty());
    assert_eq!(assigned(&bare, ADA).len(), 1);
}

#[test]
fn an_answer_the_caller_refuses_still_closes_the_request() {
    let chain = chain();
    runs_egress(&chain, ADA);
    ask(&chain, relay(b""));
    chain.at(2, 0);
    answer(&chain, ADA, 1, Answer::Output(b"refuse me".to_vec())).unwrap();
    assert!(answers(&chain).is_empty());
    assert!(assigned(&chain, ADA).is_empty());
    assert_eq!(chain.frames(), 0);
}

#[test]
fn a_request_names_parts_already_on_the_network() {
    let chain = chain();
    runs_egress(&chain, ADA);
    let body = b"{\"model\":\"m\"}".to_vec();
    let part = blob_id(HashKind::Sha256, "part", &body).unwrap();
    let with_part = |part| http_request(HTTP, MESSAGES, vec![part]);
    chain
        .submit(
            Origin::Signed(STRANGER.to_vec()),
            ASKER,
            &Ask::Call(with_part(part), None),
        )
        .unwrap();
    let [missing] = answers(&chain).try_into().unwrap();
    assert_eq!(missing.unwrap_err().code, code::NOT_FOUND);
    chain.host(PROGRAM).borrow_mut().blobs.insert(
        part,
        Blob {
            kind: "part".into(),
            body,
        },
    );
    chain
        .submit(
            Origin::Signed(STRANGER.to_vec()),
            ASKER,
            &Ask::Call(with_part(part), None),
        )
        .unwrap();
    assert_eq!(assigned(&chain, ADA)[0].request.parts(), [part]);
}

fn held(chain: &MockChain) -> Vec<BlobId> {
    let host = chain.host(PROGRAM).borrow();
    let lines = host.lines.iter();
    let own = lines.filter(|((holder, _), _)| holder.as_str() == PROGRAM);
    own.map(|(_, part)| *part).collect()
}

#[test]
fn an_open_request_holds_its_body_until_its_node_answers() {
    let chain = chain();
    runs_egress(&chain, ADA);
    let part = chain.put_blob("part", b"{}".to_vec()).unwrap();
    for _ in 0..2 {
        ask(&chain, http_request(HTTP, MESSAGES, vec![part]));
    }
    assert_eq!(
        held(&chain),
        [part, part],
        "each request on lines of its own"
    );
    chain.at(2, 0);
    let [first, second] = assigned(&chain, ADA).try_into().unwrap();
    answer(&chain, ADA, first.id, Answer::Failed("cut".into())).unwrap();
    assert_eq!(held(&chain), [part]);
    answer(&chain, ADA, second.id, Answer::Failed("cut".into())).unwrap();
    assert!(held(&chain).is_empty());
}

#[test]
fn a_head_names_a_url_or_a_path_and_leaves_framing_and_identity_to_the_node() {
    let head = |headers: Vec<(&str, &str)>, target: &str| http::Head {
        method: http::Method::Post,
        target: target.into(),
        headers: headers
            .into_iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect(),
    };
    for url in [MESSAGES, "http://127.0.0.1:8080/x?y=1"] {
        assert!(head(Vec::new(), url).check().is_ok(), "{url}");
    }
    for url in [
        "/v1/messages",
        "ftp://host/",
        "https:///path",
        "https://host/a b",
    ] {
        assert!(head(Vec::new(), url).check().is_err(), "{url}");
    }
    for path in [
        "/",
        "/v1/messages",
        "/v1/models/claude-test?beta=true",
        "/a..b/c.",
    ] {
        assert!(head(Vec::new(), path).check_path().is_ok(), "{path}");
    }
    for path in [
        "v1/messages",
        MESSAGES,
        "/../admin",
        "/v1/./x",
        "/v1/%2E%2e/x",
        "/v1/..",
        "/v1\\..\\x",
        "/a b",
    ] {
        assert!(head(Vec::new(), path).check_path().is_err(), "{path}");
    }
    for name in ["authorization", "x-api-key", "cookie"] {
        assert!(head(vec![(name, "x")], "/").check_path().is_ok(), "{name}");
    }
    for name in ["host", "content-length", "connection", "ducktape-program"] {
        assert!(head(vec![(name, "x")], "/").check_path().is_err(), "{name}");
    }
    assert!(head(vec![("X-Upper", "x")], MESSAGES).check().is_err());
}

#[test]
fn an_events_request_hears_each_event_and_its_call_answers_the_streams_end() {
    let chain = chain();
    runs_egress(&chain, ADA);
    stream(&chain, http_request(HTTP, MESSAGES, Vec::new()), Some(5));
    let row = request_row(&chain, 1).expect("the request is open");
    assert_eq!(
        row.delivery,
        Delivery::Events {
            deliver: vec![heard_tag()]
        }
    );
    let event = |seq: u64, data: &[u8]| Event {
        id: 1,
        seq,
        data: data.to_vec(),
    };
    let same_block = submit(&chain, &ADA, &Op::Events(vec![event(0, b"a")])).unwrap_err();
    assert_eq!(same_block.code, code::WRONG_STATE);
    chain.at(3, 0);
    let other = submit(&chain, &BO, &Op::Events(vec![event(0, b"a")])).unwrap_err();
    assert_eq!(other.code, code::UNAUTHORIZED);
    submit(&chain, &ADA, &Op::Events(vec![event(0, b"data: one")])).unwrap();
    let moved = request_row(&chain, 1).unwrap();
    assert_eq!(entry(&chain, row.expiry), None);
    assert_eq!(entry(&chain, moved.expiry).unwrap().height, 3 + 5);
    chain.at(7, 0);
    submit(&chain, &ADA, &Op::Events(vec![event(1, b"data: two")])).unwrap();
    assert_eq!(
        heard(&chain),
        [event(0, b"data: one"), event(1, b"data: two")]
    );
    assert!(answers(&chain).is_empty());
    let end = StreamEnd::Complete {
        status: 200,
        headers: vec![("content-type".into(), "text/event-stream".into())],
    };
    let ended = Op::EndStream {
        id: 1,
        events: 2,
        end: end.clone(),
    };
    submit(&chain, &ADA, &ended).unwrap();
    let [answered] = answers(&chain).try_into().unwrap();
    let answered: http::Response = abi::decode(&answered.unwrap()).unwrap();
    let StreamEnd::Complete { status, headers } = end else {
        unreachable!()
    };
    assert_eq!(
        answered,
        http::Response {
            status,
            headers,
            body: Vec::new()
        }
    );
    let last = request_row(&chain, 1);
    assert_eq!(last, None);
    assert!(assigned(&chain, ADA).is_empty());
}

#[test]
fn events_in_one_frame_are_heard_in_its_order_and_move_the_expiry_once() {
    let chain = chain();
    runs_egress(&chain, ADA);
    stream(&chain, http_request(HTTP, MESSAGES, Vec::new()), Some(5));
    let before = request_row(&chain, 1).unwrap().expiry;
    chain.at(3, 0);
    let event = |seq: u64, data: &[u8]| Event {
        id: 1,
        seq,
        data: data.to_vec(),
    };
    let empty = submit(&chain, &ADA, &Op::Events(Vec::new())).unwrap_err();
    assert_eq!(empty.code, code::INVALID_INPUT);
    let frame = vec![event(0, b"a"), event(1, b"b"), event(2, b"c")];
    submit(&chain, &ADA, &Op::Events(frame.clone())).unwrap();
    assert_eq!(heard(&chain), frame);
    let moved = request_row(&chain, 1).unwrap().expiry;
    assert_eq!(entry(&chain, before), None);
    assert_eq!(entry(&chain, moved).unwrap().height, 3 + 5);
}

#[test]
fn a_cut_stream_fails_its_call_and_a_whole_request_takes_no_event_or_end() {
    let chain = chain();
    runs_egress(&chain, ADA);
    ask(&chain, relay(b""));
    stream(&chain, http_request(HTTP, MESSAGES, Vec::new()), None);
    chain.at(2, 0);
    let cut = StreamEnd::Cut {
        reason: "stream_broken".into(),
    };
    let to_whole = [
        Op::Events(vec![Event {
            id: 1,
            seq: 0,
            data: Vec::new(),
        }]),
        Op::EndStream {
            id: 1,
            events: 0,
            end: cut.clone(),
        },
    ];
    for op in to_whole {
        assert_eq!(
            submit(&chain, &ADA, &op).unwrap_err().code,
            code::WRONG_STATE
        );
    }
    let broken = Op::EndStream {
        id: 2,
        events: 0,
        end: cut,
    };
    submit(&chain, &ADA, &broken).unwrap();
    let [failed] = answers(&chain).try_into().unwrap();
    let failed = failed.unwrap_err();
    assert_eq!(failed.code.as_str(), STREAM_CUT);
    assert_eq!(request_row(&chain, 2), None);
    assert!(request_row(&chain, 1).is_some());
}

#[test]
fn an_http_call_answers_a_response_whether_its_reply_came_whole_or_as_events() {
    let chain = chain();
    runs_egress(&chain, ADA);
    for _ in 0..2 {
        stream(&chain, http_request(HTTP, MESSAGES, Vec::new()), None);
    }
    chain.at(2, 0);
    let limited = http::Response {
        status: 429,
        headers: vec![("content-type".into(), "application/json".into())],
        body: b"{\"type\":\"error\"}".to_vec(),
    };
    answer(&chain, ADA, 1, Answer::Output(abi::encode(&limited))).unwrap();
    let headers = vec![("content-type".to_owned(), "text/event-stream".to_owned())];
    let completed = Op::EndStream {
        id: 2,
        events: 0,
        end: StreamEnd::Complete {
            status: 200,
            headers: headers.clone(),
        },
    };
    submit(&chain, &ADA, &completed).unwrap();
    let decoded: Vec<http::Response> = answers(&chain)
        .into_iter()
        .map(|answer| abi::decode(&answer.unwrap()).unwrap())
        .collect();
    let streamed = http::Response {
        status: 200,
        headers,
        body: Vec::new(),
    };
    assert_eq!(decoded, [limited, streamed]);
}

#[test]
fn an_event_the_requester_refuses_is_passed_over_and_the_next_one_is_heard() {
    let chain = chain();
    runs_egress(&chain, ADA);
    stream(&chain, http_request(HTTP, MESSAGES, Vec::new()), Some(5));
    let before = request_row(&chain, 1).unwrap().expiry;
    chain.at(2, 0);
    let event = |seq: u64, data: &[u8]| Event {
        id: 1,
        seq,
        data: data.to_vec(),
    };
    submit(&chain, &ADA, &Op::Events(vec![event(0, REFUSED_EVENT)])).unwrap();
    let moved = request_row(&chain, 1).unwrap().expiry;
    assert_eq!(entry(&chain, before), None);
    assert_eq!(entry(&chain, moved).unwrap().height, 2 + 5);
    assert!(heard(&chain).is_empty());
    let sent = [(3, 1, b"two"), (4, 1, b"two"), (5, 0, b"new")];
    for (height, seq, data) in sent {
        chain.at(height, 0);
        submit(&chain, &ADA, &Op::Events(vec![event(seq, data)])).unwrap();
    }
    assert_eq!(heard(&chain), [event(1, b"two"), event(0, b"new")]);
}

#[test]
fn a_relay_asked_as_events_is_refused() {
    let chain = chain();
    runs_egress(&chain, ADA);
    stream(&chain, relay(b""), None);
    let [refused] = answers(&chain).try_into().unwrap();
    let refused = refused.unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.message.as_str()),
        (
            code::INVALID_INPUT,
            "a relay is answered whole: ask it with Delivery::Whole"
        )
    );
    assert_eq!(request_row(&chain, 1), None);
}

fn web(chain: &MockChain, servers: Servers) {
    let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let op = Op::Servers {
        service: HTTP.into(),
        servers,
    };
    chain.submit(vote, PROGRAM, &op).unwrap();
}

fn fetch(chain: &MockChain) {
    ask(chain, http_request(HTTP, MESSAGES, Vec::new()));
}

fn refused(chain: &MockChain) -> (String, String) {
    let refused = answers(chain).pop().unwrap().unwrap_err();
    (refused.code.as_str().to_owned(), refused.message)
}

#[test]
fn a_network_with_the_web_off_says_how_it_is_turned_on_and_the_vote_turns_it_on_so() {
    let chain = founded(MockHost::roles());
    register_node(&chain, ADA);
    place(&chain, ADA, vec![Capability::Submit, Capability::Http]);
    let off = (code::NOT_FOUND.to_owned(), crate::WEB_OFF.to_owned());
    fetch(&chain);
    assert_eq!(refused(&chain), off);
    web(&chain, Servers::Anyone);
    fetch(&chain);
    assert_eq!(assigned(&chain, ADA).len(), 1);
}

#[test]
fn a_new_network_has_the_web_and_its_vote_turns_it_off_and_on_again() {
    let chain = founded(MockHost::roles());
    chain.init(PROGRAM, &()).unwrap();
    register_node(&chain, ADA);
    place(&chain, ADA, vec![Capability::Submit, Capability::Http]);
    fetch(&chain);
    assert_eq!(assigned(&chain, ADA).len(), 1);
    web(&chain, Servers::Nobody);
    assert!(serving(&chain, HTTP).is_empty());
    fetch(&chain);
    assert_eq!(refused(&chain).1, crate::WEB_OFF);
    web(&chain, Servers::Anyone);
    fetch(&chain);
    assert_eq!(assigned(&chain, ADA).len(), 2);
}

#[test]
fn a_list_whose_node_left_egress_leaves_the_web_off_until_one_vote_turns_it_on() {
    let chain = founded(MockHost::roles());
    register_node(&chain, ADA);
    place(&chain, ADA, vec![Capability::Submit, Capability::Http]);
    only(&chain, HTTP, BO);
    fetch(&chain);
    let (_, why) = refused(&chain);
    assert_eq!(
        why,
        "none of the nodes Assign named for http runs egress with the grants it needs: Servers or Assign chooses again"
    );
    assert!(serving(&chain, HTTP).is_empty());
    web(&chain, Servers::Anyone);
    assert_eq!(serving(&chain, HTTP), [ADA.to_vec()]);
    web(&chain, Servers::Nobody);
    fetch(&chain);
    assert_eq!(refused(&chain).1, crate::WEB_OFF);
    web(&chain, Servers::Anyone);
    fetch(&chain);
    assert_eq!(assigned(&chain, ADA).len(), 1);
}

#[test]
fn http_takes_no_endpoint_and_the_refusal_names_its_switch() {
    let chain = founded(MockHost::roles());
    register_node(&chain, ADA);
    place(&chain, ADA, vec![Capability::Submit, Capability::Http]);
    let vote = || Origin::Program(MockHost::role(abi::role::VALIDATORS));
    let named = endpoint_needing(&chain, HTTP, vec![Capability::Http]);
    let cleared = Op::Endpoint {
        service: HTTP.into(),
        endpoint: None,
    };
    for (servers, serves) in [(Servers::Nobody, false), (Servers::Anyone, true)] {
        web(&chain, servers);
        for op in [&named, &cleared] {
            let refused = chain.submit(vote(), PROGRAM, op).unwrap_err();
            assert_eq!(
                (refused.code.as_str(), refused.message.as_str()),
                (code::INVALID_INPUT, crate::WEB_TAKES_NO_ENDPOINT)
            );
            assert_eq!(!serving(&chain, HTTP).is_empty(), serves);
        }
    }
}

#[test]
fn an_event_from_another_program_is_refused() {
    let chain = chain();
    let forged = Ask::Heard(Event {
        id: 1,
        seq: 0,
        data: Vec::new(),
    });
    let refused = chain
        .submit(Origin::Program("valset".into()), ASKER, &forged)
        .unwrap_err();
    assert_eq!(
        (refused.code.as_str(), refused.message.as_str()),
        (code::UNAUTHORIZED, "an event comes from the egress role")
    );
    assert!(heard(&chain).is_empty());
}

fn sender(chain: &MockChain, id: u64) -> Option<AccountNumber> {
    let Reply::Sender(account) = chain.query(PROGRAM, &Query::Sender { id }).unwrap() else {
        panic!()
    };
    account
}

fn agent(chain: &MockChain) -> AccountNumber {
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: ASKER.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let owner = Origin::Signed(OWNER.to_vec());
    let create = identity::Op::CreateAgent {
        name: "Scout".into(),
    };
    let made = chain
        .submit(owner.clone(), identity::PROGRAM, &create)
        .unwrap();
    let agent = abi::decode(&made).unwrap();
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: ASKER.into(),
            config: "/scout.md".into(),
        }),
    };
    chain.submit(owner, identity::PROGRAM, &script).unwrap();
    agent
}

fn ask_as(chain: &MockChain, account: AccountNumber, request: Request) {
    let asked = Ask::CallAs(account, request);
    chain
        .submit(Origin::Signed(STRANGER.to_vec()), ASKER, &asked)
        .unwrap();
}

#[test]
fn a_request_names_the_account_it_was_sent_as_until_it_closes() {
    let chain = chain();
    runs_egress(&chain, ADA);
    let agent = agent(&chain);
    ask_as(&chain, agent, relay(b"ping"));
    ask(&chain, relay(b"pong"));
    assert_eq!(sender(&chain, 1), Some(agent));
    assert_ne!(sender(&chain, 2), Some(agent));
    chain.at(2, 0);
    answer(&chain, ADA, 1, Answer::Output(b"done".to_vec())).unwrap();
    assert_eq!(sender(&chain, 1), None);
    assert!(request_row(&chain, 1).is_none());
}

fn heard_by(chain: &MockChain, program: &str) -> Vec<Event> {
    chain
        .query::<_, (Answers, Vec<Event>)>(program, &())
        .unwrap()
        .1
}

#[test]
fn an_open_requests_events_reach_its_requester_under_the_id_a_rename_gave_it() {
    let mut chain = chain();
    chain.seat_awaiting::<Asker>("o/asker");
    runs_egress(&chain, ADA);
    for _ in 0..2 {
        stream(&chain, http_request(HTTP, MESSAGES, Vec::new()), None);
    }
    chain.rename(ASKER, "o/asker").unwrap();
    for id in [1, 2] {
        assert_eq!(request_row(&chain, id).unwrap().requester, "o/asker");
    }
    let event = Event {
        id: 1,
        seq: 0,
        data: b"data: one".to_vec(),
    };
    chain.at(2, 0);
    submit(&chain, &ADA, &Op::Events(vec![event.clone()])).unwrap();
    assert_eq!(heard_by(&chain, "o/asker"), [event]);
    assert!(heard(&chain).is_empty());
}

#[test]
fn a_rename_is_the_same_work_however_many_requests_its_program_has_open() {
    let rename_with = |requests| {
        let chain = chain();
        runs_egress(&chain, ADA);
        for _ in 0..requests {
            stream(&chain, http_request(HTTP, MESSAGES, Vec::new()), None);
        }
        chain.host(PROGRAM).borrow_mut().work = ::program::Work::default();
        chain.rename(ASKER, "o/asker").unwrap();
        chain.host(PROGRAM).borrow().work
    };
    assert_eq!(rename_with(1), rename_with(20));
}

struct HoldsEveryBlobAsCode;

impl ::program::Program for HoldsEveryBlobAsCode {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn query(
        _: &::program::QueryCtx,
        _: blob::contract::Query,
    ) -> Result<blob::contract::Reply, ::program::Error> {
        let holding = blob::contract::Holding {
            bundle: 1,
            len: 0,
            kind: programs_contract::CODE_KIND.into(),
            since: 1,
        };
        Ok(blob::contract::Reply::Held(Some(holding)))
    }
}
