//! profile-protocol: what crosses a link to the `crosspond/profile` role. Two networks' profiles
//! tell each other what each shows, one named entry at a time: the op carries the sender's entry and
//! its answer the receiver's under the same name.
use abi::BlobId;
use abi::carrier::crosspond::LinkId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{AccountNumber, Error, ExecCtx, MessageId};
use protocol::{Peer, Protocol, Sending, Version};

include!(concat!(env!("OUT_DIR"), "/versions.rs"));

pub struct Profile;

impl Protocol for Profile {
    const ROLE: &'static str = "crosspond/profile";
    const VERSIONS: &'static [Version] = VERSIONS;
    type Op = Op;
    type Answer = Answer;

    fn records() -> &'static [&'static [u8]] {
        RECORDS
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// What the sending network's profile shows under a name.
    Entry(Entry) = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answer {
    /// What the answering network's profile shows under the name it was told: no value at revision 0
    /// for a name it does not take, whose entry it drops.
    Entry(Entry) = 0,
}

/// What a network's profile shows under a name, none while it shows nothing, at the revision that
/// network counts the name's changes by: of two, the one of the higher revision is the newer, in
/// whatever order they arrive. A new kind of information is a new name, never a new shape.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Entry {
    pub name: String,
    pub revision: u64,
    pub value: Option<Value>,
}

impl Entry {
    pub fn untaken(name: String) -> Entry {
        Entry {
            name,
            revision: 0,
            value: None,
        }
    }
}

/// What an entry holds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Value {
    /// A text.
    Text(String) = 0,
    /// A blob, whose bytes crosspond's `Offer` and `Request` carry.
    Blob(Blob) = 1,
}

/// A blob by its id and length, and its media type, such as `image/png`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Blob {
    pub blob: BlobId,
    pub len: u64,
    pub media: String,
}

/// What a program filling the `crosspond/profile` role does with each op a linked network sends.
pub trait ProfilePeer {
    fn entry(ctx: &ExecCtx, peer: &Peer, theirs: Entry) -> Result<Entry, Error>;
}

pub fn take<M: ProfilePeer>(ctx: &ExecCtx, peer: &Peer, op: Op) -> Result<Answer, Error> {
    match op {
        Op::Entry(theirs) => M::entry(ctx, peer, theirs).map(Answer::Entry),
    }
}

pub fn send(
    ctx: &ExecCtx,
    link: LinkId,
    op: &Op,
    account: AccountNumber,
    told: Option<Vec<u8>>,
) -> Result<MessageId, Error> {
    protocol::send::<Profile>(
        ctx,
        Sending {
            link,
            op,
            account,
            told,
            about: Vec::new(),
        },
    )
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
