//! The model extension on a MockChain: an account any account adds to a node model runs on, waiting
//! sealed until its node says it ready and moved by its adder; a call named to its preferred ready
//! account's node and answered there, a limited or refused account handed past, none ready failing.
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
    async fn execute(ctx: Ctx, Fake::Call(op): Fake) -> Result<(), Error> {
        let answer = ctx.call_raw(PROGRAM, abi::encode(&op)).await;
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
    founded(|owner| {
        abi::encode(&Config {
            holders: vec![("anthropic".into(), owner)],
        })
    })
}

fn founded(params: impl Fn(AccountNumber) -> Vec<u8>) -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat_awaiting::<Model>(PROGRAM);
    chain.seat_awaiting::<Caller>(HARNESS);
    chain.seat_awaiting::<Caller>(STRANGER);
    let owner = user(&chain, OWNER_KEY, "Owner");
    let other = user(&chain, OTHER_KEY, "Other");
    chain.seat::<Programs>(programs::PROGRAM);
    holding(&chain, params(owner));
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
        placed_by_the_vote(&chain, &node);
    }
    chain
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

fn code() -> Vec<u8> {
    let name = b"ducktape.build";
    let mut body = vec![name.len() as u8];
    body.extend(name);
    let mut code = MODULE.to_vec();
    code.extend([1, 1, 0, CUSTOM, body.len() as u8]);
    code.extend(body);
    code
}

fn holding(chain: &MockChain, params: Vec<u8>) {
    let entry = |program: &str, params: Vec<u8>| Entry {
        program: program.into(),
        code: chain.put_blob(programs::CODE_KIND, code()).unwrap(),
        params,
    };
    let genesis = Genesis {
        programs: vec![entry(PROGRAM, params), entry("valset", Vec::new())],
        views: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        namespaces: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
}

const BASE: &str = "https://api.anthropic.com";

fn ask(chain: &MockChain, from: &str, prefer: Option<&str>) {
    ask_delivered(chain, from, prefer, Delivery::Whole);
}

fn ask_delivered(chain: &MockChain, from: &str, prefer: Option<&str>, delivery: Delivery) {
    let op = Op::Request {
        provider: "anthropic".into(),
        prefer: prefer.map(str::to_owned),
        head: Head {
            method: Method::Post,
            target: "/turn".into(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery,
        wait: None,
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), from, &Fake::Call(op))
        .unwrap();
}

fn pending(chain: &MockChain, node: [u8; 32]) -> Vec<(u64, String)> {
    let asked = Query::Pending {
        node: node.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Pending(page) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Pending answers Pending");
    };
    (page.items.iter())
        .map(|row| (row.id, ask_of(row).unwrap().account))
        .collect()
}

fn node_says(chain: &MockChain, node: [u8; 32], op: &Op) -> Result<Vec<u8>, Error> {
    chain.submit(Origin::Signed(node.to_vec()), PROGRAM, op)
}

fn answers(chain: &MockChain, from: &str) -> Answers {
    chain.query(from, &()).unwrap()
}

fn add_as(
    chain: &MockChain,
    key: &[u8],
    node: [u8; 32],
    provider: &str,
    name: &str,
    base: &str,
) -> Result<Vec<u8>, Error> {
    let op = Op::Add {
        node: node.to_vec(),
        provider: provider.into(),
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
    let op = Op::Account {
        provider: provider.into(),
        name: name.into(),
        state,
    };
    node_says(chain, node, &op)
}

fn say(chain: &MockChain, key: &[u8], node: [u8; 32], name: &str) {
    add_as(chain, key, node, "anthropic", name, BASE).unwrap();
    took(chain, node, "anthropic", name, State::Ready).unwrap();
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

#[test]
fn an_account_waits_sealed_until_its_node_alone_says_it_ready_and_its_adder_moves_it() {
    let chain = chain();
    add_as(&chain, OWNER_KEY, NODE, "anthropic", "team", BASE).unwrap();
    let [added] = held(&chain).try_into().unwrap();
    assert_eq!((added.state.clone(), added.owner), (State::Waiting, None));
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
    add_as(&chain, OWNER_KEY, OTHER, "anthropic", "team", BASE).unwrap();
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
fn any_account_adds_to_a_node_model_runs_on_and_moves_or_removes_only_its_own() {
    let chain = chain();
    let (owner, other) = (account_of(&chain, OWNER_KEY), account_of(&chain, OTHER_KEY));
    add_as(&chain, OWNER_KEY, NODE, "anthropic", "team", BASE).unwrap();
    add_as(&chain, OTHER_KEY, NODE, "anthropic", "mine", BASE).unwrap();
    add_as(
        &chain,
        OTHER_KEY,
        NODE,
        "openai",
        "far",
        "https://other.example",
    )
    .unwrap();
    let owners: Vec<(String, Option<u64>)> = (held(&chain).into_iter())
        .map(|account| (account.name, account.owner))
        .collect();
    assert_eq!(
        owners,
        [
            ("mine".to_owned(), Some(other)),
            ("team".to_owned(), None),
            ("far".to_owned(), Some(other))
        ]
    );
    let taken = add_as(&chain, OTHER_KEY, RIVAL, "anthropic", "team", BASE).unwrap_err();
    assert_eq!(
        taken.code,
        code::ALREADY_EXISTS,
        "another account's account is not added again by a stranger"
    );
    let not_theirs = remove_as(&chain, OTHER_KEY, "anthropic", "team").unwrap_err();
    assert_eq!(not_theirs.code, code::UNAUTHORIZED);
    add_as(&chain, OTHER_KEY, RIVAL, "anthropic", "mine", BASE).unwrap();
    assert_eq!(on(&chain, RIVAL), ["mine"]);
    assert_eq!(on(&chain, NODE), ["team", "far"]);
    add_as(&chain, OTHER_KEY, NODE, "anthropic", "mine", BASE).unwrap();
    assert!(
        on(&chain, RIVAL).is_empty(),
        "an account on its adder's own node moves again"
    );
    let own = format!("anthropic.{other}");
    add_as(&chain, OTHER_KEY, NODE, &own, "solo", "https://any.example").unwrap();
    let not_its = format!("anthropic.{owner}");
    let squatted = add_as(&chain, OTHER_KEY, NODE, &not_its, "x", BASE).unwrap_err();
    assert_eq!(squatted.code, code::UNAUTHORIZED);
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
    let idle = add_as(&chain, OTHER_KEY, unplaced, "anthropic", "y", BASE).unwrap_err();
    assert!(idle.message.contains("not placed"), "{}", idle.message);
    remove_as(&chain, OTHER_KEY, &own, "solo").unwrap();
    remove_as(&chain, OTHER_KEY, "openai", "far").unwrap();
    remove_as(&chain, OWNER_KEY, "anthropic", "mine").unwrap();
    let names: Vec<String> = held(&chain)
        .into_iter()
        .map(|account| account.name)
        .collect();
    assert_eq!(names, ["team"]);
}

#[test]
fn a_call_goes_to_its_preferred_ready_accounts_node_which_answers_the_program_that_asked() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    add_as(&chain, OWNER_KEY, OTHER, "anthropic", "b", BASE).unwrap();
    ask(&chain, HARNESS, Some("b"));
    assert_eq!(
        pending(&chain, NODE),
        [(1, "a".to_owned())],
        "b waits for its node"
    );
    took(&chain, OTHER, "anthropic", "b", State::Ready).unwrap();
    ask(&chain, HARNESS, Some("b"));
    assert_eq!(pending(&chain, OTHER), [(2, "b".to_owned())]);
    chain.at(2, 0);
    let done = Op::Answer {
        id: 2,
        answer: Answer::Output(b"turned".to_vec()),
    };
    assert_eq!(
        node_says(&chain, NODE, &done).unwrap_err().code,
        code::UNAUTHORIZED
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
fn a_limited_account_is_handed_past_and_with_none_unlimited_the_soonest_limited_takes_the_call() {
    let chain = chain();
    ask(&chain, HARNESS, None);
    let [none_held] = answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(none_held.unwrap_err().code, code::NOT_FOUND);
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, Some("a"));
    chain.at(2, 0);
    node_says(
        &chain,
        NODE,
        &Op::Limited {
            id: 1,
            until: Some(100_000),
        },
    )
    .unwrap();
    assert!(pending(&chain, NODE).is_empty());
    assert_eq!(pending(&chain, OTHER), [(1, "b".to_owned())]);
    chain.at(3, 0);
    node_says(&chain, OTHER, &Op::Limited { id: 1, until: None }).unwrap();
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
    ask(&chain, HARNESS, Some("b"));
    assert_eq!(pending(&chain, OTHER), [(4, "b".to_owned())]);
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
    let limited_until = |id, until| Op::Limited {
        id,
        until: Some(until),
    };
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
        "none is unlimited: b's limit ends first, whatever the preference"
    );
}

#[test]
fn a_2xx_from_the_provider_clears_its_accounts_limit_whole_or_streamed_and_no_other_answer_does() {
    let chain = chain();
    both_limited_and_the_soonest_asked(&chain);
    chain.at(4, 0);
    let whole = |id, status| Op::Answer {
        id,
        answer: Answer::Output(answered_with(status)),
    };
    node_says(&chain, OTHER, &whole(2, 500)).unwrap();
    assert_eq!(limits(&chain), [Some(200_000), Some(100_000)]);
    ask(&chain, HARNESS, None);
    assert_eq!(pending(&chain, OTHER), [(3, "b".to_owned())]);
    chain.at(5, 0);
    node_says(&chain, OTHER, &whole(3, 200)).unwrap();
    assert_eq!(limits(&chain), [Some(200_000), None]);
    assert_eq!(ready_count(&chain), Reply::Ready(1));
    ask(&chain, HARNESS, None);
    assert_eq!(pending(&chain, OTHER), [(4, "b".to_owned())]);
    chain.at(6, 0);
    let limited = Op::Limited {
        id: 4,
        until: Some(300_000),
    };
    node_says(&chain, OTHER, &limited).unwrap();
    assert_eq!(limits(&chain), [Some(200_000), Some(300_000)]);
    let streamed = Delivery::Events {
        deliver: b"heard".to_vec(),
    };
    ask_delivered(&chain, HARNESS, None, streamed);
    assert_eq!(pending(&chain, NODE), [(5, "a".to_owned())]);
    chain.at(7, 0);
    let ended = Op::End {
        id: 5,
        events: 0,
        end: End::Complete(answered_with(200)),
    };
    node_says(&chain, NODE, &ended).unwrap();
    assert_eq!(limits(&chain), [None, Some(300_000)]);
    let [_, failed_whole, turned, _, streamed_answer] =
        answers(&chain, HARNESS).try_into().unwrap();
    assert_eq!(failed_whole.unwrap(), answered_with(500));
    assert_eq!(turned.unwrap(), answered_with(200));
    assert_eq!(streamed_answer.unwrap(), answered_with(200));
}

#[test]
fn a_429_on_the_soonest_limited_account_limits_it_again_and_fails_the_call() {
    let chain = chain();
    both_limited_and_the_soonest_asked(&chain);
    chain.at(4, 0);
    let limited = Op::Limited {
        id: 2,
        until: Some(150_000),
    };
    node_says(&chain, OTHER, &limited).unwrap();
    let [_, failed] = answers(&chain, HARNESS).try_into().unwrap();
    assert!(failed.unwrap_err().message.contains(LIMITED));
    assert!(
        pending(&chain, NODE).is_empty(),
        "a handed-on call goes to no limited account"
    );
    assert_eq!(limits(&chain), [Some(200_000), Some(150_000)]);
}

fn account_of(chain: &MockChain, key: &[u8]) -> u64 {
    let asked = identity::Query::OfKey { key: key.to_vec() };
    let identity::Reply::Number(Some(number)) = chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!("the key acts as an account")
    };
    number
}

fn holder(chain: &MockChain, provider: &str) -> Option<u64> {
    let asked = Query::Provider {
        name: provider.into(),
    };
    let Reply::Provider(holder) = chain.query(PROGRAM, &asked).unwrap() else {
        panic!("Provider answers Provider");
    };
    holder
}

#[test]
fn a_providers_holder_is_its_params_name_whoever_adds_to_it() {
    let chain = chain();
    let (owner, other) = (account_of(&chain, OWNER_KEY), account_of(&chain, OTHER_KEY));
    assert_eq!(holder(&chain, "anthropic"), Some(owner));
    assert_eq!(holder(&chain, "openai"), None);
    add_as(&chain, OTHER_KEY, RIVAL, "anthropic", "rival", BASE).unwrap();
    add_as(&chain, OTHER_KEY, RIVAL, "openai", "rival", BASE).unwrap();
    assert_eq!(
        holder(&chain, "anthropic"),
        Some(owner),
        "adding takes no name"
    );
    assert_eq!(holder(&chain, "openai"), None);
    let own = format!("anthropic.{other}");
    add_as(&chain, OTHER_KEY, RIVAL, &own, "mine", BASE).unwrap();
    assert_eq!(holder(&chain, &own), Some(other));
}

#[test]
fn founded_with_empty_params_no_provider_is_held_and_any_account_still_adds() {
    let chain = founded(|_| Vec::new());
    let other = account_of(&chain, OTHER_KEY);
    assert_eq!(holder(&chain, "anthropic"), None);
    add_as(&chain, OTHER_KEY, RIVAL, "anthropic", "rival", BASE).unwrap();
    let own = format!("anthropic.{other}");
    add_as(&chain, OTHER_KEY, RIVAL, &own, "mine", BASE).unwrap();
    assert_eq!(holder(&chain, &own), Some(other));
}

const FOUNDER_KEY: &[u8] = b"founder-key";

#[test]
fn a_provider_no_params_name_is_held_by_the_networks_founder() {
    let chain = founded(|_| Vec::new());
    assert_eq!(holder(&chain, "anthropic"), None);
    let founder = identity::Founder {
        scheme: ::program::Scheme::Ed25519,
        key: FOUNDER_KEY.to_vec(),
    };
    let genesis = identity::Genesis {
        founder: Some(founder),
    };
    chain.init(identity::PROGRAM, &genesis).unwrap();
    let founder = account_of(&chain, FOUNDER_KEY);
    assert_eq!(holder(&chain, "anthropic"), Some(founder));
    assert_eq!(holder(&chain, "openai"), Some(founder));
    let other = account_of(&chain, OTHER_KEY);
    let own = format!("anthropic.{other}");
    assert_eq!(holder(&chain, &own), Some(other));
}

#[test]
fn a_refused_account_lapses_and_its_call_goes_to_another_ready_account_or_fails_with_none_ready() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    say(&chain, OWNER_KEY, OTHER, "b");
    ask(&chain, HARNESS, Some("a"));
    chain.at(2, 0);
    let refused = |why: &str| Op::Refused {
        id: 1,
        why: why.to_owned(),
    };
    let elsewhere = node_says(&chain, OTHER, &refused("not its call")).unwrap_err();
    assert_eq!(elsewhere.code, code::UNAUTHORIZED);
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
    let asked = Query::Ready {
        provider: "anthropic".into(),
    };
    let none_ready: Reply = chain.query(PROGRAM, &asked).unwrap();
    assert_eq!(none_ready, Reply::Ready(0));
    say(&chain, OWNER_KEY, NODE, "a");
    let signed_in_again: Reply = chain.query(PROGRAM, &asked).unwrap();
    assert_eq!(signed_in_again, Reply::Ready(1));
}

#[test]
fn a_refusal_from_the_node_an_account_moved_off_hands_its_call_on_and_leaves_the_account_be() {
    let chain = chain();
    say(&chain, OWNER_KEY, NODE, "a");
    ask(&chain, HARNESS, Some("a"));
    assert_eq!(pending(&chain, NODE), [(1, "a".to_owned())]);
    say(&chain, OWNER_KEY, OTHER, "a");
    chain.at(2, 0);
    let refused = Op::Refused {
        id: 1,
        why: "the token URL answered 400".to_owned(),
    };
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
