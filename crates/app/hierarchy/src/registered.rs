//! What each program says of its own resources: it registers each one it makes, naming the accounts
//! a resource is for alone, carries each one it moves and ends each one it removes. Ungrouped is what
//! is registered for everyone and filed nowhere; an ended resource leaves the hierarchy, and one that is
//! over is put away in it (`over.rs`).
use std::collections::BTreeMap;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};

use crate::address::{self, Address};
use crate::brought_back::{carry_places, note_as_it_ends};
use crate::keep::{Reader, begins_again, kept};
use crate::levels;
use crate::listed::in_ungrouped;
use crate::names::{NAMES, shown};
use crate::over;
use crate::rules::{
    file_as_it_is_made, file_where_it_may, filed_under, holder, move_entries, take_out,
};
use crate::state::{
    ENDED_KEPT, ENTRIES, LAST_REGISTERED, OVER, PERSONAL, REGISTERED, REGISTERS, UNGROUPED, beneath,
};
use crate::{Child, Filing, PageRequest, PageResponse, Parent, Registered, Registration, Spot};

pub(crate) fn of_its_program(ctx: &ExecCtx, address: &str) -> Result<Address, Error> {
    let read = address::read(address)?;
    let program = NAMES.now(ctx, &read.program)?;
    if !ctx.sent_by_program(&program)? {
        let address = shown(ctx, address.to_owned())?;
        return Err(unauthorized(format!(
            "only {program} registers, moves or ends {address}: a resource is its own program's to name"
        )));
    }
    Ok(read)
}

fn personal_row(member: AccountNumber, number: u64, address: &str) -> (AccountNumber, u64, String) {
    (member, u64::MAX - number, address.to_owned())
}

fn forget(ctx: &ExecCtx, key: &(String, String), address: &str) -> Result<(), Error> {
    let Some(was) = REGISTERED.get(ctx, key)? else {
        return Ok(());
    };
    over::let_go(ctx, key)?;
    REGISTERED.remove(ctx, key);
    settle_ungrouped(ctx, key)?;
    for member in was.members {
        PERSONAL.remove(ctx, &personal_row(member, was.number, address));
    }
    Ok(())
}

/// Ungrouped lists what is registered for everyone, is filed nowhere and shows something: itself, or
/// what still goes on under it once it is over.
pub(crate) fn settle_ungrouped(ctx: &ExecCtx, key: &(String, String)) -> Result<(), Error> {
    let is_everyones = (REGISTERED.get(ctx, key)?).is_some_and(|row| row.members.is_empty());
    let address = address::spelled(&key.0, &key.1).filter(|_| is_everyones);
    let is_listed = match address {
        Some(address) => filed_under(ctx, &address)?.is_none() && levels::shows(ctx, key)?,
        None => false,
    };
    match (UNGROUPED.has(ctx, key), is_listed) {
        (false, true) => UNGROUPED.insert(ctx, key),
        (true, false) => UNGROUPED.remove(ctx, key),
        (true, true) | (false, false) => {}
    }
    Ok(())
}

pub(crate) fn register(ctx: &ExecCtx, resources: &[Registration]) -> Result<(), Error> {
    let mut told = BTreeMap::<String, Vec<(String, String)>>::new();
    for registration in resources {
        let address = &registration.address;
        let key = of_its_program(ctx, address)?.key();
        begins_again(ctx, &key, address)?;
        let mut members = registration.members.clone();
        members.sort_unstable();
        members.dedup();
        let kept = REGISTERED.get(ctx, &key)?;
        let stands = kept.is_some_and(|kept| kept.members == members);
        if !stands {
            write_registration(ctx, &key, address, members)?;
        }
        let is_everyones = registration.members.is_empty();
        let may_be_filed = is_everyones && filed_under(ctx, address)?.is_none();
        if let (true, Some(parent)) = (may_be_filed, &registration.under) {
            let filing = Filing {
                address: address.clone(),
                parent: parent.clone(),
                spot: Spot::Last,
            };
            file_where_it_may(ctx, &filing)?;
        }
        told.entry(key.0.clone()).or_default().push(key);
    }
    for (program, things) in told {
        over::ask(ctx, &program, things)?;
    }
    Ok(())
}

fn write_registration(
    ctx: &ExecCtx,
    key: &(String, String),
    address: &str,
    members: Vec<AccountNumber>,
) -> Result<(), Error> {
    forget(ctx, key, address)?;
    let number = LAST_REGISTERED.get(ctx)?.unwrap_or(0) + 1;
    LAST_REGISTERED.put(ctx, &number);
    for member in &members {
        PERSONAL.insert(ctx, &personal_row(*member, number, address));
    }
    if !members.is_empty() {
        take_out(ctx, address)?;
    }
    REGISTERED.put(ctx, key, &Registered { members, number });
    settle_ungrouped(ctx, key)
}

pub(crate) fn register_again(
    ctx: &ExecCtx,
    key: &(String, String),
    address: &str,
) -> Result<(), Error> {
    write_registration(ctx, key, address, Vec::new())?;
    over::ask(ctx, &key.0, vec![key.clone()])
}

pub(crate) fn register_made(
    ctx: &ExecCtx,
    address: String,
    by: AccountNumber,
    parent: Parent,
) -> Result<(), Error> {
    let made = Registration {
        address: address.clone(),
        members: Vec::new(),
        under: None,
    };
    let filing = Filing {
        address,
        parent,
        spot: Spot::Last,
    };
    file_as_it_is_made(ctx, by, &filing, || register(ctx, &[made]))
}

fn release_what_it_holds(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let held = holder(&Parent::Entry(address.to_owned()))?;
    for (_, _, child) in levels::held(ctx, &held)? {
        if let Child::Entry(child) = child {
            take_out(ctx, &child)?;
        }
    }
    Ok(())
}

fn end_one(ctx: &ExecCtx, address: &str, end: &str) -> Result<(), Error> {
    let key = address::read(address)?.key();
    let kept_for = kept(ctx, &Child::Entry(address.to_owned()))?;
    if let Some(owner) = kept_for {
        ENDED_KEPT.put(ctx, &key, &owner);
    }
    note_as_it_ends(ctx, &key, address, end)?;
    forget(ctx, &key, address)?;
    take_out(ctx, address)?;
    release_what_it_holds(ctx, address)
}

fn end_at(ctx: &ExecCtx, at: &Address, ended: &str) -> Result<(), Error> {
    let below = (at.program.clone(), format!("{}/", at.rest));
    let registered_below = REGISTERED.scan(ctx, beneath(REGISTERED.key(&below)))?;
    let filed_below = ENTRIES.scan(ctx, beneath(ENTRIES.key(&below)))?;
    let mut gone = vec![ended.to_owned()];
    gone.extend(
        (registered_below.into_iter())
            .filter_map(|((program, rest), _)| address::spelled(&program, &rest)),
    );
    gone.extend(filed_below.into_iter().map(|(_, entry)| entry.address));
    gone.sort();
    gone.dedup();
    for address in &gone {
        end_one(ctx, address, &at.rest)?;
    }
    Ok(())
}

pub(crate) fn end(ctx: &ExecCtx, addresses: &[String]) -> Result<(), Error> {
    for ended in addresses {
        let at = of_its_program(ctx, ended)?;
        end_at(ctx, &at, ended)?;
    }
    Ok(())
}

pub(crate) fn moved_rest(rest: &str, from: &str, to: &str) -> Option<String> {
    if rest == from {
        return Some(to.to_owned());
    }
    let below = rest.strip_prefix(from)?.strip_prefix('/')?;
    Some(format!("{to}/{below}"))
}

fn move_registrations(ctx: &ExecCtx, program: &str, from: &str, to: &str) -> Result<(), Error> {
    let at = (program.to_owned(), from.to_owned());
    let below = (program.to_owned(), format!("{from}/"));
    let mut rows: Vec<_> = (REGISTERED.get(ctx, &at)?.into_iter())
        .map(|row| (at.clone(), row))
        .collect();
    rows.extend(REGISTERED.scan(ctx, beneath(REGISTERED.key(&below)))?);
    for (before, row) in rows {
        let Some(rest) = moved_rest(&before.1, from, to) else {
            continue;
        };
        let (Some(was), Some(now)) = (
            address::spelled(program, &before.1),
            address::spelled(program, &rest),
        ) else {
            continue;
        };
        let after = (program.to_owned(), rest);
        REGISTERED.remove(ctx, &before);
        REGISTERED.put(ctx, &after, &row);
        begins_again(ctx, &after, &now)?;
        if UNGROUPED.has(ctx, &before) {
            UNGROUPED.remove(ctx, &before);
            UNGROUPED.insert(ctx, &after);
        }
        for member in &row.members {
            PERSONAL.remove(ctx, &personal_row(*member, row.number, &was));
            PERSONAL.insert(ctx, &personal_row(*member, row.number, &now));
        }
    }
    Ok(())
}

pub(crate) fn moved(ctx: &ExecCtx, moves: &[(String, String)]) -> Result<(), Error> {
    for (from, to) in moves {
        let was = of_its_program(ctx, from)?;
        let now = of_its_program(ctx, to)?;
        if was.program != now.program {
            let (from, to) = (shown(ctx, from.clone())?, shown(ctx, to.clone())?);
            return Err(invalid(format!(
                "{from} moves within its own program, so it does not become {to}"
            )));
        }
        if from == to {
            continue;
        }
        end_at(ctx, &now, to)?;
        over::carry(ctx, &was.program, &was.rest, &now.rest)?;
        move_entries(ctx, &was.program, &was.rest, &now.rest)?;
        move_registrations(ctx, &was.program, &was.rest, &now.rest)?;
        carry_places(ctx, &was.program, &was.rest, &now.rest)?;
    }
    Ok(())
}

pub(crate) fn registers_all(ctx: &ExecCtx) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    REGISTERS.insert(ctx, &NAMES.stored(ctx, &program)?);
    Ok(())
}

fn registration_over(ctx: &QueryCtx, at: &Address) -> Result<Option<Registered>, Error> {
    let mut rest = at.rest.as_str();
    loop {
        let key = (at.program.clone(), rest.to_owned());
        if let Some(row) = REGISTERED.get(ctx, &key)? {
            return Ok(Some(row));
        }
        match rest.rsplit_once('/') {
            Some((above, _)) => rest = above,
            None => return Ok(None),
        }
    }
}

pub(crate) fn unplaceable(ctx: &QueryCtx, address: &str) -> Result<Option<Error>, Error> {
    let at = address::read(address)?;
    let registers_all = REGISTERS.has(ctx, &at.program);
    let (program, address) = (
        NAMES.now(ctx, &at.program)?,
        shown(ctx, address.to_owned())?,
    );
    let is_the_workspaces_own = (*program == *ctx.env().program) & !at.rest.is_empty();
    if is_the_workspaces_own {
        return Ok(Some(invalid(format!(
            "{address} is no resource, so nothing goes under it: a folder is named by its number, {{\"folder\": <n>}}"
        ))));
    }
    Ok(match (registration_over(ctx, &at)?, registers_all) {
        (Some(row), _) if !row.members.is_empty() => Some(invalid(format!(
            "{address} is for its members alone, so it is not placed in the shared hierarchy"
        ))),
        (Some(_), _) | (None, false) => None,
        (None, true) => Some(invalid(format!(
            "{address} is no resource {program} has: a removed or never made resource is not filed"
        ))),
    })
}

pub(crate) fn sweep(ctx: &ExecCtx, program: &str, page: &PageRequest) -> Result<(), Error> {
    let program = program.to_owned();
    if !REGISTERS.has(ctx, &program) {
        let program = NAMES.now(ctx, &program)?;
        return Err(wrong_state(format!(
            "{program} has not said it registers every resource of its own, so nothing tells which of its entries are gone"
        )));
    }
    let walked = ENTRIES.range_of(ctx, &program, page)?;
    for ((program, rest), entry) in &walked.items {
        let at = Address {
            program: program.clone(),
            rest: rest.clone(),
        };
        let gone = registration_over(ctx, &at)?.is_none();
        let in_a_deleted_folder = filed_under(ctx, &entry.address)?.is_none();
        match (gone, in_a_deleted_folder) {
            (true, _) => end_one(ctx, &entry.address, rest)?,
            (false, true) => take_out(ctx, &entry.address)?,
            (false, false) => {}
        }
    }
    ctx.set_return_data(abi::encode(&walked.next));
    Ok(())
}

pub(crate) fn ungrouped(
    ctx: &QueryCtx,
    program: &str,
    page: &PageRequest,
) -> Result<PageResponse<String>, Error> {
    let listed = in_ungrouped(&Reader::of(ctx), program, page)?;
    Ok(listed.filter_map(|child| match child {
        Child::Entry(address) => Some(address),
        Child::Folder(_) => None,
    }))
}

pub(crate) fn are_ungrouped(ctx: &QueryCtx, addresses: &[String]) -> Vec<bool> {
    let is_listed = |at: Address| UNGROUPED.has(ctx, &at.key()) & !OVER.has(ctx, &at.key());
    let is_ungrouped = |address: &String| address::read(address).is_ok_and(is_listed);
    addresses.iter().map(is_ungrouped).collect()
}

pub(crate) fn personal(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<String>, Error> {
    Ok(PERSONAL
        .range_of(ctx, &account, page)?
        .map(|(_, _, address)| address))
}
