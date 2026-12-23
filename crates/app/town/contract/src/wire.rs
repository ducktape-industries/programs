use crate::model;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use model::{Intent, Player};

pub const PLAYER_PREFIX: &[u8] = b"player/v1/";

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

/// Use on both program reads and verified view-state reads. A syntactically
/// valid row from another key is not a player at this key.
pub fn decode_player(key: &[u8], bytes: &[u8]) -> Result<Player, Error> {
    let PlayerRow::V1(player) =
        PlayerRow::deserialize(&mut &bytes[..]).map_err(|_| Error::InvalidRow)?;
    player.validate()?;
    if key != player_key(player.account) {
        return Err(Error::WrongRowKey);
    }
    Ok(player)
}
