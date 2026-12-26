//! A network the page reads and votes in: what each program answers, and what a vote of the reader's
//! makes of it once enough validators agree.
use std::cell::RefCell;
use std::rc::Rc;

use ::program::requires;
use abi::open::Open;
use abi::role::halo::Capability as Grant;
use abi::version::Version;
use crosspond::Crosspond;
use egress_contract as egress;
use halo_contract as halo;
use identity::Identity;
use ownership::Ownership;
use profile::Profile;
use programs::{PageResponse, Pending, Programs};
use valset::protocol::{
    Activation, Adoption, Binary, Core, Founding, Platform, Source, Start, Turns, Upgrade,
};
use valset::{
    Asked, Decision, Later, Limits, Motion, NextBlockTime, NextLimits, NextPreparationMemory,
    QueryPolicy, Runs, Setting, Valset, Voted, Waiting,
};
use view::methods::catalog::{CoreBinary, CoreOffer, CorePlatform};
use view::methods::{
    BlobBody, BlobSection, ChainCore, ChainCoreSource, ChainTx, ClipboardWrite, Description,
    HostRoute, HostSession, LinkVisit, NamedQuery, NamedSubmit, NodeStatus, OpPut, ProgramDescribe,
    PutBlobs, Putting, Sectioned, Session, Submit, refusal,
};
use view::prelude::*;
use view::testing::TestAppContext;

use crate::NetworkSettings;

pub const HEIGHT: u64 = 10;
pub const EPOCH: u64 = 64;
pub const RUNNING: u64 = Version::Running as u64;
pub const GROWTH: u64 = Version::Growth as u64;
pub const PREPARED: u64 = Version::Prepared as u64;
pub const DECISIONS: u64 = 4;
pub const OLD_CORE: u8 = 31;
pub const NEW_CORE: u8 = 33;
pub const RELEASE: u64 = 55;
const RELEASER: &str = "wasabi/updates";
pub const SEALPOND: u64 = 3;
pub const SEALGARDEN: u64 = 4;
pub const READER: u64 = 21;
const PEOPLE: [&str; 5] = ["Eddy", "Kevin", "Mina", "Orthory", "Sam"];
const TEN_BLOCKS_IN_AT_3_40_PM: u64 = 56_400_000;

pub type Held = Rc<RefCell<Net>>;

/// The network, where the reader holds the first `voices` of its validators' votes.
#[derive(Clone)]
pub struct Net {
    pub validators: usize,
    pub residents: usize,
    pub voices: usize,
    pub needed: u64,
    pub protocol: u64,
    pub adopted: Vec<Upgrade>,
    pub door: Option<bool>,
    pub cap: Option<u32>,
    pub reading: QueryPolicy,
    pub block_time: Option<(Option<u64>, Option<NextBlockTime>)>,
    pub limits: Option<(Option<Limits>, Option<NextLimits>)>,
    pub preparing: Option<(u64, Option<NextPreparationMemory>)>,
    pub waiting: Vec<Open<Waiting>>,
    pub asked: Vec<Asked>,
    /// Whether the network's valset can ask people to vote.
    pub can_ask: bool,
    /// Whether the network's valset can read a vote that names a block.
    pub reads_a_block_in_a_vote: bool,
    pub scheduled: Vec<Pending>,
    pub core: Software,
    pub releases: Option<Releases>,
    pub web: Option<Web>,
    pub has_a_logo: bool,
    pub touch: bool,
    pub route: Option<String>,
}

/// What the connected node offers, what the validators voted and what each node says it runs.
#[derive(Clone)]
pub struct Software {
    pub offers: Option<CoreOffer>,
    /// Why the node could not say what it offers, though it knows the question.
    pub unread: Option<&'static str>,
    pub voted: Option<Core>,
    pub nodes: Vec<Option<Runs>>,
    /// Whether the network's valset knows what a node runs.
    pub heard: bool,
    pub turns: Option<Turns>,
}

/// What the program in release's role, which goes by a name of its own here, answers.
#[derive(Clone, Default)]
pub struct Releases {
    pub follows: Vec<release::Follow>,
    pub linked: Option<Vec<u64>>,
    pub may_update: Option<bool>,
    pub has_asked: bool,
    pub arrivals: Vec<release::Arrival>,
    pub ring: u64,
    pub is_held: bool,
}

#[derive(Clone)]
pub struct Web {
    pub served: bool,
    pub servers: Option<egress::Servers>,
    pub offered: bool,
    pub states: &'static [Grant],
}

impl Web {
    pub fn on() -> Self {
        Self {
            served: true,
            servers: Some(egress::Servers::Anyone),
            offered: true,
            states: &[Grant::Http],
        }
    }

    pub fn off() -> Self {
        Self {
            served: false,
            servers: Some(egress::Servers::Nobody),
            ..Self::on()
        }
    }
}

pub fn blob(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha256([byte; 32])
}

pub fn code(byte: u8) -> String {
    schedule_view::code_id(&blob(byte))
}

pub fn build(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha1([byte; 20])
}

pub fn node_key(at: usize) -> Vec<u8> {
    vec![at as u8 + 1; 32]
}

pub fn platforms(node: u8) -> Vec<Platform> {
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

pub fn named(node: u8) -> Vec<CorePlatform> {
    let binary = |byte| CoreBinary {
        blob: code(byte),
        len: 3,
    };
    vec![CorePlatform {
        name: "linux-x86_64".into(),
        node: binary(node),
        halo: binary(node + 1),
    }]
}

pub fn core(node: u8) -> Core {
    Core {
        version: RUNNING,
        platforms: platforms(node),
    }
}

pub fn runs(core: Option<u8>, commit: u8) -> Option<Runs> {
    Some(Runs {
        commit: Some(build(commit)),
        core: core.map(blob),
        protocol: RUNNING,
        leaves: Later(None),
        went_back: Later(None),
    })
}

pub fn source() -> Source {
    Source {
        repository: "duck://a-network/forge/core".into(),
        commit: build(2),
        inputs: Vec::new(),
        executes: RUNNING,
    }
}

impl Default for Software {
    fn default() -> Self {
        Self {
            offers: Some(CoreOffer {
                node: node_key(0),
                executes: RUNNING,
                commit: Some(schedule_view::code_id(&build(2))),
                platforms: named(NEW_CORE),
            }),
            unread: None,
            voted: Some(core(OLD_CORE)),
            nodes: vec![runs(Some(OLD_CORE), 1); 5],
            heard: true,
            turns: None,
        }
    }
}

impl Default for Net {
    fn default() -> Self {
        Self {
            validators: 5,
            residents: 6,
            voices: 1,
            needed: 4,
            protocol: GROWTH,
            adopted: Vec::new(),
            door: Some(false),
            cap: Some(16),
            reading: QueryPolicy::Signed,
            block_time: Some((None, None)),
            limits: Some((None, None)),
            preparing: Some((1 << 30, None)),
            waiting: Vec::new(),
            asked: Vec::new(),
            can_ask: true,
            reads_a_block_in_a_vote: true,
            scheduled: Vec::new(),
            core: Software {
                nodes: vec![runs(Some(NEW_CORE), 2); 5],
                voted: Some(core(NEW_CORE)),
                ..Software::default()
            },
            releases: None,
            web: None,
            has_a_logo: false,
            touch: false,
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

    /// Whom valset asks to approve a motion: who manages each validator that has not voted for it.
    pub fn asks(&mut self, motion: &Motion, note: String) {
        let voted: Vec<Vec<u8>> = (self.waiting.iter())
            .filter_map(Open::read)
            .filter(|waiting| waiting.motion.read().as_ref() == Some(motion))
            .flat_map(|waiting| waiting.voters)
            .collect();
        let left = (0..self.validators).filter(|at| !voted.contains(&node_key(*at)));
        let mut waits_on: Vec<u64> = left
            .map(|at| match at < self.voices {
                true => READER,
                false => at as u64 + 1,
            })
            .collect();
        waits_on.dedup();
        self.asked.push(Asked {
            motion: Open::of(motion),
            by: READER,
            note,
            waits_on,
            declined: Vec::new(),
        });
    }

    fn has_open(&self, motion: &Motion) -> bool {
        let mut open = self.waiting.iter().filter_map(Open::read);
        open.any(|waiting| waiting.motion.read().as_ref() == Some(motion))
    }

    fn votes(&mut self, motion: Motion) -> Voted {
        let voices = self.voices();
        let mut voters = Vec::new();
        self.waiting.retain(|waiting| {
            let waiting = waiting.read().expect("a vote the test opened");
            let is_it = waiting.motion.read().as_ref() == Some(&motion);
            if is_it {
                voters = waiting.voters;
            }
            !is_it
        });
        voters.extend(voices);
        voters.sort();
        voters.dedup();
        let votes = voters.len() as u64;
        if votes >= self.needed {
            self.passes(motion);
            return Voted::Enacted;
        }
        self.waiting.push(waits(&motion, voters));
        Voted::Counted {
            votes,
            needed: self.needed,
        }
    }

    fn takes_back(&mut self, motion: &Motion) {
        let voices = self.voices();
        let left = self.waiting.drain(..).filter_map(|open| {
            let mut waiting = open.read()?;
            if waiting.motion.read().as_ref() == Some(motion) {
                waiting.voters.retain(|voter| !voices.contains(voter));
            }
            (!waiting.voters.is_empty()).then(|| Open::of(&waiting))
        });
        self.waiting = left.collect();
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
            Motion::CoreUpdate(update) => {
                let platforms = update.read().expect("a core update").platforms;
                self.core.voted = Some(Core {
                    version: RUNNING,
                    platforms,
                });
            }
            Motion::Upgrade(upgrade) | Motion::UpgradeVouched(upgrade) => {
                self.adopted.push(upgrade);
            }
            Motion::Role { role, op } => self.role_takes(&role, &op),
            Motion::Promote { .. } | Motion::Demote { .. } | Motion::Remove { .. } => {}
            other => panic!("unexpected motion: {other:?}"),
        }
    }

    fn role_takes(&mut self, role: &str, op: &[u8]) {
        match role {
            release::ROLE => self.release().takes(abi::decode(op).expect("a release op")),
            abi::role::PROGRAMS => match abi::decode(op).expect("a programs op") {
                programs::Op::LetUpdate { may, .. } => {
                    let release = self.release();
                    assert!(release.has_asked, "programs refuses the vote then");
                    release.may_update = Some(may);
                }
                programs::Op::Cancel { program, .. } => {
                    let changes = &mut self.scheduled;
                    changes.retain(|change| change.change.program() != program);
                }
                other => panic!("unexpected op: {other:?}"),
            },
            abi::role::EGRESS => {
                let egress::Op::Servers { servers, .. } = abi::decode(op).expect("an egress op")
                else {
                    panic!("not the web's switch");
                };
                let web = self.web.as_mut().expect("a network that runs egress");
                web.served = servers != egress::Servers::Nobody;
                web.servers = Some(servers);
            }
            abi::role::HALO => {
                self.web
                    .as_mut()
                    .expect("a network that runs egress")
                    .offered = true
            }
            _ => {}
        }
    }

    fn release(&mut self) -> &mut Releases {
        let releases = self.releases.as_mut();
        releases.expect("a network that runs release")
    }
}

impl Releases {
    pub fn follows_sealpond() -> Self {
        Self {
            follows: vec![follow(SEALPOND, false)],
            linked: Some(vec![SEALPOND]),
            may_update: Some(false),
            ring: 21,
            ..Self::default()
        }
    }

    fn takes(&mut self, op: release::Op) {
        match op {
            release::Op::Follow { link, .. } => self.follows.push(follow(link, false)),
            release::Op::Unfollow { link, .. } => {
                self.follows.retain(|follow| follow.link != link);
            }
            release::Op::Settings {
                link, auto, ring, ..
            } => {
                let mut follows = self.follows.iter_mut();
                let followed = follows.find(|follow| follow.link == link);
                let followed = followed.expect("a followed network");
                (followed.auto, followed.ring) = (auto, ring);
            }
            release::Op::Go { arrival } => {
                let mut arrivals = self.arrivals.iter_mut();
                let arrived = arrivals.find(|arrived| arrived.n == arrival);
                arrived.expect("an arrival").state = release::State::Requesting;
            }
            other => panic!("unexpected op: {other:?}"),
        }
        let is_automatic = self.follows.iter().any(|follow| follow.auto);
        self.has_asked = is_automatic;
        self.may_update = self.may_update.map(|may| may && is_automatic);
    }
}

pub fn follow(link: u64, auto: bool) -> release::Follow {
    release::Follow {
        link,
        channel: release::STABLE.into(),
        auto,
        ring: Some(21),
        state: release::Following::Following,
    }
}

pub fn waits(motion: &Motion, voters: Vec<Vec<u8>>) -> Open<Waiting> {
    Open::of(&Waiting {
        motion: Open::of(motion),
        voters,
    })
}

pub fn id(motion: &Motion) -> String {
    crate::votes::id(&abi::encode(motion))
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
    let hears = |reply: Reply| net.core.heard.then_some(reply).ok_or_else(older);
    let nodes = net.core.nodes.iter().enumerate();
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
        Ask::Voices { .. } => Reply::Voices(net.voices()),
        Ask::Waiting { .. } => Reply::Waiting {
            needed: net.needed,
            page: page(net.waiting.clone()),
        },
        Ask::Asked { .. } if !net.can_ask => return Err(older()),
        Ask::Asked { .. } => Reply::Asked(page(net.asked.iter().map(Open::of).collect())),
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
        Ask::ProtocolStart => Reply::ProtocolStart(Some(Start::Created(Founding {
            genesis: [0; 32],
            epoch_length: EPOCH,
            version: net.protocol,
        }))),
        Ask::Upgrades { .. } => {
            let adopted = net.adopted.iter().cloned();
            let adopted = adopted.map(|upgrade| Adoption {
                at: HEIGHT,
                upgrade,
            });
            Reply::Upgrades(page(adopted.collect()))
        }
        Ask::Running { .. } => {
            let told = nodes.filter_map(|(at, runs)| {
                Some(valset::Running {
                    key: node_key(at),
                    runs: runs.as_ref().map(Open::of)?,
                })
            });
            hears(Reply::Running(page(told.collect())))?
        }
        Ask::Decisions => hears(Reply::Decisions(DECISIONS))?,
        Ask::Turns => hears(Reply::Turns(net.core.turns.as_ref().map(Open::of)))?,
        Ask::Core { .. } => hears(Reply::Core(net.core.voted.clone()))?,
        Ask::Decision { .. } => Reply::Decision(Some(Decision {
            height: 0,
            outcome: valset::Outcome::Applied,
        })),
        other => panic!("unexpected query: {other:?}"),
    })
}

fn programs_answer(net: &mut Net, query: programs::Query) -> Result<programs::Reply, Error> {
    use programs::{Query as Ask, Reply};
    Ok(match query {
        Ask::Program(name) => {
            let runs = match name.as_str() {
                RELEASER => net.releases.is_some(),
                egress::PROGRAM => net.web.is_some(),
                profile::PROGRAM => net.has_a_logo,
                _ => false,
            };
            let entry = runs.then(|| programs::Entry {
                program: name,
                code: blob(1),
                params: Vec::new(),
            });
            Reply::Program {
                height: HEIGHT,
                entry,
            }
        }
        Ask::Scheduled { .. } => Reply::Scheduled(page(net.scheduled.clone())),
        Ask::Roles => {
            let programs = (abi::role::PROGRAMS, programs::PROGRAM);
            let releases = net.releases.is_some();
            let releases = releases.then_some((release::ROLE, RELEASER));
            Reply::Roles([programs].into_iter().chain(releases).collect())
        }
        Ask::Owner(name) => {
            let is_held = name == RELEASER && net.release().is_held;
            let holder = match is_held {
                true => programs::Holder::Account(21),
                false => programs::Holder::Vote,
            };
            Reply::Owner {
                height: HEIGHT,
                holder: Some(holder),
            }
        }
        Ask::MayUpdate { .. } => {
            let release = net.release();
            let older = || is_older(programs::PROGRAM);
            let may = release.may_update.ok_or_else(older)?;
            Reply::MayUpdate(release.has_asked.then_some(may))
        }
        other => panic!("unexpected query: {other:?}"),
    })
}

fn person(number: u64) -> identity::Profile {
    let at = number as usize;
    match number {
        1..=5 => identity::Profile {
            number,
            name: PEOPLE[at - 1].into(),
            kind: identity::Kind::User,
        },
        101.. => identity::Profile {
            number,
            name: format!("node-{}", at - 100),
            kind: identity::Kind::Program {
                manager: number - 100,
                category: identity::Category::Agent,
                standing: identity::Standing::Active,
                script: None,
            },
        },
        _ => identity::Profile {
            number,
            name: "tech".into(),
            kind: identity::Kind::User,
        },
    }
}

fn identity_answers(cx: &TestAppContext) {
    cx.host().handle::<Query<Identity>>(|query| {
        use identity::{Query as Ask, Reply};
        Ok(match query {
            Ask::OfKey { key } => {
                let number = u64::from(key[0]);
                Reply::Number(Some(100 + number).filter(|_| number <= 5))
            }
            Ask::OfProgram { program } => Reply::Number((program == RELEASER).then_some(RELEASE)),
            Ask::Profile { number } => Reply::Profile(Some(person(number))),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn release_answers(cx: &TestAppContext, held: Held) {
    cx.host().handle::<Query<Crosspond>>(|query| {
        let crosspond::Query::Link { link } = query else {
            panic!("unexpected query: {query:?}");
        };
        let name = match link {
            SEALPOND => "sealpond",
            _ => "sealgarden",
        };
        Ok(crosspond::Reply::Link(Some(crosspond::Link {
            network: [2; 32],
            peer: Some(link),
            name: name.into(),
            epoch_length: EPOCH,
            trusted: 0,
            header: None,
            next_in: 1,
            next_out: 1,
            refused: None,
            closed: false,
            validators: Vec::new(),
        })))
    });
    cx.host().handle::<NamedQuery>(move |asked| {
        use release::{Query as Ask, Reply};
        assert_eq!(asked.target, RELEASER);
        let mut net = held.borrow_mut();
        let release = net.release();
        let query = abi::decode(&asked.body).expect("a release query");
        let answer = match query {
            Ask::Latest { asker, .. } => {
                let ring = release.ring;
                let newest = release.arrivals.iter().map(|arrived| release::Newest {
                    arrival: arrived.clone(),
                    waits_for_go: matches!(arrived.state, release::State::Announced),
                    gives_go: asker == Some(ring),
                });
                Reply::Latest(page(newest.collect()))
            }
            Ask::Follows { .. } => Reply::Follows(page(release.follows.clone())),
            Ask::Followable { .. } => {
                let older = || is_older(release::PROGRAM);
                Reply::Followable(page(release.linked.clone().ok_or_else(older)?))
            }
            other => panic!("unexpected query: {other:?}"),
        };
        Ok(abi::encode(&answer))
    });
}

fn halo_answers(cx: &TestAppContext, held: Held) {
    let net = held.clone();
    cx.host().handle::<BlobSection>(move |_| {
        let net = net.borrow();
        let states = net.web.as_ref().map_or(&[][..], |web| web.states);
        let stated = requires::Stated {
            halo: Some(requires::StatedHalo {
                grants: vec![Grant::Submit],
                targets: Vec::new(),
                optional: states.to_vec(),
            }),
            ..requires::Stated::default()
        };
        let section = (!states.is_empty()).then(|| requires::write(&stated));
        Ok(Some(Sectioned { section }))
    });
    cx.host().handle::<Query<halo::Contract>>(move |query| {
        Ok(match query {
            halo::Query::Grants { .. } => halo::Reply::Grants(Some(halo::Grants {
                grants: vec![Grant::Submit],
                targets: Vec::new(),
            })),
            halo::Query::Optional { .. } => {
                let net = held.borrow();
                let offered = net.web.as_ref().is_some_and(|web| web.offered);
                let offered = offered.then_some(Grant::Http);
                halo::Reply::Optional(offered.into_iter().collect())
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn logo_answers(cx: &TestAppContext) {
    cx.host().handle::<Query<Profile>>(|query| {
        use profile::{Query as Ask, Reply};
        let logo = || logo_view::LOGO.to_owned();
        Ok(match query {
            Ask::Kinds => {
                let media = "image/".into();
                Reply::Kinds(vec![(logo(), profile::Kind::Blob { media })])
            }
            Ask::Owners => Reply::Owners(Some(3)),
            Ask::Entries { .. } => Reply::Entries(vec![(logo(), None)]),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<Query<Ownership>>(|_| Ok(ownership::Reply::InGroup(true)));
}

pub fn core_offers(cx: &TestAppContext, offers: Option<CoreOffer>) {
    match offers {
        Some(offers) => cx.host().handle::<ChainCore>(move |()| Ok(offers.clone())),
        None => cx
            .host()
            .refuse::<ChainCore>(refusal::UNKNOWN_REQUEST, "no such method"),
    }
    cx.host()
        .handle::<ChainCoreSource>(|()| Ok(Some(abi::encode(&source()))));
    cx.host().ends::<OpPut>(holds);
}

pub fn holds(put: PutBlobs) -> Result<Putting, Error> {
    Ok(Putting::Held(vec![[7; 32]; put.blobs.len()]))
}

fn takes_submits(cx: &TestAppContext, held: &Held) {
    let last = Rc::new(RefCell::new(Vec::new()));
    let (net, output) = (held.clone(), last.clone());
    cx.host().handle::<Submit<Valset>>(move |op| {
        let voted = match op {
            valset::Op::Vote(motion) => abi::encode(&net.borrow_mut().votes(motion)),
            valset::Op::VoteSince { motion, since } => {
                assert_eq!(since, HEIGHT, "the block the page read the list at");
                let mut net = net.borrow_mut();
                abi::encode(&match net.has_open(&motion) {
                    true => net.votes(motion),
                    false => Voted::Enacted,
                })
            }
            valset::Op::Ask { motion, note } => {
                net.borrow_mut().asks(&motion, note);
                Vec::new()
            }
            valset::Op::Unvote(motion) => {
                net.borrow_mut().takes_back(&motion);
                Vec::new()
            }
            op => panic!("unexpected op: {op:?}"),
        };
        *output.borrow_mut() = voted.clone();
        Ok(view::testing::applied(voted))
    });
    cx.host().handle::<ChainTx>(move |_| {
        let receipt = Receipt {
            program: valset::PROGRAM.into(),
            outcome: Outcome::Applied {
                output: last.borrow().clone(),
            },
            events: Vec::new(),
            nested: Vec::new(),
        };
        Ok(Some(Located {
            tx: Tx {
                target: valset::PROGRAM.into(),
                receipt: Some(receipt),
                ..Tx::default()
            },
            ..Located::default()
        }))
    });
    let net = held.clone();
    cx.host().handle::<NamedSubmit>(move |told| {
        assert_eq!(told.target, RELEASER);
        let op = abi::decode(&told.body).expect("a release op");
        net.borrow_mut().release().takes(op);
        Ok(view::testing::applied(Vec::new()))
    });
}

pub fn open(net: Net) -> TestAppContext {
    on_chain(net).0
}

pub fn on_chain(net: Net) -> (TestAppContext, Held) {
    let mut cx = TestAppContext::new();
    let (touch, route) = (net.touch, net.route.clone());
    let reads_a_block = net.reads_a_block_in_a_vote;
    core_offers(&cx, net.core.offers.clone());
    if let Some(why) = net.core.unread {
        cx.host().refuse::<ChainCore>("unavailable", why);
    }
    let held = Rc::new(RefCell::new(net));
    let net = held.clone();
    cx.host()
        .handle::<Query<Valset>>(move |query| valset_answers(&net.borrow(), &query));
    let net = held.clone();
    cx.host()
        .handle::<Query<Programs>>(move |query| programs_answer(&mut net.borrow_mut(), query));
    let net = held.clone();
    cx.host().handle::<Query<egress::Contract>>(move |query| {
        let net = net.borrow();
        let web = net.web.as_ref().expect("a network that runs egress");
        Ok(match query {
            egress::Query::ServingPage { page: asked, .. } => {
                let (keys, next) = match (web.served, asked.after.as_deref()) {
                    (false, _) => (Vec::new(), None),
                    (true, None) => (Vec::new(), Some(vec![1])),
                    (true, Some([1])) => (vec![node_key(0)], Some(vec![2])),
                    (true, Some(after)) => panic!("a node was named before {after:?}"),
                };
                egress::Reply::ServingPage(PageResponse { next, ..page(keys) })
            }
            egress::Query::Servers { .. } => egress::Reply::Servers(web.servers.clone()),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    halo_answers(&cx, held.clone());
    identity_answers(&cx);
    release_answers(&cx, held.clone());
    logo_answers(&cx);
    takes_submits(&cx, &held);
    cx.host().handle::<ProgramDescribe>(move |(program, op)| {
        if program == valset::PROGRAM {
            let vote = || valset::describe(&abi::decode(&op).unwrap());
            return Ok(reads_a_block.then(vote));
        }
        if program == halo::PROGRAM {
            return Ok(Some(Description::default()));
        }
        Ok((program == programs::PROGRAM).then(|| Description {
            title: "Files stays as it is".into(),
            fields: Vec::new(),
        }))
    });
    let status = NodeStatus {
        height: HEIGHT,
        block_time_ms: 1000,
        epoch_length: EPOCH,
        ..NodeStatus::default()
    };
    cx.host().at_tip(status, TEN_BLOCKS_IN_AT_3_40_PM);
    let session = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<HostRoute>();
    cx.open::<NetworkSettings>();
    if let Some(route) = route {
        routes.send(route);
    }
    session.send(Session {
        connected: true,
        chain_id: "wasabi#725bcad1".into(),
        signer: "ab".into(),
        account: Some(READER),
        ..Session::default()
    });
    cx.simulate_touch(touch);
    cx.run_until_parked();
    (cx, held)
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

pub fn has_none(cx: &TestAppContext, ids: &[&str]) {
    for id in ids {
        assert!(cx.find(id).is_none(), "{id}: {:?}", cx.texts());
    }
}

/// A vote for a motion the page lists as waiting.
pub fn joined(motion: Motion) -> valset::Op {
    valset::Op::VoteSince {
        motion,
        since: HEIGHT,
    }
}

pub fn sent(cx: &TestAppContext) -> Vec<valset::Op> {
    cx.host().requests::<Submit<Valset>>()
}

pub fn told_release(cx: &TestAppContext) -> Vec<release::Op> {
    let told = cx.host().requests::<NamedSubmit>().into_iter();
    let told = told.filter(|told| told.target == RELEASER);
    let ops = told.map(|told| abi::decode(&told.body).expect("a release op"));
    ops.collect()
}

pub fn put(cx: &TestAppContext) -> Vec<String> {
    let blobs = cx.host().requests::<OpPut>().into_iter();
    let blobs = blobs.flat_map(|put| put.blobs);
    let named = blobs.map(|blob| match blob.body {
        BlobBody::Offered { blob, .. } => blob,
        body => panic!("the node offers what is put: {body:?}"),
    });
    named.collect()
}

pub fn activation(version: u64, from: u64) -> Activation {
    Activation { version, from }
}
