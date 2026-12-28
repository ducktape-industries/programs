//! People at computers with no app, over the real identity, conversations, chat, files and ownership
//! on one chain founded as a network is. Every command opens its shelf anew, as the program does.
mod folders;
mod message_files;
mod rooms;
mod shelf;
mod shown;

use std::rc::Rc;

use error::Error;
use files::paths::{Owner, Root};
use files_contract::BlobId;
use futures::executor::block_on;
use program::{ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, Scheme};
use programs_contract as programs;
use tempfile::TempDir;

use crate::hand::Source;
use crate::net::{Landed, Net};
use crate::person::Person;
use crate::rooms::{Asked, Attaching, Line, Said};
use crate::shelf::Shelf;
use crate::stop::Stop;

const NETWORK: &str = "net";
const CHAT_BEFORE: &str = "chat";
const NOW: u64 = 1_800_000_000_000;
const LAPTOP: &[u8] = &[0xa1; 32];
const PHONE: &[u8] = &[0xa2; 32];
const DESK: &[u8] = &[0xb1; 32];
const ADA: u64 = 1;
const BO: u64 = 2;

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

/// What the line to the node loses of a message sent over it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Loses {
    Nothing,
    Answer,
    Message,
}

struct Near {
    chain: Rc<MockChain>,
    key: Vec<u8>,
    loses: Loses,
}

fn is_a_message(program: &str, op: &[u8]) -> bool {
    use conversations::Op;
    let op = (program == conversations::PROGRAM).then(|| abi::decode::<Op>(op));
    matches!(
        op,
        Some(Ok(Op::PostMls { .. }
            | Op::PostAccountMls { .. }
            | Op::PostMlsFiles { .. }))
    )
}

impl Net for Near {
    async fn ask(&self, program: &str, query: Vec<u8>) -> Result<Vec<u8>, Error> {
        (self.chain).query_bytes_as(signed(&self.key), program, &query)
    }

    async fn send(&self, program: &str, op: Vec<u8>) -> Landed {
        let loses = match is_a_message(program, &op) {
            true => self.loses,
            false => Loses::Nothing,
        };
        let lost = Error::new("node_failed", "the line went down");
        if loses == Loses::Message {
            return Landed::Unknown(lost);
        }
        match (self.chain).submit_raw(signed(&self.key), program, op) {
            Ok(_) if loses == Loses::Answer => Landed::Unknown(lost),
            Ok(output) => Landed::Applied(output),
            Err(refusal) => Landed::Refused(refusal),
        }
    }

    async fn put(&self, kind: &str, body: Vec<u8>) -> Result<BlobId, Error> {
        self.chain.put_blob(kind, body)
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
}

struct Computer {
    chain: Rc<MockChain>,
    key: &'static [u8],
    home: TempDir,
    again: bool,
    loses: Loses,
}

impl Computer {
    fn new(chain: &Rc<MockChain>, key: &'static [u8]) -> Self {
        Self {
            chain: chain.clone(),
            key,
            home: tempfile::tempdir().unwrap(),
            again: false,
            loses: Loses::Nothing,
        }
    }

    fn person(&self) -> Result<Person<Near>, Stop> {
        let seed = self.key.try_into().unwrap();
        let folder = self.home.path().join("ada.sealed");
        let alone = || panic!("no other command runs");
        let near = Near {
            chain: self.chain.clone(),
            key: self.key.to_vec(),
            loses: self.loses,
        };
        let shelf = |account| Shelf::open(folder, NETWORK.into(), account, &seed, alone);
        let again = self.again;
        let takes_over = Box::new(move || again);
        block_on(Person::of(near, self.key.to_vec(), shelf, takes_over))
    }

    fn read(&self, conversation: &str) -> Result<Vec<Said>, Stop> {
        let lines = self.lines(conversation)?;
        Ok(lines.into_iter().map(|line| line.said).collect())
    }

    fn lines(&self, conversation: &str) -> Result<Vec<Line>, Stop> {
        let asked = Asked {
            limit: 20,
            before: None,
            thread: None,
        };
        let person = self.person()?;
        block_on(person.read(conversation, &asked))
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

/// The network's roster as files asks it: which folders the chain alone writes.
struct Roster;

impl Program for Roster {
    const NAME: &'static str = programs::PROGRAM;
    type Op = programs::Op;
    type Query = programs::Query;
    type Reply = programs::Reply;

    fn execute(_: &ExecCtx, _: programs::Op) -> Result<(), Error> {
        Err(program::invalid("the roster stand-in takes no op"))
    }

    fn query(ctx: &QueryCtx, query: programs::Query) -> Result<programs::Reply, Error> {
        let programs::Query::Program(asked) = query else {
            return Err(program::invalid("the roster stand-in answers Program"));
        };
        let program = match asked == CHAT_BEFORE {
            true => chat::PROGRAM.into(),
            false => asked,
        };
        let params = match program == files::PROGRAM {
            true => abi::encode(&roots()),
            false => Vec::new(),
        };
        let entry = programs::Entry {
            program,
            code: BlobId::Sha256([0; 32]),
            params,
        };
        Ok(programs::Reply::Program {
            height: ctx.env().height,
            entry: Some(entry),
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

fn network() -> Rc<MockChain> {
    network_where(false)
}

fn network_where(chat_was_renamed: bool) -> Rc<MockChain> {
    let roles = MockHost::roles_with(chat::ROLE, chat::PROGRAM);
    let mut chain = MockChain::founded(roles);
    chain.seat::<Roster>(programs::PROGRAM);
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<halo::Halo>(halo::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<access::Access>(access::PROGRAM);
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    chain.seat::<files::Files>(files::PROGRAM);
    for program in [identity::PROGRAM, conversations::PROGRAM, files::PROGRAM] {
        let host = chain.host(program);
        host.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    }
    chain.init(identity::PROGRAM, &()).unwrap();
    chain.at(2, NOW);
    if chat_was_renamed {
        chain.rename(CHAT_BEFORE, chat::PROGRAM).unwrap();
    }
    for (key, name) in [(LAPTOP, "Ada"), (DESK, "Bo")] {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        (chain.submit(signed(key), identity::PROGRAM, &create)).unwrap();
    }
    let founded = [
        access::PROGRAM,
        ownership::PROGRAM,
        conversations::PROGRAM,
        chat::PROGRAM,
        files::PROGRAM,
    ];
    for program in founded {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        (chain.kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))).unwrap();
    }
    for program in founded {
        chain.init(program, &()).unwrap();
    }
    Rc::new(chain)
}

/// Puts `key` on the account, as `ducktape device join` does.
fn joins(chain: &MockChain, (account, by): (u64, &[u8]), key: &[u8], scheme: Scheme) {
    let consent = identity::Consent {
        key: by.to_vec(),
        account,
        expires_at: NOW + 1000,
        proof: b"consent".to_vec(),
    };
    let add = identity::Op::AddKey {
        scheme,
        label: Some("Phone".into()),
        consent,
    };
    (chain.submit(signed(key), identity::PROGRAM, &add)).unwrap();
}

fn leaves(chain: &MockChain, key: &[u8]) {
    let remove = identity::Op::RemoveKey {
        account: ADA,
        key: key.to_vec(),
    };
    (chain.submit(signed(LAPTOP), identity::PROGRAM, &remove)).unwrap();
}
