//! The chain email runs on here: attribution, scheduler, awaits and ownership as they are; another
//! program in the role that keeps the conversations; halo, egress, encryption and approvals as far as email
//! asks them; what this network is called from outside; an app that has people mailed; and identity's own
//! stand-in, which knows who each account is and how many of its devices went.
use ::program::within::Sealed as Asked;
use ::program::{
    AccountNumber, Awaiting, Ctx, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx,
    Scheme, Ticket, invalid,
};
use approvals_trait::{Choice, Settled, ToSign};
use awaits_role::{CallBrought, CallCame, Resolve as _, WorkEnd};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use encryption_role as encryption;
use identity_role::mock::Profiles as _;
use identity_role::{Category, Kind, Profile, Standing};
use messaging_trait::{News, Op as ToConversations};
use notifier_trait::{Change, Words};
use other_encryption::Circle;
use other_messaging::{Board, took};
use ownership::Party;
use programs_role::mock::Rostered;
use store::Item;

use crate::state::MAILBOXES;
use crate::*;

pub(super) const ORTHORY: u64 = 15;
pub(super) const EDDY: u64 = 18;
pub(super) const KEVIN: u64 = 99;
pub(super) const TECH: u64 = 21;
pub(super) const SUPPORT: &str = "support@example.org";
pub(super) const ENDING: &str = "+orders@example.org";
pub(super) const CARRIER: [u8; 32] = [9; 32];
pub(super) const PUBLIC: [u8; 32] = [6; 32];

/// The second program at the role `encryption`, which notes what it is told of who opens each mailbox. A test
/// says when the readers' devices agreed on the next key (`World::makes_a_key`).
struct Encryption;

const TOLD: Item<Vec<encryption::Op>> = Item::new("told");

impl Program for Encryption {
    const NAME: &'static str = Circle::NAME;
    type Op = other_encryption::Op;
    type Query = encryption::Query;
    type Reply = encryption::Reply;

    fn execute(ctx: &ExecCtx, op: other_encryption::Op) -> Result<(), Error> {
        if let Ok(of_the_role) = abi::decode(&abi::encode(&op)) {
            let mut told = TOLD.get(ctx)?.unwrap_or_default();
            told.push(of_the_role);
            TOLD.put(ctx, &told);
        }
        Circle::execute(ctx, op)
    }

    fn query(ctx: &QueryCtx, query: encryption::Query) -> Result<encryption::Reply, Error> {
        Circle::query(ctx, query)
    }
}

struct Halo;

impl Program for Halo {
    const NAME: &'static str = abi::role::HALO;
    type Op = halo_role::Op;
    type Query = halo_role::Query;
    type Reply = halo_role::Reply;

    fn execute(_: &ExecCtx, _: halo_role::Op) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, query: halo_role::Query) -> Result<halo_role::Reply, Error> {
        match query {
            halo_role::Query::Lane { .. } => Ok(halo_role::Reply::Lane(None)),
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

/// A program in the role `approvals`, which keeps what it is asked to have signed.
pub(super) struct Petitions;

const PUT: Item<Vec<ToSign>> = Item::new("put");

impl Program for Petitions {
    const NAME: &'static str = "petitions";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Petitions: approvals_trait));
    type Op = ();
    type Query = ();
    type Reply = Vec<ToSign>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<ToSign>, Error> {
        Ok(PUT.get(ctx)?.unwrap_or_default())
    }
}

fn email_asks_for_a_signature_alone<T>() -> Result<T, Error> {
    Err(invalid("email asks people to sign an op, and nothing else"))
}

impl approvals_trait::Approvals for Petitions {
    fn ask(_: &ExecCtx, _: Choice) -> Result<u64, Error> {
        email_asks_for_a_signature_alone()
    }

    fn settle(_: &ExecCtx, _: String, _: Settled) -> Result<(), Error> {
        email_asks_for_a_signature_alone()
    }

    fn ask_to_sign(ctx: &ExecCtx, to_sign: ToSign) -> Result<u64, Error> {
        let mut put = PUT.get(ctx)?.unwrap_or_default();
        put.push(to_sign);
        PUT.put(ctx, &put);
        Ok(put.len() as u64)
    }

    fn open(_: &QueryCtx, _: String, _: String) -> Result<Option<u64>, Error> {
        email_asks_for_a_signature_alone()
    }
}

/// An app that mails whoever booked: it asks for what a test hands it, and keeps how each letter ended.
pub(super) struct Bookings;

pub(super) const BOOKINGS: &str = "example/bookings";
const HEARD: Item<Vec<WorkEnd>> = Item::new("heard");

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(super) enum Booked {
    Asks(email_trait::Asking),
    Mails(email_trait::Letter),
    Came(CallBrought),
}

impl Program for Bookings {
    const NAME: &'static str = BOOKINGS;
    type Op = Booked;
    type Query = ();
    type Reply = Vec<WorkEnd>;

    fn query(ctx: &QueryCtx, (): ()) -> Result<Vec<WorkEnd>, Error> {
        Ok(HEARD.get(ctx)?.unwrap_or_default())
    }
}

impl Awaiting for Bookings {
    async fn execute(ctx: Ctx, booked: Booked) -> Result<(), Error> {
        match booked {
            Booked::Asks(asking) => {
                let request = email_trait::ask_to_allow(&ctx, asking).await?;
                ctx.set_return_data(abi::encode(&request));
                Ok(())
            }
            Booked::Mails(letter) => {
                email_trait::send(&ctx, letter, CallBrought::to_op(Booked::Came)).await
            }
            Booked::Came(brought) => {
                let CallCame::End(end) = brought.came else {
                    panic!("the run that asked is over: only the end is brought");
                };
                let mut heard = HEARD.get(&ctx)?.unwrap_or_default();
                heard.push(end);
                HEARD.put(&ctx, &heard);
                Ok(())
            }
        }
    }
}

/// What this network is called from outside: `net-11111111`.
struct Links;

impl Program for Links {
    const NAME: &'static str = "crosspond";
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Links: crosspond_trait));
    type Op = ();
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl crosspond_trait::mock::StandIn for Links {}

pub(super) struct World {
    pub(super) chain: MockChain,
    height: u64,
}

pub(super) fn key(account: u64) -> Vec<u8> {
    format!("key-{account}").into_bytes()
}

impl World {
    pub(super) fn founded() -> World {
        let roles = MockHost::roles_with(notifications_trait::NAME, attribution::PROGRAM);
        let roles = MockHost::roles_and(roles, encryption::ROLE, Encryption::NAME);
        let roles = MockHost::roles_and(roles, messaging_trait::NAME, Board::NAME);
        let roles = MockHost::roles_and(roles, approvals_trait::NAME, Petitions::NAME);
        let roles = MockHost::roles_and(roles, email_trait::NAME, PROGRAM);
        let roles = MockHost::roles_and(roles, abi::role::CROSSPOND, Links::NAME);
        let mut chain = MockChain::founded(roles);
        chain.seat::<awaits::Awaits>(awaits::PROGRAM);
        chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        chain.seat::<attribution::Attribution>(attribution::PROGRAM);
        chain.seat::<Board>(Board::NAME);
        chain.seat::<ownership::Ownership>(ownership::PROGRAM);
        chain.seat::<Halo>(Halo::NAME);
        chain.seat::<Egress>(Egress::NAME);
        chain.seat::<Encryption>(Encryption::NAME);
        chain.seat::<Petitions>(Petitions::NAME);
        chain.seat::<Links>(Links::NAME);
        chain.seat::<Rostered>(Rostered::NAME);
        chain.seat_awaiting::<Bookings>(BOOKINGS);
        let email = chain.seat_awaiting::<Email>(PROGRAM);
        email.borrow_mut().verifier = Some(Box::new(|scheme, key, namespace, message, signed| {
            let by = [key, namespace, message].concat();
            scheme == Scheme::Ed25519 && signed == by
        }));
        for (program, number) in [
            awaits::PROGRAM,
            scheduler::PROGRAM,
            attribution::PROGRAM,
            Board::NAME,
            Halo::NAME,
            Egress::NAME,
            Encryption::NAME,
            PROGRAM,
            Petitions::NAME,
            BOOKINGS,
        ]
        .into_iter()
        .zip(900..)
        {
            chain.register(program, number);
        }
        for account in [ORTHORY, EDDY, KEVIN, TECH] {
            chain.hold(key(account), account);
        }
        chain.profile(Profile {
            number: TECH,
            name: "tech".into(),
            kind: Kind::Program {
                manager: ORTHORY,
                category: Category::Agent,
                standing: Standing::Active,
                script: None,
            },
        });
        chain.init(PROGRAM, &()).unwrap();
        let world = World { chain, height: 1 };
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

    /// What the app does as orthory has it do so.
    pub(super) fn app(&self, booked: Booked) -> Result<Vec<u8>, Error> {
        let by = Origin::Signed(key(ORTHORY));
        self.chain.submit(by, BOOKINGS, &booked)
    }

    pub(super) fn by_the_trait(&self, query: &email_trait::Query) -> email_trait::Reply {
        let asked = Asked::of::<email_trait::Op>(query);
        self.chain.query(PROGRAM, &asked).unwrap()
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

    fn encryption(&self) -> ExecCtx {
        let host = self.chain.host(Encryption::NAME);
        host.exec(MockHost::env(Encryption::NAME))
    }

    pub(super) fn makes_a_key(&self, mailbox: MailboxId) {
        let agreed = other_encryption::Op::Agreed {
            thing: encryption::Resource::new(PROGRAM, MAILBOX, &mailbox.to_string()),
            public: PUBLIC.to_vec(),
        };
        let by = Origin::Signed(key(EDDY));
        self.chain.submit(by, Encryption::NAME, &agreed).unwrap();
    }

    pub(super) fn knows_no_mailbox(&self) {
        other_encryption::knows_none(&self.encryption());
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
        let gone = |holder: &u64| (*holder, self.chain.departures(*holder));
        row.holders = holders.iter().map(gone).collect();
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
        self.chain.depart(account);
    }

    /// Whoever takes part in a mailbox's conversation, and whoever does no more, as whoever keeps it was told.
    pub(super) fn follows(&self) -> Vec<(String, AccountNumber, bool)> {
        let told = took(&self.chain, Board::NAME).into_iter();
        let told = told.map(|op| match op {
            ToConversations::Changed { resource, news } => match news {
                News::Joined(account) => (resource.id, account, true),
                News::Left(account) => (resource.id, account, false),
                News::Access => panic!("who reads and writes there follows from who takes part"),
            },
            other => panic!("email sends no {other:?}"),
        });
        told.collect()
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
