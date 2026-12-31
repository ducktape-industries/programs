//! The messages a task's links name, kept by the conversation and the thread each was said in, so it
//! shows the tasks that link its messages though none there writes theirs. They are asked for while
//! a conversation is being read, so what answers it asks whoever keeps the conversation nothing. And the
//! words of the one a task asks somebody something in.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use abi::open::Open;
use messaging_trait::Block;
use resource_trait::{Address, Between, Linking};

use crate::heard::{named_at, own_address};
use crate::state::{KEEPERS, LINKING, LINKS, MESSAGES_LINKED, NAMES};
use crate::{PageRequest, PageResponse, PageRows, TASK, TaskId};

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

/// What a message a task waits at says, a line for each block, as the account it asks reads it: nothing where it
/// can't be read, and nothing of another task's conversation, whose own readers task alone knows.
pub(crate) fn words(ctx: &QueryCtx, id: TaskId, link: &str, reader: AccountNumber) -> Vec<String> {
    let Some(Message { at, seq }) = asked_in(ctx, id, link) else {
        return Vec::new();
    };
    let resource = &at.resource;
    if resource.kind == TASK
        && resource.id != id.to_string()
        && ctx
            .same_program(&resource.program, &ctx.env().program)
            .unwrap_or(true)
    {
        return Vec::new();
    }
    let reader = ctx.reads_for().is_none().then_some(reader);
    let one = PageRequest::first(1);
    let Ok(read) = messaging_trait::messages(ctx, at, Some(seq), reader, one) else {
        return Vec::new();
    };
    let said = read.items.into_iter();
    let said = said.filter(|message| message.seq == seq && !message.deleted);
    let blocks: Vec<Block> = said.flat_map(|message| message.blocks).collect();
    let named = messaging_trait::naming_mentions(ctx, &blocks).unwrap_or(blocks);
    let spoken = named
        .iter()
        .filter(|block| !matches!(block, Block::Attachment(_)));
    let line = |block: &Block| messaging_trait::plain_text(std::slice::from_ref(block));
    spoken.map(line).collect()
}

pub(crate) fn asked_in(ctx: &QueryCtx, id: TaskId, link: &str) -> Option<Message> {
    let own = crate::discussed::resource(id);
    let parsed = ducklink::Link::parse(link).ok()?;
    if ctx.same_program(&parsed.program, &ctx.env().program).ok()? {
        let named = crate::discussed::link(&parsed.tail).filter(|named| named.id == own.id)?;
        return Some(Message {
            at: Address::of(own),
            seq: named.seq?,
        });
    }
    message(ctx, link)
}

impl Message {
    fn root(&self) -> u64 {
        self.at.thread().unwrap_or(self.seq)
    }
}

fn root_key(ctx: &QueryCtx, at: &Address) -> Result<String, Error> {
    let mut named_as_stored = at.clone();
    named_as_stored.resource.program = NAMES.stored(ctx, &at.resource.program)?;
    Ok(named_as_stored.root_key())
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
    let here = messaging_trait::this_chain(ctx).map(|chain| chain.authority());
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
