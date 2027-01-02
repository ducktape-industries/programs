//! Two people's devices in one sealed direct room, over the real identity, conversations and chat: a
//! device enters its account, loses its keys, changes its signing key, is closed at any moment or
//! comes back by the words its person wrote down, the room starts again, and each still reads on.
use std::any::TypeId;
use std::cell::Cell;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;

use abi::bulk::{self, Bulk, Step};
use conversations::{Address, Block, KeptFile, SealedPost};
use devices_sealed::{Archives, key_at};
use futures::FutureExt as _;
use futures::executor::block_on;
use futures::future::{join_all, poll_fn};
use futures::lock::{Mutex, OwnedMutexGuard};
use mls_keys::computers::Beside;
use mls_keys::{Kept, KeptAt, Names};
use mls_view::{Slot, recovery};
use program::{Ask, Interface, MockChain, MockHost, Origin, Scheme};

use super::*;

mod across;
mod at_once;
mod copied;
mod overtaken;

const NAMES: Names = Names {
    device_secret: "seal/device",
    state_key: "mls/key",
    state: "mls/state",
};
const NOW: u64 = 1_800_000_000_000;
const LAPTOP: &[u8] = &[0xa1; 32];
const PHONE: &[u8] = &[0xa2; 32];
const MOVED: &[u8] = &[0xa3; 32];
const TABLET: &[u8] = &[0xa4; 32];
const LAPTOP_AGAIN: &[u8] = &[0xa5; 32];
const PAPER: &[u8] = &[0xa9; 32];
const SPOILED: &[u8] = &[0xa8; 32];
const UNKNOWN: &[u8] = &[0xa7; 32];
const DESK: &[u8] = &[0xb1; 32];
const COMPUTER: &[u8] = &[0xc1; 32];
const ADA: u64 = 1;
const BO: u64 = 2;
const DM: &str = "dm-1-2";
const PASS: &str = "account/pass";
const WORDS: [u8; 32] = [0x77; 32];

/// The id chat runs under in the view a device has open.
trait Named: 'static {
    const PROGRAM: &'static str;
}

struct Now;

struct BeforeTheRename;

impl Named for Now {
    const PROGRAM: &'static str = chat::PROGRAM;
}

impl Named for BeforeTheRename {
    const PROGRAM: &'static str = "chat";
}

struct RoomsOf<N>(PhantomData<N>);

type Rooms = RoomsOf<Now>;

type Turns = Rc<RefCell<BTreeMap<String, Arc<Mutex<()>>>>>;

struct Machine {
    chain: Rc<MockChain>,
    key: &'static [u8],
    draws: Cell<u8>,
    secrets: Rc<RefCell<BTreeMap<String, [u8; 32]>>>,
    kept: Rc<RefCell<BTreeMap<String, Vec<u8>>>>,
    lent: Rc<RefCell<BTreeMap<Vec<u8>, Vec<u8>>>>,
    lends_nothing: Cell<bool>,
    windows: Option<Turns>,
    /// What this machine asks or sends last, from before the network has it.
    on_its_way: RefCell<Vec<String>>,
    sent: Rc<RefCell<Vec<String>>>,
    recovered: Vec<recovery::Opened>,
    signs_seals: Cell<bool>,
    connection_drops: Cell<bool>,
    offline: Cell<bool>,
    hears_no_answer: Cell<bool>,
    /// The acts that got no answer and are still on their way.
    unheard: RefCell<Vec<Vec<Op>>>,
    reads_out: Option<Out>,
    sends_out: Option<Out>,
    refuses_the_next: Cell<bool>,
    hears_no_founding: Cell<bool>,
    founds_late: Cell<bool>,
    late_founding: RefCell<Option<identity::Op>>,
    asks: Cell<usize>,
    asks_of_shares: Cell<usize>,
    asks_of_archives: Cell<usize>,
    answers_the_next_group_last: Cell<bool>,
}

// How many are out at a time, now and at most.
#[derive(Default)]
struct Out {
    now: Cell<usize>,
    most: Cell<usize>,
}

impl Out {
    async fn one(&self) {
        self.now.set(self.now.get() + 1);
        self.most.set(self.most.get().max(self.now.get()));
        the_other_windows_run().await;
        self.now.set(self.now.get() - 1);
    }
}

struct Hand<N: Named = Now> {
    machine: Machine,
    account: u64,
    room: String,
    slot: Slot<Sealed<RoomsOf<N>>>,
    sends: Cell<bool>,
}

fn signed(key: &[u8]) -> Origin {
    Origin::Signed(key.to_vec())
}

async fn the_other_windows_run() {
    let mut ran = false;
    poll_fn(move |cx| match std::mem::replace(&mut ran, true) {
        true => std::task::Poll::Ready(()),
        false => {
            cx.waker().wake_by_ref();
            std::task::Poll::Pending
        }
    })
    .await
}

impl Store for Machine {
    type Turn = Option<OwnedMutexGuard<()>>;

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
        if let Some(out) = &self.reads_out {
            out.one().await;
        }
        Ok(self.kept.borrow().get(name).cloned())
    }

    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error> {
        self.kept.borrow_mut().insert(name.to_owned(), value);
        Ok(())
    }

    async fn remove(&self, name: &str) -> Result<(), Error> {
        self.kept.borrow_mut().remove(name);
        Ok(())
    }

    async fn shares_turns(&self) -> bool {
        self.windows.is_some()
    }

    async fn turn(&self, name: &str) -> Result<Self::Turn, Error> {
        let Some(turns) = &self.windows else {
            return Ok(None);
        };
        let turn = turns
            .borrow_mut()
            .entry(name.to_owned())
            .or_default()
            .clone();
        Ok(Some(turn.lock_owned().await))
    }

    async fn lend(&self, group: Vec<u8>, reader: Option<Vec<u8>>) -> Result<(), Error> {
        if self.lends_nothing.get() {
            return Err(fault("the store is locked"));
        }
        let mut lent = self.lent.borrow_mut();
        lent.remove(&group);
        lent.extend(reader.map(|reader| (group, reader)));
        Ok(())
    }

    fn log(&self, line: &str) {
        eprintln!("{:02x}: {line}", self.key[0]);
    }
}

impl Device for Machine {
    const KIND: identity::DeviceKind = identity::DeviceKind::Person;

    async fn chain_id(&self) -> Result<String, Error> {
        Ok("net".to_owned())
    }

    async fn submit(&self, op: identity::Op) -> Result<(), Error> {
        self.others_run().await;
        let is_a_founding = matches!(op, identity::Op::FoundDeviceGroup { .. });
        if is_a_founding && self.founds_late.take() {
            self.late_founding.replace(Some(op));
            return Err(fault("no answer came"));
        }
        self.send(identity::PROGRAM, &op)?;
        match is_a_founding && self.hears_no_founding.take() {
            true => Err(fault("no answer came")),
            false => Ok(()),
        }
    }

    async fn query<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        if self.offline.get() {
            return Err(fault("the node cannot be reached"));
        }
        let question = std::any::type_name::<A>().rsplit("::").next();
        let question = question.unwrap_or_default().to_owned();
        self.on_its_way.replace(vec![question]);
        self.others_run().await;
        self.asks.set(self.asks.get() + 1);
        let shares = [
            TypeId::of::<identity::ask::SharedSecret>(),
            TypeId::of::<identity::ask::SharedSecrets>(),
        ];
        if shares.contains(&TypeId::of::<A>()) {
            self.asks_of_shares.set(self.asks_of_shares.get() + 1);
        }
        if TypeId::of::<A>() == TypeId::of::<conversations::ask::ArchivedAt>() {
            self.asks_of_archives.set(self.asks_of_archives.get() + 1);
        }
        let is_a_group = TypeId::of::<A>() == TypeId::of::<conversations::ask::Group>();
        if is_a_group && self.answers_the_next_group_last.take() {
            the_other_windows_run().await;
        }
        let query: <A::Program as Interface>::Query = ask.into();
        let origin = signed(self.key);
        let roles = self.chain.env(identity::PROGRAM).roles;
        let filled = <A::Program as Interface>::ROLE.filter(|_| <A::Program as Interface>::BY_ROLE);
        let filled = filled.and_then(|role| roles.get(role));
        let program = filled.map_or(<A::Program as Interface>::NAME, |program| program.as_ref());
        let reply = (self.chain).query_as(origin, program, &query)?;
        A::answer(reply).ok_or_else(|| fault("another question was answered"))
    }

    async fn recovered(&self) -> Result<Vec<recovery::Opened>, Error> {
        Ok(self.recovered.clone())
    }

    async fn seals_to_recovery_keys(&self) -> bool {
        self.signs_seals.get()
    }
}

fn name_of(op: &impl std::fmt::Debug) -> String {
    let said = format!("{op:?}");
    let name = said.split([' ', '(']).next().unwrap_or_default();
    name.to_owned()
}

impl Machine {
    async fn others_run(&self) {
        if self.windows.is_some() {
            the_other_windows_run().await;
        }
    }

    fn takes_turns_at(&self, name: &str) -> bool {
        let turns = self.windows.as_ref();
        turns.is_some_and(|turns| turns.borrow().contains_key(name))
    }

    fn send<O: borsh::BorshSerialize + std::fmt::Debug>(
        &self,
        program: &str,
        op: &O,
    ) -> Result<(), Error> {
        self.note(op);
        self.chain.submit(signed(self.key), program, op).map(|_| ())
    }

    fn note(&self, op: &impl std::fmt::Debug) {
        self.sent.borrow_mut().push(name_of(op));
    }

    /// The acts that got no answer land.
    fn lands_unheard(&self) {
        for ops in self.unheard.take() {
            self.send_as_one(&ops).unwrap();
        }
    }

    fn send_as_one(&self, ops: &[Op]) -> Result<(), Error> {
        if let [only] = ops {
            return self.send(conversations::PROGRAM, only);
        }
        ops.iter().for_each(|op| self.note(op));
        let step = |op| Step {
            target: conversations::PROGRAM.to_owned(),
            payload: abi::encode(op),
            fills: Vec::new(),
        };
        let steps = ops.iter().map(step).collect();
        let (by, act) = (signed(self.key), Bulk { steps });
        self.chain.submit(by, bulk::PROGRAM, &act).map(|_| ())
    }
}

impl<N: Named> Client for RoomsOf<N> {
    const PROGRAM: &'static str = N::PROGRAM;
    type Host = Machine;
    type Kept = Kept;
    type Keys<'a> = KeptAt<'a, Machine>;

    fn words() -> Words {
        Words {
            unopened: "sealed",
            waits: "waits",
            not_live: "not live",
            not_landed: "not landed",
        }
    }

    async fn open(host: &Machine, chain: Vec<u8>, account: u64) -> Result<Kept, Error> {
        Kept::open(host, NAMES, chain, account, Sealed::<Self>::group_id).await
    }

    fn keys<'a>(host: &'a Machine, kept: &'a Kept) -> KeptAt<'a, Machine> {
        kept.at(host)
    }

    fn resource(place: &str) -> Resource {
        Resource {
            program: N::PROGRAM.into(),
            ..chat::room(place)
        }
    }

    fn place(resource: &Resource) -> String {
        resource.id.clone()
    }

    async fn readers(host: &Machine, place: &str) -> Result<Readers, Error> {
        let accounts = match Rooms::between_networks(place) {
            true => across::two_of(host, place).await?,
            false => Some(vec![ADA, BO]),
        };
        Ok(Readers {
            accounts,
            direct: true,
            archived: false,
        })
    }

    fn between_networks(place: &str) -> bool {
        chat::foreign_dm_peers(place).is_some()
    }

    fn id_there(message_id: &str) -> Option<&str> {
        chat::copied_from(message_id).map(|(_, there)| there)
    }

    async fn crossing(host: &Machine, place: &str) -> Result<Crossing, Error> {
        across::crossing(host, place).await
    }

    async fn landed<T>(
        host: &Machine,
        ops: Vec<Op>,
        mut shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Unlanded> {
        host.on_its_way.replace(ops.iter().map(name_of).collect());
        host.others_run().await;
        if host.connection_drops.take() {
            host.unheard.borrow_mut().push(ops);
            host.offline.set(true);
            return Err(Unlanded::Unanswered(fault("the node cannot be reached")));
        }
        if host.hears_no_answer.take() {
            host.unheard.borrow_mut().push(ops);
            return Err(Unlanded::Unanswered(fault("no answer came")));
        }
        host.lands_unheard();
        host.send_as_one(&ops).map_err(Unlanded::Refused)?;
        shown().await.map_err(Unlanded::Unanswered)
    }

    fn room_group_id(chain: &[u8], place: &str) -> Vec<u8> {
        chat::group_id(chain, place)
    }

    async fn submit(host: &Machine, op: Op) -> Sent {
        host.on_its_way.replace(vec![name_of(&op)]);
        host.others_run().await;
        if let Some(out) = &host.sends_out {
            out.one().await;
        }
        if host.refuses_the_next.take() {
            return Sent::Refused(fault("the program did not take it"));
        }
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
                secrets: Rc::default(),
                kept: Rc::default(),
                lent: Rc::default(),
                lends_nothing: Cell::new(false),
                windows: None,
                on_its_way: RefCell::default(),
                sent: Rc::default(),
                recovered: Vec::new(),
                signs_seals: Cell::new(true),
                connection_drops: Cell::new(false),
                offline: Cell::new(false),
                hears_no_answer: Cell::new(false),
                unheard: RefCell::default(),
                reads_out: None,
                sends_out: None,
                refuses_the_next: Cell::new(false),
                hears_no_founding: Cell::new(false),
                founds_late: Cell::new(false),
                late_founding: RefCell::default(),
                asks: Cell::new(0),
                asks_of_shares: Cell::new(0),
                asks_of_archives: Cell::new(0),
                answers_the_next_group_last: Cell::new(false),
            },
            account,
            room: DM.to_owned(),
            slot: Slot::default(),
            sends: Cell::new(true),
        }
    }

    fn in_windows(&self, count: usize) -> Vec<Hand> {
        let turns = Turns::default();
        let window = |_| {
            let window = Hand::new(&self.machine.chain, self.account, self.machine.key);
            Hand {
                machine: Machine {
                    secrets: self.machine.secrets.clone(),
                    kept: self.machine.kept.clone(),
                    windows: Some(turns.clone()),
                    sent: self.machine.sent.clone(),
                    ..window.machine
                },
                ..window
            }
        };
        (0..count).map(window).collect()
    }

    fn signs_by(self, key: &'static [u8]) -> Hand {
        let hand = self.closed();
        Hand {
            machine: Machine {
                key,
                ..hand.machine
            },
            ..hand
        }
    }
}

impl<N: Named> Hand<N> {
    fn with_chat_named<M: Named>(self) -> Hand<M> {
        Hand {
            machine: self.machine,
            account: self.account,
            room: self.room,
            slot: Slot::default(),
            sends: self.sends,
        }
    }

    fn closed(self) -> Hand<N> {
        Hand {
            slot: Slot::default(),
            sends: Cell::new(true),
            ..self
        }
    }

    fn held(&self) -> Rc<Held<RoomsOf<N>>> {
        block_on(mls_view::ready(&self.machine, &self.slot, self.account)).unwrap()
    }

    fn open_chat(&self) -> bool {
        self.keep_devices(false) == Ended::Within
    }

    fn press(&self) -> bool {
        self.keep_devices(true) == Ended::Within
    }

    fn keep_devices(&self, pressed: bool) -> Ended {
        let host = &self.machine;
        block_on(keep_account::<RoomsOf<N>>(
            host,
            &self.held(),
            host.key,
            pressed,
        ))
        .unwrap()
    }

    /// What the app runs of chat with no view of it open.
    fn keep_unseen(&self) -> bool {
        let (host, held) = (&self.machine, self.held());
        let kept = block_on(Sealed::<RoomsOf<N>>::keep_devices(host, &held, host.key));
        kept.unwrap() == Ended::Within
    }

    fn kept_by(&self) -> devices_sealed::KeptBy {
        block_on(kept_by::<RoomsOf<N>>(&self.machine, &self.held())).unwrap()
    }

    async fn standing(&self, held: &Held<RoomsOf<N>>) -> Result<(Option<Group>, Dues), Error> {
        let (host, room) = (&self.machine, &self.room);
        let Read {
            group, standing, ..
        } = read::<RoomsOf<N>>(host, held, room).await?;
        let owes = match &group {
            Some(group) => dues::<RoomsOf<N>>(host, held, room, group, standing.joined).await?,
            None => Dues::default(),
        };
        Ok((group, owes))
    }

    fn lost(&self) -> Option<Lost> {
        let held = self.held();
        let (_, dues) = block_on(self.standing(&held)).unwrap();
        assert!(dues.may_commit, "a live device may start it again");
        dues.lost
    }

    fn seal(&self) {
        block_on(seal_room::<RoomsOf<N>>(&self.machine, &self.held(), DM)).unwrap();
        self.archive();
    }

    fn restart(&self) {
        let held = self.held();
        block_on(async {
            let (ended, _) = self.standing(&held).await?;
            let ended = ended.ok_or_else(|| fault("the room has no group"))?;
            restart::<RoomsOf<N>>(&self.machine, &held, &self.room, &ended).await
        })
        .unwrap();
        self.archive();
    }

    fn commit(&self) -> Result<bool, Error> {
        block_on(commit::<RoomsOf<N>>(
            &self.machine,
            &self.held(),
            &self.room,
        ))
    }

    fn epoch(&self) -> u64 {
        let group = block_on(group::<RoomsOf<N>>(&self.machine, &self.room));
        group.unwrap().unwrap().epoch
    }

    fn archive(&self) {
        if self.sends.get() {
            block_on(send_archives::<RoomsOf<N>>(&self.machine, &self.held()));
        }
    }

    fn say(&self, id: &str) -> Result<(), Error> {
        self.say_with(id, Vec::new())
    }

    fn say_with(&self, id: &str, files: Vec<KeptFile>) -> Result<(), Error> {
        let held = self.held();
        let words = self.words(id, files);
        block_on(async {
            let (_, dues) = self.standing(&held).await?;
            let (host, room) = (&self.machine, &self.room);
            let posted = post::<RoomsOf<N>>(host, &held, room, dues.owed, words);
            match posted.await? {
                Posted::Sent(sent) => sent.taken(),
                Posted::Unseated => Err(unseated()),
            }
        })?;
        self.archive();
        Ok(())
    }

    fn words(&self, id: &str, files: Vec<KeptFile>) -> Post {
        Post {
            at: Address::of(chat::room(&self.room)),
            message_id: id.to_owned(),
            blocks: vec![Block::paragraph(id)],
            in_timeline: false,
            files,
        }
    }

    fn reads(&self) -> Vec<String> {
        block_on(self.standing(&self.held())).unwrap();
        let opened = self.opens_as_asked();
        self.archive();
        opened
    }

    fn opens_as_asked(&self) -> Vec<String> {
        let held = self.held();
        let host = &self.machine;
        let asked = conversations::ask::MlsSealed {
            resource: chat::room(&self.room),
            after: 0,
            limit: PAGE,
        };
        let opened = block_on(async {
            let rows = host.query(asked).await?;
            let seqs: Vec<u64> = rows.iter().map(|row| row.seq).collect();
            open_posts::<RoomsOf<N>>(host, &held, &self.room, &seqs).await
        });
        let said = |opened| match opened {
            Opened::Said(said) => said.blocks[0].spans()[0].text.clone(),
            Opened::Later => "later".to_owned(),
            Opened::Unopenable => "sealed".to_owned(),
        };
        opened.unwrap().into_values().map(said).collect()
    }

    fn seals_one_by_the_accounts_leaf_and_at(&self) -> (bool, u32) {
        let held = self.held();
        let keys = held.keys(&self.machine);
        block_on(async {
            let group = group::<RoomsOf<N>>(&self.machine, &self.room).await?;
            let now = named(&self.room, &group.ok_or_else(unseated)?);
            let turn = keys.turn().await?;
            let unsent = keys.say_unconfirmed(now.clone(), Vec::new()).await;
            turn.end().await?;
            Ok::<_, Error>((keys.shared(now).await?, unsent?.generation))
        })
        .unwrap()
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

    /// How many of its account's uploads this device noted as taken.
    fn uploads_noted(&self) -> u64 {
        let (host, held) = (&self.machine, self.held());
        block_on(async {
            let cursor = self.uploads_cursor(&held).await?;
            held.keys(host).cursor(cursor).await
        })
        .unwrap()
    }

    /// Leaves this device as a pass that was cut off does: its account's uploads taken, none noted.
    fn notes_no_upload(&self) {
        let (host, held) = (&self.machine, self.held());
        block_on(async {
            let cursor = self.uploads_cursor(&held).await?;
            let keys = held.keys(host);
            let turn = keys.turn().await?;
            keys.read_to(cursor, 0).await?;
            turn.end().await
        })
        .unwrap();
    }

    fn makes_an_upload(&self) -> Vec<u8> {
        let (host, held) = (&self.machine, self.held());
        block_on(async {
            let account = account::<RoomsOf<N>>(host, &held).await?;
            let account = account.ok_or_else(unseated)?;
            let key = account.key.ok_or_else(unseated)?;
            let keys = held.keys(host);
            let turn = keys.turn().await?;
            let made = keys.account_packages(key, account.emulation, 1).await;
            turn.end().await?;
            Ok::<_, Error>(made?.upload)
        })
        .unwrap()
    }

    fn reads_uploads(&self, from: u64, uploads: [&[u8]; 2]) {
        let (host, held) = (&self.machine, self.held());
        block_on(async {
            let cursor = self.uploads_cursor(&held).await?;
            let (devices, _) = held.local.shared.standing().ok_or_else(unseated)?;
            let uploads = (from..).zip(uploads);
            let uploads = uploads.map(|(n, upload)| (n, devices.clone(), Some(upload.to_vec())));
            retain::<RoomsOf<N>>(host, &held, &cursor, uploads.collect()).await
        })
        .unwrap();
    }

    fn still_takes(&self, upload: &[u8]) -> bool {
        let (host, held) = (&self.machine, self.held());
        block_on(async {
            let (devices, _) = held.local.shared.standing().ok_or_else(unseated)?;
            let keys = held.keys(host);
            let turn = keys.turn().await?;
            let taken = keys.retain(devices, upload.to_vec()).await;
            turn.end().await?;
            Ok::<_, Error>(taken.is_ok())
        })
        .unwrap()
    }

    async fn uploads_cursor(&self, held: &Held<RoomsOf<N>>) -> Result<String, Error> {
        let kept = kept::<RoomsOf<N>>(&self.machine, held).await?;
        Ok(uploads_cursor(&kept))
    }

    fn hands_to(&self, device: &[u8]) -> bool {
        let asked = identity::ask::AccountLeaves {
            program: chat::PROGRAM.into(),
            accounts: vec![self.account],
            device: device.to_vec(),
        };
        let leaves = block_on(self.machine.query(asked)).unwrap();
        leaves[0].as_ref().unwrap().acts
    }
}

fn unseated() -> Error {
    fault("the other person offers no key to seat them by")
}

fn keep_at_once(windows: &[Hand], pressed: bool) -> Vec<Ended> {
    let held: Vec<_> = windows.iter().map(Hand::held).collect();
    let passes = windows.iter().zip(&held).map(|(window, held)| {
        let host = &window.machine;
        keep_account::<Rooms>(host, held, host.key, pressed)
    });
    let kept = block_on(join_all(passes)).into_iter();
    kept.map(Result::unwrap).collect()
}

fn seal_at_once(windows: &[Hand]) {
    let held: Vec<_> = windows.iter().map(Hand::held).collect();
    let seals = windows.iter().zip(&held);
    let seals = seals.map(|(window, held)| seal_room::<Rooms>(&window.machine, held, DM));
    for sealed in block_on(join_all(seals)) {
        sealed.unwrap();
    }
}

fn commit_at_once(windows: &[Hand]) {
    let held: Vec<_> = windows.iter().map(Hand::held).collect();
    let commits = windows.iter().zip(&held);
    let commits = commits.map(|(window, held)| commit::<Rooms>(&window.machine, held, DM));
    for committed in block_on(join_all(commits)) {
        committed.unwrap();
    }
}

fn archive_at_once(windows: &[Hand]) {
    let held: Vec<_> = windows.iter().map(Hand::held).collect();
    let sends = windows.iter().zip(&held);
    let sends = sends.map(|(window, held)| send_archives::<Rooms>(&window.machine, held));
    block_on(join_all(sends));
}

fn network() -> Rc<MockChain> {
    network_where(false)
}

fn run_by_one_computer() -> valset::Genesis {
    let computer = valset::Member {
        key: COMPUTER.to_vec(),
        address: None,
        halo: "home.example.org:9100".into(),
    };
    valset::Genesis {
        validators: vec![computer],
        member_cap: 8,
        queries: valset::QueryPolicy::Signed,
    }
}

fn network_where(chat_was_renamed: bool) -> Rc<MockChain> {
    let roles = MockHost::roles_with(chat::ROLE, chat::PROGRAM);
    let mut chain = MockChain::founded(roles);
    chain.seat::<identity::Identity>(identity::PROGRAM);
    chain.seat::<conversations::Conversations>(conversations::PROGRAM);
    chain.seat::<chat::Chat>(chat::PROGRAM);
    chain.seat::<access::Access>("access");
    chain.seat::<ownership::Ownership>(ownership::PROGRAM);
    chain.seat::<scheduler::Scheduler>(scheduler::PROGRAM);
    chain.seat::<valset::Valset>(valset::PROGRAM);
    chain.init(valset::PROGRAM, &run_by_one_computer()).unwrap();
    for program in [identity::PROGRAM, conversations::PROGRAM] {
        let host = chain.host(program);
        host.borrow_mut().verifier = Some(Box::new(|_, _, _, _, _| true));
    }
    chain.at(2, NOW);
    if chat_was_renamed {
        rename_chat(&chain);
    }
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
    chain.init(chat::PROGRAM, &()).unwrap();
    let open = chat::Op::CreateDmChannel {
        counterpart: BO,
        name: "Ada and Bo".into(),
    };
    (chain.submit(signed(LAPTOP), chat::PROGRAM, &open)).unwrap();
    Rc::new(chain)
}

/// From here on what is written of chat is kept under the id it had before.
fn rename_chat(chain: &MockChain) {
    let (before, now) = (BeforeTheRename::PROGRAM, Now::PROGRAM);
    for program in [identity::PROGRAM, conversations::PROGRAM] {
        chain.host(program).renamed(before, now);
    }
    chain.rename(before, now).unwrap();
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

fn spoil_the_archive(chain: &MockChain) {
    let mut host = chain.host(conversations::PROGRAM).borrow_mut();
    let rows = (host.state.iter_mut()).filter(|(key, _)| key.starts_with(b"archive/"));
    let spoiled = rows.map(|(_, row)| *row.last_mut().unwrap() ^= 1);
    assert!(spoiled.count() > 0, "a row was archived");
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

/// The computers a device left beside the seals that hold `archive`, as the words' holder reads them.
fn left_beside(chain: &MockChain, archive: &recovery::Opened) -> Option<Vec<Vec<u8>>> {
    let beside = Beside {
        chain: b"net",
        account: ADA,
        program: chat::PROGRAM,
        archive,
    };
    let asked = identity::Query::SharedSecret {
        program: chat::PROGRAM.into(),
        account: ADA,
        name: beside.name().unwrap(),
    };
    let answered = chain.query_as(signed(PAPER), identity::PROGRAM, &asked);
    let identity::Reply::SharedSecret(left) = answered.unwrap() else {
        panic!("another question was answered");
    };
    beside.open(&left?.sealed)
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
    talking_on(network())
}

fn talking_on<N: Named>(chain: Rc<MockChain>) -> (Rc<MockChain>, Hand<N>, Hand<N>) {
    let laptop = Hand::new(&chain, ADA, LAPTOP).with_chat_named::<N>();
    let desk = Hand::new(&chain, BO, DESK).with_chat_named::<N>();
    assert!(laptop.open_chat(), "an account's first device founds");
    assert!(desk.open_chat());
    laptop.seal();
    desk.say("hello").unwrap();
    laptop.say("hi").unwrap();
    assert_eq!(desk.reads(), ["hello", "hi"]);
    (chain, laptop, desk)
}

/// Both talk, and Bo's device lost its keys, so the room owes a commit that seats it again.
fn talking_to_new_keys() -> (Rc<MockChain>, Hand, Hand) {
    let (chain, laptop, desk) = talking();
    drop(desk);
    let desk = new_keys(&chain, BO, DESK);
    assert!(desk.open_chat());
    (chain, laptop, desk)
}

/// Ada's commit lands only once she made another in its place, so she can't follow her own.
fn overtaken_by_its_own_commit() -> (Rc<MockChain>, Hand, Hand) {
    let (chain, laptop, desk) = talking_to_new_keys();
    laptop.machine.connection_drops.set(true);
    laptop.commit().unwrap_err();
    laptop.machine.offline.set(false);
    laptop.commit().unwrap_err();
    (chain, laptop, desk)
}

fn started_again_on_the_phone_alone(chain: &Rc<MockChain>) -> Hand {
    approve(chain, LAPTOP, PHONE);
    let phone = Hand::new(chain, ADA, PHONE);
    assert!(!phone.open_chat(), "the laptop has not let it in");
    phone.say("from the phone").unwrap();
    assert_eq!(phone.reads(), ["sealed", "sealed", "from the phone"]);
    phone
}

#[test]
fn a_post_just_arrived_opens_in_the_one_ask_that_names_it() {
    let (_chain, laptop, desk) = talking();
    laptop.say("on Saturday?").unwrap();
    assert_eq!(desk.opens_as_asked(), ["hello", "hi", "on Saturday?"]);
}

#[test]
fn what_a_device_lent_opens_the_posts_that_come_after_whether_or_not_it_heard_them_itself() {
    let (_chain, laptop, desk) = talking();
    laptop.say("on Saturday?").unwrap();
    assert_eq!(desk.reads(), ["hello", "hi", "on Saturday?"]);
    laptop.say("or Sunday").unwrap();
    let lent = desk.machine.lent.borrow().clone();
    let groups: Vec<&Vec<u8>> = lent.keys().collect();
    let room = conversations::group_id(b"net", DM);
    assert_eq!(groups, [&room], "the room's alone, no device group's");
    let asked = conversations::ask::MlsSealed {
        resource: chat::room(DM),
        after: 0,
        limit: PAGE,
    };
    let rows = block_on(desk.machine.query(asked)).unwrap();
    let said = |row: &MlsRow| {
        let mut reader = mls_member::Past::open(&lent[&room]).unwrap();
        let mls_member::Heard::Said(plain, sender) = reader.hear(&row.message).unwrap() else {
            panic!("a post is said");
        };
        let author = conversations::credential(b"net", ADA);
        let opened = SealedPost::opened(&plain, &sender, &author, &row.message_id);
        opened.unwrap().blocks[0].spans()[0].text.clone()
    };
    let came: Vec<String> = rows.iter().rev().take(2).map(said).collect();
    assert_eq!(came, ["or Sunday", "on Saturday?"]);
}

#[test]
fn a_room_whose_reader_the_device_did_not_take_is_read_and_lends_it_at_the_next_read() {
    let (_chain, laptop, desk) = talking();
    desk.machine.lent.borrow_mut().clear();
    let desk = desk.closed();
    desk.machine.lends_nothing.set(true);
    laptop.say("on Saturday?").unwrap();
    assert_eq!(desk.reads(), ["hello", "hi", "on Saturday?"]);
    assert!(desk.machine.lent.borrow().is_empty());

    desk.machine.lends_nothing.set(false);
    laptop.say("or Sunday").unwrap();
    assert_eq!(desk.reads(), ["hello", "hi", "on Saturday?", "or Sunday"]);
    assert_eq!(desk.machine.lent.borrow().len(), 1);
}

#[test]
fn the_posts_a_device_opened_before_are_read_all_at_once() {
    let (_chain, _laptop, mut desk) = talking();
    desk.machine.reads_out = Some(Out::default());
    assert_eq!(desk.opens_as_asked(), ["hello", "hi"]);
    let most = desk.machine.reads_out.map(|out| out.most.get());
    assert_eq!(most, Some(2), "each waits for none of the others");
}

#[test]
fn a_device_handed_the_account_as_it_is_approved_reads_and_sends_with_every_other_device_asleep() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(!laptop.hands_to(PHONE));
    assert!(!phone.open_chat(), "it offers itself and holds nothing yet");
    laptop.open_chat();
    assert!(laptop.hands_to(PHONE));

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
    assert!(!phone.hands_to(LAPTOP), "founded alone");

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
    assert!(
        laptop.closed().press(),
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
fn a_new_device_reads_what_came_before_with_chat_closed_on_the_older_one() {
    let (chain, laptop, _desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(!phone.keep_unseen(), "the laptop has to let it in");

    laptop.machine.sent.take();
    assert!(laptop.keep_unseen());
    let sent = laptop.machine.sent.take();
    let between_devices = [
        "CommitDeviceGroup",
        "PublishDeviceKeyPackages",
        "SetAccountMlsKey",
        "ShareSecret",
    ];
    let is_identitys = |op: &String| between_devices.contains(&op.as_str());
    assert!(sent.iter().all(is_identitys), "{sent:?}");
    assert!(phone.open_chat());
    assert_eq!(phone.generation(), 0);
    assert_eq!(phone.reads(), ["hello", "hi"]);
}

#[test]
fn a_device_that_started_the_group_alone_reads_what_came_before_with_chat_closed_on_the_older_one()
{
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(phone.press());
    desk.say("new phone?").unwrap();
    let before = ["sealed", "sealed", "new phone?"];
    assert_eq!(phone.reads(), before);
    phone.machine.asks_of_shares.set(0);
    assert_eq!(phone.opens_as_asked(), before);
    assert_eq!(phone.machine.asks_of_shares.get(), 1);

    laptop.keep_unseen();
    phone.keep_unseen();
    assert!(laptop.keep_unseen());
    assert_eq!(phone.generation(), 1, "the laptop puts nobody out");
    let all = ["hello", "hi", "new phone?"];
    assert_eq!(phone.reads(), all);
    assert_eq!(laptop.reads(), all, "it forgot nothing of its own");
}

#[test]
fn posts_from_different_room_epochs_share_one_archive_read_and_one_search_for_missing_keys() {
    let (chain, _laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(phone.press());
    desk.say("new phone?").unwrap();
    phone.say("yes").unwrap();
    approve(&chain, PHONE, TABLET);
    let tablet = Hand::new(&chain, ADA, TABLET);
    assert!(tablet.press());
    desk.say("new tablet?").unwrap();
    let page = ["sealed", "sealed", "sealed", "sealed", "new tablet?"];
    assert_eq!(tablet.reads(), page);
    tablet.machine.asks_of_shares.set(0);
    tablet.machine.asks_of_archives.set(0);
    assert_eq!(tablet.opens_as_asked(), page);
    assert_eq!(tablet.machine.asks_of_shares.get(), 1);
    assert_eq!(tablet.machine.asks_of_archives.get(), 1);
}

#[test]
fn one_reading_asks_once_for_missing_archives_however_many_generations_it_crosses() {
    let (chain, _laptop, _desk) = talking();
    let mut first = None;
    for draws in [100, 140, 180, 220] {
        let app = new_keys(&chain, ADA, LAPTOP);
        app.machine.draws.set(draws);
        assert!(app.press());
        let app = app.closed();
        let latest = app.generation();
        let (host, held) = (&app.machine, app.held());
        let mut archives = Archives::default();
        host.asks_of_shares.set(0);
        let before = host.asks.get();
        for generation in (0..latest).rev().chain(0..latest) {
            let key = archives.key_at::<Sealed<RoomsOf<Now>>>(host, &held, generation, 0);
            assert_eq!(block_on(key).unwrap(), None);
        }
        assert_eq!(host.asks_of_shares.get(), 1);
        let asked = host.asks.get() - before;
        assert_eq!(asked, *first.get_or_insert(asked));
    }
}

#[test]
fn a_device_walks_back_to_an_earlier_generation_once() {
    let (chain, laptop, _desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(phone.press());
    laptop.keep_unseen();
    phone.keep_unseen();
    assert!(laptop.keep_unseen());

    let phone = phone.closed();
    let (host, held) = (&phone.machine, phone.held());
    host.asks_of_shares.set(0);
    let back = || block_on(key_at::<Sealed<RoomsOf<Now>>>(host, &held, 0, 0)).unwrap();
    let first = back();
    assert!(first.is_some());
    let asked = host.asks_of_shares.get();
    assert!(asked > 0, "the laptop's share is how it gets there");
    assert_eq!(back(), first);
    assert_eq!(
        host.asks_of_shares.get(),
        asked,
        "it asks for no share again"
    );
}

#[test]
fn a_device_that_started_the_group_alone_goes_on_in_a_room_nobody_writes_in_with_chat_closed_on_the_older_one()
 {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(phone.press());
    assert_eq!(phone.reads(), ["later", "later"], "it is not in the room");

    laptop.keep_unseen();
    phone.open_chat();
    let kept_by = phone.kept_by();
    assert!(laptop.keep_unseen());
    assert_ne!(
        phone.kept_by(),
        kept_by,
        "the phone hears of what is shared"
    );
    assert!(phone.open_chat());
    assert_eq!(phone.reads(), ["hello", "hi"]);

    phone.say("from the phone").unwrap();
    desk.say("got it").unwrap();
    assert!(laptop.open_chat());
    let all = ["hello", "hi", "from the phone", "got it"];
    for reader in [&phone, &laptop, &desk] {
        assert_eq!(reader.reads(), all);
    }
}

/// A view stands each question its `kept_by` asks, and a node stands only so many of an app's.
#[test]
fn a_device_asks_as_many_questions_of_what_it_is_kept_by_however_often_its_group_started_anew() {
    let (chain, _laptop, _desk) = talking();
    let started_anew = |draws| {
        let app = new_keys(&chain, ADA, LAPTOP);
        app.machine.draws.set(draws);
        assert!(app.press());
        let before = app.machine.asks.get();
        app.kept_by();
        let asked = app.machine.asks.get() - before;
        (app.generation(), asked)
    };
    let (first, asked) = started_anew(100);
    started_anew(140);
    started_anew(180);
    assert_eq!((first, started_anew(220)), (1, (4, asked)));
}

#[test]
fn what_runs_with_chat_closed_leaves_its_place_to_another_app_on_the_same_key() {
    let (chain, laptop, _desk) = talking();
    let other = new_keys(&chain, ADA, LAPTOP);
    assert!(!other.keep_unseen());
    assert!(laptop.open_chat(), "it is still the one in its account");
    assert!(other.open_chat(), "its person opened chat there");
}

#[test]
fn windows_of_one_app_that_take_a_siblings_uploads_at_once_take_each_once() {
    let (chain, laptop, _desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let windows = Hand::new(&chain, ADA, PHONE).in_windows(2);
    assert_eq!(keep_at_once(&windows, false), [Ended::Waits; 2]);
    assert!(laptop.open_chat());
    assert_eq!(keep_at_once(&windows, false), [Ended::Within; 2]);
    assert_eq!(windows[1].reads(), ["hello", "hi"]);
}

#[test]
fn an_upload_that_a_pass_took_and_was_cut_off_before_noting_holds_up_no_later_pass() {
    let (chain, laptop, _desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(!phone.open_chat());
    assert!(laptop.open_chat());
    assert!(phone.open_chat());
    let taken = phone.uploads_noted();
    assert!(taken > 0);

    phone.notes_no_upload();
    assert!(phone.open_chat());
    assert_eq!(phone.uploads_noted(), taken);
}

#[test]
fn an_upload_of_a_later_form_waits_for_the_update_that_reads_it_and_holds_up_no_other() {
    let (chain, laptop, _desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(!phone.open_chat());
    assert!(laptop.open_chat());
    assert!(phone.open_chat());
    let noted = phone.uploads_noted();
    let [first, second, third] = [(); 3].map(|()| laptop.makes_an_upload());

    let first_in_a_later_form = [&b"\xffmls\x02"[..], &first].concat();
    phone.reads_uploads(noted, [&first_in_a_later_form, &second]);
    assert_eq!(phone.uploads_noted(), noted);
    assert!(!phone.still_takes(&second), "it was taken meanwhile");

    phone.reads_uploads(noted, [&first, &second]);
    assert_eq!(phone.uploads_noted(), noted + 2);
    assert!(!phone.still_takes(&first), "it was taken after the update");
    assert!(phone.still_takes(&third), "one it was not handed before");
}

#[test]
fn a_device_whose_app_replaced_its_keys_sends_with_every_other_device_asleep() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    phone.open_chat();
    laptop.open_chat();
    assert!(phone.open_chat());
    assert_eq!(phone.reads(), ["hello", "hi"]);
    drop(laptop);

    let laptop = new_keys(&chain, ADA, LAPTOP);
    assert!(!laptop.open_chat(), "the phone may only be asleep");
    assert!(laptop.press());
    laptop.say("with new keys").unwrap();
    let all = ["hello", "hi", "with new keys"];
    assert_eq!(desk.reads(), all);

    phone.open_chat();
    laptop.open_chat();
    assert!(phone.open_chat());
    assert_eq!(phone.reads(), all);
    assert_eq!(laptop.reads(), all, "the phone shared the key it held");
}

#[test]
fn windows_of_one_app_that_keep_the_account_at_once_send_each_op_once() {
    let (chain, _laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let windows = Hand::new(&chain, ADA, PHONE).in_windows(3);
    let ops = windows[0].machine.sent.clone();
    let times = |sent: &[String], op: &str| sent.iter().filter(|sent| *sent == op).count();

    assert_eq!(keep_at_once(&windows, false), [Ended::Waits; 3]);
    let offered = [
        "PublishDeviceEntry",
        "PublishKeyPackages",
        "PublishDeviceKeyPackages",
    ];
    assert_eq!(ops.take(), offered);

    assert_eq!(keep_at_once(&windows, true), [Ended::Within; 3]);
    let sent = ops.take();
    assert_eq!(times(&sent, "FoundDeviceGroup"), 1, "{sent:?}");
    assert_eq!(times(&sent, "SetAccountMlsKey"), 1, "{sent:?}");

    windows[1].sends.set(false);
    windows[1].say("from another window").unwrap();
    let kept = windows[1].machine.kept.clone();
    let kept = || {
        kept.borrow()
            .keys()
            .filter(|name| name.starts_with("mls/archive/"))
            .count()
    };
    let entered = kept();
    assert!(
        entered > 0,
        "it entered the room and sent nothing of it yet"
    );
    archive_at_once(&windows);
    assert_eq!(times(&ops.take(), "ArchiveAt"), entered);
    assert_eq!(kept(), 0);
    desk.say("got it").unwrap();
    assert_eq!(windows[2].reads()[2..], ["from another window", "got it"]);
}

#[test]
fn windows_of_one_app_that_seal_a_room_at_once_seal_it_once_and_each_reads_on() {
    let chain = network();
    let laptop = Hand::new(&chain, ADA, LAPTOP);
    let desk = Hand::new(&chain, BO, DESK);
    assert!(laptop.open_chat() && desk.open_chat());
    let windows = laptop.in_windows(3);
    assert_eq!(keep_at_once(&windows, false), [Ended::Within; 3]);
    let ops = windows[0].machine.sent.clone();
    ops.take();

    seal_at_once(&windows);
    let sent = ops.take();
    let seals = sent.iter().filter(|sent| *sent == "SealGroup");
    assert_eq!(seals.count(), 1, "{sent:?}");
    archive_at_once(&windows);
    desk.say("hello").unwrap();
    for window in &windows {
        assert_eq!(window.reads(), ["hello"]);
    }
}

#[test]
fn windows_of_one_app_that_commit_at_once_send_no_commit_in_vain_and_each_reads_on() {
    let (_, laptop, desk) = talking_to_new_keys();
    let windows = laptop.in_windows(3);
    assert_eq!(keep_at_once(&windows, false), [Ended::Within; 3]);
    let ops = windows[0].machine.sent.clone();
    ops.take();
    let before = desk.epoch();

    commit_at_once(&windows);
    let sent = ops.take();
    let commits = sent.iter().filter(|sent| *sent == "Commit").count();
    let landed = desk.epoch() - before;
    assert!(landed > 0, "the room owed a commit");
    assert_eq!(commits as u64, landed, "{sent:?}");
    desk.say("got it").unwrap();
    for window in &windows {
        assert_eq!(window.reads(), ["hello", "hi", "got it"]);
    }
}

#[test]
fn a_device_alone_in_its_account_that_cannot_follow_a_room_starts_it_again_and_both_read_on() {
    let (_, laptop, desk) = overtaken_by_its_own_commit();
    let said = "no reader adds an account that has its seat";
    assert_eq!(laptop.lost(), Some(Lost::OwnSeat), "{said}");

    laptop.restart();
    assert_eq!(laptop.lost(), None);
    laptop.say("again").unwrap();
    desk.say("at last").unwrap();
    assert_eq!(laptop.reads(), ["hello", "hi", "again", "at last"]);
    assert_eq!(desk.reads(), ["sealed", "sealed", "again", "at last"]);
}

#[test]
fn a_device_that_cannot_follow_a_room_waits_while_another_of_its_account_may_read_on() {
    let (chain, laptop, _) = overtaken_by_its_own_commit();
    approve(&chain, LAPTOP, PHONE);
    Hand::new(&chain, ADA, PHONE).open_chat();
    assert_eq!(laptop.lost(), None, "the phone may hold what it lacks");
}

#[test]
fn two_apps_on_one_signing_key_take_the_account_from_each_other_at_a_press_alone() {
    let (chain, laptop, _desk) = talking();
    let other = new_keys(&chain, ADA, LAPTOP);
    assert!(other.open_chat(), "an app enters as it starts");
    assert!(!laptop.open_chat(), "one that had entered leaves it be");
    assert!(other.open_chat());
    assert!(laptop.press());
    assert!(!other.open_chat());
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
fn a_post_from_before_the_group_moved_is_heard_where_both_land_as_the_room_is_read() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    phone.open_chat();
    laptop.open_chat();
    assert!(phone.open_chat());
    assert_eq!(desk.reads(), ["hello", "hi"]);
    let before = desk.epoch();
    let held = desk.held();
    desk.machine.answers_the_next_group_last.set(true);
    let mut reading = Box::pin(desk.standing(&held));
    let read = reading.as_mut().now_or_never();
    assert!(read.is_none(), "the posts were answered, the group was not");
    phone.say("from the phone").unwrap();
    remove(&chain, PHONE, LAPTOP);
    assert!(phone.open_chat(), "it moves its seat to a new key");
    assert!(desk.epoch() > before);

    block_on(reading).unwrap();
    let kept = block_on(kept_posts::<Rooms>(&desk.machine, &held, DM, &[3])).unwrap();
    assert_eq!(kept.len(), 1, "no archive had to open it");
}

#[test]
fn an_accounts_only_device_that_changes_its_signing_key_keeps_its_seats_and_every_post() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, MOVED);
    remove(&chain, LAPTOP, LAPTOP);
    let laptop = laptop.signs_by(MOVED);
    assert!(laptop.open_chat(), "it takes over the seat its key holds");
    assert_eq!(laptop.old_seats(), 0);
    desk.say("still you?").unwrap();
    laptop.say("the same laptop").unwrap();
    let all = ["hello", "hi", "still you?", "the same laptop"];
    assert_eq!(laptop.reads(), all);
    assert_eq!(desk.reads(), all);
}

#[test]
fn a_post_is_not_sealed_while_the_other_person_offers_no_key_to_seat_them_by() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, MOVED);
    remove(&chain, LAPTOP, LAPTOP);
    let waits = desk.say("are you there?").unwrap_err();
    assert_eq!(waits.message, unseated().message);
    assert_eq!(desk.reads(), ["hello", "hi"]);

    let laptop = laptop.signs_by(MOVED);
    assert!(laptop.open_chat());
    desk.say("are you there?").unwrap();
    assert_eq!(laptop.reads().last().unwrap(), "are you there?");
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
fn a_room_whose_people_lost_every_device_starts_again_and_both_read_on() {
    let (chain, laptop, desk) = talking();
    drop((laptop, desk));
    let laptop = new_keys(&chain, ADA, LAPTOP);
    assert!(laptop.open_chat());
    assert_eq!(laptop.lost(), None, "the peer's leaf is still live");
    let desk = new_keys(&chain, BO, DESK);
    assert!(desk.open_chat());
    let lost = [laptop.lost(), desk.lost()];
    assert_eq!(lost, [Some(Lost::NoSeat); 2], "no leaf of the room is live");

    laptop.restart();
    assert_eq!(desk.lost(), None);
    laptop.say("again").unwrap();
    desk.say("at last").unwrap();
    let all = ["sealed", "sealed", "again", "at last"];
    assert_eq!(laptop.reads(), all);
    assert_eq!(desk.reads(), all);
}

#[test]
fn a_device_whose_accounts_other_device_is_asleep_starts_a_room_again_and_writes_by_itself() {
    let (chain, laptop, desk) = talking();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(!phone.open_chat(), "the laptop has not let it in");
    assert_eq!(phone.lost(), None, "the laptop may only be asleep");

    phone.say("from the phone alone").unwrap();
    desk.say("I read it").unwrap();
    let after = ["sealed", "sealed", "from the phone alone", "I read it"];
    assert_eq!(phone.reads(), after);
    let all = ["hello", "hi", "from the phone alone", "I read it"];
    assert_eq!(desk.reads(), all);

    laptop.open_chat();
    assert_eq!(laptop.reads(), all, "the account's leaf was added beside");
    laptop.say("awake again").unwrap();
    assert!(phone.open_chat());
    let all = [&all[..], &["awake again"]].concat();
    assert_eq!(phone.reads(), all);
    assert_eq!(desk.reads(), all);
}

#[test]
fn a_device_that_cannot_enter_by_its_accounts_leaf_yet_goes_on_by_its_own_and_uses_no_key_twice() {
    let (chain, laptop, desk) = talking();
    let phone = started_again_on_the_phone_alone(&chain);
    laptop.open_chat();
    assert!(phone.open_chat(), "the laptop let it in and opened no room");
    phone.reads();
    let (by_the_accounts_leaf, first) = phone.seals_one_by_the_accounts_leaf_and_at();
    assert!(!by_the_accounts_leaf);
    phone.say("one").unwrap();
    phone.say("two").unwrap();
    phone.reads();
    let after_two = phone.seals_one_by_the_accounts_leaf_and_at();
    assert_eq!(after_two, (false, first + 3));
    let all = ["hello", "hi", "from the phone", "one", "two"];
    assert_eq!(desk.reads(), all);

    laptop.say("awake").unwrap();
    let all = [&all[..], &["awake"]].concat();
    assert_eq!(laptop.reads(), all);
    assert_eq!(phone.reads(), all);
    let (by_the_accounts_leaf, _) = phone.seals_one_by_the_accounts_leaf_and_at();
    assert!(by_the_accounts_leaf, "from what the laptop kept of it");
    phone.say("by the same leaf").unwrap();
    let all = [&all[..], &["by the same leaf"]].concat();
    assert_eq!(desk.reads(), all);
    assert_eq!(laptop.reads(), all);
}

#[test]
fn a_device_that_reads_by_what_a_sibling_kept_on_its_own_leaf_writes_there_too() {
    let (chain, laptop, desk) = talking();
    let phone = started_again_on_the_phone_alone(&chain);
    laptop.open_chat();
    assert!(phone.open_chat());
    approve(&chain, LAPTOP, TABLET);
    let tablet = Hand::new(&chain, ADA, TABLET);
    tablet.open_chat();
    phone.open_chat();
    assert!(tablet.open_chat());
    let all = ["hello", "hi", "from the phone"];
    assert_eq!(tablet.reads(), all);
    tablet.say("from the tablet").unwrap();
    assert_eq!(desk.reads()[2..], ["from the phone", "from the tablet"]);
    assert_eq!(phone.reads()[2..], ["from the phone", "from the tablet"]);
}

#[test]
fn what_was_archived_before_chat_was_renamed_opens_once_the_sleeping_device_wakes_after_it() {
    let (chain, laptop, desk) = talking_on::<BeforeTheRename>(network_where(true));
    let laptop = laptop.with_chat_named::<Now>();
    let desk = desk.with_chat_named::<Now>();
    let phone = started_again_on_the_phone_alone(&chain);

    laptop.open_chat();
    assert!(phone.open_chat());
    let all = ["hello", "hi", "from the phone"];
    assert_eq!(phone.reads(), all);
    assert_eq!(laptop.reads(), all);
    assert_eq!(desk.reads(), all);
}

#[test]
fn an_archive_row_that_does_not_open_closes_its_own_posts_alone() {
    let (chain, laptop, _desk) = talking();
    spoil_the_archive(&chain);
    let phone = started_again_on_the_phone_alone(&chain);

    laptop.open_chat();
    assert!(phone.open_chat());
    assert_eq!(phone.reads(), ["sealed", "sealed", "from the phone"]);
    assert_eq!(laptop.reads(), ["hello", "hi", "from the phone"]);
}

#[test]
fn what_a_device_kept_opens_with_the_node_out_of_reach() {
    let (_chain, laptop, desk) = talking();
    laptop.say("on Saturday?").unwrap();
    let held = desk.held();
    desk.machine.offline.set(true);
    let opened = block_on(open_posts::<Rooms>(&desk.machine, &held, DM, &[1, 2, 3])).unwrap();
    let opens = opened.values();
    let opens = opens.map(|opened| matches!(opened, Opened::Said(_)));
    assert_eq!(opens.collect::<Vec<_>>(), [true, true, false]);
}

#[test]
fn a_start_the_connection_cut_off_is_made_by_the_next_send_whether_or_not_the_first_op_lands() {
    for first_op_lands_late in [false, true] {
        let (chain, _laptop, desk) = talking();
        approve(&chain, LAPTOP, PHONE);
        let phone = Hand::new(&chain, ADA, PHONE);
        assert!(!phone.open_chat());
        phone.machine.connection_drops.set(true);
        phone.say("cut off").unwrap_err();
        phone.machine.offline.set(false);
        if !first_op_lands_late {
            phone.machine.unheard.take();
        }

        let phone = phone.closed();
        phone.say("from the phone").unwrap();
        let all = ["hello", "hi", "from the phone"];
        assert_eq!(desk.reads(), all);
        desk.say("got it").unwrap();
        assert_eq!(phone.reads()[2..], ["from the phone", "got it"]);
    }
}

#[test]
fn a_room_only_a_sleeping_device_holds_starts_again_and_its_posts_come_back_as_that_one_wakes() {
    let (chain, laptop, desk) = talking();
    drop(desk);
    let desk = new_keys(&chain, BO, DESK);
    assert!(desk.open_chat());
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    assert!(
        phone.press(),
        "it enters its account with the laptop asleep"
    );
    let lost = [phone.lost(), desk.lost()];
    assert_eq!(
        lost,
        [Some(Lost::NoSeat); 2],
        "no leaf is on a key that stands"
    );

    phone.restart();
    phone.say("again").unwrap();
    desk.say("at last").unwrap();
    let after = ["sealed", "sealed", "again", "at last"];
    assert_eq!(phone.reads(), after);
    assert_eq!(desk.reads(), after);

    laptop.open_chat();
    phone.open_chat();
    assert!(laptop.open_chat());
    let all = ["hello", "hi", "again", "at last"];
    assert_eq!(laptop.reads(), all);
    assert_eq!(phone.reads(), all, "the laptop shared the key it held");
}

#[test]
fn of_two_devices_starting_a_room_again_at_once_one_does_and_the_other_reads_on_in_it() {
    let (chain, laptop, desk) = talking();
    drop((laptop, desk));
    let laptop = new_keys(&chain, ADA, LAPTOP);
    let desk = new_keys(&chain, BO, DESK);
    assert!(laptop.open_chat() && desk.open_chat());
    let (held, host) = (desk.held(), &desk.machine);
    let (ended, _) = block_on(desk.standing(&held)).unwrap();
    let ended = ended.unwrap();
    laptop.restart();
    block_on(restart::<Rooms>(host, &held, DM, &ended)).unwrap();
    laptop.say("one room").unwrap();
    desk.say("one room indeed").unwrap();
    assert_eq!(
        laptop.reads(),
        ["sealed", "sealed", "one room", "one room indeed"]
    );
}

#[test]
fn a_device_added_after_a_room_started_again_opens_the_posts_of_both_its_groups() {
    let (chain, laptop, desk) = talking();
    laptop.restart();
    desk.say("after").unwrap();
    let all = ["hello", "hi", "after"];
    assert_eq!(laptop.reads(), all);
    assert_eq!(desk.reads(), all);
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    phone.open_chat();
    laptop.open_chat();
    assert!(phone.open_chat());
    assert_eq!(phone.reads(), all);
}

#[test]
fn a_device_that_slept_through_the_end_of_a_group_reads_it_to_its_last_post() {
    let (_, laptop, desk) = talking();
    laptop.say("before the end").unwrap();
    laptop.restart();
    laptop.say("after it").unwrap();
    let all = ["hello", "hi", "before the end", "after it"];
    assert_eq!(desk.reads(), all);
    desk.say("caught up").unwrap();
    assert_eq!(laptop.reads()[4], "caught up");
}

#[test]
fn an_epoch_entered_before_the_app_was_closed_is_archived_at_the_next_opening() {
    let chain = network();
    let laptop = Hand::new(&chain, ADA, LAPTOP);
    let desk = Hand::new(&chain, BO, DESK);
    assert!(laptop.open_chat() && desk.open_chat());
    laptop.sends.set(false);
    laptop.seal();
    desk.say("hello").unwrap();
    laptop.say("hi").unwrap();
    let laptop = laptop.closed();
    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    phone.open_chat();
    laptop.open_chat();
    assert!(phone.open_chat());
    assert_eq!(phone.reads(), ["hello", "hi"]);
    let kept = laptop.machine.kept.borrow();
    let waiting = kept.keys().any(|name| name.starts_with("mls/archive/"));
    assert!(!waiting, "what the chain has is not kept to send");
}

#[test]
fn the_epochs_that_wait_are_archived_at_once_and_a_refused_one_holds_up_no_other() {
    let (chain, mut laptop, _desk) = talking_to_new_keys();
    laptop.sends.set(false);
    assert!(laptop.commit().unwrap());
    let desk = new_keys(&chain, BO, DESK);
    assert!(desk.open_chat());
    assert!(laptop.commit().unwrap());
    let waiting = |laptop: &Hand| {
        let kept = laptop.machine.kept.borrow();
        let waiting = kept.keys().filter(|name| name.starts_with("mls/archive/"));
        waiting.count()
    };
    let kept = waiting(&laptop);
    assert!(kept > 1, "an epoch of each commit");

    laptop.sends.set(true);
    laptop.machine.sends_out = Some(Out::default());
    laptop.machine.refuses_the_next.set(true);
    laptop.archive();
    let most = laptop.machine.sends_out.as_ref().map(|out| out.most.get());
    assert_eq!(most, Some(kept), "none waits for another's block");
    assert_eq!(waiting(&laptop), 1, "the refused one is sent again");
    laptop.archive();
    assert_eq!(waiting(&laptop), 0);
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
fn the_words_open_beside_each_archive_key_which_computers_run_the_network() {
    let (chain, laptop, _desk) = talking();
    let ops = laptop.machine.sent.clone();
    let shares = || {
        let sent = ops.take();
        sent.iter().filter(|sent| *sent == "ShareSecret").count()
    };
    ops.take();
    assert!(laptop.open_chat());
    assert_eq!(shares(), 0, "an account with no words is left none");

    write_words_down(&chain);
    assert!(laptop.open_chat());
    assert!(laptop.open_chat());
    assert_eq!(shares(), 1, "it stands from the first pass on");
    let known = opened_by_the_words(&chain);
    assert_eq!(
        left_beside(&chain, &known[0]),
        Some(vec![COMPUTER.to_vec()])
    );

    approve(&chain, LAPTOP, PHONE);
    let phone = Hand::new(&chain, ADA, PHONE);
    phone.open_chat();
    assert!(laptop.open_chat());
    let moved = opened_by_the_words(&chain);
    assert!(
        moved[0].epoch > known[0].epoch,
        "letting the phone in moved it on"
    );
    assert_eq!(
        left_beside(&chain, &moved[0]),
        Some(vec![COMPUTER.to_vec()])
    );
}

#[test]
fn a_post_of_an_epoch_no_lost_device_entered_opens_the_first_time_it_is_read_by_the_words() {
    let chain = network();
    let laptop = Hand::new(&chain, ADA, LAPTOP);
    let desk = Hand::new(&chain, BO, DESK);
    assert!(laptop.open_chat() && desk.open_chat());
    write_words_down(&chain);
    assert!(laptop.open_chat());
    laptop.seal();
    laptop.say("hello").unwrap();
    let epoch = || {
        let group = block_on(group::<Rooms>(&desk.machine, DM));
        group.unwrap().unwrap().epoch
    };
    let entered = epoch();
    drop(laptop);
    desk.say("hi").unwrap();
    assert!(epoch() > entered, "the desk moved the room on as it joined");

    let phone = joined_by_the_words(&chain, PHONE);
    assert!(phone.press());
    assert_eq!(phone.reads(), ["hello", "hi"]);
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

    let windows = laptop.in_windows(1);
    assert!(windows[0].open_chat());
    assert!(
        !windows[0].machine.takes_turns_at(PASS),
        "the two it cannot seal to are nothing it owes"
    );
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
