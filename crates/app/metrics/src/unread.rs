//! How long ago each source of figures was read last, for any source there is: a member computer that
//! tells what it counts, or a figure made of an answer. What goes silent takes its own figures with it,
//! so only metrics can say this one.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::shelf::{self, Read, Reading, Shelf, Teller, ago, time_of};
use crate::state::{LAST_READ, Slot};
use crate::{UNREAD, told};

/// A source, and when it was read last.
type Source = (String, Slot);

fn computers(ctx: &QueryCtx) -> Result<Vec<Source>, Error> {
    let mut computers = Vec::new();
    for (computer, last) in shelf::computers(ctx)? {
        let node = abi::unhex(&computer).unwrap_or_default();
        if told::tells(ctx, &node)? {
            computers.push((computer, last));
        }
    }
    Ok(computers)
}

pub(crate) fn keep(ctx: &ExecCtx) -> Result<bool, Error> {
    let now = ctx.env().time;
    let sources = computers(ctx)?.into_iter().chain(LAST_READ.all(ctx)?);
    let readings = sources.map(|(thing, last)| Reading {
        figure: UNREAD.to_owned(),
        thing,
        read: Read::Standing(ago(time_of(last), now)),
    });
    shelf::keep(ctx, Shelf::Rounds, Teller::default(), readings.collect())
}
