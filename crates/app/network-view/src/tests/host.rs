//! A network the page reads and starts votes in: what each program answers, whom valset asks to approve
//! a motion, and what comes of it once enough of them did.
use std::cell::RefCell;
use std::rc::Rc;

use ::program::requires;
use abi::open::Open;
use abi::role::halo::Capability as Grant;
use abi::version::Version;
use crosspond::Crosspond;
use egress_contract as egress;
use identity::Identity;
use ownership::Ownership;
use programs::{PageResponse, Programs};
use valset::protocol::{Activation, Adoption, Binary, Founding, Platform, Source, Start, Upgrade};
use valset::{
    Asked, CoreUpdate, Decision, Later, Limits, Motion, NextBlockTime, NextLimits,
    NextPreparationMemory, Outcome, Part, Passed, QueryPolicy, Setting, Valset, Waiting,
};
use view::methods::{
    BlobSection, ChainHeads, ClipboardWrite, Description, Head, HostRoute, HostSession, LinkVisit,
    NamedQuery, NamedSubmit, NodeStatus, ProgramDescribe, Sectioned, Session, Submit,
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
pub const RELEASE: u64 = 55;
const RELEASER: &str = "wasabi/updates";
pub const SEALPOND: u64 = 3;
pub const SEALGARDEN: u64 = 4;
pub const HARBOR: [u8; 32] = [9; 32];
pub const WHY: &str = "the node at https://harbor.example refused the proof: HTTP 502";
pub const READER: u64 = 21;
/// Somebody of sealpond's who goes by the name of one of this network's people.
pub const AFAR: u64 = identity::FOREIGN + 15;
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
    /// None where programs is older than the question.
    pub unlanded: Option<Vec<programs::Unlanded>>,
    pub releases: Option<Releases>,
    pub web: Option<Web>,
    /// None where halo is from before a network chose to be found by its link.
    pub link: Option<Link>,
    pub has_a_logo: bool,
    pub touch: bool,
    /// identity tells the reader whose each key is.
    pub tells_whose: bool,
    /// Who agreed ahead to whatever the reader asks of them.
    pub agreed: Vec<u64>,
    pub account: Option<u64>,
    pub route: Option<String>,
}

/// What the program in release's role, which goes by a name of its own here, answers.
#[derive(Clone, Default)]
pub struct Releases {
    pub follows: Vec<release::Follow>,
    pub wanted: Vec<release::Wanted>,
    pub linked: Option<Vec<u64>>,
    pub may_update: Option<bool>,
    pub has_asked: bool,
    pub is_held: bool,
}

#[derive(Clone)]
pub struct Web {
    pub served: bool,
    pub servers: Option<egress::Servers>,
    pub offered: bool,
    pub states: &'static [Grant],
}

/// The servers the network names, each by its address and a key of its own, and what it chose of them.
#[derive(Clone)]
pub struct Link {
    pub servers: &'static [&'static str],
    pub chosen: Vec<Vec<u8>>,
    /// A server has taken the network from one of its validators.
    pub is_taken: bool,
}

impl Link {
    pub fn on() -> Self {
        Self {
            chosen: vec![server_key(0)],
            ..Self::off()
        }
    }

    pub fn off() -> Self {
        Self {
            servers: &["relay.example:9100"],
            chosen: Vec::new(),
            is_taken: true,
        }
    }
}

pub fn server_key(at: usize) -> Vec<u8> {
    vec![at as u8 + 101; 32]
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
            releases: None,
            web: None,
            link: None,
            has_a_logo: false,
            touch: false,
            tells_whose: true,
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
            Motion::Role { role, op } => self.role_takes(&role, &op),
            other => panic!("unexpected motion: {other:?}"),
        }
    }

    fn role_takes(&mut self, role: &str, op: &[u8]) {
        match role {
            release::ROLE => self.release().takes(abi::decode(op).expect("a release op")),
            abi::role::PROGRAMS => {
                let programs::Op::LetUpdate { may, .. } = abi::decode(op).expect("a programs op")
                else {
                    panic!("not the right to update");
                };
                let release = self.release();
                assert!(release.has_asked, "programs refuses the vote then");
                release.may_update = Some(may);
            }
            abi::role::EGRESS => {
                let egress::Op::Servers { servers, .. } = abi::decode(op).expect("an egress op")
                else {
                    panic!("not the web's switch");
                };
                let web = self.web.as_mut().expect("a network that runs egress");
                web.served = servers != egress::Servers::Nobody;
                web.servers = Some(servers);
            }
            abi::role::HALO => match abi::decode(op).expect("a halo op") {
                halo::Op::OpenByLink { through } => {
                    let link = self.link.as_mut();
                    link.expect("a halo that has the choice").chosen = through;
                }
                _ => {
                    let web = self.web.as_mut();
                    web.expect("a network that runs egress").offered = true;
                }
            },
            role => panic!("unexpected role: {role}"),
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
            ..Self::default()
        }
    }

    fn takes(&mut self, op: release::Op) {
        match op {
            release::Op::Follow { link, .. } => self.follows.push(follow(link, false)),
            release::Op::Unfollow { link, .. } => {
                self.follows.retain(|follow| follow.link != link);
            }
            release::Op::UnfollowNetwork { network, .. } => {
                self.wanted.retain(|wanted| wanted.network != network);
            }
            release::Op::Settings {
                link, auto, ring, ..
            } => {
                let mut follows = self.follows.iter_mut();
                let followed = follows.find(|follow| follow.link == link);
                let followed = followed.expect("a followed network");
                (followed.auto, followed.ring) = (auto, ring);
            }
            other => panic!("unexpected op: {other:?}"),
        }
        let wanted = self.wanted.iter().any(|wanted| wanted.auto);
        let is_automatic = wanted || self.follows.iter().any(|follow| follow.auto);
        self.has_asked = is_automatic;
        self.may_update = self.may_update.map(|may| may && is_automatic);
    }
}

pub fn wanted(network: [u8; 32], auto: bool) -> release::Wanted {
    release::Wanted {
        network,
        channel: release::STABLE.into(),
        auto,
        ring: Some(READER),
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

fn began_just_now(protocol: u64) -> Adoption {
    let begins = |version, from| Activation { version, from };
    Adoption {
        at: 1,
        upgrade: Upgrade {
            previous: begins(abi::began::FIRST, 0),
            next: begins(protocol, HEIGHT),
        },
    }
}

fn valset_answers(net: &Net, query: &valset::Query) -> Result<valset::Reply, Error> {
    use valset::{Query as Ask, Reply};
    let older = || is_older(valset::PROGRAM);
    Ok(match query {
        Ask::Validators => Reply::Validators((0..net.validators).map(node_key).collect()),
        Ask::Speaks { .. } => {
            let link = net.link.as_ref();
            let is_taken = link.is_some_and(|link| link.is_taken & !link.chosen.is_empty());
            let found = abi::carrier::valset::FOUND_BY_LINK.to_owned();
            Reply::Speaks(is_taken.then_some(found).into_iter().collect())
        }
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
        Ask::Asked { .. } => Reply::Asked(page(net.asked.iter().map(Open::of).collect())),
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
        Ask::ProtocolStart => Reply::ProtocolStart(Some(Start::Created(Founding {
            genesis: [0; 32],
            epoch_length: EPOCH,
            version: abi::began::FIRST,
        }))),
        Ask::Upgrades { .. } => {
            let adoption = began_just_now(net.protocol);
            Reply::Upgrades(PageResponse {
                height: adoption.at,
                ..page(vec![adoption])
            })
        }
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
        Ask::Filled => {
            let programs = (abi::role::PROGRAMS, programs::PROGRAM);
            let releases = net.releases.is_some();
            let releases = releases.then_some((release::ROLE, RELEASER));
            let profile = (profile_trait::NAME, "acme/profile");
            let profile = net.has_a_logo.then_some(profile);
            let approvals = (approvals_trait::NAME, "acme/approvals");
            let filled = [programs, approvals].into_iter();
            let filled = filled.chain(releases).chain(profile);
            let filled = filled.map(|(role, program)| programs::Filled {
                role: role.to_owned(),
                program: program.to_owned(),
                office: true,
            });
            Reply::Filled(filled.collect())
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
        Ask::Unlanded { .. } => {
            let older = || is_older(programs::PROGRAM);
            Reply::Unlanded(page(net.unlanded.clone().ok_or_else(older)?))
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

fn person(net: &Net, number: u64) -> identity::Profile {
    let named = |name: String, kind| identity::Profile { number, name, kind };
    match number {
        1..=5 => named(PEOPLE[number as usize - 1].into(), identity::Kind::User),
        RELEASE => named("release".into(), identity::Kind::User),
        AFAR => {
            let kind = identity::Kind::Foreign {
                link: SEALPOND,
                account: 15,
            };
            named("Orthory".into(), kind)
        }
        101.. => {
            let node = identity::Kind::Program {
                manager: net.manager(number as usize - 101),
                category: identity::Category::Agent,
                standing: identity::Standing::Active,
                script: None,
            };
            named(format!("node-{}", number - 100), node)
        }
        _ => named("tech".into(), identity::Kind::User),
    }
}

fn face(net: &Net, number: u64) -> identity::Face {
    let mut face = identity::Face::from(person(net, number));
    face.home.0 = (number == AFAR).then(|| "sealpond".into());
    face
}

/// The sixth validator's key and any after it are on no account.
fn account_of(key: &[u8]) -> Option<u64> {
    let number = u64::from(key[0]);
    (number <= 5).then_some(100 + number)
}

fn identity_answers(cx: &TestAppContext, held: Held) {
    cx.host().handle::<Query<Identity>>(move |query| {
        use identity::{Query as Ask, Reply};
        let asks_whose = matches!(query, Ask::OfKey { .. } | Ask::Resolve { .. });
        if asks_whose & !held.borrow().tells_whose {
            return Err(Error::new(abi::reason::UNAUTHORIZED, "not told whose"));
        }
        Ok(match query {
            Ask::OfKey { key } => Reply::Number(account_of(&key)),
            Ask::Resolve { references } => {
                let of = |reference: &identity::Reference| match reference {
                    identity::Reference::Key(key) => account_of(key),
                    other => panic!("unexpected reference: {other:?}"),
                };
                Reply::Resolved(references.iter().map(of).collect())
            }
            Ask::OfProgram { program } => Reply::Number((program == RELEASER).then_some(RELEASE)),
            Ask::MayActFor { .. } => Reply::MayActFor(Vec::new()),
            Ask::AgreedTo { accounts, .. } => {
                let net = held.borrow();
                let agreed = accounts.into_iter();
                Reply::MayActFor(agreed.filter(|who| net.agreed.contains(who)).collect())
            }
            Ask::Faces { accounts } => {
                let net = held.borrow();
                let faces = accounts.into_iter().map(|number| face(&net, number));
                Reply::Faces(faces.map(|face| Some(face.into())).collect())
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}

fn release_answers(cx: &TestAppContext, held: Held) {
    cx.host().handle::<Query<Crosspond>>(|query| {
        let link = match query {
            crosspond::Query::Called { link } => link,
            crosspond::Query::To { .. } => {
                let links = Vec::new();
                return Ok(crosspond::Reply::Linked { links, next: None });
            }
            crosspond::Query::Offered { .. } => {
                let offered = vec![crosspond::Anchor {
                    network: HARBOR,
                    name: "harbor".into(),
                    epoch_length: EPOCH,
                    epoch: 0,
                    kind: crosspond::CertificateKind::Ed25519SimplexFinalize,
                    validators: Vec::new(),
                    relays: Vec::new(),
                    ports: vec![release::ROLE.into()],
                }];
                return Ok(crosspond::Reply::Offered {
                    offered,
                    next: None,
                });
            }
            crosspond::Query::Reaching { network } => {
                let reaching = (network == HARBOR).then(|| crosspond::Reaching {
                    origin: "https://harbor.example".into(),
                    attempt: 1,
                    why: Some(WHY.into()),
                });
                return Ok(crosspond::Reply::Reaching(reaching));
            }
            query => panic!("unexpected query: {query:?}"),
        };
        let called = match link {
            SEALPOND => "sealpond",
            _ => "sealgarden",
        };
        Ok(crosspond::Reply::Called(Some(called.into())))
    });
    cx.host().handle::<NamedQuery>(move |asked| {
        use release::{Query as Ask, Reply};
        assert_eq!(asked.target, RELEASER);
        let mut net = held.borrow_mut();
        let release = net.release();
        let query = abi::decode(&asked.body).expect("a release query");
        let answer = match query {
            Ask::Follows { .. } => Reply::Follows(page(release.follows.clone())),
            Ask::Wanted { .. } => Reply::Wanted(page(release.wanted.clone())),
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
            halo::Query::ForOwners { .. } => halo::Reply::ForOwners(None),
            halo::Query::OpensByLink => {
                let net = held.borrow();
                let link = net.link.as_ref().ok_or_else(|| is_older(halo::PROGRAM))?;
                halo::Reply::OpensByLink(link.chosen.clone())
            }
            halo::Query::Coordinators => {
                let net = held.borrow();
                let servers = net.link.as_ref().map_or(&[][..], |link| link.servers);
                let listed = servers
                    .iter()
                    .enumerate()
                    .map(|(at, server)| halo::Coordinator {
                        key: server_key(at),
                        at: (*server).to_owned(),
                    });
                halo::Reply::Coordinators(halo::Coordinators {
                    sequence: 1,
                    list: listed.collect(),
                })
            }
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
    cx.host().handle::<Query<profile_trait::Asked>>(|query| {
        use profile_trait::{Kind, Query as Ask, Reply};
        let logo = || logo_view::LOGO.to_owned();
        Ok(match query {
            Ask::Kinds => {
                let media = "image/".into();
                Reply::Kinds(vec![(logo(), Kind::Blob { media })])
            }
            Ask::Owners => Reply::Owners(Some(3)),
            Ask::Entries { .. } => Reply::Entries(vec![None]),
            other => panic!("unexpected query: {other:?}"),
        })
    });
    cx.host()
        .handle::<Query<Ownership>>(|_| Ok(ownership::Reply::InGroup(true)));
}

pub fn takes_submits(cx: &TestAppContext, held: &Held) {
    let net = held.clone();
    cx.host().handle::<Submit<Valset>>(move |op| {
        let mut net = net.borrow_mut();
        match op {
            valset::Op::Ask { motion, note } => net.asks(&motion, note),
            valset::Op::Unvote(motion) => net.takes_back(&motion),
            op => panic!("the page asks for votes and casts none: {op:?}"),
        }
        Ok(view::testing::applied(Vec::new()))
    });
    let net = held.clone();
    cx.host().handle::<NamedSubmit>(move |told| {
        assert_eq!(told.target, RELEASER);
        let op = abi::decode(&told.body).expect("a release op");
        net.borrow_mut().release().takes(op);
        Ok(view::testing::applied(Vec::new()))
    });
    cx.host()
        .handle::<Submit<Crosspond>>(|_| Ok(view::testing::applied(Vec::new())));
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

pub fn egress_reads(cx: &TestAppContext, held: Held) {
    cx.host().handle::<Query<egress::Contract>>(move |query| {
        let net = held.borrow();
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
}

pub fn on_chain(net: Net) -> (TestAppContext, Held) {
    let mut cx = TestAppContext::new();
    let (touch, account, route) = (net.touch, net.account, net.route.clone());
    let held = Rc::new(RefCell::new(net));
    valset_reads(&cx, held.clone());
    egress_reads(&cx, held.clone());
    let net = held.clone();
    cx.host().answers_who_fills();
    cx.host()
        .handle::<Query<Programs>>(move |query| programs_answer(&mut net.borrow_mut(), query));
    approvals_answers(&cx, held.clone());
    halo_answers(&cx, held.clone());
    identity_answers(&cx, held.clone());
    release_answers(&cx, held.clone());
    logo_answers(&cx);
    takes_submits(&cx, &held);
    cx.host()
        .handle::<ProgramDescribe>(|(program, op)| match program.as_str() {
            programs::PROGRAM => Ok(Some(Description {
                title: "Files is looked at".into(),
                fields: Vec::new(),
            })),
            halo::PROGRAM => Ok(Some(halo::describe(&abi::decode(&op).unwrap()))),
            _ => Ok(None),
        });
    let session = cx.host().stream::<HostSession>();
    let routes = cx.host().stream::<HostRoute>();
    stands_unheard_at(&cx, HEIGHT - 1);
    cx.open::<Operations>();
    cx.run_until_parked();
    stands_unheard_at(&cx, HEIGHT);
    if let Some(route) = route {
        routes.send(route);
    }
    session.send(signs_with("ab", account));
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
    valset::Op::Ask {
        motion,
        note: String::new(),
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
