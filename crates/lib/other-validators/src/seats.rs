//! The computers of the network, which of them validate, and what the network runs by.
use std::collections::BTreeMap;

use abi::carrier::Runs;
use abi::carrier::valset::{INVITE_NAMESPACE, Invite, registered_halo};
use abi::kernel::validators::{BLOCK_TIME_MS, LIMITS};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::kernel::error_from;
use program::{
    Error, ExecCtx, QueryCtx, Scheme, decoded, invalid, not_found, unauthorized, wrong_state,
};
use store::{Item, Map, Set};
use validators_role::protocol::{Founding, START, Start, opening};
use validators_role::{COMPUTERS, Genesis, Limits, Open, QueryPolicy, follows};

const KEY_LEN: usize = 32;

pub const MEMBERS: Map<Vec<u8>, Member> = Map::new(COMPUTERS);
pub const SEATS: Item<Comes<Vec<Vec<u8>>>> = Item::new("seats");
pub const RUNS_BY: Item<RunsBy> = Item::new("runs-by");
pub const SPENT: Set<Vec<u8>> = Set::new("spent/");

#[derive(Clone, Default, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Member {
    pub address: Option<String>,
    /// Empty where the others meet it by its key.
    pub halo: String,
    pub speaks: Vec<String>,
    pub runs: Option<Open<Runs>>,
}

/// What holds now, and what a vote has take its place as an epoch opens.
#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Comes<T> {
    now: T,
    next: Option<(u64, T)>,
}

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunsBy {
    pub cap: u32,
    pub queries: QueryPolicy,
    pub door: bool,
    pub limits: Comes<Option<Limits>>,
    pub block_time: Comes<Option<u64>>,
}

impl<T: Clone + PartialEq> Comes<T> {
    fn of(now: T) -> Comes<T> {
        Comes { now, next: None }
    }

    pub fn at(&self, height: u64) -> &T {
        match &self.next {
            Some((from, next)) if *from <= height => next,
            _ => &self.now,
        }
    }

    /// What holds once the next epoch opens.
    pub fn then(&self) -> &T {
        self.next.as_ref().map_or(&self.now, |(_, next)| next)
    }

    /// What is still to come, and from which block.
    pub fn coming(&self, height: u64) -> Option<&(u64, T)> {
        self.next.as_ref().filter(|(from, _)| *from > height)
    }

    pub fn change(&mut self, ctx: &QueryCtx, to: T) -> Result<(), Error> {
        if *self.then() == to {
            return Ok(());
        }
        let height = ctx.env().height;
        let from = opening(height, epoch_length(ctx)?);
        let from = from.ok_or_else(|| wrong_state("no epoch opens after this one"))?;
        *self = Comes {
            now: self.at(height).clone(),
            next: Some((from, to)),
        };
        Ok(())
    }
}

type Founded = (Genesis, Founding, BTreeMap<String, Vec<u8>>);

pub fn found(ctx: &ExecCtx, (genesis, founding, settings): Founded) -> Result<(), Error> {
    if founding.epoch_length == 0 {
        return Err(invalid("an epoch has a block at least"));
    }
    let mut seated = Vec::new();
    for founder in genesis.validators {
        let member = Member {
            address: founder.address,
            halo: founder.halo,
            ..Member::default()
        };
        MEMBERS.put(ctx, &founder.key, &member);
        seated.push(founder.key);
    }
    seated.sort();
    if seated.is_empty() {
        return Err(invalid("a council has a seat at least"));
    }
    SEATS.put(ctx, &Comes::of(seated));
    let limits = settings.get(LIMITS);
    let limits = limits.map(|told| decoded::<Option<Limits>>("council", LIMITS, told));
    let block_time = settings.get(BLOCK_TIME_MS);
    let block_time = block_time.map(|told| decoded::<u64>("council", BLOCK_TIME_MS, told));
    let runs_by = RunsBy {
        cap: genesis.member_cap,
        queries: genesis.queries,
        door: false,
        limits: Comes::of(limits.transpose()?.flatten()),
        block_time: Comes::of(block_time.transpose()?),
    };
    RUNS_BY.put(ctx, &runs_by);
    START.put(ctx, &Start::Created(founding));
    Ok(())
}

fn founded<T>(row: Option<T>) -> Result<T, Error> {
    row.ok_or_else(|| wrong_state("this network was not founded with a council"))
}

pub fn runs_by(ctx: &QueryCtx) -> Result<RunsBy, Error> {
    founded(RUNS_BY.get(ctx)?)
}

fn seats(ctx: &QueryCtx) -> Result<Comes<Vec<Vec<u8>>>, Error> {
    founded(SEATS.get(ctx)?)
}

fn epoch_length(ctx: &QueryCtx) -> Result<u64, Error> {
    Ok(founded(START.get(ctx)?)?.founding().epoch_length)
}

/// Whose signatures the blocks of this epoch carry.
pub fn signers(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    Ok(seats(ctx)?.at(ctx.env().height).clone())
}

/// Who signs the next epoch, as things stand.
pub fn come(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    Ok(seats(ctx)?.then().clone())
}

/// Who votes now: the signers that did not leave.
pub fn council(ctx: &QueryCtx) -> Result<Vec<Vec<u8>>, Error> {
    let mut council = signers(ctx)?;
    council.retain(|key| MEMBERS.has(ctx, key));
    Ok(council)
}

pub fn member(ctx: &QueryCtx, key: &[u8]) -> Result<Member, Error> {
    let member = MEMBERS.get(ctx, &key.to_vec())?;
    member.ok_or_else(|| not_found("this key is no computer's of the network"))
}

fn without(seats: &[Vec<u8>], key: &[u8]) -> Vec<Vec<u8>> {
    let stay = seats.iter().filter(|seat| seat.as_slice() != key);
    stay.cloned().collect()
}

/// Whoever goes by this epoch's validators has to be able to go by the next one's.
fn can_follow(ctx: &QueryCtx, next: &[Vec<u8>]) -> Result<(), Error> {
    if next.is_empty() {
        return Err(wrong_state("the last validator stays"));
    }
    match follows(&signers(ctx)?, next) {
        true => Ok(()),
        false => Err(wrong_state(
            "too many seats change before the next epoch opens: do this once it has",
        )),
    }
}

/// The seats once a computer has one.
pub fn seated(ctx: &QueryCtx, key: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    let member = member(ctx, key)?;
    let mut next = come(ctx)?;
    if next.iter().any(|seat| seat == key) {
        return Err(wrong_state("this computer has a seat already"));
    }
    let runs = member.runs.as_ref().and_then(Open::read);
    let follows_the_network = runs.is_some_and(|runs| runs.caught_up.0.is_some());
    if !follows_the_network {
        return Err(wrong_state(
            "this computer did not say yet that it follows the network",
        ));
    }
    next.push(key.to_vec());
    next.sort();
    can_follow(ctx, &next)?;
    Ok(next)
}

/// The seats once a computer has none.
pub fn unseated(ctx: &QueryCtx, key: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    let come = come(ctx)?;
    let next = without(&come, key);
    if next.len() == come.len() {
        return Err(wrong_state("this computer has no seat"));
    }
    can_follow(ctx, &next)?;
    Ok(next)
}

pub fn reseat(ctx: &ExecCtx, next: Vec<Vec<u8>>) -> Result<(), Error> {
    let mut seats = seats(ctx)?;
    seats.change(ctx, next)?;
    SEATS.put(ctx, &seats);
    Ok(())
}

pub fn enroll(
    ctx: &ExecCtx,
    key: Vec<u8>,
    address: Option<String>,
    halo: String,
    invite: Option<Invite>,
) -> Result<(), Error> {
    if !halo.is_empty() {
        registered_halo(&halo).map_err(error_from)?;
    }
    let held = MEMBERS.get(ctx, &key)?;
    if held.is_none() {
        let_in(ctx, &key, invite)?;
    }
    let member = Member {
        address,
        halo,
        ..held.unwrap_or_default()
    };
    MEMBERS.put(ctx, &key, &member);
    Ok(())
}

fn let_in(ctx: &ExecCtx, key: &[u8], invite: Option<Invite>) -> Result<(), Error> {
    if key.len() != KEY_LEN {
        return Err(invalid(format!("a node's key is {KEY_LEN} bytes long")));
    }
    let runs_by = runs_by(ctx)?;
    if MEMBERS.all(ctx)?.len() >= runs_by.cap as usize {
        return Err(wrong_state(format!(
            "the network has {} computers, as many as it takes",
            runs_by.cap
        )));
    }
    match (runs_by.door, invite) {
        (true, _) => Ok(()),
        (false, Some(invite)) => take(ctx, invite),
        (false, None) => Err(unauthorized("a computer joins with a validator's invite")),
    }
}

fn take(ctx: &ExecCtx, invite: Invite) -> Result<(), Error> {
    let Invite {
        issuer,
        grant,
        signature,
    } = invite;
    let env = ctx.env();
    if grant.network != env.chain_id {
        return Err(invalid("this invite is for another network"));
    }
    if grant.expires <= env.time {
        return Err(invalid("this invite is over"));
    }
    let preimage = grant.preimage();
    let namespace = INVITE_NAMESPACE;
    if !ctx.verify(
        Scheme::Ed25519,
        issuer.clone(),
        namespace,
        preimage,
        signature,
    )? {
        return Err(unauthorized("nobody signed this invite"));
    }
    spend(ctx, issuer, grant.nonce)
}

pub fn withdraw_invite(ctx: &ExecCtx, issuer: Vec<u8>, nonce: [u8; 16]) -> Result<(), Error> {
    spend(ctx, issuer, nonce)
}

fn spend(ctx: &ExecCtx, issuer: Vec<u8>, nonce: [u8; 16]) -> Result<(), Error> {
    if !council(ctx)?.contains(&issuer) {
        return Err(unauthorized("an invite is a validator's"));
    }
    let number = [issuer, nonce.to_vec()].concat();
    if SPENT.has(ctx, &number) {
        return Err(wrong_state("this invite was used or taken back"));
    }
    SPENT.insert(ctx, &number);
    Ok(())
}

pub fn leave(ctx: &ExecCtx, key: &[u8]) -> Result<(), Error> {
    member(ctx, key)?;
    if come(ctx)?.iter().any(|seat| seat == key) {
        reseat(ctx, unseated(ctx, key)?)?;
    }
    MEMBERS.remove(ctx, &key.to_vec());
    Ok(())
}

pub fn taken_out(ctx: &ExecCtx, key: &[u8]) -> Result<(), Error> {
    let env = ctx.env();
    let halo = env.role(abi::role::HALO)?;
    if env.sending_program()? != *halo {
        return Err(unauthorized(format!(
            "{halo} alone says that a computer is out of the network"
        )));
    }
    match MEMBERS.has(ctx, &key.to_vec()) {
        true => leave(ctx, key),
        false => Ok(()),
    }
}

fn mend(ctx: &ExecCtx, key: &[u8], how: impl FnOnce(&mut Member)) -> Result<(), Error> {
    let mut member = member(ctx, key)?;
    how(&mut member);
    MEMBERS.put(ctx, &key.to_vec(), &member);
    Ok(())
}

pub fn reached_at(ctx: &ExecCtx, key: &[u8], halo: Option<String>) -> Result<(), Error> {
    if let Some(halo) = &halo {
        registered_halo(halo).map_err(error_from)?;
    }
    mend(ctx, key, |member| member.halo = halo.unwrap_or_default())
}

pub fn declare(ctx: &ExecCtx, key: &[u8], speaks: Vec<String>) -> Result<(), Error> {
    mend(ctx, key, |member| member.speaks = speaks)
}

pub fn runs(ctx: &ExecCtx, key: &[u8], told: Open<Runs>) -> Result<(), Error> {
    Runs::told(&told).map_err(error_from)?;
    mend(ctx, key, |member| member.runs = Some(told))
}
