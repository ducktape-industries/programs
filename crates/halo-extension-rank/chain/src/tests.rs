//! The rank extension on a MockChain: a program's ask goes to a placed node whose rank slot's terms
//! take its params' labels that offers its ranker, stripped of its skipped items, passing over one whose ask expired;
//! a malformed ask, a ranker no such node offers, and an offer not from the node's owner are refused.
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
    listed(&chain, Config { labels });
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

fn ranker(name: &str) -> Ranker {
    Ranker {
        name: name.into(),
        url: format!("https://{name}.example/v1/systemone"),
        model: "jev-latest".into(),
        sealed: vec![1, 2, 3],
    }
}

fn offer(chain: &MockChain, key: &[u8], node: [u8; 32], names: &[&str]) -> Result<Vec<u8>, Error> {
    let offer = Op::Offer {
        node: node.to_vec(),
        rankers: names.iter().map(|name| ranker(name)).collect(),
    };
    chain.submit(Origin::Signed(key.to_vec()), PROGRAM, &offer)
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

fn rankers(chain: &MockChain) -> Vec<Ranker> {
    let query = Query::Rankers {
        node: NODE.to_vec(),
    };
    let Reply::Rankers(rankers) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Rankers answers the node's rankers")
    };
    rankers
}

fn offers(chain: &MockChain) -> Vec<Offered> {
    let query = Query::Offers {
        page: PageRequest::first(10),
    };
    let Reply::Offers(page) = chain.query(PROGRAM, &query).unwrap() else {
        panic!("Offers answers a page")
    };
    page.items
}

#[test]
fn an_ask_waits_on_the_placed_node_offering_its_ranker_without_its_skipped_items_until_it_answers()
{
    let chain = world();
    offer(&chain, OWNER_KEY, UNPLACED, &["jev"]).unwrap();
    offer(&chain, OWNER_KEY, NODE, &["jev", "other"]).unwrap();
    let items = vec![item(1, " done "), item(2, "working"), item(3, "")];
    assert!(asked(&chain, ask(None, items)).is_none());
    let [row] = pending(&chain).try_into().unwrap();
    assert_eq!(row.requester, ASKER);
    let handed: Asked = abi::decode(&row.ask).unwrap();
    let ids: Vec<u64> = handed.items.iter().map(|item| item.id).collect();
    assert_eq!(ids, [2, 3]);
    assert_eq!(handed.ranker, ranker("jev"));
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
fn a_ranker_no_placed_node_offers_and_a_malformed_ask_are_refused_and_queue_nothing() {
    let chain = world();
    let one = || vec![item(1, "working")];
    offer(&chain, OWNER_KEY, UNPLACED, &["jev"]).unwrap();
    assert_eq!(
        refusal(&chain, ask(Some("jev"), one())),
        "no node whose rank slot's terms take this ask offers ranker jev"
    );
    offer(&chain, OWNER_KEY, NODE, &["jev"]).unwrap();
    assert_eq!(
        refusal(&chain, ask(Some("other"), one())),
        "no node whose rank slot's terms take this ask offers ranker other"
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
fn only_the_nodes_owner_offers_its_rankers_each_named_once_and_none_withdraws_them() {
    let chain = world();
    let stranger = offer(&chain, OTHER_KEY, NODE, &["jev"]).unwrap_err();
    assert_eq!(stranger.code, code::UNAUTHORIZED);
    assert!(offer(&chain, OWNER_KEY, NODE, &["jev", "jev"]).is_err());
    assert!(offer(&chain, OWNER_KEY, NODE, &[" "]).is_err());
    assert!(rankers(&chain).is_empty());
    offer(&chain, OWNER_KEY, NODE, &["jev", "other"]).unwrap();
    assert_eq!(rankers(&chain), [ranker("jev"), ranker("other")]);
    let [offered] = offers(&chain).try_into().unwrap();
    assert_eq!(offered.node, NODE);
    offer(&chain, OWNER_KEY, NODE, &[]).unwrap();
    assert!(rankers(&chain).is_empty());
    assert!(offers(&chain).is_empty());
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

fn listed(chain: &MockChain, config: Config) {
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

fn waited(chain: &MockChain, wait: u64) {
    let rank = Op::Rank {
        ask: ask(Some("jev"), vec![item(1, "working")]),
        wait: Some(wait),
    };
    chain
        .submit(Origin::Signed(OTHER_KEY.to_vec()), ASKER, &Asks(rank))
        .unwrap();
}

#[test]
fn an_ask_goes_only_to_a_node_whose_slot_carries_its_params_labels_and_passes_over_one_whose_ask_expired()
 {
    let chain = trusting();
    offer(&chain, OTHER_KEY, RIVAL, &["jev"]).unwrap();
    offer(&chain, OWNER_KEY, NODE, &["jev"]).unwrap();
    offer(&chain, OWNER_KEY, SPARE, &["jev"]).unwrap();
    waited(&chain, 2);
    assert!(
        pending_on(&chain, RIVAL).is_empty(),
        "the first key in order is not trusted"
    );
    assert_eq!(pending_on(&chain, NODE), [1]);
    chain.at(4, 0);
    let expired: Answers = chain.query(ASKER, &()).unwrap();
    assert_eq!(expired.len(), 1, "the ask expired unanswered");
    waited(&chain, 2);
    assert_eq!(
        pending_on(&chain, SPARE),
        [2],
        "the node whose ask expired is passed over"
    );
    offer(&chain, OWNER_KEY, SPARE, &[]).unwrap();
    chain.at(8, 0);
    waited(&chain, 2);
    assert_eq!(
        pending_on(&chain, NODE),
        [3],
        "with no other trusted node, the stalled one is asked again"
    );
    chain.at(9, 0);
    let answer = Op::Answer {
        id: 3,
        answer: Answer::Output(Vec::new()),
    };
    chain
        .submit(Origin::Signed(NODE.to_vec()), PROGRAM, &answer)
        .unwrap();
    offer(&chain, OWNER_KEY, SPARE, &["jev"]).unwrap();
    waited(&chain, 2);
    assert_eq!(pending_on(&chain, NODE), [4], "an answer clears the stall");
}

#[test]
fn the_schema_says_a_rank_returns_its_ranked_items() {
    let schema = ::program::schema::interface::<Rank>();
    let roots = ::program::schema::roots(&schema).expect("rank's schema has roots");
    let returns = roots
        .returns
        .expect("rank's schema names what its ops return");
    let returned = ::program::schema::returned(&schema, returns).expect("returns is a struct");
    assert_eq!(returned, [("Rank", "Ranked")]);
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
