use crate::wire;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;

pub const PREFIX: &[u8] = b"sequence/v1/";

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
pub struct Watermark {
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
pub enum Row {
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
    if bytes.len() < expected_len || bytes.first() != Some(&0) {
        return Err(Error::InvalidWatermark);
    }
    if bytes[1..1 + suffix.len()] != *suffix {
        return Err(Error::WrongWatermarkKey);
    }
    let Row::V1(row) = Row::deserialize(&mut &bytes[..]).map_err(|_| Error::InvalidWatermark)?;
    if row.account == 0 || row.key.is_empty() {
        return Err(Error::InvalidWatermark);
    }
    if expected_key != key(row.account, &row.key) {
        return Err(Error::WrongWatermarkKey);
    }
    Ok(row)
}
