//! The page over a fake host: a pack whose programs calls its identity and that its crosspond, on a
//! network that runs the old of them all, and release's arrivals on one that runs release.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use borsh::schema::BorshSchemaContainer;
use halo::{Capability, Contract as Halo, Grants};
use program::requires::{self, Stated, StatedHalo};
use program::schema::{CALLS_SECTION, Callee, Calls, Interface};
use programs::{Change, Holder, NOTICE, Op, PageResponse, Pending, Programs, Scheduled};
use release::Release;
use valset::protocol::{Founding, Start};
use valset::{Motion, Valset};
use view::methods::catalog::{CatalogPage, Offered, PackPage, Packed};
use view::methods::{
    BlobSection, ChainCatalog, ChainHeads, ChainPack, Head, HostMethods, HostSession, Hosted,
    Method, OpCatalogPut, Sectioned, Session, Submit, refusal,
};
use view::prelude::Query as Asked;
use view::prelude::*;
use view::testing::TestAppContext;

use crate::Updates;

const CROSSPOND: &str = "ducktape-industries/crosspond";
const HEIGHT: u64 = 10;
const LIVE: u8 = 1;
const WEB: u8 = 21;
const IDENTITY: u8 = 11;
const NEW_CROSSPOND: u8 = 12;
const NEW_PROGRAMS: u8 = 13;
const NEW_CHAT: u8 = 14;
const NEEDS_RANK: u8 = 15;
const RANK: &str = "ducktape-industries/rank";
const CHAT: &str = "ducktape-industries/chat";
const MESSAGING: &str = "crosspond/messaging";
const OLDER_APP: &str = "This app is older than this view. Update the app to see everything.";

mod old {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Carry,
    }
}

mod new {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Carry,
        CarryEveryNetwork,
    }
}

#[allow(dead_code)]
#[derive(borsh::BorshSchema)]
enum Asks {
    Links,
}

#[allow(dead_code)]
#[derive(borsh::BorshSchema)]
enum Answers {
    Links(u64),
}

fn interface<O: borsh::BorshSchema>() -> Vec<u8> {
    borsh::to_vec(&BorshSchemaContainer::for_type::<
        Interface<O, Asks, Answers, ()>,
    >())
    .unwrap()
}

fn blob(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha256([byte; 32])
}

fn code(byte: u8) -> String {
    schedule_view::code_id(&blob(byte))
}

fn offered(id: &str, title: &str, byte: u8) -> Offered {
    Offered {
        id: id.to_owned(),
        title: title.to_owned(),
        summary: format!("{title} summary"),
        code: code(byte),
        code_len: 9,
        ..Offered::default()
    }
}

fn section(code_asked: &str, name: &str, takes_connections: &[u8]) -> Vec<u8> {
    let runs_the_old = code_asked == code(LIVE);
    if name == requires::SECTION {
        let needy = code_asked == code(NEEDS_RANK);
        let mut takes = takes_connections.iter();
        let takes = takes.any(|byte| code_asked == code(*byte));
        return requires::write(&Stated {
            programs: needy.then(|| RANK.to_owned()).into_iter().collect(),
            halo: takes.then(|| StatedHalo {
                grants: vec![Capability::Submit, Capability::Lane],
                targets: Vec::new(),
                optional: Vec::new(),
            }),
        });
    }
    if name != CALLS_SECTION {
        return match runs_the_old {
            true => interface::<old::Op>(),
            false => interface::<new::Op>(),
        };
    }
    let calls = [
        (IDENTITY, CROSSPOND),
        (IDENTITY, RANK),
        (NEEDS_RANK, RANK),
        (NEW_PROGRAMS, "identity"),
    ];
    let calls: Calls = calls
        .into_iter()
        .filter(|(caller, _)| code_asked == code(*caller))
        .map(|(_, callee)| (Callee::Program(callee.to_owned()), interface::<new::Op>()))
        .collect();
    borsh::to_vec(&calls).unwrap()
}

fn row(grants: &[Capability]) -> Grants {
    Grants {
        grants: grants.to_vec(),
        targets: Vec::new(),
    }
}

fn receipt(program: &str, outcome: Outcome, nested: Vec<Receipt>) -> Receipt {
    Receipt {
        program: program.into(),
        outcome,
        events: vec![],
        nested,
    }
}

fn done() -> Outcome {
    Outcome::Applied { output: vec![] }
}

fn enacted(change: Outcome) -> Receipt {
    let output = abi::encode(&valset::Voted::Enacted);
    let nested = vec![
        receipt(programs::PROGRAM, change, vec![]),
        receipt(valset::PROGRAM, done(), vec![]),
    ];
    receipt(valset::PROGRAM, Outcome::Applied { output }, nested)
}

fn landed(receipt: Receipt) -> Located {
    Located {
        tx: Tx {
            target: receipt.program.clone(),
            receipt: Some(receipt),
            ..Tx::default()
        },
        ..Located::default()
    }
}

type Rule = fn(&Chain, &Change) -> Result<(), Error>;
type Rows = Vec<(&'static str, Grants)>;

struct Network {
    height: Rc<Cell<u64>>,
    protocol: u64,
    voice: bool,
    needed: u64,
    motions: Vec<valset::Pending>,
    waiting: Vec<Pending>,
    programs_rule: Rule,
    runs: Vec<(&'static str, u8)>,
    accounts_offered: u8,
    crosspond_offered: u8,
    lists: Lists,
    serves: Serves,
    touch: bool,
    takes_connections: Vec<u8>,
    rows: Rows,
    node_refuses: bool,
}

/// Who can say what the node's pack holds.
#[derive(Clone, Copy, Default)]
enum Lists {
    TheWebApp,
    #[default]
    NothingAsTheNodeIsOlder,
    NothingAsTheAppIsOlder,
}

/// What the network's valset says of its web app.
#[derive(Clone, Copy, Default)]
enum Serves {
    #[default]
    NothingKnown,
    NoneVoted,
    Archive(abi::BlobId),
}

impl Default for Network {
    fn default() -> Self {
        Self {
            height: Rc::new(Cell::new(HEIGHT)),
            protocol: abi::version::Version::Bulk as u64,
            voice: true,
            needed: 1,
            motions: Vec::new(),
            waiting: Vec::new(),
            programs_rule: |_, _| Ok(()),
            runs: vec![("identity", 5), (CROSSPOND, 6), ("files", 7)],
            accounts_offered: IDENTITY,
            crosspond_offered: NEW_CROSSPOND,
            lists: Lists::default(),
            serves: Serves::default(),
            touch: false,
            takes_connections: Vec::new(),
            rows: Vec::new(),
            node_refuses: false,
        }
    }
}

#[derive(Default)]
struct Chain {
    runs: Vec<programs::Entry>,
    waiting: Vec<Pending>,
    before_the_frame: Vec<Pending>,
    steps: Vec<Receipt>,
    serves: Serves,
    rows: Rows,
}

type Held = Rc<RefCell<Chain>>;

impl Chain {
    fn running(runs: &[(&'static str, u8)], waiting: Vec<Pending>) -> Held {
        Rc::new(RefCell::new(Chain {
            runs: runs.iter().map(|(id, params)| entry(id, *params)).collect(),
            before_the_frame: waiting.clone(),
            waiting,
            ..Chain::default()
        }))
    }

    fn takes(&mut self, op: Op, by: Option<u64>) {
        match op {
            Op::ScheduleOver { scheduled, .. } => self.waiting.push(Pending {
                height: scheduled.height,
                change: scheduled.change,
                by,
            }),
            Op::Cancel { program, .. } => self
                .waiting
                .retain(|pending| pending.change.program() != program),
            other => panic!("unexpected op: {other:?}"),
        }
    }

    fn votes(&mut self, op: Op, rule: Rule) {
        let taken = match &op {
            Op::ScheduleOver { scheduled, .. } => rule(self, &scheduled.change),
            _ => Ok(()),
        };
        let became = match taken {
            Ok(()) => {
                self.takes(op, None);
                done()
            }
            Err(refusal) => Outcome::Rejected(refusal),
        };
        self.steps.push(enacted(became));
    }

    fn votes_web(&mut self, archive: abi::BlobId) {
        self.serves = Serves::Archive(archive);
        let output = abi::encode(&valset::Voted::Enacted);
        self.steps.push(receipt(
            valset::PROGRAM,
            Outcome::Applied { output },
            vec![],
        ));
    }

    fn allows(&mut self, op: halo::Op, node_refuses: bool) {
        let halo::Op::Grants {
            program,
            grants: Some(grants),
        } = op
        else {
            panic!("unexpected op: {op:?}");
        };
        let became = match node_refuses {
            true => Outcome::Rejected(Error::new("invalid_input", "node 3f9a takes no lane")),
            false => {
                let held = self.rows.iter_mut().find(|(id, _)| *id == program);
                held.expect("a row the test gave").1 = grants;
                done()
            }
        };
        self.steps.push(enacted(became));
    }

    fn row(&self, program: &str) -> Option<Grants> {
        let mut rows = self.rows.iter();
        rows.find(|(id, _)| *id == program)
            .map(|(_, row)| row.clone())
    }

    fn ends_whole(&mut self, changes: Vec<::updates::Named>) -> Result<(), Error> {
        let stands = |named: &&::updates::Named| {
            let mut waiting = self.waiting.iter();
            waiting.any(|pending| pending.change.program() == named.program)
        };
        let standing = changes.iter().filter(stands).count();
        let refusal = Error::new("wrong_state", "only some would stand scheduled");
        let ended = match standing == 0 || standing == changes.len() {
            true => Ok(()),
            false => Err(refusal),
        };
        let outcome = match &ended {
            Ok(()) => done(),
            Err(refusal) => Outcome::Rejected(refusal.clone()),
        };
        self.steps
            .push(receipt(::updates::PROGRAM, outcome, vec![]));
        match ended.is_ok() {
            true => self.before_the_frame = self.waiting.clone(),
            false => self.waiting = self.before_the_frame.clone(),
        }
        ended
    }

    fn last_frame(&mut self) -> Receipt {
        let mut steps = std::mem::take(&mut self.steps);
        if steps.len() == 1 {
            return steps.remove(0);
        }
        let outcome = steps.last().map_or_else(done, |last| last.outcome.clone());
        receipt("$bulk", outcome, steps)
    }

    fn lands(&mut self) {
        for pending in std::mem::take(&mut self.waiting) {
            let (Change::Set(entry) | Change::Publish { entry, .. }) = pending.change else {
                panic!("unexpected change: {:?}", pending.change);
            };
            self.runs.retain(|runs| runs.program != entry.program);
            self.runs.push(entry);
        }
        self.before_the_frame.clear();
    }
}

fn catalog(cx: &TestAppContext, accounts_offered: u8, crosspond_offered: u8) {
    cx.host().handle::<ChainCatalog>(move |_| {
        Ok(CatalogPage {
            offered: vec![
                offered("programs", "Programs", NEW_PROGRAMS),
                offered("identity", "Accounts", accounts_offered),
                offered(CROSSPOND, "Crosspond", crosspond_offered),
                offered("files", "Files", LIVE),
                Offered {
                    roles: vec!["chat".into(), MESSAGING.into()],
                    ..offered(CHAT, "Chat", NEW_CHAT)
                },
            ],
            next: None,
        })
    });
}

fn pack(cx: &TestAppContext, lists: Lists) {
    if matches!(lists, Lists::NothingAsTheAppIsOlder) {
        let kinds = view::methods::ALL.iter().map(|kind| (*kind).to_owned());
        let kinds: Vec<String> = kinds.filter(|kind| kind != ChainPack::KIND).collect();
        cx.host().handle::<HostMethods>(move |()| {
            Ok(Hosted {
                level: view::wire::WIRE_LEVEL - 1,
                kinds: kinds.clone(),
            })
        });
    }
    if !matches!(lists, Lists::TheWebApp) {
        cx.host()
            .refuse::<ChainPack>(refusal::UNKNOWN_REQUEST, "no such method");
        return;
    }
    cx.host().handle::<ChainPack>(|asked| {
        let held = |name: &str, kind: &str, byte| Packed {
            name: name.into(),
            kind: kind.into(),
            blob: code(byte),
            len: 12,
        };
        Ok(match asked.after {
            None => PackPage {
                packed: vec![held("identity", "program", IDENTITY)],
                next: Some("identity".into()),
            },
            Some(_) => PackPage {
                packed: vec![
                    held("later", "of no kind known", 1),
                    held("page", "web", WEB),
                ],
                next: None,
            },
        })
    });
}

fn entry(program: &str, params: u8) -> programs::Entry {
    programs::Entry {
        program: program.into(),
        code: blob(LIVE),
        params: vec![params],
    }
}

fn programs_answer(cx: &TestAppContext, height: Rc<Cell<u64>>, chain: Held) {
    cx.host().handle::<Asked<Programs>>(move |query| {
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: height.get(),
                programs: chain.borrow().runs.clone(),
                views: Vec::new(),
            },
            programs::Query::Scheduled { .. } => programs::Reply::Scheduled(PageResponse {
                height: HEIGHT,
                items: chain.borrow().waiting.clone(),
                next: None,
            }),
            programs::Query::Roles => {
                let filled = [("identity", "identity"), ("chat", CHAT)];
                programs::Reply::Roles(filled.into_iter().collect())
            }
            programs::Query::Owner(name) => programs::Reply::Owner {
                height: HEIGHT,
                holder: Some(match name.as_str() {
                    CROSSPOND => Holder::Account(21),
                    _ => Holder::Vote,
                }),
            },
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn valset_answers(
    cx: &TestAppContext,
    protocol: u64,
    voice: bool,
    needed: u64,
    motions: Vec<valset::Pending>,
    chain: Held,
) {
    cx.host().handle::<Asked<Valset>>(move |query| {
        Ok(match query {
            valset::Query::Voices { .. } => valset::Reply::Voices(match voice {
                true => vec![vec![9; 32]],
                false => Vec::new(),
            }),
            valset::Query::Web => match chain.borrow().serves {
                Serves::NothingKnown => {
                    let why = "valset: Query did not decode";
                    return Err(Error::new(abi::reason::INVALID_INPUT, why));
                }
                Serves::NoneVoted => valset::Reply::Web(None),
                Serves::Archive(archive) => valset::Reply::Web(Some(valset::web::Web {
                    archive,
                    before: None,
                })),
            },
            valset::Query::Motions { .. } | valset::Query::Ballots { .. } => {
                valset::Reply::Motions {
                    needed,
                    page: PageResponse {
                        height: HEIGHT,
                        items: motions.clone(),
                        next: None,
                    },
                }
            }
            valset::Query::ProtocolStart => {
                valset::Reply::ProtocolStart(Some(Start::Created(Founding {
                    genesis: [0; 32],
                    epoch_length: 64,
                    version: protocol,
                })))
            }
            valset::Query::Upgrades { .. } => valset::Reply::Upgrades(PageResponse {
                height: HEIGHT,
                items: Vec::new(),
                next: None,
            }),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn halo_answers(cx: &TestAppContext, chain: Held, takes_connections: Vec<u8>) {
    cx.host().handle::<BlobSection>(move |ask| {
        Ok(Some(Sectioned {
            section: Some(section(&ask.id, &ask.name, &takes_connections)),
        }))
    });
    cx.host().handle::<Asked<Halo>>(move |query| {
        Ok(match query {
            halo::Query::Grants { program } => halo::Reply::Grants(chain.borrow().row(&program)),
            halo::Query::Optional { .. } => {
                let why = "halo: Query did not decode";
                return Err(Error::new(abi::reason::INVALID_INPUT, why));
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn opened(cx: &mut TestAppContext, touch: bool) {
    let session = cx.host().stream::<HostSession>();
    cx.open::<Updates>();
    session.send(Session {
        connected: true,
        signer: "ab".into(),
        account: Some(21),
        ..Session::default()
    });
    cx.simulate_touch(touch);
    cx.run_until_parked();
}

fn network(network: Network) -> TestAppContext {
    on_chain(network).0
}

fn on_chain(network: Network) -> (TestAppContext, Held) {
    let mut cx = TestAppContext::new();
    let chain = Chain::running(&network.runs, network.waiting);
    chain.borrow_mut().serves = network.serves;
    catalog(&cx, network.accounts_offered, network.crosspond_offered);
    pack(&cx, network.lists);
    programs_answer(&cx, network.height, chain.clone());
    valset_answers(
        &cx,
        network.protocol,
        network.voice,
        network.needed,
        network.motions,
        chain.clone(),
    );
    cx.host().handle::<OpCatalogPut>(|_| Ok(()));
    chain.borrow_mut().rows = network.rows;
    halo_answers(&cx, chain.clone(), network.takes_connections);
    let held = chain.clone();
    cx.host().handle::<Submit<Programs>>(move |op| {
        held.borrow_mut().takes(op, Some(21));
        Ok(view::testing::applied(Vec::new()))
    });
    let (voted, rule) = (chain.clone(), network.programs_rule);
    let node_refuses = network.node_refuses;
    cx.host().handle::<Submit<Valset>>(move |op| {
        let mut voted = voted.borrow_mut();
        match op {
            valset::Op::Vote(Motion::Role { role, op }) if role == abi::role::HALO => {
                voted.allows(abi::decode(&op).unwrap(), node_refuses);
            }
            valset::Op::Vote(Motion::Role { op, .. }) => {
                voted.votes(abi::decode(&op).unwrap(), rule);
            }
            valset::Op::Vote(Motion::Web { archive }) => voted.votes_web(archive),
            op => panic!("unexpected op: {op:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    let ended = chain.clone();
    cx.host()
        .handle::<Submit<::updates::Updates>>(move |::updates::Op::Whole { changes }| {
            ended.borrow_mut().ends_whole(changes)?;
            Ok(view::testing::applied(Vec::new()))
        });
    let read = chain.clone();
    cx.host()
        .handle::<ChainTx>(move |_| Ok(Some(landed(read.borrow_mut().last_frame()))));
    opened(&mut cx, network.touch);
    (cx, chain)
}

fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

fn reads(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

fn over(program: &str, code: u8, params: u8, at: u64) -> Op {
    Op::ScheduleOver {
        scheduled: Scheduled {
            height: at,
            change: Change::Set(programs::Entry {
                program: program.into(),
                code: blob(code),
                params: vec![params],
            }),
        },
        expected: Some(blob(LIVE)),
    }
}

fn voted(op: &Op) -> valset::Op {
    valset::Op::Vote(Motion::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(op),
    })
}

fn allowed(program: &str, grants: &[Capability]) -> valset::Op {
    valset::Op::Vote(Motion::Role {
        role: abi::role::HALO.into(),
        op: abi::encode(&halo::Op::Grants {
            program: program.into(),
            grants: Some(row(grants)),
        }),
    })
}

fn whole(at: u64) -> ::updates::Op {
    let named = |program: &str, code| ::updates::Named {
        height: at,
        program: program.into(),
        code: blob(code),
    };
    ::updates::Op::Whole {
        changes: vec![named("identity", IDENTITY), named(CROSSPOND, NEW_CROSSPOND)],
    }
}

#[test]
fn a_network_without_bulks_is_told_the_protocol_comes_first_and_sends_nothing() {
    let mut cx = network(Network {
        protocol: 2,
        ..Network::default()
    });
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "Updates together",
            "These 2 apps update together, all of them or none. This network can do that from protocol 3, so its validators vote that first. Then update them here.",
        ],
    );
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

#[test]
fn a_set_programs_takes_only_in_part_is_undone_whole_naming_each_app_refused_and_why() {
    let (mut cx, chain) = on_chain(Network {
        programs_rule: |_, change| match change.program() {
            CROSSPOND => Err(Error::new("wrong_state", "its name is on hold")),
            _ => Ok(()),
        },
        ..Network::default()
    });
    press(&mut cx, "updates-check");
    press(&mut cx, "updates-update");
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at)]
    );
    reads(
        &cx,
        &["Crosspond: Vote passed, change refused: wrong_state: its name is on hold"],
    );
    let texts = cx.texts();
    let says_why = texts
        .iter()
        .any(|text| text.contains("only some would stand scheduled"));
    assert!(says_why, "{texts:?}");
    let blames_accounts = texts.iter().any(|text| text.starts_with("Accounts: "));
    assert!(!blames_accounts, "{texts:?}");
    assert!(chain.borrow().waiting.is_empty());
    assert!(cx.find("updates-take-back").is_none(), "{texts:?}");
    assert!(cx.find("updates-update").is_some(), "{texts:?}");
}

fn takes_no_role_with_a_slash_until_updated(chain: &Chain, change: &Change) -> Result<(), Error> {
    let mut runs = chain.runs.iter();
    let is_old = runs.any(|runs| runs.program == "programs" && runs.code == blob(LIVE));
    let Change::Publish { roles, .. } = change else {
        return Ok(());
    };
    let unknown = roles.iter().find(|role| role.contains('/'));
    match unknown.filter(|_| is_old) {
        Some(role) => Err(Error::new(
            "invalid",
            format!("{role:?} is not a role name: 1..=64 of [a-z0-9_-]"),
        )),
        None => Ok(()),
    }
}

fn scheduled_by_vote(cx: &TestAppContext) -> Vec<Change> {
    let votes = cx.host().requests::<Submit<Valset>>().into_iter();
    votes
        .map(|vote| match vote {
            valset::Op::Vote(Motion::Role { op, .. }) => match abi::decode(&op).unwrap() {
                Op::ScheduleOver { scheduled, .. } => scheduled.change,
                other => panic!("unexpected op: {other:?}"),
            },
            other => panic!("unexpected vote: {other:?}"),
        })
        .collect()
}

#[test]
fn an_app_an_older_programs_may_refuse_waits_until_the_packs_programs_has_landed() {
    let height = Rc::new(Cell::new(HEIGHT));
    let (mut cx, chain) = on_chain(Network {
        height: height.clone(),
        programs_rule: takes_no_role_with_a_slash_until_updated,
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        ..Network::default()
    });
    press(&mut cx, "update-ducktape-industries/chat");
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "Updates first",
            "Update 3 apps",
            "Chat goes after Programs: the Programs this network runs now may refuse a change made for the new one. Check Chat again once Programs has landed.",
        ],
    );
    press(&mut cx, "updates-update");
    let first = scheduled_by_vote(&cx);
    let named: Vec<&str> = first.iter().map(Change::program).collect();
    assert_eq!(named, ["programs", "identity", CROSSPOND]);
    assert_eq!(chain.borrow().waiting.len(), 3, "{:?}", cx.texts());
    assert!(cx.find("updates-check").is_none(), "{:?}", cx.texts());

    let at = HEIGHT + 2 * NOTICE;
    height.set(at);
    chain.borrow_mut().lands();
    cx.host().stream::<ChainHeads>().send(Head {
        height: at,
        ..Head::default()
    });
    cx.run_until_parked();
    press(&mut cx, "updates-check");
    reads(&cx, &["Update Chat"]);
    press(&mut cx, "updates-update");
    let sent = scheduled_by_vote(&cx);
    let Some(Change::Publish { entry, roles }) = sent.last() else {
        panic!("{sent:?}");
    };
    assert_eq!((entry.program.as_str(), sent.len()), (CHAT, 4));
    assert_eq!(roles, &["chat", MESSAGING]);
    assert_eq!(chain.borrow().waiting.len(), 1, "{:?}", cx.texts());
}

#[test]
fn an_app_checked_while_the_packs_programs_is_landing_waits_for_it() {
    let at = HEIGHT + 2 * NOTICE;
    let Op::ScheduleOver { scheduled, .. } = over("programs", NEW_PROGRAMS, 4, at) else {
        panic!("a change over the live code");
    };
    let mut cx = network(Network {
        runs: vec![("programs", 4), (CHAT, 8)],
        waiting: vec![Pending {
            height: at,
            change: scheduled.change,
            by: None,
        }],
        ..Network::default()
    });
    press(&mut cx, "update-ducktape-industries/chat");
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "lands at block 130",
            "waits",
            "Chat goes after Programs: the Programs this network runs now may refuse a change made for the new one. Check Chat again once Programs has landed.",
        ],
    );
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_set_is_checked_then_updated_by_one_press_and_taken_back_by_one() {
    let mut cx = network(Network::default());
    reads(
        &cx,
        &[
            "2 differ from this node's pack · you hold a validator vote",
            "Check all · 2",
            "Same as the pack",
            &code(LIVE),
            &code(IDENTITY),
        ],
    );
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "Updates together",
            &code(NEW_CROSSPOND),
            "Your vote",
            "Update 2 apps",
            "Checked: the new code fits what runs, once these 2 apps update together.",
        ],
    );
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());

    let at = HEIGHT + 2 * NOTICE;
    press(&mut cx, "updates-update");
    let mut votes = vec![
        voted(&over("identity", IDENTITY, 5, at)),
        voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
    ];
    assert_eq!(cx.host().requests::<Submit<Valset>>(), votes);
    reads(&cx, &["lands at block 130"]);
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());

    press(&mut cx, "updates-take-back");
    votes.extend(["identity", CROSSPOND].map(|program| {
        voted(&Op::Cancel {
            height: at,
            program: program.into(),
        })
    }));
    assert_eq!(cx.host().requests::<Submit<Valset>>(), votes);
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at), whole(at)]
    );
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());
}

fn voted_web() -> valset::Op {
    valset::Op::Vote(Motion::Web { archive: blob(WEB) })
}

#[test]
fn the_packs_web_app_is_one_of_the_updates_and_goes_up_by_the_same_press() {
    let mut cx = network(Network {
        lists: Lists::TheWebApp,
        serves: Serves::Archive(blob(LIVE)),
        ..Network::default()
    });
    reads(
        &cx,
        &[
            "3 differ from this node's pack · you hold a validator vote",
            "Web app",
        ],
    );
    press(&mut cx, "updates-check-all");
    reads(
        &cx,
        &[
            "Update 3 apps",
            "Checked: the new code fits what runs, once these 2 apps update together. The web app goes up as soon as the vote passes.",
        ],
    );
    press(&mut cx, "updates-update");
    let at = HEIGHT + 2 * NOTICE;
    let votes = vec![
        voted(&over("identity", IDENTITY, 5, at)),
        voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
        voted_web(),
    ];
    assert_eq!(cx.host().requests::<Submit<Valset>>(), votes);
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at)]
    );
    press(&mut cx, "update-web");
    reads(&cx, &["Updating", "Up to date", &code(WEB)]);
}

#[test]
fn a_network_that_voted_for_no_web_app_writes_its_first_record_by_that_press() {
    let mut cx = network(Network {
        lists: Lists::TheWebApp,
        serves: Serves::NoneVoted,
        ..Network::default()
    });
    press(&mut cx, "update-web");
    assert!(!cx.has_text("Live code"), "{:?}", cx.texts());
    press(&mut cx, "updates-check");
    press(&mut cx, "updates-update");
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![voted_web()]);
    assert!(
        cx.host()
            .requests::<Submit<::updates::Updates>>()
            .is_empty()
    );
    reads(&cx, &["Live code", &code(WEB)]);
}

#[test]
fn a_holders_own_updates_do_not_wait_for_the_vote_the_web_app_takes() {
    let mut cx = network(Network {
        runs: vec![(CROSSPOND, 6), ("files", 7)],
        lists: Lists::TheWebApp,
        serves: Serves::NoneVoted,
        needed: 3,
        ..Network::default()
    });
    press(&mut cx, "updates-check-all");
    press(&mut cx, "updates-update");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![voted_web()]);
}

#[test]
fn a_holder_with_no_voice_updates_their_own_and_is_told_only_the_web_app_is_not_theirs() {
    let mut cx = network(Network {
        runs: vec![(CROSSPOND, 6), ("files", 7)],
        lists: Lists::TheWebApp,
        serves: Serves::NoneVoted,
        voice: false,
        ..Network::default()
    });
    press(&mut cx, "updates-check-all");
    reads(&cx, &["Update Crosspond"]);
    press(&mut cx, "updates-update");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    reads(
        &cx,
        &["You cannot update Web app: its holder or the validators' vote does."],
    );
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());
}

#[test]
fn without_bulks_the_web_app_waits_for_a_press_of_its_own() {
    let mut cx = network(Network {
        runs: vec![(CROSSPOND, 6), ("files", 7)],
        lists: Lists::TheWebApp,
        serves: Serves::NoneVoted,
        protocol: 2,
        ..Network::default()
    });
    press(&mut cx, "updates-check-all");
    press(&mut cx, "updates-update");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    reads(&cx, &["Update Web app"]);
    press(&mut cx, "updates-update");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![voted_web()]);
}

#[test]
fn an_older_app_node_or_valset_lists_no_web_app_and_updates_the_rest() {
    let older = [
        (Lists::NothingAsTheAppIsOlder, Serves::NoneVoted),
        (Lists::NothingAsTheNodeIsOlder, Serves::NoneVoted),
        (Lists::TheWebApp, Serves::NothingKnown),
    ];
    for (lists, serves) in older {
        let cx = network(Network {
            lists,
            serves,
            ..Network::default()
        });
        assert!(cx.find("update-web").is_none(), "{:?}", cx.texts());
        assert!(!cx.has_text(OLDER_APP), "{:?}", cx.texts());
        reads(&cx, &["Check all · 2"]);
    }
}

fn pending(op: &Op, voter: u8) -> valset::Pending {
    let valset::Op::Vote(motion) = voted(op) else {
        panic!("{op:?}");
    };
    valset::Pending {
        motion,
        voters: vec![vec![voter; 32]],
    }
}

#[test]
fn a_vote_that_ran_out_of_blocks_holds_no_other_app_and_is_offered_again() {
    let at = HEIGHT + 1;
    let height = Rc::new(Cell::new(HEIGHT));
    let mut cx = network(Network {
        height: height.clone(),
        needed: 3,
        motions: vec![pending(&over("identity", IDENTITY, 5, at), 9)],
        ..Network::default()
    });
    reads(&cx, &["Vote gathering", "Check all · 1"]);
    press(&mut cx, "update-ducktape-industries/crosspond");
    press(&mut cx, "updates-check");
    reads(&cx, &["Update Crosspond"]);
    assert!(cx.find("updates-take-back").is_none(), "{:?}", cx.texts());
    height.set(at);
    cx.host().stream::<ChainHeads>().send(Head {
        height: at,
        ..Head::default()
    });
    cx.run_until_parked();
    reads(&cx, &["Check all · 2"]);
}

#[test]
fn a_cancel_other_validators_still_owe_shows_its_votes_and_what_can_still_pass() {
    let at = HEIGHT + 3 * NOTICE;
    let cancel = Op::Cancel {
        height: at,
        program: "identity".into(),
    };
    let Op::ScheduleOver { scheduled, .. } = over("identity", IDENTITY, 5, at) else {
        panic!("a change over the live code");
    };
    let cx = network(Network {
        needed: 3,
        waiting: vec![Pending {
            height: at,
            change: scheduled.change,
            by: None,
        }],
        motions: vec![
            pending(&cancel, 9),
            pending(&over(CROSSPOND, NEW_CROSSPOND, 6, at), 2),
        ],
        ..Network::default()
    });
    reads(
        &cx,
        &[
            "lands at block 190; 1 of 3 votes to take it back",
            "1 of 3 votes, more needed",
            "A vote already cast cannot be withdrawn: it can still pass before block 190.",
        ],
    );
    assert!(cx.find("updates-take-back").is_none(), "{:?}", cx.texts());
}

#[test]
fn new_code_that_does_not_fit_what_runs_is_refused_with_its_reason_and_offers_no_update() {
    let mut cx = network(Network {
        crosspond_offered: LIVE,
        ..Network::default()
    });
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &["Not updated", "Nothing was scheduled.", "Check again"],
    );
    let texts = cx.texts();
    let says_why = texts
        .iter()
        .any(|text| text.starts_with("Accounts: it calls ducktape-industries/crosspond"));
    assert!(says_why, "{texts:?}");
    assert!(cx.find("updates-update").is_none(), "{texts:?}");
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

#[test]
fn new_code_that_needs_what_the_network_does_not_run_offers_no_update() {
    let mut cx = network(Network {
        accounts_offered: NEEDS_RANK,
        ..Network::default()
    });
    press(&mut cx, "updates-check");
    let why = "Accounts: it calls ducktape-industries/rank, which does not run here";
    let texts = cx.texts();
    assert!(texts.iter().any(|text| text.starts_with(why)), "{texts:?}");
    assert!(cx.find("updates-update").is_none(), "{texts:?}");
}

#[test]
fn a_reader_without_a_vote_reads_whose_the_update_is() {
    let mut cx = network(Network {
        voice: false,
        ..Network::default()
    });
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "Not you",
            "You cannot update Accounts: its holder or the validators' vote does.",
        ],
    );
    assert!(cx.find("updates-update").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_phone_opens_an_app_on_its_own_page_and_checks_it_there() {
    let mut cx = network(Network {
        touch: true,
        ..Network::default()
    });
    assert!(cx.find("updates-detail").is_none(), "{:?}", cx.texts());
    press(&mut cx, "update-ducktape-industries/crosspond");
    assert!(cx.find("updates-detail").is_some(), "{:?}", cx.texts());
    press(&mut cx, "updates-check");
    reads(&cx, &["Update Crosspond"]);
}

const BEFORE: &[Capability] = &[Capability::Http, Capability::Submit];
const AFTER: &[Capability] = &[Capability::Http, Capability::Submit, Capability::Lane];

fn new_accounts_takes_connections() -> Network {
    Network {
        takes_connections: vec![IDENTITY],
        rows: vec![("identity", row(BEFORE))],
        ..Network::default()
    }
}

#[test]
fn an_update_that_does_more_on_a_node_says_so_and_votes_to_allow_it_in_the_same_frame() {
    let (mut cx, chain) = on_chain(new_accounts_takes_connections());
    assert!(cx.find("updates-allow").is_none(), "{:?}", cx.texts());
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "Newly allowed on a node",
            "Part of an app runs on a node, one of the computers that hold this network. The new code does more there. Updating also votes to allow it:",
            "Take connections from other computers",
        ],
    );
    let at = HEIGHT + 2 * NOTICE;
    press(&mut cx, "updates-update");
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        vec![
            voted(&over("identity", IDENTITY, 5, at)),
            voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
            allowed("identity", AFTER),
        ]
    );
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at)]
    );
    assert_eq!(chain.borrow().waiting.len(), 2, "{:?}", cx.texts());
    assert_eq!(chain.borrow().row("identity"), Some(row(AFTER)));
}

#[test]
fn who_updates_while_others_vote_or_an_app_lands_is_shown_what_it_allows() {
    let at = HEIGHT + 3 * NOTICE;
    let crosspond = over(CROSSPOND, NEW_CROSSPOND, 6, at);
    let joins_a_vote = Network {
        needed: 3,
        motions: vec![
            pending(&over("identity", IDENTITY, 5, at), 2),
            pending(&crosspond, 2),
        ],
        ..new_accounts_takes_connections()
    };
    let Op::ScheduleOver { scheduled, .. } = crosspond else {
        panic!("a change over the live code");
    };
    let beside_a_landing = Network {
        waiting: vec![Pending {
            height: at,
            change: scheduled.change,
            by: None,
        }],
        ..new_accounts_takes_connections()
    };
    for moving in [joins_a_vote, beside_a_landing] {
        let mut cx = network(moving);
        press(&mut cx, "updates-check");
        reads(
            &cx,
            &[
                "Stands",
                "Newly allowed on a node",
                "Take connections from other computers",
            ],
        );
        press(&mut cx, "updates-update");
        let votes = cx.host().requests::<Submit<Valset>>();
        assert_eq!(votes.last(), Some(&allowed("identity", AFTER)));
    }
}

#[test]
fn an_update_votes_for_nothing_the_check_did_not_show() {
    let (mut cx, chain) = on_chain(Network {
        rows: vec![("identity", row(AFTER))],
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "updates-check");
    assert!(!cx.has_text("Newly allowed on a node"), "{:?}", cx.texts());
    chain.borrow_mut().rows = vec![("identity", row(BEFORE))];
    press(&mut cx, "updates-update");
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        vec![
            voted(&over("identity", IDENTITY, 5, at)),
            voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
        ]
    );
}

#[test]
fn a_running_app_still_waits_where_its_update_asks_for_nothing_more() {
    let mut cx = network(Network {
        takes_connections: vec![LIVE],
        rows: vec![
            ("identity", row(AFTER)),
            (CROSSPOND, row(BEFORE)),
            ("files", row(AFTER)),
        ],
        ..Network::default()
    });
    press(&mut cx, "update-ducktape-industries/crosspond");
    assert!(cx.find("updates-allow").is_some(), "{:?}", cx.texts());
    press(&mut cx, "updates-check");
    reads(&cx, &["Update Crosspond", "Not allowed on a node yet"]);
    assert!(cx.find("updates-allow").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_update_stays_scheduled_where_a_node_refuses_what_it_newly_does_there() {
    let (mut cx, chain) = on_chain(Network {
        node_refuses: true,
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "updates-check");
    press(&mut cx, "updates-update");
    reads(
        &cx,
        &["Accounts: Vote passed, change refused: invalid_input: node 3f9a takes no lane"],
    );
    assert_eq!(chain.borrow().waiting.len(), 2, "{:?}", cx.texts());
}

#[test]
fn an_app_updated_alone_without_bulks_is_allowed_by_a_vote_of_its_own() {
    let mut cx = network(Network {
        protocol: 2,
        takes_connections: vec![NEW_CROSSPOND],
        rows: vec![(CROSSPOND, row(BEFORE))],
        ..Network::default()
    });
    press(&mut cx, "update-ducktape-industries/crosspond");
    press(&mut cx, "updates-check");
    press(&mut cx, "updates-update");
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        vec![allowed(CROSSPOND, AFTER)]
    );
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<Programs>>(),
        vec![over(CROSSPOND, NEW_CROSSPOND, 6, at)]
    );
    assert!(
        cx.host()
            .requests::<Submit<::updates::Updates>>()
            .is_empty()
    );
}

#[test]
fn a_holder_with_no_vote_updates_and_reads_what_the_vote_has_yet_to_allow() {
    let mut cx = network(Network {
        voice: false,
        takes_connections: vec![NEW_CROSSPOND],
        rows: vec![(CROSSPOND, row(BEFORE))],
        ..Network::default()
    });
    press(&mut cx, "update-ducktape-industries/crosspond");
    press(&mut cx, "updates-check");
    reads(
        &cx,
        &[
            "Not allowed on a node yet",
            "Part of an app runs on a node, one of the computers that hold this network. The new code does more there. Only the validators' vote allows that, and until it does, this does not work:",
        ],
    );
    press(&mut cx, "updates-update");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

fn running_files_waits() -> Network {
    Network {
        takes_connections: vec![LIVE],
        rows: vec![
            ("identity", row(AFTER)),
            (CROSSPOND, row(AFTER)),
            ("files", row(BEFORE)),
        ],
        ..Network::default()
    }
}

#[test]
fn a_running_app_the_network_has_not_allowed_on_a_node_yet_is_allowed_by_one_press() {
    for touch in [false, true] {
        let (mut cx, chain) = on_chain(Network {
            touch,
            ..running_files_waits()
        });
        reads(
            &cx,
            &["2 differ from this node's pack · 1 not allowed yet · you hold a validator vote"],
        );
        press(&mut cx, "update-files");
        reads(
            &cx,
            &[
                "Not allowed yet",
                "Not allowed on a node yet",
                "Take connections from other computers",
            ],
        );
        press(&mut cx, "updates-allow");
        assert_eq!(
            cx.host().requests::<Submit<Valset>>(),
            vec![allowed("files", AFTER)]
        );
        assert_eq!(chain.borrow().row("files"), Some(row(AFTER)));
        assert!(cx.find("updates-allow").is_none(), "{:?}", cx.texts());
        reads(&cx, &["It runs the code this node's pack carries."]);
    }
}

#[test]
fn a_vote_a_node_refuses_leaves_the_app_waiting_and_says_why() {
    let mut cx = network(Network {
        node_refuses: true,
        ..running_files_waits()
    });
    press(&mut cx, "update-files");
    press(&mut cx, "updates-allow");
    reads(
        &cx,
        &["Vote passed, change refused: invalid_input: node 3f9a takes no lane"],
    );
    assert!(cx.find("updates-allow").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_vote_to_allow_shows_how_it_stands_to_who_voted_who_has_not_and_who_cannot() {
    let valset::Op::Vote(motion) = allowed("files", AFTER) else {
        panic!("a vote");
    };
    let gathering = |voter: u8, voice| Network {
        needed: 3,
        voice,
        motions: vec![valset::Pending {
            motion: motion.clone(),
            voters: vec![vec![voter; 32]],
        }],
        ..running_files_waits()
    };
    let mut voted = network(gathering(9, true));
    press(&mut voted, "update-files");
    reads(
        &voted,
        &[
            "1 of 3 votes, more needed",
            "Your vote is in. Other validators allow it on this page too.",
        ],
    );
    assert!(voted.find("updates-allow").is_none(), "{:?}", voted.texts());
    let mut has_not = network(gathering(2, true));
    press(&mut has_not, "update-files");
    reads(&has_not, &["1 of 3 votes, more needed"]);
    let button = has_not.find("updates-allow");
    assert!(button.is_some(), "{:?}", has_not.texts());
    let mut cannot = network(gathering(2, false));
    press(&mut cannot, "update-files");
    reads(
        &cannot,
        &["This does not work until the validators' vote allows it, and you hold no vote."],
    );
    let button = cannot.find("updates-allow");
    assert!(button.is_none(), "{:?}", cannot.texts());
}

#[test]
fn the_votes_to_allow_go_beside_the_web_apps_in_one_frame() {
    let mut cx = network(Network {
        lists: Lists::TheWebApp,
        serves: Serves::Archive(blob(LIVE)),
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "updates-check-all");
    press(&mut cx, "updates-update");
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        vec![
            voted(&over("identity", IDENTITY, 5, at)),
            voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
            allowed("identity", AFTER),
            voted_web(),
        ]
    );
}

fn released(n: u64, app: &str, state: release::State) -> release::Arrival {
    release::Arrival {
        n,
        link: 3,
        released: release::Released {
            channel: "stable".into(),
            n: 40 + n,
            what: release::What::Program {
                name: app.into(),
                code: release::Code {
                    blob: blob(NEW_CROSSPOND),
                    len: 9,
                },
                params: release::Params::Kept,
            },
            note: format!("{app} keeps a draft per thread."),
            source: None,
            tag: None,
        },
        height: 9,
        fetches: Vec::new(),
        state,
        revision: 1,
    }
}

fn arrivals() -> Vec<(release::Arrival, bool)> {
    let review = release::State::Review {
        why: "! op::Carry: a field moved".into(),
        over: blob(LIVE),
    };
    vec![
        (released(1, "identity", release::State::Announced), true),
        (released(2, CROSSPOND, review), false),
    ]
}

fn channels(ring: u64, follows: bool, touch: bool) -> TestAppContext {
    let mut cx = TestAppContext::new();
    catalog(&cx, IDENTITY, NEW_CROSSPOND);
    let runs = [
        ("identity", 5),
        (CROSSPOND, 6),
        ("files", 7),
        (release::PROGRAM, 8),
    ];
    let height = Rc::new(Cell::new(HEIGHT));
    let chain = Chain::running(&runs, Vec::new());
    programs_answer(&cx, height, chain.clone());
    let taken = ["identity", CROSSPOND, release::PROGRAM].map(|id| (id, row(AFTER)));
    chain.borrow_mut().rows = taken.into_iter().chain([("files", row(BEFORE))]).collect();
    halo_answers(&cx, chain.clone(), vec![LIVE]);
    valset_answers(
        &cx,
        abi::version::Version::Bulk as u64,
        true,
        1,
        Vec::new(),
        chain,
    );
    cx.host().handle::<Asked<Release>>(move |query| {
        Ok(match query {
            release::Query::Latest { asker, .. } => {
                let arrivals = match follows {
                    true => arrivals(),
                    false => Vec::new(),
                };
                let newest = arrivals
                    .into_iter()
                    .map(|(arrival, waits_for_go)| release::Newest {
                        arrival,
                        waits_for_go,
                        gives_go: asker == Some(ring),
                    });
                release::Reply::Latest(PageResponse {
                    height: HEIGHT,
                    items: newest.collect(),
                    next: None,
                })
            }
            release::Query::Follows { .. } => {
                let follow = release::Follow {
                    link: 3,
                    channel: "stable".into(),
                    auto: false,
                    ring: Some(ring),
                    state: release::Following::Following,
                };
                release::Reply::Follows(PageResponse {
                    height: HEIGHT,
                    items: follows.then_some(follow).into_iter().collect(),
                    next: None,
                })
            }
            other => panic!("unexpected release query: {other:?}"),
        })
    });
    let pages = Cell::new(0);
    cx.host().handle::<Submit<Release>>(move |_| {
        let next = (pages.get() == 0).then(|| "program:identity".to_owned());
        pages.set(pages.get() + 1);
        Ok(view::testing::applied(abi::encode(&next)))
    });
    opened(&mut cx, touch);
    cx
}

#[test]
fn update_all_says_go_page_by_page_and_leaves_the_update_in_review_to_its_agent() {
    for touch in [false, true] {
        let mut cx = channels(21, true, touch);
        reads(
            &cx,
            &[
                "2 updates from stable · 1 not allowed yet",
                "Update",
                "In review",
                "Update all · 1",
                "1 update breaks what runs now, so an agent reviews it first.",
            ],
        );
        press(&mut cx, "updates-update-all");
        assert_eq!(
            cx.host().requests::<Submit<Release>>(),
            vec![
                release::Op::GoLatest { after: None },
                release::Op::GoLatest {
                    after: Some("program:identity".into())
                },
            ]
        );
    }
}

#[test]
fn an_update_shows_its_release_its_code_and_where_it_stands() {
    let mut cx = channels(21, true, false);
    press(&mut cx, "update-ducktape-industries/crosspond");
    reads(
        &cx,
        &[
            &code(LIVE),
            &code(NEW_CROSSPOND),
            "ducktape-industries/crosspond keeps a draft per thread.",
            "stable · release 42",
            "held for an agent's review, not applied: ! op::Carry: a field moved",
        ],
    );
    assert!(cx.find("updates-check").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_reader_the_release_channel_does_not_tell_reads_whose_updates_they_are() {
    let cx = channels(15, true, false);
    assert!(cx.find("updates-update-all").is_none(), "{:?}", cx.texts());
    reads(
        &cx,
        &[
            "Updates are applied by the account the release channel tells, or by whoever holds release's name.",
        ],
    );
}

#[test]
fn a_network_that_follows_no_channel_says_nothing_arrives_until_it_does() {
    let cx = channels(21, false, false);
    reads(
        &cx,
        &[
            "No release channel followed · 1 not allowed yet",
            "This network follows no release channel, so nothing arrives until it does.",
        ],
    );
    assert!(cx.find("updates-update-all").is_none(), "{:?}", cx.texts());
}
