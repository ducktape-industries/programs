//! This command line as the libraries' device: its secrets and its member lie on the shelf, its
//! randomness is the computer's, and its ops go out signed by the wallet key.
use std::cell::RefCell;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::marker::PhantomData;

use abi::bulk::{self, Bulk, Step};
use chat_sealed::{Holder, Rooms};
use conversations_sealed::{Sealed, Sent, Words};
use error::Error;
use files_contract::{BlobId, SealedState};
use files_sealed::{FilesHost, Plain, SecretHost, WriteHost};
use mls_keys::{Kept, KeptAt, Names, Store};
use mls_view::recovery::{self, Opened};
use mls_view::{Device, Program};
use program::{Ask, Interface};

use crate::net::{Landed, Net};
use crate::shelf::Shelf;

pub struct Hand<N> {
    pub net: N,
    pub shelf: Shelf,
    pub key: Vec<u8>,
    /// The blobs put since an op that names them landed.
    pub put: RefCell<Vec<BlobId>>,
}

pub async fn asked<A: Ask>(net: &impl Net, ask: A) -> Result<A::Reply, Error> {
    let query: <A::Program as Interface>::Query = ask.into();
    let program = <A::Program as Interface>::NAME;
    let answer = net.ask(program, abi::encode(&query)).await?;
    let reply = abi::decode(&answer).map_err(program::kernel::error_from)?;
    let other = || program::wrong_state(format!("{program} answered another question"));
    A::answer(reply).ok_or_else(other)
}

/// Ops of files as one op, which the network keeps whole or not at all.
fn as_one(ops: &[files_contract::Op]) -> (&'static str, Vec<u8>) {
    let step = |op: &files_contract::Op| Step {
        target: files_contract::PROGRAM.to_owned(),
        payload: abi::encode(op),
        fills: Vec::new(),
    };
    match ops {
        [only] => (files_contract::PROGRAM, abi::encode(only)),
        several => {
            let steps = several.iter().map(step).collect();
            (bulk::PROGRAM, abi::encode(&Bulk { steps }))
        }
    }
}

impl<N: Net> Hand<N> {
    pub async fn landed_as_one(
        &self,
        ops: &[files_contract::Op],
        folder: &str,
        done: impl Fn(&SealedState) -> bool,
    ) -> Result<Option<SealedState>, Error> {
        let (program, op) = as_one(ops);
        let sent = self.net.send(program, op);
        let shown = async || Ok(files_sealed::state(self, folder).await?.filter(&done));
        seen(sent.await, shown).await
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
        self.shelf.keep(recovery::SECRET, &abi::encode(&opened))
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
        let name = format!("secret {name}");
        if let Some(kept) = self.shelf.kept(&name)? {
            let other_length = |_| Error::new("device_store", "a kept secret has another length");
            return kept.try_into().map_err(other_length);
        }
        let made = self.random32().await?;
        self.shelf.keep(&name, &made)?;
        Ok(made)
    }

    async fn kept(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.shelf.kept(&format!("kept {name}"))
    }

    async fn keep(&self, name: &str, value: Vec<u8>) -> Result<(), Error> {
        self.shelf.keep(&format!("kept {name}"), &value)
    }

    async fn remove(&self, name: &str) -> Result<(), Error> {
        self.shelf.remove(&format!("kept {name}"))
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
        asked(&self.net, ask).await
    }

    async fn recovered(&self) -> Result<Vec<Opened>, Error> {
        let Some(kept) = self.shelf.kept(recovery::SECRET)? else {
            return Ok(Vec::new());
        };
        abi::decode(&kept).map_err(program::kernel::error_from)
    }

    async fn seals_to_recovery_keys(&self) -> bool {
        true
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
        self.shelf.kept(&format!("folder {name}"))
    }

    async fn keep_secret(&self, name: &str, value: Option<Vec<u8>>) -> Result<(), Error> {
        let name = format!("folder {name}");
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
) -> Result<Option<T>, Error> {
    match landed {
        Landed::Applied(_) => shown().await,
        Landed::Refused(refusal) => Err(refusal),
        Landed::Unknown(error) => match shown().await? {
            Some(there) => Ok(Some(there)),
            None => Err(error),
        },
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

/// This device's member of chat's rooms, kept on the shelf.
pub struct ByHand<N>(PhantomData<N>);

const ROOMS: Names = Names {
    device_secret: "rooms/device",
    state_key: "rooms/key",
    state: "rooms/state",
};

impl<N: Net> Holder for ByHand<N> {
    type Host = Hand<N>;
    type Kept = Kept;
    type Keys<'a> = KeptAt<'a, Hand<N>>;

    fn words() -> Words {
        Words {
            unopened: "this message does not open on this device",
            waits: "this device has not joined this conversation yet",
            not_live: "this device's key is not on the network yet",
            not_landed: "no block took this conversation's encryption in time",
        }
    }

    async fn open(host: &Hand<N>, chain: Vec<u8>, account: u64) -> Result<Kept, Error> {
        let group_id = <Sealed<Rooms<Self>> as Program>::group_id;
        Kept::open(host, ROOMS, chain, account, group_id).await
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
        op: conversations_contract::Op,
        shown: impl AsyncFnMut() -> Result<Option<T>, Error>,
    ) -> Result<Option<T>, Error> {
        let sent = (host.net).send(conversations_contract::PROGRAM, abi::encode(&op));
        seen(sent.await, shown).await
    }
}
