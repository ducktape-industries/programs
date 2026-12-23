//! The vault's lane: a vault hands the values it holds to the newer vault over a stream, in frames
//! of a big-endian u32 length and the borsh bytes, at most a block's bytes.
use abi::BLOCK_BYTES;
use abi::role::halo::{LANE as LANE_TARGET, LaneAsk, StreamId};
use borsh::{BorshDeserialize, BorshSerialize};
use program::{Ctx, Error};

use crate::AccountNumber;

pub const LANE: &str = "ducktape-industries/secrets/vault";

const LENGTH: usize = 4;

/// What a stream to the vault opens with.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Hello {
    /// The values a vault hands the newer vault, in frames of `Vec<Handed>` after this one.
    Hand = 2,
}

/// One value a vault hands the newer vault, sealed to that vault's node.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Handed {
    pub owner: AccountNumber,
    pub name: String,
    pub value: u64,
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

#[cfg(test)]
#[test]
fn frames_read_back_whole_and_wait_on_a_short_one() {
    let handed = Handed {
        owner: 15,
        name: "github".into(),
        value: 3,
        sealed: b"sealed".to_vec(),
    };
    let bytes = framed(&handed);
    let mut frames = Frames::default();
    frames.push(&bytes[..bytes.len() - 1]);
    assert_eq!(frames.frame::<Handed>().unwrap(), None);
    frames.push(&bytes[bytes.len() - 1..]);
    assert_eq!(frames.frame::<Handed>().unwrap(), Some(handed));
    assert_eq!(frames.frame::<Handed>().unwrap(), None);
}

#[cfg(test)]
#[test]
fn handed_values_pack_in_order_into_frames_within_a_block() {
    let value = |n: u8| Handed {
        owner: 15,
        name: format!("s{n}"),
        value: 3,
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

#[cfg(test)]
#[test]
fn retired_hellos_do_not_decode() {
    assert!(Hello::try_from_slice(&[0]).is_err(), "a node's ask");
    assert!(
        Hello::try_from_slice(&[1]).is_err(),
        "values without numbers"
    );
    assert_eq!(abi::encode(&Hello::Hand), [2]);
}
