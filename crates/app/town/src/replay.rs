//! Accepted sequence watermarks, separate from the unchanged motion rows.
//!
//! The host authenticates Sent.key/proof. This module enforces strict sequence
//! order per (account, key), including unchanged same-tick intents. Presence
//! never removes watermarks. Historical keys are retained for this draft.
use abi::session::{Call, Event, Write};
pub use town_contract::replay::*;

use crate::wire;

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
