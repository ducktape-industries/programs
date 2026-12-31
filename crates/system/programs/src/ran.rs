//! When each code last came to run under a name, for whoever is asked to put one back or to take a new one:
//! a code with no moment here never ran, as far as this program was told. The landings kept before the table
//! was are read into it a page a run. Beside it, the change that brought the code each name runs now, for
//! whoever asks what stands under the name.
use ::program::{BlobId, Error, ExecCtx, ProgramId, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, PageRequest};

use crate::rules::{BEFORE, LANDED, landed_names, newest_first};
use crate::{Brought, Change, Landed, laid};

const PAGE: u64 = 20;

/// Since when a code ran under a name the last time. The later one here says more, and stands.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub(crate) enum Since {
    /// It ran before any landing of its own was kept, so nobody knows the day.
    BeforeAnyKept = 0,
    TheFounding = 1,
    /// The time of the block that took it in.
    At(u64) = 2,
}

/// By the name and the code.
pub(crate) const RAN: Map<(ProgramId, Vec<u8>), Since> = Map::new("ran/");
/// Where the landings from before go on being read in; none once all are.
pub(crate) const RAN_FROM: Item<Option<Vec<u8>>> = Item::new("ran-from");
/// None for what was there from the start, and for a code whose landing was before the table: [`brought`]
/// finds the latter where the name keeps the code it ran before.
pub(crate) const BROUGHT: Map<ProgramId, Brought> = Map::new("brought/");

fn place(program: &ProgramId, code: BlobId) -> (ProgramId, Vec<u8>) {
    (program.clone(), abi::encode(&code))
}

pub(crate) fn from_the_start(ctx: &ExecCtx, name: &ProgramId, code: BlobId) {
    RAN.put(ctx, &place(name, code), &Since::TheFounding);
}

pub(crate) fn founded(ctx: &ExecCtx) {
    RAN_FROM.put(ctx, &None);
}

pub(crate) fn lands(ctx: &ExecCtx, landed: &Landed) -> Result<(), Error> {
    let came = landed
        .change
        .code()
        .map(|code| (code, Since::At(landed.time)));
    let was = landed.before.map(|code| (code, Since::BeforeAnyKept));
    for (code, since) in came.into_iter().chain(was) {
        let place = place(&landed.program, code);
        let known = RAN.get(ctx, &place)?;
        RAN.put(ctx, &place, &known.map_or(since, |known| known.max(since)));
    }
    Ok(())
}

/// Keeps who brought the code of the name that `landed` changed, in the order the changes land.
pub(crate) fn brings(ctx: &ExecCtx, landed: &Landed) -> Result<(), Error> {
    let name = &landed.program;
    let is_another = landed
        .change
        .code()
        .is_some_and(|code| landed.before != Some(code));
    match &landed.change {
        Change::Rename { to, .. } => {
            if let Some(brought) = brought(ctx, name)? {
                BROUGHT.put(ctx, to, &brought);
            }
            BROUGHT.remove(ctx, name);
        }
        Change::Remove(_) | Change::RemoveView(_) => BROUGHT.remove(ctx, name),
        _ if is_another => BROUGHT.put(ctx, name, &brought_by(landed)),
        _ => {}
    }
    Ok(())
}

fn brought_by(landed: &Landed) -> Brought {
    Brought {
        height: landed.height,
        time: landed.time,
        by: landed.by,
    }
}

/// The change that brought the code `name` runs, where one was kept.
pub(crate) fn brought(ctx: &QueryCtx, name: &ProgramId) -> Result<Option<Brought>, Error> {
    if let Some(brought) = BROUGHT.get(ctx, name)? {
        return Ok(Some(brought));
    }
    let Some(before) = BEFORE.get(ctx, name)? else {
        return Ok(None);
    };
    let landed = LANDED.get(ctx, &(newest_first(before.height), name.clone()))?;
    Ok(landed.as_ref().map(brought_by))
}

/// Reads in one more page of the landings from before, and answers whether there are more.
pub(crate) fn one_more_page(ctx: &ExecCtx) -> Result<bool, Error> {
    let after = match RAN_FROM.get(ctx)? {
        Some(None) => return Ok(false),
        Some(after) => after,
        None => None,
    };
    let page = PageRequest {
        after,
        limit: Some(PAGE),
    };
    let page = LANDED.range(ctx, &page)?;
    for (_, landed) in &page.items {
        lands(ctx, landed)?;
    }
    let goes_on = page.next.is_some();
    RAN_FROM.put(ctx, &page.next);
    Ok(goes_on)
}

/// Since when `code` ran the last time under `program`, by whichever name that had then.
pub(crate) fn ran(
    ctx: &QueryCtx,
    program: &ProgramId,
    code: BlobId,
) -> Result<Option<Since>, Error> {
    let mut last = RAN.get(ctx, &place(program, code))?;
    for name in landed_names(ctx, program)? {
        last = last.max(RAN.get(ctx, &place(&name, code))?);
    }
    Ok(last)
}

/// The upkeep a run does (`Op::Fold`), a step at a time: the interfaces first, then the landings.
pub(crate) fn upkeep(ctx: &ExecCtx) -> Result<(), Error> {
    let goes_on = laid::one_more_interface(ctx)? || one_more_page(ctx)?;
    if goes_on {
        laid::asks_for_the_next(ctx);
    }
    Ok(())
}
