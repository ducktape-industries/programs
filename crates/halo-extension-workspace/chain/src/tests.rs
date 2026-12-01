//! The workspace extension on a MockChain: an agent the node's owner allows there, whoever manages it,
//! parks a call until the node's placement answers it; any other caller, and an allow not from the
//! node's owner, is refused.
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, code,
};
use borsh::{BorshDeserialize, BorshSerialize};
use store::Item;

use ::identity;

use crate::*;

const NODE: [u8; 32] = [7; 32];
const OWNER_KEY: &[u8] = b"owner-key";
const OTHER_KEY: &[u8] = b"other-key";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Fake {
    CallAs(AccountNumber, Op),
}

type Answers = Vec<Result<Vec<u8>, Error>>;

const ANSWERS: Item<Answers> = Item::new("answers");

struct Harness;

impl Program for Harness {
    const NAME: &'static str = HARNESS;
    type Op = Fake;
    type Query = ();
    type Reply = Answers;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Answers, Error> {
        Ok(ANSWERS.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Harness {
    async fn execute(ctx: Ctx, fake: Fake) -> Result<(), Error> {
        let Fake::CallAs(agent, op) = fake;
        let answer = ctx.call_raw_as(agent, PROGRAM, abi::encode(&op)).await;
        let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
        answers.push(answer);
        ANSWERS.put(&ctx, &answers);
        Ok(())
    }
}

struct Blobs;

impl Program for Blobs {
    const NAME: &'static str = "blobs";
    type Op = ();
    type Query = blob::contract::Query;
    type Reply = blob::contract::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: blob::contract::Query) -> Result<blob::contract::Reply, Error> {
        let blob::contract::Query::Held { .. } = query else {
            panic!("halo asks blobs only Held, not {query:?}");
        };
        Ok(blob::contract::Reply::Held(Some(blob::contract::Holding {
            bundle: 1,
            len: 0,
            kind: "program".into(),
            since: 0,
        })))
    }
}

struct World {
    chain: MockChain,
    owner: AccountNumber,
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

fn world() -> World {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<Blobs>("blobs");
    chain.seat_awaiting::<Workspace>(PROGRAM);
    chain.seat_awaiting::<Harness>(HARNESS);
    let owner = user(&chain, OWNER_KEY, "Owner");
    user(&chain, OTHER_KEY, "Other");
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: HARNESS.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: "valset".into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let register = halo::Op::Register { owner };
    chain
        .submit(Origin::Signed(NODE.to_vec()), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim {
        node: NODE.to_vec(),
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &claim)
        .unwrap();
    let by_the_vote = Origin::Program("valset".into());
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
        node: NODE.to_vec(),
        program: PROGRAM.into(),
        folder: None,
    };
    chain.submit(by_the_vote, halo::PROGRAM, &place).unwrap();
    World { chain, owner }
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
            calls: HARNESS.into(),
            config: format!("/{name}.md"),
        }),
    };
    chain.submit(manager, identity::PROGRAM, &script).unwrap();
    agent
}

fn allow(chain: &MockChain, key: &[u8], agents: Vec<AccountNumber>) -> Result<Vec<u8>, Error> {
    let allow = Op::Allow {
        node: NODE.to_vec(),
        agents,
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &allow)
}

fn read() -> Op {
    let tool = Tool::Read {
        path: "notes.md".into(),
        offset: None,
        limit: None,
        pages: None,
    };
    Op::Call {
        node: NODE.to_vec(),
        call: Call { tool, every: None },
        delivery: Delivery::Whole,
        wait: None,
    }
}

fn call_as(chain: &MockChain, agent: AccountNumber) -> Result<Vec<u8>, Error> {
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            HARNESS,
            &Fake::CallAs(agent, read()),
        )
        .unwrap();
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    answers.last().cloned().unwrap()
}

fn pending(chain: &MockChain) -> Vec<Row> {
    let query = Query::Pending {
        node: NODE.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Pending(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Pending answers a page")
    };
    page.items
}

fn allowed(chain: &MockChain) -> Vec<AccountNumber> {
    let query = Query::Allowed {
        node: NODE.to_vec(),
    };
    let Reply::Allowed(agents) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Allowed answers its agents")
    };
    agents
}

#[test]
fn an_allowed_agent_of_the_nodes_owner_parks_a_call_until_its_placement_answers() {
    let World { chain, .. } = world();
    let scout = agent(&chain, OWNER_KEY, "scout");
    allow(&chain, OWNER_KEY, vec![scout]).unwrap();
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            HARNESS,
            &Fake::CallAs(scout, read()),
        )
        .unwrap();
    let [row] = pending(&chain).try_into().unwrap();
    assert_eq!(row.requester, HARNESS);
    let asked: Call = abi::decode(&row.ask).unwrap();
    let Op::Call { call, .. } = read() else {
        unreachable!()
    };
    assert_eq!(asked, call);
    let answers: Answers = chain.query(HARNESS, &()).unwrap();
    assert!(answers.is_empty());
    let done = Response {
        status: 200,
        headers: vec![("content-type".into(), "text/plain".into())],
        body: b"notes".to_vec(),
    };
    let answer = Op::Answer {
        id: row.id,
        answer: Answer::Output(abi::encode(&done)),
    };
    chain.at(2, 0);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &answer)
        .unwrap();
    let [answered]: [_; 1] = chain
        .query::<_, Answers>(HARNESS, &())
        .unwrap()
        .try_into()
        .unwrap();
    assert_eq!(abi::decode::<Response>(&answered.unwrap()).unwrap(), done);
    assert!(pending(&chain).is_empty());
}

#[test]
fn a_call_from_an_agent_not_allowed_or_not_through_harness_is_refused() {
    let World { chain, .. } = world();
    let scout = agent(&chain, OWNER_KEY, "scout");
    let unlisted = call_as(&chain, scout).unwrap_err();
    assert_eq!(unlisted.code, code::UNAUTHORIZED);
    allow(&chain, OWNER_KEY, vec![scout]).unwrap();
    let direct = chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &read())
        .unwrap_err();
    assert_eq!(direct.code, code::UNAUTHORIZED);
    assert!(pending(&chain).is_empty());
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            HARNESS,
            &Fake::CallAs(scout, read()),
        )
        .unwrap();
    assert_eq!(pending(&chain).len(), 1);
}

#[test]
fn only_the_nodes_owner_says_who_calls_there() {
    let World { chain, owner } = world();
    let scout = agent(&chain, OWNER_KEY, "scout");
    let stranger = allow(&chain, OTHER_KEY, vec![scout]).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    assert!(allowed(&chain).is_empty());
    allow(&chain, OWNER_KEY, vec![scout, scout, owner]).unwrap();
    let mut both = vec![scout, owner];
    both.sort_unstable();
    assert_eq!(allowed(&chain), both);
    allow(&chain, OWNER_KEY, Vec::new()).unwrap();
    assert!(allowed(&chain).is_empty());
}

#[test]
fn an_agent_another_account_manages_calls_once_the_owner_allows_it() {
    let World { chain, .. } = world();
    let rover = agent(&chain, OTHER_KEY, "rover");
    let unlisted = call_as(&chain, rover).unwrap_err();
    assert_eq!(unlisted.code, code::UNAUTHORIZED);
    allow(&chain, OWNER_KEY, vec![rover]).unwrap();
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            HARNESS,
            &Fake::CallAs(rover, read()),
        )
        .unwrap();
    let [row] = pending(&chain).try_into().unwrap();
    assert_eq!(row.requester, HARNESS);
}
