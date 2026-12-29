//! The asks that earlier versions kept, which nothing makes or answers any more: an upgrade takes
//! each away with the choice or the notice its owner still has of it, a page a run.
use ::program::within::{call_of, filled_by};
use ::program::{Error, ExecCtx};
use approvals_trait::{Op as Approvals, Settled};
use awaits_contract::{Ends as _, WorkEnd};
use store::{Map, Set};

use crate::ends::Work;
use crate::noticed;
use crate::state::Key;
use crate::{AskRow, PageRequest};

pub(crate) const ASKS: Map<(Key, u64), AskRow> = Map::new("a/");
pub(crate) const ASK_KEY: Map<u64, Key> = Map::new("k/");
/// The asks whose owner approvals holds an open choice for.
pub(crate) const CHOSEN: Set<u64> = Set::new("c/");

/// Every table asks were kept in, and why a vault had not taken a value.
pub(crate) const TABLES: &[&str] = &["a/", "k/", "c/", "e/", "n", "open-noted", "open/", "u/"];

pub(crate) fn let_go_page(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let walked = ASK_KEY.range(ctx, page)?;
    for (id, key) in walked.items {
        ASKS.remove(ctx, &(key, id));
        ASK_KEY.remove(ctx, &id);
        let ended = WorkEnd::withdrawn("asks for a secret have ended");
        ctx.end(&Work::Ask(id), ended)?;
        match CHOSEN.has(ctx, &id) {
            true => take_back_choice(ctx, id),
            false => noticed::ask_went(ctx, id)?,
        }
    }
    Ok(walked.next)
}

fn take_back_choice(ctx: &ExecCtx, id: u64) {
    CHOSEN.remove(ctx, &id);
    if let Some(approvals) = filled_by::<Approvals>(ctx) {
        let key = crate::choice_key(id);
        let settled = Settled::TakenBack;
        call_of(ctx, approvals, &Approvals::Settle { key, settled });
    }
}
