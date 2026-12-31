//! Ephemeral keys: a key on no account that lets whoever holds its secret at one thing another
//! program keeps, until a day. That program answers what the key signs, as `EphemeralKey` tells it,
//! and refuses, as `shareable`'s `Opening`, a key for what it shows nobody. `OfKey` and `ReadsAs` know
//! none of these: a node lets a key on an account ask every program anything.
use ::program::{AccountNumber, Error, ExecCtx, Principal, ProgramId, QueryCtx};
use ::program::{invalid, not_found};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, Set};

use crate::operators::moderating;
use crate::refusals::{sent_by, voted};
use crate::rules::{OF_PROGRAM, account, acting, may_act, stands_for_nothing};
use crate::{
    Control, EphemeralKey, ListedKey, Opening, Opens, PageRequest, PageResponse, ResourceAddress,
    Rights, ephemeral_proven,
};

pub(crate) const EPHEMERAL: Map<Vec<u8>, Ephemeral> = Map::new("ephemeral/");
/// The keys of each thing, by a number that goes down the later one ends: whoever looks for one that
/// opens the thing now finds it before those that ended.
pub(crate) const EPHEMERAL_OF: Set<(Place, u64, Vec<u8>)> = Set::new("ephemeral-of/");
const KEY_BYTES: usize = 32;
const AT_ONCE: u64 = 20;

/// A thing under the account of the program that keeps it, by its kind and id.
type Place = (AccountNumber, String, String);

/// A key as it is kept: its thing, what may be done with it, until when, who opened it, none for the
/// validators' vote, and when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Ephemeral {
    place: Place,
    rights: Rights,
    until: u64,
    by: Option<AccountNumber>,
    at: u64,
}

/// Lets a key at what `opens` says, or with none ends it.
pub(crate) fn set(ctx: &ExecCtx, key: Vec<u8>, opens: Option<Opening>) -> Result<(), Error> {
    match opens {
        Some(opening) => add(ctx, key, opening),
        None => remove(ctx, key),
    }
}

fn add(ctx: &ExecCtx, key: Vec<u8>, opening: Opening) -> Result<(), Error> {
    let Opening {
        place,
        rights,
        until,
        proof,
    } = opening;
    let by = opener(ctx)?;
    if key.len() != KEY_BYTES {
        return Err(invalid(
            "an ephemeral key is the 32-byte Ed25519 public key of its secret",
        ));
    }
    stands_for_nothing(ctx, &key)?;
    ephemeral_proven(ctx, &key, &place, rights, until, by, proof)?;
    let at = ctx.env().time;
    if until <= at {
        return Err(invalid(format!(
            "until is when the key ends, in milliseconds since 1970, and {until} is past: it is {at} now"
        )));
    }
    let ResourceAddress { program, kind, id } = place;
    let keeper = keeper(ctx, &program)?;
    shareable_trait::opening(ctx, program, kind.clone(), id.clone(), rights, by);
    let place = (keeper, kind, id);
    EPHEMERAL_OF.insert(ctx, &(place.clone(), last_first(until), key.clone()));
    let kept = Ephemeral {
        place,
        rights,
        until,
        by,
        at,
    };
    EPHEMERAL.put(ctx, &key, &kept);
    Ok(())
}

/// A time as a key that sorts the later one first, and such a key as its time.
pub(crate) fn last_first(until: u64) -> u64 {
    u64::MAX - until
}

fn opener(ctx: &ExecCtx) -> Result<Option<AccountNumber>, Error> {
    let by_the_vote = ctx.env().authority().is_ok();
    if by_the_vote {
        return Ok(None);
    }
    if ctx.answers_its_own_alone()? {
        return Err(voted(
            ctx,
            "this network answers its own accounts and computers alone, so the validators' vote opens each thing it shows to anyone else".into(),
        ));
    }
    acting(ctx).map(Some)
}

fn remove(ctx: &ExecCtx, key: Vec<u8>) -> Result<(), Error> {
    let kept = EPHEMERAL.get(ctx, &key)?.ok_or_else(|| {
        not_found("there is no ephemeral key like this: EphemeralKeys lists those of a thing")
    })?;
    let by_its_opener = kept.by.is_some() && ctx.env().sender == kept.by.map(Principal::Account);
    let may_remove = by_its_opener || moderating(ctx)?;
    if !may_remove {
        return Err(not_its_opener(ctx, kept.by));
    }
    EPHEMERAL.remove(ctx, &key);
    EPHEMERAL_OF.remove(ctx, &(kept.place, last_first(kept.until), key));
    Ok(())
}

fn not_its_opener(ctx: &QueryCtx, by: Option<AccountNumber>) -> Error {
    match by {
        Some(by) => sent_by(
            ctx,
            by,
            format!(
                "account {by} opened this, so it ends it, or an operator of the network (Operators), or the validators' vote"
            ),
        ),
        None => voted(
            ctx,
            "the validators' vote opened this, so an operator of the network (Operators) or the vote ends it".into(),
        ),
    }
}

fn kept_at(ctx: &QueryCtx, place: ResourceAddress) -> Result<Place, Error> {
    let ResourceAddress { program, kind, id } = place;
    Ok((keeper(ctx, &program)?, kind, id))
}

fn keeper(ctx: &QueryCtx, program: &ProgramId) -> Result<AccountNumber, Error> {
    OF_PROGRAM.get(ctx, program)?.ok_or_else(|| {
        not_found(format!(
            "there is no program {program} here to keep a thing: name it by the id it runs under"
        ))
    })
}

/// Whether a key opens its thing now. One the vote opened does until its day. An account's does while
/// that account acts too and the network answers more than its own, since a closed one shows nothing
/// the vote did not open.
fn stands(ctx: &QueryCtx, kept: &Ephemeral) -> Result<bool, Error> {
    if ctx.env().time >= kept.until {
        return Ok(false);
    }
    let Some(by) = kept.by else {
        return Ok(true);
    };
    if ctx.answers_its_own_alone()? {
        return Ok(false);
    }
    may_act(ctx, by)
}

/// The key as everyone here reads it, or none where the program that kept its thing is gone.
fn told(ctx: &QueryCtx, key: Vec<u8>, kept: Ephemeral) -> Result<Option<EphemeralKey>, Error> {
    let (keeper, kind, id) = kept.place;
    let Control::System { program } = account(ctx, keeper)?.control else {
        return Ok(None);
    };
    Ok(Some(EphemeralKey {
        key,
        place: ResourceAddress { program, kind, id },
        rights: kept.rights,
        until: kept.until,
        by: kept.by,
        at: kept.at,
    }))
}

fn standing(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<EphemeralKey>, Error> {
    match EPHEMERAL.get(ctx, &key)? {
        Some(kept) if stands(ctx, &kept)? => told(ctx, key, kept),
        _ => Ok(None),
    }
}

fn listed(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<ListedKey>, Error> {
    let Some(kept) = EPHEMERAL.get(ctx, &key)? else {
        return Ok(None);
    };
    let opens = stands(ctx, &kept)?;
    Ok(told(ctx, key, kept)?.map(|key| ListedKey { key, opens }))
}

/// What a key opens now to whoever holds its secret.
pub(crate) fn key(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<Open<EphemeralKey>>, Error> {
    Ok(standing(ctx, key)?.map(|key| Open::of(&key)))
}

/// The same for somebody who holds one: which program to ask and until when, and never of what.
pub(crate) fn opens(ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<Open<Opens>>, Error> {
    let opens = |key: EphemeralKey| {
        Open::of(&Opens {
            program: key.place.program,
            rights: key.rights,
            until: key.until,
        })
    };
    Ok(standing(ctx, key)?.map(opens))
}

pub(crate) fn keys(
    ctx: &QueryCtx,
    place: Option<ResourceAddress>,
    page: &PageRequest,
) -> Result<PageResponse<Open<ListedKey>>, Error> {
    let keys = match place {
        Some(place) => EPHEMERAL_OF.range_of(ctx, &kept_at(ctx, place)?, page)?,
        None => EPHEMERAL_OF.range(ctx, page)?,
    };
    let listed = keys.try_map(|(_, _, key)| listed(ctx, key))?;
    Ok(listed.filter_map(|key| key.map(|key| Open::of(&key))))
}

/// Whether some key opens the thing now: none does from the first that ended on.
pub(crate) fn shown_outside(ctx: &QueryCtx, place: ResourceAddress) -> Result<bool, Error> {
    let place = kept_at(ctx, place)?;
    let ended = last_first(ctx.env().time);
    let mut page = PageRequest::first(AT_ONCE);
    loop {
        let keys = EPHEMERAL_OF.range_of(ctx, &place, &page)?;
        for (_, at, key) in keys.items {
            if at >= ended {
                return Ok(false);
            }
            if standing(ctx, key)?.is_some() {
                return Ok(true);
            }
        }
        match keys.next {
            Some(next) => page = PageRequest::resume(Some(next), AT_ONCE),
            None => return Ok(false),
        }
    }
}
