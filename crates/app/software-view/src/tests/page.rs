//! The page over a fake host: a network that runs the old code of what a test names, the new code its
//! node's pack offers or, where it runs release, what the networks it follows sent, and the votes a
//! press starts, which the test's validators then agree to.
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use abi::open::Open;
use borsh::schema::BorshSchemaContainer;
use crosspond::Crosspond;
use halo::{Capability, Contract as Halo, Grants};
use node_wire::{CatalogPage, Offered, PackPage, Packed, tells};
use program::answers;
use program::asks;
use program::requires::{self, Stated, StatedEveryLink, StatedHalo, StatedOnAComputer};
use program::schema::{CALLS_SECTION, Callee, Calls, Table, part, table};
use program::since;
use programs::{Change, Holder, NOTICE, Op, PageResponse, Pending, Programs, Step};
use release::Release;
use updating::{Update, motion_of};
use valset::protocol::{Activation, Adoption, Core, Founding, Start, Upgrade};
use valset::{Motion, Part, Valset, WebUpdate};
use view::methods::{
    BlobBody, BlobSection, ChainDoor, ChainHeads, ClipboardWrite, Head, HostSession, HostVisible,
    LinkPlace, NamedQuery, NamedSubmit, NodeStatus, OpPut, ProgramDescribe, PutBlobs, Putting,
    Sectioned, Session, Submit, refusal,
};
use view::prelude::Query as Asked;
use view::prelude::*;
use view::testing::TestAppContext;

use super::computers::{self, Computers, READER, RUNNING, blob, code};
use super::{
    approvals_answers, asked, has_none, is_busy, press, reads, request, says, started, steps,
};
use crate::{Software, Went};

mod allowed;
mod back;
mod core;
mod everything;
mod heard;
mod linked;
mod moved;
mod named;
mod old_page;
mod older;
mod parts;
mod releases;
mod routed;
mod screens;
mod split_off;
mod start;
mod tried;
mod undo;
mod web;

const CROSSPOND: &str = "ducktape-industries/crosspond";
const CROSSPOND_SAYS: &str = "links to other networks";
const ACCOUNTS_SAYS: &str = "accounts, keys and agents";
const OLD_PAGE: &str = "ducktape-industries/apps";
const SHELF: &str = "x/shelf";
/// An app that is not here yet, whose name the reader holds.
const OWN: &str = "ducktape-industries/own";
const HEIGHT: u64 = NOTICE;
const RULES_BEGAN: u64 = HEIGHT;
/// The block at which what the validators agree to as a page opens takes effect.
const LANDS: u64 = HEIGHT + NOTICE;
const SEALPOND: u64 = 3;
const NOW_AT_3_40_PM: u64 = 56_400_000;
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
const TAKES_ON_A_ROLE: u8 = 20;
const MOVES_RECORDS: u8 = 22;
const NAMES_NO_WALK: u8 = 23;
const CALLS_ANOTHER_CROSSPOND: u8 = 24;
const ANOTHER_WEB: u8 = 25;
const ANSWERS_MORE: u8 = 26;
const TAKES_EVERY_LINK: u8 = 27;
const NEW_OWN: u8 = 28;
/// Programs whose screen asks chat what the chat that runs does not know.
const SCREEN_ASKS_CHAT: u8 = 29;
/// A screen with no program behind it, which asks crosspond what the one that runs does not know.
const SCREEN_ALONE: u8 = 30;
/// Crosspond's code that leaves to carrier what crosspond did itself, and a newer one that says so too.
const SPLITS_CARRIER: u8 = 46;
const SPLITS_CARRIER_STILL: u8 = 47;
/// Code for Accounts that lands after crosspond's newer code, and calls nobody.
const AFTER_CROSSPOND: u8 = 48;
const NEW_ROLE: &str = "notifications";
const RANK: &str = "ducktape-industries/rank";
const CHAT: &str = "ducktape-industries/chat";
const MESSAGING: &str = "crosspond/messaging";
const OLDER_APP: &str = "This app is older than this view. Update the app to see everything.";
const CHANGED: &str = "What this network runs or is offered has changed since this page read it, so nothing was sent. Press again.";

mod old {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Carry,
    }
}

mod another {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Op {
        Haul,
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

fn keeping<O: borsh::BorshSchema>(tables: &[Table]) -> BorshSchemaContainer {
    abi::section::schema::interface::<O, Asks, Answers>("fake", &[], tables)
}

fn interface<O: borsh::BorshSchema>() -> Vec<u8> {
    borsh::to_vec(&keeping::<O>(&[table::<u64>("records/")])).unwrap()
}

fn every_op_of(program: &str) -> Vec<u8> {
    let sends = program::asks::Asked {
        program: program.to_owned(),
        callee: Callee::Program(program.to_owned()),
        ops: true,
        queries: Some(Default::default()),
    };
    let asked = part::asked(&keeping::<new::Op>(&[]), &sends);
    borsh::to_vec(&asked.unwrap()).unwrap()
}

fn walks_its_records() -> Vec<u8> {
    let keeps = keeping::<new::Op>(&[table::<u64>("records/")]);
    let walks = program::schema::walking(keeps, "fake", &["records apart"]);
    borsh::to_vec(&walks).unwrap()
}

fn names_no_walk() -> Vec<u8> {
    let tables = [
        table::<u64>("records/"),
        table::<u64>(program::schema::WALKED),
    ];
    borsh::to_vec(&keeping::<new::Op>(&tables)).unwrap()
}

mod more {
    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Asks {
        Links,
        Doors,
    }

    #[allow(dead_code)]
    #[derive(borsh::BorshSchema)]
    pub enum Answers {
        Links(u64),
        Doors(u64),
    }
}

fn answers_more() -> Vec<u8> {
    let tables = [table::<u64>("records/")];
    let interface =
        abi::section::schema::interface::<new::Op, more::Asks, more::Answers>("fake", &[], &tables);
    borsh::to_vec(&interface).unwrap()
}

/// What an app is for, as the node's catalog says it.
fn summary(title: &str) -> String {
    let says = match title {
        "Programs" => "the roster of programs and its changes",
        "Accounts" => ACCOUNTS_SAYS,
        "Crosspond" => CROSSPOND_SAYS,
        "Files" => "shared folders",
        "Chat" => "rooms and threads",
        "Releases" => "the channels it follows and publishes",
        other => return format!("{other} summary"),
    };
    says.to_owned()
}

fn offered(id: &str, title: &str, byte: u8) -> Offered {
    Offered {
        id: id.to_owned(),
        title: title.to_owned(),
        summary: summary(title),
        roles: Vec::new(),
        view: false,
        founded: false,
        required: false,
        needs: Vec::new(),
        needed_by: Vec::new(),
        code: blob(byte),
        code_len: 9,
        params: Vec::new(),
    }
}

/// The new code of a screen with no program behind it.
fn shelf() -> Offered {
    Offered {
        view: true,
        ..offered(SHELF, "Shelf", SCREEN_ALONE)
    }
}

fn section(
    code_asked: &str,
    name: &str,
    rules: u64,
    takes_connections: &[u8],
    does: &[Capability],
    works_without: &[Capability],
    switched: &[u8],
) -> Option<Vec<u8>> {
    let runs_the_old = code_asked == code(LIVE);
    if name == since::SECTION {
        let since = match code_asked == code(NEEDS_NEWER) {
            true => RUNNING + 1,
            false => rules,
        };
        return (!runs_the_old).then(|| abi::encode(&since));
    }
    if name == requires::SECTION {
        let needy = code_asked == code(NEEDS_RANK);
        let takes_on = code_asked == code(TAKES_ON_A_ROLE);
        let mut takes = takes_connections.iter();
        let takes = takes.any(|byte| code_asked == code(*byte));
        let has_switch = switched.iter().any(|byte| code_asked == code(*byte));
        let is_one_of = |codes: &[u8]| codes.iter().any(|byte| code_asked == code(*byte));
        let splits = is_one_of(&[SPLITS_CARRIER, SPLITS_CARRIER_STILL]);
        let lands_after = is_one_of(&[AFTER_CROSSPOND]);
        return Some(requires::write(&Stated {
            programs: needy.then(|| RANK.to_owned()).into_iter().collect(),
            halo: takes.then(|| StatedHalo {
                grants: does.to_vec(),
                targets: Vec::new(),
                optional: works_without.to_vec(),
            }),
            on_a_computer: has_switch.then(|| StatedOnAComputer {
                title: "Files".to_owned(),
                says: "Opens files there.".to_owned(),
                has_switch,
            }),
            fills: takes_on.then(|| NEW_ROLE.to_owned()).into_iter().collect(),
            split_off: splits
                .then(|| "ducktape-industries/carrier".to_owned())
                .into_iter()
                .collect(),
            lands_after: lands_after
                .then(|| CROSSPOND.to_owned())
                .into_iter()
                .collect(),
            every_link: (code_asked == code(TAKES_EVERY_LINK))
                .then(|| StatedEveryLink {
                    role: MESSAGING.to_owned(),
                    told: Vec::new(),
                })
                .into_iter()
                .collect(),
            ..Stated::default()
        }));
    }
    let has_more_answers = code_asked == code(ANSWERS_MORE);
    if name == answers::SECTION {
        return has_more_answers.then(|| b"Links Links\nDoors Doors\n".to_vec());
    }
    if name == asks::SECTION {
        let asked_by_screens = [(SCREEN_ASKS_CHAT, CHAT), (SCREEN_ALONE, CROSSPOND)];
        let mut asked = asked_by_screens.into_iter();
        let (_, asked) = asked.find(|(screen, _)| code_asked == code(*screen))?;
        let asks: Calls = vec![(Callee::Program(asked.to_owned()), every_op_of(asked))];
        return Some(borsh::to_vec(&asks).unwrap());
    }
    if name != CALLS_SECTION {
        return Some(match runs_the_old {
            true => interface::<old::Op>(),
            false if code_asked == code(MOVES_RECORDS) => walks_its_records(),
            false if code_asked == code(NAMES_NO_WALK) => names_no_walk(),
            false if has_more_answers => answers_more(),
            false => interface::<new::Op>(),
        });
    }
    let calls = [
        (IDENTITY, CROSSPOND),
        (IDENTITY, RANK),
        (CALLS_ANOTHER_CROSSPOND, CROSSPOND),
        (NEEDS_RANK, RANK),
        (CALLS_CHAT, CHAT),
        (NEW_PROGRAMS, "identity"),
        (SCREEN_ASKS_CHAT, "identity"),
    ];
    let built_against = match code_asked == code(CALLS_ANOTHER_CROSSPOND) {
        true => interface::<another::Op>(),
        false => interface::<new::Op>(),
    };
    let calls: Calls = calls
        .into_iter()
        .filter(|(caller, _)| code_asked == code(*caller))
        .map(|(_, callee)| (Callee::Program(callee.to_owned()), built_against.clone()))
        .collect();
    Some(borsh::to_vec(&calls).unwrap())
}

fn row(grants: &[Capability]) -> Grants {
    Grants {
        grants: grants.to_vec(),
        targets: Vec::new(),
    }
}

fn receipt(program: &str, nested: Vec<Receipt>) -> Receipt {
    Receipt {
        program: program.into(),
        outcome: Outcome::Applied { output: vec![] },
        events: vec![],
        nested,
    }
}

type Rows = Vec<(&'static str, Grants)>;
type ForOwners = Option<Vec<(String, bool)>>;

struct Network {
    account: Option<u64>,
    protocol: u64,
    needed: u64,
    /// The votes its validators cast already.
    motions: Vec<valset::Waiting>,
    asked: Vec<valset::Asked>,
    /// The votes that passed here before, the last one first.
    passed: Vec<valset::Passed>,
    computers: Computers,
    /// Those whose code that runs is from before a vote could be asked for or carry several changes.
    older: Vec<&'static str>,
    waiting: Vec<Pending>,
    /// The codes it refused, each with why.
    refused: Vec<(&'static str, u8, &'static str)>,
    runs: Vec<(&'static str, u8)>,
    ran: Vec<(&'static str, u8, u8)>,
    renames: Option<Vec<(&'static str, &'static str)>>,
    lists_the_old_page: bool,
    /// The screens with no program behind them that it runs, each by its old code.
    screens: Vec<&'static str>,
    programs_offered: u8,
    accounts_offered: u8,
    crosspond_offered: u8,
    /// What its node's catalog offers after the apps of every test.
    offers: Vec<Offered>,
    /// The roles it gave beside those of every test.
    fills: Vec<(&'static str, &'static str)>,
    lists: Lists,
    serves: Serves,
    touch: bool,
    takes_connections: Vec<u8>,
    does: Vec<Capability>,
    /// What those codes could do beside, whose halo then keeps what a computer's owner may add.
    works_without: Vec<Capability>,
    /// The codes that state a switch on each computer.
    switched: Vec<u8>,
    /// What the vote says of each program on the computers people add; none from a halo before that.
    for_owners: ForOwners,
    /// Whether what its host puts is held at once; a put stays open otherwise.
    holds_at_once: bool,
    rows: Rows,
    releases: Option<Releases>,
    /// What its host answers otherwise than in every test.
    otherwise: fn(&TestAppContext),
}

/// What a network that runs release follows, and what was sent to it.
struct Releases {
    /// The name release runs by here.
    program: &'static str,
    follows: Vec<release::Follow>,
    may_update: bool,
    arrivals: Vec<release::Arrival>,
    coming: Vec<release::Coming>,
    origins: Option<Vec<(abi::BlobId, release::Origin)>>,
    checksums: Option<Vec<(u8, release::Checksum)>>,
    ring: u64,
}

/// Who can say what the node's pack holds.
#[derive(Clone, Copy, Default)]
enum Lists {
    TheWebApp,
    #[default]
    NothingAsTheNodeIsOlder,
}

/// What the network's valset says of its web app.
#[derive(Clone, Copy, Default)]
enum Serves {
    #[default]
    NoneVoted,
    Archive(abi::BlobId),
    ArchiveAfter(abi::BlobId, abi::BlobId),
}

impl Serves {
    fn web(self) -> Option<valset::web::Web> {
        let (archive, before) = match self {
            Self::NoneVoted => return None,
            Self::Archive(archive) => (archive, None),
            Self::ArchiveAfter(archive, before) => (archive, Some(before)),
        };
        Some(valset::web::Web { archive, before })
    }
}

impl Default for Network {
    fn default() -> Self {
        Self {
            account: Some(READER),
            protocol: RUNNING,
            needed: 1,
            motions: Vec::new(),
            asked: Vec::new(),
            passed: Vec::new(),
            computers: Computers::default(),
            older: Vec::new(),
            waiting: Vec::new(),
            refused: Vec::new(),
            runs: vec![("identity", 5), (CROSSPOND, 6), ("files", 7)],
            ran: Vec::new(),
            renames: Some(Vec::new()),
            lists_the_old_page: false,
            screens: Vec::new(),
            programs_offered: NEW_PROGRAMS,
            accounts_offered: IDENTITY,
            crosspond_offered: NEW_CROSSPOND,
            offers: Vec::new(),
            fills: Vec::new(),
            lists: Lists::default(),
            serves: Serves::default(),
            touch: false,
            takes_connections: Vec::new(),
            does: vec![Capability::Submit, Capability::Lane],
            works_without: Vec::new(),
            switched: Vec::new(),
            for_owners: None,
            holds_at_once: true,
            rows: Vec::new(),
            releases: None,
            otherwise: |_| {},
        }
    }
}

struct Chain {
    height: u64,
    protocol: u64,
    /// The newer rules its validators took, each with the block it begins at.
    adopted: Vec<Adoption>,
    needed: u64,
    motions: Vec<valset::Waiting>,
    asked: Vec<valset::Asked>,
    passed: Vec<valset::Passed>,
    computers: Computers,
    older: Vec<&'static str>,
    runs: Vec<programs::Entry>,
    before: Vec<programs::Before>,
    renames: Option<Vec<(&'static str, &'static str)>>,
    views: Vec<programs::View>,
    waiting: Vec<Pending>,
    refused: Vec<(&'static str, u8, &'static str)>,
    needs: Vec<programs::Needs>,
    fills: Vec<(&'static str, &'static str)>,
    serves: Serves,
    rows: Rows,
    offered: Vec<(String, Vec<Capability>)>,
    for_owners: ForOwners,
    releases: Option<Releases>,
    /// What of the frame sent last the reader sent as themselves.
    sent: Vec<Receipt>,
}

type Held = Rc<RefCell<Chain>>;

fn took(protocol: u64) -> Vec<Adoption> {
    let first = Activation {
        version: abi::began::FIRST,
        from: 0,
    };
    let next = Activation {
        version: protocol,
        from: RULES_BEGAN,
    };
    let upgrade = Upgrade {
        previous: first,
        next,
    };
    let took_newer = protocol > first.version;
    let adoption = took_newer.then_some(Adoption { at: 1, upgrade });
    adoption.into_iter().collect()
}

impl Chain {
    fn becomes(&mut self, entry: programs::Entry) {
        let program = entry.program.clone();
        let was = self.runs.iter().find(|runs| runs.program == program);
        let was = was.map(|was| was.code).filter(|was| *was != entry.code);
        let mut kept = self.before.iter();
        let undone = kept.any(|kept| {
            let comes_back = kept.program == program && kept.code == entry.code;
            comes_back && !kept.undone
        });
        if let Some(code) = was {
            self.before.retain(|before| before.program != program);
            self.before.push(programs::Before {
                program: program.clone(),
                code,
                height: HEIGHT - 1,
                time: NOW_AT_3_40_PM - 60_000,
                undone,
            });
        }
        self.runs.retain(|runs| runs.program != program);
        self.runs.push(entry);
    }

    /// `program` runs `code`, which took the place of `before`.
    fn ran(&mut self, (program, code, before): (&str, u8, u8)) {
        let mut runs = self.runs.iter();
        let entry = runs.find(|entry| entry.program == program);
        let entry = entry.expect("an app the network runs").clone();
        for code in [before, code].map(blob) {
            self.becomes(programs::Entry {
                code,
                ..entry.clone()
            });
        }
        self.before.retain(|kept| {
            let is_one = kept.program != program || kept.code == blob(before);
            is_one && !kept.undone
        });
    }

    fn is_older(&self, program: &str) -> bool {
        let mut runs = self.runs.iter();
        let runs_the_old = runs.any(|runs| runs.program == program && runs.code == blob(LIVE));
        runs_the_old && self.older.contains(&program)
    }

    fn schedules(&mut self, blocks: u64, step: Step, by: Option<u64>) {
        let Step { change, after, .. } = step;
        let (program, height) = (change.program().to_owned(), self.height + blocks);
        self.waiting
            .retain(|pending| pending.change.program() != program);
        self.needs.retain(|needs| needs.program != program);
        if !after.is_empty() {
            self.needs.push(programs::Needs {
                program,
                height,
                after,
            });
        }
        self.waiting.push(Pending { height, change, by });
    }

    fn takes(&mut self, op: Op, by: Option<u64>) {
        match op {
            Op::ScheduleTogether { blocks, changes } => {
                assert!(!self.is_older(programs::PROGRAM), "an op it has not got");
                for step in changes {
                    self.schedules(blocks, step, by);
                }
            }
            Op::ScheduleOverIn {
                blocks,
                change,
                expected,
            } => {
                let step = Step {
                    change,
                    expected,
                    after: Vec::new(),
                };
                self.schedules(blocks, step, by);
            }
            Op::Cancel { height, program } => self.waiting.retain(|pending| {
                (pending.height, pending.change.program()) != (height, program.as_str())
            }),
            other => panic!("unexpected op: {other:?}"),
        }
    }

    fn asks(&mut self, motion: &Motion, note: String) {
        let asked = request(motion, note, self.computers.people());
        self.asked.retain(|other| other.motion != asked.motion);
        self.asked.push(asked);
    }

    /// What its validators agreed to comes about: a change of its programs once its block has come, and
    /// all else at once.
    fn carries_out(&mut self, motion: &Motion) {
        match motion {
            Motion::Together(parts) => {
                for part in parts {
                    self.carries_out(&part.motion());
                }
            }
            Motion::WebUpdate(update) => self.serves = Serves::Archive(update.archive),
            Motion::CoreUpdate(update) => {
                self.computers.voted = Some(Core {
                    version: self.protocol,
                    platforms: update.read().unwrap().platforms,
                });
            }
            Motion::Role { role, op } => match role.as_str() {
                abi::role::PROGRAMS => self.takes(abi::decode(op).unwrap(), None),
                abi::role::HALO => self.allows(abi::decode(op).unwrap()),
                abi::role::CROSSPOND => {}
                role => panic!("unexpected role: {role}"),
            },
            motion => panic!("unexpected motion: {motion:?}"),
        }
    }

    fn allows(&mut self, op: halo::Op) {
        if let halo::Op::ForOwners { program, starts } = op {
            let ruled = self.for_owners.as_mut().expect("a halo that reads it");
            ruled.retain(|(id, _)| *id != program);
            ruled.extend(starts.map(|starts| (program, starts)));
            return;
        }
        if let halo::Op::ChangeOptional { program, add, .. } = op {
            self.offered.push((program, add));
            return;
        }
        let row = |program: &str| self.row(program).expect("a row the test gave");
        let (program, whole) = match op {
            halo::Op::Grants {
                program,
                grants: Some(whole),
            } => (program, whole),
            halo::Op::ChangeGrants { program, add, .. } => {
                let mut whole = row(&program);
                whole.grants.extend(add.grants);
                whole.targets.extend(add.targets);
                (program, whole)
            }
            other => panic!("unexpected op: {other:?}"),
        };
        let held = self.rows.iter_mut().find(|(id, _)| *id == program);
        held.expect("a row the test gave").1 = whole;
    }

    fn row(&self, program: &str) -> Option<Grants> {
        let mut rows = self.rows.iter();
        rows.find(|(id, _)| *id == program)
            .map(|(_, row)| row.clone())
    }

    fn release(&mut self) -> &mut Releases {
        let releases = self.releases.as_mut();
        releases.expect("a network that runs release")
    }

    fn lands(&mut self) {
        let waiting = std::mem::take(&mut self.waiting);
        let (lands, waits) = waiting
            .into_iter()
            .partition(|pending| pending.height <= self.height);
        self.waiting = waits;
        let lands: Vec<Pending> = lands;
        for pending in lands {
            match pending.change {
                Change::Set(entry) | Change::Publish { entry, .. } => self.becomes(entry),
                Change::Remove(name) => self.runs.retain(|runs| runs.program != name),
                Change::RemoveView(name) => self.views.retain(|view| view.name != name),
                change => panic!("unexpected change: {change:?}"),
            }
        }
    }
}

impl Releases {
    fn takes(&mut self, op: &release::Op) {
        let (n, becomes) = match op {
            release::Op::Go { arrival } => (*arrival, release::State::Requesting),
            release::Op::Withdraw { arrival } => (*arrival, release::State::Withdrawn),
            other => panic!("unexpected op: {other:?}"),
        };
        let arrived = self.arrivals.iter_mut().find(|arrived| arrived.n == n);
        arrived.expect("an arrival").state = becomes;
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

fn catalog(cx: &TestAppContext, [programs, accounts, crosspond]: [u8; 3], others: Vec<Offered>) {
    cx.host().handle::<Tells<tells::Catalog>>(move |_| {
        let every_test = vec![
            offered("programs", "Programs", programs),
            offered("identity", "Accounts", accounts),
            offered(CROSSPOND, "Crosspond", crosspond),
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
    if !matches!(lists, Lists::TheWebApp) {
        cx.host()
            .refuse::<Tells<tells::Pack>>(refusal::UNKNOWN_REQUEST, "no such method");
        return;
    }
    cx.host().handle::<Tells<tells::Pack>>(|asked| {
        let held = |name: &str, kind: &str, byte| {
            Open::of(&Packed {
                name: name.into(),
                kind: kind.into(),
                blob: blob(byte),
                len: 12,
            })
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

/// The page goes out of sight and comes back, as somebody looks at another pane meanwhile.
fn looks_away_and_back(cx: &mut TestAppContext) {
    let sight = cx.host().stream::<HostVisible>();
    for is_in_sight in [false, true] {
        sight.send(is_in_sight);
        cx.run_until_parked();
    }
}

fn holds(put: PutBlobs) -> Result<Putting, Error> {
    Ok(Putting::Held(vec![[7; 32]; put.blobs.len()]))
}

fn put(cx: &TestAppContext) -> Vec<String> {
    let blobs = cx.host().requests::<OpPut>().into_iter();
    let blobs = blobs.flat_map(|put| put.blobs);
    let named = blobs.map(|blob| match blob.body {
        BlobBody::Offered { blob, .. } => blob,
        body => panic!("the node offers what is put: {body:?}"),
    });
    named.collect()
}

fn entry(program: &str, params: u8) -> programs::Entry {
    programs::Entry {
        program: program.into(),
        code: blob(LIVE),
        params: vec![params],
    }
}

fn filled(chain: &Chain) -> Vec<programs::Filled> {
    let filled = [
        ("identity", "identity"),
        ("chat", CHAT),
        (abi::role::VALIDATORS, valset::PROGRAM),
        (approvals_trait::NAME, "acme/approvals"),
    ];
    let filled = filled.into_iter().chain(chain.fills.iter().copied());
    let releases = chain.releases.as_ref();
    let releases = releases.map(|releases| (release::ROLE, releases.program));
    let filled = filled
        .chain(releases)
        .map(|(role, program)| programs::Filled {
            role: role.to_owned(),
            program: program.to_owned(),
            office: true,
        });
    filled.collect()
}

fn programs_answer(cx: &TestAppContext, chain: Held) {
    cx.host().answers_who_fills();
    cx.host().handle::<Asked<Programs>>(move |query| {
        let chain = chain.borrow();
        let is_known_to_all = matches!(
            query,
            programs::Query::Roster
                | programs::Query::Scheduled { .. }
                | programs::Query::Roles
                | programs::Query::Owner(_)
        );
        let is_new_to_it = chain.is_older(programs::PROGRAM) && !is_known_to_all;
        if is_new_to_it {
            return Err(is_older_than_that(programs::PROGRAM));
        }
        Ok(match query {
            programs::Query::Roster => programs::Reply::Roster {
                height: chain.height,
                programs: chain.runs.clone(),
                views: chain.views.clone(),
            },
            programs::Query::Scheduled { .. } => {
                programs::Reply::Scheduled(one_page(chain.waiting.clone()))
            }
            programs::Query::Needs { .. } => programs::Reply::Needs(one_page(chain.needs.clone())),
            programs::Query::LandAsOne => {
                let as_one = abi::version::Version::AsOne as u64;
                programs::Reply::LandAsOne(chain.protocol >= as_one)
            }
            programs::Query::Unlanded { .. } => {
                let refused = chain.refused.iter().copied().map(unlanded);
                programs::Reply::Unlanded(one_page(refused.collect()))
            }
            programs::Query::Before { names } => {
                let of = |name: String| {
                    let mut kept = chain.before.iter();
                    kept.find(|before| before.program == name).cloned()
                };
                programs::Reply::Before(names.into_iter().map(of).collect())
            }
            programs::Query::Renames(_) => {
                let too_old = Error::new(abi::reason::INVALID_INPUT, "the query does not decode");
                let renames = chain.renames.clone().ok_or(too_old)?;
                let held = |(from, to): (&str, &str)| (from.to_owned(), to.to_owned());
                programs::Reply::Renames(renames.into_iter().map(held).collect())
            }
            programs::Query::Roles => programs::Reply::Roles(programs::every_role(filled(&chain))),
            programs::Query::Filled => programs::Reply::Filled(filled(&chain)),
            programs::Query::Owner(name) => programs::Reply::Owner {
                height: chain.height,
                holder: Some(match name.as_str() {
                    CROSSPOND | OWN => Holder::Account(READER),
                    _ => Holder::Vote,
                }),
            },
            programs::Query::MayUpdate { .. } => {
                let mut releases = chain.releases.iter();
                let may = releases.any(|releases| releases.may_update);
                programs::Reply::MayUpdate(may.then_some(true))
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn unlanded((program, code, why): (&str, u8, &str)) -> programs::Unlanded {
    programs::Unlanded {
        height: HEIGHT - 1,
        ended: programs::Asked {
            height: HEIGHT - 1,
            time: NOW_AT_3_40_PM - 60_000,
        },
        program: program.into(),
        change: to(program, code, 5).change,
        stays: Some(blob(LIVE)),
        by: None,
        asked: None,
        source: None,
        why: programs::Why::Refused(abi::Refusal::new(abi::reason::WRONG_STATE, why)),
    }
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

fn release_answer(releases: &Releases, query: release::Query) -> Result<release::Reply, Error> {
    Ok(match query {
        release::Query::Latest { asker, .. } => {
            release::Reply::Latest(one_page(releases.newest(asker)))
        }
        release::Query::Follows { .. } => {
            release::Reply::Follows(one_page(releases.follows.clone()))
        }
        release::Query::Coming { .. } => release::Reply::Coming(one_page(releases.coming.clone())),
        release::Query::Origins { codes, .. } => match &releases.origins {
            Some(said) => {
                let of = |code: &abi::BlobId| said.iter().find(|(of, _)| of == code);
                let said = codes.iter().map(|code| Some(of(code)?.1.clone()));
                release::Reply::Origins(said.collect())
            }
            None => return Err(is_older_than_that(release::PROGRAM)),
        },
        release::Query::Checksums { codes } => {
            let Some(checksums) = &releases.checksums else {
                return Err(is_older_than_that(release::PROGRAM));
            };
            let of = |code: &abi::BlobId| {
                let mut checksums = checksums.iter();
                let found = checksums.find(|(byte, _)| blob(*byte) == *code)?;
                Some(found.1.text())
            };
            release::Reply::Checksums(codes.iter().map(of).collect())
        }
        other => panic!("unexpected query: {other:?}"),
    })
}

fn release_answers(cx: &TestAppContext, chain: Held) {
    cx.host().handle::<Asked<Crosspond>>(|query| match query {
        crosspond::Query::Called { link: SEALPOND } => {
            Ok(crosspond::Reply::Called(Some("sealpond".into())))
        }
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

fn valset_answers(cx: &TestAppContext, chain: Held) {
    let held = chain.clone();
    approvals_answers(cx, move || held.borrow().asked.clone());
    cx.host().handle::<Asked<Valset>>(move |query| {
        let chain = chain.borrow();
        let is_known_to_all = matches!(
            query,
            valset::Query::Validators
                | valset::Query::Members
                | valset::Query::Voices { .. }
                | valset::Query::Ballots { .. }
                | valset::Query::Core { .. }
                | valset::Query::ProtocolStart
                | valset::Query::Upgrades { .. }
        );
        let is_new_to_it = chain.is_older(valset::PROGRAM) && !is_known_to_all;
        if is_new_to_it {
            return Err(is_older_than_that(valset::PROGRAM));
        }
        if let Some(reply) = chain.computers.answers(&query) {
            return Ok(reply);
        }
        Ok(match query {
            valset::Query::AllPassed { .. } => {
                valset::Reply::AllPassed(one_page(chain.passed.clone()))
            }
            valset::Query::Web => valset::Reply::Web(chain.serves.web()),
            valset::Query::Waiting { .. } => valset::Reply::Waiting {
                needed: chain.needed,
                page: one_page(chain.motions.iter().map(Open::of).collect()),
            },
            valset::Query::Ballots { .. } => valset::Reply::Motions {
                needed: chain.needed,
                page: one_page(chain.motions.iter().map(older::ballot).collect()),
            },
            valset::Query::Asked { .. } => {
                valset::Reply::Asked(one_page(chain.asked.iter().map(Open::of).collect()))
            }
            valset::Query::ProtocolStart => {
                valset::Reply::ProtocolStart(Some(Start::Created(Founding {
                    genesis: [0; 32],
                    epoch_length: 64,
                    version: abi::began::FIRST,
                })))
            }
            valset::Query::Upgrades { .. } => {
                let adopted = chain.adopted.clone();
                let wrote_last = adopted.iter().map(|adoption| adoption.at).max();
                valset::Reply::Upgrades(PageResponse {
                    height: wrote_last.unwrap_or_default(),
                    ..one_page(adopted)
                })
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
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

fn unread_by_halo() -> Error {
    Error::new(abi::reason::INVALID_INPUT, "halo: Query did not decode")
}

fn halo_answers(
    cx: &TestAppContext,
    chain: Held,
    takes_connections: Vec<u8>,
    (does, works_without): (Vec<Capability>, Vec<Capability>),
    switched: Vec<u8>,
) {
    let keeps_optional = !works_without.is_empty();
    let rules = chain.borrow().protocol;
    cx.host().handle::<BlobSection>(move |ask| {
        Ok(Some(Sectioned {
            section: section(
                &ask.id,
                &ask.name,
                rules,
                &takes_connections,
                &does,
                &works_without,
                &switched,
            ),
        }))
    });
    cx.host().handle::<ProgramDescribe>(|(program, op)| {
        assert_eq!(program, halo::PROGRAM);
        Ok(Some(halo::describe(&abi::decode(&op).unwrap())))
    });
    cx.host().handle::<Asked<Halo>>(move |query| {
        Ok(match query {
            halo::Query::Running { .. } => chain.borrow().computers.their_halos(),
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
            halo::Query::ForOwners { program } => {
                let chain = chain.borrow();
                let ruled = chain.for_owners.as_ref().ok_or_else(unread_by_halo)?;
                let ruled = ruled.iter().find(|(id, _)| *id == program);
                halo::Reply::ForOwners(ruled.map(|(_, starts)| *starts))
            }
            halo::Query::Optional { program } if keeps_optional => {
                let chain = chain.borrow();
                let offered = chain.offered.iter().filter(|(id, _)| *id == program);
                halo::Reply::Optional(offered.flat_map(|(_, add)| add.clone()).collect())
            }
            halo::Query::Optional { .. } => return Err(unread_by_halo()),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn seated(account: Option<u64>) -> Session {
    Session {
        connected: true,
        signer: "ab".into(),
        account,
        chain_id: "duckpond#725bcad1".into(),
        ..Session::default()
    }
}

/// The newest block is `at`, and the page has not heard of it.
fn stands_at(cx: &TestAppContext, chain: &Held, at: u64) {
    chain.borrow_mut().height = at;
    let status = NodeStatus {
        height: at,
        block_time_ms: 1000,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, comes_at(at));
}

fn opened(cx: &mut TestAppContext, chain: &Held, account: Option<u64>, touch: bool) {
    cx.host().handle::<ChainDoor>(|_| Ok(None));
    stands_at(cx, chain, RULES_BEGAN - 1);
    let session = cx.host().stream::<HostSession>();
    cx.open::<Software>();
    session.send(seated(account));
    cx.simulate_touch(touch);
    cx.run_until_parked();
    stands_at(cx, chain, RULES_BEGAN);
    looks_away_and_back(cx);
}

fn network(network: Network) -> TestAppContext {
    on_chain(network).0
}

fn on_chain(network: Network) -> (TestAppContext, Held) {
    let mut cx = TestAppContext::new();
    let runs = network.runs.iter();
    let old_page = network.lists_the_old_page.then_some(OLD_PAGE);
    let views = old_page.into_iter().chain(network.screens);
    let views = views.map(|name| programs::View {
        name: name.into(),
        view: blob(LIVE),
    });
    let mut chain = Chain {
        height: HEIGHT,
        protocol: network.protocol,
        adopted: took(network.protocol),
        needed: network.needed,
        motions: network.motions,
        asked: network.asked,
        passed: network.passed,
        computers: network.computers,
        older: network.older,
        runs: runs.map(|(id, params)| entry(id, *params)).collect(),
        before: Vec::new(),
        renames: network.renames,
        views: views.collect(),
        waiting: network.waiting,
        refused: network.refused,
        needs: Vec::new(),
        fills: network.fills,
        serves: network.serves,
        rows: network.rows,
        offered: Vec::new(),
        for_owners: network.for_owners,
        releases: network.releases,
        sent: Vec::new(),
    };
    for ran in network.ran {
        chain.ran(ran);
    }
    let release = chain.releases.as_ref().map(|releases| releases.program);
    computers::identity_answers(&cx, release);
    computers::offers(&cx, &chain.computers);
    let chain = Rc::new(RefCell::new(chain));
    catalog(
        &cx,
        [
            network.programs_offered,
            network.accounts_offered,
            network.crosspond_offered,
        ],
        network.offers,
    );
    pack(&cx, network.lists);
    programs_answer(&cx, chain.clone());
    valset_answers(&cx, chain.clone());
    if network.holds_at_once {
        cx.host().ends::<OpPut>(holds);
    }
    halo_answers(
        &cx,
        chain.clone(),
        network.takes_connections,
        (network.does, network.works_without),
        network.switched,
    );
    release_answers(&cx, chain.clone());
    takes_submits(&cx, &chain);
    (network.otherwise)(&cx);
    opened(&mut cx, &chain, network.account, network.touch);
    (cx, chain)
}

fn takes_submits(cx: &TestAppContext, chain: &Held) {
    let held = chain.clone();
    cx.host().handle::<Submit<Programs>>(move |op| {
        let mut chain = held.borrow_mut();
        chain.takes(op, Some(READER));
        chain.sent.push(receipt(programs::PROGRAM, Vec::new()));
        Ok(view::testing::applied(Vec::new()))
    });
    let held = chain.clone();
    cx.host().handle::<Submit<Release>>(move |op| {
        held.borrow_mut().release().takes(&op);
        Ok(view::testing::applied(Vec::new()))
    });
    let held = chain.clone();
    cx.host().handle::<NamedSubmit>(move |asked| {
        let mut chain = held.borrow_mut();
        let releases = chain.release();
        assert_eq!(asked.target, releases.program);
        releases.takes(&abi::decode(&asked.body).unwrap());
        Ok(view::testing::applied(Vec::new()))
    });
    let held = chain.clone();
    cx.host().handle::<Submit<Valset>>(move |op| {
        let valset::Op::Ask { motion, note } = op else {
            panic!("the page starts votes and casts none: {op:?}");
        };
        held.borrow_mut().asks(&motion, note);
        Ok(view::testing::applied(Vec::new()))
    });
    let held = chain.clone();
    cx.host().handle::<ChainTx>(move |_| {
        let frame = receipt("$bulk", std::mem::take(&mut held.borrow_mut().sent));
        Ok(Some(Located {
            tx: Tx {
                target: frame.program.clone(),
                receipt: Some(frame),
                ..Tx::default()
            },
            ..Located::default()
        }))
    });
}

/// Where a press on `id` goes.
fn opens(cx: &mut TestAppContext, id: &str) -> String {
    press(cx, id);
    let mut gone_to = cx.host().visited(LinkPlace::Here);
    gone_to.pop().expect("a link opened")
}

fn types(cx: &mut TestAppContext, field: &str, text: &str) {
    cx.simulate_input(field, text);
    cx.run_until_parked();
}

fn notes(cx: &TestAppContext) -> Vec<String> {
    started(cx).into_iter().map(|(_, note)| note).collect()
}

fn hears(cx: &TestAppContext, words: &str) -> bool {
    cx.heard().iter().any(|heard| heard.contains(words))
}

/// Enough validators approve everything they were asked for.
fn agreed(cx: &mut TestAppContext, chain: &Held) {
    let mut held = chain.borrow_mut();
    let asked = std::mem::take(&mut held.asked);
    assert!(!asked.is_empty(), "nobody was asked: {:?}", cx.texts());
    for asked in asked {
        held.carries_out(&asked.motion.read().unwrap());
    }
    drop(held);
    cx.host().landed();
    cx.run_until_parked();
}

/// When block `at` comes, on a network whose blocks keep their pace.
fn comes_at(at: u64) -> u64 {
    NOW_AT_3_40_PM + at.saturating_sub(HEIGHT) * 1_000
}

/// Block `at` comes, with every change that takes effect by then.
fn comes(cx: &mut TestAppContext, chain: &Held, at: u64) {
    stands_at(cx, chain, at);
    chain.borrow_mut().lands();
    cx.host().landed();
    hears_of(cx, at);
}

fn hears_of(cx: &mut TestAppContext, at: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        height: at,
        time: comes_at(at),
        ..Head::default()
    });
    cx.run_until_parked();
}

/// The change that puts `code` over what `program` runs as a page opens.
fn to(program: &str, code: u8, params: u8) -> Step {
    Step {
        change: Change::Set(programs::Entry {
            program: program.into(),
            code: blob(code),
            params: vec![params],
        }),
        expected: Some(blob(LIVE)),
        after: Vec::new(),
    }
}

fn after(first: &[&str], step: Step) -> Step {
    Step {
        after: first.iter().map(|first| (*first).to_owned()).collect(),
        ..step
    }
}

/// The new Accounts calls what only the new Crosspond has.
fn both() -> Vec<Step> {
    vec![
        after(&[CROSSPOND], to("identity", IDENTITY, 5)),
        to(CROSSPOND, NEW_CROSSPOND, 6),
    ]
}

fn update(steps: Vec<Step>) -> Update {
    let named = steps.into_iter();
    let named = named.map(|step| (step.change.program().to_owned(), step));
    Update {
        programs: named.collect(),
        ..Update::default()
    }
}

fn vote(steps: Vec<Step>) -> Motion {
    update(steps).motion().expect("a vote for something")
}

fn changed(motion: &Motion) -> BTreeSet<String> {
    let steps = steps(motion).into_iter();
    steps.map(|step| step.change.program().to_owned()).collect()
}

fn named(programs: &[&str]) -> BTreeSet<String> {
    programs.iter().map(|name| (*name).to_owned()).collect()
}

/// The vote that cancels what is to change `programs` at `LANDS`.
fn takes_back(programs: &[&str]) -> Motion {
    let parts = programs.iter().map(|program| Part::Role {
        role: abi::role::PROGRAMS.into(),
        op: abi::encode(&Op::Cancel {
            height: LANDS,
            program: (*program).into(),
        }),
        with: Vec::new(),
    });
    motion_of(parts.collect()).expect("a change to take back")
}

fn id(motion: &Motion) -> String {
    vote_view::open::id(&abi::encode(motion))
}

/// A vote for `motion` that the validators of `voters` cast.
fn cast(motion: &Motion, voters: &[usize]) -> valset::Waiting {
    let voters = voters.iter().map(|at| computers::node_key(*at));
    valset::Waiting {
        motion: Open::of(motion),
        voters: voters.collect(),
        from: valset::Later(None),
    }
}

fn to_come(change: Change, by: Option<u64>) -> Pending {
    Pending {
        height: LANDS,
        change,
        by,
    }
}
