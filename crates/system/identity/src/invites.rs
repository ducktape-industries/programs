//! Invites: the public key of a secret one device made, kept under the account that made it, which
//! a node's halo reads to take the invited device, and which CreateInvited, AddKeyInvited or, one
//! made for a computer, NodeInvited uses up only with that secret's signature over the key it binds.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Scheme, already_exists, invalid};
use ::program::{not_found, unauthorized, wrong_state};
use store::{Map, Set};

use crate::refusals::sent_by;
use crate::rules::{account, add_key, create, person_of};
use crate::{
    ComputerInvite, Consent, Control, INVITE_NAMESPACE, InviteUse, JOIN, NodeInvite, line,
};
use crate::{PageRequest, PageResponse};
use identity_contract::tables::INVITES;

pub(crate) const INVITES_OF: Set<(AccountNumber, Vec<u8>)> = Set::new("invites-of/");
pub(crate) const NODE_INVITES: Map<Vec<u8>, NodeInvite> = Map::new("node-invites/");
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

pub(crate) fn invite_node(
    ctx: &ExecCtx,
    key: Option<Vec<u8>>,
    owner: Option<AccountNumber>,
) -> Result<(), Error> {
    let maker = acting(ctx)?;
    let is_secret = key.is_some();
    let made = for_whose(ctx, maker, owner, is_secret)?;
    let brings = match key {
        Some(key) => ComputerInvite {
            key,
            join: JOIN.to_owned(),
            line: None,
        },
        None => line::made(ctx, maker)?,
    };
    invite(ctx, brings.key.clone())?;
    NODE_INVITES.put(ctx, &brings.key, &made);
    ctx.set_return_data(abi::encode(&brings));
    Ok(())
}

fn for_whose(
    ctx: &QueryCtx,
    maker: AccountNumber,
    named: Option<AccountNumber>,
    is_secret: bool,
) -> Result<NodeInvite, Error> {
    let owner = match named {
        Some(owner) => account(ctx, owner)?.number,
        None => person_of(ctx, maker)?.ok_or_else(|| {
            invalid(format!(
                "account {maker} acts for no person, so this invite says whose computer it brings in: name that person's account as owner"
            ))
        })?,
    };
    let is_a_person = matches!(account(ctx, maker)?.control, Control::User { .. });
    let is_its_makers_own = is_a_person && owner == maker;
    let is_theirs_at_once = is_secret && is_its_makers_own;
    Ok(NodeInvite {
        owner,
        asks: !is_theirs_at_once,
    })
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

pub(crate) fn node_invite(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<NodeInvite>, Error> {
    NODE_INVITES.get(ctx, key)
}

pub(crate) fn made_by(
    ctx: &QueryCtx,
    maker: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Vec<u8>>, Error> {
    Ok(INVITES_OF.range_of(ctx, &maker, page)?.map(|(_, key)| key))
}

fn used(ctx: &ExecCtx, scheme: Scheme, invite: Vec<u8>, proof: Vec<u8>) -> Result<(), Error> {
    if NODE_INVITES.has(ctx, &invite) {
        return Err(wrong_state(
            "this invite is for a computer and lets no person in: ask for one made for a person",
        ));
    }
    spent(ctx, scheme, ctx.env().signer()?, invite, proof)
}

pub(crate) fn used_by_node(
    ctx: &ExecCtx,
    node: Vec<u8>,
    invite: Vec<u8>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    let is_a_persons = INVITES.has(ctx, &invite) && !NODE_INVITES.has(ctx, &invite);
    if is_a_persons {
        return Err(wrong_state(
            "this invite is for a person and adds no computer: make one for a computer",
        ));
    }
    spent(ctx, Scheme::Ed25519, node, invite, proof)
}

fn spent(
    ctx: &ExecCtx,
    scheme: Scheme,
    key: Vec<u8>,
    invite: Vec<u8>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    let Some(maker) = INVITES.get(ctx, &invite)? else {
        return Err(standing_none());
    };
    let bound = InviteUse {
        network: ctx.env().chain_id.clone(),
        scheme,
        key,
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
    NODE_INVITES.remove(ctx, &key);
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
