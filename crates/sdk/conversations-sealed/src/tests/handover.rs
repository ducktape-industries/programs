//! Two people's devices in one sealed direct room, over the real identity, conversations and chat:
//! an approved device enters its account at a press with every other device asleep, hands on what it
//! held, an account whose key no device can open sets a new one instead of staying shut out, and a
//! person who lost every device reads on by the words they wrote down.
use std::cell::Cell;
use std::rc::Rc;

use conversations::Address;
use futures::executor::block_on;
use mls_keys::{Kept, KeptAt, Names};
use mls_view::{Slot, Status, recovery};
use program::{Ask, Interface, MockChain, MockHost, Origin, Scheme};

use super::*;

const NAMES: Names = Names {
    device_secret: "seal/device",
    state_key: "mls/key",
    state: "mls/state",
};
const NOW: u64 = 1_800_000_000_000;
const LAPTOP: &[u8] = &[0xa1; 32];
const PHONE: &[u8] = &[0xa2; 32];
const TABLET: &[u8] = &[0xa4; 32];
const LAPTOP_AGAIN: &[u8] = &[0xa5; 32];
const PAPER: &[u8] = &[0xa9; 32];
const SPOILED: &[u8] = &[0xa8; 32];
const UNKNOWN: &[u8] = &[0xa7; 32];
const DESK: &[u8] = &[0xb1; 32];
const ADA: u64 = 1;
const BO: u64 = 2;
const DM: &str = "dm-1-2";
const WORDS: [u8; 32] = [0x77; 32];

struct Rooms;

struct Machine {
    chain: Rc<MockChain>,
    key: &'static [u8],
    draws: Cell<u8>,
    secrets: RefCell<BTreeMap<String, [u8; 32]>>,
    kept: RefCell<BTreeMap<String, Vec<u8>>>,
    recovered: Vec<recovery::Opened>,
    signs_seals: Cell<bool>,
}

struct Hand {
    machine: Machine,
    account: u64,
    slot: Slot<Sealed<Rooms>>,
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

impl Store for Machine {
    type Turn = ();

    async fn time(&self) -> Result<u64, Error> {
        Ok(NOW)
    }

    async fn random32(&self) -> Result<[u8; 32], Error> {
        self.draws.set(self.draws.get() + 1);
        Ok([self.draws.get(); 32])
    }

    async fn secret(&self, name: &str) -> Result<[u8; 32], Error> {
        if let Some(secret) = self.secrets.borrow().get(name) {
            return Ok(*secret);
        }
        let mut made = self.random32().await?;
        made[0] = self.key[0];
        self.secrets.borrow_mut().insert(name.to_owned(), made);
        Ok(made)
    }

    async fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.kept.borrow().get(name).cloned())
    }

    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error> {
        self.kept.borrow_mut().insert(name.to_owned(), value);
        Ok(())
    }

    async fn shares_turns(&self) -> bool {
        false
    }

    async fn turn(&self, _name: &str) -> Result<(), Error> {
        Ok(())
    }

    fn log(&self, line: &str) {
        eprintln!("{:02x}: {line}", self.key[0]);
    }
}

impl Device for Machine {
    const KIND: identity::DeviceKind = identity::DeviceKind::Person;

    async fn status(&self) -> Result<Status, Error> {
        Ok(Status {
            time: NOW,
            chain_id: "net".to_owned(),
        })
    }

    async fn sign(&self, _purpose: &str, message: Vec<u8>) -> Result<Vec<u8>, Error> {
        Ok(message)
    }

    async fn submit(&self, op: identity::Op) -> Result<(), Error> {
        self.send(identity::PROGRAM, &op)
    }

    async fn query<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        let query: <A::Program as Interface>::Query = ask.into();
        let origin = signed(self.key);
        let reply = (self.chain).query_as(origin, <A::Program as Interface>::NAME, &query)?;
        A::answer(reply).ok_or_else(|| fault("another question was answered"))
    }

    async fn recovered(&self) -> Result<Vec<recovery::Opened>, Error> {
        Ok(self.recovered.clone())
    }

    async fn seals_to_recovery_keys(&self) -> bool {
        self.signs_seals.get()
    }
}

impl Machine {
    fn send<O: borsh::BorshSerialize>(&self, program: &str, op: &O) -> Result<(), Error> {
        self.chain.submit(signed(self.key), program, op).map(|_| ())
    }
}

impl Client for Rooms {
    const PROGRAM: &'static str = chat::PROGRAM;
    type Local = ();
    type Host = Machine;
    type Kept = Kept;
    type Keys<'a> = KeptAt<'a, Machine>;

    async fn open(host: &Machine, chain: Vec<u8>, account: u64) -> Result<Kept, Error> {
        Kept::open(host, NAMES, chain, account, Sealed::<Rooms>::group_id).await
    }

    fn keys<'a>(host: &'a Machine, kept: &'a Kept) -> KeptAt<'a, Machine> {
        kept.at(host)
    }

    fn resource(place: &str) -> Resource {
        chat::room(place)
    }

    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8> {
        chat::group_id(chain, place)
    }

    async fn submit(host: &Machine, op: Op) -> Sent {
        match host.send(conversations::PROGRAM, &op) {
            Ok(()) => Sent::Taken,
            Err(refusal) => Sent::Refused(refusal),
        }
    }
}

impl Hand {
    fn new(chain: &Rc<MockChain>, account: u64, key: &'static [u8]) -> Hand {
        Hand {
            machine: Machine {
                chain: chain.clone(),
                key,
                draws: Cell::new(0),
                secrets: RefCell::default(),
                kept: RefCell::default(),
                recovered: Vec::new(),
                signs_seals: Cell::new(true),
            },
            account,
            slot: Slot::default(),
        }
    }

    fn held(&self) -> Rc<Held<Rooms>> {
        block_on(mls_view::ready(&self.machine, &self.slot, self.account)).unwrap()
    }

    fn open_chat(&self) -> bool {
        self.keep_devices(false)
    }

    fn press(&self) -> bool {
        self.keep_devices(true)
    }

    fn keep_devices(&self, pressed: bool) -> bool {
        block_on(async {
            let host = &self.machine;
            if !mls_view::is_live(host, &self.slot, self.account, host.key).await? {
                mls_view::publish(host, &self.slot, self.account, host.key).await?;
            }
            let held = mls_view::ready(host, &self.slot, self.account).await?;
            let moved = async |room: &Resource| self.commit(&held, &room.id).await;
            keep_account::<Rooms>(host, &held, pressed, moved).await
        })
        .unwrap()
    }

    async fn group(&self) -> Result<Group, Error> {
        let asked = conversations::ask::Group {
            resource: chat::room(DM),
        };
        let group = self.machine.query(asked).await?;
        group.ok_or_else(|| fault("the room has no group"))
    }

    async fn commit(&self, held: &Held<Rooms>, place: &str) -> Result<(), Error> {
        let host = &self.machine;
        loop {
            let group = self.group().await?;
            if !mls_view::follow(host, held, place, &group).await? {
                return Err(fault("the room is not open here"));
            }
            let room = room_plan::<Rooms>(host, held, place, &group, &[ADA, BO]).await?;
            if !group.behind && !room.owed {
                return Ok(());
            }
            let keys = held.keys(host);
            let (adds, removes) = (room.plan.key_packages(), room.plan.removes.clone());
            let shared = keys.shared(place.to_owned()).await?;
            let turn = keys.turn().await?;
            let made = match (shared, emulation::<Rooms>(held)) {
                (true, Some(emulation)) => {
                    let at = place.to_owned();
                    (keys.propose_emulated(at, emulation, room.rotate, adds, removes)).await
                }
                (true, None) => Err(fault("the account leaf has no emulation")),
                (false, _) => keys.propose(place.to_owned(), adds, removes).await,
            };
            turn.end().await?;
            let (commit, welcome) = made?;
            let resource = chat::room(place);
            let op = Op::Commit {
                resource,
                commit,
                welcome,
            };
            Rooms::submit(host, op).await.taken()?;
        }
    }

    fn seal(&self) {
        let held = self.held();
        block_on(async {
            let seal = Op::SealGroup {
                resource: chat::room(DM),
            };
            let land = async { Rooms::submit(&self.machine, seal).await.taken() };
            mls_view::seal(&self.machine, &held, DM, land).await?;
            self.commit(&held, DM).await
        })
        .unwrap();
        self.archive();
    }

    fn archive(&self) {
        block_on(send_archives::<Rooms>(&self.machine, &self.held()));
    }

    fn say(&self, id: &str) -> Result<(), Error> {
        let held = self.held();
        let host = &self.machine;
        let at = Address::of(chat::room(DM));
        let (message_id, plain) = (id.to_owned(), id.as_bytes().to_vec());
        block_on(async {
            self.commit(&held, DM).await?;
            let keys = held.keys(host);
            if !keys.shared(DM.to_owned()).await? {
                let turn = keys.turn().await?;
                let message = keys.say(DM.to_owned(), plain).await;
                turn.end().await?;
                let op = Op::PostMls {
                    at,
                    message_id,
                    message: message?,
                    in_timeline: false,
                };
                return Rooms::submit(host, op).await.taken();
            }
            let turn = keys.turn().await?;
            let said = keys.say_unconfirmed(DM.to_owned(), plain).await;
            turn.end().await?;
            let said = said?;
            let op = Op::PostAccountMls {
                at,
                message_id,
                message: said.message,
                in_timeline: false,
                generation_id: said.generation_id.expect("an account leaf names one"),
            };
            Rooms::submit(host, op).await.taken()?;
            let turn = keys.turn().await?;
            let confirmed = keys.confirm(DM.to_owned(), said.epoch, said.generation);
            confirmed.await?;
            turn.end().await
        })?;
        self.archive();
        Ok(())
    }

    fn reads(&self) -> Vec<String> {
        let held = self.held();
        let host = &self.machine;
        let asked = conversations::ask::MlsSealed {
            resource: chat::room(DM),
            after: 0,
            limit: PAGE,
        };
        let read = block_on(async {
            let group = self.group().await?;
            mls_view::follow(host, &held, DM, &group).await?;
            send_archives::<Rooms>(host, &held).await;
            let mut history = History::default();
            let mut read = Vec::new();
            for row in host.query(asked).await? {
                let opened = history.open::<Rooms>(host, &held, DM, &row).await?;
                let plain = opened.map_or(b"sealed".to_vec(), |(plain, _)| plain);
                read.push(String::from_utf8(plain).unwrap());
            }
            Ok::<_, Error>(read)
        });
        read.unwrap()
    }

    fn old_seats(&self) -> usize {
        let asked = conversations::ask::OldSeats {
            program: chat::PROGRAM.into(),
            after: None,
            limit: PAGE,
        };
        block_on(self.machine.query(asked)).unwrap().0.len()
    }

    fn generation(&self) -> u64 {
        let asked = identity::ask::DeviceGroup {
            program: chat::PROGRAM.into(),
            account: self.account,
        };
        block_on(self.machine.query(asked))
            .unwrap()
            .unwrap()
            .generation
    }

    fn not_handed(&self, device: &[u8]) -> Vec<String> {
        let asked = identity::ask::GroupsWithout {
            account: self.account,
            device: device.to_vec(),
            after: None,
            limit: PAGE,
        };
        block_on(self.machine.query(asked)).unwrap().0
    }
}

fn network() -> Rc<MockChain> {
    let roles = MockHost::roles_with(chat::ROLE, chat::PROGRAM);
    let mut chain = MockChain::founded(roles);
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    for program in [identity::PROGRAM, conversations::PROGRAM] {
        let host = chain.host(program);
        host.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    }
    chain.at(2, NOW);
    for (key, name) in [(LAPTOP, "Ada"), (DESK, "Bo")] {
        let create = identity::Op::Create {
            name: name.into(),
            scheme: Scheme::Ed25519,
        };
        (chain.submit(signed(key), identity::PROGRAM, &create)).unwrap();
    }
    for program in [chat::PROGRAM, conversations::PROGRAM] {
        let register = abi::kernel::identity::Ask::RegisterProgram {
            program: program.into(),
        };
        (chain.kernel(identity::PROGRAM, abi::kernel::Ask::Identity(register))).unwrap();
    }
    (chain.submit(signed(LAPTOP), chat::PROGRAM, &chat::Op::Discuss)).unwrap();
    let open = chat::Op::CreateDmChannel {
        counterpart: BO,
        name: "Ada and Bo".into(),
    };
    (chain.submit(signed(LAPTOP), chat::PROGRAM, &open)).unwrap();
    Rc::new(chain)
}

fn approve(chain: &MockChain, by: &[u8], key: &[u8]) {
    let consent = identity::Consent {
        key: by.to_vec(),
        account: ADA,
        expires_at: NOW + 1000,
        proof: b"consent".to_vec(),
    };
    let add = identity::Op::AddKey {
        scheme: Scheme::Ed25519,
        label: Some("Phone".into()),
        consent,
    };
    (chain.submit(signed(key), identity::PROGRAM, &add)).unwrap();
}

fn remove(chain: &MockChain, by: &[u8], key: &[u8]) {
    let remove = identity::Op::RemoveKey {
        account: ADA,
        key: key.to_vec(),
    };
    (chain.submit(signed(by), identity::PROGRAM, &remove)).unwrap();
}

fn new_keys(chain: &Rc<MockChain>, account: u64, key: &'static [u8]) -> Hand {
    let hand = Hand::new(chain, account, key);
    hand.machine.draws.set(100);
    hand
}

fn publish(chain: &MockChain, key: &[u8], scheme: &str, sealing_key: Vec<u8>) {
    approve(chain, LAPTOP, key);
    let publish = identity::Op::PublishRecoveryKey {
        scheme: scheme.into(),
        sealing_key,
    };
    (chain.submit(signed(key), identity::PROGRAM, &publish)).unwrap();
}

fn write_words_down(chain: &MockChain) {
    let sealing_key = recovery::Words::of(&WORDS).sealing_key();
    publish(chain, PAPER, recovery::SCHEME, sealing_key);
}

fn opened_by_the_words(chain: &MockChain) -> Vec<recovery::Opened> {
    let asked = identity::Query::RecoverySeals {
        key: PAPER.to_vec(),
        page: identity::PageRequest::first(PAGE.into()),
    };
    let answered = chain.query_as(signed(PAPER), identity::PROGRAM, &asked);
    let identity::Reply::RecoverySeals(seals) = answered.unwrap() else {
        panic!("another question was answered");
    };
    let mut opened = recovery::Words::of(&WORDS).open("net", ADA, &seals.items);
    opened.remove(chat::PROGRAM).unwrap_or_default()
}

fn joined_by_the_words(chain: &Rc<MockChain>, key: &'static [u8]) -> Hand {
    let recovered = opened_by_the_words(chain);
    approve(chain, PAPER, key);
    let hand = new_keys(chain, ADA, key);
    Hand {
        machine: Machine {
            recovered,
            ..hand.machine
        },
        ..hand
    }
}

fn talking() -> (Rc<MockChain>, Hand, Hand) {
    let chain = network();
    let laptop = Hand::new(&chain, ADA, LAPTOP);
    let desk = Hand::new(&chain, BO, DESK);
    assert!(laptop.open_chat(), "an account's first device founds");
    assert!(desk.open_chat());
    laptop.seal();
    desk.say("hello").unwrap();
    laptop.say("hi").unwrap();
    assert_eq!(desk.reads(), ["hello", "hi"]);
    (chain, laptop, desk)
}

#[test]
fn a_device_handed_the_account_as_it_is_approved_reads_and_sends_with_every_other_device_asleep() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert_eq!(laptop.not_handed(PHONE), [chat::PROGRAM]);
    assert!(!phone.open_chat(), "it offers itself and holds nothing yet");
    laptop.open_chat();
    assert_eq!(laptop.not_handed(PHONE), Vec::<String>::new());

    assert!(phone.open_chat());
    assert_eq!(phone.reads(), ["hello", "hi"]);
    phone.say("from the phone").unwrap();
    desk.say("got it").unwrap();
    let all = ["hello", "hi", "from the phone", "got it"];
    assert_eq!(desk.reads(), all);
    assert_eq!(phone.reads(), all);
    assert_eq!(laptop.reads(), all);
}

#[test]
fn a_device_left_out_of_its_accounts_group_goes_on_in_its_rooms_with_the_founder_asleep() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(
        !phone.open_chat(),
        "with a sibling live it starts nothing until its person presses"
    );
    assert!(phone.press());
    assert_eq!(phone.not_handed(LAPTOP), [chat::PROGRAM], "founded alone");

    assert!(!laptop.open_chat());
    assert!(laptop.press(), "a press is all it takes");
    laptop.say("without the phone").unwrap();
    desk.say("got it").unwrap();
    let all = ["hello", "hi", "without the phone", "got it"];
    assert_eq!(laptop.reads(), all);
    assert_eq!(desk.reads(), all);

    laptop.open_chat();
    assert!(
        phone.open_chat(),
        "the founder adds the device that offered itself"
    );
    assert_eq!(phone.reads(), all);
    phone.say("and the phone").unwrap();
    assert_eq!(desk.reads().last().unwrap(), "and the phone");
}

#[test]
fn a_press_on_a_device_that_is_in_its_account_founds_nothing() {
    let (chain, laptop, _desk) = talking();
    let founded = laptop.generation();
    assert!(laptop.press());
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    phone.open_chat();
    laptop.open_chat();
    let laptop_restarted = Hand {
        machine: laptop.machine,
        account: ADA,
        slot: Slot::default(),
    };
    assert!(
        laptop_restarted.press(),
        "a view that has just started follows its group first"
    );
    assert!(phone.press(), "the Welcome lets it in");
    assert_eq!(phone.generation(), founded);
}

#[test]
fn a_new_device_sends_with_its_siblings_asleep_and_reads_what_came_before_once_one_wakes() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(phone.press());
    desk.say("new phone?").unwrap();
    phone.say("yes").unwrap();
    assert_eq!(phone.reads(), ["sealed", "sealed", "new phone?", "yes"]);

    laptop.open_chat();
    phone.open_chat();
    assert!(laptop.open_chat());
    let all = ["hello", "hi", "new phone?", "yes"];
    assert_eq!(laptop.reads(), all);
    assert_eq!(
        phone.reads(),
        all,
        "the laptop shared the archive key it held"
    );
}

#[test]
fn the_devices_left_move_every_seat_to_a_new_key_once_one_is_removed() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    phone.open_chat();
    laptop.open_chat();
    phone.open_chat();
    remove(&chain, PHONE, LAPTOP);

    assert!(phone.open_chat());
    assert_eq!(
        phone.old_seats(),
        0,
        "no room is left on the key the laptop knows"
    );
    desk.say("still there?").unwrap();
    phone.say("still here").unwrap();
    let all = ["hello", "hi", "still there?", "still here"];
    assert_eq!(phone.reads(), all);
    assert_eq!(desk.reads(), all);
}

#[test]
fn an_account_whose_only_device_lost_its_keys_is_seated_again_by_the_peers_next_message() {
    let (chain, laptop, desk) = talking();
    drop(laptop);
    let laptop = Hand::new(&chain, ADA, LAPTOP);
    laptop.machine.draws.set(100);
    assert!(laptop.open_chat(), "alone, it founds a group of its own");
    assert_eq!(laptop.old_seats(), 1, "the room still seats the lost key");
    desk.say("can you read this?").unwrap();
    assert_eq!(laptop.old_seats(), 0);
    laptop.say("yes").unwrap();
    assert_eq!(
        laptop.reads(),
        ["sealed", "sealed", "can you read this?", "yes"]
    );
    assert_eq!(desk.reads(), ["hello", "hi", "can you read this?", "yes"]);
}

#[test]
fn a_person_who_lost_every_device_reads_every_old_message_and_writes_on_by_their_words_alone() {
    let (chain, laptop, desk) = talking();
    write_words_down(&chain);
    assert!(laptop.open_chat());
    drop(laptop);
    desk.say("are you there?").unwrap();

    let phone = joined_by_the_words(&chain, PHONE);
    assert!(!phone.open_chat(), "nothing says the laptop is lost");
    assert!(phone.press());
    phone.say("back again").unwrap();
    let all = ["hello", "hi", "are you there?", "back again"];
    assert_eq!(phone.reads(), all);
    assert_eq!(desk.reads(), all);

    drop(phone);
    let tablet = joined_by_the_words(&chain, TABLET);
    assert!(tablet.press());
    assert_eq!(tablet.reads(), all, "the words go on opening what is new");
}

#[test]
fn the_words_open_what_was_sealed_in_every_group_the_accounts_devices_started() {
    let (chain, laptop, desk) = talking();
    write_words_down(&chain);
    assert!(laptop.open_chat());
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(phone.press(), "it starts a group that carries nothing over");
    desk.say("new phone?").unwrap();
    phone.say("yes").unwrap();
    assert_eq!(phone.reads(), ["sealed", "sealed", "new phone?", "yes"]);
    drop((laptop, phone));

    let tablet = joined_by_the_words(&chain, TABLET);
    assert!(tablet.press());
    let all = ["hello", "hi", "new phone?", "yes"];
    assert_eq!(tablet.reads(), all);
    approve(&chain, TABLET, LAPTOP_AGAIN);
    let laptop = Hand::new(&chain, ADA, LAPTOP_AGAIN);
    laptop.open_chat();
    tablet.open_chat();
    assert!(laptop.open_chat());
    assert_eq!(
        laptop.reads(),
        all,
        "a device let in later opens them from the one that had the words"
    );
    assert_eq!(desk.reads(), all);
}

#[test]
fn a_recovery_key_nothing_can_be_sealed_to_keeps_no_other_from_being_covered() {
    let (chain, laptop, _desk) = talking();
    publish(
        &chain,
        SPOILED,
        recovery::SCHEME,
        b"no sealing key".to_vec(),
    );
    publish(&chain, UNKNOWN, "another scheme", b"public".to_vec());
    write_words_down(&chain);
    laptop.open_chat();
    let listed = identity::Query::RecoveryKeys {
        account: ADA,
        page: identity::PageRequest::first(PAGE.into()),
    };
    let answered = chain.query_as(signed(PAPER), identity::PROGRAM, &listed);
    let identity::Reply::RecoveryKeys(listed) = answered.unwrap() else {
        panic!("another question was answered");
    };
    let order: Vec<_> = listed.items.into_iter().map(|row| row.key).collect();
    assert_eq!(order, [UNKNOWN, SPOILED, PAPER], "the good one is met last");
    assert_eq!(opened_by_the_words(&chain).len(), 1);
}

#[test]
fn a_device_whose_app_would_ask_its_person_leaves_the_seal_to_another() {
    let (chain, laptop, _desk) = talking();
    write_words_down(&chain);
    laptop.machine.signs_seals.set(false);
    assert!(laptop.open_chat());
    assert_eq!(opened_by_the_words(&chain), []);
    laptop.machine.signs_seals.set(true);
    assert!(laptop.open_chat());
    assert_eq!(opened_by_the_words(&chain).len(), 1);
}

#[test]
fn words_taken_off_the_account_open_nothing_sealed_after() {
    let (chain, laptop, desk) = talking();
    write_words_down(&chain);
    assert!(laptop.open_chat());
    let known = opened_by_the_words(&chain);
    assert_eq!(known.len(), 1);
    remove(&chain, LAPTOP, PAPER);
    assert_eq!(opened_by_the_words(&chain), []);

    assert!(laptop.open_chat());
    assert_eq!(laptop.old_seats(), 0, "no room is left on a key they open");
    desk.say("just us now").unwrap();
    laptop.say("just us").unwrap();
    assert_eq!(laptop.reads(), ["hello", "hi", "just us now", "just us"]);
    let asked = conversations::ask::Archived {
        resource: chat::room(DM),
        account: ADA,
        from: 0,
        limit: PAGE,
    };
    let rows = block_on(laptop.machine.query(asked)).unwrap();
    let last = rows.last().unwrap();
    assert_eq!(last.generation, known[0].generation);
    assert!(
        last.devices_epoch > known[0].epoch,
        "what is archived now is under a key the words never held"
    );
    assert_eq!(opened_by_the_words(&chain), []);
}
