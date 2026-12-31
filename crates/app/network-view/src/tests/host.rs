//! A network the page reads and starts votes in: what each program answers, whom valset asks to approve
//! a motion, and what comes of it once enough of them did.
use std::cell::RefCell;
use std::rc::Rc;

use abi::open::Open;
use abi::version::Version;
use identity_role::{
    Category, Contract as Identity, FOREIGN, Ground, Kind, Known, Profile, Reference, Standing,
};
use programs_role::{Course, PageResponse, PageRows};
use protocol::Protocol;
use valset::protocol::{Activation, Binary, Founding, Platform, Source, Start};
use valset::{
    Asked, CoreUpdate, Decision, Later, Limits, Motion, NextBlockTime, NextLimits,
    NextPreparationMemory, Outcome, Part, Passed, QueryPolicy, Request, Setting, Settings, Valset,
    VoteStands, Voter, Waiting, WhichVotes,
};
use view::methods::{
    ChainHeads, ClipboardWrite, Description, Head, HostPage, HostPages, HostRoute, HostSession,
    HostShow, Lead, LinkVisit, NodeStatus, ProgramDescribe, Session, Submit, WatchHostPages,
};
use view::prelude::*;
use view::testing::TestAppContext;

use crate::Operations;

pub const HEIGHT: u64 = 10;
pub const EPOCH: u64 = 64;
pub const RUNNING: u64 = Version::Running as u64;
pub const GROWTH: u64 = Version::Growth as u64;
pub const PREPARED: u64 = Version::Prepared as u64;
pub const CLOSED: u64 = Version::Closed as u64;
/// The programs that keep a setting on a screen of their own, none of them one this page was built with.
pub const KEEPERS: &[(&str, &str)] = &[
    (abi::role::EGRESS, "acme/outside"),
    (release_protocol::Op::ROLE, "wasabi/updates"),
    (profile_trait::NAME, "acme/profile"),
];
const SEALPOND: u64 = 3;
pub const READER: u64 = 21;
/// Somebody of sealpond's who goes by the name of one of this network's people.
pub const AFAR: u64 = FOREIGN + 15;
const PEOPLE: [&str; 5] = ["Eddy", "Kevin", "Mina", "Orthory", "Sam"];
const TEN_BLOCKS_IN_AT_3_40_PM: u64 = 56_400_000;

pub type Held = Rc<RefCell<Net>>;

/// The network, where the reader manages the first `voices` of its validators and one person each of
/// the others.
#[derive(Clone)]
pub struct Net {
    pub validators: usize,
    pub residents: usize,
    pub voices: usize,
    pub needed: u64,
    pub protocol: u64,
    pub door: Option<bool>,
    pub cap: Option<u32>,
    pub reading: QueryPolicy,
    pub block_time: Option<(Option<u64>, Option<NextBlockTime>)>,
    pub limits: Option<(Option<Limits>, Option<NextLimits>)>,
    pub preparing: Option<(u64, Option<NextPreparationMemory>)>,
    pub waiting: Vec<Open<Waiting>>,
    pub asked: Vec<Asked>,
    pub passed: Vec<Passed>,
    /// None where the program that keeps the programs keeps none.
    pub unlanded: Option<Vec<Course>>,
    /// A program keeps the network's computers.
    pub halo: bool,
    /// What the reader's app says leads any device here.
    pub lead: Option<Lead>,
    /// Whoever fills the role of a setting this page does not keep itself.
    pub keepers: &'static [(&'static str, &'static str)],
    pub touch: bool,
    pub before_add_device: bool,
    pub without_share: bool,
    /// identity tells the reader whose each key is.
    pub tells_whose: bool,
    pub people: Option<u64>,
    pub profile_readable: bool,
    /// Who agreed ahead to whatever the reader asks of them.
    pub agreed: Vec<u64>,
    pub account: Option<u64>,
    pub route: Option<String>,
}

/// Bytes that read as a hash does, another for each `byte`.
fn hash<const LEN: usize>(byte: u8) -> [u8; LEN] {
    std::array::from_fn(|at| byte.wrapping_mul(71).wrapping_add(at as u8 * 7))
}

pub fn blob(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha256(hash(byte))
}

pub fn build(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha1(hash(byte))
}

pub fn node_key(at: usize) -> Vec<u8> {
    vec![at as u8 + 1; 32]
}

/// A core for every computer, and where it was built from.
pub fn new_core() -> Part {
    let binary = |byte| Binary {
        blob: blob(byte),
        len: 3,
    };
    let source = Source {
        repository: "duck://sealpond-1f0c9e2a/@ducktape-industries/forge/core".into(),
        commit: build(2),
        inputs: Vec::new(),
        executes: RUNNING,
    };
    Part::Core(Open::of(&CoreUpdate {
        previous: 4,
        platforms: vec![Platform {
            name: "linux-x86_64".into(),
            node: binary(33),
            halo: binary(34),
        }],
        source: Later(Some(Open::of(&source))),
    }))
}

impl Default for Net {
    fn default() -> Self {
        Self {
            validators: 5,
            residents: 6,
            voices: 1,
            needed: 4,
            protocol: GROWTH,
            door: Some(false),
            cap: Some(16),
            reading: QueryPolicy::Signed,
            block_time: Some((None, None)),
            limits: Some((None, None)),
            preparing: Some((1 << 30, None)),
            waiting: Vec::new(),
            asked: Vec::new(),
            passed: Vec::new(),
            unlanded: Some(Vec::new()),
            halo: true,
            lead: Some(Lead::Nothing),
            keepers: &[],
            touch: false,
            before_add_device: false,
            without_share: false,
            tells_whose: true,
            people: Some(6),
            profile_readable: true,
            agreed: Vec::new(),
            account: Some(READER),
            route: None,
        }
    }
}

impl Net {
    pub fn alone() -> Self {
        Self {
            validators: 1,
            residents: 2,
            needed: 1,
            ..Self::default()
        }
    }

    fn voices(&self) -> Vec<Vec<u8>> {
        (0..self.voices).map(node_key).collect()
    }

    fn members(&self) -> usize {
        self.validators + self.residents
    }

    fn manager(&self, validator: usize) -> u64 {
        match validator < self.voices {
            true => READER,
            false => validator as u64 + 1,
        }
    }

    fn voters(&self, motion: &Motion) -> Vec<Vec<u8>> {
        let open = self.waiting.iter().filter_map(Open::read);
        let mut open = open.filter(|waiting| waiting.motion.read().as_ref() == Some(motion));
        open.next()
            .map(|waiting| waiting.voters)
            .unwrap_or_default()
    }

    fn keep(&mut self, motion: &Motion, voters: Vec<Vec<u8>>) {
        self.drops(motion);
        if !voters.is_empty() {
            self.waiting.push(waits(motion, voters));
        }
    }

    fn drops(&mut self, motion: &Motion) {
        self.waiting.retain(|waiting| {
            let waiting = waiting.read().expect("a vote the test opened");
            waiting.motion.read().as_ref() != Some(motion)
        });
    }

    fn request(&mut self, motion: &Motion) -> Option<&mut Asked> {
        let mut asked = self.asked.iter_mut();
        asked.find(|asked| asked.motion.read().as_ref() == Some(motion))
    }

    /// Whom valset asks to approve a motion: who manages each validator that has not voted for it.
    fn asks(&mut self, motion: &Motion, note: String) {
        let voters = self.voters(motion);
        let left = (0..self.validators).filter(|at| !voters.contains(&node_key(*at)));
        let mut waits_on: Vec<u64> = left.map(|at| self.manager(at)).collect();
        waits_on.dedup();
        self.asked
            .retain(|asked| asked.motion.read().as_ref() != Some(motion));
        self.asked.push(Asked {
            note,
            ..request(motion, READER, &waits_on)
        });
    }

    /// Every vote that is open, one nobody voted for yet too.
    fn votes(&self) -> Vec<VoteStands> {
        let stands = |motion: &Open<Motion>| VoteStands {
            id: abi::unhex(&vote_view::open::id(motion.bytes())).expect("a vote's id is hex"),
            motion: Some(motion.clone()),
            voters: Vec::new(),
            from: None,
            asked: None,
            passed: None,
        };
        let waiting = self.waiting.iter().filter_map(Open::read);
        let waiting = waiting.map(|waiting| VoteStands {
            voters: waiting.voters,
            from: waiting.from.0,
            ..stands(&waiting.motion)
        });
        let mut votes: Vec<VoteStands> = waiting.collect();
        for asked in &self.asked {
            let vote = stands(&asked.motion);
            let vote = VoteStands {
                asked: Some(Request {
                    by: asked.by,
                    note: asked.note.clone(),
                    waits_on: asked.waits_on.clone(),
                    declined: asked.declined.clone(),
                }),
                ..vote
            };
            match votes.iter_mut().find(|open| open.id == vote.id) {
                Some(open) => open.asked = vote.asked,
                None => votes.push(vote),
            }
        }
        votes
    }

    /// Who votes for each validator, as identity tells the reader.
    fn who_votes(&self) -> Result<Vec<Voter>, Error> {
        if !self.tells_whose {
            return Err(Error::new(abi::reason::UNAUTHORIZED, "not told whose"));
        }
        let voters = (0..self.validators).map(|at| {
            let key = node_key(at);
            let computer = account_of(&key);
            Voter {
                votes: computer.map(|_| self.manager(at)),
                computer,
                key,
            }
        });
        Ok(voters.collect())
    }

    /// The newest rules began just now, and the first ones held before.
    fn settings(&self, at_height: u64) -> Settings {
        let begins = |version, from| Activation { version, from };
        let protocol = match at_height < HEIGHT {
            true => begins(abi::began::FIRST, 0),
            false => begins(self.protocol, HEIGHT),
        };
        let start = Start::Created(Founding {
            genesis: [0; 32],
            epoch_length: EPOCH,
            version: abi::began::FIRST,
        });
        let network = validators_role::mock::Network::of(Vec::new());
        Settings {
            protocol: Some(protocol),
            start: Some(start),
            ..network.settings
        }
    }

    fn takes_back(&mut self, motion: &Motion) {
        let voices = self.voices();
        let mut left = self.voters(motion);
        left.retain(|voter| !voices.contains(voter));
        self.keep(motion, left);
        if let Some(asked) = self.request(motion) {
            asked.waits_on.retain(|person| *person != READER);
            asked.declined.push(READER);
        }
    }

    /// The people of `validators` approve a motion, which passes as the last vote it needs is in.
    fn approves(&mut self, motion: &Motion, validators: &[usize]) {
        let mut voters = self.voters(motion);
        voters.extend(validators.iter().map(|at| node_key(*at)));
        let people: Vec<u64> = validators.iter().map(|at| self.manager(*at)).collect();
        if let Some(asked) = self.request(motion) {
            asked.waits_on.retain(|person| !people.contains(person));
        }
        if (voters.len() as u64) < self.needed {
            return self.keep(motion, voters);
        }
        self.drops(motion);
        let asked_by = self.request(motion).map(|asked| asked.by);
        self.passed.push(Passed {
            asked_by,
            ..passed(motion, Outcome::Applied)
        });
        self.asked
            .retain(|asked| asked.motion.read().as_ref() != Some(motion));
        for motion in vote_view::open::motions(motion) {
            self.passes(motion);
        }
    }

    fn passes(&mut self, motion: Motion) {
        match motion {
            Motion::Door { open } => self.door = Some(open),
            Motion::Queries { policy } => self.reading = policy,
            Motion::Setting(Setting::MemberCap { members }) => self.cap = Some(members),
            Motion::Setting(Setting::BlockTime { millis }) => {
                let next = NextBlockTime {
                    millis,
                    from: EPOCH,
                };
                self.block_time = Some((None, Some(next)));
            }
            Motion::Setting(Setting::Limits(limits)) => {
                let next = NextLimits {
                    limits,
                    from: EPOCH,
                };
                self.limits = Some((None, Some(next)));
            }
            Motion::Setting(Setting::PreparationMemory { bytes }) => {
                let next = NextPreparationMemory { bytes, from: EPOCH };
                self.preparing = Some((1 << 30, Some(next)));
            }
            other => panic!("unexpected motion: {other:?}"),
        }
    }
}

pub fn waits(motion: &Motion, voters: Vec<Vec<u8>>) -> Open<Waiting> {
    Open::of(&Waiting {
        motion: Open::of(motion),
        voters,
        from: Later(None),
    })
}

/// What valset keeps of a request: who asked, and whose answers it waits on.
pub fn request(motion: &Motion, by: u64, waits_on: &[u64]) -> Asked {
    Asked {
        motion: Open::of(motion),
        by,
        note: String::new(),
        waits_on: waits_on.to_vec(),
        declined: Vec::new(),
    }
}

/// What valset keeps of a motion once it passed.
pub fn passed(motion: &Motion, outcome: Outcome) -> Passed {
    Passed {
        motion: Open::of(motion),
        asked_by: None,
        at: TEN_BLOCKS_IN_AT_3_40_PM,
        decision: Decision {
            height: HEIGHT,
            outcome,
        },
        answered: HEIGHT + 2,
        left_out: Vec::new(),
    }
}

pub fn id(motion: &Motion) -> String {
    vote_view::open::id(&abi::encode(motion))
}

/// One op a role's program is sent, as a part of a vote and as a vote of its own.
pub fn part(role: &str, op: Vec<u8>) -> Part {
    Part::Role {
        role: role.into(),
        op,
        with: Vec::new(),
    }
}

fn page<T>(items: Vec<T>) -> PageResponse<T> {
    PageResponse {
        height: HEIGHT,
        items,
        next: None,
    }
}

fn is_older(program: &str) -> Error {
    let why = format!("{program}: Query did not decode");
    Error::new(abi::reason::INVALID_INPUT, why)
}

fn valset_answers(net: &Net, query: &valset::Query) -> Result<valset::Reply, Error> {
    use valset::{Query as Ask, Reply};
    let older = || is_older(valset::PROGRAM);
    Ok(match query {
        Ask::Validators => Reply::Validators((0..net.validators).map(node_key).collect()),
        Ask::Members => {
            let members = (0..net.members()).map(|at| valset::Member {
                key: node_key(at),
                address: None,
                halo: String::new(),
            });
            Reply::Members(members.collect())
        }
        Ask::Voters => Reply::Voters(net.who_votes()?.iter().map(Open::of).collect()),
        Ask::Votes {
            of: WhichVotes::Open,
            ..
        } => Reply::Votes {
            needed: net.needed,
            page: page(net.votes().iter().map(Open::of).collect()),
        },
        Ask::Settings { at_height } => {
            let at_height = at_height.unwrap_or(HEIGHT);
            Reply::Settings(Open::of(&net.settings(at_height)))
        }
        Ask::Passed { vote } => {
            let mut passed = net.passed.iter();
            let passed = passed.find(|passed| id(&passed.motion.read().unwrap()) == abi::hex(vote));
            Reply::Passed(passed.cloned().map(Box::new))
        }
        Ask::QueryPolicy => Reply::QueryPolicy(net.reading),
        Ask::Door => Reply::Door {
            open: net.door.ok_or_else(older)?,
        },
        Ask::MemberCap => Reply::MemberCap {
            members: net.cap.ok_or_else(older)?,
        },
        Ask::BlockTime => {
            let (now, next) = net.block_time.ok_or_else(older)?;
            Reply::BlockTime { now, next }
        }
        Ask::Limits => {
            let (now, next) = net.limits.ok_or_else(older)?;
            Reply::Limits { now, next }
        }
        Ask::PreparationMemory => {
            let (now, next) = net.preparing.ok_or_else(older)?;
            Reply::PreparationMemory { now, next }
        }
        other => panic!("unexpected query: {other:?}"),
    })
}

fn programs_answer(net: &Net, query: &programs_role::Query) -> Result<programs_role::Reply, Error> {
    use programs_role::{Query as Ask, Reply, Which};
    let Ask::Changes {
        of: Which::Unlanded,
        ..
    } = query
    else {
        panic!("unexpected query: {query:?}");
    };
    let left_out = || Error::new(abi::reason::UNSUPPORTED, "no change is kept here");
    let unlanded = net.unlanded.as_ref().ok_or_else(left_out)?;
    Ok(Reply::Changes {
        as_one: true,
        page: PageRows {
            items: unlanded.iter().map(Open::of).collect(),
            next: None,
        },
    })
}

fn known(net: &Net, number: u64) -> Known {
    let named = |name: String, kind| Known::from(Profile { number, name, kind });
    match number {
        1..=5 => named(PEOPLE[number as usize - 1].into(), Kind::User),
        AFAR => {
            let kind = Kind::Foreign {
                link: SEALPOND,
                account: 15,
            };
            Known {
                home: Some("sealpond".into()),
                ..named("Orthory".into(), kind)
            }
        }
        101.. => {
            let node = Kind::Program {
                manager: net.manager(number as usize - 101),
                category: Category::Agent,
                standing: Standing::Active,
                script: None,
            };
            named(format!("node-{}", number - 100), node)
        }
        _ => named("tech".into(), Kind::User),
    }
}

/// The sixth validator's key and any after it are on no account.
fn account_of(key: &[u8]) -> Option<u64> {
    let number = u64::from(key[0]);
    (number <= 5).then_some(100 + number)
}

fn identity_answers(cx: &TestAppContext, held: Held) {
    cx.host().handle::<Query<Identity>>(move |query| {
        use identity_role::{Query as Ask, Reply};
        let net = held.borrow();
        Ok(match query {
            Ask::Find { which, page } => {
                use identity_role::{KnownPage, Sort, Which};
                assert_eq!(page.limit, Some(1));
                let all = match which {
                    Which::Of(Sort::Person) => net.people,
                    Which::Of(Sort::Agent) => Some(2),
                    _ => panic!("only the totals of people and agents are needed"),
                };
                let accounts = PageRows {
                    items: Vec::new(),
                    next: None,
                };
                Reply::Listed(KnownPage { accounts, all })
            }
            Ask::Who { are } => {
                let asks_whose = are.iter().any(|named| matches!(named, Reference::Key(_)));
                if asks_whose & !net.tells_whose {
                    return Err(Error::new(abi::reason::UNAUTHORIZED, "not told whose"));
                }
                let of = |reference: &Reference| match reference {
                    Reference::Key(key) => account_of(key),
                    Reference::Account(number) => Some(*number),
                    other => panic!("unexpected reference: {other:?}"),
                };
                let known = are
                    .iter()
                    .map(|reference| Some(known(&net, of(reference)?)));
                Reply::Known(known.map(|known| known.as_ref().map(Open::of)).collect())
            }
            Ask::ActsAs {
                on: Ground::Entrusted { .. },
                ..
            } => Reply::MayActFor(Vec::new()),
            Ask::ActsAs {
                among,
                on: Ground::Agreed(READER),
            } => {
                let agreed = among.into_iter();
                Reply::MayActFor(agreed.filter(|who| net.agreed.contains(who)).collect())
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn about_answers(cx: &TestAppContext, held: Held) {
    cx.host()
        .handle::<Query<profile_trait::Asked>>(move |query| match query {
            profile_trait::Query::Entries { names } => {
                assert_eq!(names, [profile_trait::LOGO, "bio"]);
                if !held.borrow().profile_readable {
                    return Err(Error::new(abi::reason::UNAUTHORIZED, "not told"));
                }
                let text = profile_trait::Value::Text("A club for cooks".to_owned());
                Ok(profile_trait::Reply::Entries(vec![None, Some(text)]))
            }
            other => panic!("unexpected query: {other:?}"),
        });
}

pub fn takes_submits(cx: &TestAppContext, held: &Held) {
    let net = held.clone();
    cx.host().handle::<Submit<Valset>>(move |op| {
        let mut net = net.borrow_mut();
        match op {
            valset::Op::Propose { motion, note, .. } => net.asks(&motion, note),
            valset::Op::Unvote(motion) => net.takes_back(&motion),
            op => panic!("the page asks for votes and casts none: {op:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
}

pub fn open(net: Net) -> TestAppContext {
    on_chain(net).0
}

pub const REQUEST: u64 = 41;

fn approvals_answers(cx: &TestAppContext, held: Held) {
    cx.host()
        .handle::<Query<approvals_trait::Asked>>(move |query| {
            let approvals_trait::Query::Open { program, key } = query;
            assert_eq!(program, valset::PROGRAM);
            let (vote, who) = key.split_once('/').expect("a motion and whom it asks");
            let who: u64 = who.parse().expect("an account");
            let waits = |asked: &Asked| {
                vote_view::open::id(asked.motion.bytes()) == vote && asked.waits_on.contains(&who)
            };
            let is_asked = held.borrow().asked.iter().any(waits);
            let number = || abi::decode(&abi::encode(&REQUEST)).unwrap();
            Ok(approvals_trait::Reply::Open(is_asked.then(number)))
        });
}

pub fn valset_reads(cx: &TestAppContext, held: Held) {
    cx.host()
        .handle::<Query<Valset>>(move |query| valset_answers(&held.borrow(), &query));
}

fn fills_the_roles(cx: &TestAppContext, net: &Net) {
    let host = cx.host();
    host.fills(abi::role::VALIDATORS, Some(valset::PROGRAM));
    host.fills(abi::role::IDENTITY, Some("identity"));
    host.fills(abi::role::HALO, net.halo.then_some(halo::PROGRAM));
    host.fills(approvals_trait::NAME, Some("acme/approvals"));
    host.fills(software_trait::NAME, Some("acme/software"));
    for (role, _) in KEEPERS {
        let keeper = net.keepers.iter().find(|(kept, _)| kept == role);
        host.fills(role, keeper.map(|(_, program)| *program));
    }
}

pub fn on_chain(net: Net) -> (TestAppContext, Held) {
    let mut cx = TestAppContext::new();
    let (touch, account, route) = (net.touch, net.account, net.route.clone());
    if net.before_add_device {
        cx.host().handle::<view::methods::HostMethods>(|()| {
            Ok(view::methods::Hosted {
                level: view::methods::Place::ADD_DEVICE_SINCE_LEVEL - 1,
                kinds: view::methods::ALL
                    .iter()
                    .filter(|kind| **kind != ShareText::KIND)
                    .map(|kind| (*kind).to_owned())
                    .collect(),
            })
        });
    } else if net.without_share {
        cx.host().is_older_than::<ShareText>();
    }
    let lead = net.lead.clone();
    let held = Rc::new(RefCell::new(net));
    valset_reads(&cx, held.clone());
    let net = held.clone();
    cx.host()
        .handle::<Query<programs_role::Contract>>(move |query| {
            programs_answer(&net.borrow(), &query)
        });
    fills_the_roles(&cx, &held.borrow());
    approvals_answers(&cx, held.clone());
    identity_answers(&cx, held.clone());
    about_answers(&cx, held.clone());
    let pages = cx.host().stream::<WatchHostPages>();
    cx.host().handle::<HostShow>(|_| Ok(()));
    takes_submits(&cx, &held);
    cx.host()
        .handle::<ProgramDescribe>(|(program, op)| match program.as_str() {
            abi::role::PROGRAMS => Ok(Some(Description {
                title: "Files is looked at".into(),
                fields: Vec::new(),
            })),
            halo::PROGRAM => Ok(Some(halo::describe(&abi::decode(&op).unwrap()))),
            keeper if KEEPERS.iter().any(|(_, program)| *program == keeper) => {
                Ok(Some(Description {
                    title: format!("{keeper} is told something"),
                    fields: Vec::new(),
                }))
            }
            _ => Ok(None),
        });
    let session = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<HostRoute>();
    stands_unheard_at(&cx, HEIGHT - 1);
    cx.open::<Operations>();
    cx.run_until_parked();
    stands_unheard_at(&cx, HEIGHT);
    let networks = HostPage {
        key: "networks".into(),
        name: "Networks".into(),
        ..HostPage::default()
    };
    pages.send(HostPages {
        pages: vec![networks],
    });
    if let Some(route) = route {
        routes.send(route);
    }
    session.send(Session {
        lead,
        ..signs_with("ab", account)
    });
    cx.simulate_touch(touch);
    cx.run_until_parked();
    (cx, held)
}

/// The page a reader finds the settings on.
pub fn settings(net: Net) -> TestAppContext {
    settings_on_chain(net).0
}

pub fn settings_on_chain(net: Net) -> (TestAppContext, Held) {
    on_chain(Net {
        route: Some("settings".into()),
        ..net
    })
}

/// The people of `validators` approve `motion` in Approvals, and a block carries their votes.
pub fn approve(cx: &mut TestAppContext, held: &Held, motion: &Motion, validators: &[usize]) {
    held.borrow_mut().approves(motion, validators);
    cx.host().landed();
    cx.run_until_parked();
}

fn signs_with(signer: &str, account: Option<u64>) -> Session {
    Session {
        connected: true,
        chain_id: "wasabi#725bcad1".into(),
        signer: signer.into(),
        account,
        ..Session::default()
    }
}

fn on_pace(height: u64) -> u64 {
    TEN_BLOCKS_IN_AT_3_40_PM + height * 1_000 - HEIGHT * 1_000
}

pub fn stands_unheard_at(cx: &TestAppContext, height: u64) {
    let status = NodeStatus {
        height,
        block_time_ms: 1000,
        epoch_length: EPOCH,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, on_pace(height));
}

pub fn reads_again_under_another_key(cx: &mut TestAppContext) {
    let session = cx.host().stream::<HostSession>();
    session.send(signs_with("cd", Some(READER)));
    cx.run_until_parked();
}

/// Block `height` comes, `late` by so many milliseconds.
pub fn comes(cx: &mut TestAppContext, height: u64, late: u64) {
    cx.host().stream::<ChainHeads>().send(Head {
        height,
        time: on_pace(height) + late,
        ..Head::default()
    });
    cx.run_until_parked();
}

pub fn press(cx: &mut TestAppContext, id: &str) {
    cx.simulate_click(id);
    cx.run_until_parked();
}

pub fn copied(cx: &mut TestAppContext, id: &str) -> String {
    cx.host().handle::<ClipboardWrite>(|_| Ok(()));
    press(cx, id);
    let written = cx.host().requests::<ClipboardWrite>();
    written.last().expect("something was copied").clone()
}

pub fn visited(cx: &TestAppContext) -> String {
    let visits = cx.host().requests::<LinkVisit>();
    visits.last().expect("a link was opened").link.clone()
}

pub fn enter(cx: &mut TestAppContext, id: &str, text: &str) {
    cx.simulate_input(id, text);
    cx.run_until_parked();
}

pub fn reads(cx: &TestAppContext, lines: &[&str]) {
    for line in lines {
        assert!(cx.has_text(line), "{line}: {:?}", cx.texts());
    }
}

pub fn is_busy(cx: &TestAppContext, id: &str) -> bool {
    cx.interactivity(id).aria.busy
}

/// What the page says under `head`, line by line.
pub fn under(cx: &TestAppContext, head: &str) -> Vec<String> {
    let texts = cx.texts().into_iter();
    texts.skip_while(|text| text != head).skip(1).collect()
}

pub fn has_none(cx: &TestAppContext, ids: &[&str]) {
    for id in ids {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
}

/// What a press that starts a vote sends.
pub fn ask(motion: Motion) -> valset::Op {
    valset::Op::Propose {
        motion,
        note: String::new(),
        from: None,
    }
}

pub fn sent(cx: &TestAppContext) -> Vec<valset::Op> {
    cx.host().requests::<Submit<Valset>>()
}
