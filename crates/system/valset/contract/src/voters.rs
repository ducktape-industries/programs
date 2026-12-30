//! Which accounts cast the validators' votes: a validator votes by its node key, and the account that
//! manages the active program account that key sits on votes for it, or the user who holds the key
//! ([`voter_for`]). That program account is the computer's own: no person signs as it.
use abi::role;
use identity_contract::{self as identity, AccountNumber, Kind, Profile, Standing};
use program::{Error, QueryCtx, code, unexpected_reply};

use crate::{Query, Reply};

pub fn account_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    let bound = &ctx.env().role(role::IDENTITY)?.clone();
    match ctx.query(bound, &identity::Query::OfKey { key: key.to_vec() }) {
        Ok(identity::Reply::Number(account)) => Ok(account),
        Ok(other) => Err(unexpected_reply(bound, "Number", &other)),
        Err(refusal) if refusal.code == code::UNAUTHORIZED => Ok(None),
        Err(refusal) => Err(refusal),
    }
}

fn holder_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<Profile>, Error> {
    let Some(account) = account_of(ctx, key)? else {
        return Ok(None);
    };
    profile_of(ctx, account)
}

fn profile_of(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<Profile>, Error> {
    let bound = &ctx.env().role(role::IDENTITY)?.clone();
    match ctx.query(bound, &identity::Query::Profile { number })? {
        identity::Reply::Profile(profile) => Ok(profile),
        other => Err(unexpected_reply(bound, "Profile", &other)),
    }
}

/// The op a person entrusts for their votes to be cast.
pub const VOTE: &str = "vote";

/// Who votes for a validator whose key is on the account `holder`.
pub fn votes_as(holder: AccountNumber, kind: &Kind) -> Option<AccountNumber> {
    match kind {
        Kind::User => Some(holder),
        Kind::Program {
            manager,
            standing: Standing::Active,
            ..
        } => Some(*manager),
        _ => None,
    }
}

pub fn voter_for(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    Ok(holder_of(ctx, key)?.and_then(|holder| votes_as(holder.number, &holder.kind)))
}

pub struct Seat {
    pub holder: AccountNumber,
    pub voter: Option<AccountNumber>,
}

fn validators(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    let seat = &ctx.env().role(role::VALIDATORS)?.clone();
    match ctx.query(seat, &Query::Validators)? {
        Reply::Validators(keys) => Ok(keys),
        other => Err(unexpected_reply(seat, "Validators", &other)),
    }
}

fn seats_among(ctx: &QueryCtx, validators: &[Vec<u8>]) -> Result<Vec<Seat>, Error> {
    let mut seats = Vec::new();
    for key in validators {
        seats.extend(holder_of(ctx, key)?.map(|holder| Seat {
            holder: holder.number,
            voter: votes_as(holder.number, &holder.kind),
        }));
    }
    Ok(seats)
}

/// The seat of the validator whose computer `account` is; none for any other account.
pub fn computers_seat(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<Seat>, Error> {
    let kind = profile_of(ctx, account)?.map(|profile| profile.kind);
    let Some(Kind::Program { script: None, .. }) = kind else {
        return Ok(None);
    };
    let seats = seats_among(ctx, &validators(ctx)?)?;
    Ok(seats.into_iter().find(|seat| seat.holder == account))
}

pub fn voters(ctx: &QueryCtx) -> Result<Vec<AccountNumber>, Error> {
    voters_among(ctx, &validators(ctx)?)
}

pub fn voters_among(ctx: &QueryCtx, validators: &[Vec<u8>]) -> Result<Vec<AccountNumber>, Error> {
    let mut voters = (seats_among(ctx, validators)?.iter())
        .filter_map(|seat| seat.voter)
        .collect::<Vec<_>>();
    voters.sort_unstable();
    voters.dedup();
    Ok(voters)
}
