//! Ephemeral keys, on no account: what one lets whoever holds its secret at, what that secret signs as
//! the key is added, and whom a query it signs is read for.
use abi::open::Open;
use abi::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx, Scheme, unauthorized, unexpected_reply};

use crate::{Query, Reading, Reply, ResourceAddress};

pub const EPHEMERAL_NAMESPACE: &[u8] = b"ducktape:identity:ephemeral";

abi::words! {
    /// What whoever holds an ephemeral key may do with the thing it is for. The program that keeps the
    /// thing takes a key for it or refuses it, so identity carries one that only that program has a
    /// name for.
    pub enum Rights {
        Read = 0,
    }
}

/// A key on no account that lets whoever holds its secret at one thing until a day: its public key,
/// the thing, what they may do with it, until when, who opened it, none for the validators' vote, and
/// when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EphemeralKey {
    pub key: Vec<u8>,
    pub place: ResourceAddress,
    pub rights: Rights,
    pub until: u64,
    pub by: Option<AccountNumber>,
    pub at: u64,
}

/// An ephemeral key among those of a thing, and whether it opens the thing now: one that ended does
/// not, nor one whose opener is stopped, nor an account's while the network answers its own alone.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ListedKey {
    pub key: EphemeralKey,
    pub opens: bool,
}

/// What anyone is told of an ephemeral key: the program that answers what it signs, and until when.
/// Which of that program's things it is for stays unsaid, since an id may name a folder.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opens {
    pub program: ProgramId,
    pub rights: Rights,
    pub until: u64,
}

/// What an ephemeral key's secret signs, under [`EPHEMERAL_NAMESPACE`], as it is added: `by` is the
/// account that sends the op, none for the validators' vote. A key added on anybody's word would keep
/// whoever has its secret from an account of their own, and a proof that named no sender, which
/// everybody reads once it is sent, would let another account open a link again that was closed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct EphemeralUse {
    pub network: Vec<u8>,
    pub place: ResourceAddress,
    pub rights: Rights,
    pub until: u64,
    pub by: Option<AccountNumber>,
}

impl EphemeralUse {
    pub fn preimage(&self) -> Vec<u8> {
        abi::encode(self)
    }

    /// The very bytes the secret signs: the namespace, its length before it, then the preimage, as
    /// every signature here is framed.
    pub fn signed(&self) -> Vec<u8> {
        let length = [EPHEMERAL_NAMESPACE.len() as u8];
        [&length, EPHEMERAL_NAMESPACE, &self.preimage()].concat()
    }
}

pub fn ephemeral_proven(
    ctx: &ExecCtx,
    key: &[u8],
    place: &ResourceAddress,
    rights: Rights,
    until: u64,
    by: Option<AccountNumber>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    let bound = EphemeralUse {
        network: ctx.env().chain_id.clone(),
        place: place.clone(),
        rights,
        until,
        by,
    };
    let preimage = bound.preimage();
    let proven = ctx.verify(Scheme::Ed25519, key, EPHEMERAL_NAMESPACE, preimage, proof)?;
    match proven {
        true => Ok(()),
        false => Err(unauthorized(
            "the proof does not verify: sign this network, place, rights, until and by, the account that sends this or none for the validators' vote, with the secret of this key",
        )),
    }
}

/// Whom `key`, which is on no account, reads for in the program that is asked: whoever holds the
/// secret of an ephemeral key that opens something there now, else nobody.
pub(crate) fn read_by(ctx: &QueryCtx, key: &[u8]) -> Result<Reading, Error> {
    if key.is_empty() {
        return Ok(Reading::Account(None));
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::EphemeralKey { key: key.to_vec() };
    let held = match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::EphemeralKey(held) => held.and_then(|held: Open<EphemeralKey>| held.read()),
        _ => {
            return Err(unexpected_reply(
                &identity,
                "EphemeralKey",
                &"another reply",
            ));
        }
    };
    let is_for_here = |held: &EphemeralKey| held.place.program == ctx.env().program;
    Ok(match held.filter(is_for_here) {
        Some(held) => Reading::Ephemeral(held),
        None => Reading::Account(None),
    })
}
