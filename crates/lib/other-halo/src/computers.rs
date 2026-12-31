//! A computer from its first word on: it lists itself, the account it asks says that it is theirs, its halo
//! says what it can do and what it runs, and it is taken out for good.
use std::collections::BTreeMap;

use abi::AccountNumber;
use halo_role::{Capability, Coordinator, Coordinators, Open, Removed, Runs};
use identity_role::NodeInvite;
use program::kernel::error_from;
use program::{
    Error, ExecCtx, QueryCtx, Reply as Wanted, Scheme, invalid, not_found, unauthorized,
    unexpected_reply, wrong_state,
};

use crate::rows::{CameBy, MEETS, Machine, PROGRAMS, Stands, kept, stands};

const LONGEST_NAME: usize = 255;

pub(crate) fn register(ctx: &ExecCtx, asks: AccountNumber) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let was = stands(ctx, &key)?;
    let now = asking(ctx, &was, asks);
    keeps(ctx, &key, &was, Some(now))
}

fn asking(ctx: &ExecCtx, was: &Stands, asks: AccountNumber) -> Machine {
    match was.computer.clone() {
        Some(listed) => Machine {
            asks: Some(asks),
            came_by: None,
            ..listed
        },
        None => Machine::asking(asks, ctx.env().height),
    }
}

pub(crate) fn register_invited(
    ctx: &ExecCtx,
    name: String,
    invite: Vec<u8>,
    proof: Vec<u8>,
) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let is_a_name = !name.trim().is_empty() & (name.len() <= LONGEST_NAME);
    if !is_a_name {
        return Err(invalid(format!(
            "a computer calls itself by 1 to {LONGEST_NAME} bytes, not {name:?}"
        )));
    }
    let made = who_invited(ctx, invite.clone())?;
    let (signed, proven) = (key.clone(), proof.clone());
    identity_role::invite_proven(ctx, &invite, Scheme::Ed25519, signed, proven)?;
    let was = stands(ctx, &key)?;
    let now = asking(ctx, &was, made.owner);
    let is_anothers = now.owner.is_some_and(|owner| owner != made.owner);
    if is_anothers {
        return Err(wrong_state("this computer is another account's already"));
    }
    let came_by = CameBy {
        name,
        invite,
        proof,
    };
    let waits = made.asks & now.owner.is_none();
    if waits {
        let came_by = Some(came_by);
        return keeps(ctx, &key, &was, Some(Machine { came_by, ..now }));
    }
    keeps(ctx, &key, &was, Some(theirs(now, made.owner)))?;
    has_an_account(ctx, key, Some(came_by))
}

fn who_invited(ctx: &QueryCtx, key: Vec<u8>) -> Result<NodeInvite, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_role::Query::NodeInvite { key };
    let made = match ctx.query(identity.clone(), &asked)? {
        identity_role::Reply::NodeInvite(made) => made,
        other => return Err(unexpected_reply(&identity, "NodeInvite", &other)),
    };
    let made = made.ok_or_else(|| {
        not_found(
            "no invite for a computer stands under this key: it was used, taken back or ran out",
        )
    })?;
    (made.read()).ok_or_else(|| wrong_state("identity answers an invite this program cannot read"))
}

pub(crate) fn claim(ctx: &ExecCtx, key: &Vec<u8>) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    let was = stands(ctx, key)?;
    let listed = was.listed(key)?;
    let may_claim = [listed.asks, listed.owner].contains(&Some(by));
    if !may_claim {
        return Err(unauthorized(format!(
            "computer {} asks another account, not {by}, whether it is theirs",
            abi::hex(key)
        )));
    }
    let came_by = listed.came_by.clone();
    keeps(ctx, key, &was, Some(theirs(listed, by)))?;
    has_an_account(ctx, key.clone(), came_by)
}

/// Nothing another owner let run there stays.
fn theirs(listed: Machine, owner: AccountNumber) -> Machine {
    let is_theirs = listed.owner == Some(owner);
    let apps = match is_theirs {
        true => listed.apps,
        false => BTreeMap::new(),
    };
    Machine {
        owner: Some(owner),
        asks: listed.asks.filter(|asked| *asked != owner),
        came_by: None,
        apps,
        ..listed
    }
}

fn has_an_account(ctx: &ExecCtx, key: Vec<u8>, came_by: Option<CameBy>) -> Result<(), Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let (to, wanted) = match came_by {
        None => (identity_role::Computer::Acts, Wanted::Wanted),
        Some(CameBy {
            name,
            invite,
            proof,
        }) => {
            let invited = identity_role::Computer::Invited {
                name,
                invite,
                proof,
            };
            (invited, Wanted::None)
        }
    };
    ctx.emit(
        identity,
        &identity_role::Op::SetComputer { key, to },
        wanted,
    );
    Ok(())
}

pub(crate) fn take_out(ctx: &ExecCtx, key: &Vec<u8>) -> Result<(), Error> {
    let was = stands(ctx, key)?;
    let owner = was.computer.as_ref().and_then(|listed| listed.owner);
    let by_itself = ctx.env().signer().is_ok_and(|signer| signer == *key);
    let by_its_owner = ctx.sender_account().is_ok_and(|by| owner == Some(by));
    let by_the_vote = ctx.env().authority().is_ok();
    if !(by_itself | by_its_owner | by_the_vote) {
        return Err(unauthorized(format!(
            "only computer {}'s own key, its owner or the validators' vote take it out",
            abi::hex(key)
        )));
    }
    let validators = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let taken_out = validators_role::Op::TakenOut { key: key.clone() };
    ctx.emit(validators, &taken_out, Wanted::None);
    let mut removed = Removed::default();
    if let Some(listed) = &was.computer {
        let at_work = listed.apps.values().filter_map(|app| app.work.as_ref());
        removed.slots = at_work.map(|work| work.id).collect();
        kept(ctx, key, &was, None)?;
        let every = PROGRAMS.all(ctx)?.into_iter().map(|(program, _)| program);
        tell(ctx, key, every)?;
        let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
        let stops = identity_role::Op::SetComputer {
            key: key.clone(),
            to: identity_role::Computer::Stopped,
        };
        ctx.emit(identity, &stops, Wanted::Wanted);
    }
    ctx.set_return_data(abi::encode(&removed));
    Ok(())
}

pub(crate) fn describe(ctx: &ExecCtx, can: Vec<Capability>) -> Result<(), Error> {
    says(ctx, |listed| Machine { can, ..listed })
}

pub(crate) fn runs(ctx: &ExecCtx, told: Open<Runs>) -> Result<(), Error> {
    Runs::told(&told).map_err(error_from)?;
    says(ctx, |listed| Machine {
        runs: Some(told),
        ..listed
    })
}

/// What a computer says of itself, by its own key.
fn says(ctx: &ExecCtx, now: impl FnOnce(Machine) -> Machine) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let was = stands(ctx, &key)?;
    let listed = was.listed(&key)?;
    match listed.owner {
        Some(_) => keeps(ctx, &key, &was, Some(now(listed))),
        None => Err(wrong_state("nobody said yet that this computer is theirs")),
    }
}

/// Keeps `now` of a computer that stood as `was`, and has each program that ran there otherwise hear of it.
pub(crate) fn keeps(
    ctx: &ExecCtx,
    key: &Vec<u8>,
    was: &Stands,
    now: Option<Machine>,
) -> Result<(), Error> {
    let otherwise = kept(ctx, key, was, now)?;
    tell(ctx, key, otherwise)
}

fn tell(
    ctx: &ExecCtx,
    key: &[u8],
    programs: impl IntoIterator<Item = String>,
) -> Result<(), Error> {
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    for target in programs {
        let told = scheduler_role::Op::Book {
            when: scheduler_role::When::Height(ctx.env().height + 1),
            target,
            payload: placed_trait::takes_less(key.to_vec()),
            told: None,
        };
        ctx.emit(scheduler.clone(), &told, Wanted::None);
    }
    Ok(())
}

pub(crate) fn meet_at(ctx: &ExecCtx, list: Vec<Coordinator>) -> Result<(), Error> {
    ctx.env().authority()?;
    let sequence = MEETS.get(ctx)?.unwrap_or_default().sequence + 1;
    MEETS.put(ctx, &Coordinators { sequence, list });
    Ok(())
}
