//! This command line as the libraries' device: its secrets and its members lie on the shelf, its
//! randomness is the computer's, and its ops go out signed by the wallet key.
use std::cell::{OnceCell, RefCell};
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::marker::PhantomData;
use std::rc::Rc;

use abi::Roles;
use borsh::{BorshDeserialize, BorshSerialize};
use chat_sealed::Rooms;
use conversations_sealed::{Client, Holder, Sealed, Sent, Words};
use email_sealed::{Mailboxes, Mailer};
use encryption_role::ROLE as KEEPS_KEYS;
use error::Error;
use files_contract::{BlobId, SealedState};
use files_sealed::{FilesHost, Plain, SecretHost, WriteHost};
use mls_contract::{AccountNumber, Answer, BY_WORDS, ByWords};
use mls_keys::{Kept, KeptAt, Names, Store};
use mls_view::recovery::{self, Opened};
use mls_view::{Device, Program};
use program::implements::Called;
use program::{Act, Ask, Interface};
use secrets_sealed::{Secrets, Unlanded};
use zeroize::Zeroizing;

use crate::net::{Landed, Net, as_one, step};
use crate::shelf::Shelf;

/// One program's hold of this device: a wallet key is a device of its own in each program, so what
/// each keeps lies apart on the shelf, by what stands before its names.
pub struct Hand<N> {
    pub net: Rc<N>,
    pub shelf: Rc<Shelf>,
    pub key: Vec<u8>,
    roles: Rc<OnceCell<Roles>>,
    keeps_under: &'static str,
    /// The blobs put since an op that names them landed.
    pub put: RefCell<Vec<BlobId>>,
}

/// Whoever fills the role `P` is asked by, else the program of its name.
fn who_answers<P: Interface>(roles: &Roles) -> &str {
    let filled = P::ROLE.and_then(|role| roles.get(role));
    filled.map_or(P::NAME, String::as_str)
}

/// What is asked of or sent to `P`, in the bytes its program takes it in.
fn worded<P: Interface>(asked: &impl BorshSerialize) -> Vec<u8> {
    match P::TRAIT {
        Some(of) => Called::sealed(of, asked),
        None => abi::encode(asked),
    }
}

pub async fn asked<A: Ask>(net: &impl Net, ask: A) -> Result<A::Reply, Error> {
    let roles = net.roles().await?;
    asked_of(net, who_answers::<A::Program>(&roles), ask).await
}

async fn asked_of<A: Ask>(net: &impl Net, program: &str, ask: A) -> Result<A::Reply, Error> {
    let query: <A::Program as Interface>::Query = ask.into();
    let answer = net.ask(program, worded::<A::Program>(&query)).await?;
    let reply = abi::decode(&answer).map_err(program::kernel::error_from)?;
    let other = || program::wrong_state(format!("{program} answered another question"));
    A::answer(reply).ok_or_else(other)
}

impl<N: Net> Hand<N> {
    pub fn of(net: N, shelf: Shelf, key: Vec<u8>) -> Self {
        Self {
            net: Rc::new(net),
            shelf: Rc::new(shelf),
            key,
            roles: Rc::default(),
            keeps_under: "",
            put: Default::default(),
        }
    }

    fn that_keeps_under(&self, keeps_under: &'static str) -> Self {
        Self {
            net: self.net.clone(),
            shelf: self.shelf.clone(),
            key: self.key.clone(),
            roles: self.roles.clone(),
            keeps_under,
            put: Default::default(),
        }
    }

    pub fn for_mail(&self) -> Self {
        self.that_keeps_under("mail ")
    }

    pub fn for_secrets(&self) -> Self {
        self.that_keeps_under("secrets ")
    }

    pub fn for_key(&self) -> Self {
        self.that_keeps_under("key ")
    }

    async fn roles(&self) -> Result<&Roles, Error> {
        if let Some(roles) = self.roles.get() {
            return Ok(roles);
        }
        let roles = self.net.roles().await?;
        Ok(self.roles.get_or_init(|| roles))
    }

    pub async fn filling(&self, role: &str) -> Result<Option<String>, Error> {
        let program = self.roles().await?.get(role);
        Ok(program.map(ToString::to_string))
    }

    /// Sends an act of a role to whichever program fills it.
    pub async fn act<A: Act>(&self, act: A) -> Result<(), Error> {
        let program = who_answers::<A::Program>(self.roles().await?);
        let op: <A::Program as Interface>::Op = act.into();
        let sent = self.net.send(program, worded::<A::Program>(&op));
        sent.await.applied().map(drop)
    }

    fn name(&self, kind: &str, name: &str) -> String {
        format!("{}{kind}{name}", self.keeps_under)
    }

    pub async fn landed_as_one(
        &self,
        ops: &[files_contract::Op],
        folder: &str,
        done: impl Fn(&SealedState) -> bool,
    ) -> Result<Option<SealedState>, Error> {
        let of_files = |op| step(files_contract::PROGRAM, abi::encode(op));
        let (program, op) = as_one(ops.iter().map(of_files).collect());
        let sent = self.net.send(&program, op);
        let shown = async || Ok(files_sealed::state(self, folder).await?.filter(&done));
        seen(sent.await, shown).await.map_err(Error::from)
    }

    /// Leaves what was put to the program whose op, now landed, names it: that program alone keeps it
    /// from here on, so it goes from the network with the message or the file it is of.
    pub async fn leaves_what_it_put(&self) {
        let put = self.put.take();
        if put.is_empty() {
            return;
        }
        if let Err(error) = self.net.taken(put).await {
            self.log(&format!(
                "it is on the network, and its bytes stay there even once it is deleted: {}",
                error.message
            ));
        }
    }

    pub fn keep_recovered(&self, opened: &[Opened]) -> Result<(), Error> {
        self.keep_opened(recovery::SECRET, opened)
    }

    pub fn keep_by_words(&self, opened: &[ByWords]) -> Result<(), Error> {
        self.keep_opened(BY_WORDS, opened)
    }

    fn keep_opened<T: BorshSerialize>(&self, name: &str, opened: &[T]) -> Result<(), Error> {
        let opened = Zeroizing::new(abi::encode(&opened));
        self.shelf.keep(&self.name("", name), &opened)
    }

    /// What recovery words opened here for the program this hand is of.
    fn opened<T: BorshDeserialize>(&self, name: &str) -> Result<Vec<T>, Error> {
        let Some(kept) = self.shelf.kept(&self.name("", name))? else {
            return Ok(Vec::new());
        };
        abi::decode(&Zeroizing::new(kept)).map_err(program::kernel::error_from)
    }
}

impl<N: Net> Store for Hand<N> {
    type Turn = ();

    async fn random32(&self) -> Result<[u8; 32], Error> {
        let mut drawn = [0; 32];
        let filled = getrandom::fill(&mut drawn);
        filled.map_err(|error| Error::new("no_randomness", error.to_string()))?;
        Ok(drawn)
    }

    async fn secret(&self, name: &str) -> Result<[u8; 32], Error> {
        let name = self.name("secret ", name);
        if let Some(kept) = self.shelf.kept(&name)? {
            let other_length = |_| Error::new("device_store", "a kept secret has another length");
            return kept.try_into().map_err(other_length);
        }
        let made = self.random32().await?;
        self.shelf.keep(&name, &made)?;
        Ok(made)
    }

    async fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.shelf.kept(&self.name("kept ", name))
    }

    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error> {
        self.shelf.keep(&self.name("kept ", name), &value)
    }

    async fn remove(&self, name: &str) -> Result<(), Error> {
        self.shelf.remove(&self.name("kept ", name))
    }

    async fn shares_turns(&self) -> bool {
        false
    }

    async fn turn(&self, _name: &str) -> Result<(), Error> {
        Ok(())
    }

    fn log(&self, line: &str) {
        eprintln!("ducktape-sealed: {line}");
    }
}

impl<N: Net> Device for Hand<N> {
    const KIND: identity_contract::DeviceKind = identity_contract::DeviceKind::Person;

    async fn chain_id(&self) -> Result<String, Error> {
        Ok(self.shelf.chain().to_owned())
    }

    async fn submit(&self, op: identity_contract::Op) -> Result<(), Error> {
        let sent = self.net.send(identity_contract::PROGRAM, abi::encode(&op));
        sent.await.applied().map(drop)
    }

    async fn query<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        let program = who_answers::<A::Program>(self.roles().await?);
        asked_of(&*self.net, program, ask).await
    }

    async fn recovered(&self) -> Result<Vec<Opened>, Error> {
        self.opened(recovery::SECRET)
    }

    async fn seals_to_recovery_keys(&self) -> bool {
        true
    }

    /// A program from before the validators role reads no question of it, and is asked its own.
    async fn computers(&self) -> Result<Vec<Vec<u8>>, Error> {
        match mls_view::signing(self).await {
            Err(refused) if refused.code == program::code::INVALID_INPUT => {
                self.query(valset_contract::ask::EpochValidators).await
            }
            answered => answered,
        }
    }
}

impl<N: Net> FilesHost for Hand<N> {
    async fn submit_files(&self, op: files_contract::Op) -> Result<Vec<u8>, Error> {
        let sent = self.net.send(files_contract::PROGRAM, abi::encode(&op));
        sent.await.applied()
    }
}

impl<N: Net> SecretHost for Hand<N> {
    async fn secret_at(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.shelf.kept(&self.name("folder ", name))
    }

    async fn keep_secret(&self, name: &str, value: Option<Vec<u8>>) -> Result<(), Error> {
        let name = self.name("folder ", name);
        match value {
            Some(value) => self.shelf.keep(&name, &value),
            None => self.shelf.remove(&name),
        }
    }
}

/// What a sent op left on the network: looked for even where no answer came, since a block may
/// have carried it.
async fn seen<T>(
    landed: Landed,
    mut shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
) -> Result<Option<T>, conversations_sealed::Unlanded> {
    use conversations_sealed::Unlanded;
    let not_seen = match landed {
        Landed::Refused(refusal) => return Err(Unlanded::Refused(refusal)),
        Landed::Applied(_) => Error::new("node_failed", "it landed, and does not read back yet"),
        Landed::Unknown(error) => error,
    };
    match shown().await {
        Ok(Some(there)) => Ok(Some(there)),
        _ => Err(Unlanded::Unanswered(not_seen)),
    }
}

impl<N: Net> WriteHost for Hand<N> {
    async fn chunk(&self, bytes: Vec<u8>) -> Result<BlobId, Error> {
        let id = self.net.put(files_contract::CHUNK, bytes).await?;
        self.put.borrow_mut().push(id);
        Ok(id)
    }

    async fn landed(
        &self,
        op: files_contract::Op,
        folder: &str,
        done: impl Fn(&SealedState) -> bool,
    ) -> Result<Option<SealedState>, Error> {
        self.landed_as_one(&[op], folder, done).await
    }
}

/// What a file of this computer, or what was piped in, holds.
pub enum Source {
    File { file: RefCell<File>, size: u64 },
    Bytes(Vec<u8>),
}

impl<N: Net> Plain<Hand<N>> for Source {
    fn size(&self) -> u64 {
        match self {
            Source::File { size, .. } => *size,
            Source::Bytes(bytes) => bytes.len() as u64,
        }
    }

    async fn read(&self, _host: &Hand<N>, offset: u64, len: u64) -> Result<Vec<u8>, Error> {
        match self {
            Source::File { file, .. } => {
                let mut file = file.borrow_mut();
                let mut read = vec![0; len as usize];
                let whole = file
                    .seek(SeekFrom::Start(offset))
                    .and_then(|_| file.read_exact(&mut read));
                whole.map_err(|error| Error::new("not_read", format!("the file: {error}")))?;
                Ok(read)
            }
            Source::Bytes(bytes) => Ok(bytes[offset as usize..(offset + len) as usize].to_vec()),
        }
    }
}

/// A program whose sealed conversations this device is in, and the words its member stops in.
pub trait Converses: 'static {
    type Over<S: Holder>: Client;
    const WORDS: Words;
}

pub struct InRooms;

impl Converses for InRooms {
    type Over<S: Holder> = Rooms<S>;
    const WORDS: Words = Words {
        unopened: "this message does not open on this device",
        waits: "this device has not joined this conversation yet",
        not_live: "this device's key is not on the network yet",
        not_landed: "no block took this conversation's encryption in time",
    };
}

pub struct InMail;

impl Converses for InMail {
    type Over<S: Holder> = Mailboxes<S>;
    const WORDS: Words = Words {
        unopened: "this mail does not open on this device",
        waits: "this device waits for another of yours to let it open this address",
        not_live: "this device's key is not on the network yet",
        not_landed: "no block took this address's encryption in time",
    };
}

/// This device's member of one program's conversations, kept on the shelf.
pub struct ByHand<N, P>(PhantomData<(N, P)>);

const MEMBER: Names = Names {
    device_secret: "rooms/device",
    state_key: "rooms/key",
    state: "rooms/state",
};

impl<N: Net, P: Converses> Holder for ByHand<N, P> {
    type Host = Hand<N>;
    type Kept = Kept;
    type Keys<'a> = KeptAt<'a, Hand<N>>;

    fn words() -> Words {
        P::WORDS
    }

    async fn open(host: &Hand<N>, chain: Vec<u8>, account: u64) -> Result<Kept, Error> {
        let group_id = <Sealed<P::Over<Self>> as Program>::group_id;
        Kept::open(host, MEMBER, chain, account, group_id).await
    }

    fn keys<'a>(host: &'a Hand<N>, kept: &'a Kept) -> KeptAt<'a, Hand<N>> {
        kept.at(host)
    }

    async fn submit(host: &Hand<N>, op: conversations_contract::Op) -> Sent {
        let sent = (host.net).send(conversations_contract::PROGRAM, abi::encode(&op));
        match sent.await {
            Landed::Applied(_) => Sent::Taken,
            Landed::Refused(refusal) => Sent::Refused(refusal),
            Landed::Unknown(error) => Sent::Unknown(error),
        }
    }

    async fn landed<T>(
        host: &Hand<N>,
        ops: Vec<conversations_contract::Op>,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, conversations_sealed::Unlanded> {
        let steps = ops.iter();
        let steps = steps.map(|op| step(conversations_contract::PROGRAM, abi::encode(op)));
        let (program, op) = as_one(steps.collect());
        seen(host.net.send(&program, op).await, shown).await
    }
}

impl<N: Net> Mailer for ByHand<N, InMail> {
    async fn put(host: &Hand<N>, parts: Vec<Vec<u8>>) -> Result<(), Error> {
        for part in parts {
            let id = host.net.put(email_contract::BODY, part).await?;
            host.put.borrow_mut().push(id);
        }
        Ok(())
    }

    async fn part(host: &Hand<N>, part: &BlobId) -> Result<Vec<u8>, Error> {
        host.net.get(*part).await
    }
}

/// This device's member of its account's group for secrets, kept on the shelf.
pub struct InSecrets<N>(PhantomData<N>);

impl<N: Net> secrets_sealed::Holder for InSecrets<N> {
    type Host = Hand<N>;
    type Kept = Kept;
    type Keys<'a> = KeptAt<'a, Hand<N>>;

    async fn open(host: &Hand<N>, chain: Vec<u8>, account: u64) -> Result<Kept, Error> {
        let group_id = <Secrets<Self> as Program>::group_id;
        Kept::open(host, MEMBER, chain, account, group_id).await
    }

    fn keys<'a>(host: &'a Hand<N>, kept: &'a Kept) -> KeptAt<'a, Hand<N>> {
        kept.at(host)
    }
}

impl<N: Net> secrets_sealed::Client for Hand<N> {
    async fn network(&self) -> Result<Vec<u8>, Error> {
        Ok(mls_view::network(self.shelf.chain()).into_bytes())
    }

    async fn answer<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        self.query(ask).await
    }

    async fn put(&self, copies: Vec<Vec<u8>>) -> Result<Vec<BlobId>, Error> {
        self.net.put_all(secrets_contract::COPY_KIND, copies).await
    }

    async fn land(&self, ops: Vec<secrets_contract::Op>) -> Result<(), Unlanded> {
        let copies = secrets_sealed::copies_in(&ops);
        let of_secrets = |op| step(secrets_contract::PROGRAM, abi::encode(op));
        let steps = ops.iter().map(of_secrets).collect();
        let refused = match self.net.act(steps, copies.clone()).await {
            Landed::Applied(_) => return Ok(()),
            Landed::Unknown(error) => return Err(Unlanded::Otherwise(error)),
            Landed::Refused(refused) => refused,
        };
        let taken_back = self.net.takes_back(secrets_contract::COPY_KIND, copies);
        if let Err(error) = taken_back.await {
            let why = error.message;
            self.log(&format!("copies nobody has stay on the network: {why}"));
        }
        Err(Unlanded::Refused(refused))
    }

    async fn blob(&self, copy: &BlobId) -> Result<Vec<u8>, Error> {
        self.net.get(*copy).await
    }
}

/// This device's member of its account's group for the account's key, kept on the shelf.
pub struct InKey<N>(PhantomData<N>);

impl<N: Net> mls_client::Holder for InKey<N> {
    type Host = Hand<N>;
    type Kept = Kept;
    type Keys<'a> = KeptAt<'a, Hand<N>>;

    async fn open(host: &Hand<N>, chain: Vec<u8>, account: u64) -> Result<Kept, Error> {
        Kept::open(host, MEMBER, chain, account, mls_keys::group_id).await
    }

    fn keys<'a>(host: &'a Hand<N>, kept: &'a Kept) -> KeptAt<'a, Hand<N>> {
        kept.at(host)
    }
}

impl<N: Net> mls_client::Client for Hand<N> {
    async fn send(&self, op: mls_contract::Op) -> Result<(), Error> {
        let mls = who_answers::<mls_contract::Contract>(self.roles().await?);
        let sent = self.net.send(mls, abi::encode(&op));
        sent.await.applied().map(drop)
    }

    async fn by_words(&self) -> Result<Vec<ByWords>, Error> {
        self.opened(BY_WORDS)
    }
}

/// This device as encryption's code runs on it: what is sealed to its account opens by the account's key
/// that it keeps itself.
pub struct OpensByKey<N: Net> {
    pub hand: Hand<N>,
    pub key: mls_client::Slot<InKey<N>>,
    pub me: AccountNumber,
}

impl<N: Net> encryption_client::Client for OpensByKey<N> {
    async fn query<A: Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        Device::query(&self.hand, ask).await
    }

    async fn send(&self, op: encryption_contract::Op) -> Result<(), Error> {
        let encryption = who_answers::<encryption_contract::Contract>(self.hand.roles().await?);
        let sent = self.hand.net.send(encryption, abi::encode(&op));
        sent.await.applied().map(drop)
    }

    async fn open(&self, version: u32, label: Vec<u8>, sealed: Vec<u8>) -> Result<Answer, Error> {
        let asker = self.hand.filling(KEEPS_KEYS).await?.unwrap_or_default();
        let ask = mls_contract::Ask::Open {
            version,
            label,
            sealed,
        };
        mls_client::answer(&self.hand, &self.key, self.me, &asker, &ask).await
    }

    async fn random32(&self) -> Result<[u8; 32], Error> {
        Store::random32(&self.hand).await
    }

    fn log(&self, line: &str) {
        Store::log(&self.hand, line);
    }
}
