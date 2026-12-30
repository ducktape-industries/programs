//! encryption in a test of whoever keeps something by it: the program the test names, on a fake node, where
//! the test says which key each account has of its own ([`founds`], [`Own`]), and its code on a device of
//! one ([`Device`]), which answers a program's asks with no app.
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;

use ::program::{ExecCtx, Interface, Program, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use encryption_contract::{Ask, KEY_BEHIND, NO_KEY, Op, PROGRAM, Resource, Sealed, Until};
use error::Error;
use futures::FutureExt;
use mls_contract::{ACCOUNT_KEY_KIND, AccountKey, AccountKeyMoved, AccountNumber, Answer, Stand};
use program::abi;
use rig::Network;
use seal::account::{At, Opening, SCHEME};
use store::Map;
use subscriptions_trait::Announced;
use view::methods::{AskDevice, WaitDevice, decode, encode};
use view::testing::FakeHost;

use crate::{Client, Opener, Usable};

pub const KEYRING: &str = "a-keyring";

/// What becomes of an account's own key.
#[derive(Clone, Copy, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Own {
    /// A device of the account makes the next version.
    Makes(AccountNumber),
    /// A device leaves the account, which had every version until now.
    LosesADevice(AccountNumber),
}

const KEYS: Map<AccountNumber, (u32, u32)> = Map::new("own/");

struct Keyring;

fn secret(account: AccountNumber, version: u32) -> [u8; 32] {
    let mut secret = [version as u8; 32];
    secret[..8].copy_from_slice(&account.to_le_bytes());
    secret
}

impl Program for Keyring {
    const NAME: &'static str = KEYRING;
    type Op = Own;
    type Query = mls_contract::Query;
    type Reply = mls_contract::Reply;

    fn execute(ctx: &ExecCtx, op: Own) -> Result<(), Error> {
        let (Own::Makes(account) | Own::LosesADevice(account)) = op;
        let (newest, left) = KEYS.get(ctx, &account)?.unwrap_or_default();
        let now = match op {
            Own::Makes(_) => (newest + 1, left),
            Own::LosesADevice(_) => (newest, newest),
        };
        KEYS.put(ctx, &account, &now);
        let moved = AccountKeyMoved {
            account,
            version: (now.0 > now.1).then_some(now.0),
            left: (now.1 > 0).then_some(now.1),
        };
        let address = ducklink::path(KEYRING, &[&account.to_string()]);
        let announced = Announced {
            addresses: address.into_iter().collect(),
            kind: ACCOUNT_KEY_KIND.to_owned(),
            by: None,
            text: "a key moved".to_owned(),
            settles: false,
            asks: false,
            closed: false,
            related: Vec::new(),
            event: abi::encode(&moved),
        };
        subscriptions_trait::announce(ctx, announced, None);
        Ok(())
    }

    fn query(ctx: &QueryCtx, asked: Self::Query) -> Result<Self::Reply, Error> {
        use mls_contract::{Query as Q, Reply as R};
        let own = |account: AccountNumber| -> Result<(u32, u32), Error> {
            Ok(KEYS.get(ctx, &account)?.unwrap_or_default())
        };
        Ok(match asked {
            Q::Keys { accounts } => {
                let key = |account: &AccountNumber| {
                    let (newest, left) = own(*account)?;
                    Ok((newest > left).then(|| AccountKey {
                        version: newest,
                        scheme: SCHEME.to_owned(),
                        public: Opening::of(&secret(*account, newest)).sealing_key(),
                    }))
                };
                let keys: Result<_, Error> = accounts.iter().map(key).collect();
                R::Keys(keys?)
            }
            Q::Stand { keys } => {
                let stand = |(account, version): &(AccountNumber, u32)| {
                    let (newest, left) = own(*account)?;
                    Ok(match *version {
                        version if version <= left => Stand::Left,
                        version if version == newest => Stand::Live,
                        version if version < newest => Stand::Replaced,
                        _ => Stand::Left,
                    })
                };
                let stand: Result<_, Error> = keys.iter().map(stand).collect();
                R::Stand(stand?)
            }
            other => panic!("nobody asks this keyring {other:?}"),
        })
    }
}

pub const KEEPER: &str = "a-keeper";

struct Keeper;

impl Program for Keeper {
    const NAME: &'static str = KEEPER;
    type Op = Op;
    type Query = ();
    type Reply = ();

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.emit(PROGRAM, &op, ::program::Reply::None);
        Ok(())
    }

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn seats<P: Program>(net: &Network) {
    if !net.seats().iter().any(|program| program == P::NAME) {
        net.seat::<P>(P::NAME);
    }
}

pub fn founds<Scheduler: Program, Subscriptions: Program, Encryption: Program>(net: &Network) {
    seats::<Scheduler>(net);
    seats::<Subscriptions>(net);
    net.give_role(subscriptions_trait::NAME, Subscriptions::NAME);
    net.seat::<Keyring>(KEYRING);
    net.give_role(mls_contract::ROLE, KEYRING);
    net.seat::<Encryption>(PROGRAM);
    net.give_role(encryption_contract::ROLE, PROGRAM);
    net.init(PROGRAM, &()).expect("encryption begins");
    net.seat::<Keeper>(KEEPER);
}

pub fn says(net: &Network, op: &Op) {
    net.submit(net.me(), KEEPER, op)
        .expect("encryption takes what a program says of its own");
}

pub fn owns(net: &Network, moved: Own) {
    net.submit(net.me(), KEYRING, &moved)
        .expect("the keyring takes it");
}

pub fn a_moved_key_is_heard_of(net: &Network) {
    for _ in 0..2 {
        net.submit(net.me(), "nobody", &())
            .expect_err("nobody takes an op");
    }
}

fn at_once<T>(asked: impl Future<Output = T>) -> T {
    asked
        .now_or_never()
        .expect("nothing is waited for on a fake node")
}

/// An account's device as encryption's code reaches the node from it.
pub struct OnNet {
    net: Network,
    account: AccountNumber,
    lacks: Rc<RefCell<BTreeSet<u32>>>,
    drawn: Cell<u8>,
}

impl Client for OnNet {
    async fn query<A: program::Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        let program = match A::Program::ROLE == Some(mls_contract::ROLE) {
            true => KEYRING,
            false => A::Program::NAME,
        };
        let asked: <A::Program as Interface>::Query = ask.into();
        let reply = self.net.query_by(self.account, program, &asked)?;
        let other = || Error::new(error::code::UNEXPECTED_REPLY, "another reply came");
        A::answer(reply).ok_or_else(other)
    }

    async fn send(&self, op: Op) -> Result<(), Error> {
        self.net.submit(self.account, PROGRAM, &op).map(drop)
    }

    async fn open(&self, version: u32, label: Vec<u8>, sealed: Vec<u8>) -> Result<Answer, Error> {
        if self.lacks.borrow().contains(&version) {
            return Ok(Answer::Waiting);
        }
        let network = mls_keys::network(&self.net.chain_id());
        let at = At {
            network: network.as_bytes(),
            account: self.account,
            version,
            label: &label,
        };
        let opening = Opening::of(&secret(self.account, version));
        let opened = opening.open(&sealed, &at);
        Ok(opened.map_or(Answer::Broken, Answer::Plain))
    }

    async fn random32(&self) -> Result<[u8; 32], Error> {
        self.drawn.set(self.drawn.get().wrapping_add(1));
        Ok([self.drawn.get(); 32])
    }

    fn log(&self, line: &str) {
        eprintln!("account {}: {line}", self.account);
    }
}

/// A device of an account, with encryption's code on it.
#[derive(Clone)]
pub struct Device {
    opener: Rc<Opener<OnNet>>,
    account: AccountNumber,
}

impl Device {
    pub fn of(net: &Network, account: AccountNumber) -> Device {
        let client = OnNet {
            net: net.clone(),
            account,
            lacks: Rc::default(),
            drawn: Cell::default(),
        };
        Device {
            opener: Rc::new(Opener::new(client, &net.chain_id())),
            account,
        }
    }

    pub fn has(&self, version: u32, is_here: bool) {
        let mut lacks = self.opener.client().lacks.borrow_mut();
        match is_here {
            true => lacks.remove(&version),
            false => lacks.insert(version),
        };
    }

    pub fn pays(&self) {
        let newest = at_once(self.opener.newest()).expect("its things are read");
        assert_eq!(newest.unsaid, []);
        let unpaid = at_once(self.opener.pay(self.account)).expect("what it owes is read");
        assert_eq!(unpaid, []);
    }

    pub fn lends(&self) -> Vec<u8> {
        encode(
            &at_once(self.opener.newest())
                .expect("its things are read")
                .lent,
        )
    }

    pub fn encrypt(&self, thing: &Resource, item: &str, plain: &[u8]) -> Result<Sealed, Error> {
        let ask = Ask::Encrypt {
            kind: thing.kind.clone(),
            id: thing.id.clone(),
            item: item.to_owned(),
            plain: plain.to_vec(),
        };
        let sealed = self.answer(&thing.program, ask)?;
        Ok(abi::decode(&sealed).expect("what is encrypted is a Sealed"))
    }

    pub fn decrypt(&self, of: &Resource, item: &str, sealed: &Sealed) -> Result<Vec<u8>, Error> {
        let ask = Ask::Decrypt {
            kind: of.kind.clone(),
            id: of.id.clone(),
            item: item.to_owned(),
            sealed: sealed.clone(),
        };
        self.answer(&of.program, ask)
    }

    pub fn answer(&self, asker: &str, ask: Ask) -> Result<Vec<u8>, Error> {
        at_once(self.opener.answer(asker, ask))
    }

    pub fn came(&self, thing: &Resource, until: Until) -> Result<Usable, Error> {
        at_once(self.opener.came(thing, until))
    }

    pub fn answers(&self, host: &FakeHost, program: &str) {
        let (device, asker) = (self.clone(), program.to_owned());
        host.handle::<AskDevice>(move |asked| {
            assert_eq!(asked.to, encryption_contract::ROLE);
            let ask = decode(&asked.body).map_err(view::host::malformed)?;
            device.answer(&asker, ask)
        });
        let (device, asker) = (self.clone(), program.to_owned());
        host.handle_or_hold::<WaitDevice>(move |asked| {
            let ask = decode(&asked.body).map_err(view::host::malformed);
            match ask.and_then(|ask| device.answer(&asker, ask)) {
                Err(refused) if [KEY_BEHIND, NO_KEY].contains(&refused.code.as_str()) => None,
                answered => Some(answered),
            }
        });
    }

    pub fn opens(&self, host: &FakeHost) {
        let device = self.clone();
        host.handle::<AskDevice>(move |asked| {
            assert_eq!(asked.to, mls_contract::ROLE);
            let ask = decode(&asked.body).map_err(view::host::malformed)?;
            let mls_contract::Ask::Open {
                version,
                label,
                sealed,
            } = ask
            else {
                panic!("a wait is no ask that is answered at once: {ask:?}")
            };
            let opened = device.opener.client().open(version, label, sealed);
            at_once(opened).map(|answer| encode(&answer))
        });
        let device = self.clone();
        host.handle_or_hold::<WaitDevice>(move |asked| {
            let ask = decode(&asked.body);
            let Ok(mls_contract::Ask::Wait { version }) = ask else {
                panic!("only a wait is waited for: {ask:?}")
            };
            let is_here = !device.opener.client().lacks.borrow().contains(&version);
            is_here.then(|| Ok(encode(&Answer::Ready)))
        });
    }
}
