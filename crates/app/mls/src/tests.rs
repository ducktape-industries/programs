//! mls beside identity itself, subscriptions and the scheduler on one chain. Each device is an openmls
//! handset that sends real commits; a secret is words that say which it is, since the chain opens none.
use std::cell::RefCell;

use ::program::{
    AccountNumber, Blob, Env, Error, ExecCtx, MockChain, MockHost, Origin, Program, QueryCtx,
    Scheme, interface_code,
};
use mls_groups::place_at;
use mls_groups::testing::{Handset, MlsKeyPackage, Shared, bytes, handset};
use programs_role::mock::{ROSTERED, Rostered};

use crate::*;

mod devices;
mod groups;
mod guide;
mod kept;
mod lost;
mod sent;
mod told;

#[test]
fn answers_what_the_mls_role_is_asked() {
    conformance::answers::<mls_role::Contract, Mls>();
}

const LAPTOP: &[u8] = b"alice-laptop";
const PHONE: &[u8] = b"alice-phone";
const TABLET: &[u8] = b"alice-tablet";
const PAPER: &[u8] = b"alice-paper";
const BOBS: &[u8] = b"bob-laptop";
const COMPUTER: &[u8] = &[0xC0; 32];
const HARNESS: &str = "harness";
const LISTENER: &str = "listener";

thread_local! {
    static HEARD: RefCell<Vec<subscriptions::Announcement>> = const { RefCell::new(Vec::new()) };
}

/// Whoever subscribed to what mls announces.
struct Listener;

impl Program for Listener {
    const NAME: &'static str = LISTENER;
    type Op = subscriptions::Announcement;
    type Query = ();
    type Reply = ();

    fn execute(_: &ExecCtx, heard: subscriptions::Announcement) -> Result<(), Error> {
        HEARD.with_borrow_mut(|all| all.push(heard));
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

struct World {
    chain: MockChain,
    alice: AccountNumber,
    bob: AccountNumber,
}

/// A device of Alice's and the packages it offered.
struct Device {
    held: Handset,
    one_time: MlsKeyPackage,
    last_resort: MlsKeyPackage,
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

fn signature(namespace: &[u8], message: &[u8]) -> Vec<u8> {
    [namespace, message].concat()
}

fn lists_one_computer(_: Env, asked: &[u8]) -> Result<Vec<u8>, Error> {
    let node = match abi::decode(asked) {
        Ok(halo_contract::Query::Node { key }) if key == COMPUTER => Some(halo_contract::Node {
            key,
            owner: None,
            asks: None,
            since: 0,
        }),
        _ => None,
    };
    Ok(abi::encode(&halo_contract::Reply::Node(node)))
}

fn world() -> World {
    HEARD.take();
    let roles = MockHost::roles_with(subscriptions_trait::NAME, subscriptions::PROGRAM);
    let roles = roles
        .iter()
        .filter(|(role, _)| *role != abi::role::ACCESS)
        .map(|(role, program)| (role.to_owned(), program.clone()));
    let mut chain = MockChain::founded(roles.collect());
    chain.seat::<Rostered>("programs");
    chain.seat_awaiting::<identity::Identity>(identity::PROGRAM);
    chain.seat::<awaits::Awaits>(awaits::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<subscriptions::Subscriptions>(subscriptions::PROGRAM);
    chain.seat::<Listener>(LISTENER);
    chain.seat::<Mls>(PROGRAM);
    let halo = MockHost::role(abi::role::HALO);
    let mut host = chain.host(identity::PROGRAM).borrow_mut();
    host.verifier = Some(Box::new(|_, _, namespace, message, proof| {
        proof == signature(namespace, message)
    }));
    host.siblings
        .insert(halo.clone(), Box::new(lists_one_computer));
    drop(host);
    let code = Blob {
        kind: "program".into(),
        body: interface_code::<Mls>(),
    };
    let mut roster = chain.host("programs").borrow_mut();
    roster.blobs.insert(ROSTERED, code);
    drop(roster);
    let runs = [
        PROGRAM,
        LISTENER,
        HARNESS,
        halo.as_str(),
        subscriptions::PROGRAM,
        scheduler::PROGRAM,
        identity::PROGRAM,
    ];
    for program in runs {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        let register = abi::kernel::Ask::Identity(register);
        chain.kernel(identity::PROGRAM, register).unwrap();
    }
    let person = |key: &[u8], name: &str| -> AccountNumber {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        let made = chain.submit(signed(key), identity::PROGRAM, &create);
        abi::decode(&made.unwrap()).unwrap()
    };
    let (alice, bob) = (person(LAPTOP, "Alice"), person(BOBS, "Bob"));
    chain.init(PROGRAM, &()).unwrap();
    let listen = subscriptions::Op::Subscribe {
        address: ducklink::path(PROGRAM, &[]).unwrap(),
        deliver: Vec::new(),
    };
    let listener = Origin::Program(LISTENER.into());
    (chain.submit(listener, subscriptions::PROGRAM, &listen)).unwrap();
    let world = World { chain, alice, bob };
    world.blocks_go_by();
    world
}

impl World {
    fn blocks_go_by(&self) {
        let height = self.chain.env(PROGRAM).height;
        self.chain.at(height + 6, 0);
    }

    fn signs(&self, key: &[u8], op: &identity::Op) -> Vec<u8> {
        self.chain
            .submit(signed(key), identity::PROGRAM, op)
            .unwrap()
    }

    fn joins(&self, key: &[u8]) {
        let asked = identity::Query::Generation { key: key.to_vec() };
        let Ok(identity::Reply::Generation(generation)) =
            self.chain.query(identity::PROGRAM, &asked)
        else {
            panic!("identity answers a key's generation");
        };
        let admission = identity::Admission {
            network: b"net".to_vec(),
            scheme: Scheme::Ed25519,
            key: key.to_vec(),
            generation,
            account: self.alice,
            expires_at: u64::MAX,
        };
        let consent = identity::Consent {
            key: LAPTOP.to_vec(),
            account: self.alice,
            expires_at: u64::MAX,
            proof: signature(identity::CONSENT_NAMESPACE, &admission.preimage()),
        };
        let add = identity::Op::AddKey {
            scheme: Scheme::Ed25519,
            label: None,
            consent,
        };
        self.signs(key, &add);
    }

    fn is_lost(&self, key: &[u8]) {
        let remove = identity::Op::RemoveKey {
            account: self.alice,
            key: key.to_vec(),
        };
        self.signs(LAPTOP, &remove);
    }

    fn sends(&self, key: &[u8], op: &Op) -> Result<(), Error> {
        self.chain.submit(signed(key), PROGRAM, op).map(drop)
    }

    #[track_caller]
    fn refuses(&self, key: &[u8], op: &Op, why: &str) {
        let refused = self.sends(key, op).unwrap_err();
        assert!(refused.message.contains(why), "{}", refused.message);
    }

    /// A key on Alice's account whose app was installed just now, and has offered itself.
    fn installs(&self, key: &[u8]) -> Device {
        let device = with_an_app(self.alice, key);
        self.sends(key, &offer(&device)).unwrap();
        device
    }

    fn installs_on_a_new(&self, key: &[u8]) -> Device {
        self.joins(key);
        self.installs(key)
    }

    /// The same app offers itself once more, by packages it just made.
    fn offers_again(&self, device: &mut Device) {
        device.one_time = device.held.key_package();
        device.last_resort = device.held.key_package();
        self.sends(&device.held.key, &offer(device)).unwrap();
    }

    #[track_caller]
    fn founds(&self, by: &mut Device, generation: u64, key: NextKey) {
        by.held.found(&place_at(&place(self.alice), generation));
        let found = Op::Found { generation, key };
        self.sends(&by.held.key, &found).unwrap();
    }

    /// `by` commits, and each device it adds joins by the welcome.
    #[track_caller]
    fn commits(&self, by: &mut Device, out: &[u32], add: &mut [&mut Device], key: Carried) {
        let seats = self.seats();
        let packages: Vec<&MlsKeyPackage> = add.iter().map(|added| &added.one_time).collect();
        let commit = commit(by, out, &packages, key);
        self.sends(&by.held.key, &commit).unwrap();
        by.held.merge();
        for added in add {
            let asked = Query::Welcome {
                account: self.alice,
                generation: seats.generation,
                epoch: seats.epoch,
            };
            let Reply::Welcome(Some(welcome)) = self.ask(asked) else {
                panic!("a commit that adds keeps its welcome");
            };
            added.held.join(&welcome);
        }
    }

    /// A laptop that founded Alice's group with version 1, and a phone it let in.
    fn laptop_and_phone(&self) -> (Device, Device) {
        let mut laptop = self.installs(LAPTOP);
        self.founds(&mut laptop, 0, next(1, None));
        let mut phone = self.installs_on_a_new(PHONE);
        self.commits(&mut laptop, &[], &mut [&mut phone], same(1));
        (laptop, phone)
    }

    fn ask(&self, asked: Query) -> Reply {
        self.chain.query(PROGRAM, &asked).unwrap()
    }

    fn group(&self) -> KeyGroup {
        let account = self.alice;
        match self.ask(Query::Group { account }) {
            Reply::Group(group) => group,
            other => panic!("{other:?}"),
        }
    }

    fn seats(&self) -> Seats {
        self.group().seats.expect("Alice's group stands")
    }

    /// The devices in the group, each with whether its leaf counts.
    fn leaves(&self) -> Vec<Option<(Vec<u8>, bool)>> {
        let leaves = self.seats().leaves.into_iter();
        leaves
            .map(|leaf| leaf.map(|leaf| (leaf.device, leaf.counts)))
            .collect()
    }

    fn key(&self) -> Option<u32> {
        let accounts = vec![self.bob, self.alice];
        let Reply::Keys(keys) = self.ask(Query::Keys { accounts }) else {
            panic!("Keys answers keys");
        };
        let [None, alices] = keys.as_slice() else {
            panic!("Bob has no key");
        };
        alices.as_ref().map(|kept| {
            assert_eq!(*kept, key(kept.version));
            kept.version
        })
    }

    fn stands(&self, versions: &[u32]) -> Vec<Stand> {
        let keys = versions.iter().map(|version| (self.alice, *version));
        match self.ask(Query::Stand {
            keys: keys.collect(),
        }) {
            Reply::Stand(stands) => stands,
            other => panic!("{other:?}"),
        }
    }

    fn at_epoch(&self, generation: u64, epoch: u64) -> Vec<SealedSecret> {
        let asked = Query::AtEpoch {
            account: self.alice,
            generation,
            epoch,
        };
        match self.ask(asked) {
            Reply::AtEpoch(rows) => rows,
            other => panic!("{other:?}"),
        }
    }

    fn versions(&self, page: PageRequest) -> PageResponse<Version> {
        let account = self.alice;
        match self.ask(Query::Versions { account, page }) {
            Reply::Versions(page) => page,
            other => panic!("{other:?}"),
        }
    }
}

fn with_an_app(account: AccountNumber, key: &[u8]) -> Device {
    let in_net = |place: &str| abi::encode(&(b"net".to_vec(), place.to_owned()));
    let held = handset(
        &Shared::default(),
        PROGRAM,
        b"net",
        in_net,
        account,
        key.to_vec(),
    );
    Device {
        one_time: held.key_package(),
        last_resort: held.key_package(),
        held,
    }
}

fn offer(device: &Device) -> Op {
    Op::Offer {
        last_resort: bytes(&device.last_resort),
        key_packages: vec![bytes(&device.one_time)],
    }
}

fn commit(by: &mut Device, out: &[u32], add: &[&MlsKeyPackage], key: Carried) -> Op {
    let (commit, welcome) = match add {
        [] => (by.held.remove(out), None),
        add => {
            let packages = add.iter().map(|package| (*package).clone());
            let (commit, welcome) = by.held.replace(out, packages.collect());
            (commit, Some(welcome))
        }
    };
    Op::Commit {
        commit,
        welcome,
        key,
    }
}

fn secret(version: u32) -> Vec<u8> {
    format!("secret {version}").into_bytes()
}

fn key(version: u32) -> AccountKey {
    AccountKey {
        version,
        scheme: "a scheme".into(),
        public: format!("public {version}").into_bytes(),
    }
}

fn next(version: u32, before: Option<u32>) -> NextKey {
    let AccountKey { scheme, public, .. } = key(version);
    NextKey {
        version,
        scheme,
        public,
        sealed: secret(version),
        before: before.map(secret),
    }
}

fn same(version: u32) -> Carried {
    Carried::Same {
        sealed: secret(version),
    }
}

fn by(device: &[u8], version: u32, sealed: Vec<u8>) -> SealedSecret {
    SealedSecret {
        version,
        device: device.to_vec(),
        sealed,
    }
}
