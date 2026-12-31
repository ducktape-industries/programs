//! crashes on a chain with the real identity, and a stand-in for each program it asks: a forge that holds the
//! commits of the app and its programs, a roster that runs one of them, a halo that places crashes on two
//! computers until one leaves, and whoever reads, which sends an agent's read on as harness does.
use ::program::{
    AccountNumber, Awaiting, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx,
    Scheme, code, invalid,
};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSerialize};
use forge_trait::Lineage;
use halo_queue::Delivery;
use halo_role::{Computer, Later, Lent, Placement, Share, Terms, Which, Working};
use identity::{Op as Identities, PROGRAM as IDENTITY};
use programs_role::{Entry, UnderName};
use store::Item;

use crate::examples::report;
use crate::*;

const DOOR: [u8; 32] = [7; 32];
const OTHER_DOOR: [u8; 32] = [9; 32];
const STRANGER: [u8; 32] = [8; 32];
const ADA: &[u8] = b"ada";
const APP: &str = "4f1d0c6b2a9e8d7c5b3a190f8e6d4c2b0a917f35";
const PAGES: &str = "9c2e7a1b4d6f8035e1c9a7b5d3f10e2c4a6b8d70";
const HELD: [&str; 2] = [APP, PAGES];
const RUNS_NOW: BlobId = BlobId::Sha256([0x5e; 32]);
const HOUR: u64 = 60 * 60 * 1000;

struct Forge;

impl Program for Forge {
    const NAME: &'static str = "forge-stand-in";
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Forge: forge_trait));

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl forge_trait::Forge for Forge {
    fn lineage(_: &QueryCtx, repos: &[String], live: &str, _: &str) -> Result<Lineage, Error> {
        assert_eq!(repos, ["app", "programs"]);
        Ok(match HELD.contains(&live) {
            true => Lineage::Descends,
            false => Lineage::Unknown,
        })
    }
}

struct Roster;

fn entry(program: &str) -> Entry {
    let params = Params {
        repos: vec!["app".into(), "programs".into()],
    };
    Entry {
        program: program.into(),
        code: RUNS_NOW,
        params: abi::encode(&params),
    }
}

impl Program for Roster {
    const NAME: &'static str = abi::role::PROGRAMS;
    type Op = ();
    type Query = programs_role::Query;
    type Reply = programs_role::Reply;

    fn query(ctx: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        use programs_role::{Query as Q, Reply as R};
        match query {
            Q::Program(program) => Ok(R::Program {
                height: ctx.env().height,
                entry: Some(entry(&program)),
            }),
            Q::Names { names, .. } => {
                let stands = |name: String| {
                    Open::from(UnderName {
                        program: (name == "ducktape-industries/pages").then(|| entry(&name)),
                        ..UnderName::unheld(name)
                    })
                };
                Ok(R::Names(names.into_iter().map(stands).collect()))
            }
            other => Err(invalid(format!("{other:?}"))),
        }
    }
}

/// The computer that left.
const GONE: Item<Vec<u8>> = Item::new("gone");

struct Halo;

impl Program for Halo {
    const NAME: &'static str = abi::role::HALO;
    type Op = halo_role::Op;
    type Query = halo_role::Query;
    type Reply = halo_role::Reply;

    fn execute(ctx: &ExecCtx, op: halo_role::Op) -> Result<(), Error> {
        if let halo_role::Op::TakeOut { node } = op {
            GONE.put(ctx, &node);
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Self::Query) -> Result<Self::Reply, Error> {
        use halo_role::{Query as Q, Reply as R};
        let gone = GONE.get(ctx)?;
        match query {
            Q::Lane { .. } => Ok(R::Lane(None)),
            Q::Slots {
                program,
                node: Some(node),
                ..
            } => {
                let places = [DOOR, OTHER_DOOR].iter().any(|door| node == door);
                let is_placed = places && gone.as_ref() != Some(&node);
                let slot = is_placed.then(|| slot(program, node));
                Ok(R::Slots {
                    slots: slot.into_iter().collect(),
                    next: None,
                })
            }
            Q::Computers {
                which: Which::Keys(keys),
                ..
            } => Ok(R::Computers {
                computers: keys.into_iter().map(computer).collect(),
                next: None,
            }),
            other => Err(invalid(format!("{other:?}"))),
        }
    }
}

fn slot(program: String, node: Vec<u8>) -> Open<Working> {
    let placement = Placement {
        id: 1,
        node,
        program,
        code: RUNS_NOW,
        grants: Vec::new(),
        folder: None,
        by: 0,
        since: 0,
    };
    let terms = Terms::default();
    Open::from(Working { placement, terms })
}

fn computer(key: Vec<u8>) -> Open<Computer> {
    let lent = Lent {
        share: Open::from(Share::default()),
        most: None,
        anyone: Later(false),
    };
    Open::from(Computer {
        key,
        owner: Some(1),
        since: 0,
        beside: None,
        runs: None,
        lent: lent.into(),
    })
}

/// What the last read answered.
const HEARD: Item<Result<Vec<u8>, Error>> = Item::new("heard");

/// The agent it runs.
const AGENT: Item<AccountNumber> = Item::new("agent");
const NAMED: &[u8] = b"the read";

#[derive(Debug, BorshSerialize, BorshDeserialize)]
enum Asks {
    Runs(AccountNumber),
    Sends(Op),
    LetsGo,
}

/// Sends its agent's op on under a name where the program it goes to takes one, else as the agent's own.
struct Reader;

impl Program for Reader {
    const NAME: &'static str = "reader";
    type Op = Asks;
    type Query = ();
    type Reply = Option<Result<Vec<u8>, Error>>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        HEARD.get(ctx)
    }
}

impl Awaiting for Reader {
    async fn execute(ctx: Ctx, asks: Asks) -> Result<(), Error> {
        let op = match asks {
            Asks::Runs(agent) => {
                AGENT.put(&ctx, &agent);
                return Ok(());
            }
            Asks::LetsGo => {
                let name = NAMED.to_vec();
                let withdrawal = pending_trait::withdrawal(Delivery::Named { name });
                return ctx.call_raw(PROGRAM, withdrawal.bytes()).await.map(drop);
            }
            Asks::Sends(op) => abi::encode(&op),
        };
        let agent = AGENT.get(&ctx)?.expect("an agent it runs");
        let named = pending_trait::sent_on(&ctx, &PROGRAM.to_owned(), NAMED.to_vec(), &op);
        let heard = match named {
            Some(named) => ctx.call_raw_as(agent, PROGRAM, named.bytes()).await,
            None => ctx.carry_raw_as(agent, PROGRAM, op).await,
        };
        HEARD.put(&ctx, &heard);
        Ok(())
    }
}

/// Ada's agent, which the reader runs.
fn agent(chain: &MockChain) {
    let register = abi::kernel::identity::Ask::RegisterProgram {
        program: Reader::NAME.into(),
    };
    chain
        .kernel(IDENTITY, abi::kernel::Ask::Identity(register))
        .unwrap();
    let ada = Origin::Signed(ADA.to_vec());
    let create = Identities::CreateAgent { name: "Bo".into() };
    let made = chain.submit(ada.clone(), IDENTITY, &create).unwrap();
    let agent: AccountNumber = abi::decode(&made).unwrap();
    let script = Identities::SetScript {
        account: agent,
        script: Some(identity::Script {
            calls: Reader::NAME.into(),
            config: "/bo.md".into(),
        }),
    };
    chain.submit(ada, IDENTITY, &script).unwrap();
    says(chain, Asks::Runs(agent));
}

fn says(chain: &MockChain, asks: Asks) {
    chain
        .submit(Origin::Signed(ADA.to_vec()), Reader::NAME, &asks)
        .unwrap();
}

fn chain() -> MockChain {
    let roles = MockHost::roles_with(forge_trait::NAME, Forge::NAME);
    let mut chain = MockChain::founded(roles);
    chain.seat::<identity::Identity>(IDENTITY);
    chain.seat::<access::Access>("access");
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<Halo>(abi::role::HALO);
    chain.seat::<Roster>(abi::role::PROGRAMS);
    chain.seat::<Forge>(Forge::NAME);
    chain.seat_awaiting::<Crashes>(PROGRAM);
    chain.seat_awaiting::<Reader>(Reader::NAME);
    let create = Identities::Create {
        name: "Ada".into(),
        scheme: Scheme::Ed25519,
    };
    chain
        .submit(Origin::Signed(ADA.to_vec()), IDENTITY, &create)
        .unwrap();
    agent(&chain);
    let params = Params {
        repos: vec!["app".into(), "programs".into()],
    };
    chain.init(PROGRAM, &params).unwrap();
    chain.at(1, HOUR);
    chain
}

fn sent(chain: &MockChain, key: &[u8], op: Op) -> Result<(), Error> {
    chain
        .submit(Origin::Signed(key.to_vec()), PROGRAM, &op)
        .map(drop)
}

fn unread(chain: &MockChain) -> Vec<(Vec<u8>, u64, u64)> {
    match chain.query(PROGRAM, &Query::Unread) {
        Ok(Reply::Unread(unread)) => (unread.iter().filter_map(Open::read))
            .map(|unread| (unread.node, unread.from, unread.since))
            .collect(),
        other => panic!("Unread answers computers, not {other:?}"),
    }
}

/// An agent asks for a read, and its call waits for the answer.
fn asks(chain: &MockChain, node: &[u8], from: u64) {
    let node = node.to_vec();
    says(chain, Asks::Sends(Op::Read { node, from }));
}

/// The computer answers from the block after the one it was asked in.
fn answers(chain: &MockChain, id: u64, found: Found) {
    let now = chain.env(PROGRAM);
    chain.at(now.height + 1, now.time);
    sent(chain, &DOOR, Op::Answer { id, found }).unwrap();
}

fn heard(chain: &MockChain) -> Option<Result<Vec<u8>, Error>> {
    chain.query(Reader::NAME, &()).unwrap()
}

fn crash(number: u64) -> Open<Crash> {
    Open::from(Crash {
        number,
        count: 1,
        first: HOUR,
        last: HOUR,
        on: vec!["macos".into()],
        report: report().into(),
    })
}

fn page(crashes: Vec<Open<Crash>>, unread: Option<u64>) -> Open<Page> {
    Open::from(Page {
        crashes,
        next: unread,
        unread,
    })
}

fn takes(chain: &MockChain, report: Report) -> Takes {
    let Report { app, program, .. } = report;
    match chain.query(PROGRAM, &Query::Takes { app, program }) {
        Ok(Reply::Takes(takes)) => takes,
        other => panic!("Takes answers whether it is ours, not {other:?}"),
    }
}

fn of(program: &str, commit: &str) -> Report {
    let ran = Ran {
        program: program.into(),
        commit: commit.into(),
        code: RUNS_NOW,
    };
    Report {
        program: Some(Open::from(ran)),
        ..report()
    }
}

#[test]
fn a_computer_is_marked_by_what_it_says_is_left_unread() {
    let chain = chain();
    sent(&chain, &DOOR, Op::Arrived { from: 31 }).unwrap();
    chain.at(2, 2 * HOUR);
    sent(&chain, &DOOR, Op::Arrived { from: 40 }).unwrap();
    assert_eq!(unread(&chain), [(DOOR.to_vec(), 31, HOUR)]);

    let read_from_further_on = Page {
        next: None,
        ..page(vec![crash(42)], Some(31)).read().unwrap()
    };
    let pages = [
        (Open::from(read_from_further_on), Some(31)),
        (page(vec![crash(31)], Some(32)), Some(32)),
        (page(vec![crash(32)], None), None),
    ];
    for (id, (page, left)) in (1..).zip(pages) {
        asks(&chain, &DOOR, 31);
        answers(&chain, id, Found::Page(page.clone()));
        assert_eq!(heard(&chain), Some(Ok(abi::encode(&page))));
        let left = left.map(|from| (DOOR.to_vec(), from, HOUR));
        assert_eq!(unread(&chain), left.into_iter().collect::<Vec<_>>());
    }
    sent(&chain, &DOOR, Op::Arrived { from: 33 }).unwrap();
    assert_eq!(unread(&chain), [(DOOR.to_vec(), 33, 2 * HOUR)]);
}

/// The door lands `Arrived` before it keeps the crash, so its folder may hold nothing after all.
#[test]
fn a_mark_with_nothing_behind_it_goes_with_the_first_read() {
    let chain = chain();
    sent(&chain, &DOOR, Op::Arrived { from: 1 }).unwrap();
    asks(&chain, &DOOR, 1);
    answers(&chain, 1, Found::Page(page(Vec::new(), None)));
    assert!(unread(&chain).is_empty());
}

#[test]
fn a_computer_that_counts_from_the_start_again_is_read_from_there() {
    let chain = chain();
    for from in [31, 1] {
        sent(&chain, &DOOR, Op::Arrived { from }).unwrap();
    }
    assert_eq!(unread(&chain), [(DOOR.to_vec(), 1, HOUR)]);
}

#[test]
fn a_read_that_failed_says_so_and_leaves_all_unread() {
    let chain = chain();
    sent(&chain, &DOOR, Op::Arrived { from: 1 }).unwrap();
    asks(&chain, &DOOR, 1);
    answers(&chain, 1, Found::Failed("the disk is full".into()));
    let refused = heard(&chain).unwrap().unwrap_err();
    assert!(refused.message.contains("the disk is full"), "{refused:?}");
    assert_eq!(unread(&chain).len(), 1);
}

#[test]
fn a_read_that_is_let_go_is_over_and_leaves_all_unread() {
    let chain = chain();
    sent(&chain, &DOOR, Op::Arrived { from: 1 }).unwrap();
    asks(&chain, &DOOR, 1);
    says(&chain, Asks::LetsGo);
    let over = heard(&chain).unwrap().unwrap_err();
    assert_eq!(over.code, pending_trait::WITHDRAWN);
    chain.at(2, 2 * HOUR);
    let found = Found::Page(page(vec![crash(1)], None));
    sent(&chain, &DOOR, Op::Answer { id: 1, found }).unwrap_err();
    assert_eq!(unread(&chain), [(DOOR.to_vec(), 1, HOUR)]);
}

#[test]
fn what_a_computer_kept_is_unread_no_more_once_it_left() {
    let chain = chain();
    for door in [DOOR, OTHER_DOOR] {
        sent(&chain, &door, Op::Arrived { from: 1 }).unwrap();
    }
    asks(&chain, &DOOR, 1);
    assert_eq!(heard(&chain), None, "it waits for the computer");
    let lost = Op::Lost {
        node: DOOR.to_vec(),
        limit: 20,
    };
    sent(&chain, ADA, lost).unwrap();
    assert_eq!(unread(&chain).len(), 2, "it places it still");
    assert_eq!(heard(&chain), None);

    let leaves = halo_role::Op::TakeOut {
        node: DOOR.to_vec(),
    };
    chain
        .submit(Origin::Signed(ADA.to_vec()), abi::role::HALO, &leaves)
        .unwrap();
    let halo = Origin::Program(abi::role::HALO.into());
    let told = placed_trait::takes_less(DOOR.to_vec());
    chain.submit_raw(halo, PROGRAM, told).unwrap();
    assert!(heard(&chain).unwrap().is_err());
    assert_eq!(unread(&chain), [(OTHER_DOOR.to_vec(), 1, HOUR)]);
    asks(&chain, &DOOR, 1);
    let refused = heard(&chain).unwrap().unwrap_err();
    assert_eq!(refused.code, code::NOT_FOUND);
}

#[test]
fn only_a_computer_that_places_it_says_what_came_and_only_the_one_asked_answers() {
    let chain = chain();
    for key in [&STRANGER[..], ADA] {
        let refused = sent(&chain, key, Op::Arrived { from: 1 }).unwrap_err();
        assert_eq!(refused.code, code::UNAUTHORIZED);
    }
    assert!(unread(&chain).is_empty());
    asks(&chain, &DOOR, 1);
    for key in [&STRANGER[..], ADA, &OTHER_DOOR] {
        let found = Found::Page(page(vec![crash(1)], None));
        sent(&chain, key, Op::Answer { id: 1, found }).unwrap_err();
    }
    assert_eq!(heard(&chain), None);
}

#[test]
fn only_what_was_built_from_a_commit_here_is_ours() {
    let chain = chain();
    let nobodys = "0".repeat(40);
    let of_the_app = Report {
        program: None,
        ..report()
    };
    for report in [report(), of_the_app] {
        assert_eq!(takes(&chain, report), Takes::Ours);
    }
    let somebodys_app = Report {
        app: nobodys.clone(),
        ..report()
    };
    for report in [
        somebodys_app,
        of("ducktape-industries/pages", &nobodys),
        of("harbor/tides", PAGES),
    ] {
        let took = takes(&chain, report);
        assert!(matches!(took, Takes::NotOurs { .. }), "{took:?}");
    }
}

#[test]
fn it_is_set_with_a_repository_or_refused() {
    let chain = chain();
    let refused = chain.init(PROGRAM, &Params::default()).unwrap_err();
    assert_eq!(refused.code, code::INVALID_INPUT);
}

/// Metrics asks in JSON and reads the answer at that place, a list as its length. One that isn't there would
/// wake nobody.
#[test]
fn each_computer_with_something_unread_counts_in_the_figure() {
    let chain = chain();
    let own = <Crashes as figures_trait::Figures>::figures().remove(0);
    let source = own.figure.source;
    let queries = borsh::schema_container_of::<Query>();
    let asked = serde_json::from_str(&source.query).unwrap();
    let asked = borsh_json::encode(&queries, queries.declaration(), "query", &asked).unwrap();
    let counted = || {
        let query = abi::decode::<Query>(&asked).unwrap();
        let answer: Reply = chain.query(PROGRAM, &query).unwrap();
        let replies = borsh::schema_container_of::<Reply>();
        let answer = abi::encode(&answer);
        let answer = borsh_json::decode(&replies, replies.declaration(), "reply", &answer).unwrap();
        answer
            .pointer(&source.at)
            .unwrap()
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(counted(), 0);
    sent(&chain, &DOOR, Op::Arrived { from: 1 }).unwrap();
    assert_eq!(counted(), 1);
}
