//! Which provider login a registration is, told to its registrant alone over the lane
//! `<model's name>/login`: the ask, signed by a key of the account that added it, names a one-time
//! key, and the node holding the login seals the provider's own answer to it. None of it is on chain.
use borsh::{BorshDeserialize, BorshSerialize};
use seal::{BodyContext, WrapContext};

use crate::Registered;

#[cfg(test)]
mod tests;

pub const PURPOSE: &str = "model-login/v1";
const NAMED: &str = "model-login/named/v1";

pub fn lane(program: &str) -> String {
    format!("{program}/login")
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Sealed {
    pub wrapped: Vec<u8>,
    pub nonce: [u8; 24],
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Request {
    pub account: Registered,
    pub to: [u8; 32],
    pub key: Vec<u8>,
    pub signature: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Answer {
    /// The provider's own name for the login, sealed to the ask's one-time key.
    Named(Sealed),
    /// The ask was the registrant's, and the provider named no login for it.
    Unnamed(String),
    /// The ask was not answered, with why.
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawn {
    pub key: [u8; 32],
    pub nonce: [u8; 24],
    pub ephemeral: [u8; 32],
}

pub fn signed(node: &[u8], account: &Registered, to: &[u8; 32]) -> Vec<u8> {
    abi::encode(&(node, account, to))
}

fn registration_bound(account: &Registered) -> String {
    abi::hex(&abi::encode(account))
}

fn wrap(asker: u64) -> WrapContext<'static> {
    WrapContext {
        channel_id: NAMED,
        epoch: asker,
    }
}

fn body(registration: &str, asker: u64) -> BodyContext<'_> {
    BodyContext {
        channel_id: registration,
        message_id: NAMED,
        epoch: 0,
        author: asker,
    }
}

fn unsealed(refusal: seal::Refused) -> String {
    format!("the login's seal: {refusal:?}")
}

pub fn sealed(
    to: &[u8; 32],
    account: &Registered,
    asker: u64,
    named: &str,
    drawn: &Drawn,
) -> Result<Sealed, String> {
    let wrapped = seal::wrap(to, &drawn.key, &wrap(asker), &drawn.ephemeral).map_err(unsealed)?;
    let registration = registration_bound(account);
    let at = body(&registration, asker);
    let body = seal::seal_body(&drawn.key, &drawn.nonce, &at, named.as_bytes());
    Ok(Sealed {
        wrapped,
        nonce: drawn.nonce,
        body: body.map_err(unsealed)?,
    })
}

pub fn opened(
    secret: &[u8; 32],
    account: &Registered,
    asker: u64,
    sealed: &Sealed,
) -> Result<String, String> {
    let key = seal::unwrap(secret, &sealed.wrapped, &wrap(asker)).map_err(unsealed)?;
    let registration = registration_bound(account);
    let at = body(&registration, asker);
    let plain = seal::open_body(&key, &sealed.nonce, &at, &sealed.body).map_err(unsealed)?;
    String::from_utf8(plain).map_err(|_| "the login's name is not text".to_owned())
}
