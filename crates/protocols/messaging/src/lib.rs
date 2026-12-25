//! messaging-protocol: what crosses a link to the `crosspond/messaging` role. Each write in a
//! linked room or a direct room with a user there, as its author wrote it, and every file a post or
//! an edit attaches named by its chunks, which the receiving network fetches by crosspond's Request.
use abi::carrier::crosspond::LinkId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::{AccountNumber, Block, Notice};
use program::{Error, ExecCtx, MessageId};
use protocol::{Peer, Protocol, Sending, Version};

include!(concat!(env!("OUT_DIR"), "/versions.rs"));

impl Protocol for Op {
    const ROLE: &'static str = "crosspond/messaging";
    const VERSIONS: &'static [Version] = VERSIONS;
    type Answer = Answer;

    fn records() -> &'static [&'static [u8]] {
        RECORDS
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Post {
        room: String,
        message_id: String,
        thread: Option<Named>,
        blocks: Vec<Block>,
        files: Vec<File>,
    } = 0,
    Notify {
        room: String,
        message_id: String,
        thread: Option<Named>,
        notice: Notice,
    } = 1,
    Edit {
        room: String,
        message: Named,
        blocks: Vec<Block>,
        base_rev: Option<u32>,
        files: Vec<File>,
    } = 2,
    Delete {
        room: String,
        message: Named,
    } = 3,
    React {
        room: String,
        message: Named,
        emoji: String,
        on: bool,
    } = 4,
    Seats {
        room: String,
        first: bool,
        seated: Vec<AccountNumber>,
        risen: Vec<AccountNumber>,
    } = 5,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answer {
    Taken = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Named {
    Here(String) = 0,
    There(String) = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct File {
    pub path: String,
    pub snapshot: [u8; 32],
    pub size: u64,
    pub chunks: Vec<Chunk>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Chunk {
    pub sha256: [u8; 32],
    pub len: u64,
}

/// A post in a linked room, under its id there, in the thread of the message it names.
pub struct Post {
    pub message_id: String,
    pub thread: Option<Named>,
    pub blocks: Vec<Block>,
    pub files: Vec<File>,
}

/// A notice in a linked room, as a post: who it concerns there means no one here.
pub struct Notified {
    pub message_id: String,
    pub thread: Option<Named>,
    pub notice: Notice,
}

/// What a message says from now on, written over the revision its author read.
pub struct Edit {
    pub message: Named,
    pub blocks: Vec<Block>,
    pub base_rev: Option<u32>,
    pub files: Vec<File>,
}

/// The accounts of the sending network that took and left a seat in a linked room, `first` on the
/// first page of all that sit there.
pub struct Seats {
    pub first: bool,
    pub seated: Vec<AccountNumber>,
    pub risen: Vec<AccountNumber>,
}

/// The messages of the messaging protocol: a program that implements each may fill
/// `crosspond/messaging`. `room` is the room of the network that runs the message, and its author is
/// the peer's account.
pub trait Messaging {
    fn post(ctx: &ExecCtx, peer: &Peer, room: String, post: Post) -> Result<(), Error>;
    fn notify(ctx: &ExecCtx, peer: &Peer, room: String, notified: Notified) -> Result<(), Error>;
    fn edit(ctx: &ExecCtx, peer: &Peer, room: String, edit: Edit) -> Result<(), Error>;
    fn delete(ctx: &ExecCtx, peer: &Peer, room: String, message: Named) -> Result<(), Error>;
    fn react(
        ctx: &ExecCtx,
        peer: &Peer,
        room: String,
        message: Named,
        emoji: String,
        on: bool,
    ) -> Result<(), Error>;
    fn seats(ctx: &ExecCtx, peer: &Peer, room: String, seats: Seats) -> Result<(), Error>;
}

pub fn take<M: Messaging>(ctx: &ExecCtx, peer: &Peer, op: Op) -> Result<Answer, Error> {
    let taken = match op {
        Op::Post {
            room,
            message_id,
            thread,
            blocks,
            files,
        } => {
            let post = Post {
                message_id,
                thread,
                blocks,
                files,
            };
            M::post(ctx, peer, room, post)
        }
        Op::Notify {
            room,
            message_id,
            thread,
            notice,
        } => {
            let notified = Notified {
                message_id,
                thread,
                notice,
            };
            M::notify(ctx, peer, room, notified)
        }
        Op::Edit {
            room,
            message,
            blocks,
            base_rev,
            files,
        } => {
            let edit = Edit {
                message,
                blocks,
                base_rev,
                files,
            };
            M::edit(ctx, peer, room, edit)
        }
        Op::Delete { room, message } => M::delete(ctx, peer, room, message),
        Op::React {
            room,
            message,
            emoji,
            on,
        } => M::react(ctx, peer, room, message, emoji, on),
        Op::Seats {
            room,
            first,
            seated,
            risen,
        } => {
            let seats = Seats {
                first,
                seated,
                risen,
            };
            M::seats(ctx, peer, room, seats)
        }
    };
    taken.map(|()| Answer::Taken)
}

/// `about` names the accounts of this network the op mentions, whose cards go with it.
pub fn send(
    ctx: &ExecCtx,
    link: LinkId,
    op: &Op,
    account: AccountNumber,
    told: Option<Vec<u8>>,
    about: Vec<AccountNumber>,
) -> Result<MessageId, Error> {
    protocol::send(
        ctx,
        Sending {
            link,
            op,
            account,
            told,
            about,
        },
    )
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
