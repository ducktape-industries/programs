//! What stands in task for whoever reads it, in the few words beside its name: how many tasks wait on
//! them, as `AwaitedBy` lists them.
use ::program::{Error, QueryCtx};
use identity_contract::{Reading, ReadingAccount as _};
use store::glance::{Glance, GlanceMark};

use crate::state::AWAITED;

pub(crate) fn glance(ctx: &QueryCtx, path: &[String]) -> Result<Option<Glance>, Error> {
    let (Reading::Account(Some(reader)), []) = (ctx.reading()?, path) else {
        return Ok(None);
    };
    let waiting = AWAITED.scan(ctx, AWAITED.prefix_of(&reader))?;
    let waiting = waiting.into_iter().map(|(_, task)| task).collect();
    let words = match crate::kept::those_shown(ctx, waiting)?.len() {
        0 => return Ok(None),
        1 => "1 waits on you".to_owned(),
        waiting => format!("{waiting} wait on you"),
    };
    Ok(Some(Glance {
        words,
        mark: GlanceMark::Due,
        who: Vec::new(),
    }))
}
