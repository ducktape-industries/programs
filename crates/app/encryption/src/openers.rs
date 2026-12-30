//! Who opens a thing, which its own program says and nobody else.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized};

use crate::owing::look;
use crate::state::{NAMES, OPENERS, OPENS, OWED, THINGS, Thing, ThingRow};
use crate::{PROGRAM, Resource};

const WITHIN: char = '/';

pub(crate) fn thing(ctx: &QueryCtx, named: &Resource) -> Result<Thing, Error> {
    let program = NAMES.stored(ctx, &named.program)?;
    Ok((program, named.kind.clone(), named.id.clone()))
}

pub(crate) fn resource(ctx: &QueryCtx, thing: &Thing) -> Result<Resource, Error> {
    let (program, kind, id) = thing;
    Ok(Resource::new(&NAMES.now(ctx, program)?, kind, id))
}

fn own(ctx: &ExecCtx, kind: String, id: String) -> Result<Thing, Error> {
    let program = ctx.env().sending_program().map_err(|_| {
        unauthorized("a program says who opens a thing of its own: change that where the thing is")
    })?;
    if kind.is_empty() | id.is_empty() | id.contains(WITHIN) {
        return Err(invalid(format!(
            "a thing has a kind and an id with no {WITHIN} in it, and this one is {kind:?} {id:?}: \
             name the thing itself, and what is in it as you encrypt that"
        )));
    }
    Ok((NAMES.stored(ctx, &program)?, kind, id))
}

pub(crate) fn of(ctx: &QueryCtx, thing: &Thing) -> Result<Vec<AccountNumber>, Error> {
    let rows = OPENERS.scan(ctx, OPENERS.prefix_of(thing))?;
    Ok(rows.into_iter().map(|(_, account)| account).collect())
}

fn let_in(ctx: &ExecCtx, thing: &Thing, account: AccountNumber) {
    OPENERS.insert(ctx, &(thing.clone(), account));
    OPENS.insert(ctx, &(account, thing.clone()));
}

fn put_out(ctx: &ExecCtx, thing: &Thing, account: AccountNumber) {
    OPENERS.remove(ctx, &(thing.clone(), account));
    OPENS.remove(ctx, &(account, thing.clone()));
    OWED.remove(ctx, &(account, thing.clone()));
}

pub(crate) fn create(
    ctx: &ExecCtx,
    kind: String,
    id: String,
    openers: Vec<AccountNumber>,
) -> Result<(), Error> {
    let thing = own(ctx, kind, id)?;
    let newest = THINGS.get(ctx, &thing)?.and_then(|row| row.newest);
    let anew = ThingRow {
        newest,
        over: newest,
    };
    THINGS.put(ctx, &thing, &anew);
    for before in of(ctx, &thing)? {
        put_out(ctx, &thing, before);
    }
    for account in openers {
        let_in(ctx, &thing, account);
    }
    look(ctx, &thing)
}

pub(crate) fn change(
    ctx: &ExecCtx,
    kind: String,
    id: String,
    joined: Vec<AccountNumber>,
    left: Vec<AccountNumber>,
) -> Result<(), Error> {
    let thing = own(ctx, kind, id)?;
    if !THINGS.has(ctx, &thing) {
        return Err(not_found(format!(
            "no key is made for {} {}: Create it with those who open it",
            thing.1, thing.2
        )));
    }
    let leaves: BTreeSet<AccountNumber> = left.into_iter().collect();
    if let Some(both) = joined.iter().find(|account| leaves.contains(account)) {
        return Err(invalid(format!(
            "account {both} is among those who joined and those who left: name it once"
        )));
    }
    for account in leaves {
        put_out(ctx, &thing, account);
    }
    for account in joined {
        let_in(ctx, &thing, account);
    }
    look(ctx, &thing)
}

pub(crate) fn is_an_opener(
    ctx: &QueryCtx,
    thing: &Thing,
    account: AccountNumber,
) -> Result<(), Error> {
    if OPENERS.has(ctx, &(thing.clone(), account)) {
        return Ok(());
    }
    let named = resource(ctx, thing)?;
    Err(unauthorized(format!(
        "account {account} is not one of those who open {} {}, as {} says: {PROGRAM} changes it once \
         that program lets the account in",
        named.kind, named.id, named.program
    )))
}
