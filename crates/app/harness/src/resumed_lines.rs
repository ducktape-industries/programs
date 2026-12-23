//! The lines harness once wrote in the place a conversation is bound to each time it picked a cut
//! turn up again (`harness-resume-<conversation>-<block>`): no one acts on them, so harness deletes
//! its own, found through conversations' text search, a page a block (`WithdrawResumeNotices`).
use ::program::{Ctx, Error, ExecCtx, Reply, invalid, unexpected_reply};
use scheduler_contract::Schedule as _;
use store::Item;

const SAID: &str = "turn resumed after block";
const LINE_ID: &str = "harness-resume-";

pub(crate) const WITHDRAWN: Item<Vec<u8>> = Item::new("resume-lines-after");
pub(crate) const WITHDRAW_DONE: Item<bool> = Item::new("resume-lines-done");

pub(crate) async fn withdraw(ctx: &Ctx, limit: u64) -> Result<(), Error> {
    if withdraw_page(ctx, limit)? {
        let env = ctx.env();
        let again = crate::Op::WithdrawResumeNotices { limit };
        ctx.schedule(env.height + 1, &env.program, &again).await?;
    }
    Ok(())
}

pub(crate) fn withdraw_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid(
            "withdrawing the resumed lines needs a nonzero page limit",
        ));
    }
    if WITHDRAW_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let asked = conversations_contract::Query::TextSearch {
        text: SAID.into(),
        viewer: Vec::new(),
        resource: None,
        page: conversations_contract::PageRequest::resume(WITHDRAWN.get(ctx)?, limit),
    };
    let reply: conversations_contract::Reply =
        ctx.query(conversations_contract::PROGRAM, &asked)?;
    let page = match reply {
        conversations_contract::Reply::TextHits(page) => page,
        other => {
            return Err(unexpected_reply(
                conversations_contract::PROGRAM,
                "TextSearch",
                &other,
            ));
        }
    };
    let own = crate::resume::own_account(ctx)?;
    for row in page.items {
        let ours = row.author == own && row.message_id.starts_with(LINE_ID);
        if row.deleted || !ours {
            continue;
        }
        let Ok(at) = crate::rooms::address(&row) else {
            continue;
        };
        let delete = conversations_contract::Op::Delete {
            resource: at.resource,
            seq: row.seq,
        };
        ctx.emit(conversations_contract::PROGRAM, &delete, Reply::None);
    }
    match page.next {
        Some(next) => {
            WITHDRAWN.put(ctx, &next);
            Ok(true)
        }
        None => {
            WITHDRAW_DONE.put(ctx, &true);
            Ok(false)
        }
    }
}
