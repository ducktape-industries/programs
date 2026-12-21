//! What two networks' relays say on a `crosspond/relay` stream: one-way letters, or an older
//! relay's asks and their answers, each framed as a big-endian u32 length and the borsh bytes.
use abi::prove::Changes;
use abi::role::halo::StreamId;
use abi::{AccountNumber, BLOCK_BYTES, BlobId, NetworkId, Refusal};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_contract::{Asking, Coordinators, Header, Link, LinkId, Op, StateProof, Version};
use program::{Ctx, Error};

use crate::hosted;

const LENGTH: usize = 4;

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
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wants {
    pub pictures: Vec<(AccountNumber, BlobId)>,
    pub hearing: Vec<String>,
    pub carriages: Vec<Asking>,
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

    pub fn next<T: BorshDeserialize>(&mut self) -> Result<Option<T>, Error> {
        let Some(head) = self.buffered.get(..LENGTH) else {
            return Ok(None);
        };
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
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

pub struct Stream {
    pub id: StreamId,
    frames: Frames,
}

impl Stream {
    pub fn new(id: StreamId) -> Stream {
        Stream {
            id,
            frames: Frames::default(),
        }
    }

    pub async fn send<T: BorshSerialize>(&self, ctx: &Ctx, value: &T) -> Result<(), Error> {
        hosted::write(ctx, self.id, framed(value)).await
    }

    pub async fn next<T: BorshDeserialize>(&mut self, ctx: &Ctx) -> Result<Option<T>, Error> {
        loop {
            if let Some(value) = self.frames.next()? {
                return Ok(Some(value));
            }
            let bytes = hosted::read(ctx, self.id).await?;
            if bytes.is_empty() {
                return Ok(None);
            }
            self.frames.push(&bytes);
        }
    }

    pub async fn ask(&mut self, ctx: &Ctx, ask: &Ask) -> Result<Told, Error> {
        self.send(ctx, ask).await?;
        self.next(ctx)
            .await?
            .ok_or_else(|| program::wrong_state("the other network's relay closed the stream"))
    }
}
