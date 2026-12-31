//! Where a call is held: at a thing of any program, or at a part of one, by its address. Its own program
//! says who may be there and what it is called (the `resource` trait), and is asked each time. One that fails
//! at it lets nobody in and leaves the thing unnamed, and no more: who calls whom and what is on are
//! huddle's own to answer. A room, or a thread in one, has a shorter name too: the [`Place`] that
//! [`Op::StartIn`](crate::Op::StartIn) takes.
use ::program::within::filled_by;
use ::program::{Error, Principal, ProgramId, QueryCtx, invalid};
use identity_role::{Reading, ReadingAccount as _};
use resource_trait::{Access, Address, Label, Posting, Readers, Resource, To, What};

use crate::Place;

/// What the link of a thing's huddle begins with, before the thing's address.
const AT: &str = "at";

fn rooms(ctx: &QueryCtx) -> Option<ProgramId> {
    filled_by::<rooms_trait::Op>(ctx)
}

/// The room or thread by its address, none where no program keeps rooms.
pub(crate) fn address(ctx: &QueryCtx, place: &Place) -> Option<Address> {
    let room = rooms_trait::room(&rooms(ctx)?, &place.channel);
    Some(Address::in_thread(room, place.thread))
}

/// The address as a room or a thread in one, where it is that.
pub(crate) fn place(ctx: &QueryCtx, at: &Address) -> Option<Place> {
    let place = Place {
        channel: at.resource.id.clone(),
        thread: at.thread(),
    };
    (address(ctx, &place).as_ref() == Some(at)).then_some(place)
}

/// A call is held at what a link can name, since its screen opens by the link and huddle hears there who may
/// still be in it. An id that holds a `/` reads in a link as another thing.
pub(crate) fn check(at: &Address) -> Result<(), Error> {
    at.check()?;
    match at.resource.id.contains('/') {
        true => Err(invalid(format!(
            "no call is held at {}: a `/` in its id keeps every link from naming it",
            at.resource.id
        ))),
        false => Ok(()),
    }
}

/// The address under the id its program runs under now, so that a thing has one, whichever link named it.
pub(crate) fn settled(ctx: &QueryCtx, mut at: Address) -> Result<Address, Error> {
    check(&at)?;
    if rooms(ctx).as_ref() != Some(&at.resource.program) {
        at.resource.program = ctx.runs_as(&at.resource.program)?;
    }
    Ok(at)
}

/// What the link of the huddle there goes on with.
pub(crate) fn path(ctx: &QueryCtx, at: &Address) -> Vec<String> {
    if let Some(place) = place(ctx, at) {
        return place.path();
    }
    let address = messaging_trait::link::path(at, None);
    std::iter::once(AT.to_owned()).chain(address).collect()
}

/// Who may read there and who may post, none where there is no such thing.
pub(crate) fn access(ctx: &QueryCtx, of: &Resource) -> Option<Access> {
    resource_trait::access(ctx, of).ok().flatten()
}

fn is_let(ctx: &QueryCtx, of: &Resource, to: To, account: u64) -> bool {
    let who = vec![Principal::Account(account)];
    let admitted = resource_trait::admits(ctx, of, to, who).ok().flatten();
    admitted.is_some_and(|admitted| !admitted.is_empty())
}

pub(crate) fn may_start(ctx: &QueryCtx, at: &Address, account: u64) -> bool {
    is_let(ctx, &at.resource, To::Post, account)
}

/// Whether `account` may be in a call held there: whoever may post. Once nobody may any more, as at a task
/// that is done or an archived room, whoever takes part in the thing and reads it goes on.
pub(crate) fn may_be_in(ctx: &QueryCtx, at: &Address, account: u64) -> bool {
    if may_start(ctx, at, account) {
        return true;
    }
    let closed = access(ctx, &at.resource).filter(|access| access.posting == Posting::Closed);
    let still_reads = closed.is_some_and(|access| access.readers.admit(account));
    still_reads && is_let(ctx, &at.resource, To::TakePart, account)
}

/// A program is told of what it asks for itself, whoever reads it, so what huddle hands on it judges here.
pub(crate) fn shows(ctx: &QueryCtx, access: &Access) -> Result<bool, Error> {
    if access.readers == Readers::Anyone {
        return Ok(true);
    }
    Ok(match ctx.reading()? {
        Reading::Chain => true,
        reading => (reading.account()).is_some_and(|account| access.readers.admit(account)),
    })
}

/// Whether whoever asks may start a call at a thing they read.
pub(crate) fn offers(ctx: &QueryCtx, at: &Address, access: &Access) -> Result<bool, Error> {
    match access.posting {
        Posting::Anyone => Ok(true),
        Posting::Closed => Ok(false),
        Posting::Asked => match ctx.reading()?.account() {
            Some(account) => Ok(may_start(ctx, at, account)),
            None => Ok(false),
        },
    }
}

/// What the thing is called and where it opens, as its program says it to huddle.
pub(crate) fn label(ctx: &QueryCtx, of: &Resource) -> Option<Label> {
    let what = What::Object {
        kind: of.kind.clone(),
        id: of.id.clone(),
        part: Vec::new(),
    };
    let described = resource_trait::describe(ctx, &of.program, what).ok();
    described.flatten().flatten()?.label
}
