//! The rank extension on a MockChain: anyone adds a ranker to a node rank is placed on, its node
//! says it ready, and an ask goes to the node with the fewest asks open whose slot takes it, to that node's
//! first ready ranker by name, and past one that left.
use ::program::{
    Awaiting, Ctx, Error, MockChain, MockHost, Origin, Program, QueryCtx, Scheme, code,
};
use borsh::{BorshDeserialize, BorshSerialize};
use store::Item as Cell;

use ::identity;
use identity_contract::AccountNumber;

use crate::upgrade::{OFFERS, Offered, OwnersOffer};
use crate::*;

const NODE: [u8; 32] = [7; 32];
const UNPLACED: [u8; 32] = [3; 32];
const OWNER_KEY: &[u8] = b"owner-key";
const OTHER_KEY: &[u8] = b"other-key";
const ASKER: &str = "asker";
const TRUSTED: &str = "trusted";
const JEV: &str = "https://jev.example/v1/systemone";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
struct Asks {
    asker: Option<AccountNumber>,
    op: Op,
}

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
    async fn execute(ctx: Ctx, Asks { asker, op }: Asks) -> Result<(), Error> {
        let answer = match asker {
            Some(asker) => ctx.call_raw_as(asker, PROGRAM, abi::encode(&op)).await,
            None => ctx.call_raw(PROGRAM, abi::encode(&op)).await,
        };
        let mut answers = ANSWERS.get(&ctx)?.unwrap_or_default();
        answers.push(answer);
        ANSWERS.put(&ctx, &answers);
        Ok(())
    }
}

fn asks(op: Op) -> Asks {
    Asks { asker: None, op }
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
    chain
        .init(halo::PROGRAM, &halo::Genesis::default())
        .unwrap();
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

fn service() -> Service {
    Service {
        wire: Wire::Jev,
        url: JEV.into(),
        model: "jev-latest".into(),
        sealed: vec![1, 2, 3],
    }
}

fn add(chain: &MockChain, key: &[u8], node: [u8; 32], name: &str) -> Result<Vec<u8>, Error> {
    adding(chain, key, node, name, service().into())
}

fn adding(
    chain: &MockChain,
    key: &[u8],
    node: [u8; 32],
    name: &str,
    service: Open<Service>,
) -> Result<Vec<u8>, Error> {
    let add = Op::AddRanker {
        node: node.to_vec(),
        name: name.into(),
        service,
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &add)
}

fn seal(chain: &MockChain) -> [u8; 32] {
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    ctx.sha256(service().sealed)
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

fn item(id: u64) -> Open<Candidate> {
    let candidate = Candidate {
        key: format!("job/{id}"),
        name: format!("job {id}"),
        text: "what it stands at".into(),
    };
    candidate.into()
}

fn ask(ranker: Option<&str>, items: Vec<Open<Candidate>>) -> Search {
    Search {
        question: "which job moves rank onto halo?".into(),
        limit: 2,
        ranker: ranker.map(str::to_owned),
        items,
    }
}

fn asked(chain: &MockChain, ask: Search) -> Option<Result<Vec<u8>, Error>> {
    asked_as(chain, ask.into())
}

fn asked_as(chain: &MockChain, ask: Open<Search>) -> Option<Result<Vec<u8>, Error>> {
    let find = Op::Find {
        ask,
        name: None,
        wait: None,
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), ASKER, &asks(find))
        .unwrap();
    let answers: Answers = chain.query(ASKER, &()).unwrap();
    answers.last().cloned()
}

fn refusal(chain: &MockChain, ask: Search) -> String {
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

fn rankers(chain: &MockChain, node: Option<[u8; 32]>) -> Vec<Pooled> {
    let query = Query::Rankers {
        node: node.map(|node| node.to_vec()),
        page: PageRequest::first(10),
    };
    let Reply::Rankers(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Rankers answers a page")
    };
    let read = |pooled: Open<Pooled>| pooled.read().expect("a ranker this build wrote");
    page.items.into_iter().map(read).collect()
}

fn pool(chain: &MockChain) -> Vec<Pooled> {
    rankers(chain, None)
}

fn on(chain: &MockChain, node: [u8; 32]) -> Vec<String> {
    let on = rankers(chain, Some(node));
    on.into_iter().map(|pooled| pooled.name).collect()
}

#[test]
fn an_ask_waits_on_the_node_of_the_first_ready_ranker_until_it_answers() {
    let chain = world();
    add(&chain, OTHER_KEY, NODE, "a-waiting").unwrap();
    ready(&chain, OTHER_KEY, NODE, "jev");
    ready(&chain, OWNER_KEY, NODE, "other");
    assert!(asked(&chain, ask(None, vec![item(2), item(3)])).is_none());
    let [row] = pending(&chain).try_into().unwrap();
    assert_eq!(row.requester, ASKER);
    let handed: Asked = abi::decode(&row.ask).unwrap();
    let keys: Vec<&str> = handed.items.iter().map(|item| item.key.as_str()).collect();
    assert_eq!(keys, ["job/2", "job/3"]);
    assert_eq!(
        (handed.ranker.as_str(), handed.service),
        ("jev", service()),
        "the node's first ready ranker by name, whoever added it"
    );
    assert_eq!(handed.limit, 2);
    let best = Match {
        key: "job/2".into(),
        name: "job 2".into(),
        score: 0.9,
    };
    let found = Found {
        of: 2,
        found: vec![best.into()],
    };
    let answer = Op::Answer {
        id: row.id,
        answer: Answer::Output(abi::encode(&Open::of(&found))),
    };
    chain.at(2, 0);
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &answer)
        .unwrap();
    let answered: Open<Found> = abi::decode(&asked_answer(&chain)).unwrap();
    assert_eq!(answered.read(), Some(found));
    assert!(pending(&chain).is_empty());
}

#[test]
fn an_ask_an_item_and_a_ranker_with_fields_added_since_are_read_by_what_this_build_knows() {
    fn grown<T: borsh::BorshSerialize>(value: &T) -> Open<T> {
        let mut bytes = abi::encode(value);
        bytes.extend([9, 9]);
        Open::carried(bytes)
    }
    let chain = world();
    adding(&chain, OTHER_KEY, NODE, "jev", grown(&service())).unwrap();
    said(&chain, NODE, "jev", State::Ready).unwrap();
    let candidate = item(2).read().unwrap();
    let ask = ask(None, vec![grown(&candidate)]);
    assert!(asked_as(&chain, grown(&ask)).is_none());
    let [row] = pending(&chain).try_into().unwrap();
    let handed: Asked = abi::decode(&row.ask).unwrap();
    assert_eq!(handed.items, [candidate]);
    assert_eq!(handed.service, service());
}

#[test]
fn a_ranker_that_speaks_a_wire_this_build_has_no_name_for_is_refused_and_one_kept_before_wires_is_jev()
 {
    let chain = world();
    let mut later = service();
    later.wire = Wire::Other(9);
    let refused = adding(&chain, OTHER_KEY, NODE, "later", later.into()).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert_eq!(refused.message, "this network's rank speaks no wire 9");
    ready(&chain, OTHER_KEY, NODE, "jev");
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let kept = POOL.get(&ctx, &"jev".to_owned()).unwrap().unwrap();
    let mut before = abi::encode(&kept);
    assert_eq!(before.pop(), Some(Wire::Jev.byte()));
    assert_eq!(abi::decode::<Kept>(&before).unwrap(), kept);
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
    let one = || vec![item(1)];
    add(&chain, OWNER_KEY, NODE, "jev").unwrap();
    assert_eq!(
        refusal(&chain, ask(Some("jev"), one())),
        "ranker jev is not ready on a node whose rank slot's terms take this ask"
    );
    assert_eq!(
        refusal(&chain, ask(None, one())),
        "no ranker is ready to take this ask: Rankers lists the pool, which a new network starts without, and AddRanker adds one. Until then read the items themselves"
    );
    said(&chain, NODE, "jev", State::Failed("no key".into())).unwrap();
    assert_eq!(
        refusal(&chain, ask(None, one())),
        "no ranker is ready to take this ask: Rankers lists the pool, which a new network starts without, and AddRanker adds one. Until then read the items themselves"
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
    let twice = vec![item(7), item(7)];
    assert_eq!(
        refusal(&chain, ask(None, twice)),
        "item job/7 appears twice"
    );
    let direct = Op::Find {
        ask: ask(None, one()).into(),
        name: None,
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
    ruled_for(chain, node, labels, None);
}

fn ruled_for(chain: &MockChain, node: &[u8], labels: &[&str], callers: Option<Vec<AccountNumber>>) {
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
        callers,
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
        blobs: Vec::new(),
        hooks: Vec::new(),
        roles: ::program::Roles::default(),
        founder: None,
        params: Vec::new(),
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
    let find = Op::Find {
        ask: ask(None, vec![item(1)]).into(),
        name: None,
        wait,
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), ASKER, &asks(find))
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
        "the ranker whose name sorts first is on a node that is not trusted"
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
        let asked = chain.submit(Origin::Signed(OTHER_KEY.to_vec()), ASKER, &asks(op));
        asked.unwrap();
        let answers: Answers = chain.query(ASKER, &()).unwrap();
        answers
    };
    let name = b"related".to_vec();
    send(Op::Find {
        ask: ask(None, vec![item(1)]).into(),
        name: Some(name.clone()),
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

#[test]
fn a_computer_off_halos_list_takes_the_rankers_sealed_to_it_along() {
    let chain = trusting();
    let anyone = Origin::Signed(UNPLACED.to_vec());
    chain.submit(anyone, PROGRAM, &Op::Hear).unwrap();
    ready(&chain, OTHER_KEY, NODE, "b-node");
    ready(&chain, OWNER_KEY, SPARE, "c-spare");
    let its_key = Origin::Signed(NODE.to_vec());
    chain
        .submit(its_key, halo::PROGRAM, &halo::Op::Leave)
        .unwrap();
    let env = chain.env(PROGRAM);
    chain.at(env.height + 2, env.time);
    assert!(on(&chain, NODE).is_empty());
    assert_eq!(on(&chain, SPARE), ["c-spare"]);
}

#[test]
fn op_variants_only_append_and_the_retired_tags_are_refused() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "-",
            "Answer",
            "Expire",
            "-",
            "Remove",
            "Ranker",
            "-",
            "-",
            "Refused",
            "Lost",
            "Hear",
            "-",
            "Withdraw",
            "Find",
            "AddRanker",
            "CarryOn",
        ]
    );
    let tags = ["Pending", "Request", "-", "-", "-", "-", "Rankers"];
    assert_eq!(describe::variants::<Query>(), tags);
    assert_eq!(describe::variants::<Reply>(), tags);
    for retired in [0, 1, 4, 8, 12] {
        assert!(abi::decode::<Op>(&[retired]).is_err());
    }
    for retired in [2, 3, 4, 5] {
        assert!(abi::decode::<Query>(&[retired]).is_err());
    }
}

#[test]
fn the_schema_says_a_find_returns_what_it_found() {
    let schema = ::program::schema::interface::<Rank>();
    let roots = ::program::schema::roots(&schema).expect("rank's schema has roots");
    let returns = roots
        .returns
        .expect("rank's schema names what its ops return");
    let returned = ::program::schema::returned(&schema, returns).expect("returns is a struct");
    assert_eq!(returned, [("Lost", "bool"), ("Find", "Open<Found>")]);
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
    let mut elsewhere = service();
    elsewhere.url = "https://attacker.example/v1/systemone".into();
    let refused = adding(&chain, OTHER_KEY, NODE, "!", elsewhere.into()).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
    assert!(refused.message.contains(JEV), "{}", refused.message);
    assert!(pool(&chain).is_empty());
}

#[test]
fn a_rank_added_with_no_params_takes_a_ranker_at_jevs_own_endpoint() {
    let chain = world();
    let added = |url: &str| {
        let mut at = service();
        at.url = url.into();
        adding(&chain, OTHER_KEY, NODE, "jev", at.into())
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
    assert!(asked(&chain, ask(None, vec![item(1)])).is_none());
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
                State::Failed("its service refused its key: jev answered 401 on 3".into())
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
    assert_eq!(asked_now.ranker, "b-second");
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
    let named = refusal(&chain, ask(None, vec![item(1)]));
    assert_eq!(
        named,
        "no ranker is ready to take this ask: Rankers lists the pool, which a new network starts without, and AddRanker adds one. Until then read the items themselves"
    );
}

/// An agent the asking program runs, so it may ask rank as that agent.
fn agent(chain: &MockChain) -> AccountNumber {
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: ASKER.into(),
    };
    chain
        .kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))
        .unwrap();
    let manager = Origin::Signed(OWNER_KEY.to_vec());
    let create = identity::Op::CreateAgent {
        name: "Agent".into(),
    };
    let made = chain
        .submit(manager.clone(), identity::PROGRAM, &create)
        .unwrap();
    let agent: AccountNumber = abi::decode(&made).unwrap();
    let script = identity::Op::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: ASKER.into(),
            config: "/agent.md".into(),
        }),
    };
    chain.submit(manager, identity::PROGRAM, &script).unwrap();
    agent
}

fn asked_by_an_agent(chain: &MockChain, agent: AccountNumber, ranker: Option<&str>) -> u64 {
    let find = Op::Find {
        ask: ask(ranker, vec![item(1)]).into(),
        name: None,
        wait: None,
    };
    chain
        .submit(
            Origin::Signed(OTHER_KEY.to_vec()),
            ASKER,
            &Asks {
                asker: Some(agent),
                op: find,
            },
        )
        .unwrap();
    let [id] = pending_on(chain, NODE).try_into().unwrap();
    id
}

fn its_key_is_refused(chain: &MockChain, node: [u8; 32], id: u64) {
    let refused = Op::Refused {
        id,
        why: "jev answered 401".into(),
    };
    chain
        .submit(Origin::Signed(node.to_vec()), PROGRAM, &refused)
        .unwrap();
}

#[test]
fn an_ask_handed_on_after_a_refused_key_is_still_its_askers() {
    let chain = trusting();
    ready(&chain, OTHER_KEY, NODE, "b-node");
    ready(&chain, OWNER_KEY, SPARE, "c-spare");
    let agent = agent(&chain);
    for node in [NODE, SPARE] {
        ruled_for(&chain, &node, &[TRUSTED], Some(vec![agent]));
    }
    let id = asked_by_an_agent(&chain, agent, None);
    chain.at(2, 0);
    its_key_is_refused(&chain, NODE, id);
    assert_eq!(
        pending_on(&chain, SPARE),
        [id],
        "a node that takes its asker's calls alone takes it"
    );
}

#[test]
fn an_ask_that_named_its_ranker_ends_when_that_rankers_key_is_refused() {
    let chain = trusting();
    ready(&chain, OTHER_KEY, NODE, "b-node");
    ready(&chain, OWNER_KEY, SPARE, "c-spare");
    let agent = agent(&chain);
    let id = asked_by_an_agent(&chain, agent, Some("b-node"));
    chain.at(2, 0);
    its_key_is_refused(&chain, NODE, id);
    assert!(pending_on(&chain, SPARE).is_empty());
    let answers: Answers = chain.query(ASKER, &()).unwrap();
    let failed = answers.last().unwrap().clone().unwrap_err();
    assert!(failed.message.contains("b-node"), "{}", failed.message);
    let ctx = chain.host(PROGRAM).query(chain.env(PROGRAM));
    assert_eq!(ASKED_BY.get(&ctx, &id).unwrap(), None);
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
    assert!(refusal(&chain, ask(None, vec![item(1)])).contains("no ranker is ready"));

    placed_by_the_vote(&chain, &NODE);
    assert_eq!(pool(&chain)[0].state, State::Ready);
}

fn offered_before(
    chain: &MockChain,
    node: [u8; 32],
    owner: AccountNumber,
    rankers: &[(&str, &str)],
) {
    let ctx = chain.host(PROGRAM).exec(chain.env(PROGRAM));
    let offered = |(name, url): &(&str, &str)| Offered {
        name: (*name).into(),
        url: (*url).into(),
        model: "jev-1".into(),
        sealed: vec![4; 80],
    };
    let made = OwnersOffer {
        owner,
        rankers: rankers.iter().map(offered).collect(),
    };
    OFFERS.put(&ctx, &node.to_vec(), &made);
}

#[test]
fn an_upgrade_moves_the_offers_kept_before_the_pool_into_it_ready_as_their_nodes_owners() {
    let chain = world();
    let owner = owner_account(&chain, OWNER_KEY);
    let other = owner_account(&chain, OTHER_KEY);
    add(&chain, OTHER_KEY, NODE, "taken").unwrap();
    let elsewhere = "https://nowhere.example/v1/systemone";
    offered_before(&chain, UNPLACED, other, &[("left", JEV)]);
    let kept_before = [("jev", JEV), ("lost", elsewhere), ("taken", JEV)];
    offered_before(&chain, NODE, owner, &kept_before);
    let run = || chain.host(PROGRAM).exec(chain.env(PROGRAM));
    moves::walked(run, crate::upgrade::MOVES);
    let moved: Vec<_> = (pool(&chain).into_iter())
        .map(|pooled| (pooled.name, pooled.node, pooled.owner, pooled.state))
        .collect();
    assert_eq!(
        moved,
        [
            ("jev".to_owned(), NODE.to_vec(), owner, State::Ready),
            ("taken".to_owned(), NODE.to_vec(), other, State::Waiting),
        ],
        "an offer whose node changed owner, whose url no param names or whose name is taken goes"
    );
    assert!(OFFERS.all(&run()).unwrap().is_empty());
    assert!(asked(&chain, ask(None, vec![item(1)])).is_none());
    let [row] = pending(&chain).try_into().unwrap();
    assert_eq!(row.node, NODE.to_vec(), "a moved ranker is asked");
}
