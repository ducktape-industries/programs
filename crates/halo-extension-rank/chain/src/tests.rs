//! The rank extension on a MockChain: anyone adds a ranker to a node rank is placed on, its node
//! says it ready, and an ask goes to the first ready one whose node's slot takes its params' labels,
//! to the node with the fewest asks open, and past one that left; old offers migrate into the pool.
use ::program::{
    Awaiting, Ctx, Error, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, code,
};
use borsh::{BorshDeserialize, BorshSerialize};
use store::Item as Cell;

use ::identity;
use identity_contract::AccountNumber;

use crate::*;

const NODE: [u8; 32] = [7; 32];
const UNPLACED: [u8; 32] = [3; 32];
const OWNER_KEY: &[u8] = b"owner-key";
const OTHER_KEY: &[u8] = b"other-key";
const ASKER: &str = "asker";
const TRUSTED: &str = "trusted";
const JEV: &str = "https://jev.example/v1/systemone";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
struct Asks(Op);

type Answers = Vec<Result<Vec<u8>, Error>>;

const ANSWERS: Cell<Answers> = Cell::new("answers");

struct Asker;

impl Program for Asker {
    const NAME: &'static str = ASKER;
    type Op = Asks;
    type Query = ();
    type Reply = Answers;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Answers, Error> {
        Ok(ANSWERS.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Asker {
    async fn execute(ctx: Ctx, Asks(op): Asks) -> Result<(), Error> {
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

fn world() -> MockChain {
    founded(false)
}

fn founded(trust: bool) -> MockChain {
    let mut chain = MockChain::founded(MockHost::roles());
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<::scheduler::Scheduler>(::scheduler::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<HoldsEveryBlobAsCode>("blobs");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<programs::Programs>(programs::PROGRAM);
    chain.seat_awaiting::<Rank>(PROGRAM);
    chain.seat_awaiting::<Asker>(ASKER);
    let owner = user(&chain, OWNER_KEY, "Owner");
    user(&chain, OTHER_KEY, "Other");
    let labels = match trust {
        true => vec![TRUSTED.to_owned()],
        false => Vec::new(),
    };
    let endpoints = vec![JEV.to_owned()];
    listed(&chain, abi::encode(&Config { labels, endpoints }));
    for node in [NODE, UNPLACED] {
        let register = halo::Op::Register { owner };
        chain
            .submit(Origin::Signed(node.to_vec()), halo::PROGRAM, &register)
            .unwrap();
        let claim = halo::Op::Claim {
            node: node.to_vec(),
        };
        chain
            .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &claim)
            .unwrap();
        let attach = halo::Op::Attach {
            node: node.to_vec(),
            attached: true,
        };
        chain
            .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &attach)
            .unwrap();
    }
    placed_by_the_vote(&chain, &NODE);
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

fn ranker(name: &str) -> Ranker {
    Ranker {
        name: name.into(),
        url: JEV.into(),
        model: "jev-latest".into(),
        sealed: vec![1, 2, 3],
    }
}

fn add(chain: &MockChain, key: &[u8], node: [u8; 32], name: &str) -> Result<Vec<u8>, Error> {
    let made = ranker(name);
    let add = Op::Add {
        node: node.to_vec(),
        name: made.name,
        url: made.url,
        model: made.model,
        sealed: made.sealed,
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &add)
}

fn seal(chain: &MockChain) -> [u8; 32] {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    ctx.sha256(ranker("any").sealed)
}

fn said(chain: &MockChain, signer: [u8; 32], name: &str, state: State) -> Result<Vec<u8>, Error> {
    let said = Op::Ranker {
        name: name.into(),
        seal: seal(chain),
        state,
    };
    chain.submit(Origin::Signed(signer.to_vec()), PROGRAM, &said)
}

fn ready(chain: &MockChain, key: &[u8], node: [u8; 32], name: &str) {
    add(chain, key, node, name).unwrap();
    said(chain, node, name, State::Ready).unwrap();
}

fn remove(chain: &MockChain, key: &[u8], name: &str) -> Result<Vec<u8>, Error> {
    let remove = Op::Remove { name: name.into() };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &remove)
}

fn item(id: u64, status: &str) -> Item {
    Item {
        id,
        title: format!("job {id}"),
        status: status.into(),
        note: String::new(),
    }
}

fn ask(ranker: Option<&str>, items: Vec<Item>) -> Ask {
    Ask {
        question: "which job moves rank onto halo?".into(),
        limit: 2,
        ranker: ranker.map(str::to_owned),
        skip_status: Some(vec!["Done".into()]),
        items,
    }
}

fn asked(chain: &MockChain, ask: Ask) -> Option<Result<Vec<u8>, Error>> {
    let rank = Op::Rank { ask, wait: None };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), ASKER, &Asks(rank))
        .unwrap();
    let answers: Answers = chain.query(ASKER, &()).unwrap();
    answers.last().cloned()
}

fn refusal(chain: &MockChain, ask: Ask) -> String {
    asked(chain, ask).unwrap().unwrap_err().message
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

fn pool(chain: &MockChain) -> Vec<Pooled> {
    let query = Query::Pool {
        page: PageRequest::first(10),
    };
    let Reply::Pool(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Pool answers a page")
    };
    page.items
}

fn on(chain: &MockChain, node: [u8; 32]) -> Vec<String> {
    let query = Query::Node {
        node: node.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Node(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Node answers a page")
    };
    page.items.into_iter().map(|pooled| pooled.name).collect()
}

#[test]
fn an_ask_waits_on_the_node_of_the_first_ready_ranker_without_its_skipped_items_until_it_answers() {
    let chain = world();
    add(&chain, OTHER_KEY, NODE, "a-waiting").unwrap();
    ready(&chain, OTHER_KEY, NODE, "jev");
    ready(&chain, OWNER_KEY, NODE, "other");
    let items = vec![item(1, " done "), item(2, "working"), item(3, "")];
    assert!(asked(&chain, ask(None, items)).is_none());
    let [row] = pending(&chain).try_into().unwrap();
    assert_eq!(row.requester, ASKER);
    let handed: Asked = abi::decode(&row.ask).unwrap();
    let ids: Vec<u64> = handed.items.iter().map(|item| item.id).collect();
    assert_eq!(ids, [2, 3]);
    assert_eq!(
        handed.ranker,
        ranker("jev"),
        "the first ready ranker by name, whoever added it"
    );
    assert_eq!(handed.limit, 2);
    let ranked = Ranked {
        ranked: vec![Scored {
            id: 2,
            title: "job 2".into(),
            status: "working".into(),
            p: 0.9,
        }],
        of: 2,
        text: "the 1 of 2 items jev finds most relevant:\n2 · job 2 · working · 0.90".into(),
    };
    let answer = Op::Answer {
        id: row.id,
        answer: Answer::Output(abi::encode(&ranked)),
    };
    chain.at(2, 0);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &answer)
        .unwrap();
    let answered = asked_answer(&chain);
    assert_eq!(abi::decode::<Ranked>(&answered).unwrap(), ranked);
    assert!(pending(&chain).is_empty());
}

fn asked_answer(chain: &MockChain) -> Vec<u8> {
    let [answered]: [_; 1] = chain
        .query::<_, Answers>(ASKER, &())
        .unwrap()
        .try_into()
        .unwrap();
    answered.unwrap()
}

#[test]
fn a_ranker_not_ready_and_a_malformed_ask_are_refused_and_queue_nothing() {
    let chain = world();
    let one = || vec![item(1, "working")];
    add(&chain, OWNER_KEY, NODE, "jev").unwrap();
    assert_eq!(
        refusal(&chain, ask(Some("jev"), one())),
        "ranker jev is not ready on a node whose rank slot's terms take this ask"
    );
    assert_eq!(
        refusal(&chain, ask(None, one())),
        "no ranker is ready on a node whose rank slot's terms take this ask"
    );
    said(&chain, NODE, "jev", State::Failed("no key".into())).unwrap();
    assert_eq!(
        refusal(&chain, ask(None, one())),
        "no ranker is ready on a node whose rank slot's terms take this ask"
    );
    said(&chain, NODE, "jev", State::Ready).unwrap();
    assert_eq!(
        refusal(&chain, ask(Some("other"), one())),
        "ranker other is not ready on a node whose rank slot's terms take this ask"
    );
    let mut blank = ask(None, one());
    blank.question = " ".into();
    assert_eq!(refusal(&chain, blank), "question is empty");
    let mut zero = ask(None, one());
    zero.limit = 0;
    assert_eq!(
        refusal(&chain, zero),
        "limit is 0; ask for at least one item"
    );
    assert_eq!(refusal(&chain, ask(None, Vec::new())), "items is empty");
    let twice = vec![item(7, "a"), item(7, "b")];
    assert_eq!(refusal(&chain, ask(None, twice)), "item 7 appears twice");
    let done = vec![item(1, "DONE")];
    assert_eq!(
        refusal(&chain, ask(None, done)),
        "every item's status is one skip_status skips"
    );
    let direct = Op::Rank {
        ask: ask(None, one()),
        wait: None,
    };
    assert!(
        chain
            .submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &direct)
            .is_err()
    );
    assert!(pending(&chain).is_empty());
}

#[test]
fn anyone_adds_a_ranker_to_a_node_rank_runs_on_and_its_adder_alone_moves_or_removes_it() {
    let chain = world();
    let unplaced = add(&chain, OTHER_KEY, UNPLACED, "jev").unwrap_err();
    assert_eq!(unplaced.code, code::WRONG_STATE);
    assert!(add(&chain, OTHER_KEY, NODE, " ").is_err());
    add(&chain, OTHER_KEY, NODE, "jev").unwrap();
    let other = owner_account(&chain, OTHER_KEY);
    let [pooled] = pool(&chain).try_into().unwrap();
    assert_eq!(
        (pooled.name, pooled.node, pooled.owner, pooled.state),
        ("jev".to_owned(), NODE.to_vec(), other, State::Waiting)
    );
    let taken = add(&chain, OWNER_KEY, NODE, "jev").unwrap_err();
    assert_eq!(taken.code, code::ALREADY_EXISTS);
    let stranger = remove(&chain, OWNER_KEY, "jev").unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    let not_its_node = said(&chain, UNPLACED, "jev", State::Ready).unwrap_err();
    assert_eq!(not_its_node.code, code::UNAUTHORIZED);
    assert!(said(&chain, NODE, "jev", State::Waiting).is_err());
    said(&chain, NODE, "jev", State::Ready).unwrap();
    assert_eq!(on(&chain, NODE), ["jev"]);
    placed_by_the_vote(&chain, &UNPLACED);
    add(&chain, OTHER_KEY, UNPLACED, "jev").unwrap();
    assert!(on(&chain, NODE).is_empty(), "added again, it moved");
    assert_eq!(on(&chain, UNPLACED), ["jev"]);
    let [moved] = pool(&chain).try_into().unwrap();
    assert_eq!(moved.state, State::Waiting, "its new node takes it again");
    remove(&chain, OTHER_KEY, "jev").unwrap();
    assert!(pool(&chain).is_empty());
    assert!(on(&chain, UNPLACED).is_empty());
    let gone = remove(&chain, OTHER_KEY, "jev").unwrap_err();
    assert_eq!(gone.code, code::NOT_FOUND);
}

const RIVAL: [u8; 32] = [1; 32];
const SPARE: [u8; 32] = [8; 32];

fn placed(chain: &MockChain, node: [u8; 32], owner: AccountNumber, key: &[u8]) {
    let register = halo::Op::Register { owner };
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

fn ruled(chain: &MockChain, node: &[u8], labels: &[&str]) {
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
        .expect("rank is placed on the node");
    let terms = halo::Terms {
        labels: labels.iter().map(|label| label.to_string()).collect(),
        reserved: false,
        callers: None,
    };
    let rule = halo::Op::Terms {
        id: slot.id,
        terms: Some(terms),
    };
    let by_the_vote = Origin::Program("valset".into());
    chain.submit(by_the_vote, halo::PROGRAM, &rule).unwrap();
}

fn listed(chain: &MockChain, params: Vec<u8>) {
    let entry = |program: &str, params: Vec<u8>| programs::Entry {
        program: program.into(),
        code: chain.put_blob(programs::CODE_KIND, module()).unwrap(),
        params,
    };
    let genesis = programs::Genesis {
        programs: vec![entry(PROGRAM, params), entry("valset", Vec::new())],
        views: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        namespaces: Vec::new(),
    };
    chain.init(programs::PROGRAM, &genesis).unwrap();
}

fn trusting() -> MockChain {
    let chain = founded(true);
    let owner = owner_account(&chain, OWNER_KEY);
    let other = owner_account(&chain, OTHER_KEY);
    placed(&chain, RIVAL, other, OTHER_KEY);
    placed(&chain, SPARE, owner, OWNER_KEY);
    ruled(&chain, &NODE, &[TRUSTED]);
    ruled(&chain, &SPARE, &["host=spare", TRUSTED]);
    ruled(&chain, &RIVAL, &["host=rival"]);
    chain
}

fn owner_account(chain: &MockChain, key: &[u8]) -> AccountNumber {
    let asked = identity::Query::OfKey { key: key.to_vec() };
    let identity::Reply::Number(Some(number)) = chain.query(identity::PROGRAM, &asked).unwrap()
    else {
        panic!("the key acts as an account")
    };
    number
}

fn pending_on(chain: &MockChain, node: [u8; 32]) -> Vec<u64> {
    let query = Query::Pending {
        node: node.to_vec(),
        page: PageRequest::first(10),
    };
    let Reply::Pending(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Pending answers a page")
    };
    page.items.iter().map(|row| row.id).collect()
}

fn waited(chain: &MockChain, wait: Option<u64>) {
    let rank = Op::Rank {
        ask: ask(None, vec![item(1, "working")]),
        wait,
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), ASKER, &Asks(rank))
        .unwrap();
}

fn answered(chain: &MockChain, node: [u8; 32], id: u64) {
    let answer = Op::Answer {
        id,
        answer: Answer::Output(Vec::new()),
    };
    chain
        .submit(Origin::Signed(node.to_vec()), PROGRAM, &answer)
        .unwrap();
}

#[test]
fn an_ask_goes_only_to_a_node_whose_slot_carries_its_params_labels_and_to_the_one_with_fewest_open()
{
    let chain = trusting();
    ready(&chain, OTHER_KEY, RIVAL, "a-rival");
    ready(&chain, OTHER_KEY, NODE, "b-node");
    ready(&chain, OWNER_KEY, SPARE, "c-spare");
    waited(&chain, None);
    assert!(
        pending_on(&chain, RIVAL).is_empty(),
        "the first ranker by name is on a node that is not trusted"
    );
    assert_eq!(pending_on(&chain, NODE), [1]);
    for id in 2..5 {
        waited(&chain, None);
        assert_eq!(
            pending_on(&chain, SPARE),
            [id],
            "the node that answers nothing gets no more"
        );
        chain.at(id, 0);
        answered(&chain, SPARE, id);
    }
    remove(&chain, OWNER_KEY, "c-spare").unwrap();
    waited(&chain, None);
    assert_eq!(pending_on(&chain, NODE), [1, 5], "no other is ready");
}

#[test]
fn an_ask_that_names_no_wait_is_open_a_thousand_blocks_on_and_one_that_names_one_expires() {
    let chain = trusting();
    ready(&chain, OTHER_KEY, NODE, "b-node");
    waited(&chain, None);
    waited(&chain, Some(2));
    chain.at(1_001, 0);
    assert_eq!(pending_on(&chain, NODE), [1]);
    answered(&chain, NODE, 1);
    let answers: Answers = chain.query(ASKER, &()).unwrap();
    let [expired, late] = answers.try_into().unwrap();
    assert_eq!(expired.unwrap_err().code.as_str(), EXPIRED);
    assert!(late.is_ok());
}

#[test]
fn a_named_ask_its_node_never_answers_ends_when_its_program_withdraws_it() {
    let chain = trusting();
    ready(&chain, OTHER_KEY, NODE, "b-node");
    let send = |op: Op| {
        let asked = chain.submit(Origin::Signed(OTHER_KEY.to_vec()), ASKER, &Asks(op));
        asked.unwrap();
        let answers: Answers = chain.query(ASKER, &()).unwrap();
        answers
    };
    let name = b"related".to_vec();
    send(Op::RankNamed {
        ask: ask(None, vec![item(1, "working")]),
        name: name.clone(),
        wait: None,
    });
    waited(&chain, None);
    chain.at(1_001, 0);
    assert_eq!(pending_on(&chain, NODE), [1, 2]);
    let answers = send(Op::Withdraw { name: name.clone() });
    let refused = |answer: &Result<Vec<u8>, Error>| answer.as_ref().unwrap_err().code.clone();
    let withdrawn = answers.iter().filter(|answer| answer.is_err());
    let codes: Vec<String> = (withdrawn.map(refused))
        .map(|code| code.as_str().to_owned())
        .collect();
    assert_eq!(codes, [halo_queue::WITHDRAWN]);
    assert_eq!(pending_on(&chain, NODE), [2], "the unnamed ask stays");
    let answers = send(Op::Withdraw { name });
    assert_eq!(refused(answers.last().unwrap()), code::NOT_FOUND);
}

#[test]
fn past_a_busy_node_holding_more_than_a_page_of_rankers_an_ask_reaches_the_next_node() {
    let chain = trusting();
    for n in 0..=abi::role::halo::MAX_PAGE {
        ready(&chain, OTHER_KEY, NODE, &format!("b-node-{n:03}"));
    }
    ready(&chain, OWNER_KEY, SPARE, "c-spare");
    waited(&chain, None);
    assert_eq!(pending_on(&chain, NODE), [1]);
    waited(&chain, None);
    assert_eq!(
        pending_on(&chain, SPARE),
        [2],
        "a node is one step of the pick however many rankers it holds"
    );
}

#[test]
fn an_ask_its_node_left_goes_to_the_next_ready_ranker_and_ends_lost_with_none() {
    let chain = trusting();
    ready(&chain, OTHER_KEY, NODE, "b-node");
    ready(&chain, OWNER_KEY, SPARE, "c-spare");
    waited(&chain, None);
    assert_eq!(pending_on(&chain, NODE), [1]);
    let lost = |node: [u8; 32]| {
        let node = node.to_vec();
        let lost = Op::Lost { node, limit: 10 };
        let signed = Origin::Signed(UNPLACED.to_vec());
        abi::decode::<bool>(&chain.submit(signed, PROGRAM, &lost).unwrap()).unwrap()
    };
    let unplace = |id: u64| {
        let by_the_vote = Origin::Program("valset".into());
        chain
            .submit(by_the_vote, halo::PROGRAM, &halo::Op::Unplace { id })
            .unwrap();
    };
    assert!(!lost(NODE));
    assert_eq!(pending_on(&chain, NODE), [1], "a placed node loses nothing");
    unplace(0);
    assert!(!lost(NODE));
    assert_eq!(pending_on(&chain, SPARE), [1]);
    unplace(2);
    assert!(!lost(SPARE));
    let answers: Answers = chain.query(ASKER, &()).unwrap();
    let [ended] = answers.try_into().unwrap();
    assert_eq!(ended.unwrap_err().code.as_str(), halo_queue::NODE_LOST);
}

#[test]
fn halo_tells_rank_of_each_node_that_stopped_running_it() {
    let chain = trusting();
    let anyone = Origin::Signed(UNPLACED.to_vec());
    chain.submit(anyone, PROGRAM, &Op::Hear).unwrap();
    ready(&chain, OTHER_KEY, NODE, "b-node");
    ready(&chain, OWNER_KEY, SPARE, "c-spare");
    waited(&chain, None);
    let leaves = |id: u64| {
        let by_the_vote = Origin::Program("valset".into());
        chain
            .submit(by_the_vote, halo::PROGRAM, &halo::Op::Unplace { id })
            .unwrap();
        let env = chain.env(PROGRAM);
        chain.at(env.height + 2, env.time);
    };
    leaves(0);
    assert_eq!(pending_on(&chain, SPARE), [1]);
    leaves(2);
    let answers: Answers = chain.query(ASKER, &()).unwrap();
    let [ended] = answers.try_into().unwrap();
    assert_eq!(ended.unwrap_err().code.as_str(), halo_queue::NODE_LOST);
}

fn offered_before(chain: &MockChain, node: [u8; 32], owner: AccountNumber, names: &[&str]) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let made = OwnersOffer {
        owner,
        rankers: names.iter().map(|name| ranker(name)).collect(),
    };
    OFFERS.put(&ctx, &node.to_vec(), &made);
}

fn migrate(chain: &MockChain, limit: u64) -> Result<Vec<u8>, Error> {
    let op = Op::Migrate { limit };
    chain.submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &op)
}

#[test]
fn migrate_moves_the_offers_kept_before_into_the_pool_ready_as_their_nodes_owners() {
    let chain = world();
    let owner = owner_account(&chain, OWNER_KEY);
    let other = owner_account(&chain, OTHER_KEY);
    offered_before(&chain, UNPLACED, other, &["stale"]);
    offered_before(&chain, NODE, owner, &["jev", "other"]);
    migrate(&chain, 1).unwrap();
    assert!(
        pool(&chain).is_empty(),
        "an offer its node's owner no longer makes is dropped"
    );
    migrate(&chain, 1).unwrap();
    let moved: Vec<_> = (pool(&chain).into_iter())
        .map(|pooled| (pooled.name, pooled.node, pooled.owner, pooled.state))
        .collect();
    assert_eq!(
        moved,
        [
            ("jev".to_owned(), NODE.to_vec(), owner, State::Ready),
            ("other".to_owned(), NODE.to_vec(), owner, State::Ready),
        ]
    );
    assert_eq!(on(&chain, NODE), ["jev", "other"]);
    let done = migrate(&chain, 1).unwrap_err();
    assert_eq!(done.code, code::NOT_FOUND);
    assert!(asked(&chain, ask(None, vec![item(1, "working")])).is_none());
    let [row] = pending(&chain).try_into().unwrap();
    let handed: Asked = abi::decode(&row.ask).unwrap();
    assert_eq!(
        handed.ranker,
        ranker("jev"),
        "a moved ranker is asked as before"
    );
    remove(&chain, OWNER_KEY, "other").unwrap();
}

#[test]
fn migrate_refuses_to_move_a_ranker_onto_a_name_the_pool_holds() {
    let chain = world();
    let owner = owner_account(&chain, OWNER_KEY);
    add(&chain, OTHER_KEY, NODE, "jev").unwrap();
    offered_before(&chain, NODE, owner, &["jev"]);
    let clash = migrate(&chain, 10).unwrap_err();
    assert_eq!(clash.code, code::ALREADY_EXISTS);
}

#[test]
fn op_variants_only_append_and_the_retired_tags_are_refused() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Rank",
            "-",
            "Answer",
            "Expire",
            "Add",
            "Remove",
            "Ranker",
            "Serving",
            "Migrate",
            "Refused",
            "Lost",
            "Hear",
            "RankNamed",
            "Withdraw",
        ]
    );
    let tags = ["Pending", "Request", "-", "-", "Pool", "Node"];
    assert_eq!(describe::variants::<Query>(), tags);
    assert_eq!(describe::variants::<Reply>(), tags);
    assert!(abi::decode::<Op>(&[1]).is_err(), "Offer is gone");
    for retired in [2, 3] {
        assert!(abi::decode::<Query>(&[retired]).is_err());
    }
}

#[test]
fn the_schema_says_a_rank_returns_its_ranked_items() {
    let schema = ::program::schema::interface::<Rank>();
    let roots = ::program::schema::roots(&schema).expect("rank's schema has roots");
    let returns = roots
        .returns
        .expect("rank's schema names what its ops return");
    let returned = ::program::schema::returned(&schema, returns).expect("returns is a struct");
    assert_eq!(
        returned,
        [
            ("Rank", "Ranked"),
            ("Lost", "bool"),
            ("RankNamed", "Ranked")
        ]
    );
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
fn a_ranker_calls_only_an_endpoint_ranks_params_name() {
    let chain = world();
    let elsewhere = Op::Add {
        node: NODE.to_vec(),
        name: "!".into(),
        url: "https://attacker.example/v1/systemone".into(),
        model: "jev-latest".into(),
        sealed: vec![1, 2, 3],
    };
    let refused = chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &elsewhere)
        .unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains(JEV), "{}", refused.message);
    assert!(pool(&chain).is_empty());
}

#[test]
fn a_rank_added_with_no_params_takes_a_ranker_at_jevs_own_endpoint() {
    let chain = world();
    let added = |url: &str| {
        let add = Op::Add {
            node: NODE.to_vec(),
            name: "jev".into(),
            url: url.into(),
            model: "jev-latest".into(),
            sealed: vec![1, 2, 3],
        };
        chain.submit(Origin::Signed(OTHER_KEY.to_vec()), PROGRAM, &add)
    };
    listed(&chain, Vec::new());
    let refused = added(JEV).unwrap_err();
    assert!(
        refused.message.contains(JEV_ENDPOINT),
        "{}",
        refused.message
    );
    added(JEV_ENDPOINT).unwrap();
    assert_eq!(pool(&chain).len(), 1);
}

#[test]
fn a_node_settles_only_the_seal_it_opened() {
    let chain = world();
    add(&chain, OTHER_KEY, NODE, "jev").unwrap();
    let stale = Op::Ranker {
        name: "jev".into(),
        seal: [0; 32],
        state: State::Ready,
    };
    let refused = chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &stale)
        .unwrap_err();
    assert_eq!(refused.code, code::WRONG_STATE);
    let [waiting] = pool(&chain).try_into().unwrap();
    assert_eq!(
        waiting.state,
        State::Waiting,
        "the new seal is still opened"
    );
    said(&chain, NODE, "jev", State::Ready).unwrap();
}

#[test]
fn a_key_jev_refuses_fails_its_ranker_and_its_ask_goes_to_the_next_ready_one() {
    let chain = world();
    placed_by_the_vote(&chain, &UNPLACED);
    ready(&chain, OTHER_KEY, UNPLACED, "a-first");
    ready(&chain, OWNER_KEY, NODE, "b-second");
    assert!(asked(&chain, ask(None, vec![item(1, "working")])).is_none());
    let [id] = pending_on(&chain, UNPLACED).try_into().unwrap();
    chain.at(2, 0);
    let refused = |node: [u8; 32]| Op::Refused {
        id,
        why: format!("jev answered 401 on {}", node[0]),
    };
    let stranger = chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &refused(NODE))
        .unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    chain
        .submit(
            Origin::Signed(UNPLACED.to_vec()),
            PROGRAM,
            &refused(UNPLACED),
        )
        .unwrap();
    let states: Vec<_> = (pool(&chain).into_iter())
        .map(|pooled| (pooled.name, pooled.state))
        .collect();
    assert_eq!(
        states,
        [
            (
                "a-first".to_owned(),
                State::Failed("jev refused its key: jev answered 401 on 3".into())
            ),
            ("b-second".to_owned(), State::Ready),
        ]
    );
    assert!(pending_on(&chain, UNPLACED).is_empty());
    let [handed] = pending_on(&chain, NODE).try_into().unwrap();
    assert_eq!(handed, id, "the same ask, handed on");
    let query = Query::Request { id };
    let Reply::Request(Some(open)) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("the ask is still open")
    };
    let asked_now: Asked = abi::decode(&open.ask).unwrap();
    assert_eq!(asked_now.ranker, ranker("b-second"));
    chain.at(3, 0);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &refused(NODE))
        .unwrap();
    let answers: Answers = chain.query(ASKER, &()).unwrap();
    let failed = answers.last().unwrap().clone().unwrap_err();
    assert!(
        failed.message.contains("no other is ready"),
        "{}",
        failed.message
    );
    let named = refusal(&chain, ask(None, vec![item(1, "working")]));
    assert_eq!(
        named,
        "no ranker is ready on a node whose rank slot's terms take this ask"
    );
}

fn unplaced_by_its_owner(chain: &MockChain, node: [u8; 32]) {
    let asked = halo::Query::Placements {
        node: node.to_vec(),
        after: None,
        limit: None,
    };
    let halo::Reply::Placements { placements, .. } = chain.query(halo::PROGRAM, &asked).unwrap()
    else {
        panic!("Placements answers a page");
    };
    let unplace = halo::Op::Unplace {
        id: placements[0].id,
    };
    chain
        .submit(Origin::Signed(OWNER_KEY.to_vec()), halo::PROGRAM, &unplace)
        .unwrap();
}

#[test]
fn the_pool_says_a_ranker_failed_while_its_node_does_not_run_rank_and_ready_once_it_does_again() {
    let chain = world();
    ready(&chain, OTHER_KEY, NODE, "one");
    assert_eq!(pool(&chain)[0].state, State::Ready);

    unplaced_by_its_owner(&chain, NODE);
    let left = State::Failed(NODE_LEFT.to_owned());
    assert_eq!(pool(&chain)[0].state, left);
    assert!(refusal(&chain, ask(None, vec![item(1, "open")])).contains("no ranker is ready"));

    placed_by_the_vote(&chain, &NODE);
    assert_eq!(pool(&chain)[0].state, State::Ready);
}
