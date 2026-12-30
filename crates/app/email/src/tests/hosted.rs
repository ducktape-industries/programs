//! The chain email runs on here: attribution, scheduler, awaits and ownership as they are;
//! conversations, halo, egress and encryption as far as email asks them; and who each account is and how many
//! of its devices went.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::{
    AccountNumber, Book, Ctx, Error, ExecCtx, IdentityAnswers, MockChain, MockHost, Origin,
    Program, ProgramId, QueryCtx, Scheme, Ticket, invalid,
};
use abi::kernel::identity::{Read as Asked, Reply as Answered};
use awaits_contract::Resolve as _;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract as conversations;
use encryption_contract as encryption;
use identity_contract::Being;
use notifier_trait::{Change, Words};
use ownership::Party;
use store::{Item, Map};

use crate::state::MAILBOXES;
use crate::*;

pub(super) const ORTHORY: u64 = 15;
pub(super) const EDDY: u64 = 18;
pub(super) const KEVIN: u64 = 99;
pub(super) const TECH: u64 = 21;
pub(super) const SUPPORT: &str = "support@example.org";
pub(super) const ENDING: &str = "+orders@example.org";
pub(super) const CARRIER: [u8; 32] = [9; 32];

pub(super) const FOLLOWS: Item<Vec<(String, AccountNumber, bool)>> = Item::new("follows");

struct Conversations;

impl Program for Conversations {
    const NAME: &'static str = conversations::PROGRAM;
    type Op = conversations::Op;
    type Query = conversations::Query;
    type Reply = conversations::Reply;

    fn execute(ctx: &ExecCtx, op: conversations::Op) -> Result<(), Error> {
        match op {
            conversations::Op::Follow {
                resource,
                account,
                following,
            } => {
                let mut follows = FOLLOWS.get(ctx)?.unwrap_or_default();
                follows.push((resource.id, account, following));
                FOLLOWS.put(ctx, &follows);
                Ok(())
            }
            conversations::Op::Register { .. }
            | conversations::Op::RegisterMembers { .. }
            | conversations::Op::Switch { .. } => Ok(()),
            other => Err(invalid(format!("email sends no {other:?}"))),
        }
    }

    fn query(_: &QueryCtx, query: conversations::Query) -> Result<conversations::Reply, Error> {
        Err(invalid(format!("email asks no {query:?}")))
    }
}

/// The program at the role `encryption`. It notes what it is told of who opens each mailbox, and a test
/// says when a reader's device made the next key (`World::makes_a_key`).
struct Encryption;

const VERSIONS: Map<String, (u32, bool)> = Map::new("versions/");
const OPENERS: Map<String, Vec<AccountNumber>> = Map::new("openers/");
const TOLD: Item<Vec<encryption::Op>> = Item::new("told");

fn keep_told(ctx: &ExecCtx, op: encryption::Op) -> Result<(), Error> {
    let mut told = TOLD.get(ctx)?.unwrap_or_default();
    told.push(op);
    TOLD.put(ctx, &told);
    Ok(())
}

impl Program for Encryption {
    const NAME: &'static str = encryption::PROGRAM;
    type Op = encryption::Op;
    type Query = encryption::Query;
    type Reply = encryption::Reply;

    fn execute(ctx: &ExecCtx, op: encryption::Op) -> Result<(), Error> {
        keep_told(ctx, op.clone())?;
        match op {
            encryption::Op::Create { id, openers, .. } => OPENERS.put(ctx, &id, &openers),
            encryption::Op::Openers {
                id, joined, left, ..
            } => {
                let mut open = OPENERS.get(ctx, &id)?.unwrap_or_default();
                open.retain(|opener| !left.contains(opener));
                open.extend(joined);
                OPENERS.put(ctx, &id, &open);
                if let Some((version, stood)) = VERSIONS.get(ctx, &id)? {
                    VERSIONS.put(ctx, &id, &(version, stood & left.is_empty()));
                }
            }
            other => return Err(invalid(format!("email sends no {other:?}"))),
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: encryption::Query) -> Result<encryption::Reply, Error> {
        Ok(match query {
            encryption::Query::Key { thing } => {
                let is_there = OPENERS.has(ctx, &thing.id);
                let made = VERSIONS.get(ctx, &thing.id)?;
                encryption::Reply::Key(is_there.then(|| key_of(made)))
            }
            encryption::Query::Openers { thing, .. } => {
                let open = OPENERS.get(ctx, &thing.id)?;
                encryption::Reply::Openers(open.map(|open| {
                    let opener = |account| encryption::Opener {
                        account,
                        state: encryption::CopyState::NoKey,
                    };
                    encryption::PageRows {
                        items: open.into_iter().map(opener).collect(),
                        next: None,
                    }
                }))
            }
            other => return Err(invalid(format!("email asks no {other:?}"))),
        })
    }
}

fn key_of(made: Option<(u32, bool)>) -> encryption::Key {
    let (version, is_current) = made.unwrap_or_default();
    encryption::Key {
        version,
        is_current,
        bound_to: PROGRAM.into(),
        public: made.map(|_| encryption::Public {
            scheme: encryption::SCHEME.into(),
            key: vec![version as u8; encryption::PUBLIC],
        }),
    }
}

struct Halo;

impl Program for Halo {
    const NAME: &'static str = halo_contract::PROGRAM;
    type Op = halo_contract::Op;
    type Query = halo_contract::Query;
    type Reply = halo_contract::Reply;

    fn execute(_: &ExecCtx, _: halo_contract::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: halo_contract::Query) -> Result<halo_contract::Reply, Error> {
        match query {
            halo_contract::Query::Lane { .. } => Ok(halo_contract::Reply::Lane(None)),
            other => Err(invalid(format!("email asks no {other:?}"))),
        }
    }
}

const WAKES: Item<Vec<(String, String, Ticket)>> = Item::new("wakes");

/// Egress: it keeps each request open until a test answers the oldest, or refuses it.
struct Egress;

#[derive(Clone, Copy, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum Carried {
    Answers,
    IsOutOfReach,
}

impl Program for Egress {
    const NAME: &'static str = "ducktape-industries/egress";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Egress: egress_trait));
    type Op = Carried;
    type Query = ();
    type Reply = Vec<(String, String, Ticket)>;

    fn execute(ctx: &ExecCtx, op: Carried) -> Result<(), Error> {
        let mut wakes = WAKES.get(ctx)?.unwrap_or_default();
        let answer = match op {
            Carried::Answers => Ok(Vec::new()),
            Carried::IsOutOfReach => Err(invalid("no node answers the service")),
        };
        let (_, _, ticket) = wakes.remove(0);
        WAKES.put(ctx, &wakes);
        ctx.resolve(ticket, answer).map(drop)
    }

    fn query(ctx: &QueryCtx, (): ()) -> Result<Self::Reply, Error> {
        Ok(WAKES.get(ctx)?.unwrap_or_default())
    }
}

impl egress_trait::Egress for Egress {
    fn request(
        ctx: &Ctx,
        request: egress_trait::Request,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        std::future::ready(kept_open(ctx, request))
    }
}

fn kept_open(ctx: &Ctx, request: egress_trait::Request) -> Result<(), Error> {
    let mut wakes = WAKES.get(ctx)?.unwrap_or_default();
    wakes.push((request.service, request.head.target, ctx.defer()?));
    WAKES.put(ctx, &wakes);
    Ok(())
}

#[derive(Default)]
struct People {
    departed: RefCell<BTreeMap<AccountNumber, u64>>,
}

fn being(number: AccountNumber) -> Option<Being> {
    match number {
        ORTHORY | EDDY | KEVIN => Some(Being::Person),
        TECH => Some(Being::Agent {
            standing: identity_contract::Standing::Active,
        }),
        _ => None,
    }
}

impl IdentityAnswers for People {
    fn answer(
        &self,
        book: &Book,
        crosspond: Option<&ProgramId>,
        request: &[u8],
    ) -> Result<Vec<u8>, Error> {
        if let Ok(asked) = abi::decode::<Asked>(request) {
            let account = book.account_for(&asked, crosspond)?;
            return Ok(abi::encode(&Answered::Account(account)));
        }
        let departed = self.departed.borrow();
        let reply = match abi::decode::<identity_contract::Query>(request) {
            Ok(identity_contract::Query::Being { number }) => {
                identity_contract::Reply::Being(being(number))
            }
            Ok(identity_contract::Query::Profile { number }) => {
                let is_a_person = being(number) == Some(Being::Person);
                let profile = is_a_person.then(|| identity_contract::Profile {
                    number,
                    name: format!("account {number}"),
                    kind: identity_contract::Kind::User,
                });
                identity_contract::Reply::Profile(profile)
            }
            Ok(identity_contract::Query::Departures { accounts }) => {
                let counts = accounts.iter().map(|one| departed.get(one).copied());
                identity_contract::Reply::Departures(
                    counts.map(Option::unwrap_or_default).collect(),
                )
            }
            other => return Err(invalid(format!("email asks no {other:?}"))),
        };
        Ok(abi::encode(&reply))
    }
}

pub(super) struct World {
    pub(super) chain: MockChain,
    people: Rc<People>,
    height: u64,
}

fn key(account: u64) -> Vec<u8> {
    format!("key-{account}").into_bytes()
}

impl World {
    pub(super) fn founded() -> World {
        let roles = MockHost::roles_with(notifications_trait::NAME, attribution::PROGRAM);
        let roles = MockHost::roles_and(roles, encryption::ROLE, encryption::PROGRAM);
        let mut chain = MockChain::founded(roles);
        chain.seat::<awaits::Awaits>(awaits::PROGRAM);
        chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        chain.seat::<attribution::Attribution>(attribution::PROGRAM);
        chain.seat::<Conversations>(Conversations::NAME);
        chain.seat::<ownership::Ownership>(ownership::PROGRAM);
        chain.seat::<Halo>(Halo::NAME);
        chain.seat::<Egress>(Egress::NAME);
        chain.seat::<Encryption>(Encryption::NAME);
        let email = chain.seat_awaiting::<Email>(PROGRAM);
        email.borrow_mut().verifier = Some(Box::new(|scheme, key, namespace, message, signed| {
            let by = [key, namespace, message].concat();
            scheme == Scheme::Ed25519 && signed == by
        }));
        for (program, number) in [
            awaits::PROGRAM,
            scheduler::PROGRAM,
            attribution::PROGRAM,
            Conversations::NAME,
            Halo::NAME,
            Egress::NAME,
            Encryption::NAME,
            PROGRAM,
        ]
        .into_iter()
        .zip(900..)
        {
            chain.register(program, number);
        }
        for account in [ORTHORY, EDDY, KEVIN, TECH] {
            chain.hold(key(account), account);
        }
        let people = Rc::new(People::default());
        chain.answer_identity_with(people.clone());
        chain.init(PROGRAM, &()).unwrap();
        let world = World {
            chain,
            people,
            height: 1,
        };
        world.is_owned_by(&[ORTHORY, EDDY]);
        world
    }

    /// The validators' vote names who owns the network.
    fn is_owned_by(&self, members: &[u64]) {
        let owners = ownership::Op::CreateGroup {
            name: "Owners".into(),
            manager: Party::Account(ORTHORY),
            members: members.to_vec(),
        };
        let group = abi::decode(&self.asks_ownership(ORTHORY, owners).unwrap()).unwrap();
        let named = ownership::Op::NameOwners { group };
        let vote = Origin::Program(MockHost::role(abi::role::VALIDATORS));
        self.chain.submit(vote, ownership::PROGRAM, &named).unwrap();
    }

    pub(super) fn asks_ownership(&self, by: u64, op: ownership::Op) -> Result<Vec<u8>, Error> {
        self.chain
            .submit(Origin::Signed(key(by)), ownership::PROGRAM, &op)
    }

    /// An address opened before ownership had a record of any.
    pub(super) fn has_no_record_of(&self, address: &str) {
        let host = self.chain.host(ownership::PROGRAM);
        let ctx = host.exec(MockHost::env(ownership::PROGRAM));
        let its = (PROGRAM.to_owned(), address_key(address));
        assert!(ownership::RECORDS.get(&ctx, &its).unwrap().is_some());
        ownership::RECORDS.remove(&ctx, &its);
    }

    /// A network whose owners connected example.org and opened support@ for orthory and eddy.
    pub(super) fn opened() -> World {
        let world = World::founded();
        world.send(EDDY, connected()).unwrap();
        world.send(EDDY, open(SUPPORT, &[ORTHORY, EDDY])).unwrap();
        world
    }

    /// One whose mailbox has its first key.
    pub(super) fn keyed() -> World {
        let world = World::opened();
        world.makes_a_key(1);
        world
    }

    /// One whose only address is an ending, with its first key.
    pub(super) fn ending() -> World {
        let world = World::founded();
        world.send(EDDY, connected()).unwrap();
        world.send(EDDY, open(ENDING, &[ORTHORY, EDDY])).unwrap();
        world.makes_a_key(1);
        world
    }

    pub(super) fn send(&self, account: u64, op: Op) -> Result<Vec<u8>, Error> {
        self.chain
            .submit(Origin::Signed(key(account)), PROGRAM, &op)
    }

    pub(super) fn ask(&self, query: Query) -> Reply {
        self.chain.query(PROGRAM, &query).unwrap()
    }

    pub(super) fn blocks(&mut self, blocks: u64) {
        self.height += blocks;
        self.chain.at(self.height, self.height * 1000);
    }

    pub(super) fn upgraded(&self) {
        self.chain.cancel_parked(PROGRAM);
        self.chain
            .upgrade(PROGRAM, BlobId::Sha256([0; 32]))
            .unwrap();
    }

    pub(super) fn rows(&self) -> ExecCtx {
        self.chain.host(PROGRAM).exec(MockHost::env(PROGRAM))
    }

    fn conversations(&self) -> ExecCtx {
        let host = self.chain.host(Conversations::NAME);
        host.exec(MockHost::env(Conversations::NAME))
    }

    fn encryption(&self) -> ExecCtx {
        let host = self.chain.host(Encryption::NAME);
        host.exec(MockHost::env(Encryption::NAME))
    }

    pub(super) fn makes_a_key(&self, mailbox: MailboxId) {
        let (ctx, id) = (self.encryption(), mailbox.to_string());
        let (newest, _) = VERSIONS.get(&ctx, &id).unwrap().unwrap_or_default();
        VERSIONS.put(&ctx, &id, &(newest + 1, true));
    }

    pub(super) fn knows_no_mailbox(&self) {
        let ctx = self.encryption();
        for (id, _) in OPENERS.all(&ctx).unwrap() {
            OPENERS.remove(&ctx, &id);
        }
    }

    pub(super) fn told_of_keys(&self) -> Vec<encryption::Op> {
        let ctx = self.encryption();
        let told = TOLD.get(&ctx).unwrap().unwrap_or_default();
        TOLD.put(&ctx, &Vec::new());
        told
    }

    pub(super) fn had_its_own(&self, n: u32, holders: &[u64]) {
        let ctx = self.rows();
        let mut row = MAILBOXES.get(&ctx, &1).unwrap().unwrap();
        let departed = self.people.departed.borrow();
        let gone = |holder: &u64| departed.get(holder).copied().unwrap_or_default();
        row.holders = holders.iter().map(|one| (*one, gone(one))).collect();
        row.key = Some(MailboxKey {
            n,
            public: vec![n as u8; 1216],
            post: 1,
            generation: 0,
            epoch: 1,
            by: EDDY,
        });
        MAILBOXES.put(&ctx, &1, &row);
    }

    pub(super) fn a_device_goes(&self, account: u64) {
        *self
            .people
            .departed
            .borrow_mut()
            .entry(account)
            .or_default() += 1;
    }

    pub(super) fn follows(&self) -> Vec<(String, AccountNumber, bool)> {
        FOLLOWS
            .get(&self.conversations())
            .unwrap()
            .unwrap_or_default()
    }

    pub(super) fn mailbox(&self) -> Mailbox {
        match self.ask(Query::Mailbox { mailbox: 1 }) {
            Reply::Mailbox(Some(mailbox)) => mailbox.read().unwrap(),
            other => panic!("{other:?}"),
        }
    }

    pub(super) fn mail(&self, mail: MailId) -> Option<Mail> {
        match self.ask(Query::Mail { mail }) {
            Reply::Mail(mail) => mail.map(|mail| mail.read().unwrap()),
            other => panic!("{other:?}"),
        }
    }

    pub(super) fn threads(&self, reader: u64, archived: bool) -> Vec<Thread> {
        let asked = Query::Threads {
            mailbox: 1,
            archived,
            reader,
            page: PageRequest::first(50),
        };
        match self.ask(asked) {
            Reply::Threads(page) => (page.items.iter())
                .map(|thread| thread.read().unwrap())
                .collect(),
            other => panic!("{other:?}"),
        }
    }

    pub(super) fn thread(&self, thread: ThreadId, reader: u64) -> Option<Thread> {
        match self.ask(Query::Thread { thread, reader }) {
            Reply::Thread(thread) => thread.map(|thread| thread.read().unwrap()),
            other => panic!("{other:?}"),
        }
    }

    pub(super) fn body(&self, bytes: usize) -> (Vec<BlobId>, u64) {
        let parts = vec![7; bytes];
        let kept = parts.chunks(PART).map(|part| {
            let sealed = [part, &[0; 16]].concat();
            self.chain.put_blob(BODY, sealed).unwrap()
        });
        (kept.collect(), bytes as u64)
    }

    pub(super) fn sealed(&self, id: u8, key: u32) -> Sealed {
        let (body, size) = self.body(id as usize + 1);
        Sealed {
            id: [id; 32],
            key,
            content: vec![id; 73],
            envelope: vec![id; 40],
            body,
            size,
        }
    }

    pub(super) fn comes_to_its_own(&self, id: u8, key: u32) -> Result<Vec<u8>, Error> {
        self.says(Said::Came {
            mailbox: 1,
            sealed: Sealed {
                content: vec![id; WRAPPED],
                ..self.sealed(id, key)
            },
            place: Place::default(),
        })
    }

    pub(super) fn says(&self, said: Said) -> Result<Vec<u8>, Error> {
        self.send(
            KEVIN,
            Op::Said {
                signed: signed(said),
            },
        )
    }

    pub(super) fn comes(&self, id: u8, place: Place) -> Result<Vec<u8>, Error> {
        self.says(Said::Came {
            mailbox: 1,
            sealed: self.sealed(id, 1),
            place,
        })
    }

    pub(super) fn comes_to(&self, address: &str, id: u8) -> Result<Vec<u8>, Error> {
        self.says(Said::CameTo {
            address: address.into(),
            sealed: self.sealed(id, 1),
            place: Place::default(),
        })
    }

    pub(super) fn writes(&self, account: u64, id: u8, thread: Option<ThreadId>) -> MailId {
        let letter = Op::Send {
            mailbox: 1,
            thread,
            sealed: self.sealed(id, 1),
            to_carrier: vec![id; 1168],
        };
        abi::decode(&self.send(account, letter).unwrap()).unwrap()
    }

    /// The carriers told and not answered yet: the service and the path asked.
    pub(super) fn told(&self) -> Vec<(String, String)> {
        let wakes: Vec<(String, String, Ticket)> = self.chain.query(Egress::NAME, &()).unwrap();
        (wakes.into_iter())
            .map(|(service, target, _)| (service, target))
            .collect()
    }

    pub(super) fn egress(&self, how: Carried) {
        self.chain.submit(Origin::Root, Egress::NAME, &how).unwrap();
    }

    pub(super) fn unread(&self, reader: u64, mailboxes: &[MailboxId]) -> Vec<u64> {
        let mailboxes = mailboxes.to_vec();
        match self.ask(Query::Unread { reader, mailboxes }) {
            Reply::Unread(counts) => counts,
            other => panic!("{other:?}"),
        }
    }

    /// The first pages of `limit` threads an account finds over all its addresses.
    pub(super) fn all_threads(&self, reader: u64, archived: bool, limit: u64) -> Vec<Vec<Thread>> {
        let mut page = PageRequest::first(limit);
        let mut pages = Vec::new();
        loop {
            let asked = Query::AllThreads {
                archived,
                reader,
                page,
            };
            let Reply::Threads(threads) = self.ask(asked) else {
                panic!("the threads of every address")
            };
            let read = threads.items.iter().map(|thread| thread.read().unwrap());
            pages.push(read.collect());
            match threads.next {
                Some(next) => page = PageRequest::resume(Some(next), limit),
                None => return pages,
            }
        }
    }

    fn standing_changes(&self, recipient: u64) -> Vec<Change> {
        let page = PageRequest::first(50);
        let asked = attribution::Query::LiveNotices { recipient, page };
        match self.chain.query(attribution::PROGRAM, &asked).unwrap() {
            attribution::Reply::Notices(page) => {
                page.items.into_iter().map(|notice| notice.change).collect()
            }
            other => panic!("{other:?}"),
        }
    }

    /// The mails each account has a standing notice of, by the number of the newest.
    pub(super) fn noticed(&self, account: u64) -> Vec<String> {
        (self.standing_changes(account).into_iter())
            .map(|change| String::from_utf8(change.detail).unwrap())
            .collect()
    }

    /// What stands for an account that is told of one thread.
    pub(super) fn its_change(&self, account: u64) -> Change {
        let [change] = self.standing_changes(account).try_into().unwrap();
        change
    }

    /// The same as the notifications role hands it to that account's devices.
    pub(super) fn its_notice(&self, account: u64) -> (Words, Noted) {
        let seq = self.its_change(account).seq;
        let asked = attribution::Query::Told { seq };
        let attribution::Reply::Told(Some(told)) =
            self.chain.query(attribution::PROGRAM, &asked).unwrap()
        else {
            panic!("a notice that stands")
        };
        let told = told.read().unwrap();
        let (_, said) = told.said.0.expect("what the notice is of");
        let said = said.read().unwrap();
        assert_eq!(said.by, None, "somebody no account is");
        let sealed = said.sealed.0.expect("its mail");
        assert_eq!(sealed.form, NotedBy::FORM);
        let words = told.words.unwrap().read().unwrap();
        let noted: NotedBy = abi::decode(&sealed.message).unwrap();
        assert_eq!(noted.by, Encryption::NAME);
        (words, noted.mail)
    }
}

pub(super) fn connected() -> Op {
    Op::Connect {
        carrier: Carrier {
            domain: "Example.org".into(),
            service: "example-mail".into(),
            signs: CARRIER,
            opens: vec![5; 1216],
        },
    }
}

pub(super) fn open(address: &str, readers: &[u64]) -> Op {
    Op::Open {
        address: address.into(),
        readers: readers.to_vec(),
    }
}

pub(super) fn signed(said: Said) -> Signed {
    let statement = abi::encode(&Statement {
        network: b"net".to_vec(),
        program: PROGRAM.into(),
        said,
    });
    Signed {
        signature: [&CARRIER[..], SAID, &statement].concat(),
        statement,
    }
}
