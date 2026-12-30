//! What a device does by itself, by the code an app and `ducktape-sealed` both run (mls-client), over
//! the program: several devices of Alice's, each with a store of its own, and letters sealed to her key.
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use ::program::{Ask as Question, Interface};
use futures::FutureExt as _;
use identity_role::Contract as Accounts;
use mls_client::{Client, Holder, Slot, Stands, answer, enter};
use mls_keys::{Kept, KeptAt, Names, Store};
use programs_role::{Contract as Programs, Filled, Reply as FromPrograms};
use seal::account::{At, RANDOM, seal};
use seal::recovery::{Opening, SCHEME};
use validators_role::Contract as Validators;
use validators_role::mock::Network;

use super::*;

const MEMBER: Names = Names {
    device_secret: "device",
    state_key: "key",
    state: "state",
};
const ENCRYPTION: &str = "ducktape-industries/encryption";
const WATCH: &[u8] = b"alice-watch";
const LETTER: &[u8] = b"a letter";
const TO_WORDS: [u8; 32] = [5; 32];

thread_local! {
    static DRAWN: Cell<u8> = const { Cell::new(0) };
}

/// The code of mls on one device, with what that device keeps.
struct App {
    world: Rc<World>,
    key: Vec<u8>,
    shelf: RefCell<BTreeMap<String, Vec<u8>>>,
    by_words: Vec<ByWords>,
    /// Its commits carry bytes that open nothing.
    garbles: bool,
    sent: Cell<usize>,
    /// What another device does right before this one's next op lands.
    first: RefCell<Option<Box<dyn FnOnce()>>>,
}

/// Where the tests keep a device's MLS member: with everything else it keeps.
struct OnShelf;

impl Holder for OnShelf {
    type Host = App;
    type Kept = Kept;
    type Keys<'a> = KeptAt<'a, App>;

    async fn open(host: &App, chain: Vec<u8>, account: AccountNumber) -> Result<Kept, Error> {
        Kept::open(host, MEMBER, chain, account, mls_keys::group_id).await
    }

    fn keys<'a>(host: &'a App, kept: &'a Kept) -> KeptAt<'a, App> {
        kept.at(host)
    }
}

impl Store for App {
    type Turn = ();

    async fn random32(&self) -> Result<[u8; 32], Error> {
        DRAWN.set(DRAWN.get() + 1);
        Ok([DRAWN.get(); 32])
    }

    async fn secret(&self, name: &str) -> Result<[u8; 32], Error> {
        let name = format!("secret {name}");
        let had = self.shelf.borrow().get(&name).cloned();
        if let Some(had) = had {
            return Ok(had.try_into().unwrap());
        }
        let made = self.random32().await?;
        self.shelf.borrow_mut().insert(name, made.to_vec());
        Ok(made)
    }

    async fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.shelf.borrow().get(name).cloned())
    }

    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error> {
        self.shelf.borrow_mut().insert(name.to_owned(), value);
        Ok(())
    }

    async fn remove(&self, name: &str) -> Result<(), Error> {
        self.shelf.borrow_mut().remove(name);
        Ok(())
    }

    async fn shares_turns(&self) -> bool {
        false
    }

    async fn turn(&self, _: &str) -> Result<(), Error> {
        Ok(())
    }

    fn log(&self, line: &str) {
        eprintln!("{line}");
    }
}

impl mls_view::Device for App {
    const KIND: identity::DeviceKind = identity::DeviceKind::Person;

    async fn chain_id(&self) -> Result<String, Error> {
        Ok("net".to_owned())
    }

    async fn submit(&self, op: identity::Op) -> Result<(), Error> {
        panic!("the code of mls sends identity nothing: {op:?}")
    }

    async fn query<A: Question + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        let asked: <A::Program as Interface>::Query = ask.into();
        let asked = abi::encode(&asked);
        let answered = match <A::Program as Interface>::NAME {
            <Validators as Interface>::NAME => {
                let network = Network::of([COMPUTER.to_vec()]);
                abi::encode(&network.answer(abi::decode(&asked).unwrap())?)
            }
            <Programs as Interface>::NAME => abi::encode(&FromPrograms::Filled(vec![Filled {
                role: OPENS_FOR.into(),
                program: ENCRYPTION.into(),
                office: false,
            }])),
            <Accounts as Interface>::NAME => {
                (self.world.chain).query_bytes(identity::PROGRAM, &asked)?
            }
            program => self.world.chain.query_bytes(program, &asked)?,
        };
        Ok(A::answer(abi::decode(&answered).unwrap()).unwrap())
    }
}

fn garbled(key: Carried) -> Carried {
    let wrong = vec![9; 72];
    match key {
        Carried::Same { .. } => Carried::Same { sealed: wrong },
        Carried::Next(next) => Carried::Next(NextKey {
            before: Some(wrong),
            ..next
        }),
    }
}

impl Client for App {
    async fn send(&self, op: Op) -> Result<(), Error> {
        let first = self.first.take();
        if let Some(first) = first {
            first();
        }
        self.sent.set(self.sent.get() + 1);
        let op = match op {
            Op::Commit {
                commit,
                welcome,
                key,
            } if self.garbles => Op::Commit {
                commit,
                welcome,
                key: garbled(key),
            },
            op => op,
        };
        self.world.sends(&self.key, &op)
    }

    async fn by_words(&self) -> Result<Vec<ByWords>, Error> {
        Ok(self.by_words.clone())
    }
}

fn now<T>(done: impl Future<Output = T>) -> T {
    done.now_or_never().expect("nothing here waits")
}

/// Something sealed to the key Alice's account had then.
struct Letter {
    version: u32,
    sealed: Vec<u8>,
}

impl World {
    fn newest(&self) -> AccountKey {
        let accounts = vec![self.alice];
        let Reply::Keys(mut keys) = self.ask(Query::Keys { accounts }) else {
            panic!("Keys answers keys");
        };
        keys.remove(0).expect("Alice's account has a key")
    }

    fn is_sent_a_letter(&self) -> Letter {
        let AccountKey {
            version, public, ..
        } = self.newest();
        let at = At {
            network: b"net",
            account: self.alice,
            version,
            label: LETTER,
        };
        let sealed = seal(&public, &at, LETTER, [3; RANDOM]).unwrap();
        Letter { version, sealed }
    }
}

impl App {
    /// The app as it is on a device that never ran it.
    fn on(world: &Rc<World>, key: &[u8]) -> App {
        App {
            world: world.clone(),
            key: key.to_vec(),
            shelf: RefCell::default(),
            by_words: Vec::new(),
            garbles: false,
            sent: Cell::new(0),
            first: RefCell::default(),
        }
    }

    fn on_a_new(world: &Rc<World>, key: &[u8]) -> App {
        world.joins(key);
        App::on(world, key)
    }

    /// The same app with everything it keeps, on another computer.
    fn copied(&self) -> App {
        App {
            shelf: self.shelf.clone(),
            ..App::on(&self.world, &self.key)
        }
    }

    /// One pass of an app that was started just now.
    fn passes(&self, pressed_over: Option<Stands>) -> Result<Stands, Error> {
        let slot = Slot::<OnShelf>::default();
        let alice = self.world.alice;
        now(enter::<OnShelf>(
            self,
            &slot,
            alice,
            &self.key,
            pressed_over,
        ))
    }

    fn enters(&self) -> Stands {
        self.passes(None).unwrap()
    }

    fn goes_on_over(&self, over: Stands) -> Stands {
        self.passes(Some(over)).unwrap()
    }

    fn reads(&self, letter: &Letter) -> Answer {
        let asked = Ask::Open {
            version: letter.version,
            label: LETTER.to_vec(),
            sealed: letter.sealed.clone(),
        };
        let slot = Slot::<OnShelf>::default();
        let alice = self.world.alice;
        now(answer::<OnShelf>(self, &slot, alice, ENCRYPTION, &asked)).unwrap()
    }

    /// Lets in a device that was on the account and waits, and answers it.
    fn lets_in(&self, key: &[u8]) -> App {
        let new = App::on_a_new(&self.world, key);
        assert_eq!(new.enters(), Stands::Waits);
        assert_eq!(self.enters(), Stands::Within);
        new
    }
}

fn founded() -> (Rc<World>, App) {
    let world = Rc::new(world());
    let laptop = App::on(&world, LAPTOP);
    assert_eq!(laptop.enters(), Stands::Within);
    (world, laptop)
}

fn read() -> Answer {
    Answer::Plain(LETTER.to_vec())
}

#[test]
fn a_new_device_waits_for_another_and_then_opens_what_came_before_it() {
    let (world, laptop) = founded();
    let letter = world.is_sent_a_letter();
    assert_eq!(laptop.reads(&letter), read());
    let phone = App::on_a_new(&world, PHONE);
    assert_eq!(phone.enters(), Stands::Waits);
    assert_eq!(phone.reads(&letter), Answer::Waiting);
    assert_eq!(laptop.enters(), Stands::Within);
    assert_eq!(phone.enters(), Stands::Within);
    assert_eq!(phone.reads(&letter), read());
    let sent = laptop.sent.get();
    assert_eq!(laptop.enters(), Stands::Within);
    assert_eq!(laptop.sent.get(), sent, "nothing was left to do");
}

#[test]
fn what_was_changed_on_its_way_is_broken_and_waits_for_nobody() {
    let (world, laptop) = founded();
    let mut letter = world.is_sent_a_letter();
    letter.sealed[0] ^= 1;
    assert_eq!(laptop.reads(&letter), Answer::Broken);
}

#[test]
fn a_lost_phone_opens_nothing_that_comes_after_and_a_later_device_opens_all_of_it() {
    let (world, laptop) = founded();
    let phone = laptop.lets_in(PHONE);
    assert_eq!(phone.enters(), Stands::Within);
    let before = world.is_sent_a_letter();
    world.is_lost(PHONE);
    assert_eq!(laptop.enters(), Stands::Within);
    let after = world.is_sent_a_letter();
    assert_eq!((before.version, after.version), (1, 2));
    assert_eq!(phone.reads(&before), read());
    assert!(phone.passes(None).is_err(), "its key is on no account");
    assert_eq!(phone.reads(&after), Answer::Waiting);

    let tablet = laptop.lets_in(TABLET);
    assert_eq!(tablet.enters(), Stands::Within);
    assert_eq!(tablet.reads(&before), read());
    assert_eq!(tablet.reads(&after), read());
}

#[test]
fn a_group_started_anew_gets_what_was_before_it_from_the_device_that_slept() {
    let (world, laptop) = founded();
    let letter = world.is_sent_a_letter();
    let tablet = App::on_a_new(&world, TABLET);
    assert_eq!(tablet.enters(), Stands::Waits);
    assert_eq!(tablet.goes_on_over(Stands::Waits), Stands::Within);
    assert_eq!((world.seats().generation, world.newest().version), (1, 2));
    assert_eq!(tablet.reads(&letter), Answer::Waiting);

    assert_eq!(laptop.enters(), Stands::Within, "the tablet added it");
    assert_eq!(laptop.reads(&letter), read());
    assert_eq!(tablet.enters(), Stands::Within);
    assert_eq!(tablet.reads(&letter), read());
}

#[test]
fn a_device_that_slept_reads_a_group_that_ended_to_its_end() {
    let (world, laptop) = founded();
    let phone = laptop.lets_in(PHONE);
    assert_eq!(phone.enters(), Stands::Within);
    let tablet = laptop.lets_in(TABLET);
    world.is_lost(TABLET);
    assert_eq!(laptop.enters(), Stands::Within);
    let letter = world.is_sent_a_letter();
    let watch = App::on_a_new(&world, WATCH);
    assert_eq!(watch.goes_on_over(Stands::Waits), Stands::Within);
    assert_eq!(phone.enters(), Stands::Within);
    assert_eq!(phone.reads(&letter), read(), "the version made as it slept");
    assert_eq!(tablet.reads(&letter), Answer::Waiting);
}

#[test]
fn two_copies_of_one_app_start_nothing_anew_until_somebody_presses() {
    let (world, laptop) = founded();
    let copy = laptop.copied();
    let _phone = laptop.lets_in(PHONE);
    assert_eq!(copy.enters(), Stands::Within, "nobody was taken out");
    world.is_lost(PHONE);
    assert_eq!(laptop.enters(), Stands::Within);
    for _ in 0..3 {
        assert_eq!(copy.enters(), Stands::SameAppElsewhere);
        assert_eq!(laptop.enters(), Stands::Within);
    }
    assert_eq!((copy.sent.get(), world.seats().generation), (0, 0));
    assert_eq!(copy.goes_on_over(Stands::SameAppElsewhere), Stands::Within);
    assert_eq!(world.seats().generation, 1);
    assert_eq!(laptop.enters(), Stands::SameAppElsewhere);
    assert_eq!(world.seats().generation, 1);
}

#[test]
fn of_two_apps_with_one_signing_key_the_newer_one_takes_the_place_and_the_other_stays_out() {
    let (world, first) = founded();
    let newer = App::on(&world, LAPTOP);
    assert_eq!(newer.enters(), Stands::Within);
    assert_eq!(world.seats().generation, 1);
    let sent = first.sent.get();
    for _ in 0..3 {
        assert_eq!(first.enters(), Stands::AnotherApp);
        assert_eq!(newer.enters(), Stands::Within);
    }
    assert_eq!((first.sent.get(), world.seats().generation), (sent, 1));
    assert_eq!(first.goes_on_over(Stands::Waits), Stands::AnotherApp);
    assert_eq!(first.sent.get(), sent, "that press was for something else");
    assert_eq!(first.goes_on_over(Stands::AnotherApp), Stands::Within);
    assert_eq!(newer.enters(), Stands::AnotherApp);
}

#[test]
fn a_device_that_brought_wrong_bytes_shuts_nothing_for_the_one_that_joins_by_them() {
    let (world, laptop) = founded();
    let mut phone = laptop.lets_in(PHONE);
    assert_eq!(phone.enters(), Stands::Within);
    let before = world.is_sent_a_letter();
    phone.garbles = true;
    let tablet = phone.lets_in(TABLET);
    assert_eq!(tablet.enters(), Stands::Waits, "no row opens the key");
    assert_eq!(laptop.enters(), Stands::Within);
    assert_eq!(tablet.enters(), Stands::Within);
    assert_eq!(tablet.reads(&before), read());

    world.is_lost(TABLET);
    assert_eq!(phone.enters(), Stands::Within);
    assert_eq!(world.newest().version, 2);
    assert_eq!(laptop.enters(), Stands::Within);
    let watch = phone.lets_in(WATCH);
    assert_eq!(laptop.enters(), Stands::Within);
    assert_eq!(watch.enters(), Stands::Within);
    assert_eq!(watch.reads(&before), read());
}

#[test]
fn recovery_words_open_everything_so_far_on_a_device_that_nobody_has_let_in() {
    let (world, laptop) = founded();
    let letter = world.is_sent_a_letter();
    let words = Opening::of_words(&TO_WORDS);
    world.joins(PAPER);
    let publish = identity::Op::PublishRecoveryKey {
        scheme: SCHEME.to_owned(),
        sealing_key: words.sealing_key(),
    };
    world.signs(PAPER, &publish);
    assert_eq!(laptop.enters(), Stands::Within);
    assert_eq!(laptop.enters(), Stands::Within);
    let asked = Query::Words {
        words: PAPER.to_vec(),
        account: world.alice,
        page: PageRequest::default(),
    };
    let Reply::Words(copies) = world.ask(asked) else {
        panic!("Words answers copies");
    };
    let [copy] = copies.items.try_into().unwrap();
    let SealedSecret {
        version, sealed, ..
    } = copy;
    let bound_to = words_bound_to(b"net", world.alice, version);
    let opened = words.open_bound(&sealed, &bound_to).unwrap();
    let ForWords { secret, computers } = abi::decode(&opened).unwrap();
    assert_eq!(computers, [COMPUTER]);

    let mut phone = App::on_a_new(&world, PHONE);
    phone.by_words = vec![ByWords { version, secret }];
    assert_eq!(phone.enters(), Stands::Opens);
    assert_eq!(phone.reads(&letter), read());
    world.is_lost(LAPTOP);
    assert_eq!(phone.enters(), Stands::Within, "nobody is left to wait for");
    assert_eq!(world.newest().version, version + 1);
    assert_eq!(phone.reads(&letter), read());
}

#[test]
fn a_commit_that_another_device_was_first_with_is_not_sent_again() {
    let (world, laptop) = founded();
    let phone = Rc::new(laptop.lets_in(PHONE));
    assert_eq!(phone.enters(), Stands::Within);
    let tablet = App::on_a_new(&world, TABLET);
    assert_eq!(tablet.enters(), Stands::Waits);
    let other = phone.clone();
    let lets_it_in = move || assert_eq!(other.enters(), Stands::Within);
    *laptop.first.borrow_mut() = Some(Box::new(lets_it_in));
    let sent = laptop.sent.get();
    assert_eq!(laptop.enters(), Stands::Within);
    assert_eq!(laptop.sent.get(), sent + 1);
    assert_eq!(world.leaves().len(), 3);
    assert_eq!(tablet.enters(), Stands::Within);
    assert_eq!(phone.enters(), Stands::Within);
}
