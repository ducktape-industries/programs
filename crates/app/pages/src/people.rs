//! Who is on a page now, told over live tracks and never on chain: the room each page's people say
//! their block in, which only a page everyone reads has, and who keeps their own place to themselves.
use ::program::live;
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, WHOEVER_ASKED, invalid, wrong_state};
use hierarchy_contract::keeping::Keeper;
use identity_contract::AsksAccount as _;
use pages_contract::PageId;
use pages_contract::presence::{Presence, grant};

use crate::rules;
use crate::state::{HIDDEN, KEEPERS, PAGES};

fn room(page: PageId) -> String {
    format!("page/{page}")
}

fn shows_people(ctx: &QueryCtx, page: PageId) -> Result<bool, Error> {
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(false);
    };
    let is_live = !rules::removed(ctx, &row)?;
    Ok(is_live && KEEPERS.of(ctx, page)? == Keeper::Shared)
}

pub(crate) fn prepare(ctx: &ExecCtx, page: PageId) -> Result<(), Error> {
    let shows = shows_people(ctx, page)?;
    if !shows {
        return Err(invalid(format!(
            "page {page} shows nobody who is on it: one that is missing, removed or in a Personal Workspace has no live room"
        )));
    }
    live::grant(ctx, &room(page), None, grant());
    Ok(())
}

pub(crate) fn refresh(ctx: &ExecCtx, page: PageId) -> Result<(), Error> {
    match shows_people(ctx, page)? {
        true => live::grant(ctx, &room(page), None, grant()),
        false => live::revoke(ctx, &room(page), None),
    }
    Ok(())
}

pub(crate) fn show_place(ctx: &ExecCtx, shown: bool) -> Result<(), Error> {
    let account = ctx.sender_account()?;
    if ctx.is_an_agent(account)? {
        let ask_them = ctx.env().ask_to_sign(WHOEVER_ASKED, "this op");
        return Err(wrong_state(format!(
            "account {account} is an agent, and nobody sees an agent on a page: only a person's app shows where they are, and each person says it for themselves. Nothing has changed for anyone. {ask_them}"
        )));
    }
    match shown {
        true => HIDDEN.remove(ctx, &account),
        false => HIDDEN.insert(ctx, &account),
    }
    Ok(())
}

pub(crate) fn presence(
    ctx: &QueryCtx,
    page: PageId,
    account: AccountNumber,
) -> Result<Option<Presence>, Error> {
    let shows = shows_people(ctx, page)?;
    Ok(shows.then(|| Presence {
        room: room(page),
        shown: !HIDDEN.has(ctx, &account),
    }))
}
