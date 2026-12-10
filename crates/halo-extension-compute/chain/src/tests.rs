//! The compute extension on a MockChain: an offer by the node's owner alone, each run an agent's
//! caller asks handed to the next covering node in turn, its beats and kept end reaching the caller
//! (files absent here, so the end says nothing was kept), and a cancel.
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
        let attach = halo::Op::Attach {
            node: node.to_vec(),
            attached: true,
        };
        chain
            .submit(Origin::Signed(key.to_vec()), halo::PROGRAM, &attach)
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
    let body = br#"{"command":["true"]}"#;
    run_asking(chain, agent, body, labels, wait, unclaimed);
}

fn run_asking(
    chain: &MockChain,
    agent: AccountNumber,
    body: &[u8],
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
        body: body.to_vec(),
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

fn handed(chain: &MockChain, id: u64) -> Option<[u8; 32]> {
    match state(chain, id) {
        Some(State::Handed { call, .. }) => Some(call.node.try_into().unwrap()),
        _ => None,
    }
}

fn hand_out(chain: &MockChain) -> Option<Vec<u8>> {
    let op = Op::HandOut {
        page: PageRequest::first(10),
    };
    let next = chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &op)
        .unwrap();
    abi::decode(&next).unwrap()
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

fn writes_of(chain: &MockChain) -> Reply {
    let query = Query::Writes {
        node: NODE.to_vec(),
    };
    chain.query(PROGRAM, &query).unwrap()
}

fn wrote(chain: &MockChain, key: &[u8], write: &[&str]) -> Result<Vec<u8>, Error> {
    let op = Op::Writes {
        node: NODE.to_vec(),
        write: write.iter().map(|path| path.to_string()).collect(),
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

#[test]
fn only_the_nodes_owner_names_the_folders_its_runs_write_and_withdrawing_the_offer_clears_them() {
    let World { chain, .. } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    let stranger = wrote(&chain, OTHER_KEY, &["/tmp/shared"]).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let relative = wrote(&chain, OWNER_KEY, &["tmp"]).unwrap_err();
    assert_eq!(relative.code, code::INVALID_INPUT);
    assert_eq!(writes_of(&chain), Reply::Writes(Vec::new()));
    wrote(&chain, OWNER_KEY, &["/tmp/shared"]).unwrap();
    assert_eq!(writes_of(&chain), Reply::Writes(vec!["/tmp/shared".into()]));
    wrote(&chain, OWNER_KEY, &[]).unwrap();
    assert_eq!(writes_of(&chain), Reply::Writes(Vec::new()));
    wrote(&chain, OWNER_KEY, &["/tmp/shared"]).unwrap();
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    assert_eq!(writes_of(&chain), Reply::Writes(Vec::new()));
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
fn a_run_goes_at_once_to_a_node_whose_slot_takes_it_whatever_it_holds_and_its_beats_and_end_reach_the_caller()
 {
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
        "no count holds a second run back"
    );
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
    let modeless = Op::Kept {
        id: 1,
        events: 1,
        kept: Kept {
            outcome: Outcome::Passed,
            exit_code: Some(0),
            line: "exit code 0".into(),
            tail: "done".into(),
            changes: Vec::new(),
            outputs: Vec::new(),
        },
    };
    let refused = chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &modeless)
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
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
    run(&chain, agent, &["host=z"]);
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
    assert_eq!(handed(&chain, 2), Some(NODE));
    ask(&chain, agent, Op::Cancel { id: 2 });
    let stopping = state(&chain, 2);
    assert!(matches!(
        stopping,
        Some(State::Handed { stopping: true, .. })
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
    let (name, said) = data(&heard[0]);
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
    let modes: Vec<(String, bool)> = puts(&kept)
        .into_iter()
        .map(|change| {
            let files::Change::Put { path, exec, .. } = change else {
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
fn compute_hands_each_run_to_the_next_node_in_turn_whose_slot_takes_it() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    offered(&chain, OTHER_KEY, RESERVED, Some(offer(&["host=b"], false))).unwrap();
    for _ in 1..=4 {
        run(&chain, agent, &[]);
    }
    let turns: Vec<Option<[u8; 32]>> = (1..=4).map(|id| handed(&chain, id)).collect();
    assert_eq!(
        turns,
        [Some(NODE), Some(RESERVED), Some(NODE), Some(RESERVED)]
    );
    chain.at(2, 0);
    let requeue = Op::Requeue {
        id: 4,
        why: "the halo restarted while this run ran".into(),
    };
    chain
        .submit(Origin::Signed(RESERVED.to_vec()), PROGRAM, &requeue)
        .unwrap();
    assert_eq!(
        handed(&chain, 4),
        Some(NODE),
        "a lost run goes to the next node in turn"
    );
    run(&chain, agent, &["host=b"]);
    assert_eq!(
        handed(&chain, 5),
        Some(RESERVED),
        "the one node that takes a run takes it out of turn"
    );
    run(&chain, agent, &[]);
    assert_eq!(
        handed(&chain, 6),
        Some(NODE),
        "the turn goes on after the node the last run went to"
    );
    run(&chain, agent, &["host=c"]);
    assert!(matches!(state(&chain, 7), Some(State::Queued(_))));
    assert_eq!(hand_out(&chain), None);
    assert!(matches!(state(&chain, 7), Some(State::Queued(_))));
    ruled(&chain, &RESERVED, offer(&["host=b", "host=c"], false).terms);
    assert_eq!(hand_out(&chain), None);
    assert_eq!(handed(&chain, 7), Some(RESERVED));
    run(&chain, agent, &["host=d"]);
    assert!(matches!(state(&chain, 8), Some(State::Queued(_))));
    offered(
        &chain,
        OWNER_KEY,
        NODE,
        Some(offer(&["host=a", "host=d"], false)),
    )
    .unwrap();
    assert_eq!(
        handed(&chain, 8),
        Some(NODE),
        "an offer hands out what its node takes"
    );
    run(&chain, agent, &["host=e"]);
    ruled(&chain, &NODE, offer(&["host=e"], false).terms);
    assert_eq!(hand_out(&chain), None);
    assert_eq!(
        handed(&chain, 9),
        Some(NODE),
        "a hand-out after a terms change hands a run to the node that now takes it"
    );
    offered(&chain, OWNER_KEY, NODE, None).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    assert_eq!(
        [handed(&chain, 10), handed(&chain, 11)],
        [Some(RESERVED), Some(RESERVED)],
        "a node whose offer was withdrawn is out of the turn"
    );
}

#[test]
fn the_turn_passes_over_a_node_whose_offer_holds_no_toolchain_the_run_names() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&["host=a"], false))).unwrap();
    let mut with_node = offer(&["host=b"], false);
    (with_node.offer.toolchains).push(("node-26".into(), "/opt/node".into()));
    offered(&chain, OTHER_KEY, RESERVED, Some(with_node)).unwrap();
    let node_26 = br#"{"toolchain":"node-26","command":["true"]}"#;
    let rust = br#"{"toolchain":"rust-1.96.1","command":["true"]}"#;
    run_asking(&chain, agent, node_26, &[], None, None);
    run_asking(&chain, agent, node_26, &[], None, None);
    assert_eq!(
        [handed(&chain, 1), handed(&chain, 2)],
        [Some(RESERVED), Some(RESERVED)],
        "a run naming a toolchain goes only to a node whose offer holds it"
    );
    run_asking(&chain, agent, rust, &[], None, None);
    run(&chain, agent, &[]);
    assert_eq!(
        [handed(&chain, 3), handed(&chain, 4)],
        [Some(NODE), Some(RESERVED)],
        "a run naming a toolchain both hold, or none, takes its turn"
    );
    run_asking(&chain, agent, node_26, &["host=a"], None, None);
    assert!(matches!(state(&chain, 5), Some(State::Queued(_))));
    assert_eq!(hand_out(&chain), None);
    assert!(matches!(state(&chain, 5), Some(State::Queued(_))));
    let mut now_with_node = offer(&["host=a"], false);
    (now_with_node.offer.toolchains).push(("node-26".into(), "/opt/node".into()));
    offered(&chain, OWNER_KEY, NODE, Some(now_with_node)).unwrap();
    assert_eq!(
        handed(&chain, 5),
        Some(NODE),
        "an offer that comes to hold the toolchain hands the run out"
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
fn the_retired_claim_evict_and_claimable_tags_read_as_nothing() {
    let mut claim = abi::encode(&Op::Cancel { id: 1 });
    claim[0] = 3;
    assert!(Op::try_from_slice(&claim).is_err());
    let mut evict = vec![8];
    evict.extend([0; 28]);
    assert!(Op::try_from_slice(&evict).is_err());
    let pending = Query::Pending {
        node: NODE.to_vec(),
        page: PageRequest::first(1),
    };
    let mut claimable = abi::encode(&pending);
    claimable[0] = 2;
    assert!(Query::try_from_slice(&claimable).is_err());
    let mut claimable_reply = abi::encode(&Reply::Run(None));
    claimable_reply[0] = 2;
    assert!(Reply::try_from_slice(&claimable_reply).is_err());
    let handing = Op::HandOut {
        page: PageRequest::first(1),
    };
    assert_eq!(abi::encode(&handing)[0], 11);
    assert_eq!(abi::encode(&pending)[0], 3);
    assert_eq!(abi::encode(&Reply::Run(None))[0], 4);
}

#[test]
fn a_run_its_node_lost_is_handed_out_again_each_time_reruns_from_its_start_and_ends_cut_once_cancelled()
 {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 1), Some(NODE));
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
    assert_eq!(
        handed(&chain, 1),
        Some(NODE),
        "the one node in turn takes it again"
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
    assert_eq!(names, ["alive", "note", "alive"]);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &requeue)
        .expect("a run goes back each time its node loses it");
    assert_eq!(handed(&chain, 1), Some(NODE));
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
    assert_eq!(heard_names(&chain), ["alive", "alive", "ended"]);
    let (answers, heard) = caller(&chain);
    assert_eq!(
        heard[2].seq, 2,
        "the end goes after every event the stream heard"
    );
    assert_eq!(answers.len(), 1);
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
fn a_run_whose_node_holds_computes_placement_no_more_goes_back_and_one_being_cancelled_ends() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run(&chain, agent, &[]);
    run(&chain, agent, &[]);
    assert_eq!(handed(&chain, 1), Some(NODE));
    assert_eq!(handed(&chain, 2), Some(NODE));
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 10,
    };
    let anyone = Origin::Signed(OTHER_KEY.to_vec());
    let answered = |chain: &MockChain| -> LostRuns {
        let answer = chain.submit(anyone.clone(), PROGRAM, &lost).unwrap();
        abi::decode(&answer).unwrap()
    };
    assert_eq!(
        answered(&chain),
        LostRuns::Placed,
        "a node that holds compute's placement ends its runs itself"
    );
    assert_eq!(handed(&chain, 1), Some(NODE));
    ask(&chain, agent, Op::Cancel { id: 2 });
    unplaced(&chain, &NODE);
    assert_eq!(answered(&chain), LostRuns::Back { left: false });
    assert!(
        matches!(state(&chain, 1), Some(State::Queued(_))),
        "no node in turn takes it, so it waits queued"
    );
    assert!(state(&chain, 2).is_none(), "a run being cancelled ends");
    let (answers, heard) = caller(&chain);
    let cancelled = answers
        .into_iter()
        .find_map(Result::err)
        .expect("the cancelled run's call is answered");
    assert_eq!(cancelled.code.as_str(), halo_queue::WITHDRAWN);
    let said: Vec<(String, Value)> = heard.iter().map(data).collect();
    let requeued = said
        .iter()
        .find(|(name, _)| name == "note")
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
        answered(&chain),
        LostRuns::Back { left: false },
        "a second Lost for the node finds nothing to send back"
    );
}

#[test]
fn lost_sends_back_a_page_at_a_time_and_says_while_runs_are_left() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    for _ in 0..3 {
        run(&chain, agent, &[]);
    }
    unplaced(&chain, &NODE);
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 2,
    };
    let anyone = Origin::Signed(OTHER_KEY.to_vec());
    let answered = |chain: &MockChain| -> LostRuns {
        let answer = chain.submit(anyone.clone(), PROGRAM, &lost).unwrap();
        abi::decode(&answer).unwrap()
    };
    assert_eq!(answered(&chain), LostRuns::Back { left: true });
    assert_eq!(answered(&chain), LostRuns::Back { left: false });
    for id in 1..=3 {
        assert!(matches!(state(&chain, id), Some(State::Queued(_))));
    }
}

fn unplaced(chain: &MockChain, node: &[u8]) {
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
    let unplace = halo::Op::Unplace { id: slot.id };
    let by_the_vote = Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, &unplace).unwrap();
}

#[test]
fn a_cancelled_run_tells_its_caller_ended_cancelled_however_it_closes() {
    let World { chain, agent } = world();
    offered(&chain, OWNER_KEY, NODE, Some(offer(&[], false))).unwrap();
    run_waiting(&chain, agent, &["host=z"], Some(3), None);
    for _ in 2..=4 {
        run_waiting(&chain, agent, &[], Some(3), None);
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
    let restarted = Op::Requeue {
        id: 3,
        why: "the halo restarted while this run ran".into(),
    };
    from_the_node(&chain, &restarted).unwrap();
    unplaced(&chain, &NODE);
    let lost = Op::Lost {
        node: NODE.to_vec(),
        limit: 10,
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &lost)
        .unwrap();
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
    let granted = halo::Op::Grants {
        program: PROGRAM.into(),
        grants: Some(halo::Grants {
            grants: Vec::new(),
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
