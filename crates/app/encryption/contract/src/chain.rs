//! What a program that keeps something encrypted says and asks on chain, each in the op of its own that it
//! belongs to, so that who opens a thing there and whom its key is made for never come apart.
use std::collections::BTreeSet;

use program::{Error, ExecCtx, Program, ProgramId, QueryCtx, invalid, unexpected_reply};

use crate::{
    AccountNumber, KEY_BEHIND, Key, NO_KEY, Named, Noted, Op, PageRequest, Query, ROLE, Reply,
    Resource, Sealed,
};

const OPENERS_AT_ONCE: u64 = 100;

/// The half of the trait that a program's chain code has. Both come written: `impl Encryption for Email
/// {}` is all, and then `Email.create_key(ctx, &mailbox, readers)?` in the op that makes a mailbox.
pub trait Encryption: Program {
    fn create_key(
        &self,
        ctx: &ExecCtx,
        thing: &Resource,
        openers: Vec<AccountNumber>,
    ) -> Result<(), Error> {
        let (kind, id) = own(ctx, thing)?;
        send(ctx, &Op::Create { kind, id, openers })
    }

    fn change_openers(
        &self,
        ctx: &ExecCtx,
        thing: &Resource,
        joined: Vec<AccountNumber>,
        left: Vec<AccountNumber>,
    ) -> Result<(), Error> {
        let (kind, id) = own(ctx, thing)?;
        let change = Op::Openers {
            kind,
            id,
            joined,
            left,
        };
        send(ctx, &change)
    }
}

fn own(ctx: &ExecCtx, thing: &Resource) -> Result<(String, String), Error> {
    match thing.program == ctx.env().program {
        true => Ok((thing.kind.clone(), thing.id.clone())),
        false => Err(invalid(format!(
            "{} {} is of {}: a program has keys made for things of its own, so send this from there",
            thing.kind, thing.id, thing.program
        ))),
    }
}

fn send(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    let encryption = ctx.env().role(ROLE)?.clone();
    ctx.emit(encryption, op, program::Reply::None);
    Ok(())
}

fn ask<T>(
    ctx: &QueryCtx,
    asked: &Query,
    read: impl FnOnce(&ProgramId, Reply) -> Result<T, Error>,
) -> Result<T, Error> {
    let encryption = ctx.env().role(ROLE)?.clone();
    let reply = ctx.query::<Query, Reply>(&encryption, asked)?;
    read(&encryption, reply)
}

pub fn key(ctx: &QueryCtx, named: &Resource) -> Result<Option<Key>, Error> {
    let Named { thing, .. } = Named::of(named);
    ask(
        ctx,
        &Query::Key { thing },
        |encryption, reply| match reply {
            Reply::Key(key) => Ok(key),
            other => Err(unexpected_reply(encryption, "Key", &other)),
        },
    )
}

pub fn check(ctx: &QueryCtx, named: &Resource, sealed: &Sealed) -> Result<(), Error> {
    let Resource { kind, id, .. } = &Named::of(named).thing;
    let Some(key) = key(ctx, named)?.filter(|key| key.version > 0) else {
        return Err(Error::new(
            NO_KEY,
            format!(
                "nobody has made a key for {kind} {id} yet: a device of somebody who opens it does as it \
                 runs an app, so send this again then"
            ),
        ));
    };
    let Key {
        version,
        is_current,
        ..
    } = key;
    if is_current & (sealed.version == version) {
        return Ok(());
    }
    let why = match is_current {
        true => format!("version {version} is current: encrypt it again"),
        false => format!(
            "version {version} is not current either: a device of somebody who opens it makes the next, so \
             encrypt this again then"
        ),
    };
    Err(Error::new(
        KEY_BEHIND,
        format!(
            "this is under version {} of the key of {kind} {id}, and {why}",
            sealed.version
        ),
    ))
}

pub fn noted(
    ctx: &QueryCtx,
    named: &Resource,
    words: Sealed,
) -> Result<notifier_trait::Sealed, Error> {
    let Named { thing, item } = Named::of(named);
    let noted = Noted {
        by: ctx.env().role(ROLE)?.clone(),
        kind: thing.kind,
        id: thing.id,
        item,
        sealed: words,
    };
    Ok(notifier_trait::Sealed {
        form: Noted::FORM.to_owned(),
        message: abi::encode(&noted),
    })
}

pub fn bring_over<P: Encryption>(
    of: &P,
    ctx: &ExecCtx,
    thing: &Resource,
    openers: Vec<AccountNumber>,
) -> Result<(), Error> {
    let Some(known) = known(ctx, thing)? else {
        return of.create_key(ctx, thing, openers);
    };
    let open: BTreeSet<AccountNumber> = openers.into_iter().collect();
    let joined: Vec<AccountNumber> = open.difference(&known).copied().collect();
    let left: Vec<AccountNumber> = known.difference(&open).copied().collect();
    match joined.is_empty() & left.is_empty() {
        true => Ok(()),
        false => of.change_openers(ctx, thing, joined, left),
    }
}

fn known(ctx: &QueryCtx, thing: &Resource) -> Result<Option<BTreeSet<AccountNumber>>, Error> {
    let mut known = BTreeSet::new();
    let mut after = None;
    loop {
        let asked = Query::Openers {
            thing: thing.clone(),
            page: PageRequest::resume(after, OPENERS_AT_ONCE),
        };
        let page = ask(ctx, &asked, |encryption, reply| match reply {
            Reply::Openers(page) => Ok(page),
            other => Err(unexpected_reply(encryption, "Openers", &other)),
        })?;
        let Some(page) = page else {
            return Ok(None);
        };
        known.extend(page.items.iter().map(|opener| opener.account));
        after = page.next;
        if after.is_none() {
            return Ok(Some(known));
        }
    }
}
