//! The page over a fake host: a pack whose programs calls its identity and that its crosspond, on a
//! network that runs the old of them all, or, on one that runs release, what the networks it follows
//! sent.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use abi::open::Open;
use abi::version::Version;
use crosspond::Crosspond;
use halo::{Capability, Contract as Halo, Grants};
use identity::Identity;
use program::requires::{self, Stated, StatedHalo};
use program::schema::{CALLS_SECTION, Callee, Calls};
use program::since;
use programs::{Change, Holder, NOTICE, Op, PageResponse, Pending, Programs, Scheduled};
use release::Release;
use valset::protocol::{Activation, Binary, Core, Founding, Platform, Start, Upgrade};
use valset::{Motion, Runs, Valset};
use view::methods::catalog::{CORE, CatalogPage, CoreOffer, Offered, PackPage, Packed};
use view::methods::{
    BlobBody, BlobSection, ChainCatalog, ChainCore, ChainDoor, ChainHeads, ChainPacked,
    ChainStatus, Changes, Head, HostMethods, HostSession, Hosted, Method, NamedQuery, NamedSubmit,
    NodeStatus, OpPut, PUTS_OFFERED, PutBlobs, Putting, Sectioned, Session, Submit, Submitted,
    refusal,
};
use view::prelude::Query as Asked;
use view::prelude::*;
use view::testing::TestAppContext;

use crate::{Apps, core_row};

mod parts;
mod releases;

const CROSSPOND: &str = "ducktape-industries/crosspond";
const OLD_PAGE: &str = "ducktape-industries/apps";
const HEIGHT: u64 = 10;
const RELEASE: u64 = 55;
const SEALPOND: u64 = 3;
const SEALGARDEN: u64 = 4;
const TEN_BLOCKS_IN_AT_3_40_PM: u64 = 56_400_000;
const LIVE: u8 = 1;
const WEB: u8 = 21;
const IDENTITY: u8 = 11;
const NEW_CROSSPOND: u8 = 12;
const NEW_PROGRAMS: u8 = 13;
const NEW_CHAT: u8 = 14;
const NEEDS_RANK: u8 = 15;
const NEW_VALSET: u8 = 16;
const NEEDS_NEWER: u8 = 17;
const CALLS_CHAT: u8 = 18;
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
    let interface = abi::section::schema::interface::<O, Asks, Answers>("fake", &[], &[]);
    borsh::to_vec(&interface).unwrap()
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

fn section(
    code_asked: &str,
    name: &str,
    takes_connections: &[u8],
    does: &[Capability],
) -> Option<Vec<u8>> {
    let runs_the_old = code_asked == code(LIVE);
    if name == since::SECTION {
        let needs_newer = code_asked == code(NEEDS_NEWER);
        return needs_newer.then(|| abi::encode(&(RUNNING + 1)));
    }
    if name == requires::SECTION {
        let needy = code_asked == code(NEEDS_RANK);
        let mut takes = takes_connections.iter();
        let takes = takes.any(|byte| code_asked == code(*byte));
        return Some(requires::write(&Stated {
            programs: needy.then(|| RANK.to_owned()).into_iter().collect(),
            roles: Vec::new(),
            halo: takes.then(|| StatedHalo {
                grants: does.to_vec(),
                targets: Vec::new(),
                optional: Vec::new(),
            }),
        }));
    }
    if name != CALLS_SECTION {
        return Some(match runs_the_old {
            true => interface::<old::Op>(),
            false => interface::<new::Op>(),
        });
    }
    let calls = [
        (IDENTITY, CROSSPOND),
        (IDENTITY, RANK),
        (NEEDS_RANK, RANK),
        (CALLS_CHAT, CHAT),
        (NEW_PROGRAMS, "identity"),
    ];
    let calls: Calls = calls
        .into_iter()
        .filter(|(caller, _)| code_asked == code(*caller))
        .map(|(_, callee)| (Callee::Program(callee.to_owned()), interface::<new::Op>()))
        .collect();
    Some(borsh::to_vec(&calls).unwrap())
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
    motions: Vec<valset::Waiting>,
    waiting: Vec<Pending>,
    programs_rule: Rule,
    runs: Vec<(&'static str, u8)>,
    renames: Option<Vec<(&'static str, &'static str)>>,
    lists_the_old_page: bool,
    accounts_offered: u8,
    crosspond_offered: u8,
    /// What its node's catalog offers after the apps of every test.
    offers: Vec<Offered>,
    /// The roles it gave beside those of every test.
    fills: Vec<(&'static str, &'static str)>,
    lists: Lists,
    serves: Serves,
    core: Option<Cores>,
    touch: bool,
    takes_connections: Vec<u8>,
    does: Vec<Capability>,
    rows: Rows,
    node_refuses: bool,
    releases: Option<Releases>,
    /// What its host answers otherwise than in every test.
    otherwise: fn(&TestAppContext),
    /// Whether its programs know only the questions they answered on 20 December.
    founded_then: bool,
}

/// What a network that runs release follows, and what was sent to it.
struct Releases {
    /// The name release runs by here.
    program: &'static str,
    follows: Vec<release::Follow>,
    linked: Option<Vec<u64>>,
    may_update: Option<bool>,
    has_asked: bool,
    arrivals: Vec<release::Arrival>,
    ring: u64,
    is_held: bool,
}

/// What the network's node offers of its core, what its validators voted and what each node says.
#[derive(Clone)]
struct Cores {
    offers: CoreOffer,
    voted: Option<Core>,
    nodes: Vec<Option<Runs>>,
    /// Whether the network's valset knows what a node runs.
    heard: bool,
}

const OLD_CORE: u8 = 31;
const NEW_CORE: u8 = 33;
const MINE: [u8; 32] = [9; 32];
const DECISIONS: u64 = 4;

fn platforms(node: u8) -> Vec<Platform> {
    let binary = |byte| Binary {
        blob: blob(byte),
        len: 3,
    };
    vec![Platform {
        name: "linux-x86_64".into(),
        node: binary(node),
        halo: binary(node + 1),
    }]
}

fn build(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha1([byte; 20])
}

fn runs(core: Option<u8>, commit: u8) -> Option<Runs> {
    Some(Runs {
        commit: Some(build(commit)),
        core: core.map(blob),
        protocol: RUNNING,
    })
}

const RUNNING: u64 = Version::Running as u64;

impl Default for Cores {
    fn default() -> Self {
        Self {
            offers: CoreOffer {
                node: MINE.to_vec(),
                executes: RUNNING,
                commit: Some(schedule_view::code_id(&build(2))),
                platforms: core_row::named(&platforms(NEW_CORE)),
            },
            voted: Some(Core {
                version: RUNNING,
                platforms: platforms(OLD_CORE),
            }),
            nodes: vec![runs(Some(OLD_CORE), 1)],
            heard: true,
        }
    }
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
            protocol: Version::Bulk as u64,
            voice: true,
            needed: 1,
            motions: Vec::new(),
            waiting: Vec::new(),
            programs_rule: |_, _| Ok(()),
            runs: vec![("identity", 5), (CROSSPOND, 6), ("files", 7)],
            renames: Some(Vec::new()),
            lists_the_old_page: false,
            accounts_offered: IDENTITY,
            crosspond_offered: NEW_CROSSPOND,
            offers: Vec::new(),
            fills: Vec::new(),
            lists: Lists::default(),
            serves: Serves::default(),
            core: None,
            touch: false,
            takes_connections: Vec::new(),
            does: vec![Capability::Submit, Capability::Lane],
            rows: Vec::new(),
            node_refuses: false,
            releases: None,
            otherwise: |_| {},
            founded_then: false,
        }
    }
}

#[derive(Default)]
struct Chain {
    runs: Vec<programs::Entry>,
    renames: Option<Vec<(&'static str, &'static str)>>,
    views: Vec<programs::View>,
    waiting: Vec<Pending>,
    before_the_frame: Vec<Pending>,
    decided: Vec<(Vec<u8>, valset::Outcome)>,
    steps: Vec<Receipt>,
    serves: Serves,
    core: Option<Cores>,
    adopted: Vec<Upgrade>,
    rows: Rows,
    releases: Option<Releases>,
    founded_then: bool,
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

    fn knows(&self, program: &str, asked: &[u8]) -> Result<(), Error> {
        let last = match program {
            valset::PROGRAM => abi::encode(&valset::Query::Core { version: 0 }),
            programs::PROGRAM => abi::encode(&programs::Query::Lands(0)),
            _ => abi::encode(&halo::Query::Coordinators),
        };
        match self.founded_then && asked[0] > last[0] {
            true => Err(is_older_than_that(program)),
            false => Ok(()),
        }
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
            Op::LetUpdate { may, .. } => {
                let release = self.release();
                assert!(release.has_asked, "programs refuses the vote then");
                release.may_update = Some(may);
            }
            other => panic!("unexpected op: {other:?}"),
        }
    }

    fn release(&mut self) -> &mut Releases {
        let releases = self.releases.as_mut();
        releases.expect("a network that runs release")
    }

    fn holds_release(&self, name: &str) -> bool {
        let releases = self.releases.as_ref();
        releases.is_some_and(|releases| releases.is_held && releases.program == name)
    }

    fn votes(&mut self, op: Op, rule: Rule) {
        let taken = match &op {
            Op::ScheduleOver { scheduled, .. } => rule(self, &scheduled.change),
            _ => Ok(()),
        };
        let asked = abi::encode(&op);
        if taken.is_ok() {
            self.takes(op, None);
        }
        self.decides(asked, taken);
    }

    fn decides(&mut self, asked: Vec<u8>, taken: Result<(), Error>) {
        let (became, decided) = match taken {
            Ok(()) => (done(), valset::Outcome::Applied),
            Err(refusal) => {
                let decided = valset::Outcome::Refused {
                    code: refusal.code.clone(),
                    why: refusal.message.clone(),
                };
                (Outcome::Rejected(refusal), decided)
            }
        };
        self.decided.push((asked, decided));
        self.steps.push(enacted(became));
    }

    fn votes_release(&mut self, op: Vec<u8>) {
        self.release().takes(abi::decode(&op).unwrap());
        self.decides(op, Ok(()));
    }

    fn votes_web(&mut self, archive: abi::BlobId) {
        self.serves = Serves::Archive(archive);
        self.voted_beside();
    }

    fn votes_core(&mut self, platforms: Vec<Platform>) {
        let core = self.core.as_mut().expect("a network that knows its core");
        core.voted = Some(Core {
            version: RUNNING,
            platforms,
        });
        self.voted_beside();
    }

    fn voted_beside(&mut self) {
        let output = abi::encode(&valset::Voted::Enacted);
        self.steps.push(receipt(
            valset::PROGRAM,
            Outcome::Applied { output },
            vec![],
        ));
    }

    fn allows(&mut self, op: halo::Op, node_refuses: bool) {
        let asked = abi::encode(&op);
        let halo::Op::Grants {
            program,
            grants: Some(grants),
        } = op
        else {
            panic!("unexpected op: {op:?}");
        };
        let taken = match node_refuses {
            true => Err(Error::new("invalid_input", "node 3f9a takes no lane")),
            false => {
                let held = self.rows.iter_mut().find(|(id, _)| *id == program);
                held.expect("a row the test gave").1 = grants;
                Ok(())
            }
        };
        self.decides(asked, taken);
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
            match pending.change {
                Change::Set(entry) | Change::Publish { entry, .. } => {
                    self.runs.retain(|runs| runs.program != entry.program);
                    self.runs.push(entry);
                }
                Change::RemoveView(name) => self.views.retain(|view| view.name != name),
                change => panic!("unexpected change: {change:?}"),
            }
        }
        self.before_the_frame.clear();
    }
}

fn is_over(follow: &release::Follow, link: u64, channel: &str) -> bool {
    follow.link == link && follow.channel == channel
}

impl Releases {
    fn takes(&mut self, op: release::Op) {
        match op {
            release::Op::Follow {
                link,
                channel,
                auto,
                ring,
            } => self.follows.push(release::Follow {
                link,
                channel,
                auto,
                ring,
                state: release::Following::Following,
            }),
            release::Op::Unfollow { link, channel } => {
                let follows = &mut self.follows;
                follows.retain(|follow| !is_over(follow, link, &channel));
            }
            release::Op::Settings {
                link,
                channel,
                auto,
                ring,
            } => {
                let mut follows = self.follows.iter_mut();
                let follow = follows.find(|follow| is_over(follow, link, &channel));
                let follow = follow.expect("a followed channel");
                (follow.auto, follow.ring) = (auto, ring);
            }
            release::Op::Go { arrival } => {
                let mut arrivals = self.arrivals.iter_mut();
                let arrived = arrivals.find(|arrived| arrived.n == arrival);
                arrived.expect("an arrival").state = release::State::Requesting;
            }
            release::Op::Withdraw { arrival } => {
                let mut arrivals = self.arrivals.iter_mut();
                let arrived = arrivals.find(|arrived| arrived.n == arrival);
                let arrived = arrived.expect("an arrival");
                assert_eq!(arrived.state, release::State::Requesting);
                arrived.state = release::State::Withdrawn;
            }
            other => panic!("unexpected op: {other:?}"),
        }
        let is_automatic = self.follows.iter().any(|follow| follow.auto);
        self.has_asked = is_automatic;
        self.may_update = self.may_update.map(|may| may && is_automatic);
    }

    fn newest(&self, asker: Option<u64>) -> Vec<release::Newest> {
        let newest = self.arrivals.iter().map(|arrived| release::Newest {
            arrival: arrived.clone(),
            waits_for_go: matches!(arrived.state, release::State::Announced),
            gives_go: asker == Some(self.ring),
        });
        newest.collect()
    }
}

fn new_valset() -> Vec<Offered> {
    vec![offered("valset", "Validators", NEW_VALSET)]
}

fn catalog(cx: &TestAppContext, accounts_offered: u8, crosspond_offered: u8, others: Vec<Offered>) {
    cx.host().handle::<ChainCatalog>(move |_| {
        let every_test = vec![
            offered("programs", "Programs", NEW_PROGRAMS),
            offered("identity", "Accounts", accounts_offered),
            offered(CROSSPOND, "Crosspond", crosspond_offered),
            offered("files", "Files", LIVE),
            Offered {
                roles: vec!["chat".into(), MESSAGING.into()],
                ..offered(CHAT, "Chat", NEW_CHAT)
            },
        ];
        Ok(CatalogPage {
            offered: [every_test, others.clone()].concat(),
            next: None,
        })
    });
}

fn pack(cx: &TestAppContext, lists: Lists) {
    if matches!(lists, Lists::NothingAsTheAppIsOlder) {
        let kinds = view::methods::ALL.iter().chain(&[PUTS_OFFERED]);
        let kinds = kinds.map(|kind| (*kind).to_owned());
        let not_yet = [ChainPacked::KIND, ChainCore::KIND];
        let kinds: Vec<String> = kinds
            .filter(|kind| !not_yet.contains(&kind.as_str()))
            .collect();
        cx.host().handle::<HostMethods>(move |()| {
            Ok(Hosted {
                level: view::wire::WIRE_LEVEL - 1,
                kinds: kinds.clone(),
            })
        });
    }
    if !matches!(lists, Lists::TheWebApp) {
        cx.host()
            .refuse::<ChainPacked>(refusal::UNKNOWN_REQUEST, "no such method");
        return;
    }
    cx.host().handle::<ChainPacked>(|asked| {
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

fn offers_core(cx: &TestAppContext, offers: Option<CoreOffer>) {
    match offers {
        Some(offers) => cx.host().handle::<ChainCore>(move |()| Ok(offers.clone())),
        None => cx
            .host()
            .refuse::<ChainCore>(refusal::UNKNOWN_REQUEST, "no such method"),
    }
}

fn holds(put: PutBlobs) -> Result<Putting, Error> {
    Ok(Putting::Held(vec![[7; 32]; put.blobs.len()]))
}

fn put(cx: &TestAppContext, of_the_core: bool) -> Vec<String> {
    let blobs = cx.host().requests::<OpPut>().into_iter();
    let blobs = blobs.flat_map(|put| put.blobs);
    let blobs = blobs.filter(|blob| (blob.kind == CORE) == of_the_core);
    let named = blobs.map(|blob| match blob.body {
        BlobBody::Offered { blob, .. } => blob,
        body => panic!("the node offers what is put: {body:?}"),
    });
    named.collect()
}

fn node_key(at: usize) -> Vec<u8> {
    vec![MINE[0] + at as u8; 32]
}

fn core_answer(chain: &Chain, query: &valset::Query) -> Result<valset::Reply, Error> {
    let is_new = matches!(
        query,
        valset::Query::Running { .. } | valset::Query::Decisions | valset::Query::Core { .. }
    );
    let core = chain.core.as_ref();
    let Some(core) = core.filter(|core| core.heard || !is_new) else {
        let why = "valset: Query did not decode";
        return Err(Error::new(abi::reason::INVALID_INPUT, why));
    };
    let keys = (0..core.nodes.len()).map(node_key);
    Ok(match query {
        valset::Query::Validators => valset::Reply::Validators(keys.collect()),
        valset::Query::Members => valset::Reply::Members(
            keys.map(|key| valset::Member {
                key,
                address: None,
                halo: String::new(),
            })
            .collect(),
        ),
        valset::Query::Running { .. } => valset::Reply::Running(PageResponse {
            height: HEIGHT,
            items: core
                .nodes
                .iter()
                .enumerate()
                .filter_map(|(at, runs)| {
                    Some(valset::Running {
                        key: node_key(at),
                        runs: runs.as_ref().map(valset::Open::of)?,
                    })
                })
                .collect(),
            next: None,
        }),
        valset::Query::Decisions => valset::Reply::Decisions(DECISIONS),
        _ => valset::Reply::Core(core.voted.clone()),
    })
}

fn entry(program: &str, params: u8) -> programs::Entry {
    programs::Entry {
        program: program.into(),
        code: blob(LIVE),
        params: vec![params],
    }
}

fn programs_answer(
    cx: &TestAppContext,
    height: Rc<Cell<u64>>,
    fills: Vec<(&'static str, &'static str)>,
    chain: Held,
) {
    cx.host().handle::<Asked<Programs>>(move |query| {
        (chain.borrow()).knows(programs::PROGRAM, &abi::encode(&query))?;
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: height.get(),
                programs: chain.borrow().runs.clone(),
                views: chain.borrow().views.clone(),
            },
            programs::Query::Scheduled { .. } => programs::Reply::Scheduled(PageResponse {
                height: HEIGHT,
                items: chain.borrow().waiting.clone(),
                next: None,
            }),
            programs::Query::Renames(_) => {
                let too_old = Error::new(abi::reason::INVALID_INPUT, "the query does not decode");
                let renames = chain.borrow().renames.clone().ok_or(too_old)?;
                let held = |(from, to): (&str, &str)| (from.to_owned(), to.to_owned());
                programs::Reply::Renames(renames.into_iter().map(held).collect())
            }
            programs::Query::Roles => {
                let filled = [("identity", "identity"), ("chat", CHAT)];
                let filled = filled.into_iter().chain(fills.iter().copied());
                let chain = chain.borrow();
                let releases = chain.releases.as_ref();
                let releases = releases.map(|releases| (release::ROLE, releases.program));
                programs::Reply::Roles(filled.chain(releases).collect())
            }
            programs::Query::Owner(name) => programs::Reply::Owner {
                height: HEIGHT,
                holder: Some(match name.as_str() {
                    CROSSPOND => Holder::Account(21),
                    name if chain.borrow().holds_release(name) => Holder::Account(21),
                    _ => Holder::Vote,
                }),
            },
            programs::Query::MayUpdate { .. } => {
                let mut chain = chain.borrow_mut();
                let release = chain.release();
                let Some(may) = release.may_update else {
                    return Err(is_older_than_that(programs::PROGRAM));
                };
                programs::Reply::MayUpdate(release.has_asked.then_some(may))
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn is_older_than_that(program: &str) -> Error {
    let why = format!("{program}: Query did not decode");
    Error::new(abi::reason::INVALID_INPUT, why)
}

fn one_page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: HEIGHT,
        items,
        next: None,
    }
}

fn linked_to(link: u64) -> crosspond::Link {
    let name = match link {
        SEALPOND => "sealpond",
        SEALGARDEN => "sealgarden",
        other => panic!("unexpected link: {other}"),
    };
    crosspond::Link {
        network: [2; 32],
        peer: Some(link),
        name: name.into(),
        epoch_length: 64,
        trusted: 0,
        header: None,
        next_in: 1,
        next_out: 1,
        refused: None,
        closed: false,
        validators: Vec::new(),
    }
}

fn release_answer(releases: &Releases, query: release::Query) -> Result<release::Reply, Error> {
    Ok(match query {
        release::Query::Latest { asker, .. } => {
            release::Reply::Latest(one_page(releases.newest(asker)))
        }
        release::Query::Follows { .. } => {
            release::Reply::Follows(one_page(releases.follows.clone()))
        }
        release::Query::Followable { .. } => match releases.linked.clone() {
            Some(links) => release::Reply::Followable(one_page(links)),
            None => return Err(is_older_than_that(release::PROGRAM)),
        },
        other => panic!("unexpected query: {other:?}"),
    })
}

fn release_answers(cx: &TestAppContext, chain: Held) {
    let held = chain.clone();
    cx.host()
        .handle::<Asked<Identity>>(move |query| match query {
            identity::Query::OfProgram { program } => {
                let held = held.borrow();
                let mut releases = held.releases.iter();
                let is_release = releases.any(|releases| releases.program == program);
                Ok(identity::Reply::Number(is_release.then_some(RELEASE)))
            }
            other => panic!("unexpected query: {other:?}"),
        });
    cx.host().handle::<Asked<Crosspond>>(|query| match query {
        crosspond::Query::Link { link } => Ok(crosspond::Reply::Link(Some(linked_to(link)))),
        other => panic!("unexpected query: {other:?}"),
    });
    let held = chain.clone();
    cx.host()
        .handle::<Asked<Release>>(move |query| release_answer(held.borrow_mut().release(), query));
    cx.host().handle::<NamedQuery>(move |asked| {
        let mut chain = chain.borrow_mut();
        let releases = chain.release();
        assert_eq!(asked.target, releases.program);
        let query = view::methods::decode(&asked.body).unwrap();
        let answer = release_answer(releases, query)?;
        Ok(view::methods::encode(&answer))
    });
}

fn valset_answers(
    cx: &TestAppContext,
    protocol: u64,
    voice: bool,
    needed: u64,
    motions: Vec<valset::Waiting>,
    chain: Held,
) {
    cx.host().handle::<Asked<Valset>>(move |query| {
        (chain.borrow()).knows(valset::PROGRAM, &abi::encode(&query))?;
        let every = |ballots: &[valset::Waiting]| PageResponse {
            height: HEIGHT,
            items: ballots.iter().map(ballot).collect(),
            next: None,
        };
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
            valset::Query::Decision {
                motion: Motion::Role { op: asked, .. },
            } => {
                let chain = chain.borrow();
                let mut decided = chain.decided.iter().rev();
                let decided = decided.find(|(op, _)| *op == asked);
                valset::Reply::Decision(decided.map(|(_, outcome)| valset::Decision {
                    height: HEIGHT,
                    outcome: outcome.clone(),
                }))
            }
            valset::Query::Waiting { .. } => valset::Reply::Waiting {
                needed,
                page: PageResponse {
                    height: HEIGHT,
                    items: motions.iter().map(Open::of).collect(),
                    next: None,
                },
            },
            valset::Query::Ballots { .. } => valset::Reply::Motions {
                needed,
                page: every(&motions),
            },
            valset::Query::ProtocolStart => {
                valset::Reply::ProtocolStart(Some(Start::Created(Founding {
                    genesis: [0; 32],
                    epoch_length: 64,
                    version: protocol,
                })))
            }
            valset::Query::Upgrades { .. } => {
                let adopted = chain.borrow().adopted.clone().into_iter();
                valset::Reply::Upgrades(PageResponse {
                    height: HEIGHT,
                    items: adopted
                        .map(|upgrade| valset::protocol::Adoption {
                            at: HEIGHT,
                            upgrade,
                        })
                        .collect(),
                    next: None,
                })
            }
            valset::Query::Validators
            | valset::Query::Members
            | valset::Query::Running { .. }
            | valset::Query::Decisions
            | valset::Query::Core { .. } => return core_answer(&chain.borrow(), &query),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn ballot(waiting: &valset::Waiting) -> valset::Pending {
    let motion = waiting.motion.read().unwrap();
    valset::Pending {
        motion: abi::decode(&abi::encode(&motion)).unwrap(),
        voters: waiting.voters.clone(),
    }
}

fn kept((program, grants): &(&'static str, Grants)) -> halo::ProgramGrants {
    halo::ProgramGrants {
        program: (*program).into(),
        grants: grants.clone(),
    }
}

fn on_someones_node(program: &str) -> halo::Placement {
    halo::Placement {
        id: 4,
        node: vec![7; 32],
        program: program.into(),
        code: blob(LIVE),
        grants: Vec::new(),
        folder: None,
        by: 15,
        since: 2,
    }
}

fn halo_answers(
    cx: &TestAppContext,
    chain: Held,
    takes_connections: Vec<u8>,
    does: Vec<Capability>,
) {
    cx.host().handle::<BlobSection>(move |ask| {
        Ok(Some(Sectioned {
            section: section(&ask.id, &ask.name, &takes_connections, &does),
        }))
    });
    cx.host().handle::<Asked<Halo>>(move |query| {
        (chain.borrow()).knows(halo::PROGRAM, &abi::encode(&query))?;
        Ok(match query {
            halo::Query::Grants { program } => halo::Reply::Grants(chain.borrow().row(&program)),
            halo::Query::GrantsOf { .. } => halo::Reply::GrantsOf {
                height: HEIGHT,
                grants: chain.borrow().rows.iter().map(kept).collect(),
                next: None,
            },
            halo::Query::SlotsOf { program, .. } => halo::Reply::SlotsOf {
                height: HEIGHT,
                placements: vec![on_someones_node(&program)],
                next: None,
            },
            halo::Query::NodesOf { .. } => halo::Reply::Nodes {
                height: HEIGHT,
                nodes: Vec::new(),
                next: None,
            },
            halo::Query::Optional { .. } => {
                let why = "halo: Query did not decode";
                return Err(Error::new(abi::reason::INVALID_INPUT, why));
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn opened(cx: &mut TestAppContext, touch: bool) {
    cx.host().handle::<ChainDoor>(|_| Ok(None));
    cx.host().handle::<ChainStatus>(|_| {
        Ok(NodeStatus {
            height: HEIGHT,
            time: TEN_BLOCKS_IN_AT_3_40_PM,
            block_time_ms: 1000,
            ..NodeStatus::default()
        })
    });
    let session = cx.host().stream::<HostSession>();
    cx.open::<Apps>();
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
    chain.borrow_mut().renames = network.renames;
    chain.borrow_mut().founded_then = network.founded_then;
    if network.lists_the_old_page {
        chain.borrow_mut().views.push(the_old_page());
    }
    offers_core(&cx, network.core.as_ref().map(|core| core.offers.clone()));
    chain.borrow_mut().core = network.core;
    catalog(
        &cx,
        network.accounts_offered,
        network.crosspond_offered,
        network.offers,
    );
    pack(&cx, network.lists);
    programs_answer(&cx, network.height, network.fills, chain.clone());
    valset_answers(
        &cx,
        network.protocol,
        network.voice,
        network.needed,
        network.motions,
        chain.clone(),
    );
    cx.host().ends::<OpPut>(holds);
    chain.borrow_mut().rows = network.rows;
    halo_answers(&cx, chain.clone(), network.takes_connections, network.does);
    chain.borrow_mut().releases = network.releases;
    release_answers(&cx, chain.clone());
    takes_submits(&cx, &chain, network.programs_rule, network.node_refuses);
    (network.otherwise)(&cx);
    opened(&mut cx, network.touch);
    (cx, chain)
}

fn the_old_page() -> programs::View {
    programs::View {
        name: OLD_PAGE.into(),
        view: blob(LIVE),
    }
}

fn hears_release(chain: &Held, op: release::Op) -> Submitted {
    let mut chain = chain.borrow_mut();
    let goes_beside_votes = !matches!(op, release::Op::Go { .. } | release::Op::Withdraw { .. });
    let releases = chain.release();
    releases.takes(op);
    let program = releases.program;
    let taken = goes_beside_votes.then(|| receipt(program, done(), vec![]));
    chain.steps.extend(taken);
    view::testing::applied(Vec::new())
}

fn takes_submits(cx: &TestAppContext, chain: &Held, rule: Rule, node_refuses: bool) {
    let held = chain.clone();
    cx.host().handle::<Submit<Programs>>(move |op| {
        held.borrow_mut().takes(op, Some(21));
        Ok(view::testing::applied(Vec::new()))
    });
    let told = chain.clone();
    cx.host()
        .handle::<Submit<Release>>(move |op| Ok(hears_release(&told, op)));
    let told = chain.clone();
    cx.host().handle::<NamedSubmit>(move |asked| {
        assert_eq!(asked.target, told.borrow_mut().release().program);
        Ok(hears_release(&told, abi::decode(&asked.body).unwrap()))
    });
    let voted = chain.clone();
    cx.host().handle::<Submit<Valset>>(move |op| {
        let mut voted = voted.borrow_mut();
        match op {
            valset::Op::Vote(Motion::Role { role, op }) if role == abi::role::HALO => {
                voted.allows(abi::decode(&op).unwrap(), node_refuses);
            }
            valset::Op::Vote(Motion::Role { role, op }) if role == release::ROLE => {
                voted.votes_release(op);
            }
            valset::Op::Vote(Motion::Role { op, .. }) => {
                voted.votes(abi::decode(&op).unwrap(), rule);
            }
            valset::Op::Vote(Motion::Web { archive }) => voted.votes_web(archive),
            valset::Op::Vote(Motion::CoreUpdate(update)) => {
                voted.votes_core(update.read().unwrap().platforms);
            }
            valset::Op::Vote(Motion::Upgrade(upgrade)) => {
                voted.adopted.push(upgrade);
                voted.voted_beside();
            }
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
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Updates together",
            "These 2 apps update together, all of them or none. This network can do that from protocol 3, so its validators vote that first. Then update them here.",
        ],
    );
    assert!(cx.find("apps-update-checked").is_none(), "{:?}", cx.texts());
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
    press(&mut cx, "apps-update");
    press(&mut cx, "apps-update-checked");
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
    assert!(cx.find("apps-take-back").is_none(), "{texts:?}");
    assert!(cx.find("apps-update-checked").is_some(), "{texts:?}");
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
    press(&mut cx, "app-ducktape-industries/chat");
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Updates first",
            "Update 3 apps",
            "Chat goes after Programs: the Programs this network runs now may refuse a change made for the new one. Update Chat once Programs has landed.",
        ],
    );
    press(&mut cx, "apps-update-checked");
    let first = scheduled_by_vote(&cx);
    let named: Vec<&str> = first.iter().map(Change::program).collect();
    assert_eq!(named, ["programs", "identity", CROSSPOND]);
    assert_eq!(chain.borrow().waiting.len(), 3, "{:?}", cx.texts());
    assert!(cx.find("apps-update").is_none(), "{:?}", cx.texts());

    let at = HEIGHT + 2 * NOTICE;
    height.set(at);
    chain.borrow_mut().lands();
    cx.host().stream::<ChainHeads>().send(Head {
        height: at,
        ..Head::default()
    });
    cx.run_until_parked();
    press(&mut cx, "apps-update");
    let sent = scheduled_by_vote(&cx);
    let Some(Change::Publish { entry, roles }) = sent.last() else {
        panic!("{sent:?}");
    };
    assert_eq!((entry.program.as_str(), sent.len()), (CHAT, 4));
    assert_eq!(roles, &["chat", MESSAGING]);
    assert_eq!(chain.borrow().waiting.len(), 1, "{:?}", cx.texts());
}

#[test]
fn an_update_never_brings_an_app_for_a_role_the_network_fills_with_its_own() {
    let rooms = Offered {
        roles: vec!["sessions".into()],
        ..offered("x/rooms", "Rooms", 18)
    };
    let town = Offered {
        needs: vec!["x/rooms".into()],
        ..offered("x/town", "Town", 19)
    };
    let offers = vec![rooms, town];
    let mut cx = network(Network {
        runs: vec![("x/town", 4)],
        offers: offers.clone(),
        ..Network::default()
    });
    press(&mut cx, "app-x/town");
    press(&mut cx, "apps-update");
    reads(&cx, &["Update 2 apps"]);

    let mut cx = network(Network {
        runs: vec![("x/town", 4), ("their/rooms", 5)],
        offers,
        fills: vec![("sessions", "their/rooms")],
        ..Network::default()
    });
    press(&mut cx, "app-x/town");
    press(&mut cx, "apps-update");
    let sent = scheduled_by_vote(&cx);
    assert!(
        matches!(&sent[..], [Change::Set(town)] if town.program == "x/town"),
        "{sent:?}"
    );
    press(&mut cx, "app-x/rooms");
    reads(
        &cx,
        &[
            "their/rooms goes on filling the sessions role.",
            "Add Rooms",
        ],
    );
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
    press(&mut cx, "app-ducktape-industries/chat");
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Updates first",
            "updates around 3:42 PM",
            "waits",
            "Chat goes after Programs: the Programs this network runs now may refuse a change made for the new one. Update Chat once Programs has landed.",
        ],
    );
    assert!(cx.find("apps-update-checked").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_set_that_grew_is_shown_before_it_updates_and_is_taken_back_by_one_press() {
    let mut cx = network(Network::default());
    reads(
        &cx,
        &[
            "3 running · 2 to add · 2 updates · you hold a validator vote",
            "Update all · 2",
        ],
    );
    assert!(!cx.has_text(&code(IDENTITY)), "{:?}", cx.texts());
    press(&mut cx, "apps-code");
    reads(&cx, &[&code(LIVE), &code(IDENTITY)]);
    assert!(cx.find("apps-update-checked").is_none(), "{:?}", cx.texts());
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Updates together",
            "Crosspond summary",
            "Update 2 apps",
            "Checked: the new code fits what runs, once these 2 apps update together. Your validator vote updates both.",
        ],
    );
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    assert!(cx.host().requests::<Submit<Programs>>().is_empty());

    let at = HEIGHT + 2 * NOTICE;
    press(&mut cx, "apps-update-checked");
    let mut votes = vec![
        voted(&over("identity", IDENTITY, 5, at)),
        voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
    ];
    assert_eq!(cx.host().requests::<Submit<Valset>>(), votes);
    reads(
        &cx,
        &[
            "Updates around 3:42 PM",
            "These 2 apps change together then. Until then everything runs as it does now.",
        ],
    );
    assert!(cx.find("apps-update-checked").is_none(), "{:?}", cx.texts());

    press(&mut cx, "apps-take-back");
    votes.extend([CROSSPOND, "identity"].map(|program| {
        voted(&Op::Cancel {
            height: at,
            program: program.into(),
        })
    }));
    assert_eq!(cx.host().requests::<Submit<Valset>>(), votes);
    let ::updates::Op::Whole { mut changes } = whole(at);
    changes.reverse();
    let taken_back = ::updates::Op::Whole { changes };
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at), taken_back]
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
            "4 running · 2 to add · 3 updates · you hold a validator vote",
            "Web app",
        ],
    );
    press(&mut cx, "apps-update-all");
    let puts = cx.host().requests::<OpPut>();
    let put_as = |code: &str| {
        let mut blobs = puts.iter().flat_map(|put| &put.blobs);
        let of_code =
            |body: &BlobBody| matches!(body, BlobBody::Offered { blob, .. } if blob == code);
        let put = blobs.find(|put| of_code(&put.body));
        put.map(|put| put.kind.as_str())
    };
    assert_eq!(put_as(&code(WEB)), Some("web"));
    assert_eq!(put_as(&code(IDENTITY)), Some("program"));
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
    press(&mut cx, "app-web");
    press(&mut cx, "apps-code");
    reads(
        &cx,
        &[
            "Updating",
            "Up to date with what this node offers.",
            &code(WEB),
        ],
    );
}

#[test]
fn a_network_that_voted_for_no_web_app_writes_its_first_record_by_that_press() {
    let mut cx = network(Network {
        lists: Lists::TheWebApp,
        serves: Serves::NoneVoted,
        ..Network::default()
    });
    press(&mut cx, "app-web");
    press(&mut cx, "apps-code");
    assert!(!cx.has_text("Live code"), "{:?}", cx.texts());
    press(&mut cx, "apps-update");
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
    press(&mut cx, "apps-update-all");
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
    press(&mut cx, "apps-update-all");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    reads(
        &cx,
        &["You cannot update Web app: its holder or the validators' vote does."],
    );
    assert!(cx.find("apps-update-checked").is_none(), "{:?}", cx.texts());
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
    press(&mut cx, "apps-update-all");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    reads(&cx, &["Update Web app"]);
    press(&mut cx, "apps-update-checked");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![voted_web()]);
}

#[test]
fn a_set_whose_first_change_programs_takes_is_told_at_the_change_of_programs_that_carries_it() {
    let (mut cx, chain) = on_chain(Network {
        runs: vec![(CROSSPOND, 6), ("files", 7)],
        lists: Lists::TheWebApp,
        serves: Serves::NoneVoted,
        ..Network::default()
    });
    let schedules = cx.host().stream::<Changes<Programs>>();
    let carried = Rc::new(Cell::new(false));
    let block = carried.clone();
    cx.host().handle::<ChainTx>(move |_| {
        let frame = || landed(chain.borrow_mut().last_frame());
        Ok(block.get().then(frame))
    });
    press(&mut cx, "apps-update-all");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert_eq!(cx.host().requests::<ChainTx>().len(), 1);
    carried.set(true);
    schedules.send(Some(view::methods::Change {
        height: HEIGHT,
        keys: Vec::new(),
    }));
    cx.run_until_parked();
    assert_eq!(cx.host().requests::<ChainTx>().len(), 2);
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
        assert!(cx.find("app-web").is_none(), "{:?}", cx.texts());
        assert!(!cx.has_text(OLDER_APP), "{:?}", cx.texts());
        reads(&cx, &["Update all · 2"]);
    }
}

fn core_vote() -> valset::Op {
    valset::Op::Vote(Motion::CoreUpdate(valset::Open::of(&valset::CoreUpdate {
        previous: DECISIONS,
        platforms: platforms(NEW_CORE),
    })))
}

const PAUSES: &str = "When you update, the network pauses for a moment while each computer restarts into the new version, then goes on by itself.";

#[test]
fn one_press_moves_the_networks_core_alone_whatever_the_apps_behind_it() {
    for crosspond_offered in [NEW_CROSSPOND, LIVE] {
        let mut cx = network(Network {
            protocol: RUNNING,
            core: Some(Cores::default()),
            crosspond_offered,
            ..Network::default()
        });
        press(&mut cx, "app-core");
        reads(&cx, &["Network software", "0 of 1 computer", PAUSES]);
        assert!(cx.find("apps-code").is_none(), "{:?}", cx.texts());
        press(&mut cx, "apps-update");
        assert_eq!(put(&cx, true), [code(NEW_CORE), code(NEW_CORE + 1)]);
        assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![core_vote()]);
        assert!(cx.host().requests::<Submit<Programs>>().is_empty());
        assert!(put(&cx, false).is_empty());
        reads(
            &cx,
            &[
                "Updating",
                "Each computer restarts into the new version by itself as it hears of it. The network pauses for a moment meanwhile.",
            ],
        );
        assert!(cx.find("apps-update").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn update_all_takes_the_core_with_every_app_that_fits() {
    let mut cx = network(Network {
        protocol: RUNNING,
        core: Some(Cores::default()),
        ..Network::default()
    });
    reads(&cx, &["Update all · 3"]);
    press(&mut cx, "apps-update-all");
    let at = HEIGHT + 2 * NOTICE;
    let votes = vec![
        voted(&over("identity", IDENTITY, 5, at)),
        voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
        core_vote(),
    ];
    assert_eq!(cx.host().requests::<Submit<Valset>>(), votes);
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at)]
    );
}

#[test]
fn a_validator_joins_the_vote_another_opened_for_the_same_core() {
    let valset::Op::Vote(motion) = core_vote() else {
        panic!("a vote");
    };
    let mut cx = network(Network {
        protocol: RUNNING,
        core: Some(Cores::default()),
        needed: 3,
        motions: vec![valset::Waiting {
            motion: Open::of(&motion),
            voters: vec![vec![2; 32]],
        }],
        ..Network::default()
    });
    press(&mut cx, "app-core");
    reads(
        &cx,
        &[
            "Waiting for votes",
            "1 of 3 votes, more needed",
            "Once enough validators have updated it here, the network pauses for a moment while each computer restarts into the new version, then goes on by itself.",
        ],
    );
    press(&mut cx, "apps-update");
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![core_vote()]);
}

#[test]
fn a_valset_that_does_not_know_the_vote_goes_first_and_is_named() {
    let old_valset = Cores {
        heard: false,
        ..Cores::default()
    };
    let height = Rc::new(Cell::new(HEIGHT));
    let (mut cx, chain) = on_chain(Network {
        height: height.clone(),
        protocol: RUNNING,
        core: Some(old_valset),
        runs: vec![("valset", 4), ("files", 7)],
        offers: new_valset(),
        ..Network::default()
    });
    press(&mut cx, "app-core");
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Updates first",
            "Update Validators",
            "Network software goes after Validators: the Validators this network runs now does not know the vote for it yet. Update Network software once Validators has landed.",
        ],
    );
    assert!(put(&cx, true).is_empty());
    press(&mut cx, "apps-update-checked");
    let at = HEIGHT + 2 * NOTICE;
    let first = voted(&over("valset", NEW_VALSET, 4, at));
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![first.clone()]);

    chain.borrow_mut().core = Some(Cores::default());
    comes(&mut cx, &chain, &height, at);
    press(&mut cx, "apps-update");
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        vec![first, core_vote()]
    );
}

#[test]
fn a_core_that_could_not_be_brought_whole_is_not_voted() {
    let mut cx = network(Network {
        protocol: RUNNING,
        core: Some(Cores::default()),
        ..Network::default()
    });
    cx.host().ends::<OpPut>(|put| match &put.blobs[0].body {
        BlobBody::Offered { blob, .. } if *blob == code(NEW_CORE) => holds(put),
        _ => Err(Error::new("node_failed", "the release server is away")),
    });
    press(&mut cx, "app-core");
    press(&mut cx, "apps-update");
    let texts = cx.texts();
    let says_why = texts
        .iter()
        .any(|text| text.contains("the release server is away"));
    assert!(says_why, "{texts:?}");
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    assert!(cx.find("apps-update").is_some(), "{texts:?}");
}

#[test]
fn an_app_that_does_not_fit_stays_behind_and_the_rest_go() {
    let mut cx = network(Network {
        protocol: RUNNING,
        core: Some(Cores::default()),
        crosspond_offered: LIVE,
        runs: vec![("valset", 4), ("identity", 5), (CROSSPOND, 6), ("files", 7)],
        offers: new_valset(),
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    reads(
        &cx,
        &[
            "Not updated",
            "Update Network software and 1 app",
            "Accounts stays behind: it does not fit what runs here, and its pane says why.",
        ],
    );
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    press(&mut cx, "apps-update-checked");
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        vec![voted(&over("valset", NEW_VALSET, 4, at)), core_vote()]
    );
}

#[test]
fn update_all_shows_what_goes_where_the_first_app_of_the_list_stays_behind() {
    let mut cx = network(Network {
        crosspond_offered: LIVE,
        runs: vec![("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        ..Network::default()
    });
    press(&mut cx, "app-identity");
    press(&mut cx, "apps-update-all");
    reads(&cx, &["Update Chat"]);
    press(&mut cx, "apps-update-checked");
    let sent = scheduled_by_vote(&cx);
    let named: Vec<&str> = sent.iter().map(Change::program).collect();
    assert_eq!(named, [CHAT]);
    press(&mut cx, "app-identity");
    let texts = cx.texts();
    let says_why = texts
        .iter()
        .any(|text| text.starts_with("Accounts: it calls ducktape-industries/crosspond"));
    assert!(says_why, "{texts:?}");
}

#[test]
fn an_app_that_needs_a_newer_core_says_so_and_waits_while_the_core_and_the_rest_go() {
    let mut cx = network(Network {
        protocol: RUNNING,
        core: Some(Cores::default()),
        accounts_offered: NEEDS_NEWER,
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    press(&mut cx, "app-identity");
    reads(
        &cx,
        &["Accounts: it needs newer Network software than this network runs, so update that first"],
    );
    press(&mut cx, "app-core");
    reads(&cx, &["Update Network software and 1 app"]);
    press(&mut cx, "apps-update-checked");
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<Programs>>(),
        vec![over(CROSSPOND, NEW_CROSSPOND, 6, at)]
    );
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![core_vote()]);
}

#[test]
fn a_core_every_validator_runs_or_is_moving_to_is_no_update_to_send() {
    let installed_by_hand = Cores {
        voted: None,
        nodes: vec![runs(None, 2)],
        ..Cores::default()
    };
    let on_the_way = Cores {
        voted: Some(Core {
            version: RUNNING,
            platforms: platforms(NEW_CORE),
        }),
        nodes: vec![runs(Some(NEW_CORE), 2), runs(Some(OLD_CORE), 1), None],
        ..Cores::default()
    };
    let nothing_newer = Cores {
        offers: CoreOffer {
            platforms: Vec::new(),
            ..Cores::default().offers
        },
        ..Cores::default()
    };
    let newest = "This network runs the newest version.";
    for (cores, says) in [
        (installed_by_hand, [newest, "1 of 1 computer"]),
        (on_the_way, ["Updating", "1 of 3 computers"]),
        (nothing_newer, [newest, "1 of 1 computer"]),
    ] {
        let mut cx = network(Network {
            protocol: RUNNING,
            core: Some(cores),
            ..Network::default()
        });
        press(&mut cx, "app-core");
        reads(&cx, &says);
        assert!(cx.find("apps-update").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn a_core_whose_newer_rules_have_not_begun_says_so_and_offers_nothing_to_press() {
    let executes_the_next = runs(Some(NEW_CORE), 2).map(|runs| Runs {
        protocol: RUNNING + 1,
        ..runs
    });
    let on_it = |nodes| Cores {
        voted: Some(Core {
            version: RUNNING,
            platforms: platforms(NEW_CORE),
        }),
        nodes,
        ..Cores::default()
    };
    let last_begun = runs(Some(NEW_CORE), 2);
    let says = "This network runs the newest version, but its new rules have not begun yet. Until they do, it keeps the rules it has now.";
    for (nodes, waits) in [
        (vec![executes_the_next.clone(); 2], true),
        (vec![executes_the_next, last_begun], false),
    ] {
        let mut cx = network(Network {
            protocol: RUNNING,
            core: Some(on_it(nodes)),
            ..Network::default()
        });
        assert_eq!(cx.has_text("New rules waiting"), waits, "{:?}", cx.texts());
        press(&mut cx, "app-core");
        reads(&cx, &["2 of 2 computers"]);
        assert_eq!(cx.has_text(says), waits, "{:?}", cx.texts());
        assert!(cx.find("apps-update").is_none(), "{:?}", cx.texts());
    }
}

#[test]
fn an_open_page_follows_each_computer_as_it_starts_the_new_version() {
    let on_the_way = Cores {
        voted: Some(Core {
            version: RUNNING,
            platforms: platforms(NEW_CORE),
        }),
        nodes: vec![runs(Some(NEW_CORE), 2), runs(Some(OLD_CORE), 1)],
        ..Cores::default()
    };
    let (mut cx, chain) = on_chain(Network {
        protocol: RUNNING,
        core: Some(on_the_way),
        ..Network::default()
    });
    press(&mut cx, "app-core");
    reads(&cx, &["Updating", "1 of 2 computers"]);
    if let Some(cores) = &mut chain.borrow_mut().core {
        cores.nodes[1] = runs(Some(NEW_CORE), 2);
    }
    cx.host().stand::<Valset>().moved();
    cx.run_until_parked();
    reads(
        &cx,
        &["This network runs the newest version.", "2 of 2 computers"],
    );
}

fn hears_no_node(node: Vec<u8>) -> Network {
    let cores = Cores {
        offers: CoreOffer {
            node,
            ..Cores::default().offers
        },
        voted: None,
        nodes: vec![None],
        heard: true,
    };
    Network {
        protocol: 2,
        core: Some(cores),
        ..Network::default()
    }
}

fn first_jump() -> valset::Op {
    let activation = |version, from| Activation { version, from };
    valset::Op::Vote(Motion::Upgrade(Upgrade {
        previous: activation(2, 0),
        next: activation(RUNNING, 193),
    }))
}

const FIRST_JUMP: &str = "When you update, the network moves to the newest version by itself a little later. A computer still on an older version stops following it until it is updated.";

#[test]
fn a_network_that_hears_no_node_takes_its_first_jump_only_from_a_node_already_on_it() {
    let mut cx = network(hears_no_node(vec![7; 32]));
    press(&mut cx, "app-core");
    reads(&cx, &["Not from here"]);
    assert!(cx.find("apps-update").is_none(), "{:?}", cx.texts());

    let mut cx = network(hears_no_node(MINE.to_vec()));
    press(&mut cx, "app-core");
    reads(&cx, &[FIRST_JUMP]);
    press(&mut cx, "apps-update");
    assert!(put(&cx, true).is_empty());
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![first_jump()]);
    reads(&cx, &["Updating"]);
}

#[test]
fn update_all_says_what_the_first_jump_leaves_behind_before_it_goes() {
    let mut cx = network(Network {
        runs: vec![("files", 7)],
        ..hears_no_node(MINE.to_vec())
    });
    press(&mut cx, "apps-update-all");
    reads(&cx, &[FIRST_JUMP, "Update Network software"]);
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
    press(&mut cx, "apps-update-checked");
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![first_jump()]);
}

#[test]
fn an_older_app_node_or_valset_lists_no_core_and_updates_the_rest() {
    let old_valset = Cores {
        heard: false,
        ..Cores::default()
    };
    let older = [
        (Lists::NothingAsTheNodeIsOlder, None),
        (Lists::NothingAsTheAppIsOlder, Some(Cores::default())),
        (Lists::NothingAsTheNodeIsOlder, Some(old_valset)),
    ];
    for (lists, core) in older {
        let mut cx = network(Network {
            protocol: RUNNING,
            lists,
            core,
            ..Network::default()
        });
        assert!(cx.find("app-core").is_none(), "{:?}", cx.texts());
        assert!(!cx.has_text(OLDER_APP), "{:?}", cx.texts());
        reads(&cx, &["Update all · 2"]);
        press(&mut cx, "apps-update-all");
        assert_eq!(cx.host().requests::<Submit<Valset>>().len(), 2);
    }
}

fn founded_on_20_december() -> Network {
    let cores = Cores {
        voted: None,
        nodes: vec![None],
        ..Cores::default()
    };
    Network {
        core: Some(cores),
        founded_then: true,
        ..Network::default()
    }
}

#[test]
fn a_network_whose_programs_know_only_what_they_did_as_it_was_founded_updates_whole() {
    let mut cx = network(founded_on_20_december());
    reads(&cx, &["Update all · 3"]);
    press(&mut cx, "apps-update-all");
    let checked = "Checked: the new code fits what runs, once these 2 apps update together. Your validator vote updates both.";
    reads(&cx, &[&format!("{checked} {FIRST_JUMP}")]);
    press(&mut cx, "apps-update-checked");
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at)]
    );
    assert_eq!(cx.host().requests::<Submit<Valset>>().len(), 3);
}

#[test]
fn a_vote_that_waits_is_read_from_a_valset_founded_before_waiting() {
    let vote = pending(&over("identity", IDENTITY, 5, HEIGHT + 1), 9);
    let cx = network(Network {
        needed: 3,
        motions: vec![vote],
        ..founded_on_20_december()
    });
    reads(&cx, &["Vote gathering"]);
}

fn pending(op: &Op, voter: u8) -> valset::Waiting {
    let valset::Op::Vote(motion) = voted(op) else {
        panic!("{op:?}");
    };
    valset::Waiting {
        motion: Open::of(&motion),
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
    reads(&cx, &["Vote gathering", "Update all · 1"]);
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
    assert!(cx.find("apps-update-all").is_none(), "{:?}", cx.texts());
    height.set(at);
    cx.host().stream::<ChainHeads>().send(Head {
        height: at,
        ..Head::default()
    });
    cx.run_until_parked();
    reads(&cx, &["Update all · 1"]);
}

#[test]
fn an_update_whose_block_has_come_waits_is_not_offered_again_and_shows_once_it_lands() {
    let due = |program: &str, code: u8, params: u8| {
        let Op::ScheduleOver { scheduled, .. } = over(program, code, params, HEIGHT) else {
            panic!("a change over the live code");
        };
        Pending {
            height: HEIGHT,
            change: scheduled.change,
            by: None,
        }
    };
    let (mut cx, chain) = on_chain(Network {
        waiting: vec![
            due("identity", IDENTITY, 5),
            due(CROSSPOND, NEW_CROSSPOND, 6),
        ],
        ..Network::default()
    });
    reads(
        &cx,
        &[
            "Updating",
            "Updates once the network is ready for it",
            "Each of these 2 apps changes once the network is ready for it. Until then it runs as it does now.",
        ],
    );
    for offered in ["apps-update-all", "apps-update", "apps-update-checked"] {
        assert!(cx.find(offered).is_none(), "{offered}: {:?}", cx.texts());
    }
    assert!(cx.find("apps-take-back").is_some(), "{:?}", cx.texts());

    chain.borrow_mut().lands();
    cx.host().stand::<Programs>().moved();
    cx.run_until_parked();
    assert!(!cx.has_text("Updating"), "{:?}", cx.texts());
    assert!(cx.find("apps-update").is_none(), "{:?}", cx.texts());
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
            "Updates around 3:43 PM",
            "Your vote to take it back is in. It still updates then unless other validators take it back here too.",
            "1 of 3 votes to take it back",
            "1 of 3 votes, more needed",
            "A vote already cast cannot be withdrawn: it can still pass before 3:43 PM.",
        ],
    );
    assert!(cx.find("apps-take-back").is_none(), "{:?}", cx.texts());
}

#[test]
fn new_code_that_does_not_fit_what_runs_is_refused_with_its_reason_and_offers_no_update() {
    let mut cx = network(Network {
        crosspond_offered: LIVE,
        ..Network::default()
    });
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Not updated",
            "The new code does not fit what runs here, so this app stays on the code it runs.",
            "Try again",
        ],
    );
    let texts = cx.texts();
    let says_why = texts
        .iter()
        .any(|text| text.starts_with("Accounts: it calls ducktape-industries/crosspond"));
    assert!(says_why, "{texts:?}");
    assert!(cx.find("apps-update-checked").is_none(), "{texts:?}");
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

#[test]
fn new_code_that_needs_what_the_network_does_not_run_offers_no_update() {
    let mut cx = network(Network {
        accounts_offered: NEEDS_RANK,
        ..Network::default()
    });
    press(&mut cx, "apps-update");
    let why = "Accounts: it calls ducktape-industries/rank, which does not run here";
    let texts = cx.texts();
    assert!(texts.iter().any(|text| text.starts_with(why)), "{texts:?}");
    assert!(cx.find("apps-update-checked").is_none(), "{texts:?}");
}

#[test]
fn an_app_that_runs_without_its_owner_in_its_name_is_not_offered_as_a_new_one() {
    let mut cx = network(Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), ("chat", 8)],
        ..Network::default()
    });
    assert!(
        cx.find(&format!("app-{CHAT}")).is_none(),
        "{:?}",
        cx.texts()
    );
    reads(&cx, &["Update all · 2"]);
    press(&mut cx, "app-chat");
    reads(
        &cx,
        &[
            "Chat",
            "This network runs it as chat, and this node's pack names it ducktape-industries/chat. It cannot be updated here until both names are the same.",
        ],
    );
    for verb in ["apps-add", "apps-update"] {
        assert!(cx.find(verb).is_none(), "{verb}: {:?}", cx.texts());
    }
    press(&mut cx, "apps-update-all");
    let sent = scheduled_by_vote(&cx);
    let named: Vec<&str> = sent.iter().map(Change::program).collect();
    assert_eq!(named, ["identity", CROSSPOND]);
}

#[test]
fn a_programs_too_old_to_say_what_was_renamed_leaves_the_page_as_it_is() {
    let cx = network(Network {
        runs: vec![("identity", 5), (CROSSPOND, 6), ("chat", 8)],
        renames: None,
        ..Network::default()
    });
    reads(&cx, &["Update all · 2"]);
    assert!(cx.find("app-chat").is_some(), "{:?}", cx.texts());
    let as_a_new_one = cx.find(&format!("app-{CHAT}"));
    assert!(as_a_new_one.is_none(), "{:?}", cx.texts());
}

#[test]
fn an_app_the_network_renamed_is_that_app_and_new_code_that_calls_it_offers_no_update() {
    const RENAMED: &str = "mallard/chat";
    let mut cx = network(Network {
        runs: vec![("identity", 5), (RENAMED, 8)],
        renames: Some(vec![(CHAT, RENAMED)]),
        accounts_offered: CALLS_CHAT,
        ..Network::default()
    });
    let as_a_new_one = cx.find(&format!("app-{CHAT}"));
    assert!(as_a_new_one.is_none(), "{:?}", cx.texts());
    assert!(cx.find(&format!("app-{RENAMED}")).is_some());
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Accounts: it calls ducktape-industries/chat, which this network runs as mallard/chat, so it waits until both names are the same",
        ],
    );
    assert!(cx.find("apps-update-checked").is_none(), "{:?}", cx.texts());
}

#[test]
fn new_code_that_calls_an_app_by_a_name_the_network_does_not_run_it_by_offers_no_update() {
    let mut cx = network(Network {
        runs: vec![("identity", 5), ("chat", 8)],
        accounts_offered: CALLS_CHAT,
        ..Network::default()
    });
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Accounts: it calls ducktape-industries/chat, which this network runs as chat, so it waits until both names are the same",
        ],
    );
    assert!(cx.find("apps-update-checked").is_none(), "{:?}", cx.texts());
    assert!(cx.host().requests::<Submit<Valset>>().is_empty());
}

#[test]
fn a_reader_without_a_vote_reads_whose_the_update_is() {
    let mut cx = network(Network {
        voice: false,
        ..Network::default()
    });
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Updates together",
            "You cannot update Accounts: its holder or the validators' vote does.",
        ],
    );
    assert!(cx.find("apps-update-checked").is_none(), "{:?}", cx.texts());
}

#[test]
fn a_phone_opens_an_app_on_its_own_page_and_updates_it_there_by_one_press() {
    let mut cx = network(Network {
        touch: true,
        ..Network::default()
    });
    assert!(cx.find("apps-detail").is_none(), "{:?}", cx.texts());
    press(&mut cx, "app-ducktape-industries/crosspond");
    assert!(cx.find("apps-detail").is_some(), "{:?}", cx.texts());
    press(&mut cx, "apps-update");
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<Programs>>(),
        vec![over(CROSSPOND, NEW_CROSSPOND, 6, at)]
    );
    reads(
        &cx,
        &[
            "Updates around 3:42 PM",
            "Until then it runs as it does now.",
        ],
    );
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
    assert!(cx.find("apps-allow").is_none(), "{:?}", cx.texts());
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Newly allowed on a node",
            "Part of an app runs on a node, one of the computers that hold this network. The new code does more there. Updating also votes to allow it:",
            "Take connections from other computers",
        ],
    );
    let at = HEIGHT + 2 * NOTICE;
    press(&mut cx, "apps-update-checked");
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
    let shown = [
        "Waiting for votes",
        "Checked: the new code fits what runs. Your validator vote updates it.",
    ];
    for (moving, says) in [joins_a_vote, beside_a_landing].into_iter().zip(shown) {
        let mut cx = network(moving);
        press(&mut cx, "apps-update");
        reads(
            &cx,
            &[
                says,
                "Newly allowed on a node",
                "Take connections from other computers",
            ],
        );
        press(&mut cx, "apps-update-checked");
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
    press(&mut cx, "apps-update");
    assert!(!cx.has_text("Newly allowed on a node"), "{:?}", cx.texts());
    chain.borrow_mut().rows = vec![("identity", row(BEFORE))];
    press(&mut cx, "apps-update-checked");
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
    press(&mut cx, "app-ducktape-industries/crosspond");
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &["Updates around 3:42 PM", "Not allowed on a node yet"],
    );
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
}

#[test]
fn an_update_stays_scheduled_where_a_node_refuses_what_it_newly_does_there() {
    let (mut cx, chain) = on_chain(Network {
        node_refuses: true,
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "apps-update");
    press(&mut cx, "apps-update-checked");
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
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    press(&mut cx, "apps-update-checked");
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
    press(&mut cx, "app-ducktape-industries/crosspond");
    press(&mut cx, "apps-update");
    reads(
        &cx,
        &[
            "Not allowed on a node yet",
            "Part of an app runs on a node, one of the computers that hold this network. The new code does more there. Only the validators' vote allows that, and until it does, this does not work:",
        ],
    );
    press(&mut cx, "apps-update-checked");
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
            &["3 running · 2 to add · 2 updates · 1 not allowed yet · you hold a validator vote"],
        );
        press(&mut cx, "app-files");
        reads(
            &cx,
            &[
                "Not allowed yet",
                "Not allowed on a node yet",
                "Take connections from other computers",
            ],
        );
        press(&mut cx, "apps-allow");
        assert_eq!(
            cx.host().requests::<Submit<Valset>>(),
            vec![allowed("files", AFTER)]
        );
        assert_eq!(chain.borrow().row("files"), Some(row(AFTER)));
        assert!(cx.find("apps-allow").is_none(), "{:?}", cx.texts());
        reads(&cx, &["Up to date with what this node offers."]);
    }
}

const LATER: &[Capability] = &[Capability::Submit, Capability::Other(200)];
const UNNAMED: &str = "It asks for something this page is too old to name, so it is neither allowed nor run from here.";

#[test]
fn a_running_app_that_does_what_this_page_cannot_name_is_not_allowed_from_here() {
    let mut cx = network(Network {
        does: LATER.to_vec(),
        ..running_files_waits()
    });
    press(&mut cx, "app-files");
    reads(&cx, &["Not allowed on a node yet", UNNAMED]);
    assert!(cx.find("apps-allow").is_none(), "{:?}", cx.texts());
}

#[test]
fn an_update_that_newly_does_what_this_page_cannot_name_goes_without_a_vote_to_allow_it() {
    let (mut cx, chain) = on_chain(Network {
        does: LATER.to_vec(),
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "apps-update");
    reads(&cx, &[UNNAMED]);
    let at = HEIGHT + 2 * NOTICE;
    press(&mut cx, "apps-update-checked");
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        vec![
            voted(&over("identity", IDENTITY, 5, at)),
            voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
        ]
    );
    assert_eq!(chain.borrow().row("identity"), Some(row(BEFORE)));
}

#[test]
fn a_vote_a_node_refuses_leaves_the_app_waiting_and_says_why() {
    let mut cx = network(Network {
        node_refuses: true,
        ..running_files_waits()
    });
    press(&mut cx, "app-files");
    press(&mut cx, "apps-allow");
    reads(
        &cx,
        &["Vote passed, change refused: invalid_input: node 3f9a takes no lane"],
    );
    assert!(cx.find("apps-allow").is_some(), "{:?}", cx.texts());
}

#[test]
fn a_vote_to_allow_shows_how_it_stands_to_who_voted_who_has_not_and_who_cannot() {
    let valset::Op::Vote(motion) = allowed("files", AFTER) else {
        panic!("a vote");
    };
    let gathering = |voter: u8, voice| Network {
        needed: 3,
        voice,
        motions: vec![valset::Waiting {
            motion: Open::of(&motion),
            voters: vec![vec![voter; 32]],
        }],
        ..running_files_waits()
    };
    let mut voted = network(gathering(9, true));
    press(&mut voted, "app-files");
    reads(
        &voted,
        &[
            "1 of 3 votes, more needed",
            "Your vote is in. Other validators allow it on this page too.",
        ],
    );
    assert!(voted.find("apps-allow").is_none(), "{:?}", voted.texts());
    let mut has_not = network(gathering(2, true));
    press(&mut has_not, "app-files");
    reads(&has_not, &["1 of 3 votes, more needed"]);
    let button = has_not.find("apps-allow");
    assert!(button.is_some(), "{:?}", has_not.texts());
    let mut cannot = network(gathering(2, false));
    press(&mut cannot, "app-files");
    reads(
        &cannot,
        &["This does not work until the validators' vote allows it, and you hold no vote."],
    );
    let button = cannot.find("apps-allow");
    assert!(button.is_none(), "{:?}", cannot.texts());
}

#[test]
fn the_votes_to_allow_go_beside_the_web_apps_in_one_frame() {
    let mut cx = network(Network {
        lists: Lists::TheWebApp,
        serves: Serves::Archive(blob(LIVE)),
        ..new_accounts_takes_connections()
    });
    press(&mut cx, "apps-update-all");
    press(&mut cx, "apps-update-checked");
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

fn removes_the_old_page(at: u64) -> Op {
    Op::ScheduleOver {
        scheduled: Scheduled {
            height: at,
            change: Change::RemoveView(OLD_PAGE.into()),
        },
        expected: Some(blob(LIVE)),
    }
}

fn comes(cx: &mut TestAppContext, chain: &Held, height: &Cell<u64>, at: u64) {
    height.set(at);
    chain.borrow_mut().lands();
    cx.host().stream::<ChainHeads>().send(Head {
        height: at,
        ..Head::default()
    });
    cx.run_until_parked();
}

#[test]
fn update_all_on_an_old_network_removes_the_old_page_with_the_rest_and_leaves_this_one_alone() {
    let height = Rc::new(Cell::new(HEIGHT));
    let (mut cx, chain) = on_chain(Network {
        height: height.clone(),
        lists_the_old_page: true,
        ..Network::default()
    });
    reads(&cx, &["Update all · 3", "Old Apps page", "Replaced"]);
    press(&mut cx, "apps-update-all");
    let at = HEIGHT + 2 * NOTICE;
    assert_eq!(
        cx.host().requests::<Submit<Valset>>(),
        vec![
            voted(&over("identity", IDENTITY, 5, at)),
            voted(&over(CROSSPOND, NEW_CROSSPOND, 6, at)),
            voted(&removes_the_old_page(at)),
        ]
    );
    assert_eq!(
        cx.host().requests::<Submit<::updates::Updates>>(),
        vec![whole(at)]
    );
    comes(&mut cx, &chain, &height, at);
    let row = format!("app-{OLD_PAGE}");
    assert!(cx.find(&row).is_none(), "{:?}", cx.texts());
    assert!(cx.find("apps-update-all").is_none(), "{:?}", cx.texts());
}

#[test]
fn the_old_page_alone_is_removed_from_its_own_pane_and_can_be_kept_until_it_goes() {
    let (mut cx, chain) = on_chain(Network {
        lists_the_old_page: true,
        ..Network::default()
    });
    press(&mut cx, &format!("app-{OLD_PAGE}"));
    reads(
        &cx,
        &[
            "This page adds, updates and takes back every app, so the old one, which could only add, goes.",
            "Remove",
        ],
    );
    assert!(cx.find("apps-code").is_none(), "{:?}", cx.texts());
    press(&mut cx, "apps-update");
    let at = HEIGHT + 2 * NOTICE;
    let removed = voted(&removes_the_old_page(at));
    assert_eq!(cx.host().requests::<Submit<Valset>>(), vec![removed]);
    assert!(put(&cx, false).is_empty());
    reads(&cx, &["Removing", "Goes around 3:42 PM"]);
    press(&mut cx, "apps-take-back");
    assert!(chain.borrow().waiting.is_empty(), "{:?}", cx.texts());
    reads(&cx, &["Replaced"]);
}

#[test]
fn the_old_page_neither_draws_the_others_into_the_vote_nor_holds_them_back() {
    for voice in [false, true] {
        let mut cx = network(Network {
            runs: vec![(CROSSPOND, 6), ("files", 7)],
            lists_the_old_page: true,
            voice,
            ..Network::default()
        });
        reads(&cx, &["Update all · 2"]);
        press(&mut cx, "apps-update-all");
        assert_eq!(cx.host().requests::<Submit<Programs>>().len(), 1);
        assert!(cx.host().requests::<Submit<Valset>>().is_empty());
        reads(&cx, &["Update all · 1"]);
        press(&mut cx, "apps-update-all");
        let votes = cx.host().requests::<Submit<Valset>>();
        assert_eq!(votes.len(), usize::from(voice), "{:?}", cx.texts());
    }
}

#[test]
fn without_bulks_the_old_page_is_removed_by_a_press_of_its_own_after_the_app() {
    let mut cx = network(Network {
        runs: vec![(CHAT, 8), ("files", 7)],
        lists_the_old_page: true,
        protocol: 2,
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    let names = |cx: &TestAppContext| -> Vec<String> {
        let changes = scheduled_by_vote(cx).into_iter();
        changes.map(|change| change.program().to_owned()).collect()
    };
    assert_eq!(names(&cx), [CHAT]);
    reads(&cx, &["Remove Old Apps page"]);
    press(&mut cx, "apps-update-checked");
    assert_eq!(names(&cx), [CHAT, OLD_PAGE]);
    let wholes = cx.host().requests::<Submit<::updates::Updates>>();
    assert!(wholes.is_empty(), "{wholes:?}");
}

#[test]
fn the_old_page_does_not_wait_for_the_packs_programs() {
    let mut cx = network(Network {
        programs_rule: takes_no_role_with_a_slash_until_updated,
        runs: vec![("programs", 4), ("identity", 5), (CROSSPOND, 6), (CHAT, 8)],
        lists_the_old_page: true,
        ..Network::default()
    });
    press(&mut cx, "apps-update-all");
    reads(
        &cx,
        &[
            "Update 4 apps",
            "Chat goes after Programs: the Programs this network runs now may refuse a change made for the new one. Update Chat once Programs has landed.",
        ],
    );
    press(&mut cx, "apps-update-checked");
    let sent = scheduled_by_vote(&cx);
    let named: Vec<&str> = sent.iter().map(Change::program).collect();
    assert_eq!(named, ["programs", "identity", CROSSPOND, OLD_PAGE]);
}

#[test]
fn a_node_whose_older_pack_still_offers_the_old_page_offers_it_to_nobody() {
    for lists_the_old_page in [false, true] {
        let mut cx = network(Network {
            lists_the_old_page,
            ..Network::default()
        });
        cx.host().handle::<ChainCatalog>(|_| {
            Ok(CatalogPage {
                offered: vec![
                    offered("files", "Files", LIVE),
                    Offered {
                        view: true,
                        ..offered(OLD_PAGE, "Apps", NEW_CHAT)
                    },
                ],
                next: None,
            })
        });
        let session = cx.host().stream::<HostSession>();
        session.send(Session {
            connected: true,
            signer: "cd".into(),
            account: Some(21),
            ..Session::default()
        });
        cx.run_until_parked();
        assert!(cx.find("app-files").is_some(), "{:?}", cx.texts());
        let row = cx.find(&format!("app-{OLD_PAGE}"));
        assert_eq!(row.is_some(), lists_the_old_page, "{:?}", cx.texts());
        assert_eq!(cx.has_text("Old Apps page"), lists_the_old_page);
    }
}

#[test]
fn what_a_press_was_refused_for_stands_in_the_pane_it_was_pressed_in() {
    let mut cx = network(Network {
        node_refuses: true,
        ..running_files_waits()
    });
    press(&mut cx, "app-files");
    press(&mut cx, "apps-allow");
    let why = "Vote passed, change refused: invalid_input: node 3f9a takes no lane";
    reads(&cx, &[why]);
    let felt = cx.host().requests::<view::methods::HostHaptic>();
    assert_eq!(felt, [view::methods::Haptic::Failed]);
    press(&mut cx, "app-identity");
    assert!(!cx.has_text(why), "{:?}", cx.texts());
    press(&mut cx, "app-files");
    reads(&cx, &[why]);
}

#[test]
fn what_stopped_a_check_stands_in_the_pane_it_was_pressed_in_whatever_was_picked_meanwhile() {
    let mut cx = network(Network {
        protocol: RUNNING,
        core: Some(Cores::default()),
        ..Network::default()
    });
    cx.host().never::<HostMethods>();
    press(&mut cx, "app-core");
    press(&mut cx, "apps-update");
    press(&mut cx, "app-identity");
    cx.host()
        .refuse::<OpPut>("node_failed", "the release server is away");
    cx.host().handle::<HostMethods>(|()| {
        Ok(Hosted {
            level: view::wire::WIRE_LEVEL,
            kinds: vec![PUTS_OFFERED.into()],
        })
    });
    cx.host().answer_held::<HostMethods>();
    cx.run_until_parked();
    let says_why = |cx: &TestAppContext| {
        let texts = cx.texts();
        texts
            .iter()
            .any(|text| text.contains("the release server is away"))
    };
    assert!(!says_why(&cx), "{:?}", cx.texts());
    press(&mut cx, "app-core");
    assert!(says_why(&cx), "{:?}", cx.texts());
}
