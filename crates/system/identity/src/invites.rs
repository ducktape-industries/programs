//! Invites: the public key of a secret one device made, kept under the account that made it until
//! its end by the block's time, which a node's halo reads to take the invited device, and which
//! CreateInvited, AddKeyInvited or, one made for a computer, NodeInvited uses up only with that
//! secret's signature over the key it binds.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Scheme, invalid, not_found};
use ::program::{unauthorized, wrong_state};
use store::{Map, Set};

use crate::ephemeral::last_first;
use crate::refusals::sent_by;
use crate::rules::{account, add_key, create, may_act, person_of, stands_for_nothing};
use crate::{Consent, Control, NodeInvite, UnusedInvite, invite_proven, line};
use crate::{PageRequest, PageResponse};
use identity_contract::LONGEST_INVITE_MINUTES;
use identity_contract::tables::INVITES;

pub(crate) const NODE_INVITES: Map<Vec<u8>, NodeInvite> = Map::new("node-invites/");
/// When each invite ends. One made before invites ended has no row until the walk over them gives
/// it one.
pub(crate) const UNTIL: Map<Vec<u8>, u64> = Map::new("invite-until/");
/// The invites of each account, by a number that goes down the later one ends, so that those that ran
/// out come after all that still let somebody in.
pub(crate) const UNUSED: Set<(AccountNumber, u64, Vec<u8>)> = Set::new("unused-invites/");
/// The same by key alone, as it was kept before invites ended.
pub(crate) const BY_KEY_ALONE: &str = "invites-of/";
const KEY_BYTES: usize = 32;
const MINUTE: u64 = 60_000;

pub(crate) fn invite(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    kept(ctx, key, LONGEST_INVITE_MINUTES).map(|_| ())
}

pub(crate) fn invite_for(ctx: &ExecCtx, key: Vec<u8>, minutes: u32) -> Result<(), Error> {
    let is_allowed = (1..=LONGEST_INVITE_MINUTES).contains(&minutes);
    if !is_allowed {
        return Err(invalid(format!(
            "an invite works for 1 to {LONGEST_INVITE_MINUTES} minutes, which is 3 days, not for {minutes}"
        )));
    }
    let until = kept(ctx, key, minutes)?;
    ctx.set_return_data(abi::encode(&until));
    Ok(())
}

fn kept(ctx: &ExecCtx, key: Vec<u8>, minutes: u32) -> Result<u64, Error> {
    let maker = acting(ctx)?;
    if key.len() != KEY_BYTES {
        return Err(invalid(
            "an invite is the 32-byte Ed25519 public key of its secret",
        ));
    }
    stands_for_nothing(ctx, &key)?;
    INVITES.put(ctx, &key, &maker);
    let until = from_now(ctx, minutes);
    ends(ctx, maker, key, until);
    Ok(until)
}

fn from_now(ctx: &QueryCtx, minutes: u32) -> u64 {
    ctx.env().time + u64::from(minutes) * MINUTE
}

fn ends(ctx: &ExecCtx, maker: AccountNumber, key: Vec<u8>, until: u64) {
    UNTIL.put(ctx, &key, &until);
    UNUSED.insert(ctx, &(maker, last_first(until), key));
}

/// Lists every invite by its end, a page a run. One that has none gets the longest there is, from
/// now on.
pub(crate) fn listed_by_end(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = INVITES.batch(ctx, after.as_deref(), limit)?;
    for (key, maker) in batch.rows {
        let until = until(ctx, &key)?;
        ends(ctx, maker, key, until);
    }
    Ok(batch.next)
}

fn until(ctx: &QueryCtx, key: &Vec<u8>) -> Result<u64, Error> {
    let until = UNTIL.get(ctx, key)?;
    Ok(until.unwrap_or_else(|| from_now(ctx, LONGEST_INVITE_MINUTES)))
}

fn ran_out(ctx: &QueryCtx, key: &Vec<u8>) -> Result<bool, Error> {
    Ok(until(ctx, key)? <= ctx.env().time)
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
        Some(key) => line::by_a_secret_of_its_makers(ctx, key)?,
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
        Some(made) => gone(ctx, made, key),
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

/// Who made the invite that stands under a key: one that ran out, or whose maker does not act, stands
/// for nobody.
pub(crate) fn maker(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<AccountNumber>, Error> {
    let Some(maker) = INVITES.get(ctx, key)? else {
        return Ok(None);
    };
    let stands = !ran_out(ctx, key)? && may_act(ctx, maker)?;
    Ok(stands.then_some(maker))
}

pub(crate) fn node_invite(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<NodeInvite>, Error> {
    match maker(ctx, key)? {
        Some(_) => NODE_INVITES.get(ctx, key),
        None => Ok(None),
    }
}

/// An invite nobody used, also once it ran out: so whoever shows one tells that it ran out from
/// somebody having come in with it.
pub(crate) fn nobody_used(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<UnusedInvite>, Error> {
    if INVITES.get(ctx, &key)?.is_none() {
        return Ok(None);
    }
    let until = until(ctx, &key)?;
    Ok(Some(UnusedInvite { key, until }))
}

/// The invites an account made that somebody can still come in with, the one that ends last first.
/// No page goes past the first that ran out, since every one after it did too.
pub(crate) fn unused(
    ctx: &QueryCtx,
    maker: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<UnusedInvite>, Error> {
    let now = ctx.env().time;
    let mut unused = UNUSED.range_of(ctx, &maker, page)?.map(|(_, at, key)| {
        let until = last_first(at);
        UnusedInvite { key, until }
    });
    let ran_out = unused.items.iter().position(|invite| invite.until <= now);
    if let Some(first) = ran_out {
        unused.items.truncate(first);
        unused.next = None;
    }
    Ok(unused)
}

fn used(ctx: &ExecCtx, scheme: Scheme, invite: Vec<u8>, proof: Vec<u8>) -> Result<(), Error> {
    if NODE_INVITES.has(ctx, &invite) {
        return Err(wrong_state(
            "this invite is for a computer and lets no person in: ask for one made for a person",
        ));
    }
    if ran_out(ctx, &invite)? {
        return Err(wrong_state(
            "this invite ran out: one works for 3 days at most, so ask whoever made it for a new one",
        ));
    }
    spent(ctx, scheme, ctx.env().signer()?, invite, proof)
}

/// An owner may say yes after the invite's end: it had to stand as the computer came with it, which the
/// program at the halo role asks then (`NodeInvite`).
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
    if !may_act(ctx, maker)? {
        return Err(unauthorized(format!(
            "account {maker}, which made this invite, is suspended or revoked, so it lets nobody in: ask somebody else here for one"
        )));
    }
    invite_proven(ctx, &invite, scheme, key, proof)?;
    gone(ctx, maker, invite)
}

fn gone(ctx: &ExecCtx, maker: AccountNumber, key: Vec<u8>) -> Result<(), Error> {
    INVITES.remove(ctx, &key);
    NODE_INVITES.remove(ctx, &key);
    if let Some(until) = UNTIL.get(ctx, &key)? {
        UNTIL.remove(ctx, &key);
        UNUSED.remove(ctx, &(maker, last_first(until), key));
    }
    Ok(())
}

fn acting(ctx: &ExecCtx) -> Result<AccountNumber, Error> {
    ctx.sender()?
        .account()
        .ok_or_else(|| unauthorized("an invite is an account's: the system makes none"))
}

fn standing_none() -> Error {
    not_found("no invite stands under this key: it was used, withdrawn or never made")
}
