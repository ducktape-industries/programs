//! Town's bytes-to-model boundary against the compiled session ABI.
//!
//! Motion-only codec/reducer. The handler judges input numbers (sessions_contract::turns). Proof
//! verification, presence authentication and roots are the host's job.
use abi::session::{Call, Event, Write};
pub use town_contract::wire::*;

use crate::model;
use model::{Intent, Player};

/// Where an older Town kept a number per account and key; dropped as players join.
pub const RETIRED_SEQUENCES: &[u8] = b"sequence/v1/";
pub const MAX_INPUT_BYTES: usize = 5;
pub const PLAYER_BYTES: usize = 53;

pub fn decode_intent(bytes: &[u8]) -> Result<Intent, Error> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(Error::InvalidBody);
    }
    let InputBody::V1(intent) = abi::decode(bytes).map_err(|_| Error::InvalidBody)?;
    intent.validate()?;
    Ok(intent)
}

pub fn encode_player(player: Player) -> Result<Vec<u8>, Error> {
    player.validate()?;
    Ok(abi::encode(&PlayerRow::V1(player)))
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
        .map(|write| Ok((key, write.player.map(encode_player).transpose()?)))
        .transpose()
}
