//! The messages a task's links name, kept by the conversation and the thread each was said in, so it
//! shows the tasks that link its messages though none there writes theirs (conversations `Linking`).
use ::program::{Error, ExecCtx, QueryCtx, unexpected_reply};
use abi::open::Open;
use conversations_contract::{Address, Between, Linking, PROGRAM, Query, Reply};

use crate::heard::{named_at, own_address};
use crate::state::{KEEPERS, LINKING, LINKS, MESSAGES_LINKED};
use crate::{PageRequest, PageResponse, PageRows, TaskId};

pub(crate) type Place = (String, u64);

#[derive(PartialEq, Eq)]
pub(crate) struct Message {
    pub at: Address,
    pub seq: u64,
}

pub(crate) fn message(ctx: &QueryCtx, link: &str) -> Option<Message> {
    let (at, seq) = named_at(ctx, link).ok()??;
    Some(Message { at, seq: seq? })
}

impl Message {
    fn root(&self) -> u64 {
        self.at.thread().unwrap_or(self.seq)
    }
}

fn root_key(ctx: &QueryCtx, at: &Address) -> Result<String, Error> {
    let asked = Query::KeptAs {
        program: at.resource.program.clone(),
    };
    let kept = match ctx.query(PROGRAM, &asked)? {
        Reply::KeptAs(kept) => kept,
        other => return Err(unexpected_reply(PROGRAM, "KeptAs", &other)),
    };
    let mut named_as_kept = at.clone();
    named_as_kept.resource.program = kept;
    Ok(named_as_kept.root_key())
}

pub(crate) fn keep(
    ctx: &ExecCtx,
    task: TaskId,
    link: &str,
    message: Option<&Message>,
) -> Result<(), Error> {
    forget(ctx, task, link)?;
    if let Some(message) = message {
        let place = (root_key(ctx, &message.at)?, message.root());
        let link = link.to_owned();
        LINKING.insert(ctx, &(place.clone(), message.seq, task, link.clone()));
        MESSAGES_LINKED.put(ctx, &(task, link), &(place, message.seq));
    }
    Ok(())
}

pub(crate) fn forget(ctx: &ExecCtx, task: TaskId, link: &str) -> Result<(), Error> {
    let key = (task, link.to_owned());
    if let Some((place, seq)) = MESSAGES_LINKED.get(ctx, &key)? {
        MESSAGES_LINKED.remove(ctx, &key);
        LINKING.remove(ctx, &(place, seq, key.0, key.1));
    }
    Ok(())
}

pub(crate) fn keep_a_page(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let listed = LINKS.range(ctx, page)?;
    for (task, link) in listed.items {
        keep(ctx, task, &link, message(ctx, &link).as_ref())?;
    }
    Ok(listed.next)
}

pub(crate) fn linking(
    ctx: &QueryCtx,
    at: &Address,
    between: &[Between],
    page: &PageRequest,
) -> Result<PageRows<Open<Linking>>, Error> {
    let here = conversations_contract::this_chain(ctx).map(|chain| chain.authority());
    let told = |((_, root), seq, task, _): (Place, u64, TaskId, String)| {
        let link = ducklink::on_chain(here.as_deref()?, &own_address(ctx, task)?)?;
        Some(Open::from(Linking { root, seq, link }))
    };
    let root_key = root_key(ctx, at)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&(at, between)))?;
    let told = listing.each((0u32..).zip(between), |_, between, page| {
        let kept = kept_between(ctx, &root_key, between, page)?;
        let shown = KEEPERS.only_shown(ctx, kept, |(_, _, task, _)| (*task).into())?;
        Ok(PageRows {
            items: shown.items.into_iter().filter_map(told).collect(),
            next: shown.next,
        })
    })?;
    Ok(told.into())
}

fn kept_between(
    ctx: &QueryCtx,
    root_key: &str,
    between: &Between,
    page: &PageRequest,
) -> Result<PageResponse<(Place, u64, TaskId, String)>, Error> {
    let conversation = LINKING.key(&root_key.to_owned());
    let thread = |root: u64| LINKING.key(&(root_key.to_owned(), root));
    let listing = page.listing(ctx, conversation.clone())?;
    let mut scan = listing.scan_ahead(&conversation);
    scan.start = scan.start.max(thread(between.from));
    if let Some(before) = between.before {
        scan.end = Some(thread(before.max(between.from)));
    }
    let rows = ctx.scan(scan).into_iter();
    let rows = rows.map(|row| Ok((row.key.clone(), LINKING.key_of(&row.key)?)));
    Ok(listing.reply(rows.collect::<Result<Vec<_>, Error>>()?))
}
