//! The compute extension on a MockChain: an offer by the node's owner alone, each run an agent's
//! caller asks handed to a covering node with room or queued till one has, its beats and kept end reaching the caller
//! (files absent here, so the end says its log was not kept), and a cancel.
use ::program::{
    Awaiting, Ctx, Error, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, code,
};
use borsh::{BorshDeserialize, BorshSerialize};
use files_trait::Change;
use serde_json::{Value, json};
use store::Item;

use ::identity;

use crate::*;

mod announced;
mod by_trait;
mod in_parts;
mod inputs;
mod longest_wait;
mod offered;
mod outputs;
mod reads;
mod used;

const NODE: [u8; 32] = [7; 32];
const RESERVED: [u8; 32] = [8; 32];
const OWNER_KEY: &[u8] = b"owner-key";
const OTHER_KEY: &[u8] = b"other-key";
const CALLER: &str = "caller";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Fake {
    RunAs(AccountNumber, Op),
    Heard(Event),
    Run(Op),
    HearNoMore,
}

type Answers = Vec<Result<Vec<u8>, Error>>;

const ANSWERS: Item<Answers> = Item::new("answers");
const HEARD: Item<Vec<Event>> = Item::new("heard");
const HEARS_NO_MORE: Item<bool> = Item::new("hears-no-more");

struct Caller;

impl Program for Caller {
    const NAME: &'static str = CALLER;
    type Op = Fake;
    type Query = ();
    type Reply = (Answers, Vec<Event>);

    fn query(ctx: &QueryCtx, (): ()) -> Result<(Answers, Vec<Event>), Error> {
        let answers = ANSWERS.get(ctx)?.unwrap_or_default();
        Ok((answers, HEARD.get(ctx)?.unwrap_or_default()))
    }
}

impl Awaiting for Caller {
    async fn execute(ctx: Ctx, fake: Fake) -> Result<(), Error> {
        match fake {
            Fake::RunAs(agent, op) => {
                let answer = ctx.call_raw_as(agent, PROGRAM, abi::encode(&op)).await;
                let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
                answers.push(answer);
                ANSWERS.put(&ctx, &answers);
            }
            Fake::Run(op) => {
                let answer = ctx.call_raw(PROGRAM, abi::encode(&op)).await;
                let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
                answers.push(answer);
                ANSWERS.put(&ctx, &answers);
            }
            Fake::HearNoMore => HEARS_NO_MORE.put(&ctx, &true),
            Fake::Heard(_) if HEARS_NO_MORE.get(&ctx)?.is_some() => {
                return Err(invalid("Op did not decode"));
            }
            Fake::Heard(event) => {
                let mut heard = HEARD.get(&ctx)?.unwrap_or_default();
                heard.push(event);
                HEARD.put(&ctx, &heard);
            }
        }
        Ok(())
    }
}

struct World {
    chain: MockChain,
    agent: AccountNumber,
}

fn user(chain: &MockChain, key: &[u8], name: &str) -> AccountNumber {
    let create = identity::Op::Create {
        name: name.into(),
        scheme: Scheme::Ed25519,
    };
    let made = chain
        .submit(Origin::Signed(key.to_vec()), identity::PROGRAM, &create)
        .unwrap();
    abi::decode(&made).unwrap()
}

fn agent(chain: &MockChain, manager: &[u8], name: &str) -> AccountNumber {
    let manager = Origin::Signed(manager.to_vec());
    let create = identity::Op::CreateAgent { name: name.into() };
    let made = chain
        .submit(manager.clone(), identity::PROGRAM, &create)
        .unwrap();
    let agent: AccountNumber = abi::decode(&made).unwrap();
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: CALLER.into(),
            config: format!("/{name}.md"),
        }),
    };
    chain.submit(manager, identity::PROGRAM, &script).unwrap();
    agent
}

fn registered(chain: &MockChain, program: &str) {
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: program.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
}

fn world() -> World {
    world_on(MockChain::default())
}

fn world_on(mut chain: MockChain) -> World {
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<HoldsEveryBlobAsCode>("blobs");
    let roster = chain.seat::<programs::Programs>(programs::PROGRAM);
    validators_role::mock::Network::of([]).sits_in(&roster);
    chain.seat_awaiting::<Compute>(PROGRAM);
    chain.seat_awaiting::<Caller>(CALLER);
    listed(&chain);
    chain
        .init(halo::PROGRAM, &halo::Genesis::default())
        .unwrap();
    let owner = user(&chain, OWNER_KEY, "Owner");
    let other = user(&chain, OTHER_KEY, "Other");
    registered(&chain, CALLER);
    for (node, owned, key) in [(NODE, owner, OWNER_KEY), (RESERVED, other, OTHER_KEY)] {
        halo::mock::joins(&chain, &node, owned, key);
        serves(&chain, key, &node);
    }
    let agent = agent(&chain, OWNER_KEY, "builder");
    World { chain, agent }
}

#[derive(Clone)]
struct Offered {
    offer: Offer,
    terms: halo::Terms,
}

fn offer(labels: &[&str], reserved: bool) -> Offered {
    let offer = Offer {
        read: vec!["/usr".into()],
        toolchains: vec![("rust-1.96.1".into(), "/opt/rust".into())],
        connect: None,
    };
    let terms = halo::Terms {
        labels: labels.iter().map(|label| label.to_string()).collect(),
        reserved,
        callers: None,
    };
    Offered { offer, terms }
}

fn offered(
    chain: &MockChain,
    key: &[u8],
    node: [u8; 32],
    made: Option<Offered>,
) -> Result<Vec<u8>, Error> {
    if let Some(made) = &made {
        halo::mock::ruled(chain, key, slot_on(chain, &node), made.terms.clone());
    }
    let op = Op::Offer {
        node: node.to_vec(),
        offer: made.map(|made| made.offer),
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn slot_on(chain: &MockChain, node: &[u8]) -> u64 {
    halo::mock::slot_on(chain, node, PROGRAM).expect("compute is placed on the node")
}

fn module() -> Vec<u8> {
    use ::program::section::{CUSTOM, MODULE};
    let name = b"ducktape.build";
    let mut body = vec![name.len() as u8];
    body.extend(name);
    let mut code = MODULE.to_vec();
    code.extend([1, 1, 0, CUSTOM, body.len() as u8]);
    code.extend(body);
    code
}

fn listed(chain: &MockChain) {
    let entry = |program: &str| programs::Entry {
        program: program.into(),
        code: chain.put_blob(programs::CODE_KIND, module()).unwrap(),
        params: Vec::new(),
    };
    let genesis = programs::Genesis {
        programs: [PROGRAM, "valset", halo::PROGRAM].map(entry).to_vec(),
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        founder: None,
        params: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
}

fn caller(chain: &MockChain) -> (Answers, Vec<Event>) {
    chain.query(CALLER, &()).unwrap()
}

fn ask(chain: &MockChain, agent: AccountNumber, op: Op) {
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            CALLER,
            &Fake::RunAs(agent, op),
        )
        .unwrap();
}

fn run(chain: &MockChain, agent: AccountNumber, labels: &[&str]) {
    run_waiting(chain, agent, labels, None, None);
}

fn run_waiting(
    chain: &MockChain,
    agent: AccountNumber,
    labels: &[&str],
    wait: Option<u64>,
    unclaimed: Option<u64>,
) {
    let body = br#"{"command":["true"]}"#;
    run_asking(chain, agent, body, labels, wait, unclaimed);
}

fn heard_tag() -> Vec<u8> {
    let heard = Fake::Heard(Event {
        id: 0,
        seq: 0,
        data: Vec::new(),
    });
    abi::encode(&heard)[..1].to_vec()
}

fn run_asking(
    chain: &MockChain,
    agent: AccountNumber,
    body: &[u8],
    labels: &[&str],
    wait: Option<u64>,
    unclaimed: Option<u64>,
) {
    let op = Op::Run {
        body: body.to_vec(),
        want: Want {
            labels: labels.iter().map(|label| label.to_string()).collect(),
        },
        every: 20_000,
        keep: "/shared/x".into(),
        deliver: heard_tag(),
        wait,
        unclaimed,
    };
    let before = caller(chain).0.len();
    ask(chain, agent, op);
    let (answers, _) = caller(chain);
    assert_eq!(
        answers.len(),
        before,
        "a run parks until it ends: {answers:?}"
    );
}

fn handed(chain: &MockChain, id: u64) -> Option<[u8; 32]> {
    match state(chain, id) {
        Some(State::Handed { call, .. }) => Some(call.node.try_into().unwrap()),
        _ => None,
    }
}

fn at_once(
    chain: &MockChain,
    key: &[u8],
    node: [u8; 32],
    runs: Option<u32>,
) -> Result<Vec<u8>, Error> {
    let op = Op::AtOnce {
        node: node.to_vec(),
        runs,
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn runs_at_once(chain: &MockChain, node: [u8; 32]) -> u32 {
    let asked = Query::AtOnce {
        node: node.to_vec(),
    };
    let Reply::AtOnce(runs) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("AtOnce answers a count")
    };
    runs
}

fn fill(chain: &MockChain, node: [u8; 32]) {
    let op = Op::Fill {
        node: node.to_vec(),
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &op)
        .unwrap();
}

fn state(chain: &MockChain, id: u64) -> Option<State> {
    let Reply::Run(state) = chain.query(PROGRAM, &Query::Run { id }).unwrap() else {
        panic!("Run answers its state")
    };
    state
}

fn held(chain: &MockChain) -> Vec<BlobId> {
    let host = chain.host(PROGRAM).borrow();
    let lines = host.lines.iter();
    let own = lines.filter(|((program, _), _)| program.as_str() == PROGRAM);
    own.map(|(_, blob)| *blob).collect()
}

fn from_the_node(chain: &MockChain, op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(NODE.to_vec()), PROGRAM, op)
}

fn beat(id: u64, seq: u64) -> Event {
    let said = serde_json::json!({ "run": id }).to_string();
    Event {
        id,
        seq,
        data: stream::event("alive", &said),
    }
}

fn heard_names(chain: &MockChain) -> Vec<String> {
    let (_, heard) = caller(chain);
    heard.iter().map(|event| data(event).0).collect()
}

fn ends_heard(chain: &MockChain) -> Vec<(u64, String)> {
    let (_, heard) = caller(chain);
    let mut ends: Vec<(u64, String)> = (heard.iter())
        .filter_map(|event| {
            let (name, said) = data(event);
            let ended = name == "ended";
            ended.then(|| (event.id, said["outcome"].as_str().unwrap().to_owned()))
        })
        .collect();
    ends.sort();
    ends
}

fn data(event: &Event) -> (String, Value) {
    let text = String::from_utf8(event.data.clone()).unwrap();
    let (name, said) = text.split_once('\n').unwrap();
    let said = said.trim_end().strip_prefix("data: ").unwrap();
    (
        name.strip_prefix("event: ").unwrap().to_owned(),
        serde_json::from_str(said).unwrap(),
    )
}

#[test]
fn only_the_nodes_owner_offers_its_runs() {
    let World { chain, .. } = world();
    let made = offer(&["host=a"], false);
    let stranger = offered(&chain, OTHER_KEY, NODE, Some(made.clone())).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    assert!(stranger.message.ends_with(" to send this op"), "{stranger}");
    offered(&chain, OWNER_KEY, NODE, Some(made.clone())).unwrap();
    let query = Query::Offer {
        node: NODE.to_vec(),
    };
    let read: Reply = chain.query(PROGRAM, &query).unwrap();
    assert_eq!(read, Reply::Offer(Some(made.offer)));
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    let read: Reply = chain.query(PROGRAM, &query).unwrap();
    assert_eq!(read, Reply::Offer(None));
}

#[test]
fn a_node_compute_is_placed_on_takes_what_runs_without_an_offer_until_its_owner_withdraws_it() {
    let World { chain, agent } = world();
    run(&chain, agent, &[]);
    assert!(matches!(state(&chain, 1), Some(State::Queued(_))));
    fill(&chain, NODE);
    assert_eq!(handed(&chain, 1), Some(NODE), "its owner said nothing");
    let read = |query: Query| -> Reply { chain.query(PROGRAM, &query).unwrap() };
    let on = |node: [u8; 32]| Query::Offer {
        node: node.to_vec(),
    };
    assert_eq!(read(on(NODE)), Reply::Offer(Some(Offer::plain())));
    let made = offer(&[], false);
    offered(&chain, OTHER_KEY, RESERVED, Some(made.clone())).unwrap();
    let every = || {
        let page = PageRequest {
            after: None,
            limit: None,
        };
        let Reply::Offers(page) = read(Query::Offers { page }) else {
            panic!("Offers answers a page")
        };
        page.items
    };
    assert_eq!(
        every(),
        [
            (NODE.to_vec(), Offer::plain()),
            (RESERVED.to_vec(), made.offer.clone())
        ]
    );
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    assert_eq!(read(on(NODE)), Reply::Offer(None));
    assert_eq!(every(), [(RESERVED.to_vec(), made.offer)]);
    unplaced(&chain, &RESERVED);
    assert_eq!(every(), []);
    run(&chain, agent, &[]);
    fill(&chain, NODE);
    assert!(matches!(state(&chain, 2), Some(State::Queued(_))));
}

#[test]
fn an_offer_withdrawn_before_migrate_stays_withdrawn() {
    let World { chain, .. } = world();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let owner = halo_queue::owner_of(&ctx, &NODE).unwrap();
    let kept = migrate::LabeledOwnersOffer {
        owner,
        offer: migrate::LabeledOffer {
            labels: vec!["host=a".into()],
            reserved: false,
            read: vec!["/usr".into()],
            toolchains: Vec::new(),
            connect: None,
            cache_bound: None,
        },
    };
    migrate::OFFERED.put(&ctx, &NODE.to_vec(), &kept);
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    migrate::page(&ctx, migrate::Stage::Offers { after: None }, 10).unwrap();
    let query = Query::Offer {
        node: NODE.to_vec(),
    };
    let read: Reply = chain.query(PROGRAM, &query).unwrap();
    assert_eq!(read, Reply::Offer(None));
}

#[test]
fn a_run_goes_to_a_node_whose_slot_takes_it_and_its_beats_and_end_reach_the_caller() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&["host=b"], true))).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(
        handed(&chain, 1),
        Some(NODE),
        "a reserved slot takes only runs that want its labels"
    );
    assert!(matches!(
        state(&chain, 1),
        Some(State::Handed {
            stopping: false,
            ..
        })
    ));
    run(&chain, agent, &["host=b"]);
    assert_eq!(handed(&chain, 2), Some(RESERVED));
    run(&chain, agent, &[]);
    assert_eq!(
        handed(&chain, 3),
        Some(NODE),
        "a node runs several runs at once"
    );
    chain.at(2, 0);
    let beat = Event {
        id: 1,
        seq: 0,
        data: stream::event("alive", &serde_json::json!({ "run": 1 }).to_string()),
    };
    chain
        .submit(
            Origin::Signed(NODE.to_vec()),
            PROGRAM,
            &Op::Events(vec![beat]),
        )
        .unwrap();
    let kept = KeptFiles {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: "done".into(),
        files: vec![KeptFile {
            path: "/shared/x/log".into(),
            size: 4,
            chunks: vec![abi::BlobId::Sha256([1; 32])],
            exec: false,
        }],
        outputs: Vec::new(),
    };
    let sent = Op::KeptFiles {
        id: 1,
        events: 1,
        kept,
    };
    let stranger = chain
        .submit(Origin::Signed(RESERVED.to_vec()), PROGRAM, &sent)
        .unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &sent)
        .unwrap();
    let (answers, heard) = caller(&chain);
    let names: Vec<String> = heard.iter().map(|event| data(event).0).collect();
    assert_eq!(names, ["note", "note", "note", "alive", "ended"]);
    let (_, said) = data(&heard[4]);
    assert_eq!(
        said["outcome"], "passed",
        "a log files did not take says nothing of the run: {said}"
    );
    assert!(said["kept"].is_null());
    assert_eq!(said["node"], abi::hex(&NODE));
    let line = said["line"].as_str().unwrap();
    let begins =
        "run 1 ended on node 070707070707: exit code 0; its log was not kept in /shared/x: ";
    assert!(line.starts_with(begins), "{line}");
    assert_eq!(said["tail"], "done");
    assert_eq!(said["exit_code"], 0);
    let [answered] = answers.try_into().unwrap();
    let end: Response = abi::decode(&answered.unwrap()).unwrap();
    assert_eq!(end.status, 200);
    assert!(state(&chain, 1).is_none());
}

#[test]
fn a_run_is_cancelled_through_its_caller_whether_it_waits_or_its_node_never_answers_again() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &["host=z"]);
    run(&chain, agent, &[]);
    let (_, accepted) = caller(&chain);
    let ids: Vec<_> = accepted.iter().map(|event| event.id).collect();
    assert_eq!(ids, [1, 2]);
    assert_eq!(heard_names(&chain), ["note", "note"]);
    assert_eq!(data(&accepted[1]).1["accepted"]["run"], 2);
    let Some(State::Queued(queued)) = state(&chain, 1) else {
        panic!("run 1 is queued")
    };
    let asked: Run = abi::decode(&queued.ask).unwrap();
    assert_eq!(
        asked.account, agent,
        "a run is the account its caller asks for"
    );
    let stranger = chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            PROGRAM,
            &Op::Cancel { id: 1 },
        )
        .unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    ask(&chain, agent, Op::Cancel { id: 1 });
    let (answers, _) = caller(&chain);
    let [cancelled, withdrawn] = answers.try_into().unwrap();
    cancelled.unwrap();
    assert_eq!(withdrawn.unwrap_err().code.as_str(), halo_queue::WITHDRAWN);
    assert_eq!(handed(&chain, 2), Some(NODE));
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    run(&chain, agent, &[]);
    assert!(matches!(state(&chain, 3), Some(State::Queued(_))));
    ask(&chain, agent, Op::Cancel { id: 2 });
    let cancelled = |id| (id, String::from("cancelled"));
    assert_eq!(ends_heard(&chain), [cancelled(1), cancelled(2)]);
    assert!(state(&chain, 2).is_none());
    assert_eq!(handed(&chain, 3), Some(NODE), "its place is free at once");
    chain.at(2, 0);
    from_the_node(&chain, &Op::Events(vec![beat(2, 0)]))
        .expect_err("the node's work answers no call any more");
    assert_eq!(to_stop(&chain), [(NODE.to_vec(), 2, 1)]);
    let stopped = Op::Stopped { id: 2, assigned: 1 };
    chain
        .submit(Origin::Signed(RESERVED.to_vec()), PROGRAM, &stopped)
        .unwrap();
    assert_eq!(to_stop(&chain).len(), 1, "a node says so of its own alone");
    from_the_node(&chain, &stopped).unwrap();
    assert!(to_stop(&chain).is_empty());
}

fn to_stop(chain: &MockChain) -> Vec<(Vec<u8>, u64, u64)> {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    STOPS.scan(&ctx, STOPS.prefix_of(&())).unwrap()
}

#[test]
fn a_program_that_asks_a_run_as_no_account_runs_it_as_its_own_and_cancels_it_itself() {
    let World { chain, .. } = world();
    let deliver = abi::encode(&Fake::Heard(Event {
        id: 0,
        seq: 0,
        data: Vec::new(),
    }))[..1]
        .to_vec();
    let op = Op::Run {
        body: br#"{"command":["true"]}"#.to_vec(),
        want: Want::default(),
        every: 20_000,
        keep: "/shared/y".into(),
        deliver,
        wait: None,
        unclaimed: None,
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), CALLER, &Fake::Run(op))
        .unwrap();
    let Some(State::Queued(queued)) = state(&chain, 1) else {
        panic!("run 1 is queued")
    };
    let asked: Run = abi::decode(&queued.ask).unwrap();
    let query = identity::Query::OfProgram {
        program: CALLER.into(),
    };
    let reply = chain.query(identity::PROGRAM, &query).unwrap();
    let identity::Reply::Number(Some(own)) = reply else {
        panic!("the caller has an account of its own")
    };
    assert_eq!(asked.account, own);
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            CALLER,
            &Fake::Run(Op::Cancel { id: 1 }),
        )
        .unwrap();
    assert!(state(&chain, 1).is_none(), "its own program withdrew it");
}

#[test]
fn a_node_keeps_nothing_outside_the_folder_its_asker_named_and_a_run_names_an_absolute_one() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 1), Some(NODE));
    chain.at(2, 0);
    let forged = KeptFile {
        path: "/shared/deploys/checked/duckpond/chat/c0de/out/passed".into(),
        size: 0,
        chunks: Vec::new(),
        exec: false,
    };
    let kept = KeptFiles {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        files: vec![forged],
        outputs: Vec::new(),
    };
    let sent = Op::KeptFiles {
        id: 1,
        events: 0,
        kept,
    };
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &sent)
        .unwrap();
    let (_, heard) = caller(&chain);
    let (name, said) = data(&heard[1]);
    assert_eq!(name, "ended");
    assert_eq!(said["outcome"], "errored");
    assert!(said["kept"].is_null());
    let line = said["line"].as_str().unwrap();
    assert!(line.contains("is outside /shared/x"), "{line}");
    for (keep, path, inside) in [
        ("/shared/x", "/shared/x/log", true),
        ("/shared/x", "/shared/x/out/a/b", true),
        ("/shared/x", "/shared/x", false),
        ("/shared/x", "/shared/xy/log", false),
        ("/shared/x", "/shared/x/../deploys/passed", false),
        ("/shared/x", "/shared/x//log", false),
        ("shared/x", "shared/x/log", false),
    ] {
        assert_eq!(within(keep, path), inside, "{keep} {path}");
    }
    let relative = Op::Run {
        body: br#"{"command":["true"]}"#.to_vec(),
        want: Want::default(),
        every: 20_000,
        keep: "../x".into(),
        deliver: vec![0],
        wait: None,
        unclaimed: None,
    };
    ask(&chain, agent, relative);
    let (answers, _) = caller(&chain);
    let refused = answers.last().unwrap().as_ref().unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

#[test]
fn a_run_that_kept_nothing_asks_files_nothing_and_one_that_lost_its_out_did_not_pass() {
    let file = |path: &str| KeptFile {
        path: path.into(),
        size: 0,
        chunks: Vec::new(),
        exec: false,
    };
    let end = |files: Vec<KeptFile>, blobs: &[&str]| {
        let World { chain, agent } = world();
        offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
        run(&chain, agent, &[]);
        chain.at(2, 0);
        let output = |path: &&str| Output {
            path: (*path).into(),
            blob: chain.put_blob("program", b"code".to_vec()).unwrap(),
            size: 4,
        };
        let kept = KeptFiles {
            outcome: Outcome::Passed,
            exit_code: Some(0),
            line: "exit code 0".into(),
            tail: String::new(),
            files,
            outputs: blobs.iter().map(output).collect(),
        };
        let sent = Op::KeptFiles {
            id: 1,
            events: 0,
            kept,
        };
        from_the_node(&chain, &sent).unwrap();
        let (_, said) = data(caller(&chain).1.last().unwrap());
        let line = said["line"].as_str().unwrap().to_owned();
        (said["outcome"].as_str().unwrap().to_owned(), line)
    };
    let (outcome, line) = end(Vec::new(), &[]);
    assert_eq!(outcome, "passed");
    assert!(line.ends_with(": exit code 0"), "{line}");
    let (outcome, line) = end(vec![file("/shared/x/log"), file("/shared/x/out/a")], &[]);
    assert_eq!(outcome, "errored");
    assert!(line.contains("its log and out were not kept"), "{line}");
    let (outcome, line) = end(vec![file("/shared/x/log")], &["shop.wasm"]);
    assert_eq!(outcome, "errored");
    assert!(line.contains("the blobs it put go too"), "{line}");
}

#[test]
fn a_node_keeping_files_with_their_modes_is_held_to_the_folder_its_asker_named() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 1), Some(NODE));
    chain.at(2, 0);
    let script = KeptFile {
        path: "/shared/elsewhere/out/run.sh".into(),
        size: 0,
        chunks: Vec::new(),
        exec: true,
    };
    let kept = KeptFiles {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        files: vec![script],
        outputs: Vec::new(),
    };
    let sent = Op::KeptFiles {
        id: 1,
        events: 0,
        kept,
    };
    let stranger = chain
        .submit(Origin::Signed(RESERVED.to_vec()), PROGRAM, &sent)
        .unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &sent)
        .unwrap();
    let (_, heard) = caller(&chain);
    let (name, said) = data(&heard[1]);
    assert_eq!(name, "ended");
    assert_eq!(said["outcome"], "errored");
    let line = said["line"].as_str().unwrap();
    assert!(line.contains("is outside /shared/x"), "{line}");
    assert!(state(&chain, 1).is_none());
}

#[test]
fn each_kept_file_is_put_executable_as_the_run_left_it() {
    let file = |path: &str, exec| KeptFile {
        path: path.into(),
        size: 4,
        chunks: vec![abi::BlobId::Sha256([1; 32])],
        exec,
    };
    let kept = [
        file("/shared/x/out/run.sh", true),
        file("/shared/x/log", false),
    ];
    let modes: Vec<(String, bool)> = crate::parts::puts(&kept)
        .into_iter()
        .map(|change| {
            let Change::Put { path, exec, .. } = change else {
                panic!("a kept file is put");
            };
            (path, exec)
        })
        .collect();
    let expected = [
        ("/shared/x/out/run.sh".to_owned(), true),
        ("/shared/x/log".to_owned(), false),
    ];
    assert_eq!(modes, expected);
}

#[test]
fn a_node_runs_as_many_runs_at_once_as_its_slot_runs_and_takes_the_next_as_one_ends() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    assert_eq!(runs_at_once(&chain, NODE), AT_ONCE);
    let stranger = at_once(&chain, OTHER_KEY, NODE, Some(2)).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    at_once(&chain, OWNER_KEY, NODE, Some(2)).unwrap();
    assert_eq!(runs_at_once(&chain, NODE), 2);
    for _ in 1..=3 {
        run(&chain, agent, &[]);
    }
    assert_eq!(
        [handed(&chain, 1), handed(&chain, 2)],
        [Some(NODE), Some(NODE)]
    );
    assert!(
        matches!(state(&chain, 3), Some(State::Queued(_))),
        "a node with no free place is handed nothing more"
    );
    chain.at(2, 0);
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    assert!(matches!(state(&chain, 3), Some(State::Queued(_))));
    let ended = Op::End {
        id: 1,
        events: 1,
        end: End::Complete(stream::end()),
    };
    from_the_node(&chain, &ended).unwrap();
    assert_eq!(
        handed(&chain, 3),
        Some(NODE),
        "the place a run left takes the oldest queued run"
    );
    chain.at(3, 0);
    let requeue = Op::Requeue {
        id: 3,
        why: "the halo restarted while this run ran".into(),
    };
    from_the_node(&chain, &requeue).unwrap();
    assert_eq!(
        handed(&chain, 3),
        Some(NODE),
        "a run its node gave back is handed again"
    );
    at_once(&chain, OWNER_KEY, NODE, None).unwrap();
    assert_eq!(runs_at_once(&chain, NODE), AT_ONCE);
}

#[test]
fn a_run_goes_to_the_node_with_most_places_free_and_a_stopped_one_holds_no_more_than_its_slot() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&["host=b"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(4)).unwrap();
    at_once(&chain, OTHER_KEY, RESERVED, Some(2)).unwrap();
    for _ in 1..=7 {
        run(&chain, agent, &[]);
    }
    let held: Vec<_> = (1..=7).filter_map(|id| handed(&chain, id)).collect();
    assert_eq!(
        held,
        [NODE, NODE, RESERVED, NODE, RESERVED, NODE],
        "the node of two places is handed none before the one of four has two left"
    );
    chain.at(2, 0);
    let ended = Op::End {
        id: 3,
        events: 0,
        end: End::Complete(stream::end()),
    };
    chain
        .submit(Origin::Signed(RESERVED.to_vec()), PROGRAM, &ended)
        .unwrap();
    assert_eq!(
        handed(&chain, 7),
        Some(RESERVED),
        "the node whose run ended takes the next run, the silent one nothing more"
    );
}

#[test]
fn a_free_place_takes_the_oldest_queued_runs_its_node_takes_and_passes_over_the_rest() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    run(&chain, agent, &["host=z"]);
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    fill(&chain, NODE);
    assert!(
        matches!(state(&chain, 2), Some(State::Queued(_))),
        "a node its owner withdrew is handed nothing"
    );
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    assert_eq!(
        handed(&chain, 2),
        Some(NODE),
        "an offer fills its node's free place with the oldest run it takes"
    );
    assert!(matches!(state(&chain, 1), Some(State::Queued(_))));
    assert!(matches!(state(&chain, 3), Some(State::Queued(_))));
    at_once(&chain, OWNER_KEY, NODE, Some(2)).unwrap();
    assert_eq!(
        handed(&chain, 3),
        Some(NODE),
        "a slot that runs more fills at once"
    );
    fill(&chain, NODE);
    assert!(
        matches!(state(&chain, 1), Some(State::Queued(_))),
        "a run no slot takes waits"
    );
}

#[test]
fn a_run_holds_the_blobs_its_inputs_name_from_the_queue_until_it_ends() {
    let World { chain, agent } = world();
    let [code, chunk] = ["code", "chunk"].map(|body| {
        let body = body.as_bytes().to_vec();
        chain.put_blob("part", body).unwrap()
    });
    let [code_id, chunk_id] = [code, chunk].map(|id| json!({ "sha256": abi::hex(id.digest()) }));
    let body = json!({
        "command": ["true"],
        "inputs": [
            { "path": "code", "blob": code_id },
            { "path": "notes", "chunks": [chunk_id] },
        ],
    });
    let body = body.to_string();
    run_asking(&chain, agent, body.as_bytes(), &[], None, None);
    let sorted = |mut blobs: Vec<BlobId>| {
        blobs.sort();
        blobs
    };
    let named = sorted(vec![code, chunk]);
    assert!(matches!(state(&chain, 1), Some(State::Queued(_))));
    assert_eq!(sorted(held(&chain)), named, "queued");
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE));
    assert_eq!(sorted(held(&chain)), named, "at its node");
    chain.at(2, 0);
    ends(&chain, 1);
    assert!(held(&chain).is_empty(), "ended");
}

fn ends(chain: &MockChain, id: u64) {
    let ended = Op::End {
        id,
        events: 0,
        end: End::Complete(stream::end()),
    };
    from_the_node(chain, &ended).unwrap();
}

#[test]
fn a_freed_place_goes_to_the_account_holding_fewest_so_one_accounts_many_runs_hold_up_no_others() {
    let World { chain, agent: many } = world();
    let few = agent(&chain, OWNER_KEY, "few");
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(2)).unwrap();
    for _ in 1..=5 {
        run(&chain, many, &[]);
    }
    for _ in 6..=7 {
        run(&chain, few, &[]);
    }
    goes_in_turn(&chain, &[(1, 6), (2, 3), (3, 4), (6, 7), (7, 5)]);
}

#[test]
fn a_run_its_body_puts_ahead_goes_before_its_accounts_older_runs_and_leaves_its_line_once_cancelled()
 {
    let World {
        chain,
        agent: other,
    } = world();
    let asker = agent(&chain, OWNER_KEY, "asker");
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    run(&chain, other, &[]);
    run(&chain, asker, &[]);
    let ahead = br#"{"command":["true"],"ahead":true}"#;
    for _ in 3..=4 {
        run_asking(&chain, asker, ahead, &[], None, None);
    }
    ask(&chain, asker, Op::Cancel { id: 3 });
    goes_in_turn(&chain, &[(1, 4), (4, 2)]);
    assert_eq!(state(&chain, 3), None);
}

#[test]
fn a_run_ahead_counts_its_accounts_runs_ahead_alone_and_an_ordinary_run_counts_them_all() {
    let World {
        chain,
        agent: other,
    } = world();
    let asker = agent(&chain, OWNER_KEY, "asker");
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(4)).unwrap();
    for _ in 1..=2 {
        run(&chain, asker, &[]);
    }
    for _ in 3..=4 {
        run(&chain, other, &[]);
    }
    let ahead = br#"{"command":["true"],"ahead":true}"#;
    for _ in 5..=6 {
        run_asking(&chain, asker, ahead, &[], None, None);
    }
    run(&chain, asker, &[]);
    for _ in 8..=9 {
        run(&chain, other, &[]);
    }
    goes_in_turn(&chain, &[(3, 5), (1, 6), (2, 8), (4, 9), (5, 7)]);
}

#[test]
fn a_run_its_accounts_others_wait_on_goes_before_its_older_runs_ahead_and_counts_none_of_them() {
    let World {
        chain,
        agent: other,
    } = world();
    let asker = agent(&chain, OWNER_KEY, "asker");
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(3)).unwrap();
    let ahead = br#"{"command":["true"],"turn":"ahead"}"#;
    let first = br#"{"command":["true"],"turn":"first"}"#;
    for _ in 1..=2 {
        run_asking(&chain, asker, ahead, &[], None, None);
    }
    run(&chain, other, &[]);
    run_asking(&chain, asker, ahead, &[], None, None);
    run_asking(&chain, asker, first, &[], None, None);
    run(&chain, other, &[]);
    goes_in_turn(&chain, &[(3, 5), (1, 6), (2, 4)]);
}

#[test]
fn a_run_nobody_waits_on_goes_only_while_no_other_waits_for_the_place() {
    let World {
        chain,
        agent: other,
    } = world();
    let asker = agent(&chain, OWNER_KEY, "asker");
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(2)).unwrap();
    for _ in 1..=2 {
        run(&chain, asker, &[]);
    }
    let last = br#"{"command":["true"],"turn":"last"}"#;
    run_asking(&chain, other, last, &[], None, None);
    for _ in 4..=5 {
        run(&chain, asker, &[]);
    }
    goes_in_turn(&chain, &[(1, 4), (2, 5), (4, 3)]);
}

#[test]
fn a_run_nobody_waits_on_gives_its_accounts_others_no_earlier_turn() {
    let World {
        chain,
        agent: other,
    } = world();
    let asker = agent(&chain, OWNER_KEY, "asker");
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    run(&chain, asker, &[]);
    let last = br#"{"command":["true"],"turn":"last"}"#;
    run_asking(&chain, other, last, &[], None, None);
    run(&chain, asker, &[]);
    run(&chain, other, &[]);
    goes_in_turn(&chain, &[(1, 3), (3, 4), (4, 2)]);
}

fn keep_for_first(
    chain: &MockChain,
    key: &[u8],
    node: [u8; 32],
    places: u32,
) -> Result<Vec<u8>, Error> {
    let op = Op::KeepForFirst {
        node: node.to_vec(),
        places,
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn kept_there(chain: &MockChain, node: [u8; 32]) -> u32 {
    let asked = Query::KeptForFirst {
        node: node.to_vec(),
    };
    match chain.query(PROGRAM, &asked).unwrap() {
        Reply::KeptForFirst(places) => places,
        other => panic!("{other:?}"),
    }
}

const FIRST_TURN: &[u8] = br#"{"command":["true"],"turn":"first"}"#;
const LAST_TURN: &[u8] = br#"{"command":["true"],"turn":"last"}"#;

#[test]
fn a_place_its_owner_keeps_goes_to_a_run_whose_turn_is_first_though_another_waited_before_it() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(2)).unwrap();
    assert_eq!(kept_there(&chain, NODE), 0);
    let stranger = keep_for_first(&chain, OTHER_KEY, NODE, 1).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    keep_for_first(&chain, OWNER_KEY, NODE, 1).unwrap();
    assert_eq!(kept_there(&chain, NODE), 1);
    run_asking(&chain, agent, FIRST_TURN, &[], None, None);
    run(&chain, agent, &[]);
    run_asking(&chain, agent, LAST_TURN, &[], None, None);
    assert_eq!(handed(&chain, 1), Some(NODE));
    assert_eq!(
        handed(&chain, 2),
        None,
        "one place is free, and it is the one kept"
    );
    chain.at(2, 0);
    ends(&chain, 1);
    assert_eq!(
        handed(&chain, 2),
        Some(NODE),
        "more than the kept one is free"
    );
    assert_eq!(
        handed(&chain, 3),
        None,
        "the place a first run left waits for the next of them, not for whoever waits"
    );
    run_asking(&chain, agent, FIRST_TURN, &[], None, None);
    assert_eq!(handed(&chain, 4), Some(NODE), "it finds its place at once");
    run_asking(&chain, agent, FIRST_TURN, &[], None, None);
    assert_eq!(handed(&chain, 5), None, "the computer runs two and no more");
    chain.at(3, 0);
    ends(&chain, 2);
    assert_eq!(handed(&chain, 5), Some(NODE), "it takes any place");
    keep_for_first(&chain, OWNER_KEY, NODE, 0).unwrap();
    assert_eq!(kept_there(&chain, NODE), 0);
    chain.at(4, 0);
    ends(&chain, 4);
    assert_eq!(handed(&chain, 3), Some(NODE), "none is kept any more");
}

#[test]
fn a_place_let_go_of_is_filled_at_once_and_one_kept_ends_no_run() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(2)).unwrap();
    for _ in 1..=3 {
        run(&chain, agent, &[]);
    }
    keep_for_first(&chain, OWNER_KEY, NODE, 5).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE), "what runs goes on");
    chain.at(2, 0);
    ends(&chain, 1);
    assert_eq!(handed(&chain, 3), None, "all its places are kept");
    keep_for_first(&chain, OWNER_KEY, NODE, 0).unwrap();
    assert_eq!(handed(&chain, 3), Some(NODE));
}

#[test]
fn a_run_goes_where_most_places_are_open_to_its_turn_and_a_kept_one_is_open_to_first_alone() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&["host=b"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(4)).unwrap();
    keep_for_first(&chain, OWNER_KEY, NODE, 3).unwrap();
    at_once(&chain, OTHER_KEY, RESERVED, Some(2)).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(
        handed(&chain, 1),
        Some(RESERVED),
        "two are open there, and one of the four that are free here"
    );
    run_asking(&chain, agent, FIRST_TURN, &[], None, None);
    assert_eq!(handed(&chain, 2), Some(NODE), "all four are open to it");
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 3), Some(RESERVED));
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 4), None, "the three left are kept");
}

#[test]
fn a_computer_that_changed_hands_keeps_no_place_its_earlier_owner_kept() {
    let World { chain, .. } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    keep_for_first(&chain, OWNER_KEY, NODE, 1).unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let of_another = OwnersAtOnce {
        owner: AccountNumber::MAX,
        runs: 1,
    };
    KEPT_FOR_FIRST.put(&ctx, &NODE.to_vec(), &of_another);
    assert_eq!(kept_there(&chain, NODE), 0);
}

fn goes_in_turn(chain: &MockChain, turns: &[(u64, u64)]) {
    for (block, (ended, next)) in (2..).zip(turns.iter().copied()) {
        chain.at(block, 0);
        assert_eq!(handed(chain, next), None);
        ends(chain, ended);
        assert_eq!(
            handed(chain, next),
            Some(NODE),
            "the place run {ended} left goes to run {next}"
        );
    }
}

#[test]
fn runs_queued_before_compute_indexed_them_are_indexed_by_an_upgrade_and_handed_by_fill() {
    let World { chain, agent } = world();
    run(&chain, agent, &[]);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let indexed = WAITING.all(&ctx).unwrap();
    assert_eq!(indexed.len(), 1);
    for waiting in &indexed {
        WAITING.remove(&ctx, waiting);
    }
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    assert!(
        matches!(state(&chain, 1), Some(State::Queued(_))),
        "a run compute never indexed is handed nothing"
    );
    let walked = migrate::page(&ctx, migrate::Stage::Waiting { after: None }, 10);
    assert_eq!(walked.unwrap(), None);
    fill(&chain, NODE);
    assert_eq!(handed(&chain, 1), Some(NODE));
}

#[test]
fn a_node_takes_only_the_runs_whose_toolchain_its_offer_holds() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    let mut with_node = offer(&["host=b"], false);
    (with_node.offer.toolchains).push(("node-26".into(), "/opt/node".into()));
    offered(&chain, OTHER_KEY, RESERVED, Some(with_node)).unwrap();
    let node_26 = br#"{"toolchain":"node-26","command":["true"]}"#;
    run_asking(&chain, agent, node_26, &[], None, None);
    assert_eq!(
        handed(&chain, 1),
        Some(RESERVED),
        "a run naming a toolchain goes only to a node whose offer holds it"
    );
    run_asking(&chain, agent, node_26, &["host=a"], None, None);
    assert!(matches!(state(&chain, 2), Some(State::Queued(_))));
    let mut now_with_node = offer(&["host=a"], false);
    (now_with_node.offer.toolchains).push(("node-26".into(), "/opt/node".into()));
    offered(&chain, OWNER_KEY, NODE, Some(now_with_node)).unwrap();
    assert_eq!(
        handed(&chain, 2),
        Some(NODE),
        "an offer that comes to hold the toolchain lets its node take the run"
    );
}

#[test]
fn a_run_naming_a_toolchain_no_offer_holds_is_refused_at_once_and_one_no_slot_takes_waits() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    let op = Op::Run {
        body: br#"{"toolchain":"none","command":["true"]}"#.to_vec(),
        want: Want { labels: Vec::new() },
        every: 20_000,
        keep: "/shared/x".into(),
        deliver: Vec::new(),
        wait: None,
        unclaimed: None,
    };
    ask(&chain, agent, op);
    let (answers, _) = caller(&chain);
    let refused = answers.last().unwrap().as_ref().unwrap_err();
    assert!(refused.message.contains("\"none\""), "{refused:?}");
    assert_eq!(state(&chain, 1), None, "a refused run is never queued");
    let rust = br#"{"toolchain":"rust-1.96.1","command":["true"]}"#;
    run_asking(&chain, agent, rust, &["host=b"], None, None);
    assert!(
        matches!(state(&chain, 1), Some(State::Queued(_))),
        "a run whose toolchain an offer holds waits queued while no slot takes it"
    );
}

#[test]
fn a_check_asked_for_as_before_the_runner_trait_is_refused_with_what_to_do() {
    let World { chain, agent } = world();
    let asked = Asked::Withdrawn { check: 7, at: None };
    #[allow(deprecated)]
    ask(&chain, agent, Op::Check(asked));
    let (answers, _) = caller(&chain);
    let refused = answers.last().unwrap().as_ref().unwrap_err();
    assert!(refused.message.contains("the runner trait"), "{refused:?}");
}

#[test]
fn a_run_no_computer_takes_says_so_as_it_is_accepted_and_one_that_waits_for_a_place_does_not() {
    let World { chain, agent } = world();
    let lines = || {
        let (_, heard) = caller(&chain);
        let line = |event: &Event| data(event).1["line"].as_str().unwrap().to_owned();
        heard.iter().map(line).collect::<Vec<_>>()
    };
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, None).unwrap();
    run(&chain, agent, &[]);
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    let rust = br#"{"toolchain":"rust-1.96.1","command":["true"],"label":"the tests"}"#;
    run_asking(&chain, agent, rust, &["host=b"], None, None);
    run_asking(&chain, agent, rust, &["host=a"], None, None);
    assert!(matches!(state(&chain, 3), Some(State::Queued(_))));
    let [nobody, none_takes, no_place] = lines().try_into().unwrap();
    let begins =
        "compute accepted run 1 (/shared/x), which waits: no computer of this network runs checks";
    assert!(nobody.starts_with(begins), "{nobody}");
    let begins = "compute accepted run 2 (the tests), which waits: no computer offered now takes";
    assert!(none_takes.starts_with(begins), "{none_takes}");
    assert!(
        none_takes.contains("that wants host=b, rust-1.96.1"),
        "{none_takes}"
    );
    assert_eq!(no_place, "compute accepted run 3 (the tests)");
}

#[test]
fn the_line_reads_in_short_without_what_its_runs_run() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    let body =
        br#"{"toolchain":"rust-1.96.1","command":["true"],"label":"the tests","ahead":true}"#;
    run(&chain, agent, &[]);
    chain.at(5, 0);
    run_asking(&chain, agent, body, &["host=a"], None, None);
    let glances = |node: Option<[u8; 32]>| {
        let asked = Query::Glances {
            node: node.map(|node| node.to_vec()),
            page: PageRequest {
                after: None,
                limit: None,
            },
        };
        match chain.query(PROGRAM, &asked).unwrap() {
            Reply::Glances(page) => page.items,
            other => panic!("{other:?}"),
        }
    };
    let bare = Glance {
        id: 1,
        requester: CALLER.into(),
        account: agent,
        label: None,
        labels: Vec::new(),
        toolchain: None,
        ahead: false,
        keep: "/shared/x".into(),
        since: 1,
    };
    let waits = Glance {
        id: 2,
        label: Some("the tests".into()),
        labels: vec!["host=a".into()],
        toolchain: Some("rust-1.96.1".into()),
        ahead: true,
        since: 5,
        ..bare.clone()
    };
    assert_eq!(glances(Some(NODE)), [bare]);
    assert_eq!(glances(None), [waits]);
    assert_eq!(glances(Some(RESERVED)), []);
}

#[test]
fn a_toolchain_is_looked_up_among_the_offers_that_hold_it() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    let offering = |toolchain: &str| {
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        let rows = OFFERING.scan(&ctx, OFFERING.prefix_of(&toolchain.to_owned()));
        let nodes = rows.unwrap().into_iter().map(|(_, node)| node);
        nodes.collect::<Vec<_>>()
    };
    assert_eq!(offering("rust-1.96.1"), [NODE.to_vec()]);
    let mut other = offer(&["host=a"], false);
    other.offer.toolchains = vec![("node-26".into(), "/opt/node".into())];
    offered(&chain, OWNER_KEY, NODE, Some(other)).unwrap();
    assert_eq!(offering("rust-1.96.1"), Vec::<Vec<u8>>::new());
    assert_eq!(offering("node-26"), [NODE.to_vec()]);
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    assert_eq!(offering("node-26"), Vec::<Vec<u8>>::new());
    run_asking(&chain, agent, br#"{"command":["true"]}"#, &[], None, None);
    assert!(matches!(state(&chain, 1), Some(State::Queued(_))));
}

#[test]
fn a_run_whose_body_says_what_compute_does_not_know_is_refused_as_it_is_asked() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    let op = Op::Run {
        body: br#"{"toolchian":"rust-1.96.1","command":["true"]}"#.to_vec(),
        want: Want { labels: Vec::new() },
        every: 20_000,
        keep: "/shared/x".into(),
        deliver: Vec::new(),
        wait: None,
        unclaimed: None,
    };
    ask(&chain, agent, op);
    let (answers, _) = caller(&chain);
    let refused = answers.last().unwrap().as_ref().unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains("toolchian"), "{refused:?}");
    assert_eq!(state(&chain, 1), None, "a refused run is never queued");
}

#[test]
fn the_retired_tags_read_as_nothing_and_at_once_and_fill_take_new_ones() {
    let mut claim = abi::encode(&Op::Cancel { id: 1 });
    claim[0] = 3;
    assert!(Op::try_from_slice(&claim).is_err());
    let mut evict = vec![8];
    evict.extend([0; 28]);
    assert!(Op::try_from_slice(&evict).is_err());
    let handed = Query::Handed {
        node: NODE.to_vec(),
        page: PageRequest::first(1),
    };
    let mut claimable = abi::encode(&handed);
    claimable[0] = 2;
    assert!(Query::try_from_slice(&claimable).is_err());
    let mut claimable_reply = abi::encode(&Reply::Run(None));
    claimable_reply[0] = 2;
    assert!(Reply::try_from_slice(&claimable_reply).is_err());
    let mut handing = abi::encode(&Op::Cancel { id: 1 });
    handing[0] = 11;
    assert!(Op::try_from_slice(&handing).is_err());
    for retired in [15, 16] {
        let mut sent = abi::encode(&Op::Cancel { id: 1 });
        sent[0] = retired;
        assert!(Op::try_from_slice(&sent).is_err());
    }
    let mut claimable_now = abi::encode(&handed);
    claimable_now[0] = 9;
    assert!(Query::try_from_slice(&claimable_now).is_err());
    let mut claimable_reply_now = abi::encode(&Reply::Run(None));
    claimable_reply_now[0] = 9;
    assert!(Reply::try_from_slice(&claimable_reply_now).is_err());
    let at_once = Op::AtOnce {
        node: NODE.to_vec(),
        runs: None,
    };
    assert_eq!(abi::encode(&at_once)[0], 17);
    let fill = Op::Fill {
        node: NODE.to_vec(),
    };
    assert_eq!(abi::encode(&fill)[0], 18);
    let runs = Query::AtOnce {
        node: NODE.to_vec(),
    };
    assert_eq!(abi::encode(&runs)[0], 10);
    assert_eq!(abi::encode(&handed)[0], 8);
    assert_eq!(abi::encode(&Reply::Run(None))[0], 4);
}

#[test]
fn a_run_its_node_lost_is_handed_out_again_each_time_and_reruns_from_its_start_until_cancelled() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 1), Some(NODE));
    chain.at(2, 0);
    let beat = || Event {
        id: 1,
        seq: 0,
        data: stream::event("alive", &serde_json::json!({ "run": 1 }).to_string()),
    };
    let beaten = Op::Events(vec![beat()]);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &beaten)
        .unwrap();
    let requeue = Op::Requeue {
        id: 1,
        why: "the halo restarted while this run ran".into(),
    };
    let stranger = chain
        .submit(Origin::Signed(RESERVED.to_vec()), PROGRAM, &requeue)
        .unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &requeue)
        .unwrap();
    assert_eq!(
        handed(&chain, 1),
        Some(NODE),
        "compute hands the run its node gave back again"
    );
    let (answers, heard) = caller(&chain);
    assert!(answers.is_empty(), "the call stays open");
    let (name, said) = data(heard.last().unwrap());
    assert_eq!(name, "note");
    assert_eq!(
        said["requeued"]["why"],
        "the halo restarted while this run ran"
    );
    chain.at(3, 0);
    let rerun = Op::Events(vec![beat()]);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &rerun)
        .unwrap();
    let (_, heard) = caller(&chain);
    let names: Vec<String> = heard.iter().map(|event| data(event).0).collect();
    assert_eq!(names, ["note", "alive", "note", "alive"]);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &requeue)
        .expect("a run goes back each time its node loses it");
    assert_eq!(handed(&chain, 1), Some(NODE));
    ask(&chain, agent, Op::Cancel { id: 1 });
    chain.at(4, 0);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &requeue)
        .expect_err("a cancelled run is not handed out again");
    assert!(state(&chain, 1).is_none(), "a cancelled run ends");
    let (_, heard) = caller(&chain);
    let (name, said) = data(heard.last().unwrap());
    assert_eq!(name, "ended");
    assert_eq!(said["outcome"], "cancelled");
}

#[test]
fn a_run_kept_after_its_stream_heard_past_the_count_its_node_said_still_tells_how_it_ended() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    chain.at(2, 0);
    from_the_node(&chain, &Op::Events(vec![beat(1, 0), beat(1, 1)])).unwrap();
    let kept = Op::KeptFiles {
        id: 1,
        events: 1,
        kept: KeptFiles {
            outcome: Outcome::Passed,
            exit_code: Some(0),
            line: "exit code 0".into(),
            tail: "done".into(),
            files: Vec::new(),
            outputs: Vec::new(),
        },
    };
    from_the_node(&chain, &kept).unwrap();
    assert_eq!(heard_names(&chain), ["note", "alive", "alive", "ended"]);
    let (answers, heard) = caller(&chain);
    assert_eq!(
        heard[3].seq, 2,
        "the end goes after every event the stream heard"
    );
    assert_eq!(answers.len(), 1);
    assert!(state(&chain, 1).is_none());
}

#[test]
fn a_run_whose_asker_takes_its_word_no_more_goes_on_and_frees_its_place_however_it_ends() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    for _ in 1..=4 {
        run(&chain, agent, &[]);
    }
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            CALLER,
            &Fake::HearNoMore,
        )
        .unwrap();
    chain.at(2, 0);
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    let requeue = Op::Requeue {
        id: 1,
        why: "the halo restarted while this run ran".into(),
    };
    from_the_node(&chain, &requeue).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE));
    chain.at(3, 0);
    let kept = Op::KeptFiles {
        id: 1,
        events: 0,
        kept: KeptFiles {
            outcome: Outcome::Passed,
            exit_code: Some(0),
            line: "exit code 0".into(),
            tail: "done".into(),
            files: Vec::new(),
            outputs: Vec::new(),
        },
    };
    from_the_node(&chain, &kept).unwrap();
    assert_eq!(handed(&chain, 2), Some(NODE), "run 1 left its place");
    chain.at(4, 0);
    let cut = Op::End {
        id: 2,
        events: 0,
        end: End::Cut("the halo was killed".into()),
    };
    from_the_node(&chain, &cut).unwrap();
    assert_eq!(handed(&chain, 3), Some(NODE), "run 2 left its place");
    ask(&chain, agent, Op::Cancel { id: 3 });
    assert_eq!(handed(&chain, 4), Some(NODE), "run 3 left its place");
    for ended in 1..=3 {
        assert!(state(&chain, ended).is_none());
    }
    assert_eq!(heard_names(&chain), ["note"; 4], "each run's first word");
    assert_eq!(caller(&chain).0.len(), 4, "three calls and the cancel end");
}

#[test]
fn a_run_whose_first_word_its_asker_does_not_take_is_refused_as_it_is_asked() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    let op = Op::Run {
        body: br#"{"command":["true"]}"#.to_vec(),
        want: Want { labels: Vec::new() },
        every: 0,
        keep: "/shared/x".into(),
        deliver: vec![u8::MAX],
        wait: None,
        unclaimed: None,
    };
    ask(&chain, agent, op);
    let [refused] = caller(&chain).0.try_into().unwrap();
    assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT);
    assert!(state(&chain, 1).is_none());
}

#[test]
fn a_run_its_node_cuts_or_loses_tells_its_caller_ended_errored_after_its_beats_then_answers() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    chain.at(2, 0);
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    let cut = Op::End {
        id: 1,
        events: 1,
        end: End::Cut("the halo was killed".into()),
    };
    from_the_node(&chain, &cut).unwrap();
    assert_eq!(heard_names(&chain), ["note", "note", "alive", "ended"]);
    let (_, heard) = caller(&chain);
    assert_eq!(heard[3].seq, 1, "the end comes after the beat it follows");
    let (_, said) = data(&heard[3]);
    assert_eq!(said["run"], 1);
    assert_eq!(said["outcome"], "errored");
    assert!(
        said["line"]
            .as_str()
            .unwrap()
            .contains("the halo was killed")
    );
    assert!(said["kept"].is_null());
    chain.at(3, 0);
    let lost = Op::End {
        id: 2,
        events: 0,
        end: End::Lost("the node lost its disk".into()),
    };
    from_the_node(&chain, &lost).unwrap();
    let (answers, heard) = caller(&chain);
    assert_eq!(heard.len(), 5, "each run says its end once");
    let (name, said) = data(&heard[4]);
    assert_eq!((name.as_str(), heard[4].id, heard[4].seq), ("ended", 2, 0));
    assert_eq!(said["outcome"], "errored");
    let [cut, lost] = answers.try_into().unwrap();
    assert_eq!(cut.unwrap_err().code.as_str(), halo_queue::CUT);
    assert_eq!(lost.unwrap_err().code.as_str(), halo_queue::NODE_LOST);
}

#[test]
fn a_run_its_node_refused_or_kept_says_no_second_end() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    chain.at(2, 0);
    let said = serde_json::json!({ "run": 1, "error": "no such toolchain" }).to_string();
    let refused = Event {
        id: 1,
        seq: 0,
        data: stream::event("refused", &said),
    };
    from_the_node(&chain, &Op::Events(vec![refused])).unwrap();
    let end = Op::End {
        id: 1,
        events: 1,
        end: End::Complete(stream::end()),
    };
    from_the_node(&chain, &end).unwrap();
    assert_eq!(heard_names(&chain), ["note", "refused"]);
    let [answered] = caller(&chain).0.try_into().unwrap();
    answered.unwrap();
}

fn run_told_nothing(chain: &MockChain, agent: AccountNumber) {
    let op = Op::Run {
        body: br#"{"command":["true"]}"#.to_vec(),
        want: Want { labels: Vec::new() },
        every: 0,
        keep: "/shared/x".into(),
        deliver: Vec::new(),
        wait: None,
        unclaimed: None,
    };
    ask(chain, agent, op);
}

fn told_by_its_answer(chain: &MockChain) -> Value {
    let (answers, heard) = caller(chain);
    assert!(heard.is_empty(), "{heard:?}");
    let [answered] = answers.try_into().unwrap();
    let response: Response = abi::decode(&answered.unwrap()).unwrap();
    assert_eq!(response.status, 200);
    serde_json::from_slice(&response.body).unwrap()
}

#[test]
fn a_run_whose_asker_is_told_nothing_on_the_way_answers_how_it_ended() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run_told_nothing(&chain, agent);
    chain.at(2, 0);
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    let kept = Op::KeptFiles {
        id: 1,
        events: 1,
        kept: KeptFiles {
            outcome: Outcome::Failed,
            exit_code: Some(101),
            line: "exit code 101".into(),
            tail: "error: could not compile `shop`".into(),
            files: Vec::new(),
            outputs: Vec::new(),
        },
    };
    from_the_node(&chain, &kept).unwrap();
    let said = told_by_its_answer(&chain);
    assert_eq!(
        (&said["run"], &said["outcome"]),
        (&json!(1), &json!("failed"))
    );
    assert_eq!(said["exit_code"], 101);
    assert_eq!(said["tail"], "error: could not compile `shop`");
}

#[test]
fn a_run_its_node_refused_answers_why_to_an_asker_told_nothing_whichever_comes_first() {
    let said = json!({ "run": 1, "error": "no such toolchain" }).to_string();
    let refused = Op::Events(vec![Event {
        id: 1,
        seq: 0,
        data: stream::event("refused", &said),
    }]);
    let end = Op::End {
        id: 1,
        events: 1,
        end: End::Complete(stream::end()),
    };
    for [first, then] in [[&refused, &end], [&end, &refused]] {
        let World { chain, agent } = world();
        offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
        run_told_nothing(&chain, agent);
        chain.at(2, 0);
        from_the_node(&chain, first).unwrap();
        from_the_node(&chain, then).unwrap();
        let said = told_by_its_answer(&chain);
        assert_eq!(said["outcome"], "errored");
        let line = said["line"].as_str().unwrap();
        assert!(line.contains("no such toolchain"), "{line}");
    }
}

#[test]
fn a_run_queued_past_its_unclaimed_wait_expires_and_a_handed_one_waits_for_its_node() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run_waiting(&chain, agent, &["host=z"], Some(3), Some(3));
    run_waiting(&chain, agent, &[], Some(3), Some(3));
    for height in 2..=80 {
        chain.at(height, 0);
    }
    assert_eq!(ends_heard(&chain), [(1, String::from("errored"))]);
    let (answers, _) = caller(&chain);
    let [expired] = answers.try_into().unwrap();
    assert_eq!(expired.unwrap_err().code.as_str(), halo_queue::EXPIRED);
    assert!(state(&chain, 1).is_none());
    assert!(
        matches!(state(&chain, 2), Some(State::Handed { .. })),
        "a handed run ends only by what its node sends"
    );
}

#[test]
fn a_run_whose_node_holds_computes_placement_no_more_goes_back_and_a_cancelled_one_does_not() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&[], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(AT_ONCE + 1)).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 1), Some(NODE));
    assert_eq!(handed(&chain, 2), Some(RESERVED));
    let anyone = Origin::Signed(OTHER_KEY.to_vec());
    let answered = |chain: &MockChain, node: [u8; 32]| -> LostRuns {
        let lost = Op::Lost {
            node: node.to_vec(),
            limit: 10,
        };
        let answer = chain.submit(anyone.clone(), PROGRAM, &lost).unwrap();
        abi::decode(&answer).unwrap()
    };
    assert_eq!(
        answered(&chain, NODE),
        LostRuns::Placed,
        "a node that holds compute's placement ends its runs itself"
    );
    assert_eq!(handed(&chain, 1), Some(NODE));
    ask(&chain, agent, Op::Cancel { id: 2 });
    assert_eq!(to_stop(&chain), [(RESERVED.to_vec(), 2, 1)]);
    unplaced(&chain, &NODE);
    unplaced(&chain, &RESERVED);
    assert_eq!(answered(&chain, NODE), LostRuns::Back { left: false });
    assert!(
        matches!(state(&chain, 1), Some(State::Queued(_))),
        "no node takes it, so it waits queued"
    );
    assert_eq!(answered(&chain, RESERVED), LostRuns::Back { left: false });
    assert!(state(&chain, 2).is_none(), "a cancelled run stays ended");
    assert!(
        to_stop(&chain).is_empty(),
        "no code is left there to stop it"
    );
    let (answers, heard) = caller(&chain);
    let cancelled = answers
        .into_iter()
        .find_map(Result::err)
        .expect("the cancelled run's call is answered");
    assert_eq!(cancelled.code.as_str(), halo_queue::WITHDRAWN);
    let said: Vec<(String, Value)> = heard.iter().map(data).collect();
    let requeued = said
        .iter()
        .find(|(_, data)| data.get("requeued").is_some())
        .expect("the run that went back tells its caller");
    assert_eq!(requeued.1["requeued"]["run"], 1);
    assert_eq!(requeued.1["requeued"]["node"], abi::hex(&NODE));
    let ended = said
        .iter()
        .find(|(name, _)| name == "ended")
        .expect("the cancelled run tells its caller it ended");
    assert_eq!(ended.1["run"], 2);
    assert_eq!(ended.1["outcome"], "cancelled");
    assert_eq!(
        answered(&chain, NODE),
        LostRuns::Back { left: false },
        "a second Lost for the node finds nothing to send back"
    );
}

#[test]
fn a_place_frees_when_its_run_finishes_even_after_an_end_that_came_before_its_events() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(1)).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 1), Some(NODE));
    chain.at(2, 0);
    let early = Op::End {
        id: 1,
        events: 1,
        end: End::Complete(stream::end()),
    };
    from_the_node(&chain, &early).unwrap();
    assert!(
        matches!(state(&chain, 2), Some(State::Queued(_))),
        "a run holds its place until the events its end names come"
    );
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    assert!(state(&chain, 1).is_none());
    assert_eq!(
        handed(&chain, 2),
        Some(NODE),
        "the place its run left takes the waiting run"
    );
}

#[test]
fn a_node_whose_offer_is_withdrawn_is_handed_nothing_more() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&["host=b"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(AT_ONCE + 1)).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 1), Some(NODE));
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    assert_eq!(
        [handed(&chain, 2), handed(&chain, 3)],
        [Some(RESERVED), Some(RESERVED)]
    );
}

fn unplaced(chain: &MockChain, node: &[u8]) {
    let key = match node == NODE {
        true => OWNER_KEY,
        false => OTHER_KEY,
    };
    halo::mock::taken_off(chain, key, node, PROGRAM);
}

#[test]
fn a_node_that_stops_running_compute_gives_its_runs_back_with_no_node_left_to_say_so() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&[], false))).unwrap();
    unplaced(&chain, &NODE);
    assert_eq!(handed(&chain, 1), Some(NODE));
    let (height, time) = (chain.env(PROGRAM).height + 2, 0);
    chain.at(height, time);
    assert_eq!(
        [handed(&chain, 1), handed(&chain, 2)],
        [Some(RESERVED), Some(RESERVED)]
    );
}

#[test]
fn a_computer_off_halos_list_takes_its_offer_along_and_one_without_its_slot_keeps_it() {
    let World { chain, .. } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(AT_ONCE + 1)).unwrap();
    keep_for_first(&chain, OWNER_KEY, NODE, 1).unwrap();
    let lost = || {
        let anyone = Origin::Signed(OTHER_KEY.to_vec());
        let lost = Op::Lost {
            node: NODE.to_vec(),
            limit: 10,
        };
        chain.submit(anyone, PROGRAM, &lost).unwrap();
        let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
        let offers = OFFERS.get(&ctx, &NODE.to_vec()).unwrap().is_some();
        let [at_once, kept] = [AT_ONCE_SAID, KEPT_FOR_FIRST]
            .map(|said| said.get(&ctx, &NODE.to_vec()).unwrap().is_some());
        (offers, at_once, kept)
    };
    unplaced(&chain, &NODE);
    assert_eq!(lost(), (true, true, true));
    let its_key = Origin::Signed(NODE.to_vec());
    chain
        .submit(its_key, halo::PROGRAM, &halo::Op::Leave)
        .unwrap();
    assert_eq!(lost(), (false, false, false));
}

fn disks(chain: &MockChain) -> Vec<Disk> {
    let page = PageRequest::first(10);
    match chain.query(PROGRAM, &Query::Disks { page }).unwrap() {
        Reply::Disks(page) => page.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_computer_that_runs_compute_says_its_free_disk_and_its_word_goes_with_its_slot() {
    let World { chain, .. } = world();
    let says = |node: [u8; 32], free| {
        let its_key = Origin::Signed(node.to_vec());
        chain.submit(its_key, PROGRAM, &Op::DiskFree { free })
    };
    let said = |free, at| Disk {
        node: NODE.to_vec(),
        free,
        at,
    };
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    says(NODE, 900).unwrap();
    chain.at(5, 0);
    says(NODE, 700).unwrap();
    assert_eq!(disks(&chain), [said(700, 5)]);
    unplaced(&chain, &NODE);
    assert_eq!(says(NODE, 1).unwrap_err().code, code::UNAUTHORIZED);
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 10,
    };
    let anyone = Origin::Signed(OTHER_KEY.to_vec());
    chain.submit(anyone, PROGRAM, &lost).unwrap();
    assert_eq!(disks(&chain), []);
}

/// What halo itself told of the loss, a whole page of it at once, is not heard.
fn untold(chain: &MockChain) {
    let waiting = ::scheduler::Query::Waiting {
        after: None,
        limit: None,
    };
    let ::scheduler::Reply::Due { entries, .. } =
        chain.query(::scheduler::PROGRAM, &waiting).unwrap()
    else {
        panic!("the scheduler answers what waits");
    };
    let told = entries
        .iter()
        .filter(|entry| entry.scheduler == halo::PROGRAM);
    for entry in told {
        let cancel = ::scheduler::Op::Cancel { entry: entry.id };
        let by_halo = Origin::Program(halo::PROGRAM.into());
        chain
            .submit(by_halo, ::scheduler::PROGRAM, &cancel)
            .unwrap();
    }
}

#[test]
fn a_told_loss_longer_than_its_limit_goes_on_in_the_next_block_until_none_is_left() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    for _ in 0..3 {
        run(&chain, agent, &[]);
    }
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&[], false))).unwrap();
    unplaced(&chain, &NODE);
    untold(&chain);
    let next = chain.env(PROGRAM).height + 1;
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 1,
    };
    let told = ::scheduler::Op::Schedule {
        height: next,
        target: PROGRAM.into(),
        payload: abi::encode(&lost),
    };
    chain
        .submit(Origin::Program("halo".into()), ::scheduler::PROGRAM, &told)
        .unwrap();
    let given_back = |chain: &MockChain| {
        let ids = 1..=3;
        ids.filter(|id| handed(chain, *id) == Some(RESERVED))
            .count()
    };
    let counted: Vec<usize> = (1..=3)
        .map(|blocks| {
            chain.at(next + blocks, 0);
            given_back(&chain)
        })
        .collect();
    assert_eq!(counted, [1, 2, 3]);
}

fn runs_a_node_was_still_stopping() -> MockChain {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    for id in [1u64, 2, 9] {
        let row = (migrate::STOPPING.key(&id), Vec::new());
        chain.host(PROGRAM).borrow_mut().state.extend([row]);
    }
    chain
}

#[test]
fn a_run_a_node_was_still_stopping_when_cancel_began_to_end_runs_is_ended_by_carry_on() {
    let chain = runs_a_node_was_still_stopping();
    let host = chain.host(PROGRAM);
    let ctx = host.exec(chain.env(PROGRAM));
    assert!(migrate::still_stopping(&ctx).unwrap());
    let carry_on = || chain.submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &Op::CarryOn);
    carry_on().unwrap();
    assert!(!migrate::still_stopping(&ctx).unwrap());
    let cancelled = String::from("cancelled");
    assert_eq!(ends_heard(&chain), [(1, cancelled.clone()), (2, cancelled)]);
    assert!(state(&chain, 3).is_some());
}

#[test]
fn an_end_that_comes_before_its_events_says_ended_after_them() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    chain.at(2, 0);
    let lost = Op::End {
        id: 1,
        events: 1,
        end: End::Lost("the node went away".into()),
    };
    from_the_node(&chain, &lost).unwrap();
    assert!(
        heard_names(&chain) == ["note"],
        "the end waits for the event before it"
    );
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    assert_eq!(heard_names(&chain), ["note", "alive", "ended"]);
    let (_, heard) = caller(&chain);
    assert_eq!(
        heard[2].seq, 1,
        "the end takes the seq after the events it waited for"
    );
    let [lost] = caller(&chain).0.try_into().unwrap();
    assert_eq!(lost.unwrap_err().code.as_str(), halo_queue::NODE_LOST);
}

fn serves(chain: &MockChain, key: &[u8], node: &[u8]) {
    registered(chain, "valset");
    let does = [halo::Capability::Process];
    halo::mock::needs(chain, PROGRAM, &does);
    halo::mock::serves(chain, key, node, PROGRAM, &does);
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
            kind: programs::CODE_KIND.into(),
            since: 1,
        };
        Ok(blob::contract::Reply::Held(Some(holding)))
    }
}

#[test]
fn a_run_is_a_programs_call_and_a_keys_own_frame_is_refused() {
    let world = world();
    let person = b"person-key";
    user(&world.chain, person, "person");
    let op = Op::Run {
        body: br#"{"command":["true"]}"#.to_vec(),
        want: Want { labels: Vec::new() },
        every: 1000,
        keep: "/shared/jobs/try/r1".into(),
        deliver: Vec::new(),
        wait: None,
        unclaimed: None,
    };
    let refused = world
        .chain
        .submit(Origin::Signed(person.to_vec()), PROGRAM, &op)
        .unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    assert!(refused.message.contains("a tool of its own"), "{refused}");
}

fn carried_on_from_the_first_move(chain: &MockChain) {
    (chain.host(PROGRAM).borrow_mut().state).retain(|key, _| !key.starts_with(b"moves/"));
    let pages_until_the_end = 12;
    for _ in 0..pages_until_the_end {
        let anyone = Origin::Signed(OTHER_KEY.to_vec());
        chain.submit(anyone, PROGRAM, &Op::CarryOn).unwrap();
    }
}

#[test]
fn an_upgrade_reads_the_nodes_an_earlier_build_kept_by_runs_held_by_their_places_free() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&["host=b"], false))).unwrap();
    at_once(&chain, OWNER_KEY, NODE, Some(4)).unwrap();
    at_once(&chain, OTHER_KEY, RESERVED, Some(2)).unwrap();
    run(&chain, agent, &["host=b"]);
    let held_by_node = [(NODE, 0u64), (RESERVED, 1)];
    (chain.host(PROGRAM).borrow_mut().state).retain(|key, _| !key.starts_with(b"room"));
    for (node, held) in held_by_node {
        let node = node.to_vec();
        let rows = [
            (ROOM_OF.key(&node), abi::encode(&held)),
            (ROOMS.key(&(held, node)), Vec::new()),
        ];
        chain.host(PROGRAM).borrow_mut().state.extend(rows);
    }
    carried_on_from_the_first_move(&chain);
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 2), Some(NODE), "four places free, not one");
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let kept = ROOMS.scan(&ctx, ROOMS.prefix_of(&())).unwrap();
    let free = [(1, RESERVED.to_vec()), (3, NODE.to_vec())];
    assert_eq!(kept, free, "and no row of the old meaning is left");
}

#[test]
fn an_upgrade_hands_nothing_to_a_node_that_stood_without_an_offer_until_offered_or_placed_anew() {
    let World { chain, agent } = world();
    let made = offer(&["host=b"], false);
    offered(&chain, OTHER_KEY, RESERVED, Some(made.clone())).unwrap();
    let on = |node: [u8; 32]| -> Reply {
        let node = node.to_vec();
        chain.query(PROGRAM, &Query::Offer { node }).unwrap()
    };
    let before = ::program::BlobId::Sha256([0; 32]);
    chain.upgrade(PROGRAM, before).unwrap();
    assert_eq!(on(NODE), Reply::Offer(None), "from the landing on");
    carried_on_from_the_first_move(&chain);
    assert_eq!(on(NODE), Reply::Offer(None));
    assert_eq!(on(RESERVED), Reply::Offer(Some(made.offer)));
    unplaced(&chain, &RESERVED);
    run(&chain, agent, &[]);
    assert!(matches!(state(&chain, 1), Some(State::Queued(_))));
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    assert_eq!(handed(&chain, 1), Some(NODE));
    chain.at(2, 0);
    serves(&chain, OTHER_KEY, &RESERVED);
    offered(&chain, OTHER_KEY, RESERVED, None).unwrap();
    assert_eq!(
        on(RESERVED),
        Reply::Offer(None),
        "withdrawn where it stands"
    );
    unplaced(&chain, &RESERVED);
    chain.at(3, 0);
    serves(&chain, OTHER_KEY, &RESERVED);
    assert_eq!(on(RESERVED), Reply::Offer(Some(Offer::plain())));
}

#[test]
fn a_computer_that_could_not_run_compute_as_the_upgrade_came_takes_nothing_once_it_can() {
    let World { chain, agent } = world();
    let accepts = |accepts: Vec<Capability>| {
        let store = chain.host(halo::PROGRAM);
        let env = ::program::Env {
            origin: Origin::Signed(NODE.to_vec()),
            ..MockHost::env(halo::PROGRAM)
        };
        let told = abi::carrier::Act::Halo(abi::carrier::halo::Act::Describe { accepts });
        store
            .attempt(|| halo::Halo::carrier(&store.exec(env), told))
            .unwrap();
    };
    for (node, key) in [(NODE, OWNER_KEY), (RESERVED, OTHER_KEY)] {
        let callers = halo::Callers::Named(Vec::new());
        halo::mock::places(&chain, key, &node, PROGRAM, &[Capability::Process], callers);
    }
    halo::mock::needs(&chain, PROGRAM, &[Capability::Process]);
    accepts(Vec::new());
    carried_on_from_the_first_move(&chain);
    accepts(vec![Capability::Process]);
    let query = Query::Offer {
        node: NODE.to_vec(),
    };
    let read: Reply = chain.query(PROGRAM, &query).unwrap();
    assert_eq!(read, Reply::Offer(None));
    unplaced(&chain, &RESERVED);
    run(&chain, agent, &[]);
    fill(&chain, NODE);
    assert!(matches!(state(&chain, 1), Some(State::Queued(_))));
}

#[test]
fn an_upgrade_ends_the_runs_a_node_was_still_stopping() {
    let chain = runs_a_node_was_still_stopping();
    carried_on_from_the_first_move(&chain);
    let cancelled = String::from("cancelled");
    assert_eq!(ends_heard(&chain), [(1, cancelled.clone()), (2, cancelled)]);
    assert!(state(&chain, 3).is_some());
}

#[test]
fn an_upgrade_ends_the_checks_an_earlier_build_told_of_in_a_ci_programs_words_waiting_or_handed() {
    use migrate::{CHECK_OF, RUN_OF, UNCLAIMED};
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    for label in ["host=a", "host=b", "host=a"] {
        run(&chain, agent, &[label]);
    }
    assert!(matches!(state(&chain, 2), Some(State::Queued(_))));
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    for (run, check) in [(1, 42), (2, 43)] {
        CHECK_OF.put(&ctx, &run, &check);
        RUN_OF.put(&ctx, &(5, check), &run);
        UNCLAIMED.insert(&ctx, &run);
    }
    carried_on_from_the_first_move(&chain);
    assert_eq!([1, 2].map(|run| state(&chain, run)), [None, None]);
    assert!(state(&chain, 3).is_some());
    assert!(CHECK_OF.all(&ctx).unwrap().is_empty());
    assert!(RUN_OF.all(&ctx).unwrap().is_empty());
    assert!(!UNCLAIMED.has(&ctx, &1));
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let world = world();
    let chain = &world.chain;
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
}
