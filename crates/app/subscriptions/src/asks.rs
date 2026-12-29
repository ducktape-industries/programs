//! How often each word of `Went` came of a program, so that nobody has to walk what was asked of it to
//! tell how many failed. What happens at an address counts from `asked` there until it is over: a program
//! says `ended` of things nobody asked for, too.
use ::program::abi::open::Open;
use ::program::{Error, ExecCtx, QueryCtx};

use crate::rules::kept;
use crate::state::{NAMES, OPEN, WENT};
use crate::{Announcement, Asks, PageRequest, PageResponse, Went};

pub(crate) fn count(ctx: &ExecCtx, announcer: &str, activity: &Announcement) -> Result<(), Error> {
    let (Some(went), Some(address)) = (Went::of(&activity.kind), activity.addresses.first()) else {
        return Ok(());
    };
    let address = kept(ctx, address)?;
    let opens = went == Went::Asked;
    let is_open = OPEN.has(ctx, &address);
    if is_open == opens {
        return Ok(());
    }
    match went {
        Went::Asked => OPEN.insert(ctx, &address),
        Went::Started => {}
        Went::Ended | Went::Errored | Went::Withdrawn => OPEN.remove(ctx, &address),
    }
    let program = NAMES.stored(ctx, announcer)?;
    let mut tally = WENT.get(ctx, &program)?.unwrap_or_default();
    let times = match went {
        Went::Asked => &mut tally.asked,
        Went::Started => &mut tally.started,
        Went::Ended => &mut tally.ended,
        Went::Errored => &mut tally.errored,
        Went::Withdrawn => &mut tally.withdrawn,
    };
    *times += 1;
    WENT.put(ctx, &program, &tally);
    Ok(())
}

pub(crate) fn asks(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Open<Asks>>, Error> {
    WENT.range(ctx, page)?.try_map(|(program, went)| {
        let program = NAMES.now(ctx, &program)?;
        Ok(Open::of(&Asks { program, went }))
    })
}
