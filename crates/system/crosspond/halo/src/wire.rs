//! What two networks' relays say on a `crosspond/relay` stream: one-way letters, or an older
//! relay's asks and their answers, each framed as a big-endian u32 length and the borsh bytes.
use abi::prove::Changes;
use abi::role::halo::StreamId;
use abi::{AccountNumber, BLOCK_BYTES, BlobId, NetworkId, Refusal};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_contract::{
    Asking, Coordinators, Header, Link, LinkId, Op, Rows, StateProof, Version,
};
use program::{Ctx, Error};

use crate::hosted;

const LENGTH: usize = 4;
const META_BYTES: usize = u16::MAX as usize;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Meta {
    Link(LinkId),
    Pairing {
        network: NetworkId,
        peer: LinkId,
    },
    Reads(LinkId),
    Message {
        link: LinkId,
        collects: bool,
        version: Version,
    },
    Versions {
        link: LinkId,
        known: Vec<Version>,
    },
    Letters {
        link: LinkId,
        collects: bool,
        version: Version,
        first: Vec<u8>,
        more: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Letter {
    Land(Box<Op>),
    Wants(Wants),
    Unspoken {
        role: String,
    },
    Unserved {
        request: u64,
        why: String,
    },
    Blob {
        request: u64,
        kind: String,
        len: u64,
    },
    Part(Vec<u8>),
    Records(Vec<(String, Version)>),
    Unrecorded {
        version: Version,
    },
    Carries(Vec<Rows>),
    Knows(Vec<Version>),
}

impl Letter {
    pub fn land(op: Op) -> Letter {
        Letter::Land(Box::new(op))
    }

    pub fn rows(link: LinkId, rows: Rows) -> Letter {
        Letter::land(Op::Rows { link, rows })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wants {
    pub pictures: Vec<(AccountNumber, BlobId)>,
    pub hearing: Vec<String>,
    pub carriages: Vec<Asking>,
}

pub fn opening<'a>(
    link: LinkId,
    collects: bool,
    version: Version,
    letters: &[&'a Letter],
) -> (Meta, Vec<&'a Letter>) {
    let meta = |first: Vec<u8>, more: bool| Meta::Letters {
        link,
        collects,
        version,
        first,
        more,
    };
    let room = META_BYTES - abi::encode(&meta(Vec::new(), true)).len();
    let mut first = Vec::new();
    let mut held = 0;
    for letter in letters {
        let frame = framed(*letter);
        if first.len() + frame.len() > room {
            break;
        }
        first.extend(frame);
        held += 1;
    }
    let rest = letters[held..].to_vec();
    (meta(first, !rest.is_empty()), rest)
}

impl Wants {
    pub fn is_empty(&self) -> bool {
        self.pictures.is_empty() && self.hearing.is_empty() && self.carriages.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Ask {
    Link,
    Outbound,
    Land(Box<Op>),
    Opened {
        after: Option<[u8; 32]>,
    },
    Join(Box<Op>),
    Deliveries {
        theirs: Box<Link>,
    },
    Acks {
        theirs: Box<Link>,
        still: Vec<u64>,
    },
    Waiting {
        after: Option<AccountNumber>,
    },
    Pictures {
        wanted: Vec<(AccountNumber, BlobId)>,
    },
    Spoken {
        role: String,
    },
    Carry {
        asking: Box<Asking>,
    },
    Changes {
        after: Option<u64>,
    },
    Meeting {
        known: Option<u64>,
    },
    /// Who the network is that this relay speaks for, for one that has its address.
    Founded,
    /// The row that keeps the asking network out.
    KeptOut,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Speech {
    pub height: u64,
    pub header: Header,
    pub versions: Vec<Version>,
    pub proof: StateProof,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Paired {
    pub link: LinkId,
    pub header: Header,
    pub proof: StateProof,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Read {
    pub height: u64,
    pub header: Header,
    pub level: u8,
    pub proof: StateProof,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Meeting {
    pub height: u64,
    pub header: Header,
    pub meeting: Coordinators,
    pub proof: StateProof,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct KeptOut {
    pub header: Header,
    /// The bytes of the row as it stands.
    pub refused: Vec<u8>,
    pub proof: StateProof,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Told {
    Link(Option<Link>),
    Outbound(Vec<u64>),
    Landed(Result<(), Refusal>),
    Opened {
        paired: Vec<Paired>,
        next: Option<[u8; 32]>,
    },
    Due(Option<Box<Op>>),
    Reads(Option<Read>),
    Waiting {
        waiting: Vec<(AccountNumber, BlobId)>,
        next: Option<AccountNumber>,
    },
    Spoken(Option<Box<Speech>>),
    Carrying(Result<(String, u64), Refusal>),
    Part(Vec<u8>),
    Changes(Changes),
    Meeting(Option<Box<Meeting>>),
    Founded(Result<Box<Op>, Refusal>),
    KeptOut(Option<Box<KeptOut>>),
}

pub fn framed<T: BorshSerialize>(value: &T) -> Vec<u8> {
    let body = abi::encode(value);
    let length = u32::try_from(body.len()).unwrap_or(u32::MAX);
    [length.to_be_bytes().as_slice(), &body].concat()
}

#[derive(Default)]
pub struct Frames {
    buffered: Vec<u8>,
}

impl Frames {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffered.extend_from_slice(bytes);
    }

    fn length(&self) -> Option<usize> {
        let head = self.buffered.get(..LENGTH)?;
        Some(u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize)
    }

    fn holds_one(&self) -> bool {
        let held = self.buffered.len().saturating_sub(LENGTH);
        self.length()
            .is_some_and(|length| length > BLOCK_BYTES || length <= held)
    }

    pub fn next<T: BorshDeserialize>(&mut self) -> Result<Option<T>, Error> {
        let Some(length) = self.length() else {
            return Ok(None);
        };
        let past_a_block = length > BLOCK_BYTES;
        if past_a_block {
            return Err(program::invalid(format!(
                "a crosspond frame of {length} bytes is past a block's"
            )));
        }
        let Some(body) = self.buffered.get(LENGTH..LENGTH + length) else {
            return Ok(None);
        };
        let value = abi::decode(body).map_err(program::kernel::error_from)?;
        self.buffered.drain(..LENGTH + length);
        Ok(Some(value))
    }
}

/// What only the other end can put right: it was not reached, let the stream go, said what cannot be
/// read, or said no.
#[derive(Debug)]
pub struct Theirs(pub Error);

/// Why something between the two ends did not come about, by which of them can put it right. `Away`
/// is the other end's too: each of its computers is off or cut off, so none said anything.
pub enum Failed {
    Ours(Error),
    Theirs(Error),
    Away(Error),
}

impl From<Theirs> for Error {
    fn from(Theirs(error): Theirs) -> Error {
        error
    }
}

impl From<Error> for Failed {
    fn from(error: Error) -> Failed {
        Failed::Ours(error)
    }
}

impl From<Theirs> for Failed {
    fn from(Theirs(error): Theirs) -> Failed {
        Failed::Theirs(error)
    }
}

impl From<Failed> for Error {
    fn from(failed: Failed) -> Error {
        match failed {
            Failed::Ours(error) | Failed::Theirs(error) | Failed::Away(error) => error,
        }
    }
}

pub struct Stream {
    pub id: StreamId,
    frames: Frames,
    more: bool,
}

impl Stream {
    pub fn new(id: StreamId) -> Stream {
        Stream {
            id,
            frames: Frames::default(),
            more: true,
        }
    }

    pub fn opened_with(id: StreamId, first: &[u8], more: bool) -> Stream {
        let mut frames = Frames::default();
        frames.push(first);
        Stream { id, frames, more }
    }

    pub fn waits_on_no_one(&self) -> bool {
        !self.more || self.frames.holds_one()
    }

    pub async fn send<T: BorshSerialize>(&self, ctx: &Ctx, value: &T) -> Result<(), Theirs> {
        let written = hosted::write(ctx, self.id, framed(value)).await;
        written.map_err(Theirs)
    }

    pub async fn finish(&self, ctx: &Ctx) -> Result<(), Theirs> {
        hosted::finish(ctx, self.id).await.map_err(Theirs)
    }

    async fn read(&self, ctx: &Ctx) -> Result<Vec<u8>, Theirs> {
        hosted::read(ctx, self.id).await.map_err(Theirs)
    }

    /// Finishes what this end wrote one way, and keeps the stream until its reader finished its own
    /// half: halo cuts a run, even one it has yet to start, whose stream the far end let go before.
    pub async fn said(&self, ctx: &Ctx) -> Result<(), Theirs> {
        self.finish(ctx).await?;
        self.read(ctx).await.map(drop)
    }

    pub async fn next<T: BorshDeserialize>(&mut self, ctx: &Ctx) -> Result<Option<T>, Theirs> {
        loop {
            if let Some(value) = self.frames.next().map_err(Theirs)? {
                return Ok(Some(value));
            }
            if !self.more {
                return Ok(None);
            }
            let bytes = self.read(ctx).await?;
            if bytes.is_empty() {
                return Ok(None);
            }
            self.frames.push(&bytes);
        }
    }

    pub async fn ask(&mut self, ctx: &Ctx, ask: &Ask) -> Result<Told, Theirs> {
        self.send(ctx, ask).await?;
        let closed = || program::wrong_state("the other network's relay closed the stream");
        self.next(ctx).await?.ok_or_else(|| Theirs(closed()))
    }
}
