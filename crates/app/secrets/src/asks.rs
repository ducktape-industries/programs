//! Asks for a secret and the one judgement each takes: a person's device asks for a value as its
//! own account, and the ask is refused, waits for the value, or waits for its owner's choice.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized};

use awaits_contract::{Ending, Ends as _};

use crate::chosen;
use crate::ends::{Work, ask_ended, ask_taken_away};
use crate::following::{PAGE, outlived};
use crate::state::{
    ASK_KEY, ASKS, ASKS_OF_SECRET, CHOSEN, HELD, Key, NEXT_ASK, Name, OFFERS_OF_SECRET,
    OFFERS_TO_ACCOUNT, OPEN_ASKS, OPEN_NOTED, SECRETS,
};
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
    note_open(ctx, id, &row);
    ask_ended(ctx, id, &row)
}

fn is_open(state: &AskState) -> bool {
    chosen::waiting(state) | (*state == AskState::Admitted)
}

fn note_open(ctx: &ExecCtx, id: u64, row: &AskRow) {
    let open = (row.owner, row.name.clone(), id);
    match is_open(&row.state) {
        true => OPEN_ASKS.insert(ctx, &open),
        false => OPEN_ASKS.remove(ctx, &open),
    }
}

pub(crate) fn note_open_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    OPEN_NOTED.page(ctx, &ASKS, limit, |(_, id), row| {
        note_open(ctx, id, &row);
        Ok(())
    })
}

pub(crate) fn asked(ctx: &QueryCtx, id: u64) -> Result<AskRow, Error> {
    match ask_row(ctx, id)? {
        Some(row) => Ok(row),
        None if was_made(ctx, id)? => Err(not_found(format!(
            "ask {id} is gone: it was closed, or its secret was removed"
        ))),
        None => Err(not_found(format!("no ask {id}"))),
    }
}

fn was_made(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(NEXT_ASK.get(ctx)?.is_some_and(|next| id < next))
}

pub(crate) fn ask(ctx: &ExecCtx, name: Name, to: To, why: For) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    let sender = ctx.sender_account().ok();
    let state = judged(ctx, &name, sender)?;
    chosen::seated(ctx)?;
    let id = NEXT_ASK.get(ctx)?.unwrap_or_default();
    NEXT_ASK.put(ctx, &(id + 1));
    let about = crate::secret_path(name.0, &name.1);
    ctx.ending(Ending::later(&Work::Ask(id), about))?;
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
    OPEN_ASKS.remove(ctx, &(row.owner, row.name.clone(), id));
    ASK_KEY.remove(ctx, &id);
    ASKS.remove(ctx, &(row.key.clone(), id));
    ask_taken_away(ctx, id, row)?;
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
        AskState::Admitted | AskState::Answered { .. } => Ok(()),
        AskState::Declined => Err(invalid(format!("ask {id} is already declined"))),
        AskState::Failed { why } => Err(invalid(format!("ask {id} already failed: {why}"))),
    }
}

pub(crate) fn decline(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let waited = owners(ctx, id)?;
    match waited.state {
        AskState::WaitingOwner | AskState::WaitingValue => {
            let row = AskRow {
                state: AskState::Declined,
                ..waited.clone()
            };
            put_ask(ctx, id, &row)?;
            chosen::settle(ctx, id, &waited, false)
        }
        AskState::Declined => Ok(()),
        AskState::Admitted | AskState::Answered { .. } | AskState::Failed { .. } => Err(invalid(
            format!("ask {id} was approved already: closing it takes the approval back"),
        )),
    }
}

fn admitted_here(ctx: &ExecCtx, id: u64) -> Result<AskRow, Error> {
    let row = asked(ctx, id)?;
    if row.state != AskState::Admitted {
        return Err(invalid(format!("ask {id} is not admitted")));
    }
    let name = (row.owner, row.name.clone());
    if outlived(ctx, &name, id)? {
        return Err(invalid(format!(
            "ask {id} was admitted for a value that is gone: it waits for its owner again"
        )));
    }
    let holding = HELD.get(ctx, &name)?;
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
    let gone = ask_row(ctx, id)?.is_none() && was_made(ctx, id)?;
    if gone {
        return Ok(());
    }
    let row = asked(ctx, id)?;
    let asker = ctx.env().signer().is_ok_and(|key| key == row.key);
    let owner = ctx.sender_account().is_ok_and(|sender| sender == row.owner);
    if !(asker | owner) {
        return Err(unauthorized(format!(
            "only the key that asked and account {}, whose secret it is, close ask {id}",
            row.owner
        )));
    }
    forget(ctx, id, &row)
}

pub(crate) fn forget_page(ctx: &ExecCtx, name: &Name) -> Result<bool, Error> {
    let offers = OFFERS_OF_SECRET.prefix_of(name).limit(PAGE);
    let offers = OFFERS_OF_SECRET.scan(ctx, offers)?;
    let asks = ASKS_OF_SECRET.prefix_of(name).limit(PAGE);
    let asks = ASKS_OF_SECRET.scan(ctx, asks)?;
    let left = [offers.len(), asks.len()].contains(&(PAGE as usize));
    for (owner, secret, account) in offers {
        OFFERS_TO_ACCOUNT.remove(ctx, &(account, owner, secret.clone()));
        OFFERS_OF_SECRET.remove(ctx, &(owner, secret, account));
    }
    for of_secret in asks {
        match ask_row(ctx, of_secret.2)? {
            Some(row) => forget(ctx, of_secret.2, &row)?,
            None => ASKS_OF_SECRET.remove(ctx, &of_secret),
        }
    }
    Ok(left)
}

/// How far a secret's open asks have heard what became of its value.
pub(crate) enum Told {
    Through(u64),
    All,
}

fn moved(state: &AskState, held: bool, lost: bool) -> Option<AskState> {
    match (state, held) {
        (AskState::Answered { .. } | AskState::Declined | AskState::Failed { .. }, _) => None,
        (_, false) => Some(AskState::WaitingValue),
        (AskState::WaitingValue, true) => Some(AskState::WaitingOwner),
        (AskState::Admitted, true) if lost => Some(AskState::WaitingOwner),
        (state, true) => Some(state.clone()),
    }
}

pub(crate) fn told_page(
    ctx: &ExecCtx,
    name: &Name,
    lost: bool,
    through: Option<u64>,
) -> Result<Told, Error> {
    let held = HELD.get(ctx, name)?.is_some();
    let open = match OPEN_NOTED.whole(ctx)? {
        true => OPEN_ASKS,
        false => ASKS_OF_SECRET,
    };
    let mut asks = open.prefix_of(name).limit(PAGE);
    if let Some(told) = through {
        asks = asks.after(open.key(&(name.0, name.1.clone(), told)));
    }
    let asks = open.scan(ctx, asks)?;
    let told = match asks.last() {
        Some((_, _, last)) if asks.len() as u64 == PAGE => Told::Through(*last),
        _ => Told::All,
    };
    for (_, _, id) in asks {
        let Some(before) = ask_row(ctx, id)? else {
            continue;
        };
        let Some(state) = moved(&before.state, held, lost) else {
            continue;
        };
        let row = AskRow {
            state,
            ..before.clone()
        };
        put_ask(ctx, id, &row)?;
        chosen::ask(ctx, id, Some(&before), &row)?;
    }
    Ok(told)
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

pub(crate) fn open_asks(
    ctx: &QueryCtx,
    owner: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<AskEntry>, Error> {
    if OPEN_NOTED.whole(ctx)? {
        return OPEN_ASKS
            .range_of(ctx, &owner, page)?
            .try_map(|(_, _, id)| entry(ctx, id));
    }
    let mut found = asks(ctx, owner, page)?;
    found.items.retain(|entry| is_open(&entry.ask.state));
    Ok(found)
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
