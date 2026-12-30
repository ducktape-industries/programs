//! encryption on a chain of its own: a program at the role `mls` answers which key each account has, as a
//! test sets it, and one that keeps boxes says who opens each by the trait. This file holds that world.
use std::cell::RefCell;
use std::collections::BTreeMap;

use ::program::within::Sealed as Within;
use ::program::{Env, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx, code};
use encryption_contract::chain::{Encryption as Keeps, bring_over, check};
use encryption_contract::in_thing;
use identity_contract::mock::Profiles as _;
use identity_contract::{Kind, Profile};
use mls_contract::{ACCOUNT_KEY_KIND, AccountKey, AccountKeyMoved, MOST_ASKED, Stand};
use subscriber_trait::Announcement;
use subscriptions_trait::{Announced, Hears, Place};

use crate::*;

mod keys;
mod openers;
mod owing;
mod standing;

const ALICE: u64 = 31;
const BOB: u64 = 32;
const CAROL: u64 = 33;
const STRANGER: u64 = 34;
const BOXES: &str = "boxes";
const HEARS: &str = "hears";
const KEYRING: &str = "keyring";

/// An account's own key: its newest version, and the highest one that a key has left it since.
#[derive(Clone, Copy, Debug, Default)]
struct Own {
    newest: u32,
    left: u32,
}

thread_local! {
    static OWN: RefCell<BTreeMap<u64, Own>> = const { RefCell::new(BTreeMap::new()) };
}

/// The program at the role `mls`, of which encryption asks two things.
struct Keyring;

impl Program for Keyring {
    const NAME: &'static str = KEYRING;
    type Op = ();
    type Query = mls_contract::Query;
    type Reply = mls_contract::Reply;

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, asked: mls_contract::Query) -> Result<mls_contract::Reply, Error> {
        use mls_contract::{Query as Q, Reply as R};
        let own = |account: &u64| OWN.with_borrow(|all| all.get(account).copied());
        Ok(match asked {
            Q::Keys { accounts } => {
                assert!(accounts.len() <= MOST_ASKED);
                let key = |account: &u64| {
                    let live = own(account).filter(|own| own.newest > own.left)?;
                    Some(AccountKey {
                        version: live.newest,
                        scheme: SCHEME.into(),
                        public: vec![*account as u8; PUBLIC],
                    })
                };
                R::Keys(accounts.iter().map(key).collect())
            }
            Q::Stand { keys } => {
                assert!(keys.len() <= MOST_ASKED);
                let stand = |(account, version): &(u64, u32)| match own(account) {
                    Some(own) if (*version > own.left) & (*version == own.newest) => Stand::Live,
                    Some(own) if (*version > own.left) & (*version < own.newest) => Stand::Replaced,
                    _ => Stand::Left,
                };
                R::Stand(keys.iter().map(stand).collect())
            }
            other => panic!("encryption does not ask {other:?}"),
        })
    }
}

#[derive(Clone, Debug, borsh::BorshSerialize, borsh::BorshDeserialize, borsh::BorshSchema)]
enum BoxOp {
    Make(String, Vec<u64>),
    Change(String, Vec<u64>, Vec<u64>),
    OpenedBy(String, Vec<u64>),
    Keep(String, Sealed),
}

/// A program that keeps encrypted boxes.
struct Boxes;

impl Keeps for Boxes {}

impl Program for Boxes {
    const NAME: &'static str = BOXES;
    type Op = BoxOp;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: BoxOp) -> Result<(), Error> {
        let named = |id: &str| Resource::new(&ctx.env().program, "box", id);
        match op {
            BoxOp::Make(id, openers) => Boxes.create_key(ctx, &named(&id), openers),
            BoxOp::Change(id, joined, left) => Boxes.change_openers(ctx, &named(&id), joined, left),
            BoxOp::OpenedBy(id, openers) => bring_over(&Boxes, ctx, &named(&id), openers),
            BoxOp::Keep(id, sealed) => check(ctx, &in_thing(&named(&id), "a letter"), &sealed),
        }
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

/// The subscriptions role, which takes every subscription.
struct Heard;

impl Program for Heard {
    const NAME: &'static str = HEARS;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Heard: subscriptions_trait));

    fn execute(_: &ExecCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl subscriptions_trait::Subscriptions for Heard {
    fn announce(_: &ExecCtx, _: Announced, _: Option<Vec<u64>>) -> Result<(), Error> {
        Ok(())
    }

    fn subscribe(_: &ExecCtx, _: Place, _: Hears) -> Result<(), Error> {
        Ok(())
    }

    fn unsubscribe(_: &ExecCtx, _: Place) -> Result<(), Error> {
        Ok(())
    }

    fn is_heard(_: &QueryCtx, _: String, _: Option<ProgramId>) -> Result<bool, Error> {
        Ok(false)
    }

    subscriptions_trait::nobody_did_anything!();
}

struct World {
    chain: MockChain,
}

fn signed(account: u64) -> Origin {
    Origin::Signed(account.to_be_bytes().to_vec())
}

fn page() -> PageRequest {
    PageRequest::first(50)
}

fn the(id: &str) -> Resource {
    Resource::new(BOXES, "box", id)
}

fn copy(account: u64, under: u32) -> KeyCopy {
    KeyCopy {
        account,
        under,
        sealed: vec![account as u8; COPY],
    }
}

fn copies(accounts: &[u64]) -> Vec<KeyCopy> {
    accounts.iter().map(|account| copy(*account, 1)).collect()
}

fn public(of: u8) -> Public {
    Public {
        scheme: SCHEME.into(),
        key: vec![of; PUBLIC],
    }
}

fn next_key(id: &str, over: Option<u32>, copies: Vec<KeyCopy>) -> Op {
    Op::NewKey {
        thing: the(id),
        over,
        public: public(over.unwrap_or(0) as u8 + 1),
        copies,
        back: None,
    }
}

fn with_back(op: Op) -> Op {
    match op {
        Op::NewKey {
            thing,
            over,
            public,
            copies,
            ..
        } => Op::NewKey {
            thing,
            over,
            public,
            copies,
            back: Some(vec![1; UNDER_A_KEY]),
        },
        other => other,
    }
}

fn sealed(version: u32) -> Sealed {
    Sealed {
        version,
        bytes: vec![1; UNDER_A_KEY],
    }
}

fn refused<T: std::fmt::Debug>(sent: Result<T, Error>) -> String {
    sent.unwrap_err().code
}

impl World {
    fn new() -> World {
        OWN.with_borrow_mut(BTreeMap::clear);
        let roles = MockHost::roles_with(ROLE, PROGRAM);
        let roles = MockHost::roles_and(roles, subscriptions_trait::NAME, HEARS);
        let roles = MockHost::roles_and(roles, mls_contract::ROLE, KEYRING);
        let mut chain = MockChain::founded(roles);
        chain.seat::<Heard>(HEARS);
        chain.seat::<Keyring>(KEYRING);
        chain.seat::<Boxes>(BOXES);
        chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        chain.seat::<Encryption>(PROGRAM);
        let programs = [HEARS, KEYRING, BOXES, scheduler::PROGRAM, PROGRAM];
        for (at, program) in programs.into_iter().enumerate() {
            chain.register(program, 900 + at as u64);
        }
        identity_contract::mock::answer_identity(&chain);
        for account in [ALICE, BOB, CAROL, STRANGER] {
            chain.profile(Profile {
                number: account,
                name: format!("account {account}"),
                kind: Kind::User,
            });
            chain.hold(account.to_be_bytes(), account);
        }
        chain.at(10, 1_800_000_000_000);
        World { chain }
    }

    fn with_a_box() -> World {
        let world = World::new();
        for account in [ALICE, BOB, CAROL] {
            world.keyed(account, 1);
        }
        world.has("mail", &[ALICE, BOB]);
        world
    }

    fn with_a_key() -> World {
        let world = World::with_a_box();
        world.first_key("mail", &[ALICE, BOB]);
        world
    }

    fn env(&self) -> Env {
        self.chain.env(PROGRAM)
    }

    fn blocks(&self, many: u64) {
        for _ in 0..many {
            let Env { height, time, .. } = self.env();
            self.chain.at(height + 1, time + 1000);
        }
    }

    fn send(&self, account: u64, op: Op) -> Result<(), Error> {
        self.chain.submit(signed(account), PROGRAM, &op).map(drop)
    }

    fn ask(&self, account: u64, query: Query) -> Result<Reply, Error> {
        self.chain.query_as(signed(account), PROGRAM, &query)
    }

    fn boxes(&self, op: BoxOp) -> Result<(), Error> {
        self.chain.submit(signed(ALICE), BOXES, &op).map(drop)
    }

    fn has(&self, id: &str, openers: &[u64]) {
        let make = BoxOp::Make(id.into(), openers.to_vec());
        self.boxes(make).unwrap();
    }

    fn change(&self, id: &str, joined: &[u64], left: &[u64]) {
        let change = BoxOp::Change(id.into(), joined.to_vec(), left.to_vec());
        self.boxes(change).unwrap();
    }

    fn keeps(&self, id: &str, version: u32) -> Result<(), Error> {
        self.boxes(BoxOp::Keep(id.into(), sealed(version)))
    }

    fn keyed(&self, account: u64, newest: u32) {
        OWN.with_borrow_mut(|all| all.entry(account).or_default().newest = newest);
        self.moved(account);
    }

    fn loses_a_device(&self, account: u64) {
        OWN.with_borrow_mut(|all| {
            let own = all.entry(account).or_default();
            own.left = own.newest;
        });
        self.moved(account);
    }

    fn moved(&self, account: u64) {
        self.announced(HEARS, KEYRING, account).unwrap();
        self.blocks(2);
    }

    fn announced(&self, by: &str, of: &str, account: u64) -> Result<(), Error> {
        let moved = AccountKeyMoved {
            account,
            version: None,
            left: None,
        };
        let heard = subscriber_trait::Op::Heard(Announcement {
            n: 1,
            addresses: vec![ducklink::path(of, &[&account.to_string()]).unwrap()],
            kind: ACCOUNT_KEY_KIND.into(),
            by: None,
            height: 1,
            text: String::new(),
            settles: false,
            asks: false,
            closed: false,
            related: Vec::new(),
            event: abi::encode(&moved),
        });
        let role = Origin::Program(by.into());
        let sent = Within::of::<subscriber_trait::Op>(&heard);
        self.chain.submit(role, PROGRAM, &sent).map(drop)
    }

    fn first_key(&self, id: &str, accounts: &[u64]) {
        let first = next_key(id, None, copies(accounts));
        self.send(accounts[0], first).unwrap();
    }

    fn copied(&self, by: u64, id: &str, version: u32, copies: Vec<KeyCopy>) -> Result<(), Error> {
        let brought = Op::Copies {
            thing: the(id),
            version,
            copies,
            back: None,
        };
        self.send(by, brought)
    }

    fn failed(&self, account: u64, id: &str, version: u32) {
        let thing = the(id);
        self.send(account, Op::CopyFailed { thing, version })
            .unwrap();
    }

    fn key(&self, id: &str) -> Option<Key> {
        match self.ask(STRANGER, Query::Key { thing: the(id) }).unwrap() {
            Reply::Key(key) => key,
            other => panic!("{other:?}"),
        }
    }

    fn stands(&self, id: &str) -> (u32, bool) {
        let key = self.key(id).unwrap();
        (key.version, key.is_current)
    }

    fn owed(&self, account: u64) -> Vec<(String, Option<u32>, Work)> {
        match self.ask(account, Query::Owed { page: page() }).unwrap() {
            Reply::Owed(owed) => (owed.items.into_iter())
                .map(|owed| (owed.thing.id, owed.newest, owed.work))
                .collect(),
            other => panic!("{other:?}"),
        }
    }

    fn work(&self, account: u64, id: &str) -> Option<Work> {
        let owed = self.owed(account).into_iter();
        owed.filter(|(of, ..)| of == id)
            .map(|(_, _, work)| work)
            .next()
    }

    fn versions(&self, account: u64, id: &str) -> Result<Vec<Version>, Error> {
        let asked = Query::Versions {
            thing: the(id),
            page: page(),
        };
        match self.ask(account, asked)? {
            Reply::Versions(versions) => Ok(versions.items),
            other => panic!("{other:?}"),
        }
    }

    fn states(&self, by: u64, id: &str) -> Vec<(u64, CopyState)> {
        let asked = Query::Openers {
            thing: the(id),
            page: page(),
        };
        match self.ask(by, asked).unwrap() {
            Reply::Openers(Some(openers)) => (openers.items.into_iter())
                .map(|opener| (opener.account, opener.state))
                .collect(),
            other => panic!("{other:?}"),
        }
    }
}
