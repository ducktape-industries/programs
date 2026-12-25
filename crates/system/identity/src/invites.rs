//! Invites: the public key of a secret one device made, kept under the account that made it, which
//! a node's halo reads to take the invited device, and which CreateInvited or AddKeyInvited uses up
//! only with that secret's signature over the key it binds.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Scheme, already_exists, invalid};
use ::program::{not_found, unauthorized};
use store::Set;

use crate::refusals::sent_by;
use crate::rules::{add_key, create};
use crate::{Consent, INVITE_NAMESPACE, InviteUse, PageRequest, PageResponse};
use identity_contract::tables::INVITES;

pub(crate) const INVITES_OF: Set<(AccountNumber, Vec<u8>)> = Set::new("invites-of/");
const KEY_BYTES: usize = 32;

pub(crate) fn invite(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let maker = acting(ctx)?;
    if key.len() != KEY_BYTES {
        return Err(invalid(
            "an invite is the 32-byte Ed25519 public key of its secret",
        ));
    }
    if INVITES.has(ctx, &key) {
        return Err(already_exists("this invite stands already"));
    }
    INVITES.put(ctx, &key, &maker);
    INVITES_OF.insert(ctx, &(maker, key));
    Ok(())
}

pub(crate) fn withdraw(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let maker = acting(ctx)?;
    match INVITES.get(ctx, &key)? {
        None => Err(standing_none()),
        Some(made) if made != maker => Err(sent_by(
            ctx,
            made,
            format!("account {made} made this invite and alone withdraws it"),
        )),
        Some(made) => {
            gone(ctx, made, key);
            Ok(())
        }
    }
}

pub(crate) fn create_invited(
    ctx: &ExecCtx,
    name: String,
    scheme: Scheme,
    invite: Vec<u8>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    used(ctx, scheme, invite, proof)?;
    create(ctx, name, scheme)
}

pub(crate) fn add_key_invited(
    ctx: &ExecCtx,
    scheme: Scheme,
    label: Option<String>,
    consent: Consent,
    invite: Vec<u8>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    used(ctx, scheme, invite, proof)?;
    add_key(ctx, scheme, label, consent)
}

pub(crate) fn maker(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<AccountNumber>, Error> {
    INVITES.get(ctx, key)
}

pub(crate) fn made_by(
    ctx: &QueryCtx,
    maker: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Vec<u8>>, Error> {
    Ok(INVITES_OF.range_of(ctx, &maker, page)?.map(|(_, key)| key))
}

fn used(ctx: &ExecCtx, scheme: Scheme, invite: Vec<u8>, proof: Vec<u8>) -> Result<(), Error> {
    let Some(maker) = INVITES.get(ctx, &invite)? else {
        return Err(standing_none());
    };
    let env = ctx.env();
    let bound = InviteUse {
        network: env.chain_id.clone(),
        scheme,
        key: env.signer()?,
    };
    let proven = ctx.verify(
        Scheme::Ed25519,
        invite.clone(),
        INVITE_NAMESPACE,
        bound.preimage(),
        proof,
    )?;
    if !proven {
        return Err(unauthorized(
            "the invite's proof does not verify: sign this key with the secret the invite text carries",
        ));
    }
    gone(ctx, maker, invite);
    Ok(())
}

fn gone(ctx: &ExecCtx, maker: AccountNumber, key: Vec<u8>) {
    INVITES.remove(ctx, &key);
    INVITES_OF.remove(ctx, &(maker, key));
}

fn acting(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    ctx.sender()?
        .account()
        .ok_or_else(|| unauthorized("an invite is an account's: the system makes none"))
}

fn standing_none() -> Error {
    not_found("no invite stands under this key: it was used, withdrawn or never made")
}
