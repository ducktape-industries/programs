//! The computers of a fake network: who keeps each, the core it runs, and the one its node offers, as
//! every test of the page answers for them.
use abi::open::Open;
use halo_role::{Lent, Placement, Share, Terms, Working};
use identity_role::{Category, Contract as Identity, Kind, Known, Profile, Reference, Standing};
use node_wire::{CoreBinary, CoreOffer, CorePlatform, tells};
use validators_role::protocol::{
    Activation, Binary, Core, Founding, Platform, Source, Start, Turns,
};
use validators_role::{Computer, Later, PageRows, Role, Runs, Settings, Voter};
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
    /// Whether the reader votes for the first of them.
    pub reader_votes: bool,
    pub nodes: Vec<Option<Runs>>,
    pub halos: Vec<halo_role::Computer>,
    pub voted: Option<Core>,
    pub turns: Option<Turns>,
    /// How many cores the votes adopted, none on a network that votes on none.
    pub decisions: Option<u64>,
    pub offers: Option<CoreOffer>,
    /// Why the node could not say what it offers, though it knows the question.
    pub unread: Option<&'static str>,
}

/// One computer, on the core the network voted, whose node offers no other.
impl Default for Computers {
    fn default() -> Self {
        Self {
            validators: 1,
            reader_votes: true,
            nodes: vec![runs(Some(OLD_CORE), 1)],
            halos: Vec::new(),
            voted: Some(core(OLD_CORE)),
            turns: None,
            decisions: Some(DECISIONS),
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
        keeps_logs: Later(false),
        in_app: Later(false),
        reads_given: Later(false),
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

/// A computer that runs apps and keeps no copy of the network.
pub fn halo(key: Vec<u8>, runs: Runs) -> halo_role::Computer {
    let lent = Lent {
        share: Open::of(&Share::default()),
        most: None,
        anyone: Later(false),
    };
    halo_role::Computer {
        key,
        owner: None,
        since: 1,
        beside: None,
        runs: Some(Open::of(&runs)),
        lent: Open::of(&lent),
    }
}

/// `program` runs on `node` alone.
pub fn runs_on(node: Vec<u8>, program: &str) -> halo_role::Reply {
    let placement = Placement {
        id: 4,
        node,
        program: program.to_owned(),
        code: blob(1),
        grants: Vec::new(),
        folder: None,
        by: 15,
        since: 2,
    };
    let working = Working {
        placement,
        terms: Terms::default(),
    };
    halo_role::Reply::Slots {
        slots: vec![Open::of(&working)],
        next: None,
    }
}

impl Computers {
    /// What the program that takes the votes says of them, none where it is asked of something else.
    pub fn answers(&self, query: &validators_role::Query) -> Option<validators_role::Reply> {
        use validators_role::{Query as Ask, Reply};
        Some(match query {
            Ask::Computers { .. } => {
                let each = (0..self.nodes.len()).map(|at| Open::of(&self.member(at)));
                Reply::Computers(PageRows {
                    items: each.collect(),
                    next: None,
                })
            }
            Ask::Voters => {
                let each = (0..self.validators).map(|at| Open::of(&self.voter(at)));
                Reply::Voters(each.collect())
            }
            _ => return None,
        })
    }

    fn member(&self, at: usize) -> Computer {
        let validates = at < self.validators;
        let resident = Computer {
            role: Some(Role::Resident),
            runs: self.nodes[at].as_ref().map(Open::of),
            ..validators_role::mock::validator(node_key(at))
        };
        match validates {
            true => Computer {
                role: Some(Role::Validator),
                ..resident
            },
            false => resident,
        }
    }

    fn voter(&self, at: usize) -> Voter {
        let key = node_key(at);
        let computer = account_of(&key);
        Voter {
            votes: computer.map(|_| self.person(at)),
            computer,
            key,
        }
    }

    fn person(&self, at: usize) -> u64 {
        match (at, self.reader_votes) {
            (0, true) => READER,
            _ => at as u64 + 1,
        }
    }

    /// The accounts a vote asks: whoever keeps each validator, the reader the first.
    pub fn people(&self) -> Vec<u64> {
        (0..self.validators).map(|at| self.person(at)).collect()
    }

    /// The rules at block `at`, where the versions of the network began as `begins` says.
    pub fn settings(&self, begins: &[Activation], at: u64) -> Settings {
        let mut begun = begins.iter().rev();
        let started = Founding {
            genesis: [0; 32],
            epoch_length: 64,
            version: abi::began::FIRST,
        };
        Settings {
            start: Some(Start::Created(started)),
            protocol: begun.find(|begun| begun.from <= at).copied(),
            core: self.voted.clone(),
            turns: self.turns.as_ref().map(Open::of),
            decisions: self.decisions,
            ..validators_role::mock::Network::of(Vec::new()).settings
        }
    }

    pub fn their_halos(&self) -> halo_role::Reply {
        halo_role::Reply::Computers {
            computers: self.halos.iter().map(Open::of).collect(),
            next: None,
        }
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

fn known(number: u64) -> Known {
    let named = |name: String, kind| Known::from(Profile { number, name, kind });
    match number {
        1..=7 => named(PEOPLE[number as usize - 1].into(), Kind::User),
        101.. => {
            let node = Kind::Program {
                manager: number - 100,
                category: Category::Agent,
                standing: Standing::Active,
                script: None,
            };
            named(format!("node-{}", number - 100), node)
        }
        READER => named("tech".into(), Kind::User),
        _ => named(format!("account {number}"), Kind::User),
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
        use identity_role::{Query as Ask, Reply};
        let of = |reference: &Reference| match reference {
            Reference::Key(key) => account_of(key),
            Reference::Account(number) => Some(*number),
            Reference::Program(program) => {
                let is_release = release == Some(program.as_str());
                is_release.then_some(RELEASE)
            }
            other => panic!("unexpected reference: {other:?}"),
        };
        Ok(match query {
            Ask::Who { are } => {
                let each = are.iter().map(|reference| of(reference).map(known));
                Reply::Known(each.map(|known| known.as_ref().map(Open::of)).collect())
            }
            Ask::ActsAs { .. } => Reply::MayActFor(Vec::new()),
            other => panic!("unexpected query: {other:?}"),
        })
    });
}
