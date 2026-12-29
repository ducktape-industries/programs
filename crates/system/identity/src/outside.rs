//! Links that open one place to whoever holds them, with no account: the public key of a link's
//! secret and the place it opens, a thing another program keeps. That program answers what the key
//! signs, as `OutsideLink` tells it. Nothing else here takes such a key for anybody's.
use ::program::{AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx};
use ::program::{already_exists, invalid, not_found};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::tables::{INVITES, OF_KEY};
use store::{Map, Set};

use crate::operators::moderating;
use crate::refusals::{sent_by, voted};
use crate::rules::{OF_PROGRAM, account, acting, may_act};
use crate::{Control, OutsideLink, PageRequest, PageResponse, ResourceAddress};

pub(crate) const OPENED: Map<Vec<u8>, Opened> = Map::new("outside-link/");
pub(crate) const LINKS_OF: Set<(AccountNumber, String, String, Vec<u8>)> =
    Set::new("outside-links-of/");
const KEY_BYTES: usize = 32;

/// A link as it is kept: its place under the account of the program that keeps it, who opened it,
/// none for the validators' vote, and when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Opened {
    place: (AccountNumber, String, String),
    by: Option<AccountNumber>,
    at: u64,
}

pub(crate) fn open(ctx: &ExecCtx, place: ResourceAddress, key: Vec<u8>) -> Result<(), Error> {
    let by = opener(ctx)?;
    if key.len() != KEY_BYTES {
        return Err(invalid(
            "a link's key is the 32-byte Ed25519 public key of its secret",
        ));
    }
    if OPENED.has(ctx, &key) {
        return Err(already_exists(
            "this key opens a place already: make another secret for another link",
        ));
    }
    let lets_somebody_in = OF_KEY.has(ctx, &key) || INVITES.has(ctx, &key);
    if lets_somebody_in {
        return Err(invalid(
            "this key is an account's or an invite's, so its secret opens more than one place: make a secret for the link alone",
        ));
    }
    let ResourceAddress { program, kind, id } = place;
    let keeper = keeper(ctx, &program)?;
    LINKS_OF.insert(ctx, &(keeper, kind.clone(), id.clone(), key.clone()));
    let opened = Opened {
        place: (keeper, kind, id),
        by,
        at: ctx.env().time,
    };
    OPENED.put(ctx, &key, &opened);
    Ok(())
}

fn opener(ctx: &ExecCtx) -> Result<Option<AccountNumber>, Error> {
    let by_the_vote = ctx.env().authority().is_ok();
    if by_the_vote {
        return Ok(None);
    }
    if ctx.answers_its_own_alone()? {
        return Err(voted(
            ctx,
            "this network answers its own accounts and computers alone, so the validators' vote opens each place it shows to anyone else".into(),
        ));
    }
    acting(ctx).map(Some)
}

pub(crate) fn close(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let opened = OPENED.get(ctx, &key)?.ok_or_else(|| {
        not_found("no link stands under this key: OutsideLinks lists those of a place")
    })?;
    let by_its_opener =
        opened.by.is_some() && ctx.env().sender == opened.by.map(Principal::Account);
    let may_close = by_its_opener || moderating(ctx)?;
    if !may_close {
        return Err(not_its_opener(ctx, opened.by));
    }
    let (keeper, kind, id) = opened.place;
    OPENED.remove(ctx, &key);
    LINKS_OF.remove(ctx, &(keeper, kind, id, key));
    Ok(())
}

fn not_its_opener(ctx: &QueryCtx, by: Option<AccountNumber>) -> Error {
    match by {
        Some(by) => sent_by(
            ctx,
            by,
            format!(
                "account {by} opened this link, so it closes it, or an operator of the network (Operators), or the validators' vote"
            ),
        ),
        None => voted(
            ctx,
            "the validators' vote opened this link, so an operator of the network (Operators) or the vote closes it".into(),
        ),
    }
}

fn keeper(ctx: &QueryCtx, program: &ProgramId) -> Result<AccountNumber, Error> {
    OF_PROGRAM.get(ctx, program)?.ok_or_else(|| {
        not_found(format!(
            "there is no program {program} here to keep a place: name it by the id it runs under"
        ))
    })
}

/// Whether a link opens its place now. The vote's stands. An account's does while that account acts
/// and the network answers more than its own, since a closed one shows nothing the vote did not open.
fn stands(ctx: &QueryCtx, by: Option<AccountNumber>) -> Result<bool, Error> {
    let Some(by) = by else {
        return Ok(true);
    };
    if ctx.answers_its_own_alone()? {
        return Ok(false);
    }
    may_act(ctx, by)
}

/// The place a key opens now, to whoever holds its secret.
pub(crate) fn link(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<Open<OutsideLink>>, Error> {
    let Some(Opened { place, by, at }) = OPENED.get(ctx, &key)? else {
        return Ok(None);
    };
    if !stands(ctx, by)? {
        return Ok(None);
    }
    let (keeper, kind, id) = place;
    let Control::System { program } = account(ctx, keeper)?.control else {
        return Ok(None);
    };
    Ok(Some(Open::of(&OutsideLink {
        key,
        place: ResourceAddress { program, kind, id },
        by,
        at,
    })))
}

pub(crate) fn links(
    ctx: &QueryCtx,
    place: Option<ResourceAddress>,
    page: &PageRequest,
) -> Result<PageResponse<Open<OutsideLink>>, Error> {
    let keys = match place {
        Some(ResourceAddress { program, kind, id }) => {
            let place = (keeper(ctx, &program)?, kind, id);
            LINKS_OF
                .range_of(ctx, &place, page)?
                .map(|(_, _, _, key)| key)
        }
        None => OPENED.range(ctx, page)?.map(|(key, _)| key),
    };
    let told = keys.try_map(|key| link(ctx, key))?;
    Ok(told.filter_map(|link| link))
}
