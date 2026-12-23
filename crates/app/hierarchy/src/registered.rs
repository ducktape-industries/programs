//! What each program says of its own resources: it registers each one it makes, naming the accounts
//! a resource is for alone, carries each one it moves and ends each one it removes. Ungrouped is what
//! is registered for everyone and filed nowhere; an ended resource leaves the hierarchy.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, unauthorized, wrong_state};

use crate::address::{self, Address};
use crate::keep::{begins_again, kept};
use crate::levels;
use crate::rules::{
    file_as_it_is_made, file_where_it_may, filed_under, holder, move_entries, take_out,
};
use crate::state::{
    ENDED_KEPT, ENTRIES, LAST_REGISTERED, PERSONAL, REGISTERED, REGISTERS, UNGROUPED, beneath,
};
use crate::{Child, Filing, PageRequest, PageResponse, Parent, Registered, Registration, Spot};

fn of_its_program(ctx: &ExecCtx, address: &str) -> Result<Address, Error> {
    let read = address::read(address)?;
    if !ctx.sent_by_program(&read.program)? {
        return Err(unauthorized(format!(
            "only {} registers, moves or ends {address}: a resource is its own program's to name",
            read.program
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
    REGISTERED.remove(ctx, key);
    UNGROUPED.remove(ctx, key);
    for member in was.members {
        PERSONAL.remove(ctx, &personal_row(member, was.number, address));
    }
    Ok(())
}

pub(crate) fn register(ctx: &ExecCtx, resources: &[Registration]) -> Result<(), Error> {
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
        let unfiled = UNGROUPED.has(ctx, &key);
        if let (true, Some(parent)) = (unfiled, &registration.under) {
            let filing = Filing {
                address: address.clone(),
                parent: parent.clone(),
                spot: Spot::Last,
            };
            file_where_it_may(ctx, &filing)?;
        }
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
    let for_everyone = members.is_empty();
    match for_everyone {
        true if filed_under(ctx, address)?.is_none() => UNGROUPED.insert(ctx, key),
        true => {}
        false => take_out(ctx, address)?,
    }
    REGISTERED.put(ctx, key, &Registered { members, number });
    Ok(())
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

fn end_one(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let key = address::read(address)?.key();
    let kept_for = kept(ctx, &Child::Entry(address.to_owned()))?;
    if let Some(owner) = kept_for {
        ENDED_KEPT.put(ctx, &key, &owner);
    }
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
        end_one(ctx, address)?;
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
            return Err(invalid(format!(
                "{from} moves within its own program, so it does not become {to}"
            )));
        }
        if from == to {
            continue;
        }
        end_at(ctx, &now, to)?;
        move_entries(ctx, &was.program, &was.rest, &now.rest)?;
        move_registrations(ctx, &was.program, &was.rest, &now.rest)?;
    }
    Ok(())
}

pub(crate) fn registers_all(ctx: &ExecCtx) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    REGISTERS.insert(ctx, &program);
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
    Ok(match (registration_over(ctx, &at)?, registers_all) {
        (Some(row), _) if !row.members.is_empty() => Some(invalid(format!(
            "{address} is for its members alone, so it is not placed in the shared hierarchy"
        ))),
        (Some(_), _) | (None, false) => None,
        (None, true) => Some(invalid(format!(
            "{address} is no resource {} has: a removed or never made resource is not filed",
            at.program
        ))),
    })
}

pub(crate) fn sweep(ctx: &ExecCtx, program: &str, page: &PageRequest) -> Result<(), Error> {
    let program = program.to_owned();
    if !REGISTERS.has(ctx, &program) {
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
            (true, _) => end_one(ctx, &entry.address)?,
            (false, true) => take_out(ctx, &entry.address)?,
            (false, false) => {}
        }
    }
    ctx.set_return_data(abi::encode(&walked.next));
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    for ((_, rest), row) in REGISTERED.scan(ctx, REGISTERED.prefix_of(&from.to_owned()))? {
        let (Some(was), Some(now)) = (address::spelled(from, &rest), address::spelled(to, &rest))
        else {
            continue;
        };
        let before = (from.to_owned(), rest.clone());
        let after = (to.to_owned(), rest);
        REGISTERED.remove(ctx, &before);
        REGISTERED.put(ctx, &after, &row);
        if UNGROUPED.has(ctx, &before) {
            UNGROUPED.remove(ctx, &before);
            UNGROUPED.insert(ctx, &after);
        }
        for member in &row.members {
            PERSONAL.remove(ctx, &personal_row(*member, row.number, &was));
            PERSONAL.insert(ctx, &personal_row(*member, row.number, &now));
        }
    }
    for ((_, rest), owner) in ENDED_KEPT.scan(ctx, ENDED_KEPT.prefix_of(&from.to_owned()))? {
        ENDED_KEPT.remove(ctx, &(from.to_owned(), rest.clone()));
        ENDED_KEPT.put(ctx, &(to.to_owned(), rest), &owner);
    }
    if REGISTERS.has(ctx, &from.to_owned()) {
        REGISTERS.remove(ctx, &from.to_owned());
        REGISTERS.insert(ctx, &to.to_owned());
    }
    Ok(())
}

pub(crate) fn ungrouped(
    ctx: &QueryCtx,
    program: &str,
    page: &PageRequest,
) -> Result<PageResponse<String>, Error> {
    UNGROUPED
        .range_of(ctx, &program.to_owned(), page)?
        .try_map(|(program, rest)| {
            address::spelled(&program, &rest)
                .ok_or_else(|| invalid(format!("{program} spells no address for {rest}")))
        })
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
