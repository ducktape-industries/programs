//! The word of an invite: its secret's signature over the key it lets in, judged alike by identity,
//! which uses the invite up, and by a program that keeps such a word until then.
use program::{Error, ExecCtx, Scheme, unauthorized};

use crate::{INVITE_NAMESPACE, InviteUse};

pub fn invite_proven(
    ctx: &ExecCtx,
    invite: &[u8],
    scheme: Scheme,
    key: Vec<u8>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    let bound = InviteUse {
        network: ctx.env().chain_id.clone(),
        scheme,
        key,
    };
    let proven = ctx.verify(
        Scheme::Ed25519,
        invite,
        INVITE_NAMESPACE,
        bound.preimage(),
        proof,
    )?;
    match proven {
        true => Ok(()),
        false => Err(unauthorized(
            "the invite's proof does not verify: sign this key with the secret the invite text carries",
        )),
    }
}
