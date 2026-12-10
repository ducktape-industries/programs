//! The vault's lane: a node running an inject opens a stream to the vault, asks once and reads the
//! judge's verdict, with the value sealed to that node when admitted. Frames are a big-endian u32
//! length and the borsh bytes, at most a block's bytes.
use abi::BLOCK_BYTES;
use abi::role::halo::{
    Event, FOLLOW, FollowAsk, LANE as LANE_TARGET, LaneAsk, QUERY, QueryAsk, SECRETS, SUBMIT,
    SecretAsk, StreamId,
};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Ctx, Error, QueryCtx};

use crate::{AccountNumber, AskEntry, For, Op, PROGRAM, Query, Reply, To};

pub const LANE: &str = "ducktape-industries/secrets/vault";

const LENGTH: usize = 4;

/// One inject a node asks for: the secret, its run, account, destination, pin and chain height.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Asked {
    pub owner: AccountNumber,
    pub name: String,
    pub at: String,
    pub account: AccountNumber,
    pub dest: String,
    pub pin: Option<[u8; 32]>,
    pub height: u64,
}

/// The vault's answer to one ask.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Told {
    /// The value sealed to the asking node.
    Admitted { sealed: Vec<u8> },
    /// The owner must approve: the node files an ask on chain.
    WaitingOwner,
    /// This vault does not hold the value: the node files an ask on chain.
    WaitingValue,
    /// Refused, with why.
    Refused { why: String },
}

/// What a stream to the vault opens with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Hello {
    /// An inject a node asks for, answered with one `Told`.
    Ask(Asked),
    /// The values a vault hands the newer vault, in frames of `Vec<Handed>` after this one.
    Hand,
}

/// One value a vault hands the newer vault, sealed to that vault's node.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Handed {
    pub owner: AccountNumber,
    pub name: String,
    pub sealed: Vec<u8>,
}

pub fn batches(values: Vec<Handed>) -> Vec<Vec<Handed>> {
    let empty = abi::encode(&Vec::<Handed>::new()).len();
    let mut batches = Vec::new();
    let mut batch = Vec::new();
    let mut size = empty;
    for value in values {
        let more = abi::encode(&value).len();
        let full = size + more > BLOCK_BYTES;
        let started = !batch.is_empty();
        if full & started {
            batches.push(std::mem::take(&mut batch));
            size = empty;
        }
        size += more;
        batch.push(value);
    }
    if !batch.is_empty() {
        batches.push(batch);
    }
    batches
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

    pub fn frame<T: BorshDeserialize>(&mut self) -> Result<Option<T>, Error> {
        let Some(head) = self.buffered.get(..LENGTH) else {
            return Ok(None);
        };
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        if length > BLOCK_BYTES {
            return Err(program::invalid(format!(
                "a vault frame of {length} bytes is past a block's"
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

async fn lane(ctx: &Ctx, ask: &LaneAsk) -> Result<Vec<u8>, Error> {
    ctx.call_raw(LANE_TARGET, abi::encode(ask)).await
}

/// One stream of the lane, from either end.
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

    pub async fn open(ctx: &Ctx, vault: &[u8]) -> Result<Stream, Error> {
        let ask = LaneAsk::Open {
            lane: LANE.to_owned(),
            to: vault.to_vec(),
            at: None,
            meta: Vec::new(),
        };
        let id = abi::decode(&lane(ctx, &ask).await?).map_err(program::kernel::error_from)?;
        Ok(Stream::new(id))
    }

    pub async fn send<T: BorshSerialize>(&self, ctx: &Ctx, value: &T) -> Result<(), Error> {
        let ask = LaneAsk::Write {
            stream: self.id,
            bytes: framed(value),
        };
        lane(ctx, &ask).await.map(drop)
    }

    pub async fn read<T: BorshDeserialize>(&mut self, ctx: &Ctx) -> Result<Option<T>, Error> {
        loop {
            if let Some(value) = self.frames.frame()? {
                return Ok(Some(value));
            }
            let bytes = lane(ctx, &LaneAsk::Read { stream: self.id }).await?;
            if bytes.is_empty() {
                return Ok(None);
            }
            self.frames.push(&bytes);
        }
    }

    pub async fn finish(&self, ctx: &Ctx) -> Result<(), Error> {
        lane(ctx, &LaneAsk::Finish { stream: self.id })
            .await
            .map(drop)
    }
}

pub async fn ask(ctx: &Ctx, vault: &[u8], asked: &Asked) -> Result<Told, Error> {
    let mut stream = Stream::open(ctx, vault).await?;
    stream.send(ctx, &Hello::Ask(asked.clone())).await?;
    let told = stream.read(ctx).await?;
    stream.finish(ctx).await?;
    told.ok_or_else(|| program::wrong_state("the vault closed the stream before it answered"))
}

/// What a node running an inject has of one secret: its value, an ask to wait on, or why not.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    Value(Vec<u8>),
    Waiting,
    Refused(String),
}

async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (PROGRAM.to_owned(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

async fn holder(ctx: &Ctx, owner: AccountNumber, name: &str) -> Result<Option<Vec<u8>>, Error> {
    let query = Query::Holder {
        owner,
        name: name.to_owned(),
    };
    let asked = QueryAsk {
        program: PROGRAM.to_owned(),
        query: abi::encode(&query),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
    match abi::decode(&answer).map_err(program::kernel::error_from)? {
        Reply::Holder(node) => Ok(node),
        _ => Err(program::invalid(
            "secrets answered Holder with another reply",
        )),
    }
}

async fn opened(ctx: &Ctx, sealed: Vec<u8>) -> Result<Vec<u8>, Error> {
    let answer = ctx
        .call_raw(SECRETS, abi::encode(&SecretAsk::Open { sealed }))
        .await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

async fn filed(ctx: &Ctx, node: &[u8], asked: Asked) -> Result<(), Error> {
    let filed = crate::placed_ask_for(ctx, node, &asked.at, asked.owner, &asked.name)?;
    if filed.is_some() {
        return Ok(());
    }
    let op = Op::Ask {
        owner: asked.owner,
        name: asked.name,
        to: To::Node { key: node.to_vec() },
        why: For::Inject {
            at: asked.at,
            account: asked.account,
            dest: asked.dest,
            pin: asked.pin,
        },
    };
    submit(ctx, &op).await
}

pub async fn take(ctx: &Ctx, node: &[u8], asked: Asked) -> Result<Taken, Error> {
    let told = match holder(ctx, asked.owner, &asked.name).await? {
        Some(vault) => ask(ctx, &vault, &asked).await?,
        None => Told::WaitingValue,
    };
    match told {
        Told::Admitted { sealed } => Ok(Taken::Value(opened(ctx, sealed).await?)),
        Told::WaitingOwner | Told::WaitingValue => {
            filed(ctx, node, asked).await?;
            Ok(Taken::Waiting)
        }
        Told::Refused { why } => Ok(Taken::Refused(why)),
    }
}

pub async fn close(
    ctx: &Ctx,
    node: &[u8],
    at: &str,
    secrets: &[(AccountNumber, String)],
) -> Result<(), Error> {
    for (owner, name) in secrets {
        if let Some(id) = crate::placed_ask_for(ctx, node, at, *owner, name)? {
            close_ask(ctx, id).await?;
        }
    }
    Ok(())
}

pub async fn close_ask(ctx: &Ctx, id: u64) -> Result<(), Error> {
    submit(ctx, &Op::Close { id }).await
}

pub fn following(id: u32, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id,
        program: PROGRAM.to_owned(),
        prefixes: vec![crate::asks_of(node)],
    }
}

pub async fn follow(ctx: &Ctx, id: u32, node: &[u8]) -> Result<(), Error> {
    ctx.call_raw(FOLLOW, abi::encode(&following(id, node)))
        .await
        .map(drop)
}

pub fn followed(
    ctx: &QueryCtx,
    id: u32,
    node: &[u8],
    event: &Event,
) -> Result<Option<Vec<AskEntry>>, Error> {
    let keys: Vec<&[u8]> = match event {
        Event::Seeded {
            id: seeded,
            entries,
            ..
        } if *seeded == id => entries.iter().map(|(key, _)| key.as_slice()).collect(),
        Event::Changed {
            id: changed,
            writes,
            ..
        } if *changed == id => writes.iter().map(|(key, _)| key.as_slice()).collect(),
        _ => return Ok(None),
    };
    let mut asks = Vec::new();
    for (_, id) in keys.into_iter().filter_map(crate::ask_written) {
        if let Some(ask) = crate::placed_ask(ctx, node, id)? {
            asks.push(AskEntry { id, ask });
        }
    }
    Ok(Some(asks))
}

#[cfg(test)]
#[test]
fn frames_read_back_whole_and_wait_on_a_short_one() {
    let told = Told::Admitted {
        sealed: b"sealed".to_vec(),
    };
    let bytes = framed(&told);
    let mut frames = Frames::default();
    frames.push(&bytes[..bytes.len() - 1]);
    assert_eq!(frames.frame::<Told>().unwrap(), None);
    frames.push(&bytes[bytes.len() - 1..]);
    assert_eq!(frames.frame::<Told>().unwrap(), Some(told));
    assert_eq!(frames.frame::<Told>().unwrap(), None);
}

#[cfg(test)]
#[test]
fn handed_values_pack_in_order_into_frames_within_a_block() {
    let value = |n: u8| Handed {
        owner: 15,
        name: format!("s{n}"),
        sealed: vec![n; BLOCK_BYTES / 3],
    };
    let packed = batches((0..5).map(value).collect());
    let sizes: Vec<usize> = packed.iter().map(Vec::len).collect();
    assert_eq!(sizes, vec![2, 2, 1]);
    let within = |batch: &Vec<Handed>| abi::encode(batch).len() <= BLOCK_BYTES;
    assert!(packed.iter().all(within));
    let names: Vec<&str> = (packed.iter().flatten())
        .map(|value| value.name.as_str())
        .collect();
    assert_eq!(names, ["s0", "s1", "s2", "s3", "s4"]);
    let mut frames = Frames::default();
    frames.push(&framed(&packed[0]));
    let first = frames.frame::<Vec<Handed>>().unwrap();
    assert_eq!(first, Some(packed[0].clone()));
}
