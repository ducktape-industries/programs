//! What a phone does with its exit's published file: find its own entry, open its reach with its
//! agreement secret, and build the sing-box profile it runs.
use std::fmt;

use base64::Engine as _;
use delivery::age;
use serde_json::Value;

use crate::published::{Public, Reach};
use crate::{Credential, KEY, Refused};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unopened {
    NotListed,
    NoExitKey,
    Exchange(Refused),
    Encoding,
    Sealed,
    Reach,
}

impl fmt::Display for Unopened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unopened::NotListed => write!(f, "this device has no entry in the published file"),
            Unopened::NoExitKey => write!(f, "the published file names no exit key"),
            Unopened::Exchange(refused) => write!(f, "the key exchange was refused: {refused:?}"),
            Unopened::Encoding => write!(f, "this device's reach is not base64"),
            Unopened::Sealed => write!(f, "this device's reach does not open with its secret"),
            Unopened::Reach => write!(f, "this device's reach does not read as one"),
        }
    }
}

pub fn opened(
    public: &Public,
    secret: &[u8; KEY],
    sealed: &str,
) -> Result<(Reach, Credential), Unopened> {
    let exit_key = public.exit_key().ok_or(Unopened::NoExitKey)?;
    let shared = crate::shared(secret, &exit_key).map_err(Unopened::Exchange)?;
    let sealed = (base64::engine::general_purpose::STANDARD.decode(sealed))
        .map_err(|_| Unopened::Encoding)?;
    let plain = age::open(&crate::sealing(&shared), &sealed).map_err(|_| Unopened::Sealed)?;
    let reach: Reach = serde_json::from_slice(&plain).map_err(|_| Unopened::Reach)?;
    Ok((reach, crate::credential(&shared)))
}

pub fn profile_of(public: &Public, secret: &[u8; KEY]) -> Result<Value, Unopened> {
    let phone = public
        .phone(&crate::public(secret))
        .ok_or(Unopened::NotListed)?;
    let (reach, credential) = opened(public, secret, &phone.sealed)?;
    Ok(crate::profile::profile(public, &reach, &credential))
}
