//! Where promises listens. The first listener at an address subscribes there and the last lets it
//! go; an address is kept under the id its program had when it was first named, so a rename moves
//! none. What is announced is only taken down here, once for the promises agreed to and once for the
//! proposals, at the same cost however many of either it concerns, since it spends what its announcer
//! has.
use ::program::{
    Error, ExecCtx, QueryCtx, Reply as Wanted, invalid, not_found, unauthorized, wrong_state,
};
use subscriptions_contract::{Announcement, Op as Subscriptions, seated, under};

use crate::state::{HEARD_AT, Heard, NAMES, Path, What, Work};
use crate::{Op, PromiseId, Which, counting};

fn program_at(address: &str) -> Result<String, Error> {
    ducklink::program_of(address)
        .ok_or_else(|| invalid(format!("`{address}` is no address of this network")))
}

fn at_program(address: &str, program: &str) -> Path {
    under(address, program).unwrap_or_else(|| address.to_owned())
}

pub(crate) fn kept(ctx: &QueryCtx, address: &str) -> Result<Path, Error> {
    let program = ctx.runs_as(&program_at(address)?)?;
    Ok(at_program(address, &NAMES.stored(ctx, &program)?))
}

pub(crate) fn now(ctx: &QueryCtx, kept: &str) -> Result<String, Error> {
    Ok(at_program(kept, &NAMES.now(ctx, &program_at(kept)?)?))
}

pub(crate) fn runs(ctx: &QueryCtx, address: &str) -> Result<(), Error> {
    let program = program_at(address)?;
    match ctx.code_of(&program)? {
        Some(_) => Ok(()),
        None => Err(not_found(format!(
            "no program runs here as `{program}`, so nothing is announced at `{address}`: one in a namespace is written with its @, like @ducktape-industries/forge"
        ))),
    }
}

fn is_heard_by(ctx: &QueryCtx, which: Which, path: &Path) -> Result<bool, Error> {
    let first = HEARD_AT.prefix_of(&(which, path.clone())).limit(1);
    Ok(!HEARD_AT.scan(ctx, first)?.is_empty())
}

fn is_heard(ctx: &QueryCtx, path: &Path) -> Result<bool, Error> {
    Ok(is_heard_by(ctx, Which::Agreed, path)? || is_heard_by(ctx, Which::Proposed, path)?)
}

fn deliver() -> Vec<u8> {
    let any = Announcement {
        n: 0,
        addresses: Vec::new(),
        kind: String::new(),
        by: None,
        height: 0,
        text: String::new(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    };
    vec![abi::encode(&Op::Announced(any))[0]]
}

pub(crate) fn hear(
    ctx: &ExecCtx,
    which: Which,
    path: &Path,
    promise: PromiseId,
    work: Option<Work>,
) -> Result<(), Error> {
    if !is_heard(ctx, path)? {
        let subscriptions = seated(ctx.env()).ok_or_else(|| {
            wrong_state(
                "no program fills the subscriptions role, so nothing announced would be counted",
            )
        })?;
        let subscribe = Subscriptions::SubscribeToPublic {
            address: now(ctx, path)?,
            deliver: deliver(),
        };
        ctx.emit(subscriptions, &subscribe, Wanted::None);
    }
    HEARD_AT.insert(ctx, &(which, path.clone(), promise, work));
    Ok(())
}

pub(crate) fn leave(
    ctx: &ExecCtx,
    which: Which,
    path: &Path,
    promise: PromiseId,
    work: Option<Work>,
) -> Result<(), Error> {
    let listener = (which, path.clone(), promise, work);
    if !HEARD_AT.has(ctx, &listener) {
        return Ok(());
    }
    HEARD_AT.remove(ctx, &listener);
    if is_heard(ctx, path)? {
        return Ok(());
    }
    if let Some(subscriptions) = seated(ctx.env()) {
        let address = now(ctx, path)?;
        let unsubscribe = Subscriptions::Unsubscribe { address };
        ctx.emit(subscriptions, &unsubscribe, Wanted::None);
    }
    Ok(())
}

pub(crate) fn announced(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
    let from_the_role = match seated(ctx.env()) {
        Some(seat) => ctx.sent_by_program(&seat)?,
        None => false,
    };
    if !from_the_role {
        return Err(unauthorized(
            "only the program filling the subscriptions role says what was announced: Report is how an account says how one stands",
        ));
    }
    let addresses = activity.addresses.iter();
    let addresses: Result<Vec<Path>, Error> = addresses.map(|at| kept(ctx, at)).collect();
    let heard = Heard {
        addresses: addresses?,
        kind: activity.kind,
        text: activity.text,
        closed: activity.closed,
    };
    for which in [Which::Agreed, Which::Proposed] {
        let mut listens = false;
        for (_, path) in heard.places() {
            listens = listens || is_heard_by(ctx, which, &path)?;
        }
        if listens {
            counting::take_down(ctx, which, What::Heard(heard.clone()))?;
        }
    }
    Ok(())
}
