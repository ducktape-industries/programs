//! The conversation of an agent that spoke last in a thread, by the thread's place: what is answered
//! there is its to hear, for it alone knows what it asked.
use ::program::{Error, ExecCtx, QueryCtx};
use identity_contract::AccountNumber;
use store::Map;

use crate::state::THREADS;
use crate::{Place, ThreadRow};

pub(crate) const SPOKE_LAST: Map<(AccountNumber, String), u64> = Map::new("spoke-last/");

pub(crate) fn kept(
    ctx: &ExecCtx,
    agent: AccountNumber,
    writer: u64,
    row: &conversations_contract::MsgRow,
) -> Result<(), Error> {
    let root = crate::hearing::root(row);
    let thread = Place::at(&crate::rooms::room(row), Some(root))?.key();
    SPOKE_LAST.put(ctx, &(agent, thread), &writer);
    Ok(())
}

pub(crate) fn open(
    ctx: &QueryCtx,
    agent: AccountNumber,
    threads: &[String],
) -> Result<Option<(ThreadRow, String)>, Error> {
    for at in threads {
        let Some(id) = SPOKE_LAST.get(ctx, &(agent, at.clone()))? else {
            continue;
        };
        let spoke = THREADS.get(ctx, &id)?.filter(|row| !row.closed);
        let speaks_now = match spoke {
            Some(row) => Some(row),
            None => crate::conversations::heir(ctx, id)?,
        };
        if let Some(row) = speaks_now {
            return Ok(Some((row, at.clone())));
        }
    }
    Ok(None)
}
