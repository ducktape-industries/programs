//! Asks for a secret and the one judgement each takes: a person's device asks for a value as its
//! own account, and the ask is refused, waits for the value, or waits for its owner's choice.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized};

use crate::chosen;
use crate::state::{ASK_KEY, ASKS, ASKS_OF_SECRET, CHOSEN, HELD, Key, NEXT_ASK, Name, SECRETS};
use crate::vault::holder;
use crate::{AskEntry, AskRow, AskState, For, PageRequest, PageResponse, To};

fn admits(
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

fn judged(ctx: &QueryCtx, name: &Name, sender: Option<AccountNumber>) -> Result<AskState, Error> {
    let Some(account) = sender else {
        return Err(invalid(
            "a device asks for a delivery to itself, as its own account",
        ));
    };
    let Some(secret) = SECRETS.get(ctx, name)? else {
        return Err(not_found(format!(
            "account {} has made no secret {}",
            name.0, name.1
        )));
    };
    if !admits(ctx, secret.access.read, name.0, account)? {
        return Err(invalid(format!(
            "account {account} may not read this secret"
        )));
    }
    match holder(ctx, name)? {
        Some(_) => Ok(AskState::WaitingOwner),
        None => Ok(AskState::WaitingValue),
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
    Ok(())
}

pub(crate) fn asked(ctx: &QueryCtx, id: u64) -> Result<AskRow, Error> {
    ask_row(ctx, id)?.ok_or_else(|| not_found(format!("no ask {id}")))
}

pub(crate) fn ask(ctx: &ExecCtx, name: Name, to: To, why: For) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let sender = ctx.sender_account().ok();
    let state = judged(ctx, &name, sender)?;
    chosen::seated(ctx)?;
    let id = NEXT_ASK.get(ctx)?.unwrap_or_default();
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
    put_ask(ctx, id, &row)?;
    chosen::ask(ctx, id, None, &row)
}

fn forget(ctx: &ExecCtx, id: u64, row: &AskRow) -> Result<(), Error> {
    ASKS_OF_SECRET.remove(ctx, &(row.owner, row.name.clone(), id));
    ASK_KEY.remove(ctx, &id);
    ASKS.remove(ctx, &(row.key.clone(), id));
    chosen::withdraw(ctx, id, row)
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
            let waited = row.clone();
            row.state = AskState::Admitted;
            put_ask(ctx, id, &row)?;
            chosen::settle(ctx, id, &waited, true)
        }
        AskState::Admitted => Ok(()),
        AskState::Answered { .. } => Err(invalid(format!("ask {id} is already answered"))),
        AskState::Declined => Err(invalid(format!("ask {id} is already declined"))),
        AskState::Failed { why } => Err(invalid(format!("ask {id} already failed: {why}"))),
    }
}

pub(crate) fn decline(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let waited = owners(ctx, id)?;
    let row = AskRow {
        state: AskState::Declined,
        ..waited.clone()
    };
    put_ask(ctx, id, &row)?;
    match chosen::waiting(&waited.state) {
        true => chosen::settle(ctx, id, &waited, false),
        false => Ok(()),
    }
}

fn admitted_here(ctx: &ExecCtx, id: u64) -> Result<AskRow, Error> {
    let row = asked(ctx, id)?;
    if row.state != AskState::Admitted {
        return Err(invalid(format!("ask {id} is not admitted")));
    }
    let holding = HELD.get(ctx, &(row.owner, row.name.clone()))?;
    if holding != Some(ctx.env().signer()?) {
        return Err(unauthorized("only the node holding the value answers it"));
    }
    Ok(row)
}

pub(crate) fn answer(ctx: &ExecCtx, id: u64, sealed: Vec<u8>) -> Result<(), Error> {
    let mut row = admitted_here(ctx, id)?;
    row.state = AskState::Answered { sealed };
    put_ask(ctx, id, &row)
}

pub(crate) fn unanswerable(ctx: &ExecCtx, id: u64, why: String) -> Result<(), Error> {
    let mut row = admitted_here(ctx, id)?;
    row.state = AskState::Failed { why };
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

pub(crate) fn index_choices_page(
    ctx: &ExecCtx,
    page: &PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = ASK_KEY.range(ctx, page)?;
    for (id, key) in &walked.items {
        let Some(row) = ASKS.get(ctx, &(key.clone(), *id))? else {
            continue;
        };
        let unasked = chosen::waiting(&row.state) & !CHOSEN.has(ctx, id);
        if !unasked {
            continue;
        }
        match SECRETS.has(ctx, &(row.owner, row.name.clone())) {
            true => {
                put_ask(ctx, *id, &row)?;
                chosen::ask(ctx, *id, Some(&row), &row)?;
            }
            false => forget(ctx, *id, &row)?,
        }
    }
    Ok(walked.next)
}

pub(crate) fn index_choices(ctx: &ExecCtx, page: &PageRequest) -> Result<(), Error> {
    let answered = index_choices_page(ctx, page)?;
    ctx.set_return_data(abi::encode(&answered));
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
