//! Every conversation bound to each place (`IndexChannels` fills older ones) for `ChannelTallies`,
//! and the open ones apart, left as each closes (`FillOpenPlaces` fills older ones), for `BoundHere`;
//! `ThreadPlaces` and `OpenedAt` name the channel each was opened bound to. A branch counts only what
//! it spent.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, Range, corrupt};
pub(crate) use harness_contract::{BoundConversation, InChannel, ThreadPlace};

use scheduler_contract::Schedule as _;
use store::{Item, KeyCodec as _, Map, PageRequest, PageResponse, PageRows, Set};

use crate::state::{ALSO, FRAMES, INHERITED_THROUGH, MODEL_KEPT, TALLIES, THREADS};

use crate::{Asking, Frame, Place, Tally, ThreadRow, Usage};

pub(crate) const BY_CHANNEL: Set<(String, u64)> = Set::new("by-channel/");
pub(crate) const INDEXED: Item<Vec<u8>> = Item::new("by-channel-indexed");
pub(crate) const INDEX_DONE: Item<bool> = Item::new("by-channel-done");
pub(crate) const INHERITED: Map<u64, Tally> = Map::new("inherited-tally/");
pub(crate) const INHERITING: Item<Option<(u64, u64, Tally)>> = Item::new("inherited-tally-at");
pub(crate) const OPEN_AT: Set<(String, u64)> = Set::new("open-at/");
pub(crate) const OPEN_ROOMS: Set<(u64, String)> = Set::new("open-room/");
pub(crate) const OPEN_FILLED: Item<Vec<u8>> = Item::new("open-at-filled");
pub(crate) const OPEN_FILL_DONE: Item<bool> = Item::new("open-at-done");

pub(crate) fn bound_here(
    ctx: &QueryCtx,
    at: ::conversations_contract::Address,
    page: &PageRequest,
) -> Result<PageResponse<BoundConversation>, Error> {
    let room = crate::rooms::of(&crate::place_names::address(ctx, at)?);
    OPEN_AT
        .range_of(ctx, &room, page)?
        .try_map(|(_, conversation)| standing(ctx, open_row(ctx, conversation)?))
}

pub(crate) fn standing_of(
    ctx: &QueryCtx,
    conversations: Vec<u64>,
    page: &PageRequest,
) -> Result<PageResponse<BoundConversation>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&conversations))?;
    let selected = listing.slice(&conversations)?;
    let mut items = Vec::new();
    for conversation in selected.items {
        let row = THREADS.get(ctx, &conversation)?;
        if let Some(row) = row.filter(|row| !row.closed) {
            items.push(standing(ctx, row)?);
        }
    }
    Ok(PageResponse {
        height: selected.height,
        items,
        next: selected.next,
    })
}

pub(crate) fn standing_at(
    ctx: &QueryCtx,
    mut links: Vec<String>,
    page: &PageRequest,
) -> Result<PageResponse<(String, BoundConversation)>, Error> {
    links.sort();
    links.dedup();
    let listing = page.listing(ctx, PageRequest::scope_of(&links))?;
    let mut bound = Vec::new();
    for link in links {
        let Some(room) = worked_at(ctx, &link)? else {
            continue;
        };
        let open = OPEN_AT.scan(ctx, OPEN_AT.prefix_of(&room))?;
        for (_, conversation) in open {
            let at = (link.clone(), conversation);
            bound.push((at.key_bytes(), at));
        }
    }
    listing.reply(bound).try_map(|(link, conversation)| {
        let row = open_row(ctx, conversation)?;
        Ok((link, standing(ctx, row)?))
    })
}

pub(crate) fn links_of(
    ctx: &QueryCtx,
    conversations: Vec<u64>,
    page: &PageRequest,
) -> Result<PageRows<(u64, String)>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&conversations))?;
    let selected = listing.slice(&conversations)?;
    let network = crate::agents::network(ctx)?;
    let mut items = Vec::new();
    for conversation in selected.items {
        let row = THREADS.get(ctx, &conversation)?;
        let place = row.as_ref().and_then(opened_bound);
        let link = place.and_then(|place| works_on(ctx, &network, &place));
        items.extend(link.map(|link| (conversation, link)));
    }
    Ok(PageRows {
        items,
        next: selected.next,
    })
}

fn works_on(ctx: &QueryCtx, network: &str, place: &Place) -> Option<String> {
    use ::conversations_contract::{Query, Reply};
    let resource = match place {
        Place::Resource { .. } | Place::Part { .. } => place.resource(),
        Place::Channel { .. } | Place::Thread { .. } => return None,
    };
    let program = resource.program.clone();
    let asked = Query::Label { resource };
    let Ok(Reply::Label(Some(label))) = crate::place_names::ask(ctx, &asked) else {
        return None;
    };
    crate::buried::link_on(network, &program, &label.path)
}

fn worked_at(ctx: &QueryCtx, link: &str) -> Result<Option<String>, Error> {
    let asked = ::conversations_contract::Query::LinkedAt {
        link: link.to_owned(),
    };
    let named = match crate::place_names::ask(ctx, &asked)? {
        ::conversations_contract::Reply::LinkedAt(named) => named,
        other => {
            let program = ::conversations_contract::PROGRAM;
            return Err(::program::unexpected_reply(program, "LinkedAt", &other));
        }
    };
    let Some((at, None)) = named else {
        return Ok(None);
    };
    let room = crate::rooms::of(&at);
    let is_a_chat_room = !room.starts_with('/');
    Ok((!is_a_chat_room).then_some(room))
}

fn open_row(ctx: &QueryCtx, conversation: u64) -> Result<ThreadRow, Error> {
    THREADS.get(ctx, &conversation)?.ok_or_else(|| {
        corrupt(
            "open-at",
            &conversation.to_be_bytes(),
            "a place names a conversation that is gone",
        )
    })
}

fn standing(ctx: &QueryCtx, row: ThreadRow) -> Result<BoundConversation, Error> {
    let conversation = row.id;
    let works_unasked = row.asking == Asking::Idle && crate::sessions::is_at_work(ctx, &row)?;
    let asking = match works_unasked {
        true => Asking::Running,
        false => row.asking,
    };
    Ok(BoundConversation {
        conversation,
        agent: row.agent,
        asking,
        opened: row.opened,
        last_time: row.last_time,
        kept: MODEL_KEPT.get(ctx, &conversation)?,
        waiting: crate::under_way::waited(ctx, conversation)?,
    })
}

pub(crate) fn bound_title(id: u64, place: &Place) -> String {
    format!("conversation {id}, bound to {}", place.words())
}

pub(crate) fn bound(ctx: &ExecCtx, place: &Place, conversation: u64) {
    BY_CHANNEL.insert(ctx, &(place.room(), conversation));
    open_at(ctx, place, conversation);
}

fn open_at(ctx: &ExecCtx, place: &Place, conversation: u64) {
    OPEN_AT.insert(ctx, &(place.room(), conversation));
    OPEN_ROOMS.insert(ctx, &(conversation, place.room()));
}

pub(crate) fn closed(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    for (_, room) in OPEN_ROOMS.scan(ctx, OPEN_ROOMS.prefix_of(&conversation))? {
        OPEN_AT.remove(ctx, &(room.clone(), conversation));
        OPEN_ROOMS.remove(ctx, &(conversation, room));
    }
    Ok(())
}

pub(crate) fn reopened(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    if let Some(place) = opened_bound(row) {
        open_at(ctx, &place, row.id);
    }
    for (_, place) in ALSO.scan(ctx, ALSO.prefix_of(&row.id))? {
        open_at(ctx, &place, row.id);
    }
    Ok(())
}

pub(crate) async fn fill_open(ctx: &Ctx, limit: u64) -> Result<(), Error> {
    if fill_open_page(ctx, limit)? {
        let env = ctx.env();
        let next = crate::Op::FillOpenPlaces { limit };
        ctx.schedule(env.height + 1, &env.program, &next).await?;
    }
    Ok(())
}

pub(crate) fn fill_open_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(::program::invalid(
            "filling the open conversations of each place needs a nonzero page limit",
        ));
    }
    if OPEN_FILL_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let batch = THREADS.batch(ctx, OPEN_FILLED.get(ctx)?.as_deref(), limit)?;
    for (_, row) in batch.rows {
        if !row.closed {
            reopened(ctx, &row)?;
        }
    }
    match batch.next {
        Some(next) => {
            OPEN_FILLED.put(ctx, &next);
            Ok(true)
        }
        None => {
            OPEN_FILL_DONE.put(ctx, &true);
            Ok(false)
        }
    }
}

pub(crate) fn opened_bound(row: &ThreadRow) -> Option<Place> {
    Place::of_key(&row.place).filter(|place| {
        row.title
            .ends_with(&format!(", bound to {}", place.words()))
    })
}

pub(crate) fn inherited(ctx: &ExecCtx, conversation: u64, frames: &[Frame]) {
    let mut tally = Tally::default();
    for frame in frames {
        tally.count(&frame.body);
    }
    INHERITED.put(ctx, &conversation, &tally);
}

pub(crate) fn spent(ctx: &QueryCtx, conversation: u64) -> Result<Option<Tally>, Error> {
    let Some(tally) = TALLIES.get(ctx, &conversation)? else {
        return Ok(None);
    };
    let cut = INHERITED_THROUGH.get(ctx, &conversation)?.unwrap_or(0);
    if cut == 0 {
        return Ok(Some(tally));
    }
    let inherited = INHERITED.get(ctx, &conversation)?;
    Ok(inherited.map(|inherited| own(&tally, &inherited)))
}

fn own(tally: &Tally, inherited: &Tally) -> Tally {
    let used = &tally.usage;
    let copied = &inherited.usage;
    Tally {
        usage: Usage {
            input: used.input.saturating_sub(copied.input),
            output: used.output.saturating_sub(copied.output),
            cache_read: used.cache_read.saturating_sub(copied.cache_read),
            cache_write: used.cache_write.saturating_sub(copied.cache_write),
        },
        summaries: tally.summaries.saturating_sub(inherited.summaries),
    }
}

pub(crate) fn tallies(
    ctx: &QueryCtx,
    channels: Vec<String>,
    page: &PageRequest,
) -> Result<PageResponse<InChannel>, Error> {
    let mut prefixes: Vec<Vec<u8>> = channels
        .iter()
        .map(|channel| BY_CHANNEL.key(channel))
        .collect();
    prefixes.sort();
    prefixes.dedup();
    let listing = page.listing(ctx, PageRequest::scope_of(&prefixes))?;
    let mut found = Vec::new();
    for prefix in &prefixes {
        let enough = found.len() as u64 > listing.limit();
        if enough {
            break;
        }
        for key in BY_CHANNEL.scan(ctx, listing.scan_ahead(prefix))? {
            found.push((BY_CHANNEL.key(&key), key));
        }
    }
    let page = listing.reply(found);
    let mut items = Vec::new();
    for (channel, conversation) in page.items {
        let Some(row) = THREADS.get(ctx, &conversation)? else {
            continue;
        };
        items.push(InChannel {
            channel,
            conversation,
            agent: row.agent,
            tally: spent(ctx, conversation)?,
        });
    }
    Ok(PageResponse {
        height: page.height,
        items,
        next: page.next,
    })
}

pub(crate) fn places(
    ctx: &QueryCtx,
    conversations: Vec<u64>,
    page: &PageRequest,
) -> Result<PageResponse<ThreadPlace>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&conversations))?;
    let selected = listing.slice(&conversations)?;
    let mut items = Vec::new();
    for conversation in selected.items {
        if let Some(row) = THREADS.get(ctx, &conversation)? {
            items.push(ThreadPlace {
                conversation,
                agent: row.agent,
                channel: opened_bound(&row).map(|place| place.room()),
            });
        }
    }
    Ok(PageResponse {
        height: selected.height,
        items,
        next: selected.next,
    })
}

pub(crate) async fn index(ctx: &Ctx, limit: u64) -> Result<(), Error> {
    if index_page(ctx, limit)? {
        let env = ctx.env();
        ctx.schedule(
            env.height + 1,
            &env.program,
            &crate::Op::IndexChannels { limit },
        )
        .await?;
    }
    Ok(())
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(::program::invalid(
            "indexing conversations by channel needs a nonzero page limit",
        ));
    }
    if let Some((conversation, from, tally)) = INHERITING.get(ctx)?.flatten() {
        return splitting(ctx, conversation, from, tally, limit);
    }
    if INDEX_DONE.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let batch = THREADS.batch(ctx, INDEXED.get(ctx)?.as_deref(), limit)?;
    for (id, row) in batch.rows {
        if let Some(place) = opened_bound(&row) {
            BY_CHANNEL.insert(ctx, &(place.room(), id));
        }
        for (_, place) in ALSO.scan(ctx, ALSO.prefix_of(&id))? {
            BY_CHANNEL.insert(ctx, &(place.room(), id));
        }
        let unsplit = match INHERITED_THROUGH.get(ctx, &id)?.unwrap_or(0) {
            0 => false,
            _ => !INHERITED.has(ctx, &id),
        };
        if unsplit {
            INHERITING.put(ctx, &Some((id, 0, Tally::default())));
            INDEXED.put(ctx, &THREADS.key(&id));
            return Ok(true);
        }
    }
    match batch.next {
        Some(next) => {
            INDEXED.put(ctx, &next);
            Ok(true)
        }
        None => {
            INDEX_DONE.put(ctx, &true);
            Ok(false)
        }
    }
}

fn splitting(
    ctx: &ExecCtx,
    conversation: u64,
    from: u64,
    mut tally: Tally,
    limit: u64,
) -> Result<bool, Error> {
    let cut = INHERITED_THROUGH.get(ctx, &conversation)?.unwrap_or(0);
    let upto = from.saturating_add(limit).min(cut.saturating_add(1));
    let frames = Range::new(
        FRAMES.key(&(conversation, from)),
        Some(FRAMES.key(&(conversation, upto))),
    );
    for (_, frame) in FRAMES.scan(ctx, frames)? {
        tally.count(&frame.body);
    }
    if upto > cut {
        INHERITED.put(ctx, &conversation, &tally);
        INHERITING.put(ctx, &None);
    } else {
        INHERITING.put(ctx, &Some((conversation, upto, tally)));
    }
    Ok(true)
}
