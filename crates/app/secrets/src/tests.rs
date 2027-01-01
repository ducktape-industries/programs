//! secrets on a chain of its own: identity answers from the device groups a test sets, halo from its
//! slots, and the notifications role is seated for real. This file holds what an owner does to a
//! secret itself and to whom they offer it; its modules hold the keys, the copies and the rest.
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::{
    Book, Env, Error, ExecCtx, IdentityAnswers, MockChain, MockHost, Origin, Program, ProgramId,
    QueryCtx, code,
};
use abi::open::Open;
use identity_contract::{AccountLeaf, AccountMlsKey, DeviceGroup};
use identity_role::mock::Profiles as _;
use identity_role::{Account, Card, Category, Control, Kind, Known, Life, Profile, Reference};
use subscriptions_trait::{Announced, Hears, Place};

use crate::*;

mod copies;
mod guards;
mod keys;
mod standing;
mod told;
mod vault;

const ALICE: u64 = 31;
const BOB: u64 = 32;
const CAROL: u64 = 33;
const STRANGER: u64 = 34;
/// An agent that signs with no key of its own.
const AGENT: u64 = 35;
const PEOPLE: [u64; 5] = [ALICE, BOB, CAROL, STRANGER, AGENT];
const NOTICES: &str = "notices";
const HEARS: &str = "hears";
const APPROVALS: &str = "asks";

type AccountKey = [u8; 32];

#[derive(Default)]
struct Groups {
    keys: BTreeMap<u64, AccountMlsKey>,
    /// Each key that left: its account, its generation and the height.
    left: Vec<(u64, u64, u64)>,
}

/// identity as secrets asks it: device groups a test sets, and the rest as its contract's mock.
struct Devices {
    groups: RefCell<Groups>,
    rest: Rc<dyn IdentityAnswers>,
}

impl Devices {
    fn answered(&self, asked: identity_contract::Query) -> Option<identity_contract::Reply> {
        use identity_contract::{Query as Q, Reply as R};
        let groups = self.groups.borrow();
        let group = |account: &u64| {
            let key = groups.keys.get(account)?;
            Some(DeviceGroup {
                generation: key.generation,
                group_id: Vec::new(),
                epoch: 0,
                leaves: Vec::new(),
                behind: false,
                account_key: Some(key.clone()),
            })
        };
        let leaf = |account: &u64| {
            let key = groups.keys.get(account)?;
            Some(AccountLeaf {
                generation: key.generation,
                epoch: 0,
                behind: false,
                mls_signature_key: (!key.retired).then_some(key.mls_signature_key),
                acts: false,
            })
        };
        let last_left = |(account, generation): &(u64, u64)| {
            let left = groups.left.iter();
            let opened_it = left.filter(|left| (left.0 == *account) & (left.1 >= *generation));
            opened_it.map(|left| left.2).max()
        };
        let of_ours = |program: &ProgramId| assert_eq!(*program, ProgramId::from(PROGRAM));
        let account = |number| Account {
            number,
            card: Card {
                name: format!("account {number}"),
                avatar: None,
                bio: None,
                updated_at: 0,
            },
            control: match number {
                AGENT => Control::Program {
                    manager: ALICE,
                    category: Category::Agent,
                    life: Life::Active { keys: Vec::new() },
                    script: None,
                },
                _ => identity_role::mock::user(number),
            },
        };
        match asked {
            Q::Who { are } => match are.as_slice() {
                [Reference::Account(number)] if PEOPLE.contains(number) => {
                    let known = Known::of(&account(*number));
                    Some(R::Known(vec![Some(Open::of(&known))]))
                }
                _ => None,
            },
            Q::DeviceGroup { program, account } => {
                of_ours(&program);
                Some(R::DeviceGroup(group(&account)))
            }
            Q::AccountLeaves {
                program, accounts, ..
            } => {
                of_ours(&program);
                Some(R::AccountLeaves(accounts.iter().map(leaf).collect()))
            }
            Q::LastLeft { program, keys } => {
                of_ours(&program);
                Some(R::LastLeft(keys.iter().map(last_left).collect()))
            }
            _ => None,
        }
    }
}

impl IdentityAnswers for Devices {
    fn answer(
        &self,
        book: &Book,
        crosspond: Option<&ProgramId>,
        request: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let asked: Result<identity_contract::Query, _> = abi::decode(request);
        match asked.ok().and_then(|asked| self.answered(asked)) {
            Some(answer) => Ok(abi::encode(&answer)),
            None => self.rest.answer(book, crosspond, request),
        }
    }
}

thread_local! {
    /// The secrets slots halo has: each node, with its slot's number.
    static SLOTS: RefCell<BTreeMap<Vec<u8>, u64>> = const { RefCell::new(BTreeMap::new()) };
    /// What the programs that only listen here were sent.
    static SENT: RefCell<Vec<Sent>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Debug, PartialEq)]
enum Sent {
    Subscribed(Place, Hears),
    Awaits(awaits_role::Op),
}

struct FakeHalo;

impl Program for FakeHalo {
    const NAME: &'static str = halo_contract::PROGRAM;
    type Op = halo_contract::Op;
    type Query = halo_contract::Query;
    type Reply = halo_contract::Reply;

    fn execute(_: &ExecCtx, op: halo_contract::Op) -> Result<(), Error> {
        if let halo_contract::Op::Unplace { id } = op {
            SLOTS.with_borrow_mut(|slots| slots.retain(|_, slot| *slot != id));
        }
        Ok(())
    }

    fn query(_: &QueryCtx, query: halo_contract::Query) -> Result<halo_contract::Reply, Error> {
        use halo_contract::{Query as Q, Reply as R};
        match query {
            Q::PlacedSlot { node, program } => {
                let id = SLOTS.with_borrow(|slots| slots.get(&node).copied());
                Ok(R::PlacedSlot(id.map(|id| halo_contract::Slot {
                    id,
                    node,
                    program,
                    folder: None,
                    by: 0,
                    since: 0,
                })))
            }
            Q::Nodes { .. } => {
                let nodes = SLOTS.with_borrow(|slots| slots.keys().cloned().collect::<Vec<_>>());
                let listed = |key| halo_contract::Node {
                    key,
                    owner: Some(ALICE),
                    asks: None,
                    since: 0,
                };
                Ok(R::Nodes {
                    height: 0,
                    nodes: nodes.into_iter().chain([vec![9; 32]]).map(listed).collect(),
                    next: None,
                })
            }
            other => panic!("{other:?}"),
        }
    }
}

/// The awaits role as a program that only listens: what it is sent, the test reads.
struct Awaits;

impl Program for Awaits {
    const NAME: &'static str = "awaits";
    type Op = awaits_role::Op;
    type Query = ();
    type Reply = ();

    fn execute(_: &ExecCtx, op: awaits_role::Op) -> Result<(), Error> {
        SENT.with_borrow_mut(|sent| sent.push(Sent::Awaits(op)));
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

/// The subscriptions role, which notes who asks to hear what.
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

    fn subscribe(_: &ExecCtx, at: Place, hears: Hears) -> Result<(), Error> {
        SENT.with_borrow_mut(|sent| sent.push(Sent::Subscribed(at, hears)));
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

fn sent() -> Vec<Sent> {
    SENT.with_borrow_mut(std::mem::take)
}

struct World {
    chain: MockChain,
    devices: Rc<Devices>,
}

fn account_key(account: u64, generation: u64) -> AccountKey {
    let mut key = [generation as u8; 32];
    key[0] = account as u8;
    key
}

fn signature(key: &AccountKey, statement: &[u8]) -> Vec<u8> {
    [key.as_slice(), statement].concat()
}

impl World {
    fn new() -> World {
        SLOTS.with_borrow_mut(BTreeMap::clear);
        sent();
        let roles = MockHost::roles_with(notifications_trait::NAME, NOTICES);
        let roles = MockHost::roles_and(roles, subscriptions_trait::NAME, HEARS);
        let roles = MockHost::roles_and(roles, abi::role::APPROVALS, APPROVALS);
        let mut chain = MockChain::founded(roles);
        chain.seat::<attribution::Attribution>(NOTICES);
        chain.seat::<Heard>(HEARS);
        let awaits = MockHost::role(abi::role::AWAITS);
        chain.seat::<Awaits>(awaits.clone());
        chain.seat::<FakeHalo>(halo_contract::PROGRAM);
        chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
        chain.seat::<Secrets>(PROGRAM);
        let programs = [
            &awaits,
            NOTICES,
            HEARS,
            halo_contract::PROGRAM,
            scheduler::PROGRAM,
            PROGRAM,
        ];
        for (at, program) in programs.into_iter().enumerate() {
            chain.register(program, 900 + at as u64);
        }
        identity_role::mock::answer_identity(&chain);
        for account in [ALICE, BOB, CAROL] {
            chain.profile(Profile {
                number: account,
                name: format!("account {account}"),
                kind: Kind::User,
            });
        }
        for account in PEOPLE {
            chain.hold(account.to_be_bytes(), account);
        }
        let devices = Rc::new(Devices {
            groups: RefCell::default(),
            rest: chain.identity_answers().unwrap(),
        });
        chain.answer_identity_with(devices.clone());
        chain.host(PROGRAM).borrow_mut().verifier =
            Some(Box::new(|_, key, namespace, statement, signed| {
                let key: Result<&AccountKey, _> = key.try_into();
                let is_its = key.is_ok_and(|key| signature(key, statement) == signed);
                is_its & (namespace == KEY_NAMESPACE)
            }));
        chain.at(10, 1_800_000_000_000);
        World { chain, devices }
    }

    fn env(&self) -> Env {
        self.chain.env(PROGRAM)
    }

    /// A run of secrets' own, to write a row as an earlier version did.
    fn run(&self) -> ExecCtx {
        self.chain.host(PROGRAM).exec(self.env())
    }

    fn read(&self) -> QueryCtx {
        self.chain.host(PROGRAM).query(self.env())
    }

    fn send(&self, account: u64, op: Op) -> Result<(), Error> {
        self.signed(&account.to_be_bytes(), op)
    }

    fn signed(&self, key: &[u8], op: Op) -> Result<(), Error> {
        let signed = Origin::Signed(key.to_vec());
        self.chain.submit(signed, PROGRAM, &op).map(drop)
    }

    fn ask(&self, query: Query) -> Reply {
        self.chain.query(PROGRAM, &query).unwrap()
    }

    fn blocks(&self, many: u64) {
        let Env { height, time, .. } = self.env();
        self.chain.at(height + many, time + many * 1000);
    }

    /// Ends the next block too, as which what is booked for it runs.
    fn next_block_ends(&self) {
        self.blocks(2);
    }

    fn create(&self, account: u64, name: &str) -> Result<(), Error> {
        let create = Op::Create {
            name: name.into(),
            kind: SecretKind::Value,
            label: format!("label of {name}"),
            access: Access::default(),
        };
        self.send(account, create)
    }

    fn offer(&self, name: &str, accounts: &[u64]) {
        self.send(ALICE, offer(name, accounts.to_vec())).unwrap();
    }

    fn withdraw(&self, name: &str, account: u64) {
        let withdraw = Op::Withdraw {
            name: name.into(),
            accounts: vec![account],
        };
        self.send(ALICE, withdraw).unwrap();
    }

    /// The account's devices share a key made in `generation`, which copies are not sealed to yet.
    fn founds(&self, account: u64, generation: u64) {
        let key = AccountMlsKey {
            generation,
            epoch: 0,
            mls_signature_key: account_key(account, generation),
            sealed: Vec::new(),
            retired: false,
        };
        self.devices.groups.borrow_mut().keys.insert(account, key);
    }

    fn set_key(&self, account: u64, generation: u64) -> Op {
        let account_key = account_key(account, generation);
        let public = vec![account as u8; SEALING_KEY];
        let statement = key_statement(&self.env().chain_id, PROGRAM, account, &public);
        Op::SetKey {
            account_key,
            signature: signature(&account_key, &statement),
            public,
        }
    }

    /// The account's devices share a key made in `generation`, and copies may be sealed to it.
    fn keyed(&self, account: u64, generation: u64) {
        self.founds(account, generation);
        self.send(account, self.set_key(account, generation))
            .unwrap();
    }

    /// A device that could open the account's key of `generation` leaves now.
    fn leaves(&self, account: u64, generation: u64) {
        let height = self.env().height;
        let mut groups = self.devices.groups.borrow_mut();
        groups.left.push((account, generation, height));
        if let Some(key) = groups.keys.get_mut(&account) {
            key.retired |= key.generation == generation;
        }
    }

    /// A copy for `reader` under its key of `generation`, put as a blob that tells `what` it holds.
    fn copy(&self, reader: u64, generation: u64, what: &str) -> SealedCopy {
        let body = format!("{what} for {reader} under {generation}").into_bytes();
        SealedCopy {
            reader,
            account_key: account_key(reader, generation),
            blob: self.chain.put_blob(COPY_KIND, body).unwrap(),
        }
    }

    /// Puts a value with a copy for each reader's first key, and ends the putter's own hold.
    fn put(&self, name: &str, over: Option<u64>, readers: &[u64], what: &str) -> Vec<SealedCopy> {
        let copies: Vec<_> = (readers.iter())
            .map(|reader| self.copy(*reader, 1, what))
            .collect();
        let put = Op::Put {
            name: name.into(),
            over,
            copies: copies.clone(),
        };
        self.send(ALICE, put).unwrap();
        for copy in &copies {
            self.chain.end_custody_as_its_putter_does(&copy.blob);
        }
        copies
    }

    fn hand(&self, by: u64, name: &str, value: u64, copy: SealedCopy) -> Result<(), Error> {
        let hand = Op::Hand {
            owner: ALICE,
            name: name.into(),
            value,
            copies: vec![copy],
        };
        self.send(by, hand)
    }

    fn standing(&self, name: &str) -> Standing {
        let asked = Query::Standing {
            owner: ALICE,
            name: name.into(),
            page: page(),
        };
        match self.ask(asked) {
            Reply::Standing(standing) => standing.expect("the secret is there"),
            other => panic!("{other:?}"),
        }
    }

    fn kept(&self, name: &str, reader: u64) -> Option<KeptCopy> {
        let asked = Query::Copy {
            owner: ALICE,
            name: name.into(),
            reader,
        };
        match self.ask(asked) {
            Reply::Copy(copy) => copy,
            other => panic!("{other:?}"),
        }
    }

    fn may_read(&self, name: &str, account: u64) -> bool {
        let asked = Query::MayRead {
            owner: ALICE,
            name: name.into(),
            account,
        };
        self.ask(asked) == Reply::MayRead(true)
    }
}

fn page() -> PageRequest {
    PageRequest::first(10)
}

fn offer(name: &str, accounts: Vec<u64>) -> Op {
    Op::Offer {
        name: name.into(),
        accounts,
    }
}

fn secret(world: &World, owner: u64, name: &str) -> Option<SecretRow> {
    let name = name.to_owned();
    match world.ask(Query::Ref { owner, name }) {
        Reply::Ref(row) => row,
        other => panic!("{other:?}"),
    }
}

fn names(world: &World, owner: u64) -> Vec<String> {
    match world.ask(Query::Refs {
        owner,
        page: page(),
    }) {
        Reply::Refs(listed) => listed.items.into_iter().map(|row| row.name).collect(),
        other => panic!("{other:?}"),
    }
}

fn offered(world: &World, account: u64) -> Vec<String> {
    match world.ask(Query::Offered {
        account,
        page: page(),
    }) {
        Reply::Offered(listed) => listed.items.into_iter().map(|row| row.name).collect(),
        other => panic!("{other:?}"),
    }
}

fn offered_to(world: &World, name: &str) -> Vec<u64> {
    let asked = Query::OfferedTo {
        owner: ALICE,
        name: name.into(),
        page: page(),
    };
    match world.ask(asked) {
        Reply::OfferedTo(listed) => listed.items,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_secret_is_made_under_its_senders_own_name_and_a_second_of_the_same_name_is_refused() {
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    world.create(BOB, "deploy").unwrap();
    let again = world.create(ALICE, "deploy").unwrap_err();
    assert_eq!(again.code, code::ALREADY_EXISTS);
    let row = secret(&world, ALICE, "deploy").unwrap();
    assert_eq!(row.kind, SecretKind::Value);
    assert_eq!(row.access, Access::default());
    assert_eq!(row.created, 1_800_000_000_000);
    assert_eq!(names(&world, ALICE), ["deploy"]);
    assert_eq!(names(&world, BOB), ["deploy"]);
}

#[test]
fn a_blank_name_a_key_and_any_policy_are_refused_and_change_nothing() {
    let world = World::new();
    let blank = world.create(ALICE, "").unwrap_err();
    assert_eq!(blank.code, code::INVALID_INPUT);
    let made = |kind, access| Op::Create {
        name: "signer".into(),
        kind,
        label: "a signer".into(),
        access,
    };
    let policies = [
        Access {
            read: Some(7),
            ..Access::default()
        },
        Access {
            sign: Some(7),
            ..Access::default()
        },
        Access {
            inject: Some(7),
            ..Access::default()
        },
    ];
    let key = made(SecretKind::Key(Algorithm::Ed25519), Access::default());
    let with_a_policy = policies.map(|access| made(SecretKind::Value, access));
    for unused in with_a_policy.into_iter().chain([key]) {
        let refused = world.send(ALICE, unused).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
    assert!(names(&world, ALICE).is_empty());
    world.create(ALICE, "deploy").unwrap();
    #[allow(deprecated)]
    for access in policies {
        let name = "deploy".to_owned();
        let refused = world
            .send(ALICE, Op::SetAccess { name, access })
            .unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
}

#[test]
fn a_policy_from_an_earlier_version_lets_nobody_read_and_its_owner_clears_it() {
    let world = World::new();
    let row = SecretRow {
        kind: SecretKind::Value,
        label: "Deploy".into(),
        access: Access {
            read: Some(7),
            ..Access::default()
        },
        created: 1,
    };
    let name = (ALICE, "deploy".to_owned());
    crate::state::SECRETS.put(&world.run(), &name, &row);
    assert!(!world.may_read("deploy", BOB));
    #[allow(deprecated)]
    let clear = Op::SetAccess {
        name: "deploy".into(),
        access: Access::default(),
    };
    let by_bob = world.send(BOB, clear.clone()).unwrap_err();
    assert_eq!(by_bob.code, code::NOT_FOUND);
    world.send(ALICE, clear).unwrap();
    let cleared = secret(&world, ALICE, "deploy").unwrap();
    assert_eq!(cleared.access, Access::default());
    assert_eq!(cleared.label, "Deploy");
}

#[test]
fn an_offer_lists_on_both_sides_and_a_remove_drops_it_from_both() {
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    world.create(ALICE, "signing").unwrap();
    world.offer("deploy", &[BOB, CAROL]);
    world.offer("signing", &[BOB]);
    let missing = world.send(BOB, offer("deploy", vec![CAROL])).unwrap_err();
    assert_eq!(missing.code, code::NOT_FOUND);
    let nobody = world.send(ALICE, offer("deploy", vec![77])).unwrap_err();
    assert_eq!(nobody.code, code::NOT_FOUND);
    world.offer("deploy", &[ALICE]);
    assert_eq!(offered_to(&world, "deploy"), [BOB, CAROL]);
    assert_eq!(offered(&world, BOB), ["deploy", "signing"]);
    let shared = Query::Shared {
        account: BOB,
        page: page(),
    };
    let Reply::Shared(shared) = world.ask(shared) else {
        panic!("Shared answers a page");
    };
    let labels: Vec<String> = (shared.items.into_iter())
        .map(|row| row.secret.label)
        .collect();
    assert_eq!(labels, ["label of deploy", "label of signing"]);
    assert!(world.may_read("deploy", ALICE) & world.may_read("deploy", BOB));
    assert!(!world.may_read("deploy", STRANGER));
    world.withdraw("signing", BOB);
    let name = "deploy".to_owned();
    world.send(ALICE, Op::Remove { name }).unwrap();
    assert!(offered(&world, BOB).is_empty());
    assert!(offered(&world, CAROL).is_empty());
    assert!(offered_to(&world, "deploy").is_empty());
    assert!(!world.may_read("deploy", ALICE));
    assert_eq!(secret(&world, ALICE, "deploy"), None);
    assert_eq!(names(&world, ALICE), ["signing"]);
}

#[test]
fn whoever_signs_an_offer_or_a_withdrawal_reads_which_accounts_it_names() {
    let accounts = vec![BOB, CAROL];
    let withdraw = Op::Withdraw {
        name: "deploy".into(),
        accounts: accounts.clone(),
    };
    for op in [offer("deploy", accounts), withdraw] {
        let named = [BOB, CAROL].map(describe::Value::Account).to_vec();
        let fields = [describe::field("accounts", describe::Value::List(named))];
        assert_eq!(crate::describe(&op).fields, fields);
    }
}

#[test]
#[allow(deprecated)]
fn what_an_older_app_sends_a_vault_is_refused_saying_what_does_it_now() {
    let world = World::new();
    world.create(ALICE, "deploy").unwrap();
    let node = vec![1; 32];
    let store = Op::Store {
        name: "deploy".into(),
        node: node.clone(),
        sealed: b"sealed".to_vec(),
    };
    let lost = Op::LostValues { values: Vec::new() };
    let deleted = Op::Deleted {
        node: node.clone(),
        values: Vec::new(),
    };
    let moved = Op::Moved {
        owner: ALICE,
        name: "deploy".into(),
        value: 1,
        copies: Vec::new(),
    };
    for op in [store, lost, deleted, moved] {
        let refused = world.send(ALICE, op).unwrap_err();
        assert!(refused.message.contains("ducktape-sealed secret put"));
    }
    let ask = Op::Ask {
        owner: ALICE,
        name: "deploy".into(),
        to: To::Device { recipient: [0; 32] },
        why: For::Deliver,
    };
    let refused = world.send(ALICE, ask).unwrap_err();
    assert!(refused.message.contains("ducktape-sealed secret get"));
    let page = page();
    let values = Query::Values {
        node: node.clone(),
        page: page.clone(),
    };
    let sealed = Query::Sealed {
        node: node.clone(),
        page: page.clone(),
    };
    let deleting = Query::Deleting { node, page };
    for query in [Query::Vault, values, sealed, deleting] {
        let refused: Result<Reply, Error> = world.chain.query(PROGRAM, &query);
        assert_eq!(refused.unwrap_err().code, code::INVALID_INPUT);
    }
}
