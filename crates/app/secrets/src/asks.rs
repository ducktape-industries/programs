//! Asks for a secret and the one judgement each takes: which key asks, for which run or device,
//! and whether policy admits it, its owner must answer, its value must come, or it is refused.
use ::program::{
    AccountNumber, Error, ExecCtx, QueryCtx, already_exists, invalid, not_found, unauthorized,
};
use halo_contract::{Query as Halo, Reply as Halos};

use crate::noticed;
use crate::state::{
    ASK_FOR, ASK_KEY, ASKS, ASKS_OF_SECRET, HELD, INJECT, Key, NEXT_ASK, Name, SECRETS,
};
use crate::vault::{holder, slot_of};
use crate::{AskEntry, AskRow, AskState, For, PageRequest, PageResponse, To, Use, Verdict};

pub(crate) fn admits(
    ctx: &QueryCtx,
    policy: Option<u64>,
    owner: AccountNumber,
    account: AccountNumber,
) -> Result<bool, Error> {
    let Some(policy) = policy else {
        return Ok(account == owner);
    };
    let asked = ownership_contract::Query::Admits { policy, account };
    match ctx.query(ownership_contract::PROGRAM, &asked)? {
        ownership_contract::Reply::Admits(admitted) => Ok(admitted),
        _ => Err(invalid("ownership answered Admits with another reply")),
    }
}

fn runs_as(ctx: &QueryCtx, name: &str) -> Result<Option<String>, Error> {
    let asked = programs_contract::Query::Program(name.to_owned());
    match ctx.query(programs_contract::PROGRAM, &asked)? {
        programs_contract::Reply::Program { entry, .. } => Ok(entry.map(|entry| entry.program)),
        _ => Err(invalid("programs answered Program with another reply")),
    }
}

fn resolved(ctx: &QueryCtx, path: &str) -> Result<String, Error> {
    let Some(named) = ducklink::program_of(path) else {
        return Ok(path.to_owned());
    };
    let Some(current) = runs_as(ctx, &named)?.filter(|current| *current != named) else {
        return Ok(path.to_owned());
    };
    let spelled = (ducklink::path(&named, &[]), ducklink::path(&current, &[]));
    let (Some(old), Some(new)) = spelled else {
        return Ok(path.to_owned());
    };
    Ok(match path.strip_prefix(&old) {
        Some(rest) => new + rest,
        None => path.to_owned(),
    })
}

fn allowed(ctx: &QueryCtx, uses: &[Use], dest: &str, pin: Option<[u8; 32]>) -> Result<bool, Error> {
    let dest = resolved(ctx, dest)?;
    for used in uses.iter().filter(|used| used.pin == pin) {
        if resolved(ctx, &used.dest)? == dest {
            return Ok(true);
        }
    }
    Ok(false)
}

fn trusted_slot(ctx: &QueryCtx, node: &[u8], at: &str, trusted: &[String]) -> Result<bool, Error> {
    let Some(named) = ducklink::program_of(at) else {
        return Ok(false);
    };
    let program = runs_as(ctx, &named)?.unwrap_or(named);
    let Some(slot) = slot_of(ctx, program, node.to_vec())? else {
        return Ok(false);
    };
    match ctx.query(halo_contract::PROGRAM, &Halo::Terms { id: slot.id })? {
        Halos::Terms(terms) => {
            Ok(terms.is_some_and(|terms| terms.labels.iter().any(|label| trusted.contains(label))))
        }
        _ => Err(invalid("halo answered Terms with another reply")),
    }
}

fn approved(ctx: &QueryCtx, name: &Name, node: &[u8], at: &str) -> Result<bool, Error> {
    let run = (node.to_vec(), at.to_owned(), name.0, name.1.clone());
    let Some(id) = ASK_FOR.get(ctx, &run)? else {
        return Ok(false);
    };
    Ok(ASKS
        .get(ctx, &(node.to_vec(), id))?
        .is_some_and(|row| row.state == AskState::Admitted))
}

fn refused(why: impl Into<String>) -> Result<Verdict, Error> {
    Ok(Verdict::Refused { why: why.into() })
}

struct Inject<'a> {
    at: &'a str,
    account: AccountNumber,
    dest: &'a str,
    pin: Option<[u8; 32]>,
}

fn injecting(
    ctx: &QueryCtx,
    name: &Name,
    to: &To,
    from: &[u8],
    run: Inject,
) -> Result<Verdict, Error> {
    if from.is_empty() {
        return refused(
            "an inject is asked by the node that runs it, over a lane it opened, not through a relay",
        );
    }
    if *to != (To::Node { key: from.to_vec() }) {
        return refused("an inject's value is sealed to the node that asks for it");
    }
    let Some(secret) = SECRETS.get(ctx, name)? else {
        return Ok(Verdict::WaitingValue);
    };
    let inject = INJECT.get(ctx, name)?.unwrap_or_default();
    if !allowed(ctx, &inject.uses, run.dest, run.pin)? {
        return refused(format!(
            "{} is not a place this secret may be injected, or its endpoint changed since it was allowed",
            run.dest
        ));
    }
    if !trusted_slot(ctx, from, run.at, &inject.trusted)? {
        return refused(format!(
            "the slot on this node that runs {} carries none of the labels the secret trusts ({:?})",
            run.at, inject.trusted
        ));
    }
    if holder(ctx, name)?.is_none() {
        return Ok(Verdict::WaitingValue);
    }
    if approved(ctx, name, from, run.at)? {
        return Ok(Verdict::Admitted);
    }
    match admits(ctx, secret.access.inject, name.0, run.account)? {
        true => Ok(Verdict::Admitted),
        false => Ok(Verdict::WaitingOwner),
    }
}

fn delivering(
    ctx: &QueryCtx,
    name: &Name,
    to: &To,
    sender: Option<AccountNumber>,
) -> Result<Verdict, Error> {
    if !matches!(to, To::Device { .. }) {
        return refused("a delivery goes to a person's device");
    }
    let Some(account) = sender else {
        return refused("a device asks for a delivery to itself, as its own account");
    };
    let Some(secret) = SECRETS.get(ctx, name)? else {
        return Ok(Verdict::WaitingValue);
    };
    if !admits(ctx, secret.access.read, name.0, account)? {
        return refused(format!("account {account} may not read this secret"));
    }
    if holder(ctx, name)?.is_none() {
        return Ok(Verdict::WaitingValue);
    }
    Ok(Verdict::WaitingOwner)
}

pub(crate) fn judged(
    ctx: &QueryCtx,
    name: &Name,
    to: &To,
    why: &For,
    from: &[u8],
    sender: Option<AccountNumber>,
) -> Result<Verdict, Error> {
    match why {
        For::Inject {
            at,
            account,
            dest,
            pin,
        } => {
            let run = Inject {
                at,
                account: *account,
                dest,
                pin: *pin,
            };
            injecting(ctx, name, to, from, run)
        }
        For::Deliver => delivering(ctx, name, to, sender),
    }
}

pub(crate) fn ask_row(ctx: &QueryCtx, id: u64) -> Result<Option<AskRow>, Error> {
    let Some(key) = ASK_KEY.get(ctx, &id)? else {
        return Ok(None);
    };
    ASKS.get(ctx, &(key, id))
}

pub(crate) fn put_ask(ctx: &ExecCtx, id: u64, row: &AskRow) -> Result<(), Error> {
    let row = AskRow {
        revision: row.revision + 1,
        ..row.clone()
    };
    ASKS.put(ctx, &(row.key.clone(), id), &row);
    noticed::report(ctx, id, &row)
}

pub(crate) fn asked(ctx: &QueryCtx, id: u64) -> Result<AskRow, Error> {
    ask_row(ctx, id)?.ok_or_else(|| not_found(format!("no ask {id}")))
}

pub(crate) fn ask(ctx: &ExecCtx, name: Name, to: To, why: For) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let sender = ctx.sender_account().ok();
    let state = match judged(ctx, &name, &to, &why, &key, sender)? {
        Verdict::Admitted => AskState::Admitted,
        Verdict::WaitingOwner => AskState::WaitingOwner,
        Verdict::WaitingValue => AskState::WaitingValue,
        Verdict::Refused { why } => return Err(invalid(why)),
    };
    let id = NEXT_ASK.get(ctx)?.unwrap_or_default();
    if let For::Inject { at, .. } = &why {
        let run = (key.clone(), at.clone(), name.0, name.1.clone());
        if ASK_FOR.has(ctx, &run) {
            return Err(already_exists(format!(
                "this node already asked for {}/{} for {at}",
                name.0, name.1
            )));
        }
        ASK_FOR.put(ctx, &run, &id);
    }
    NEXT_ASK.put(ctx, &(id + 1));
    ASKS_OF_SECRET.insert(ctx, &(name.0, name.1.clone(), id));
    ASK_KEY.put(ctx, &id, &key);
    let row = AskRow {
        owner: name.0,
        name: name.1,
        to,
        why,
        key,
        by: sender,
        state,
        at: ctx.env().height,
        revision: 0,
    };
    put_ask(ctx, id, &row)
}

fn forget(ctx: &ExecCtx, id: u64, row: &AskRow) -> Result<(), Error> {
    if let For::Inject { at, .. } = &row.why {
        let run = (row.key.clone(), at.clone(), row.owner, row.name.clone());
        ASK_FOR.remove(ctx, &run);
    }
    ASKS_OF_SECRET.remove(ctx, &(row.owner, row.name.clone(), id));
    ASK_KEY.remove(ctx, &id);
    ASKS.remove(ctx, &(row.key.clone(), id));
    noticed::withdraw(ctx, id, row)
}

fn owners(ctx: &ExecCtx, id: u64) -> Result<AskRow, Error> {
    let row = asked(ctx, id)?;
    if ctx.sender_account()? != row.owner {
        return Err(unauthorized(format!(
            "only account {} answers ask {id}",
            row.owner
        )));
    }
    Ok(row)
}

pub(crate) fn approve(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let mut row = owners(ctx, id)?;
    match row.state {
        AskState::WaitingOwner | AskState::WaitingValue => {
            row.state = AskState::Admitted;
            put_ask(ctx, id, &row)
        }
        AskState::Admitted => Ok(()),
        AskState::Answered { .. } => Err(invalid(format!("ask {id} is already answered"))),
        AskState::Declined => Err(invalid(format!("ask {id} is already declined"))),
    }
}

pub(crate) fn decline(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let mut row = owners(ctx, id)?;
    row.state = AskState::Declined;
    put_ask(ctx, id, &row)
}

pub(crate) fn answer(ctx: &ExecCtx, id: u64, sealed: Vec<u8>) -> Result<(), Error> {
    let mut row = asked(ctx, id)?;
    if row.why != For::Deliver {
        return Err(invalid(format!(
            "ask {id} is an inject, answered over its lane"
        )));
    }
    if row.state != AskState::Admitted {
        return Err(invalid(format!("ask {id} is not admitted")));
    }
    let holding = HELD.get(ctx, &(row.owner, row.name.clone()))?;
    if holding != Some(ctx.env().signer()?) {
        return Err(unauthorized("only the node holding the value answers it"));
    }
    row.state = AskState::Answered { sealed };
    put_ask(ctx, id, &row)
}

pub(crate) fn close(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let row = asked(ctx, id)?;
    if ctx.env().signer()? != row.key {
        return Err(unauthorized(format!(
            "only the key that asked closes ask {id}"
        )));
    }
    forget(ctx, id, &row)
}

pub(crate) fn forget_secret(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    for (_, _, id) in ASKS_OF_SECRET.scan(ctx, ASKS_OF_SECRET.prefix_of(name))? {
        if let Some(row) = ask_row(ctx, id)? {
            forget(ctx, id, &row)?;
        }
    }
    Ok(())
}

fn entry(ctx: &QueryCtx, id: u64) -> Result<AskEntry, Error> {
    Ok(AskEntry {
        id,
        ask: asked(ctx, id)?,
    })
}

pub(crate) fn asks(
    ctx: &QueryCtx,
    owner: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<AskEntry>, Error> {
    ASKS_OF_SECRET
        .range_of(ctx, &owner, page)?
        .try_map(|(_, _, id)| entry(ctx, id))
}

pub(crate) fn asks_of(
    ctx: &QueryCtx,
    key: Key,
    page: &PageRequest,
) -> Result<PageResponse<AskEntry>, Error> {
    Ok(ASKS
        .range_of(ctx, &key, page)?
        .map(|((_, id), ask)| AskEntry { id, ask }))
}
