//! The computers of a fake network: who keeps each, the core it runs, and the one its node offers, as
//! every test of the page answers for them.
use abi::open::Open;
use identity::Identity;
use node_wire::{CoreBinary, CoreOffer, CorePlatform, tells};
use valset::protocol::{Binary, Core, Platform, Source, Turns};
use valset::{Later, Runs};
use view::methods::refusal;
use view::prelude::*;
use view::testing::TestAppContext;

pub const RUNNING: u64 = abi::version::Version::Running as u64;
pub const DECISIONS: u64 = 4;
pub const OLD_CORE: u8 = 31;
pub const NEW_CORE: u8 = 33;
pub const READER: u64 = 21;
/// What the program in release's role acts as, where a test runs one.
pub const RELEASE: u64 = 55;
const PEOPLE: [&str; 7] = ["Eddy", "Kevin", "Mina", "Orthory", "Sam", "Lee", "Ana"];

/// The first `validators` of `nodes` vote, and `halos` run apps and keep no copy of the network.
#[derive(Clone)]
pub struct Computers {
    pub validators: usize,
    /// How many of them, from the first, the reader votes for.
    pub voices: usize,
    pub nodes: Vec<Option<Runs>>,
    pub halos: Vec<halo::Running>,
    pub voted: Option<Core>,
    pub turns: Option<Turns>,
    pub offers: Option<CoreOffer>,
    /// Why the node could not say what it offers, though it knows the question.
    pub unread: Option<&'static str>,
}

/// One computer, on the core the network voted, whose node offers no other.
impl Default for Computers {
    fn default() -> Self {
        Self {
            validators: 1,
            voices: 1,
            nodes: vec![runs(Some(OLD_CORE), 1)],
            halos: Vec::new(),
            voted: Some(core(OLD_CORE)),
            turns: None,
            offers: Some(CoreOffer {
                platforms: Vec::new(),
                ..new_core()
            }),
            unread: None,
        }
    }
}

pub fn new_core() -> CoreOffer {
    CoreOffer {
        node: node_key(0),
        executes: RUNNING,
        commit: Some(build(2)),
        platforms: named(NEW_CORE),
    }
}

pub fn blob(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha256([byte; 32])
}

pub fn code(byte: u8) -> String {
    schedule_view::code_id(&blob(byte))
}

fn build(byte: u8) -> abi::BlobId {
    abi::BlobId::Sha1(std::array::from_fn(|at| {
        byte.wrapping_mul(71).wrapping_add(at as u8 * 13)
    }))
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
        blob: blob(byte),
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
        starts_again: Later(false),
        caught_up: Later(None),
    })
}

pub fn source() -> Source {
    Source {
        repository: "duck://sealpond-1f0c9e2a/@ducktape-industries/forge/core".into(),
        commit: build(2),
        inputs: Vec::new(),
        executes: RUNNING,
    }
}

fn page<T>(items: Vec<T>) -> valset::PageResponse<T> {
    valset::PageResponse {
        height: 1,
        items,
        next: None,
    }
}

impl Computers {
    /// What valset says of them, none where it is asked of something else.
    pub fn answers(&self, query: &valset::Query) -> Option<valset::Reply> {
        use valset::{Query as Ask, Reply};
        let keys = |count: usize| (0..count).map(node_key);
        Some(match query {
            Ask::Voices { .. } => Reply::Voices(keys(self.voices).collect()),
            Ask::Validators => Reply::Validators(keys(self.validators).collect()),
            Ask::Members => {
                let members = keys(self.nodes.len()).map(|key| valset::Member {
                    key,
                    address: None,
                    halo: String::new(),
                });
                Reply::Members(members.collect())
            }
            Ask::Running { .. } => {
                let told = keys(self.nodes.len()).zip(&self.nodes);
                let told = told.filter_map(|(key, runs)| {
                    let runs = Open::of(runs.as_ref()?);
                    Some(valset::Running { key, runs })
                });
                Reply::Running(page(told.collect()))
            }
            Ask::Decisions => Reply::Decisions(DECISIONS),
            Ask::Turns => Reply::Turns(self.turns.as_ref().map(Open::of)),
            Ask::Core { .. } => Reply::Core(self.voted.clone()),
            _ => return None,
        })
    }

    pub fn their_halos(&self) -> halo::Reply {
        halo::Reply::Running {
            height: 1,
            running: self.halos.clone(),
            next: None,
        }
    }

    /// The accounts valset asks: whoever manages each validator, the reader the first.
    pub fn people(&self) -> Vec<u64> {
        let others = (1..self.validators).map(|at| at as u64 + 1);
        [READER].into_iter().chain(others).collect()
    }
}

pub fn offers(cx: &TestAppContext, computers: &Computers) {
    match computers.offers.clone() {
        Some(offers) => cx
            .host()
            .handle::<Tells<tells::Core>>(move |()| Ok(offers.clone())),
        None => cx
            .host()
            .refuse::<Tells<tells::Core>>(refusal::UNKNOWN_REQUEST, "no such method"),
    }
    if let Some(why) = computers.unread {
        cx.host().refuse::<Tells<tells::Core>>("unavailable", why);
    }
    cx.host().handle::<Tells<tells::CoreSource>>(|()| {
        let source = Some(Open::of(&source()));
        Ok(node_wire::CoreSource { source })
    });
}

fn person(number: u64) -> identity::Profile {
    let named = |name: String, kind| identity::Profile { number, name, kind };
    match number {
        1..=7 => named(PEOPLE[number as usize - 1].into(), identity::Kind::User),
        101.. => {
            let node = identity::Kind::Program {
                manager: number - 100,
                category: identity::Category::Agent,
                standing: identity::Standing::Active,
                script: None,
            };
            named(format!("node-{}", number - 100), node)
        }
        READER => named("tech".into(), identity::Kind::User),
        _ => named(format!("account {number}"), identity::Kind::User),
    }
}

/// The eighth computer's key and any after it are on no account.
fn account_of(key: &[u8]) -> Option<u64> {
    let number = u64::from(key[0]);
    (number <= 7).then_some(100 + number)
}

/// `release` is the program in release's role, where the network runs one.
pub fn identity_answers(cx: &TestAppContext, release: Option<&'static str>) {
    cx.host().handle::<Query<Identity>>(move |query| {
        use identity::{Query as Ask, Reply};
        Ok(match query {
            Ask::OfKey { key } => Reply::Number(account_of(&key)),
            Ask::Resolve { references } => {
                let of = |reference: &identity::Reference| match reference {
                    identity::Reference::Key(key) => account_of(key),
                    other => panic!("unexpected reference: {other:?}"),
                };
                Reply::Resolved(references.iter().map(of).collect())
            }
            Ask::OfProgram { program } => {
                let is_release = release == Some(program.as_str());
                Reply::Number(is_release.then_some(RELEASE))
            }
            Ask::MayActFor { .. } | Ask::AgreedTo { .. } => Reply::MayActFor(Vec::new()),
            Ask::Faces { accounts } => {
                let faces = accounts.into_iter().map(person).map(identity::Face::from);
                Reply::Faces(faces.map(|face| Some(face.into())).collect())
            }
            other => panic!("unexpected query: {other:?}"),
        })
    });
}
