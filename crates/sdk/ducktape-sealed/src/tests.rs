//! People at computers with no app, over the real identity, conversations, chat, files, email, encryption, mls,
//! secrets and ownership on one chain founded as a network is. Every command opens its shelf anew, as the program does.
//! No test starts a process: until it runs its program it holds a copy of every file open here, and
//! with it the lock of a shelf that another test let go of.
mod folders;
mod key;
mod mail;
mod message_files;
mod older_mail;
mod paper;
mod rooms;
mod secrets;
mod shelf;
mod shown;
mod talks;

use std::rc::Rc;
use std::sync::Arc;

use ::secrets::Secrets;
use abi::bulk::Step;
use abi::{Roles, role};
use error::Error;
use files::paths::{Owner, Root};
use files_contract::BlobId;
use futures::executor::block_on;
use keyscheme::{KeyScheme, Signer};
use keystore::kind::Kind;
use program::{ExecCtx, MockChain, MockHost, Origin, Program, ProgramId, QueryCtx, Scheme};
use programs_role as programs;
use tempfile::TempDir;

use crate::hand::Source;
use crate::net::{Landed, Net, as_one};
use crate::person::Person;
use crate::rooms::{Asked, Attaching, Line, Said};
use crate::shelf::Shelf;
use crate::stop::Stop;

const NETWORK: &str = "net";
const CHAT_BEFORE: &str = "chat";
const RENAMES: &str = "renames";
const NOW: u64 = 1_800_000_000_000;
const NEWEST: Asked = Asked {
    limit: 20,
    before: None,
    thread: None,
};
const HELD: &str = "no other command runs, so a process started here holds a copy of the lock";

const LAPTOP: &[u8] = &[0xa1; 32];
const PHONE: &[u8] = &[0xa2; 32];
const TABLET: &[u8] = &[0xa3; 32];
const DESK: &[u8] = &[0xb1; 32];
const ADA: u64 = 1;
const BO: u64 = 2;

fn wallet(seed: &[u8]) -> Arc<dyn Signer> {
    Kind::Ed25519.signer(seed.try_into().unwrap())
}

fn signed(seed: &[u8]) -> Origin {
    signed_by(&*wallet(seed))
}

fn signed_by(signer: &dyn Signer) -> Origin {
    Origin::Signed(signer.public_key())
}

/// The ops a person waits on, which the line to the node may lose.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sends {
    Words,
    Letter,
    AddKey,
    PublishRecoveryKey,
    Value,
}

/// What the line to the node loses, or what comes before an op on it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Loses {
    Nothing,
    TheAnswerTo(Sends),
    TheOp(Sends),
    /// Nothing, but Bo stops reading the mailbox a block before this op.
    BoBefore(Sends),
}

struct Near {
    chain: Rc<MockChain>,
    signer: Arc<dyn Signer>,
    loses: Loses,
    is_updated: bool,
}

fn sends(program: &str, op: &[u8]) -> Option<Sends> {
    if program == conversations::PROGRAM {
        return match abi::decode(op) {
            Ok(conversations::Op::PostMls { .. }) => Some(Sends::Words),
            Ok(conversations::Op::PostAccountMls { .. }) => Some(Sends::Words),
            Ok(conversations::Op::PostMlsFiles { .. }) => Some(Sends::Words),
            Ok(conversations::Op::PostSealed { .. }) => Some(Sends::Words),
            _ => None,
        };
    }
    if program == email::PROGRAM {
        return match abi::decode(op) {
            Ok(email::Op::Send { .. }) => Some(Sends::Letter),
            _ => None,
        };
    }
    if program == abi::bulk::PROGRAM {
        let one = abi::decode::<abi::bulk::Bulk>(op).ok()?;
        let mut steps = one.steps.iter();
        return steps.find_map(|step| sends(&step.target, &step.payload));
    }
    if program == ::secrets::PROGRAM {
        return match abi::decode(op) {
            Ok(::secrets::Op::Put { .. }) => Some(Sends::Value),
            _ => None,
        };
    }
    if program == identity::PROGRAM {
        return match abi::decode(op) {
            Ok(identity::Op::AddKey { .. }) => Some(Sends::AddKey),
            Ok(identity::Op::PublishRecoveryKey { .. }) => Some(Sends::PublishRecoveryKey),
            _ => None,
        };
    }
    None
}

/// Whether the question came with a role, so that a program from before it doesn't read it: this command
/// meets one on a network that updated its nodes and not yet its programs.
fn came_with_a_role(program: &str, query: &[u8]) -> bool {
    let first = match program {
        identity::PROGRAM => abi::encode(&identity::Query::Who { are: Vec::new() }),
        valset::PROGRAM => abi::encode(&valset::Query::Computers {
            of: valset::WhichComputers::All,
            page: valset::PageRequest::every(),
        }),
        _ => return false,
    };
    query.first() >= first.first()
}

impl Net for Near {
    fn signer(&self) -> &dyn Signer {
        &*self.signer
    }

    async fn ask(&self, program: &str, query: Vec<u8>) -> Result<Vec<u8>, Error> {
        if program == talks::RUNS_AGENTS {
            return talks::asked(&query);
        }
        if !self.is_updated & came_with_a_role(program, &query) {
            let why = format!("an older {program} doesn't read {query:?}");
            return Err(program::invalid(why));
        }
        (self.chain).query_bytes_as(signed_by(&*self.signer), program, &query)
    }

    async fn roles(&self) -> Result<Roles, Error> {
        let roles = programs::Query::Roles;
        match (self.chain).query_as(signed_by(&*self.signer), role::PROGRAMS, &roles)? {
            programs::Reply::Roles(roles) => Ok(roles),
            other => panic!("{other:?}"),
        }
    }

    async fn send_as(&self, signer: &dyn Signer, program: &str, op: Vec<u8>) -> Landed {
        if program == talks::RUNS_AGENTS {
            return talks::sent(&op);
        }
        let sent = sends(program, &op);
        let loses_op = sent.is_some_and(|sent| self.loses == Loses::TheOp(sent));
        let loses_answer = sent.is_some_and(|sent| self.loses == Loses::TheAnswerTo(sent));
        let lost = Error::new("node_failed", "the line went down");
        if loses_op {
            return Landed::Unknown(lost);
        }
        if sent.is_some_and(|sent| self.loses == Loses::BoBefore(sent)) {
            let left = email::Op::SetReaders {
                mailbox: 1,
                readers: vec![ADA],
            };
            (self.chain.submit(signed(LAPTOP), email::PROGRAM, &left)).unwrap();
        }
        match (self.chain).submit_raw(signed_by(signer), program, op) {
            Ok(_) if loses_answer => Landed::Unknown(lost),
            Ok(output) => Landed::Applied(output),
            Err(refusal) => Landed::Refused(refusal),
        }
    }

    async fn put_all(&self, kind: &str, bodies: Vec<Vec<u8>>) -> Result<Vec<BlobId>, Error> {
        let put = bodies.into_iter();
        put.map(|body| self.chain.put_blob(kind, body)).collect()
    }

    async fn get(&self, id: BlobId) -> Result<Vec<u8>, Error> {
        let host = self.chain.host(conversations::PROGRAM).borrow();
        let body = host.blobs.get(&id).map(|blob| blob.body.clone());
        body.ok_or_else(|| Error::new("not_found", "no node holds it"))
    }

    async fn taken(&self, blobs: Vec<BlobId>) -> Result<(), Error> {
        for id in &blobs {
            self.chain.end_custody_as_its_putter_does(id);
        }
        Ok(())
    }

    async fn act(&self, steps: Vec<Step>, names: Vec<BlobId>) -> Landed {
        let (program, op) = as_one(steps);
        let landed = self.send(&program, op).await;
        let is_there = !matches!(
            (&landed, self.loses),
            (Landed::Refused(_), _) | (Landed::Unknown(_), Loses::TheOp(_))
        );
        if is_there {
            self.taken(names)
                .await
                .expect("custody ends in the same act");
        }
        landed
    }

    async fn takes_back(&self, _kind: &str, blobs: Vec<BlobId>) -> Result<(), Error> {
        self.taken(blobs).await
    }
}

struct Computer {
    chain: Rc<MockChain>,
    key: &'static [u8],
    home: TempDir,
    again: bool,
    loses: Loses,
    /// Whether the network's programs know every question of their roles.
    is_updated: bool,
}

impl Computer {
    fn new(chain: &Rc<MockChain>, key: &'static [u8]) -> Self {
        Self {
            chain: chain.clone(),
            key,
            home: tempfile::tempdir().unwrap(),
            again: false,
            loses: Loses::Nothing,
            is_updated: false,
        }
    }

    fn near(&self, signer: Arc<dyn Signer>) -> Near {
        Near {
            chain: self.chain.clone(),
            signer,
            loses: self.loses,
            is_updated: self.is_updated,
        }
    }

    /// The shelf beside the wallet.
    fn shelf(&self) -> impl FnOnce(u64) -> Result<Shelf, Error> + use<> {
        let seed: [u8; 32] = self.key.try_into().unwrap();
        let folder = self.home.path().join("ada.sealed");
        let alone = || panic!("{HELD}");
        move |account| Shelf::open(folder, NETWORK.into(), account, &seed, alone)
    }

    /// Whether to take the place another app has.
    fn takes_over(&self) -> Box<dyn Fn() -> bool> {
        let again = self.again;
        Box::new(move || again)
    }

    fn person(&self) -> Result<Person<Near>, Stop> {
        let near = self.near(wallet(self.key));
        block_on(Person::of(near, self.shelf(), self.takes_over()))
    }

    fn read(&self, conversation: &str) -> Result<Vec<Said>, Stop> {
        let lines = self.lines(conversation)?;
        Ok(lines.into_iter().map(|line| line.said).collect())
    }

    fn lines(&self, conversation: &str) -> Result<Vec<Line>, Stop> {
        let person = self.person()?;
        Ok(block_on(person.read(conversation, &NEWEST))?.lines)
    }

    fn post(&self, conversation: &str, words: &str) -> Result<(), Stop> {
        self.sends(conversation, words, &[])
    }

    fn sends(&self, conversation: &str, words: &str, files: &[(&str, &[u8])]) -> Result<(), Stop> {
        let attaching = files.iter().map(|(name, bytes)| Attaching {
            name: (*name).to_owned(),
            plain: Source::Bytes(bytes.to_vec()),
        });
        let attaching: Vec<Attaching> = attaching.collect();
        let person = self.person()?;
        block_on(person.post(conversation, words, &attaching, None))
    }

    fn fetch(&self, conversation: &str, message: u64, file: u64) -> Result<Vec<u8>, Stop> {
        let person = self.person()?;
        block_on(person.fetch(conversation, message, file))
    }

    fn put(&self, path: &str, text: &str, replaces: bool) -> Result<(), Stop> {
        let plain = Source::Bytes(text.as_bytes().to_vec());
        let person = self.person()?;
        block_on(person.put(plain, path, replaces, None))
    }

    fn get(&self, path: &str) -> Result<String, Stop> {
        let person = self.person()?;
        let bytes = block_on(person.get(path))?;
        Ok(String::from_utf8(bytes).unwrap())
    }

    /// The names in a folder, each folder's ending in a slash.
    fn list(&self, path: &str) -> Result<Vec<String>, Stop> {
        let person = self.person()?;
        let (entries, _) = block_on(person.list(path))?;
        let name = |entry: crate::folders::Entry| {
            let name = entry.path.rsplit('/').next().unwrap().to_owned();
            match entry.size {
                Some(_) => name,
                None => name + "/",
            }
        };
        Ok(entries.into_iter().map(name).collect())
    }
}

/// The network's roster: which folders the chain alone writes, which program fills each role, what was
/// renamed, and whether Email runs here. One from before `encryption` was a role names nobody at it.
struct Roster<const RUNS_EMAIL: bool, const NAMES_ENCRYPTION: bool>;

impl<const RUNS_EMAIL: bool, const NAMES_ENCRYPTION: bool> Program
    for Roster<RUNS_EMAIL, NAMES_ENCRYPTION>
{
    const NAME: &'static str = role::PROGRAMS;
    type Op = programs::Op;
    type Query = programs::Query;
    type Reply = programs::Reply;

    fn execute(_: &ExecCtx, _: programs::Op) -> Result<(), Error> {
        Err(program::invalid("the roster stand-in takes no op"))
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        ctx.put(RENAMES, &vec![(from.to_owned(), to.to_owned())]);
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: programs::Query) -> Result<programs::Reply, Error> {
        let env = ctx.env();
        let is_named = |role: &str| NAMES_ENCRYPTION | (role != encryption::ROLE);
        let roles = env.roles.iter().filter(|(role, _)| is_named(role));
        let renames: Vec<(ProgramId, ProgramId)> = ctx.record(RENAMES)?.unwrap_or_default();
        let asked = match query {
            programs::Query::Program(asked) => asked,
            programs::Query::Renames(_) => return Ok(programs::Reply::Renames(renames)),
            programs::Query::Roles => {
                let roles = roles.map(|(role, program)| (role.to_owned(), program.clone()));
                return Ok(programs::Reply::Roles(roles.collect()));
            }
            programs::Query::Filled => {
                let filled = roles.map(|(role, program)| programs::Filled {
                    role: role.to_owned(),
                    program: program.clone(),
                    office: false,
                });
                return Ok(programs::Reply::Filled(filled.collect()));
            }
            _ => {
                return Err(program::invalid(
                    "the roster stand-in answers Program, Renames, Roles and Filled",
                ));
            }
        };
        let now = renames.into_iter().find(|(from, _)| *from == asked);
        let program = now.map_or(asked, |(_, now)| now);
        let params = match program == files::PROGRAM {
            true => abi::encode(&roots()),
            false => Vec::new(),
        };
        let runs = RUNS_EMAIL || program != email::PROGRAM;
        let entry = programs::Entry {
            program,
            code: BlobId::Sha256([0; 32]),
            params,
        };
        Ok(programs::Reply::Program {
            height: env.height,
            entry: runs.then_some(entry),
        })
    }
}

fn roots() -> Vec<Root> {
    vec![
        Root {
            name: "home".into(),
            depth: 1,
            owner: Some(Owner::EachAccount),
        },
        Root {
            name: "shared".into(),
            depth: 0,
            owner: None,
        },
    ]
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Founded {
    Whole,
    WithChatRenamedSince,
    WithRoomsAndFoldersAlone,
    /// Email goes by a program that has the role `encryption`, and no client is told of it.
    BeforeEncryption,
    /// Another program than the one the client is written for has the role `encryption`.
    WithEncryptionOfAnotherName,
}

impl Founded {
    fn encryption(self) -> &'static str {
        match self {
            Founded::WithEncryptionOfAnotherName => "acme/encryption",
            _ => encryption::PROGRAM,
        }
    }
}

fn network() -> Rc<MockChain> {
    network_founded(Founded::Whole)
}

fn moves_on(chain: &MockChain) {
    let now = chain.env(identity::PROGRAM);
    chain.at(now.height + 1, now.time + 1000);
}

fn a_moved_key_is_heard_of(chain: &MockChain) {
    for _ in 0..3 {
        moves_on(chain);
    }
}

fn network_founded(how: Founded) -> Rc<MockChain> {
    let runs_all = how != Founded::WithRoomsAndFoldersAlone;
    let names_encryption = how != Founded::BeforeEncryption;
    let mut roles = MockHost::roles_with(chat::ROLE, chat::PROGRAM);
    if runs_all {
        for (role, program) in [
            (subscriptions_trait::NAME, subscriptions::PROGRAM),
            (mls::ROLE, mls::PROGRAM),
            (encryption::ROLE, how.encryption()),
            (email_trait::NAME, email::PROGRAM),
            (agents_trait::NAME, talks::RUNS_AGENTS),
        ] {
            roles = MockHost::roles_and(roles, role, program);
        }
    }
    let mut chain = MockChain::founded(roles);
    match (runs_all, names_encryption) {
        (true, true) => chain.seat::<Roster<true, true>>(role::PROGRAMS),
        (true, false) => chain.seat::<Roster<true, false>>(role::PROGRAMS),
        (false, _) => chain.seat::<Roster<false, true>>(role::PROGRAMS),
    };
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<valset::Valset>(valset::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    chain.seat::<files::Files>(files::PROGRAM);
    chain.seat_awaiting::<egress::Egress>(egress::PROGRAM);
    let mut founded = vec![
        access::PROGRAM,
        ownership::PROGRAM,
        conversations::PROGRAM,
        chat::PROGRAM,
        files::PROGRAM,
        egress::PROGRAM,
    ];
    let mut sealing = vec![conversations::PROGRAM, files::PROGRAM];
    if runs_all {
        chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
        chain.seat::<mls::Mls>(mls::PROGRAM);
        chain.seat::<encryption::Encryption>(how.encryption());
        chain.seat_awaiting::<email::Email>(email::PROGRAM);
        chain.seat::<Secrets>(::secrets::PROGRAM);
        chain.seat::<quickchat::Quickchat>(quickchat::PROGRAM);
        founded.extend([
            subscriptions::PROGRAM,
            mls::PROGRAM,
            how.encryption(),
            email::PROGRAM,
            ::secrets::PROGRAM,
            quickchat::PROGRAM,
        ]);
        sealing.push(email::PROGRAM);
    }
    for program in sealing {
        let host = chain.host(program);
        host.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    }
    let checking = [
        Some(identity::PROGRAM),
        runs_all.then_some(::secrets::PROGRAM),
    ];
    for program in checking.into_iter().flatten() {
        let host = chain.host(program);
        host.borrow_mut().verifier = Some(Box::new(|scheme, key, namespace, said, proof| {
            let scheme = KeyScheme::from_scheme(scheme);
            scheme.is_some_and(|scheme| scheme.verify(key, namespace, said, proof))
        }));
    }
    chain.init(identity::PROGRAM, &()).unwrap();
    chain.at(2, NOW);
    if how == Founded::WithChatRenamedSince {
        chain.rename(CHAT_BEFORE, chat::PROGRAM).unwrap();
    }
    for (key, name) in [(LAPTOP, "Ada"), (DESK, "Bo")] {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        (chain.submit(signed(key), identity::PROGRAM, &create)).unwrap();
    }
    for program in &founded {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: (*program).into(),
        };
        (chain.kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))).unwrap();
    }
    for program in founded {
        chain.init(program, &()).unwrap();
    }
    Rc::new(chain)
}

/// Puts `key` on the account, as `ducktape device join` does.
fn joins(chain: &Rc<MockChain>, (account, by): (u64, &[u8]), key: &[u8]) {
    let by = Near {
        chain: chain.clone(),
        signer: wallet(by),
        loses: Loses::Nothing,
        is_updated: false,
    };
    let place = (NETWORK, account);
    block_on(crate::paper::puts_on_account(
        &by,
        &*wallet(key),
        place,
        "Phone".into(),
    ))
    .unwrap();
}

fn leaves(chain: &MockChain, key: &[u8]) {
    let remove = identity::Op::RemoveKey {
        account: ADA,
        key: wallet(key).public_key(),
    };
    (chain.submit(signed(LAPTOP), identity::PROGRAM, &remove)).unwrap();
}

/// An agent that Ada manages, on `key` where one is given.
fn agent(chain: &MockChain, key: Option<&[u8]>) -> u64 {
    let create = identity::Op::CreateAgent {
        name: "Helper".into(),
    };
    let created = chain.submit(signed(LAPTOP), identity::PROGRAM, &create);
    let helper: u64 = abi::decode(&created.unwrap()).unwrap();
    let Some(key) = key else {
        return helper;
    };
    let its_key = wallet(key);
    let admission = identity::Admission {
        network: NETWORK.into(),
        scheme: Scheme::Ed25519,
        key: its_key.public_key(),
        generation: 0,
        account: helper,
        expires_at: u64::MAX,
    };
    let consent = identity::Consent {
        key: its_key.public_key(),
        account: helper,
        expires_at: u64::MAX,
        proof: its_key.sign(identity::CONSENT_NAMESPACE, &admission.preimage()),
    };
    let add = identity::Op::AddKey {
        scheme: Scheme::Ed25519,
        label: Some("workshop".into()),
        consent,
    };
    (chain.submit(signed(LAPTOP), identity::PROGRAM, &add)).unwrap();
    helper
}
