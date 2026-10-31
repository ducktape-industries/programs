//! Accepted sequence watermarks, separate from the unchanged motion rows.
//!
//! The host authenticates Sent.key/proof. This module enforces strict sequence
//! order per (account, key), including unchanged same-tick intents. Presence
//! never removes watermarks. Historical keys are retained for this draft.
use abi::role::identity::AccountNumber;
use abi::session::{Call, Event, Write};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::wire;

pub const PREFIX: &[u8] = b"sequence/v1/";

#[derive(Clone, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct Watermark {
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
enum Row {
    V1(Watermark),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Wire(wire::Error),
    InvalidKey,
    InvalidWatermark,
    WrongWatermarkKey,
    StaleSequence,
}

impl From<wire::Error> for Error {
    fn from(error: wire::Error) -> Self {
        Self::Wire(error)
    }
}

/// Canonical Borsh tuple after a versioned prefix; no delimiter ambiguity or
/// hash collision. Scheme is deliberately not another sequence namespace:
/// the agreed counter is per raw signing key, as is identity's account lookup.
pub fn key(account: AccountNumber, signing_key: &[u8]) -> Vec<u8> {
    let mut key = PREFIX.to_vec();
    key.extend(abi::encode(&(account, signing_key.to_vec())));
    key
}

pub fn decode(expected_key: &[u8], bytes: &[u8]) -> Result<Watermark, Error> {
    // At this boundary the expected key fixes the exact serialized row size:
    // one version byte, the same (account, Vec<key>) tuple, then seq:u64.
    // Check before Borsh can allocate a corrupt embedded Vec length.
    let suffix = expected_key
        .strip_prefix(PREFIX)
        .ok_or(Error::WrongWatermarkKey)?;
    if suffix.len() < 12 {
        return Err(Error::WrongWatermarkKey);
    }
    let key_len = u32::from_le_bytes(
        suffix[8..12]
            .try_into()
            .map_err(|_| Error::WrongWatermarkKey)?,
    ) as usize;
    if key_len == 0 || key_len != suffix.len() - 12 {
        return Err(Error::WrongWatermarkKey);
    }
    let expected_len = suffix.len().checked_add(9).ok_or(Error::InvalidWatermark)?;
    if bytes.len() != expected_len || bytes.first() != Some(&0) {
        return Err(Error::InvalidWatermark);
    }
    if bytes[1..1 + suffix.len()] != *suffix {
        return Err(Error::WrongWatermarkKey);
    }
    let Row::V1(row) = Row::try_from_slice(bytes).map_err(|_| Error::InvalidWatermark)?;
    if row.account == 0 || row.key.is_empty() {
        return Err(Error::InvalidWatermark);
    }
    if expected_key != key(row.account, &row.key) {
        return Err(Error::WrongWatermarkKey);
    }
    Ok(row)
}

/// `player` and `watermark` are the values at this input's player key and
/// replay::key(account, Sent.key). Joined/Left need only player. The caller
/// applies the whole returned vector only after this succeeds; Err writes none.
pub fn reduce(
    player: Option<&[u8]>,
    watermark: Option<&[u8]>,
    call: &Call,
) -> Result<Vec<Write>, Error> {
    let sequence_write = if let Event::Sent(sent) = &call.input.event {
        if sent.key.is_empty() {
            return Err(Error::InvalidKey);
        }
        let key = key(call.input.account, &sent.key);
        if let Some(bytes) = watermark {
            let previous = decode(&key, bytes)?;
            if sent.seq <= previous.seq {
                return Err(Error::StaleSequence);
            }
        }
        let row = Row::V1(Watermark {
            account: call.input.account,
            key: sent.key.clone(),
            seq: sent.seq,
        });
        Some((key, Some(abi::encode(&row))))
    } else {
        None
    };
    // All model/codec errors happen before either write escapes. A malformed,
    // pre-join, offline or stale-tick input must not consume its sequence.
    let movement = wire::reduce(player, call)?;
    Ok(movement.into_iter().chain(sequence_write).collect())
}
