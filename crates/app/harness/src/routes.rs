//! A model call goes to the program that answers the thread's provider (`model_program.rs`), naming
//! that provider alone; the program picks an account from its pool and hands a failed call on itself.
//! What is kept of who answered names the provider by its word.
//! A thread keeps the account that last answered it, which its next call is written for, and the
//! answers each account gave.
use ::program::{Error, ExecCtx, QueryCtx, Range};
use abi::role::halo::http;
use harness_provider_trait::Answering;
use model_wire::pace::Pace;
use store::{PageRequest, PageResponse};

use crate::model_program::{
    answering, no_answer_now, of_its_latest_call, still_answering, unknown,
};
use crate::providers::Reach;
use crate::resume::header;
use crate::state::{ANSWERED, MODEL_KEPT, PACES, PICKS, PREFERRED, Pick, ROUTES, THREADS};
use crate::{Answerer, Route, Routed, ThreadRow};

pub(crate) fn route(ctx: &QueryCtx, thread: u64) -> Result<Option<Route>, Error> {
    ROUTES.get(ctx, &thread)
}

pub(crate) fn routes(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Routed>, Error> {
    let scope = THREADS.before_all();
    let after = page.open(&scope)?.map(|cursor| cursor.after);
    let batch = THREADS.batch(ctx, after.as_deref(), page.limit())?;
    let mut items = Vec::new();
    for (thread, _) in batch.rows {
        let route = ROUTES.get(ctx, &thread)?;
        items.extend(route.map(|route| Routed { thread, route }));
    }
    let on = |after: Vec<u8>| store::Cursor {
        pin: 0,
        scope,
        after,
    };
    Ok(PageResponse {
        height: ctx.env().height,
        items,
        next: batch.next.map(|after| abi::encode(&on(after))),
    })
}

pub(crate) fn answerers(
    ctx: &QueryCtx,
    thread: u64,
    page: &PageRequest,
) -> Result<PageResponse<Answerer>, Error> {
    let scope = ANSWERED.key(&thread);
    let whole = ANSWERED.prefix_of(&thread);
    let below = page.open(&scope)?.map(|cursor| cursor.after);
    let end = [below, whole.end].into_iter().flatten().min();
    let limit = page.limit();
    let newest = Range::new(whole.start, end).reverse();
    let mut rows = ANSWERED.scan(ctx, newest.limit(limit.saturating_add(1)))?;
    let more = rows.len() as u64 > limit;
    rows.truncate(limit as usize);
    let height = ctx.env().height;
    let next = rows.last().filter(|_| more).map(|(key, _)| {
        abi::encode(&store::Cursor {
            pin: 0,
            scope: scope.clone(),
            after: ANSWERED.key(key),
        })
    });
    Ok(PageResponse {
        height,
        items: rows.into_iter().map(|(_, answerer)| answerer).collect(),
        next,
    })
}

pub(crate) enum Picked {
    Chosen(Pick),
    /// The request waits until somebody does what the words say.
    Held(Pick, String),
    /// It would be refused until somebody does.
    Refused(String),
    /// Nobody here knows the provider.
    Unserved(String),
}

pub(crate) fn pick(ctx: &ExecCtx, thread: &ThreadRow, reach: &Reach) -> Result<Picked, Error> {
    let preferred = PREFERRED.get(ctx, &thread.id)?;
    let on_this = preferred.filter(|(provider, _)| *provider == reach.word);
    let pick = Pick {
        service: reach.word.clone(),
        account: on_this.map(|(_, account)| account),
        summary: thread.summary,
        label: None,
        organization: None,
    };
    PICKS.put(ctx, &thread.id, &pick);
    let talk = crate::whole_turns::talk(ctx, thread)?;
    Ok(
        match answering(ctx, &reach.provider, None, Some(thread.agent), Some(talk))? {
            Answering::Now(_) | Answering::Later => Picked::Chosen(pick),
            Answering::Held(why) => Picked::Held(pick, why),
            Answering::Refused(why) => Picked::Refused(why),
            Answering::Never => Picked::Unserved(unknown(&reach.provider)),
        },
    )
}

/// The account that holds a thread as it was last sent and has room, and whether another is next.
pub(crate) struct Holder {
    pub account: String,
    pub gives_way: bool,
}

pub(crate) fn holder(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    pick: &Pick,
) -> Result<Option<Holder>, Error> {
    let route = ROUTES.get(ctx, &thread.id)?;
    let is_as_it_was_sent = route.is_some_and(|route| route.summary == thread.summary);
    let Some(account) = pick.account.clone().filter(|_| is_as_it_was_sent) else {
        return Ok(None);
    };
    let Some(known) = of_its_latest_call(ctx, thread.id, &pick.service, thread.agent)? else {
        return Ok(None);
    };
    let sent = crate::idle_compaction::last_model_call(ctx, thread.id)?;
    let forgets = (known.remembers.zip(sent)).map(|(lifetime, sent)| sent.saturating_add(lifetime));
    let is_remembered = forgets.is_some_and(|at| ctx.env().time < at);
    let takes = known.takes.0.unwrap_or_default();
    let place = takes.iter().position(|name| *name == account);
    Ok(place.filter(|_| is_remembered).map(|place| Holder {
        account,
        gives_way: place > 0,
    }))
}

pub(crate) fn heard(ctx: &ExecCtx, thread: u64, response: &http::Response) {
    let Some(mut pick) = PICKS.get(ctx, &thread).ok().flatten() else {
        return;
    };
    let account = header(response, model_wire::budget::ACCOUNT);
    pick.label = account
        .filter(|account| !account.is_empty())
        .map(str::to_owned);
    PICKS.put(ctx, &thread, &pick);
    match Pace::of(&response.headers) {
        Some(pace) => PACES.put(ctx, &thread, &pace),
        None => PACES.remove(ctx, &thread),
    }
}

pub(crate) fn answered(ctx: &ExecCtx, thread: u64, seq: u64) -> Result<(), Error> {
    let Some(pick) = PICKS.get(ctx, &thread)? else {
        return Ok(());
    };
    let account = pick.label.clone();
    let before = ROUTES.get(ctx, &thread)?;
    let moved = before
        .as_ref()
        .is_some_and(|route| route.service != pick.service || route.account != account);
    let answerer = Answerer {
        seq,
        service: pick.service.clone(),
        account: account.clone(),
        organization: pick.organization.clone(),
        moved,
    };
    ANSWERED.put(ctx, &(thread, seq), &answerer);
    match &account {
        Some(account) => PREFERRED.put(ctx, &thread, &(pick.service.clone(), account.clone())),
        None => PREFERRED.remove(ctx, &thread),
    }
    let route = Route {
        service: pick.service,
        account,
        summary: pick.summary,
        height: ctx.env().height,
    };
    ROUTES.put(ctx, &thread, &route);
    Ok(())
}

pub(crate) fn failed(ctx: &ExecCtx, thread: u64) -> Result<bool, Error> {
    PREFERRED.remove(ctx, &thread);
    let Some(pick) = PICKS.get(ctx, &thread)? else {
        return Ok(false);
    };
    let row = crate::agents::thread(ctx, thread)?;
    let talk = crate::whole_turns::talk(ctx, &row)?;
    let answering = still_answering(ctx, thread, &pick.service, row.agent, talk)?;
    Ok(matches!(answering, Answering::Now(accounts) if accounts > 1))
}

/// Why the provider that a thread's next call goes to would refuse it, where it says that it would. While
/// its model is being changed nobody is asked: which of the two the call goes to is decided as it is made.
pub(crate) fn refused(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Option<String>, Error> {
    let kept = MODEL_KEPT.get(ctx, &thread.id)?;
    let is_changing = crate::model_change::active(ctx, thread.id)?;
    let Some(kept) = kept.filter(|_| !is_changing) else {
        return Ok(None);
    };
    let (asker, talk) = (thread.agent, crate::whole_turns::talk(ctx, thread)?);
    let provider = &kept.provider;
    Ok(
        match answering(ctx, provider, None, Some(asker), Some(talk)) {
            Ok(Answering::Refused(why)) => Some(no_answer_now(ctx, provider, &why)),
            _ => None,
        },
    )
}

pub(crate) fn released(ctx: &ExecCtx, thread: u64) {
    PREFERRED.remove(ctx, &thread);
}
