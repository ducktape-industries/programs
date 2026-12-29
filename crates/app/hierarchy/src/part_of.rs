//! What a thing goes under where it is named by a part of it: a message in a room, a block of a page.
//! No level lists a part, so whatever went under one would be met nowhere. It goes under the thing.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::brought_back::goes_back_under;
use crate::names::Kept;
use crate::rules::{position, seat, take_out};
use crate::state::{ENTRIES, REGISTERED};
use crate::{Filing, Parent, Spot, address};

/// A path and each path it is within, the longest first: `general/5`, then `general`.
pub(crate) fn upward(rest: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(rest), |rest| Some(rest.rsplit_once('/')?.0))
}

/// The nearest at or above an address that is registered or filed.
fn nearest_known(ctx: &QueryCtx, named: &str) -> Result<Option<String>, Error> {
    let at = address::read(named)?;
    let is_known = |rest: &&str| {
        let key = (at.program.clone(), (*rest).to_owned());
        REGISTERED.has(ctx, &key) || ENTRIES.has(ctx, &key)
    };
    let known = upward(&at.rest).find(is_known);
    Ok(known.and_then(|rest| address::spelled(&at.program, rest)))
}

/// What the workspace knows nothing of stands as it is named: its program may register it later, and
/// a file is registered by none.
fn the_thing(ctx: &QueryCtx, named: &Parent) -> Result<Parent, Error> {
    let Parent::Entry(address) = named else {
        return Ok(named.clone());
    };
    let known = nearest_known(ctx, address)?.map(Parent::Entry);
    Ok(known.unwrap_or_else(|| named.clone()))
}

pub(crate) fn under_the_thing(ctx: &QueryCtx, filing: &Filing) -> Result<Filing, Error> {
    Ok(Filing {
        parent: the_thing(ctx, &filing.parent)?,
        ..filing.clone()
    })
}

/// Whether nothing would ever list it: the workspace doesn't know it, and its program registers
/// nothing, as a quickchat's does.
pub(crate) fn is_never_listed(ctx: &QueryCtx, named: &Parent) -> Result<bool, Error> {
    let Parent::Entry(address) = named else {
        return Ok(false);
    };
    if nearest_known(ctx, address)?.is_some() {
        return Ok(false);
    }
    let of_its_program = REGISTERED.prefix_of(&address::read(address)?.program);
    Ok(REGISTERED.scan(ctx, of_its_program.limit(1))?.is_empty())
}

/// Puts under the thing what an earlier build filed under a part of it, and under the thing as it is
/// kept what was filed under its program's former id.
pub(crate) fn put_under_the_thing_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = ENTRIES.batch(ctx, after.as_deref(), limit)?;
    let names = Kept::of(ctx);
    for (_, filed) in walked.rows {
        let parent = the_thing(ctx, &names.parent(filed.parent.clone())?)?;
        if parent == filed.parent {
            continue;
        }
        if goes_back_under(ctx, &filed.address, &parent)? {
            let last = || position(ctx, &parent, &Spot::Last);
            seat(ctx, &filed.address, &parent, filed.changed, last)?;
        } else {
            take_out(ctx, &filed.address)?;
        }
    }
    Ok(walked.next)
}
