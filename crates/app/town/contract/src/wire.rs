//! Town's bytes-to-model boundary against the compiled session ABI.
//!
//! Motion-only codec/reducer. The real handler wraps this in replay::reduce,
//! which enforces the accepted sequence watermark per signing key before any
//! writes. Proof verification, presence authentication and roots are the host's job.
use crate::model;
use abi::session::{Call, Event, Write};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use model::{Intent, Player};

pub const PLAYER_PREFIX: &[u8] = b"player/v1/";
pub const MAX_INPUT_BYTES: usize = 5;
pub const PLAYER_BYTES: usize = 53;

/// The only signed Town body. The outer enum is the wire version, not a
/// presence event. Unknown versions fail rather than silently changing rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
pub enum InputBody {
    V1(Intent),
}

/// One shared canonical row definition for program and view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSchema, BorshDeserialize, BorshSerialize)]
pub enum PlayerRow {
    V1(Player),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidBody,
    InvalidRow,
    WrongRowKey,
    Model(model::Error),
}

impl From<model::Error> for Error {
    fn from(error: model::Error) -> Self {
        Self::Model(error)
    }
}

/// One account owns exactly this key. Fixed-width decimal also scans in
/// account order, and leaves the schema version explicit in the namespace.
pub fn player_key(account: AccountNumber) -> Vec<u8> {
    format!("player/v1/{account:020}").into_bytes()
}

pub fn encode_intent(intent: Intent) -> Result<Vec<u8>, Error> {
    intent.validate()?;
    Ok(abi::encode(&InputBody::V1(intent)))
}

pub fn decode_intent(bytes: &[u8]) -> Result<Intent, Error> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(Error::InvalidBody);
    }
    let InputBody::V1(intent) = InputBody::try_from_slice(bytes).map_err(|_| Error::InvalidBody)?;
    intent.validate()?;
    Ok(intent)
}

pub fn encode_player(player: Player) -> Result<Vec<u8>, Error> {
    player.validate()?;
    Ok(abi::encode(&PlayerRow::V1(player)))
}

/// Use on both program reads and verified view-state reads. A syntactically
/// valid row from another key is not a player at this key.
pub fn decode_player(key: &[u8], bytes: &[u8]) -> Result<Player, Error> {
    if bytes.len() != PLAYER_BYTES {
        return Err(Error::InvalidRow);
    }
    let PlayerRow::V1(player) = PlayerRow::try_from_slice(bytes).map_err(|_| Error::InvalidRow)?;
    player.validate()?;
    if key != player_key(player.account) {
        return Err(Error::WrongRowKey);
    }
    Ok(player)
}

/// `previous` is the value found at `player_key(call.input.account)`.
/// Reads/writes no globals and ignores no decoding/model errors. An Err has
/// no writes, so the SDK wrapper never partially applies malformed input.
pub fn reduce(previous: Option<&[u8]>, call: &Call) -> Result<Option<Write>, Error> {
    let event = match &call.input.event {
        Event::Joined => model::Event::Joined,
        Event::Sent(sent) => model::Event::Sent(decode_intent(&sent.body)?),
        Event::Left => model::Event::Left,
    };
    let key = player_key(call.input.account);
    let previous = previous
        .map(|bytes| decode_player(&key, bytes))
        .transpose()?;
    let write = model::transition(call.input.account, previous, call.tick, event)?;
    write
        .map(|write| Ok((key, Some(encode_player(write.player)?))))
        .transpose()
}
