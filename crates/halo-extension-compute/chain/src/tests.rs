//! The compute extension on a MockChain: an offer by the node's owner alone, a run an agent's caller
//! queues until a node whose offer covers it claims it, its beats and kept end
//! reaching the caller (files absent here, so the end says nothing was kept), and a cancel.
use ::program::{
    Awaiting, Ctx, Error, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, code,
};
use borsh::{BorshDeserialize, BorshSerialize};
use serde_json::Value;
use store::Item;

use ::identity;

use crate::*;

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
}

type Answers = Vec<Result<Vec<u8>, Error>>;

const ANSWERS: Item<Answers> = Item::new("answers");
const HEARD: Item<Vec<Event>> = Item::new("heard");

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

fn world() -> World {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<HoldsEveryBlobAsCode>("blobs");
    chain.seat::<programs::Programs>(programs::PROGRAM);
    chain.seat_awaiting::<Compute>(PROGRAM);
    chain.seat_awaiting::<Caller>(CALLER);
    let owner = user(&chain, OWNER_KEY, "Owner");
    let other = user(&chain, OTHER_KEY, "Other");
    listed(&chain, &[TRUSTED]);
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: CALLER.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    for (node, owned, key) in [(NODE, owner, OWNER_KEY), (RESERVED, other, OTHER_KEY)] {
        let register = halo::Op::Register { owner: owned };
        chain
            .submit(Origin::Signed(node.to_vec()), halo::PROGRAM, &register)
            .unwrap();
        let claim = halo::Op::Claim {
            node: node.to_vec(),
        };
        chain
            .submit(Origin::Signed(key.to_vec()), halo::PROGRAM, &claim)
            .unwrap();
        placed_by_the_vote(&chain, &node);
    }
    let agent = agent(&chain, OWNER_KEY, "builder");
    World { chain, agent }
}

const TRUSTED: &str = "trusted";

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
        cache_bound: None,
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
        ruled(chain, &node, made.terms.clone());
    }
    let op = Op::Offer {
        node: node.to_vec(),
        offer: made.map(|made| made.offer),
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn ruled(chain: &MockChain, node: &[u8], terms: halo::Terms) {
    let asked = halo::Query::Placements {
        node: node.to_vec(),
        after: None,
        limit: None,
    };
    let halo::Reply::Placements { placements, .. } = chain.query(halo::PROGRAM, &asked).unwrap()
    else {
        panic!("Placements answers a page")
    };
    let slot = placements
        .iter()
        .find(|placement| placement.program == PROGRAM)
        .expect("compute is placed on the node");
    let rule = halo::Op::Terms {
        id: slot.id,
        terms: Some(terms),
    };
    let by_the_vote = Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, &rule).unwrap();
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

fn listed(chain: &MockChain, trusted: &[&str]) {
    let config = Config {
        trusted: trusted.iter().map(|label| label.to_string()).collect(),
    };
    let entry = |program: &str, params: Vec<u8>| programs::Entry {
        program: program.into(),
        code: chain.put_blob(programs::CODE_KIND, module()).unwrap(),
        params,
    };
    let genesis = programs::Genesis {
        programs: vec![
            entry(PROGRAM, abi::encode(&config)),
            entry("valset", Vec::new()),
        ],
        views: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        namespaces: Vec::new(),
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
    let deliver = abi::encode(&Fake::Heard(Event {
        id: 0,
        seq: 0,
        data: Vec::new(),
    }))[..1]
        .to_vec();
    let op = Op::Run {
        body: br#"{"command":["true"]}"#.to_vec(),
        want: Want {
            labels: labels.iter().map(|label| label.to_string()).collect(),
        },
        every: 20_000,
        keep: "/shared/x".into(),
        deliver,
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

fn claimable(chain: &MockChain, node: [u8; 32]) -> Vec<u64> {
    let query = Query::Claimable {
        node: node.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Claimable(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Claimable answers a page")
    };
    page.items.iter().map(|queued| queued.id).collect()
}

fn claim(chain: &MockChain, node: [u8; 32], id: u64) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(node.to_vec()), PROGRAM, &Op::Claim { id })
}

fn state(chain: &MockChain, id: u64) -> Option<State> {
    let Reply::Run(state) = chain.query(PROGRAM, &Query::Run { id }).unwrap() else {
        panic!("Run answers its state")
    };
    state
}

fn from_the_node(chain: &MockChain, op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(NODE.to_vec()), PROGRAM, op)
}

fn beat(id: u64, seq: u64) -> Event {
    let said = serde_json::json!({ "run": id }).to_string();
    Event {
        id,
        seq,
        data: event("alive", &said),
    }
}

fn heard_names(chain: &MockChain) -> Vec<String> {
    let (_, heard) = caller(chain);
    heard.iter().map(|event| data(event).0).collect()
}

fn ends_heard(chain: &MockChain) -> Vec<(u64, String)> {
    let (_, heard) = caller(chain);
    let mut ends: Vec<(u64, String)> = (heard.iter())
        .map(|event| {
            let (name, said) = data(event);
            assert_eq!(name, "ended", "each closed run says ended: {said}");
            (event.id, said["outcome"].as_str().unwrap().to_owned())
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
    let migrate = Op::Migrate {
        rows: Migrating::Offers { after: None },
        limit: 10,
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &migrate)
        .unwrap();
    let query = Query::Offer {
        node: NODE.to_vec(),
    };
    let read: Reply = chain.query(PROGRAM, &query).unwrap();
    assert_eq!(read, Reply::Offer(None));
}

#[test]
fn a_run_waits_until_a_covering_node_claims_it_whatever_it_holds_and_its_beats_and_end_reach_the_caller()
 {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&["host=b"], true))).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(claimable(&chain, NODE), [1]);
    let reserved = claimable(&chain, RESERVED);
    assert!(
        reserved.is_empty(),
        "a reserved slot takes runs that want its labels"
    );
    let uncovered = claim(&chain, RESERVED, 1).unwrap_err();
    assert_eq!(uncovered.code, code::WRONG_STATE);
    claim(&chain, NODE, 1).unwrap();
    let claimed = state(&chain, 1);
    assert!(matches!(
        claimed,
        Some(State::Assigned {
            stopping: false,
            ..
        })
    ));
    run(&chain, agent, &["host=b"]);
    assert!(claimable(&chain, NODE).is_empty());
    assert_eq!(claimable(&chain, RESERVED), [2]);
    run(&chain, agent, &[]);
    claim(&chain, NODE, 3).expect("no count holds a second claim back");
    chain.at(2, 0);
    let beat = Event {
        id: 1,
        seq: 0,
        data: event("alive", &serde_json::json!({ "run": 1 }).to_string()),
    };
    chain
        .submit(
            Origin::Signed(NODE.to_vec()),
            PROGRAM,
            &Op::Events(vec![beat]),
        )
        .unwrap();
    let kept = Kept {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: "done".into(),
        changes: vec![Chunks {
            path: "/shared/x/log".into(),
            size: 4,
            chunks: vec![abi::BlobId::Sha256([1; 32])],
        }],
        outputs: Vec::new(),
    };
    let sent = Op::Kept {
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
    assert_eq!(names, ["alive", "ended"]);
    let (_, said) = data(&heard[1]);
    assert_eq!(
        said["outcome"], "errored",
        "files is absent, so nothing was kept: {said}"
    );
    assert!(said["kept"].is_null());
    assert_eq!(said["tail"], "done");
    assert_eq!(said["exit_code"], 0);
    let [answered] = answers.try_into().unwrap();
    let end: Response = abi::decode(&answered.unwrap()).unwrap();
    assert_eq!(end.status, 200);
    assert!(state(&chain, 1).is_none());
}

#[test]
fn a_run_is_cancelled_through_its_caller_withdrawn_while_queued_and_stopping_once_claimed() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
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
    let [withdrawn, cancelled] = answers.try_into().unwrap();
    assert_eq!(withdrawn.unwrap_err().code.as_str(), halo_queue::WITHDRAWN);
    cancelled.unwrap();
    claim(&chain, NODE, 2).unwrap();
    ask(&chain, agent, Op::Cancel { id: 2 });
    let stopping = state(&chain, 2);
    assert!(matches!(
        stopping,
        Some(State::Assigned { stopping: true, .. })
    ));
}

#[test]
fn compute_trusts_a_run_that_names_a_trusted_label_its_slot_carries_and_no_other() {
    let run = |labels: &[&str]| Run {
        account: 21,
        body: Vec::new(),
        want: Want {
            labels: labels.iter().map(|label| label.to_string()).collect(),
        },
        every: 1000,
        keep: "/shared/x".into(),
    };
    let trusted = vec![TRUSTED.to_owned()];
    let carrying = offer(&["host=a", TRUSTED], false).terms;
    let untrusted = offer(&["host=b"], false).terms;
    assert!(trusts(&trusted, &carrying, &run(&[TRUSTED])));
    assert!(trusts(&trusted, &carrying, &run(&["host=a", TRUSTED])));
    assert!(!trusts(&trusted, &carrying, &run(&["host=a"])));
    assert!(!trusts(&trusted, &untrusted, &run(&[TRUSTED])));
    assert!(!trusts(&[], &carrying, &run(&[TRUSTED])));
}

#[test]
fn a_program_that_asks_a_run_as_no_account_runs_it_as_its_own_and_cancels_it_itself() {
    let World { chain, .. } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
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
    let query = identity_contract::Query::OfProgram {
        program: CALLER.into(),
    };
    let reply = chain.query(identity::PROGRAM, &query).unwrap();
    let identity_contract::Reply::Number(Some(own)) = reply else {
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
    claim(&chain, NODE, 1).unwrap();
    chain.at(2, 0);
    let forged = Chunks {
        path: "/shared/deploys/checked/duckpond/chat/c0de/out/passed".into(),
        size: 0,
        chunks: Vec::new(),
    };
    let kept = Kept {
        outcome: Outcome::Passed,
        exit_code: Some(0),
        line: "exit code 0".into(),
        tail: String::new(),
        changes: vec![forged],
        outputs: Vec::new(),
    };
    let sent = Op::Kept {
        id: 1,
        events: 0,
        kept,
    };
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &sent)
        .unwrap();
    let (_, heard) = caller(&chain);
    let (name, said) = data(&heard[0]);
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
fn compute_keeps_for_a_trusted_run_only_where_the_folders_list_names_compute() {
    let policy = |write| ownership::Policy {
        id: 1,
        name: "checked".into(),
        owner: ownership::Party::Account(17),
        retired: false,
        switched_to: None,
        write,
    };
    let compute = ownership::Party::Program("compute".into());
    let listed = policy(ownership::Writers::Listed(vec![compute]));
    let others = policy(ownership::Writers::Listed(vec![ownership::Party::Account(
        23,
    )]));
    assert!(crate::kept_by_compute(true, &listed, "compute"));
    assert!(!crate::kept_by_compute(false, &listed, "compute"));
    assert!(!crate::kept_by_compute(true, &others, "compute"));
    assert!(!crate::kept_by_compute(
        true,
        &policy(ownership::Writers::Anyone),
        "compute"
    ));
}

#[test]
fn an_evicted_run_tells_its_caller_goes_back_to_the_queue_and_is_evicted_once_at_most() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    claim(&chain, NODE, 1).unwrap();
    chain.at(2, 0);
    let evict = Op::Evict {
        id: 1,
        events: 0,
        peak: 7 << 30,
        tail: "linking".into(),
    };
    let stranger = chain
        .submit(Origin::Signed(RESERVED.to_vec()), PROGRAM, &evict)
        .unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &evict)
        .unwrap();
    assert!(matches!(state(&chain, 1), Some(State::Queued(_))));
    let (answers, heard) = caller(&chain);
    assert!(answers.is_empty(), "the call stays open");
    let (name, said) = data(heard.last().unwrap());
    assert_eq!(name, "note");
    assert!(said["line"].as_str().unwrap().contains("evicted"));
    assert_eq!(said["evicted"]["peak"], 7u64 << 30);
    assert_eq!(said["evicted"]["tail"], "linking");
    claim(&chain, NODE, 1).unwrap();
    chain.at(3, 0);
    let again = chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &evict)
        .unwrap_err();
    assert_eq!(again.code, code::WRONG_STATE);
}

#[test]
fn a_run_its_node_lost_goes_back_to_the_queue_each_time_reruns_from_its_start_and_ends_cut_once_cancelled()
 {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    claim(&chain, NODE, 1).unwrap();
    chain.at(2, 0);
    let beat = || Event {
        id: 1,
        seq: 0,
        data: event("alive", &serde_json::json!({ "run": 1 }).to_string()),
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
    assert!(matches!(state(&chain, 1), Some(State::Queued(_))));
    let (answers, heard) = caller(&chain);
    assert!(answers.is_empty(), "the call stays open");
    let (name, said) = data(heard.last().unwrap());
    assert_eq!(name, "note");
    assert_eq!(
        said["requeued"]["why"],
        "the halo restarted while this run ran"
    );
    claim(&chain, NODE, 1).unwrap();
    chain.at(3, 0);
    let rerun = Op::Events(vec![beat()]);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &rerun)
        .unwrap();
    let (_, heard) = caller(&chain);
    let names: Vec<String> = heard.iter().map(|event| data(event).0).collect();
    assert_eq!(names, ["alive", "note", "alive"]);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &requeue)
        .expect("a run goes back each time its node loses it");
    claim(&chain, NODE, 1).unwrap();
    ask(&chain, agent, Op::Cancel { id: 1 });
    chain.at(4, 0);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &requeue)
        .unwrap();
    assert!(
        state(&chain, 1).is_none(),
        "a cancelled run its node lost ends"
    );
    let (_, heard) = caller(&chain);
    let (name, said) = data(heard.last().unwrap());
    assert_eq!(name, "ended");
    assert_eq!(said["outcome"], "cancelled");
}

#[test]
fn a_run_its_node_cuts_or_loses_tells_its_caller_ended_errored_after_its_beats_then_answers() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    claim(&chain, NODE, 1).unwrap();
    claim(&chain, NODE, 2).unwrap();
    chain.at(2, 0);
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    let cut = Op::End {
        id: 1,
        events: 1,
        end: End::Cut("the halo was killed".into()),
    };
    from_the_node(&chain, &cut).unwrap();
    assert_eq!(heard_names(&chain), ["alive", "ended"]);
    let (_, heard) = caller(&chain);
    assert_eq!(heard[1].seq, 1, "the end comes after the beat it follows");
    let (_, said) = data(&heard[1]);
    assert_eq!(said["run"], 1);
    assert_eq!(said["outcome"], "errored");
    assert!(
        said["line"]
            .as_str()
            .unwrap()
            .contains("the halo was killed")
    );
    assert!(said["kept"].is_null());
    let lost = Op::End {
        id: 2,
        events: 0,
        end: End::Lost("the node lost its disk".into()),
    };
    from_the_node(&chain, &lost).unwrap();
    let (answers, heard) = caller(&chain);
    assert_eq!(heard.len(), 3, "each run says its end once");
    let (name, said) = data(&heard[2]);
    assert_eq!((name.as_str(), heard[2].id, heard[2].seq), ("ended", 2, 0));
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
    claim(&chain, NODE, 1).unwrap();
    chain.at(2, 0);
    let said = serde_json::json!({ "run": 1, "error": "no such toolchain" }).to_string();
    let refused = Event {
        id: 1,
        seq: 0,
        data: event("refused", &said),
    };
    from_the_node(&chain, &Op::Events(vec![refused])).unwrap();
    let end = Op::End {
        id: 1,
        events: 1,
        end: End::Complete(stream_end()),
    };
    from_the_node(&chain, &end).unwrap();
    assert_eq!(heard_names(&chain), ["refused"]);
    let [answered] = caller(&chain).0.try_into().unwrap();
    answered.unwrap();
}

#[test]
fn a_run_that_expires_claimed_or_unclaimed_tells_its_caller_ended_errored() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run_waiting(&chain, agent, &[], Some(3), Some(3));
    run_waiting(&chain, agent, &[], Some(3), None);
    claim(&chain, NODE, 2).unwrap();
    for height in 2..=8 {
        chain.at(height, 0);
    }
    let errored = String::from("errored");
    assert_eq!(ends_heard(&chain), [(1, errored.clone()), (2, errored)]);
    let (answers, _) = caller(&chain);
    assert_eq!(answers.len(), 2);
    for answer in answers {
        assert_eq!(answer.unwrap_err().code.as_str(), halo_queue::EXPIRED);
    }
    assert!(state(&chain, 1).is_none());
    assert!(state(&chain, 2).is_none());
}

#[test]
fn a_cancelled_run_tells_its_caller_ended_cancelled_however_it_closes() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    for _ in 1..=4 {
        run_waiting(&chain, agent, &[], Some(3), None);
    }
    for id in 2..=4 {
        claim(&chain, NODE, id).unwrap();
    }
    for id in 1..=4 {
        ask(&chain, agent, Op::Cancel { id });
    }
    chain.at(2, 0);
    let cut = Op::End {
        id: 2,
        events: 0,
        end: End::Cut("its command stopped".into()),
    };
    from_the_node(&chain, &cut).unwrap();
    let evict = Op::Evict {
        id: 4,
        events: 0,
        peak: 1 << 30,
        tail: String::new(),
    };
    from_the_node(&chain, &evict).unwrap();
    for height in 3..=8 {
        chain.at(height, 0);
    }
    let cancelled = String::from("cancelled");
    let ends: Vec<(u64, String)> = (1..=4).map(|id| (id, cancelled.clone())).collect();
    assert_eq!(ends_heard(&chain), ends);
    for id in 1..=4 {
        assert!(state(&chain, id).is_none(), "run {id} closed");
    }
}

#[test]
fn an_end_that_comes_before_its_events_says_ended_after_them() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    claim(&chain, NODE, 1).unwrap();
    chain.at(2, 0);
    let lost = Op::End {
        id: 1,
        events: 1,
        end: End::Lost("the node went away".into()),
    };
    from_the_node(&chain, &lost).unwrap();
    assert!(
        heard_names(&chain).is_empty(),
        "the end waits for the event before it"
    );
    from_the_node(&chain, &Op::Events(vec![beat(1, 0)])).unwrap();
    assert_eq!(heard_names(&chain), ["alive", "ended"]);
    let (_, heard) = caller(&chain);
    assert_eq!(
        heard[1].seq, 1,
        "the end takes the seq after the events it waited for"
    );
    let [lost] = caller(&chain).0.try_into().unwrap();
    assert_eq!(lost.unwrap_err().code.as_str(), halo_queue::NODE_LOST);
}

fn placed_by_the_vote(chain: &MockChain, node: &[u8]) {
    let by_the_vote = Origin::Program("valset".into());
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: "valset".into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let approved = halo::Op::Code {
        program: PROGRAM.into(),
        code: Some(halo::Code {
            code: abi::BlobId::Sha256([9; 32]),
            len: 0,
            grants: Vec::new(),
        }),
    };
    chain
        .submit(by_the_vote.clone(), halo::PROGRAM, &approved)
        .unwrap();
    let place = halo::Op::PlaceOn {
        node: node.to_vec(),
        program: PROGRAM.into(),
        folder: None,
    };
    chain.submit(by_the_vote, halo::PROGRAM, &place).unwrap();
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
