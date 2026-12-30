//! The model extension on a MockChain: accounts added to a node model runs on, sealed until the node
//! says them ready; a call waiting in the queue until a node takes it, given back by a limited or
//! refused account, ended by its node, withdrawn by its asker or lost with its node; Migrate.
use ::program::section::{CUSTOM, MODULE};
use ::program::{
    Awaiting, Ctx, Error, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, code,
};
use abi::role::halo::http::Method;
use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::AccountNumber;
use programs::{Entry, Genesis, Programs};
use store::Item;

use ::identity;

use crate::*;

mod adapted;
mod asker;
mod availability;
mod by_ops;
mod by_trait;
mod callers;
mod feeds;
mod lapses;
mod panels;
mod registration;
mod standstill;
mod taking_over;
mod two_writers;

const NODE: [u8; 32] = [7; 32];
const OTHER: [u8; 32] = [8; 32];
const RIVAL: [u8; 32] = [6; 32];
const OWNER_KEY: &[u8] = b"owner-key";
const OTHER_KEY: &[u8] = b"other-key";
const STRANGER: &str = "stranger";
const HARNESS: &str = "harness";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Fake {
    Call(Op),
    Raw(Vec<u8>),
    As(AccountNumber, Op),
}

type Answers = Vec<Result<Vec<u8>, Error>>;

const ANSWERS: Item<Answers> = Item::new("answers");

struct Caller;

impl Program for Caller {
    const NAME: &'static str = HARNESS;
    type Op = Fake;
    type Query = ();
    type Reply = Answers;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Answers, Error> {
        Ok(ANSWERS.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Caller {
    async fn execute(ctx: Ctx, fake: Fake) -> Result<(), Error> {
        let answer = match fake {
            Fake::Call(op) => ctx.call_raw(PROGRAM, abi::encode(&op)).await,
            Fake::Raw(op) => ctx.call_raw(PROGRAM, op).await,
            Fake::As(agent, op) => ctx.call_raw_as(agent, PROGRAM, abi::encode(&op)).await,
        };
        let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
        answers.push(answer);
        ANSWERS.put(&ctx, &answers);
        Ok(())
    }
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

fn chain() -> MockChain {
    chain_with(Vec::new())
}

fn chain_with(params: Vec<u8>) -> MockChain {
    founded_on(MockHost::roles(), params)
}

fn founded_on(roles: abi::Roles, params: Vec<u8>) -> MockChain {
    let mut chain = MockChain::founded(roles);
    seated(&mut chain);
    founded_with(&chain, params, &[]);
    chain
}

fn seated(chain: &mut MockChain) {
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<HoldsEveryBlobAsCode>("blobs");
    chain.seat_awaiting::<Model>(PROGRAM);
    chain.seat_awaiting::<Caller>(HARNESS);
    chain.seat_awaiting::<Caller>(STRANGER);
    chain.seat::<model_adapter_anthropic::ModelAdapterAnthropic>(model_adapter_anthropic::PROGRAM);
    chain.seat::<model_adapter_google::ModelAdapterGoogle>(model_adapter_google::PROGRAM);
    chain.seat::<model_adapter_openai::ModelAdapterOpenai>(model_adapter_openai::PROGRAM);
    chain.seat::<Programs>(programs::PROGRAM);
    chain
        .init(halo::PROGRAM, &halo::Genesis::default())
        .unwrap();
}

fn founded_with(chain: &MockChain, params: Vec<u8>, others: &[&str]) {
    let owner = user(chain, OWNER_KEY, "Owner");
    let other = user(chain, OTHER_KEY, "Other");
    holding(chain, params, others);
    let nodes = [
        (NODE, owner, OWNER_KEY),
        (OTHER, owner, OWNER_KEY),
        (RIVAL, other, OTHER_KEY),
    ];
    for (node, owned, key) in nodes {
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
        placed_by_the_vote(chain, &node);
    }
}

fn placed_by_the_vote(chain: &MockChain, node: &[u8]) {
    let key = match node == RIVAL {
        true => OTHER_KEY,
        false => OWNER_KEY,
    };
    offered(chain, &[Grant::Http, Grant::Secrets, Grant::Loopback]);
    lets(chain, key, node, &[Grant::Http, Grant::Secrets], &[]);
    program_placed_by_the_vote(chain, PROGRAM, node);
}

/// What the vote says a computer's owner may let model do there beyond what it needs everywhere.
fn offered(chain: &MockChain, powers: &[Grant]) {
    let by_the_vote = Origin::Program("valset".into());
    let ops = [
        halo::Op::Grants {
            program: PROGRAM.into(),
            grants: Some(halo::Grants {
                grants: Vec::new(),
                targets: Vec::new(),
            }),
        },
        halo::Op::Optional {
            program: PROGRAM.into(),
            grants: powers.to_vec(),
        },
    ];
    for op in ops {
        chain
            .submit(by_the_vote.clone(), halo::PROGRAM, &op)
            .unwrap();
    }
}

fn lets(chain: &MockChain, key: &[u8], node: &[u8], add: &[Grant], remove: &[Grant]) {
    let op = halo::Op::AllowProgram {
        node: node.to_vec(),
        program: PROGRAM.into(),
        add: add.to_vec(),
        remove: remove.to_vec(),
    };
    chain
        .submit(Origin::Signed(key.to_vec()), halo::PROGRAM, &op)
        .unwrap();
}

fn program_placed_by_the_vote(chain: &MockChain, program: &str, node: &[u8]) {
    let by_the_vote = Origin::Program("valset".into());
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: "valset".into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let granted = halo::Op::Grants {
        program: program.into(),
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
        program: program.into(),
        folder: None,
    };
    chain.submit(by_the_vote, halo::PROGRAM, &place).unwrap();
}

fn code() -> Vec<u8> {
    let name = b"ducktape.build";
    let mut body = vec![name.len() as u8];
    body.extend(name);
    let mut code = MODULE.to_vec();
    code.extend([1, 1, 0, CUSTOM, body.len() as u8]);
    code.extend(body);
    code
}

fn holding(chain: &MockChain, params: Vec<u8>, others: &[&str]) {
    let entry = |program: &str, params: Vec<u8>| Entry {
        program: program.into(),
        code: chain.put_blob(programs::CODE_KIND, code()).unwrap(),
        params,
    };
    let mut programs = vec![entry(PROGRAM, params)];
    let always = [
        "valset",
        model_adapter_anthropic::PROGRAM,
        model_adapter_google::PROGRAM,
        model_adapter_openai::PROGRAM,
    ];
    let rest = always.iter().chain(others);
    programs.extend(rest.map(|program| entry(program, Vec::new())));
    let genesis = Genesis {
        programs,
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        founder: None,
        params: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
}

const BASE: &str = "https://api.anthropic.com";
const GOOGLE: &str = "https://generativelanguage.googleapis.com";

fn ask(chain: &MockChain, from: &str, prefer: Option<&str>) {
    asked(chain, from, prefer, Delivery::Whole, None);
}

fn ask_delivered(chain: &MockChain, from: &str, prefer: Option<&str>, delivery: Delivery) {
    asked(chain, from, prefer, delivery, None);
}

fn streamed() -> Delivery {
    Delivery::Events {
        deliver: b"heard".to_vec(),
    }
}

fn asked(
    chain: &MockChain,
    from: &str,
    prefer: Option<&str>,
    delivery: Delivery,
    wait: Option<u64>,
) {
    request(chain, from, prefer, delivery, wait);
}

fn queued(chain: &MockChain) -> Vec<u64> {
    let asked = Query::Queued {
        page: PageRequest::first(10),
    };
    let Reply::Queued(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Queued answers Queued");
    };
    page.items.iter().map(|call| call.id).collect()
}

fn request(
    chain: &MockChain,
    from: &str,
    prefer: Option<&str>,
    delivery: Delivery,
    wait: Option<u64>,
) {
    request_of(chain, from, "anthropic", prefer, delivery, wait);
}

fn request_of(
    chain: &MockChain,
    from: &str,
    provider: &str,
    prefer: Option<&str>,
    delivery: Delivery,
    wait: Option<u64>,
) {
    let op = Op::Request {
        provider: provider.into(),
        prefer: prefer.map(str::to_owned),
        head: Head {
            method: Method::Post,
            target: "/turn".into(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery,
        wait,
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), from, &Fake::Call(op))
        .unwrap();
}

fn pending(chain: &MockChain, node: [u8; 32]) -> Vec<(u64, String)> {
    let asked = Query::Calls {
        node: node.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Calls(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Calls answers Calls");
    };
    (page.items.iter())
        .map(|row| (row.id, ask_of(row).unwrap().account))
        .collect()
}

fn node_says(chain: &MockChain, node: [u8; 32], op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(node.to_vec()), PROGRAM, op)
}

fn assignment(chain: &MockChain, id: u64) -> Option<Assignment> {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let state = ASSIGNMENTS.get(&ctx, &id).unwrap();
    state.and_then(AttemptState::active)
}

fn on_attempt(chain: &MockChain, id: u64, report: Report) -> Op {
    let attempt = assignment(chain, id).unwrap().attempt;
    Op::Report { attempt, report }
}

fn denied(chain: &MockChain, id: u64, until: Option<u64>) -> Op {
    on_attempt(
        chain,
        id,
        Report::Limited {
            until,
            evidence: Evidence::default(),
        },
    )
}

fn evidence(outcome: Use) -> Evidence {
    Evidence {
        outcome,
        ..Evidence::default()
    }
}

#[derive(Clone)]
struct Used {
    provider: String,
    name: String,
    reading: Reading,
    at: u64,
}

fn direct(chain: &MockChain, node: [u8; 32], entries: Vec<Used>) {
    node_says(chain, node, &Op::AskUsage).unwrap();
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let measurements = entries
        .into_iter()
        .map(|entry| {
            let key = (entry.provider, entry.name);
            let account = registered(&key, number(&ctx, &key).unwrap());
            let since = readings::rows::revision(&ctx, &key).unwrap();
            Measurement {
                account,
                since,
                reading: entry.reading,
                at: entry.at,
            }
        })
        .collect();
    node_says(chain, node, &Op::Measured(measurements)).unwrap();
}

fn answers(chain: &MockChain, from: &str) -> Answers {
    chain.query(from, &()).unwrap()
}

fn add_as(
    chain: &MockChain,
    key: &[u8],
    node: [u8; 32],
    name: &str,
    base: &str,
) -> Result<Vec<u8>, Error> {
    let op = Op::Add {
        node: node.to_vec(),
        name: name.into(),
        base: base.into(),
        kind: Kind::Key,
        sealed: b"sealed".to_vec(),
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn took(
    chain: &MockChain,
    node: [u8; 32],
    provider: &str,
    name: &str,
    state: State,
) -> Result<Vec<u8>, Error> {
    let key = (provider.to_owned(), name.to_owned());
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let id = registered(&key, number(&ctx, &key)?);
    node_says(chain, node, &Op::Checked(vec![(id, state)]))
}

fn say(chain: &MockChain, key: &[u8], node: [u8; 32], name: &str) {
    add_as(chain, key, node, name, BASE).unwrap();
    took(chain, node, "anthropic", name, State::Ready).unwrap();
}

fn unmatched(chain: &MockChain, name: &str) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    VERIFIED.remove(&ctx, &("anthropic".to_owned(), name.to_owned()));
}

fn remove_as(chain: &MockChain, key: &[u8], provider: &str, name: &str) -> Result<Vec<u8>, Error> {
    let op = Op::Remove {
        provider: provider.into(),
        name: name.into(),
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn held(chain: &MockChain) -> Vec<Account> {
    let asked = Query::Accounts {
        page: PageRequest::first(10),
    };
    let Reply::Accounts(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Accounts answers Accounts");
    };
    page.items.into_iter().map(|held| held.account).collect()
}

fn accounts(chain: &MockChain) -> Vec<(String, Vec<u8>, Option<u64>)> {
    let asked = Query::Accounts {
        page: PageRequest::first(10),
    };
    let Reply::Accounts(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Accounts answers Accounts");
    };
    (page.items.into_iter())
        .map(|held| (held.account.name, held.account.node, held.limited))
        .collect()
}

fn waiting(chain: &MockChain, node: [u8; 32]) -> Vec<(String, Vec<u8>)> {
    let asked = Query::Sealed {
        node: node.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Sealed(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Sealed answers Sealed");
    };
    (page.items.into_iter())
        .map(|sealed| (sealed.name, sealed.sealed))
        .collect()
}

fn on(chain: &MockChain, node: [u8; 32]) -> Vec<String> {
    let asked = Query::Node {
        node: node.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Node(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Node answers Node");
    };
    (page.items.into_iter())
        .map(|held| held.account.name)
        .collect()
}

fn account_of(chain: &MockChain, key: &[u8]) -> u64 {
    let asked = identity::Query::OfKey { key: key.to_vec() };
    let identity::Reply::Number(Some(number)) = chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!("the key acts as an account")
    };
    number
}

#[test]
fn an_account_waits_sealed_until_its_node_alone_says_it_ready_and_its_adder_moves_it() {
    let chain = chain();
    let owner = account_of(&chain, OWNER_KEY);
    add_as(&chain, OWNER_KEY, NODE, "team", BASE).unwrap();
    let [added] = held(&chain).try_into().unwrap();
    assert_eq!(
        (added.provider.as_str(), added.state.clone(), added.owner),
        ("anthropic", State::Waiting, owner)
    );
    assert_eq!(
        waiting(&chain, NODE),
        [("team".to_owned(), b"sealed".to_vec())]
    );
    assert!(waiting(&chain, OTHER).is_empty());
    let elsewhere = took(&chain, OTHER, "anthropic", "team", State::Ready).unwrap_err();
    assert_eq!(elsewhere.code, code::UNAUTHORIZED);
    took(&chain, NODE, "anthropic", "team", State::Ready).unwrap();
    assert!(waiting(&chain, NODE).is_empty());
    assert_eq!(held(&chain)[0].state, State::Ready);
    let lapsed = State::Lapsed("the token URL answered 400".into());
    let said = took(&chain, NODE, "anthropic", "team", lapsed).unwrap_err();
    assert_eq!(
        said.code,
        code::INVALID_INPUT,
        "an account lapses by Refused"
    );
    assert_eq!(held(&chain)[0].state, State::Ready);
    add_as(&chain, OWNER_KEY, OTHER, "team", BASE).unwrap();
    assert!(on(&chain, NODE).is_empty());
    assert_eq!(on(&chain, OTHER), ["team"]);
    assert_eq!(
        waiting(&chain, OTHER),
        [("team".to_owned(), b"sealed".to_vec())]
    );
    let [moved] = held(&chain).try_into().unwrap();
    assert_eq!((moved.node, moved.state), (OTHER.to_vec(), State::Waiting));
    let left = took(&chain, NODE, "anthropic", "team", State::Ready).unwrap_err();
    assert_eq!(
        left.code,
        code::UNAUTHORIZED,
        "the node it left says nothing of it"
    );
    took(&chain, OTHER, "anthropic", "team", State::Ready).unwrap();
    remove_as(&chain, OWNER_KEY, "anthropic", "team").unwrap();
    assert!(held(&chain).is_empty());
}

#[test]
fn any_account_adds_under_its_bases_provider_and_moves_or_removes_only_its_own() {
    let chain = chain();
    let (owner, other) = (account_of(&chain, OWNER_KEY), account_of(&chain, OTHER_KEY));
    add_as(&chain, OWNER_KEY, NODE, "team", BASE).unwrap();
    add_as(&chain, OTHER_KEY, NODE, "mine", BASE).unwrap();
    add_as(&chain, OTHER_KEY, NODE, "far", "https://api.openai.com").unwrap();
    let owners: Vec<(String, String, u64)> = (held(&chain).into_iter())
        .map(|account| (account.provider, account.name, account.owner))
        .collect();
    let owned = |provider: &str, name: &str, owner| (provider.to_owned(), name.to_owned(), owner);
    assert_eq!(
        owners,
        [
            owned("anthropic", "mine", other),
            owned("anthropic", "team", owner),
            owned("openai", "far", other),
        ]
    );
    let nobodys = add_as(&chain, OTHER_KEY, NODE, "x", "https://other.example").unwrap_err();
    assert_eq!(
        nobodys.code,
        code::INVALID_INPUT,
        "a base no provider serves"
    );
    let taken = add_as(&chain, OTHER_KEY, RIVAL, "team", BASE).unwrap_err();
    assert_eq!(
        taken.code,
        code::ALREADY_EXISTS,
        "another account's account is not added again by a stranger"
    );
    let not_theirs = remove_as(&chain, OTHER_KEY, "anthropic", "team").unwrap_err();
    assert_eq!(not_theirs.code, code::UNAUTHORIZED);
    assert!(
        not_theirs.message.ends_with(" to send this op"),
        "{not_theirs}"
    );
    let nodes_owner = remove_as(&chain, OWNER_KEY, "anthropic", "mine").unwrap_err();
    assert_eq!(
        nodes_owner.code,
        code::UNAUTHORIZED,
        "a node's owner has no say over the accounts it holds"
    );
    add_as(&chain, OTHER_KEY, RIVAL, "mine", BASE).unwrap();
    assert_eq!(on(&chain, RIVAL), ["mine"]);
    assert_eq!(on(&chain, NODE), ["team", "far"]);
    add_as(&chain, OTHER_KEY, NODE, "mine", BASE).unwrap();
    assert!(
        on(&chain, RIVAL).is_empty(),
        "an account on its adder's own node moves again"
    );
    let unplaced = [5; 32];
    let register = halo::Op::Register { owner: other };
    chain
        .submit(Origin::Signed(unplaced.to_vec()), halo::PROGRAM, &register)
        .unwrap();
    let claim = halo::Op::Claim {
        node: unplaced.to_vec(),
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), halo::PROGRAM, &claim)
        .unwrap();
    let idle = add_as(&chain, OTHER_KEY, unplaced, "y", BASE).unwrap_err();
    assert_eq!(idle.code, code::WRONG_STATE);
    let node = abi::hex(&unplaced);
    let lets = format!(
        r#"{{"allow_program":{{"node":"{node}","program":"{PROGRAM}","add":["http", "secrets"],"remove":[]}}}}"#
    );
    let places = format!(r#"{{"place_on":{{"node":"{node}","program":"{PROGRAM}"}}}}"#);
    let starts = format!(
        "halo's AllowProgram, {lets}, and places it, in one request, with halo's PlaceOn, {places}"
    );
    assert!(idle.message.ends_with(&starts), "{idle}");
    let inside = Op::Join {
        provider: "llamacpp".into(),
        node: unplaced.to_vec(),
        name: "y".into(),
        base: "http://127.0.0.1:9009".into(),
        kind: Kind::None,
        sealed: Vec::new(),
        label: None,
    };
    let by_its_owner = Origin::Signed(OTHER_KEY.to_vec());
    let idle = chain.submit(by_its_owner, PROGRAM, &inside).unwrap_err();
    assert_eq!(idle.code, code::WRONG_STATE);
    let lets = format!(
        r#"{{"allow_program":{{"node":"{node}","program":"{PROGRAM}","add":["loopback"],"remove":[]}}}}"#
    );
    let places =
        format!(r#"{{"place_for":{{"node":"{node}","program":"{PROGRAM}","callers":[{other}]}}}}"#);
    let starts = format!(
        "halo's AllowProgram, {lets}, and places it, in one request, with halo's PlaceFor, {places}, naming in callers each agent"
    );
    assert!(idle.message.contains(&starts), "{idle}");
    remove_as(&chain, OTHER_KEY, "openai", "far").unwrap();
    remove_as(&chain, OTHER_KEY, "anthropic", "mine").unwrap();
    let names: Vec<String> = held(&chain)
        .into_iter()
        .map(|account| account.name)
        .collect();
    assert_eq!(names, ["team"]);
}

#[test]
fn an_account_is_held_and_called_only_where_its_computer_lets_model_do_what_it_needs() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    let ready = || -> Vec<bool> {
        let states = held(&chain).into_iter().map(|account| account.state);
        states.map(|state| state == State::Ready).collect()
    };
    for (power, says, held_at, node, next) in [
        (Grant::Http, "call out to the web", 0, NODE, OTHER),
        (
            Grant::Secrets,
            "keep its keys sealed on that node",
            1,
            OTHER,
            NODE,
        ),
    ] {
        lets(&chain, OWNER_KEY, &node, &[], &[power]);
        assert_eq!(ready(), [0, 1].map(|at| at != held_at));
        let State::Failed(why) = held(&chain).remove(held_at).state else {
            panic!("its computer cannot call it");
        };
        assert!(why.contains(says), "{why}");
        ask(&chain, HARNESS, None);
        let taken = pending(&chain, next).len();
        assert_eq!(taken, 1, "the first account is passed over");

        let refused = add_as(&chain, OWNER_KEY, node, "c", BASE).unwrap_err();
        assert_eq!(refused.code, code::WRONG_STATE);
        let (hex, power) = (abi::hex(&node), power.as_str());
        let mends = format!(
            r#"{{"allow_program":{{"node":"{hex}","program":"{PROGRAM}","add":["{power}"],"remove":[]}}}}"#
        );
        assert!(refused.message.contains(says), "{refused}");
        assert!(refused.message.ends_with(&mends), "{refused}");
        let both = [Grant::Http, Grant::Secrets];
        lets(&chain, OWNER_KEY, &node, &both, &[]);
        assert_eq!(ready(), [true, true], "it is back with the power");
    }
}

#[test]
fn a_call_goes_to_the_first_ready_accounts_node_which_answers_the_program_that_asked() {
    let chain = chain();
    add_as(&chain, OWNER_KEY, OTHER, "a", BASE).unwrap();
    say(&chain, OWNER_KEY, NODE, "b");
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, NODE),
        [(1, "b".to_owned())],
        "a waits for its node"
    );
    took(&chain, OTHER, "anthropic", "a", State::Ready).unwrap();
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, OTHER),
        [(2, "a".to_owned())],
        "the call goes at once to the node of the first ready account"
    );
    assert!(queued(&chain).is_empty());
    assert_eq!(
        pending(&chain, NODE),
        [(1, "b".to_owned())],
        "a call already given is given to no other node"
    );
    assert!(answers(&chain, HARNESS).is_empty());
    chain.at(2, 0);
    let done = on_attempt(
        &chain,
        2,
        Report::Answer(Answer::Output(b"turned".to_vec()), evidence(Use::Completed)),
    );
    node_says(&chain, NODE, &done).unwrap();
    assert!(
        answers(&chain, HARNESS).is_empty(),
        "a node's answer to a call not its own is dropped"
    );
    node_says(&chain, OTHER, &done).unwrap();
    let [answered] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(answered.unwrap(), b"turned");
    assert!(
        answers(&chain, STRANGER).is_empty(),
        "only the program that asked hears"
    );
}

#[test]
fn a_limited_accounts_call_goes_back_for_another_node_which_keeps_the_calls_after_the_reset() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, None);
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, NODE),
        [(1, "a".to_owned()), (2, "a".to_owned())],
        "two ready accounts: the first in order takes every call"
    );
    assert!(pending(&chain, OTHER).is_empty());
    chain.at(2, 0);
    let limited = denied(&chain, 2, Some(100_000));
    node_says(&chain, NODE, &limited).unwrap();
    assert!(
        queued(&chain).is_empty(),
        "a is limited: its call goes on to b"
    );
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, OTHER),
        [(2, "b".to_owned()), (3, "b".to_owned())],
        "b's node takes the call a gave back and the next: a's node holds none unlimited"
    );
    chain.at(3, 100_000);
    assert_eq!(ready_count(&chain), Reply::Ready(2));
    ask(&chain, HARNESS, Some("a"));
    assert_eq!(
        pending(&chain, OTHER),
        [
            (2, "b".to_owned()),
            (3, "b".to_owned()),
            (4, "b".to_owned())
        ],
        "a's reset passed, and even a call that prefers a stays on b: the pool never splits"
    );
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
}

#[test]
fn a_limited_account_is_passed_over_and_with_none_unlimited_the_soonest_limited_takes_the_call() {
    let chain = chain();
    ask(&chain, HARNESS, None);
    let [none_held] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(none_held.unwrap_err().code, code::NOT_FOUND);
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, Some("a"));
    chain.at(2, 0);
    node_says(&chain, NODE, &denied(&chain, 1, Some(100_000))).unwrap();
    assert!(queued(&chain).is_empty(), "a's call goes on to b");
    assert_eq!(
        answers(&chain, HARNESS).len(),
        1,
        "going back tells its asker nothing"
    );
    assert!(pending(&chain, NODE).is_empty());
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    chain.at(3, 0);
    node_says(&chain, OTHER, &denied(&chain, 1, None)).unwrap();
    let [_, failed] = answers(&chain, HARNESS).try_into().unwrap();
    assert!(failed.unwrap_err().message.contains(LIMITED));
    let limits: Vec<Option<u64>> = accounts(&chain).into_iter().map(|held| held.2).collect();
    assert_eq!(limits, [Some(100_000), Some(u64::MAX)]);
    let asked = Query::Ready {
        provider: "anthropic".into(),
    };
    let none_unlimited: Reply = chain.query(PROGRAM, &asked).unwrap();
    assert_eq!(
        none_unlimited,
        Reply::Ready(1),
        "the soonest-limited one still takes a call"
    );
    ask(&chain, HARNESS, Some("b"));
    assert_eq!(
        pending(&chain, NODE),
        [(2, "a".to_owned())],
        "none is unlimited: a's limit ends before b's, which named no reset"
    );
    chain.at(4, 100_000);
    let reset: Reply = chain.query(PROGRAM, &asked).unwrap();
    assert_eq!(reset, Reply::Ready(1));
    ask(&chain, HARNESS, Some("b"));
    assert_eq!(
        pending(&chain, NODE),
        [(2, "a".to_owned()), (3, "a".to_owned())],
        "a's reset passed, b waits to be added again"
    );
    say(&chain, OWNER_KEY, OTHER, "b");
    assert_eq!(ready_count(&chain), Reply::Ready(2), "b is back");
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, NODE),
        [
            (2, "a".to_owned()),
            (3, "a".to_owned()),
            (4, "a".to_owned())
        ],
        "b added again is unlimited too: a, first in order, takes the call"
    );
}

fn order(chain: &MockChain) -> Vec<String> {
    let asked = Query::Order {
        provider: "anthropic".into(),
    };
    let Reply::Order(names) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Order answers Order");
    };
    names
}

fn move_as(chain: &MockChain, key: &[u8], name: &str, at: u64) -> Result<Vec<u8>, Error> {
    let op = Op::Order {
        provider: "anthropic".into(),
        name: name.into(),
        at,
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
}

fn owners_group(chain: &mut MockChain) -> u64 {
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    let owner = account_of(chain, OWNER_KEY);
    let owners = ownership::Op::CreateGroup {
        name: "owners".into(),
        manager: ownership::Party::Account(owner),
        members: vec![owner],
    };
    let made = chain
        .submit(
            Origin::Signed(OWNER_KEY.to_vec()),
            ownership::PROGRAM,
            &owners,
        )
        .unwrap();
    abi::decode(&made).unwrap()
}

#[test]
fn accounts_are_asked_in_the_order_added_and_the_owners_group_alone_moves_them() {
    let mut chain = chain();
    let group = owners_group(&mut chain);
    say(&chain, OWNER_KEY, NODE, "b");
    say(&chain, OTHER_KEY, RIVAL, "a");
    say(&chain, OWNER_KEY, OTHER, "c");
    assert_eq!(
        order(&chain),
        ["b", "a", "c"],
        "each added goes last, whatever its name"
    );
    ask(&chain, HARNESS, None);
    assert_eq!(pending(&chain, NODE), [(1, "b".to_owned())]);
    let unnamed = move_as(&chain, OWNER_KEY, "a", 0).unwrap_err();
    assert_eq!(unnamed.code, code::WRONG_STATE, "{}", unnamed.message);
    let which_vote = unnamed.message.contains("NameOwners");
    assert!(which_vote, "{}", unnamed.message);
    let vote = Origin::Program("valset".into());
    let named = ownership::Op::NameOwners { group };
    chain.submit(vote, ownership::PROGRAM, &named).unwrap();
    let named: Reply = chain.query(PROGRAM, &Query::Owners).unwrap();
    assert_eq!(named, Reply::Owners(Some(group)));
    let its_adder = move_as(&chain, OTHER_KEY, "a", 0).unwrap_err();
    assert_eq!(
        its_adder.code,
        code::UNAUTHORIZED,
        "adding an account is no seat in the owners group"
    );
    let owner = account_of(&chain, OWNER_KEY);
    let its_member = format!("(account {owner}) to send this op");
    assert!(its_adder.message.ends_with(&its_member), "{its_adder}");
    move_as(&chain, OWNER_KEY, "a", 0).unwrap();
    assert_eq!(
        order(&chain),
        ["a", "b", "c"],
        "an owner moves another's account"
    );
    let missing = move_as(&chain, OWNER_KEY, "d", 0).unwrap_err();
    assert_eq!(missing.code, code::NOT_FOUND);
    move_as(&chain, OWNER_KEY, "b", 9).unwrap();
    assert_eq!(
        order(&chain),
        ["a", "c", "b"],
        "a place past the end is the end"
    );
    say(&chain, OWNER_KEY, NODE, "c");
    assert_eq!(
        order(&chain),
        ["a", "c", "b"],
        "added again, an account keeps its place"
    );
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, RIVAL),
        [(2, "a".to_owned())],
        "the next call goes to the first account in the order, on the node that holds it"
    );
    remove_as(&chain, OTHER_KEY, "anthropic", "a").unwrap();
    assert_eq!(order(&chain), ["c", "b"]);
}

#[test]
fn an_account_the_order_does_not_list_is_still_asked_after_those_it_does() {
    let chain = chain();
    say(&chain, OWNER_KEY, OTHER, "b");
    kept_before(&chain, "anthropic.39", "a", BASE, None);
    let run = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    crate::accounts_moved(&run, None, 1).unwrap();
    assert_eq!(
        order(&chain),
        ["b", "a"],
        "a, moved into the pool unlisted, stands after b"
    );
    chain.at(2, 100_000);
    let gone = State::Failed("the sealed account did not open".into());
    took(&chain, OTHER, "anthropic", "b", gone).unwrap();
    assert_eq!(ready_count(&chain), Reply::Ready(0));
    took(&chain, NODE, "anthropic", "a", State::Ready).unwrap();
    assert_eq!(ready_count(&chain), Reply::Ready(1));
    ask(&chain, HARNESS, None);
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
}

fn limits(chain: &MockChain) -> Vec<Option<u64>> {
    accounts(chain).into_iter().map(|held| held.2).collect()
}

fn answered_with(status: u16) -> Vec<u8> {
    abi::encode(&Response {
        status,
        headers: Vec::new(),
        body: b"turned".to_vec(),
    })
}

fn ready_count(chain: &MockChain) -> Reply {
    let asked = Query::Ready {
        provider: "anthropic".into(),
    };
    chain.query(PROGRAM, &asked).unwrap()
}

fn both_limited_and_the_soonest_asked(chain: &MockChain) {
    say(chain, OWNER_KEY, NODE, "a");
    say(chain, OWNER_KEY, OTHER, "b");
    ask(chain, HARNESS, Some("a"));
    let limited_until = |id, until| denied(chain, id, Some(until));
    chain.at(2, 0);
    node_says(chain, NODE, &limited_until(1, 200_000)).unwrap();
    chain.at(3, 0);
    node_says(chain, OTHER, &limited_until(1, 100_000)).unwrap();
    assert_eq!(
        ready_count(chain),
        Reply::Ready(1),
        "with none unlimited, Ready names the one a call goes to"
    );
    ask(chain, HARNESS, Some("a"));
    assert!(pending(chain, NODE).is_empty());
    assert_eq!(
        pending(chain, OTHER),
        [(2, "b".to_owned())],
        "none is unlimited: b's limit ends first, though a comes first in the order"
    );
}

#[test]
fn only_a_completed_use_clears_its_accounts_limit_whole_or_streamed() {
    let chain = chain();
    both_limited_and_the_soonest_asked(&chain);
    chain.at(4, 0);
    let whole = |id, status, outcome| {
        on_attempt(
            &chain,
            id,
            Report::Answer(Answer::Output(answered_with(status)), evidence(outcome)),
        )
    };
    node_says(&chain, OTHER, &whole(2, 500, Use::Unconfirmed)).unwrap();
    assert_eq!(limits(&chain), [Some(200_000), Some(100_000)]);
    ask(&chain, HARNESS, None);
    assert_eq!(pending(&chain, OTHER), [(3, "b".to_owned())]);
    chain.at(5, 0);
    node_says(&chain, OTHER, &whole(3, 200, Use::Completed)).unwrap();
    assert_eq!(limits(&chain), [Some(200_000), None]);
    assert_eq!(ready_count(&chain), Reply::Ready(1));
    ask(&chain, HARNESS, None);
    assert_eq!(pending(&chain, OTHER), [(4, "b".to_owned())]);
    chain.at(6, 0);
    let limited = denied(&chain, 4, Some(300_000));
    node_says(&chain, OTHER, &limited).unwrap();
    assert_eq!(limits(&chain), [Some(200_000), Some(300_000)]);
    let streamed = Delivery::Events {
        deliver: b"heard".to_vec(),
    };
    ask_delivered(&chain, HARNESS, None, streamed);
    assert_eq!(pending(&chain, NODE), [(5, "a".to_owned())]);
    chain.at(7, 0);
    let ended = on_attempt(
        &chain,
        5,
        Report::End {
            events: 0,
            end: End::Complete(answered_with(200)),
            evidence: evidence(Use::Completed),
        },
    );
    node_says(&chain, NODE, &ended).unwrap();
    assert_eq!(limits(&chain), [None, Some(300_000)]);
    let [_, failed_whole, turned, _, streamed_answer] =
        answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(failed_whole.unwrap(), answered_with(500));
    assert_eq!(turned.unwrap(), answered_with(200));
    assert_eq!(streamed_answer.unwrap(), answered_with(200));
    assert_eq!(
        counts(&chain),
        [("a".to_owned(), 1, 1), ("b".to_owned(), 1, 2)],
        "a completed use counts, an unconfirmed use does not; each Limited counts"
    );
}

fn usage_rows(chain: &MockChain) -> Vec<AccountUse> {
    let asked = Query::Usage {
        page: crate::PageRequest {
            after: None,
            limit: None,
        },
    };
    let Reply::Usage(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Usage answers usage");
    };
    page.items
}

fn counts(chain: &MockChain) -> Vec<(String, u64, u64)> {
    usage_rows(chain)
        .into_iter()
        .map(|row| (row.name, row.answered, row.limited))
        .collect()
}

fn usage_asked(chain: &MockChain) -> Option<u64> {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    USAGE_ASKED.get(&ctx).unwrap()
}

fn used(name: &str, share: u64) -> Used {
    Used {
        provider: "anthropic".into(),
        name: name.into(),
        reading: Reading::Windows(vec![UsageWindow {
            name: "five_hour".into(),
            used: share,
            reset: 0,
        }]),
        at: 9,
    }
}

#[test]
fn a_nodes_usage_read_is_kept_for_the_accounts_on_that_node_alone_and_goes_with_its_account() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    chain.at(2, 0);
    node_says(&chain, NODE, &Op::AskUsage).unwrap();
    direct(&chain, NODE, vec![used("a", 70_000), used("b", 10)]);
    let rows = usage_rows(&chain);
    let readings: Vec<(&str, Option<&Reading>, u64)> = rows
        .iter()
        .map(|row| (row.name.as_str(), row.reading.as_ref(), row.at))
        .collect();
    assert_eq!(
        readings,
        [("a", Some(&used("a", 70_000).reading), 9), ("b", None, 0)],
        "b is on another node, so this node's read of it is dropped"
    );
    remove_as(&chain, OWNER_KEY, "anthropic", "a").unwrap();
    let names: Vec<String> = usage_rows(&chain).into_iter().map(|row| row.name).collect();
    assert_eq!(
        names,
        ["b"],
        "a removed account takes its usage and counts with it"
    );
}

#[test]
fn a_call_answered_or_limited_after_its_account_was_removed_leaves_nothing_a_re_add_shows() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask(&chain, HARNESS, None);
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, NODE),
        [(1, "a".to_owned()), (2, "a".to_owned())]
    );
    remove_as(&chain, OWNER_KEY, "anthropic", "a").unwrap();
    chain.at(2, 0);
    let whole = on_attempt(
        &chain,
        1,
        Report::Answer(Answer::Output(answered_with(200)), evidence(Use::Completed)),
    );
    node_says(&chain, NODE, &whole).unwrap();
    let limited = denied(&chain, 2, Some(150_000));
    node_says(&chain, NODE, &limited).unwrap();
    chain.at(3, 0);
    say(&chain, OWNER_KEY, NODE, "a");
    assert_eq!(counts(&chain), [("a".to_owned(), 0, 0)]);
    assert_eq!(limits(&chain), [None]);
}

#[test]
fn usage_is_asked_again_whether_or_not_a_node_answered_the_last_ask() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    node_says(&chain, NODE, &Op::AskUsage).unwrap();
    chain.at(2, 0);
    node_says(&chain, NODE, &Op::AskUsage).unwrap();
    assert_eq!(usage_asked(&chain), Some(2));
}

#[test]
fn a_429_on_the_soonest_limited_account_limits_it_again_and_fails_the_call() {
    let chain = chain();
    both_limited_and_the_soonest_asked(&chain);
    chain.at(4, 0);
    let limited = denied(&chain, 2, Some(150_000));
    node_says(&chain, OTHER, &limited).unwrap();
    let [_, failed] = answers(&chain, HARNESS).try_into().unwrap();
    assert!(failed.unwrap_err().message.contains(LIMITED));
    assert!(
        pending(&chain, NODE).is_empty(),
        "a call its account gave back goes to no limited account"
    );
    assert_eq!(limits(&chain), [Some(200_000), Some(150_000)]);
}

#[test]
fn a_call_waits_with_no_clock_whatever_wait_it_names_until_its_node_ends_it() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    asked(&chain, HARNESS, Some("a"), streamed(), Some(3));
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    chain.at(500, 0);
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    assert!(pending(&chain, OTHER).is_empty(), "no node is passed over");
    assert!(
        answers(&chain, HARNESS).is_empty(),
        "no clock ends the call"
    );
    assert_eq!(ready_count(&chain), Reply::Ready(2));
    let ended = on_attempt(
        &chain,
        1,
        Report::End {
            events: 0,
            end: End::Complete(answered_with(200)),
            evidence: evidence(Use::Completed),
        },
    );
    node_says(&chain, NODE, &ended).unwrap();
    let [answered] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(answered.unwrap(), answered_with(200));
}

#[test]
fn a_delivery_its_asker_refuses_leaves_the_nodes_events_heard_and_the_call_ends_at_its_end() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask_delivered(&chain, HARNESS, Some("a"), streamed());
    chain.at(2, 0);
    let events = on_attempt(
        &chain,
        1,
        Report::Events(vec![Event {
            id: 1,
            seq: 0,
            data: b"event: ping".to_vec(),
        }]),
    );
    node_says(&chain, NODE, &events).unwrap();
    let ended = on_attempt(
        &chain,
        1,
        Report::End {
            events: 1,
            end: End::Complete(answered_with(200)),
            evidence: evidence(Use::Completed),
        },
    );
    node_says(&chain, NODE, &ended).unwrap();
    let [answered] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(answered.unwrap(), answered_with(200));
    assert!(pending(&chain, NODE).is_empty());
}

#[test]
fn only_the_program_that_asked_a_call_withdraws_it_by_the_delivery_it_named() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask_delivered(&chain, HARNESS, Some("a"), streamed());
    let withdrawing = |delivery| Fake::Call(Op::Withdraw { delivery });
    let by = |from: &str, delivery| {
        chain
            .submit(
                Origin::Signed(OWNER_KEY.to_vec()),
                from,
                &withdrawing(delivery),
            )
            .unwrap();
    };
    by(STRANGER, streamed());
    by(STRANGER, Delivery::Whole);
    let refused: Vec<_> = (answers(&chain, STRANGER).into_iter())
        .map(|answer| answer.unwrap_err().code)
        .collect();
    assert_eq!(refused, [code::NOT_FOUND, code::INVALID_INPUT]);
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    by(HARNESS, streamed());
    let ended: Vec<Result<Vec<u8>, String>> = (answers(&chain, HARNESS).into_iter())
        .map(|answer| answer.map_err(|error| error.code.as_str().to_owned()))
        .collect();
    assert!(ended.contains(&Err(WITHDRAWN.to_owned())), "{ended:?}");
    assert_eq!(
        ended.len(),
        2,
        "the call ends withdrawn and the withdraw answers"
    );
    assert!(pending(&chain, NODE).is_empty());
}

#[test]
fn the_program_that_asked_a_call_waits_on_it_again_and_a_loss_before_delivery_sends_it_again() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask_delivered(&chain, HARNESS, Some("a"), streamed());
    let rejoining = |from: &str, delivery| {
        let op = Fake::Call(Op::Rejoin { delivery });
        chain
            .submit(Origin::Signed(OWNER_KEY.to_vec()), from, &op)
            .unwrap();
    };
    rejoining(STRANGER, streamed());
    rejoining(STRANGER, Delivery::Whole);
    let refused: Vec<_> = (answers(&chain, STRANGER).into_iter())
        .map(|answer| answer.unwrap_err().code)
        .collect();
    assert_eq!(refused, [code::NOT_FOUND, code::INVALID_INPUT]);
    rejoining(HARNESS, streamed());
    let [waited_before] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(
        waited_before.unwrap_err().code.as_str(),
        halo_queue::REJOINED,
        "the run that waited before hears it was rejoined"
    );
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    chain.at(2, 0);
    let lost = on_attempt(
        &chain,
        1,
        Report::Answer(
            Answer::Lost("the node restarted".into()),
            evidence(Use::Unconfirmed),
        ),
    );
    node_says(&chain, NODE, &lost).unwrap();
    assert_eq!(
        answers(&chain, HARNESS).len(),
        1,
        "a call lost before anything reached the program does not end"
    );
    assert_eq!(
        pending(&chain, NODE),
        [(1, "a".to_owned())],
        "it is assigned again"
    );
}

fn unplaced(chain: &MockChain, node: [u8; 32]) {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    let placed = halo_queue::placed_on(&ctx, &node).unwrap().unwrap();
    let unplace = halo::Op::Unplace { id: placed.id };
    chain
        .submit(Origin::Signed(node.to_vec()), halo::PROGRAM, &unplace)
        .unwrap();
}

fn lost(chain: &MockChain, node: [u8; 32]) -> Result<Vec<u8>, Error> {
    let op = Op::Lost {
        node: node.to_vec(),
        limit: 10,
    };
    chain.submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &op)
}

#[test]
fn a_computer_off_halos_list_takes_its_accounts_along_and_one_without_its_slot_does_not() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, Some("a"));
    unplaced(&chain, NODE);
    lost(&chain, NODE).unwrap();
    assert_eq!(on(&chain, NODE), ["a"], "it may run model again");
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    let its_key = Origin::Signed(NODE.to_vec());
    chain
        .submit(its_key, halo::PROGRAM, &halo::Op::Leave)
        .unwrap();
    lost(&chain, NODE).unwrap();
    assert!(on(&chain, NODE).is_empty());
    let left: Vec<String> = accounts(&chain).into_iter().map(|held| held.0).collect();
    assert_eq!(left, ["b"]);
    lost(&chain, NODE).expect("a computer that left nothing here fails nobody");
}

#[test]
fn a_placed_node_keeps_its_calls_and_once_unplaced_they_go_back_for_another_ready_account() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, Some("a"));
    let placed = lost(&chain, NODE).unwrap_err();
    assert_eq!(placed.code, code::WRONG_STATE);
    unplaced(&chain, NODE);
    lost(&chain, NODE).unwrap();
    assert!(pending(&chain, NODE).is_empty());
    assert!(queued(&chain).is_empty(), "its call goes on to b");
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    assert!(answers(&chain, HARNESS).is_empty());
    let none_left = lost(&chain, NODE).unwrap_err();
    assert_eq!(none_left.code, code::NOT_FOUND);
    chain.at(2, 0);
    let done = on_attempt(
        &chain,
        1,
        Report::Answer(Answer::Output(b"turned".to_vec()), evidence(Use::Completed)),
    );
    node_says(&chain, OTHER, &done).unwrap();
    let [answered] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(answered.unwrap(), b"turned");
}

#[test]
fn a_node_that_stops_running_model_gives_its_calls_back_with_no_one_sending_lost() {
    let chain = chain();
    let anyone = Origin::Signed(OTHER_KEY.to_vec());
    chain.submit(anyone, PROGRAM, &Op::Hear).unwrap();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, Some("a"));
    unplaced(&chain, NODE);
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    chain.at(chain.env(PROGRAM).height + 2, 0);
    assert!(pending(&chain, NODE).is_empty());
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
}

#[test]
fn a_call_with_no_other_ready_account_is_lost_with_its_unplaced_node() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask(&chain, HARNESS, Some("a"));
    unplaced(&chain, NODE);
    lost(&chain, NODE).unwrap();
    let [ended] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(ended.unwrap_err().code.as_str(), NODE_LOST);
    assert!(pending(&chain, NODE).is_empty());
}

#[test]
fn a_refused_account_lapses_and_its_call_goes_back_for_another_account_or_fails_with_none_ready() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, Some("a"));
    chain.at(2, 0);
    let refused = |why: &str| {
        on_attempt(
            &chain,
            1,
            Report::Refused {
                why: why.to_owned(),
            },
        )
    };
    node_says(&chain, OTHER, &refused("not its call")).unwrap();
    assert_eq!(
        pending(&chain, NODE),
        [(1, "a".to_owned())],
        "a node's op on a call not its own is dropped"
    );
    node_says(&chain, NODE, &refused("the model answered 403")).unwrap();
    assert!(pending(&chain, NODE).is_empty());
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    chain.at(3, 0);
    node_says(&chain, OTHER, &refused("the model answered 401")).unwrap();
    let [failed] = answers(&chain, HARNESS).try_into().unwrap();
    let failed = failed.unwrap_err().message;
    assert!(failed.contains(REFUSED), "{failed}");
    assert!(failed.contains("the model answered 401"), "{failed}");
    let states: Vec<State> = held(&chain).into_iter().map(|held| held.state).collect();
    assert_eq!(
        states,
        [
            State::Lapsed("the model answered 403".into()),
            State::Lapsed("the model answered 401".into()),
        ]
    );
    assert_eq!(ready_count(&chain), Reply::Ready(0));
    say(&chain, OWNER_KEY, NODE, "a");
    assert_eq!(ready_count(&chain), Reply::Ready(1));
}

#[test]
fn a_refusal_from_the_node_an_account_moved_off_fails_its_call_and_leaves_the_account_be() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask(&chain, HARNESS, Some("a"));
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    say(&chain, OWNER_KEY, OTHER, "a");
    chain.at(2, 0);
    let refused = on_attempt(
        &chain,
        1,
        Report::Refused {
            why: "the token URL answered 400".to_owned(),
        },
    );
    node_says(&chain, NODE, &refused).unwrap();
    let [failed] = answers(&chain, HARNESS).try_into().unwrap();
    let failed = failed.unwrap_err().message;
    assert!(failed.contains(REFUSED), "{failed}");
    let [moved] = held(&chain).try_into().unwrap();
    assert_eq!(
        (moved.node, moved.state),
        (OTHER.to_vec(), State::Ready),
        "the node it left does not lapse it"
    );
}

#[test]
fn a_call_given_back_waits_while_another_account_is_checked_and_fails_once_that_check_fails() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    unmatched(&chain, "b");
    ask(&chain, HARNESS, None);
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    chain.at(2, 0);
    node_says(&chain, NODE, &denied(&chain, 1, Some(100_000))).unwrap();
    assert_eq!(
        queued(&chain),
        [1],
        "b is being checked: the call a gave back waits for it"
    );
    assert!(answers(&chain, HARNESS).is_empty());
    let gone = State::Failed("the sealed account did not open".into());
    took(&chain, OTHER, "anthropic", "b", gone).unwrap();
    assert!(queued(&chain).is_empty());
    let [given_back] = answers(&chain, HARNESS).try_into().unwrap();
    let given_back = given_back.unwrap_err().message;
    assert!(given_back.contains(LIMITED), "{given_back}");
    assert!(pending(&chain, NODE).is_empty());
}

#[test]
fn queued_calls_no_account_can_take_fail_a_page_at_a_time_and_anyone_carries_it_on() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    unmatched(&chain, "a");
    let page = usize::try_from(MAX_PAGE).unwrap();
    for _ in 0..=page {
        request(&chain, HARNESS, None, Delivery::Whole, None);
    }
    remove_as(&chain, OWNER_KEY, "anthropic", "a").unwrap();
    assert_eq!(
        answers(&chain, HARNESS).len(),
        page,
        "the op that left none ready fails one page"
    );
    let anyone = Origin::Signed(OTHER_KEY.to_vec());
    let rest = Op::Unroutable {
        provider: "anthropic".into(),
    };
    chain.submit(anyone, PROGRAM, &rest).unwrap();
    assert_eq!(answers(&chain, HARNESS).len(), page + 1);
    assert!(queued(&chain).is_empty());
}

#[test]
fn a_call_withdrawn_while_it_waits_in_the_queue_ends_withdrawn_and_no_node_takes_it() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    unmatched(&chain, "a");
    request(&chain, HARNESS, None, streamed(), None);
    assert_eq!(
        queued(&chain),
        [1],
        "a is being checked: the call waits for it"
    );
    let withdraw = Fake::Call(Op::Withdraw {
        delivery: streamed(),
    });
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), HARNESS, &withdraw)
        .unwrap();
    let ended: Vec<Result<Vec<u8>, String>> = (answers(&chain, HARNESS).into_iter())
        .map(|answer| answer.map_err(|error| error.code.as_str().to_owned()))
        .collect();
    assert!(ended.contains(&Err(WITHDRAWN.to_owned())), "{ended:?}");
    assert!(queued(&chain).is_empty());
    assert!(pending(&chain, NODE).is_empty());
}

#[test]
fn the_open_calls_of_one_delivery_say_the_node_each_is_named_to_or_that_it_waits() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    let open = |requester: &str, delivery: Delivery| {
        let asked = Query::DeliveringCalls {
            requester: requester.into(),
            delivery,
            page: PageRequest::every(),
        };
        let Reply::DeliveringCalls(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("DeliveringCalls answers DeliveringCalls");
        };
        page.items
    };
    request(&chain, HARNESS, None, streamed(), None);
    ask(&chain, HARNESS, None);
    let named = pending(&chain, NODE);
    let mine = open(HARNESS, streamed());
    assert_eq!(
        mine.len(),
        1,
        "the call delivered whole is another: {mine:?}"
    );
    assert!(named.iter().any(|(id, _)| *id == mine[0].id), "{named:?}");
    assert_eq!(mine[0].node.as_deref(), Some(&NODE[..]));
    let other = Delivery::Events {
        deliver: b"other".to_vec(),
    };
    assert!(open(HARNESS, other.clone()).is_empty());
    assert!(open("another", streamed()).is_empty());

    unmatched(&chain, "a");
    request(&chain, HARNESS, None, other.clone(), None);
    let waits = open(HARNESS, other);
    assert_eq!(queued(&chain), [waits[0].id]);
    assert_eq!(waits[0].node, None);
}

#[test]
fn a_node_is_shown_the_calls_of_every_provider_it_holds_an_account_of() {
    let chain = chain();
    for held in 0..MAX_PAGE {
        let name = format!("a{held}");
        add_as(&chain, OWNER_KEY, NODE, &name, BASE).unwrap();
    }
    add_as(&chain, OWNER_KEY, NODE, "z", "https://api.openai.com").unwrap();
    took(&chain, NODE, "openai", "z", State::Ready).unwrap();
    request_of(&chain, HARNESS, "openai", None, Delivery::Whole, None);
    assert_eq!(
        pending(&chain, NODE),
        [(1, "z".to_owned())],
        "a page of another provider's accounts on its node hides no call from it"
    );
}

#[test]
fn a_reorder_by_the_owners_group_sends_the_next_call_to_the_new_first() {
    let mut chain = chain();
    let group = owners_group(&mut chain);
    let vote = Origin::Program("valset".into());
    let named = ownership::Op::NameOwners { group };
    chain.submit(vote, ownership::PROGRAM, &named).unwrap();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, NODE),
        [(1, "a".to_owned())],
        "the first in order takes"
    );
    move_as(&chain, OWNER_KEY, "b", 0).unwrap();
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, OTHER),
        [(2, "b".to_owned())],
        "b comes first now"
    );
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
}

#[test]
fn replacing_the_only_account_leaves_its_waiting_calls_to_the_new_one() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    unmatched(&chain, "a");
    request(&chain, HARNESS, None, Delivery::Whole, None);
    assert_eq!(queued(&chain), [1]);
    add_as(&chain, OWNER_KEY, NODE, "a", BASE).unwrap();
    assert_eq!(queued(&chain), [1]);
    assert!(answers(&chain, HARNESS).is_empty());
    took(&chain, NODE, "anthropic", "a", State::Ready).unwrap();
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
}

#[test]
fn a_lost_node_that_was_the_last_route_ends_every_call_it_held() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask(&chain, HARNESS, None);
    request(&chain, HARNESS, None, Delivery::Whole, None);
    unplaced(&chain, NODE);
    lost(&chain, NODE).unwrap();
    assert!(queued(&chain).is_empty());
    assert_eq!(answers(&chain, HARNESS).len(), 2);
}

#[test]
fn a_node_lost_with_the_only_account_leaves_the_queued_calls_waiting_for_another() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    unmatched(&chain, "a");
    request(&chain, HARNESS, None, Delivery::Whole, None);
    unplaced(&chain, NODE);
    let nothing_left = lost(&chain, NODE).unwrap_err();
    assert_eq!(nothing_left.code, code::NOT_FOUND);
    assert_eq!(queued(&chain), [1]);
    assert!(answers(&chain, HARNESS).is_empty());
    say(&chain, OWNER_KEY, OTHER, "b");
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
}

#[test]
fn a_call_given_back_goes_to_another_account_and_never_again_to_the_one_that_gave_it_back() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    unmatched(&chain, "b");
    ask(&chain, HARNESS, None);
    chain.at(2, 50);
    node_says(&chain, NODE, &denied(&chain, 1, Some(10))).unwrap();
    assert_eq!(
        queued(&chain),
        [1],
        "a's reset passed, yet the call it gave back waits for b"
    );
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, NODE),
        [(2, "a".to_owned())],
        "a takes new calls"
    );
    took(&chain, OTHER, "anthropic", "b", State::Ready).unwrap();
    assert!(queued(&chain).is_empty());
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    assert_eq!(pending(&chain, NODE), [(2, "a".to_owned())]);
}

#[test]
fn a_call_given_back_fails_once_only_the_account_that_gave_it_back_is_unlimited() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    unmatched(&chain, "b");
    ask(&chain, HARNESS, None);
    chain.at(2, 50);
    let elapsed = denied(&chain, 1, Some(10));
    node_says(&chain, NODE, &elapsed).unwrap();
    assert_eq!(queued(&chain), [1]);
    let gone = State::Failed("the sealed account did not open".into());
    took(&chain, OTHER, "anthropic", "b", gone).unwrap();
    assert!(queued(&chain).is_empty());
    let [failed] = answers(&chain, HARNESS).try_into().unwrap();
    let why = failed.unwrap_err().message;
    assert!(why.contains("no other ready anthropic account"), "{why}");
    assert!(pending(&chain, NODE).is_empty());
}

fn unsent(chain: &MockChain, id: u64, gone: bool) -> Op {
    let why = "the sign-in server did not answer".into();
    on_attempt(chain, id, Report::Unsent { why, gone })
}

fn unreached(chain: &MockChain) -> Vec<(String, u64, String)> {
    let asked = Query::Unreached {
        page: PageRequest::first(10),
    };
    let Reply::Unreached(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Unreached answers Unreached");
    };
    (page.items.into_iter())
        .map(|row| (row.name, row.at, row.why))
        .collect()
}

#[test]
fn a_call_nothing_was_sent_for_goes_to_another_account_and_the_first_keeps_its_place_saying_why() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, None);
    chain.at(2, 50);
    node_says(&chain, NODE, &unsent(&chain, 1, false)).unwrap();
    assert!(pending(&chain, NODE).is_empty());
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    assert!(answers(&chain, HARNESS).is_empty(), "the call goes on");
    let why = "the sign-in server did not answer".to_owned();
    assert_eq!(unreached(&chain), [("a".to_owned(), 50, why)]);
    assert_eq!(limits(&chain), [None, None], "nothing was limited");
    ask(&chain, HARNESS, None);
    assert_eq!(
        pending(&chain, NODE),
        [(2, "a".to_owned())],
        "the next call finds out whether a is back"
    );
    chain.at(3, 60);
    let answered = Report::Answer(Answer::Output(answered_with(200)), evidence(Use::Completed));
    node_says(&chain, NODE, &on_attempt(&chain, 2, answered)).unwrap();
    assert!(unreached(&chain).is_empty());
}

#[test]
fn a_call_no_account_could_send_ends_saying_why_and_goes_round_no_more() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    node_says(&chain, NODE, &unsent(&chain, 1, false)).unwrap();
    chain.at(3, 0);
    node_says(&chain, OTHER, &unsent(&chain, 1, false)).unwrap();
    assert!(pending(&chain, NODE).is_empty());
    assert!(pending(&chain, OTHER).is_empty());
    assert!(queued(&chain).is_empty());
    let [failed] = answers(&chain, HARNESS).try_into().unwrap();
    let why = failed.unwrap_err().message;
    assert!(why.contains("the sign-in server did not answer"), "{why}");
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert_eq!(UNSENT.get(&ctx, &1).unwrap(), None);
}

#[test]
fn a_call_the_ready_accounts_passed_over_waits_for_the_one_being_checked_and_never_returns() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    say(&chain, OTHER_KEY, RIVAL, "c");
    unmatched(&chain, "c");
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    node_says(&chain, NODE, &unsent(&chain, 1, false)).unwrap();
    chain.at(3, 0);
    node_says(&chain, OTHER, &unsent(&chain, 1, false)).unwrap();
    assert_eq!(queued(&chain), [1]);
    took(&chain, RIVAL, "anthropic", "c", State::Ready).unwrap();
    assert_eq!(pending(&chain, RIVAL), [(1, "c".to_owned())]);
}

#[test]
fn an_account_its_node_holds_no_more_fails_until_it_is_added_again() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    node_says(&chain, NODE, &unsent(&chain, 1, true)).unwrap();
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    let why = "the sign-in server did not answer".to_owned();
    assert_eq!(held(&chain)[0].state, State::Failed(why));
    assert!(unreached(&chain).is_empty());
    ask(&chain, HARNESS, None);
    assert!(pending(&chain, NODE).is_empty());
    say(&chain, OWNER_KEY, NODE, "a");
    assert_eq!(held(&chain)[0].state, State::Ready);
    assert_eq!(order(&chain), ["b", "a"], "b took over from it");
}

fn kept_before(chain: &MockChain, provider: &str, name: &str, base: &str, owner: Option<u64>) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let key = (provider.to_owned(), name.to_owned());
    let before = Before {
        node: NODE.to_vec(),
        base: base.into(),
        kind: Kind::Grant,
        owner,
        state: State::Ready,
    };
    BEFORE.put(&ctx, &key, &before);
    ON_NODE.insert(&ctx, &(NODE.to_vec(), key.clone()));
    LIMITS.put(&ctx, &key, &100_000);
    USED.put(&ctx, &key, &1);
}

#[test]
fn an_upgrade_moves_the_accounts_kept_before_into_the_pool_under_their_bases_provider() {
    let chain = chain();
    let (owner, other) = (account_of(&chain, OWNER_KEY), account_of(&chain, OTHER_KEY));
    kept_before(&chain, "anthropic", "fabric", BASE, None);
    kept_before(&chain, &format!("anthropic.{other}"), "robin", BASE, None);
    let codex = "https://chatgpt.com/backend-api/codex";
    kept_before(&chain, "openai.18", "chatgpt", codex, Some(other));
    assert!(held(&chain).is_empty());
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let next = accounts_moved(&ctx, None, 1).unwrap();
    let named = |account: Account| (account.provider, account.name, account.owner);
    let moved: Vec<_> = held(&chain).into_iter().map(named).collect();
    assert_eq!(
        moved,
        [("anthropic".to_owned(), "fabric".to_owned(), owner)],
        "one a page; with no adder or own name, its node's owner added it"
    );
    assert_eq!(accounts_moved(&ctx, next, 3).unwrap(), None);
    let moved: Vec<_> = held(&chain).into_iter().map(named).collect();
    assert_eq!(
        moved,
        [
            ("anthropic".to_owned(), "fabric".to_owned(), owner),
            ("anthropic".to_owned(), "robin".to_owned(), other),
            ("openai".to_owned(), "chatgpt".to_owned(), other),
        ],
        "an own name's account stays its namer's, a named adder's stays theirs"
    );
    assert_eq!(on(&chain, NODE), ["fabric", "robin", "chatgpt"]);
    assert_eq!(
        limits(&chain),
        [Some(100_000), Some(100_000), Some(100_000)]
    );
}

#[test]
fn an_upgrade_leaves_an_account_whose_name_in_the_pool_is_anothers() {
    let chain = chain();
    add_as(&chain, OWNER_KEY, NODE, "team", BASE).unwrap();
    kept_before(&chain, "anthropic.39", "team", BASE, None);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert_eq!(accounts_moved(&ctx, None, 10).unwrap(), None);
    let left = ("anthropic.39".to_owned(), "team".to_owned());
    assert!(BEFORE.get(&ctx, &left).unwrap().is_some());
    assert_eq!(held(&chain).len(), 1);
}

#[test]
fn an_upgrade_numbers_the_calls_asked_before_attempts_so_their_node_ends_them() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask(&chain, HARNESS, None);
    let numbered = assignment(&chain, 1).unwrap();
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    ASSIGNMENTS.remove(&ctx, &1);
    assert_eq!(attempts::numbered(&ctx, None, 10).unwrap(), None);
    assert_eq!(assignment(&chain, 1).unwrap(), numbered);
    chain.at(2, 0);
    let answered = Report::Answer(Answer::Output(answered_with(200)), evidence(Use::Completed));
    node_says(&chain, NODE, &on_attempt(&chain, 1, answered)).unwrap();
    assert_eq!(answers(&chain, HARNESS).len(), 1);
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Add",
            "Remove",
            "-",
            "-",
            "Request",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "AskUsage",
            "-",
            "Withdraw",
            "Lost",
            "Opener",
            "Order",
            "-",
            "Rejoin",
            "AddMany",
            "Unroutable",
            "Register",
            "Label",
            "Checked",
            "Report",
            "Measured",
            "RequestFor",
            "-",
            "Hear",
            "-",
            "Renew",
            "Lapsed",
            "Holds",
            "CarryOn",
            "Ahead",
            "Hand",
            "OpenSignIn",
            "FinishSignIn",
            "ReportSignIn",
            "AddKey",
            "AskLogin",
            "ReportLogin",
            "OpenLanes",
            "Join",
            "Adapt",
        ]
    );
}

#[test]
fn query_and_reply_variants_only_append() {
    let tags = [
        "Accounts",
        "Node",
        "Sealed",
        "-",
        "-",
        "-",
        "Ready",
        "-",
        "-",
        "Usage",
        "Answerers",
        "Calls",
        "Opener",
        "Order",
        "Owners",
        "Availability",
        "Queued",
        "Status",
        "Limits",
        "AvailabilityFor",
        "Ways",
        "-",
        "DeliveringCalls",
        "Unreached",
        "WaysIn",
        "LinkGlances",
        "WaysHanded",
        "SignIns",
        "Login",
        "Panels",
        "Standstill",
        "Words",
        "LiveFeed",
        "MayHear",
        "SignIn",
        "InShort",
        "HowManyWait",
        "Adapters",
        "AdapterOf",
        "UnderWay",
    ];
    assert_eq!(describe::variants::<Query>(), tags);
    assert_eq!(describe::variants::<Reply>(), tags);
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

const OPENER: [u8; 32] = [5; 32];

fn opening() -> MockChain {
    chain_with(abi::encode(&Config {
        opener: Some(OPENER),
    }))
}

fn opener_of(chain: &MockChain) -> Option<[u8; 32]> {
    let Reply::Opener(key) = chain.query(PROGRAM, &Query::Opener).unwrap() else {
        panic!("Opener answers a key or none")
    };
    key
}

fn give(chain: &MockChain, from: &[u8], node: [u8; 32]) -> Result<(), ::program::Error> {
    let op = Op::Opener {
        node: node.to_vec(),
        key: OPENER,
        sealed: b"sealed to the node".to_vec(),
    };
    chain
        .submit(Origin::Signed(from.to_vec()), PROGRAM, &op)
        .map(drop)
}

fn given(chain: &MockChain, node: [u8; 32]) -> Option<SealedOpener> {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    OPENERS.get(&ctx, &node.to_vec()).unwrap()
}

#[test]
fn the_opener_is_the_key_models_params_name_and_none_while_they_name_none() {
    assert_eq!(opener_of(&chain()), None);
    assert_eq!(opener_of(&opening()), Some(OPENER));
}

#[test]
fn a_node_is_given_the_opener_by_its_owner_or_another_model_node_for_the_key_named_now() {
    let chain = opening();
    give(&chain, OWNER_KEY, NODE).unwrap();
    let kept = given(&chain, NODE).unwrap();
    assert_eq!(kept.key, OPENER, "the row names the key it was given for");
    assert_eq!(kept.sealed, b"sealed to the node".to_vec());
    give(&chain, &NODE, OTHER).unwrap();
    assert!(given(&chain, OTHER).is_some(), "a model node passes it on");
    give(&chain, &NODE, RIVAL).unwrap();
    assert!(given(&chain, RIVAL).is_some(), "to any node model runs on");
}

#[test]
fn no_one_else_gives_a_node_the_opener_nor_to_a_node_model_does_not_run_on() {
    let chain = opening();
    let refused = give(&chain, OTHER_KEY, NODE).unwrap_err();
    assert_eq!(
        refused.code,
        ::program::code::UNAUTHORIZED,
        "OTHER_KEY owns RIVAL, not NODE"
    );
    let refused = give(&chain, &NODE, NODE).unwrap_err();
    assert_eq!(
        refused.code,
        ::program::code::UNAUTHORIZED,
        "a node does not give itself the key"
    );
    unplaced(&chain, OTHER);
    let refused = give(&chain, &OTHER, RIVAL).unwrap_err();
    assert_eq!(
        refused.code,
        ::program::code::UNAUTHORIZED,
        "OTHER runs model no more"
    );
    let refused = give(&chain, &NODE, OTHER).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
    assert_eq!(given(&chain, OTHER), None);
}

#[test]
fn a_secret_for_another_key_than_the_one_named_now_is_refused() {
    let chain = opening();
    let op = Op::Opener {
        node: NODE.to_vec(),
        key: [9; 32],
        sealed: b"sealed to the node".to_vec(),
    };
    let refused = chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &op)
        .unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
    assert_eq!(given(&chain, NODE), None);
}

#[test]
fn with_no_opener_named_no_node_is_given_one() {
    let chain = chain();
    let refused = give(&chain, OWNER_KEY, NODE).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
    assert_eq!(given(&chain, NODE), None);
}

fn draw(chain: &MockChain, node: [u8; 32], key: [u8; 32]) -> Result<(), ::program::Error> {
    let op = Op::Opener {
        node: node.to_vec(),
        key,
        sealed: b"sealed to the node".to_vec(),
    };
    chain
        .submit(Origin::Signed(node.to_vec()), PROGRAM, &op)
        .map(drop)
}

#[test]
fn the_first_model_node_draws_the_opener_and_no_other_draws_while_a_model_node_holds_it() {
    let chain = chain();
    draw(&chain, NODE, OPENER).unwrap();
    assert_eq!(opener_of(&chain), Some(OPENER));
    assert_eq!(given(&chain, NODE).unwrap().key, OPENER);
    let refused = draw(&chain, OTHER, [9; 32]).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
    let refused = draw(&chain, OTHER, OPENER).unwrap_err();
    assert_eq!(refused.code, ::program::code::UNAUTHORIZED);
    give(&chain, &NODE, OTHER).unwrap();
    unplaced(&chain, OTHER);
    assert_eq!(opener_of(&chain), Some(OPENER));
}

#[test]
fn a_node_draws_a_new_opener_once_no_model_node_holds_the_drawn_one() {
    let chain = chain();
    draw(&chain, OTHER, OPENER).unwrap();
    unplaced(&chain, OTHER);
    let refused = draw(&chain, OTHER, [9; 32]).unwrap_err();
    assert_eq!(refused.code, ::program::code::WRONG_STATE);
    draw(&chain, NODE, [9; 32]).unwrap();
    assert_eq!(opener_of(&chain), Some([9; 32]));
    unplaced(&chain, NODE);
    placed_by_the_vote(&chain, &OTHER);
    assert_eq!(given(&chain, OTHER).unwrap().key, OPENER);
    draw(&chain, OTHER, [8; 32]).unwrap();
    assert_eq!(opener_of(&chain), Some([8; 32]));
    assert_eq!(given(&chain, OTHER).unwrap().key, [8; 32]);
}

fn answerers(chain: &MockChain) -> Vec<Vec<u8>> {
    let asked = Query::Answerers {
        page: PageRequest {
            after: None,
            limit: None,
        },
    };
    let Reply::Answerers(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Answerers answers a page of nodes")
    };
    page.items
}

#[test]
fn the_nodes_that_answer_hold_an_account_and_still_run_model_each_once() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "team");
    say(&chain, OWNER_KEY, NODE, "far");
    say(&chain, OWNER_KEY, OTHER, "other");
    let mut both = vec![NODE.to_vec(), OTHER.to_vec()];
    both.sort();
    assert_eq!(answerers(&chain), both, "RIVAL holds no account");
    let asked = halo::Query::Placements {
        node: OTHER.to_vec(),
        after: None,
        limit: None,
    };
    let halo::Reply::Placements { placements, .. } = chain.query(halo::PROGRAM, &asked).unwrap()
    else {
        panic!("Placements answers the node's slots")
    };
    for slot in placements
        .into_iter()
        .filter(|slot| slot.program == PROGRAM)
    {
        let unplace = halo::Op::Unplace { id: slot.id };
        chain
            .submit(Origin::Signed(OTHER.to_vec()), halo::PROGRAM, &unplace)
            .unwrap();
    }
    assert_eq!(
        answerers(&chain),
        [NODE.to_vec()],
        "a node model no longer runs on keeps its account rows but answers no call"
    );
}

#[test]
fn a_limit_its_provider_named_is_kept_with_its_refusal_until_the_refusal_ends() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, None);
    chain.at(2, 0);
    let limit = Limit {
        item: Some("seven_day".into()),
        said: "the model answered 429, rate_limit_error: limited".into(),
    };
    let named = Report::LimitedBy {
        until: Some(100_000),
        limit: limit.clone(),
        evidence: Evidence::default(),
    };
    node_says(&chain, NODE, &on_attempt(&chain, 1, named)).unwrap();
    let rows = |chain: &MockChain| {
        let asked = Query::Limits {
            page: crate::PageRequest {
                after: None,
                limit: None,
            },
        };
        let Reply::Limits(page) = chain.query(PROGRAM, &asked).unwrap() else {
            panic!("Limits answers limits");
        };
        let rows = page.items.into_iter();
        rows.map(|row| (row.name, row.until, row.limit))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        rows(&chain),
        [
            ("a".to_owned(), Some(100_000), Some(limit)),
            ("b".to_owned(), None, None)
        ]
    );
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    chain.at(3, 100_000);
    assert_eq!(
        rows(&chain),
        [("a".to_owned(), None, None), ("b".to_owned(), None, None)]
    );
}

#[test]
fn anyone_opens_models_own_lanes_and_asking_again_leaves_them_listed() {
    let chain = chain();
    for _ in 0..2 {
        chain
            .submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &Op::OpenLanes)
            .unwrap();
    }
    for name in contract::lanes(PROGRAM) {
        let asked = halo::Query::Lane { name: name.clone() };
        let listed: halo::Reply = chain.query(halo::PROGRAM, &asked).unwrap();
        let halo::Reply::Lane(Some(lane)) = listed else {
            panic!("{name} is not listed: {listed:?}");
        };
        assert_eq!(lane.cap, halo::Class::Client, "{name}");
    }
}

#[test]
fn an_image_call_goes_only_to_a_provider_that_draws() {
    let chain = chain();
    let add = |node: [u8; 32], provider: &str, base: &str| {
        let add = Op::Add {
            node: node.to_vec(),
            name: "team".into(),
            base: base.into(),
            kind: Kind::Key,
            sealed: b"sealed".to_vec(),
        };
        chain
            .submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &add)
            .unwrap();
        took(&chain, node, provider, "team", State::Ready).unwrap();
    };
    let drawing = |provider: &str| {
        let ask = Query::AvailabilityFor {
            provider: provider.into(),
            capability: Capability::Image,
            usage: UsageCheck::Known,
        };
        let Reply::AvailabilityFor(availability) = chain.query(PROGRAM, &ask).unwrap() else {
            panic!("AvailabilityFor answers AvailabilityFor");
        };
        availability
    };
    let ask_image = |provider: &str| Op::RequestFor {
        provider: provider.into(),
        capability: Capability::Image,
        head: Head {
            method: Method::Post,
            target: "/turn".into(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery: Delivery::Whole,
    };
    add(NODE, "anthropic", BASE);
    let undrawn = drawing("anthropic");
    assert!(matches!(undrawn, Availability::Unavailable(_)));
    chain
        .submit(
            Origin::Signed(OWNER_KEY.to_vec()),
            HARNESS,
            &Fake::Call(ask_image("anthropic")),
        )
        .unwrap();
    assert!(answers(&chain, HARNESS).last().unwrap().is_err());

    add(OTHER, "google", GOOGLE);
    assert_eq!(drawing("google"), Availability::Available(1));
    chain
        .submit(
            Origin::Signed(OWNER_KEY.to_vec()),
            HARNESS,
            &Fake::Call(ask_image("google")),
        )
        .unwrap();
    assert_eq!(pending(&chain, OTHER), [(1, "team".to_owned())]);
}

#[test]
fn a_page_of_waiting_image_calls_leaves_a_plain_call_its_turn_in_the_same_sweep() {
    let chain = chain();
    let provider = "google";
    let add = Op::Add {
        node: NODE.to_vec(),
        name: "team".into(),
        base: GOOGLE.into(),
        kind: Kind::Key,
        sealed: b"sealed".to_vec(),
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), PROGRAM, &add)
        .unwrap();

    let ask_image = Op::RequestFor {
        provider: provider.into(),
        capability: Capability::Image,
        head: Head {
            method: Method::Post,
            target: "/turn".into(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery: Delivery::Whole,
    };
    for _ in 0..MAX_PAGE {
        chain
            .submit(
                Origin::Signed(OWNER_KEY.to_vec()),
                HARNESS,
                &Fake::Call(ask_image.clone()),
            )
            .unwrap();
    }
    request_of(&chain, HARNESS, provider, None, Delivery::Whole, None);
    assert!(pending(&chain, NODE).is_empty());

    took(&chain, NODE, provider, "team", State::Ready).unwrap();
    let text_id = u64::from(MAX_PAGE) + 1;
    for id in 1..=text_id {
        assert!(assignment(&chain, id).is_some(), "call {id} waits still");
    }
}

#[test]
fn an_upgrade_walks_every_move_over_what_an_earlier_build_kept() {
    let chain = chain();
    kept_before(&chain, "anthropic", "fabric", BASE, None);
    let told_together = Observations {
        revision: 3,
        periods: vec![Observation {
            window: availability::window("five_hour", 10_000, 50),
            source: OriginOfReading::Direct,
            at: 1,
            revision: 2,
            disputed: false,
            restricts: false,
        }],
        successful_uses: 7,
        ..Observations::default()
    };
    {
        let key = ("anthropic".into(), "fabric".into());
        let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
        readings::rows::TOGETHER.put(&ctx, &key, &told_together);
    }
    moves::walked(
        || chain.host(PROGRAM).exec(chain.env(PROGRAM)),
        crate::upgrade::MOVES,
    );
    let held = held(&chain);
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].name, "fabric");
    let status = availability::status_row(&chain);
    assert_eq!(status.observations, told_together);
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    assert!(USED.all(&ctx).unwrap().is_empty());
}

#[test]
fn the_group_the_vote_named_here_before_orders_until_it_names_the_networks_owners() {
    let mut chain = chain();
    let group = owners_group(&mut chain);
    say(&chain, OWNER_KEY, NODE, "b");
    say(&chain, OTHER_KEY, RIVAL, "a");
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    OWNERS.put(&ctx, &group);
    let owners = || {
        chain
            .query::<Query, Reply>(PROGRAM, &Query::Owners)
            .unwrap()
    };
    assert_eq!(owners(), Reply::Owners(Some(group)));
    move_as(&chain, OWNER_KEY, "a", 0).unwrap();
    assert_eq!(order(&chain), ["a", "b"]);
    let others = ownership::Op::CreateGroup {
        name: "others".into(),
        manager: ownership::Party::Account(account_of(&chain, OTHER_KEY)),
        members: vec![account_of(&chain, OTHER_KEY)],
    };
    let other = Origin::Signed(OTHER_KEY.to_vec());
    let made = chain.submit(other, ownership::PROGRAM, &others).unwrap();
    let group: u64 = abi::decode(&made).unwrap();
    let named = ownership::Op::NameOwners { group };
    let vote = Origin::Program("valset".into());
    chain.submit(vote, ownership::PROGRAM, &named).unwrap();
    assert_eq!(owners(), Reply::Owners(Some(group)));
    assert!(move_as(&chain, OWNER_KEY, "b", 0).is_err());
    move_as(&chain, OTHER_KEY, "b", 0).unwrap();
}
