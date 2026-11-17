//! Every conversation bound to each chat channel, kept as one is bound there and filled in for those
//! bound before (`IndexChannels`): `ChannelTallies` reads them with their tallies, `ThreadPlaces`
//! names the channel each conversation was opened bound to. A branch counts only what it spent.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, Range};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use scheduler_contract::Schedule as _;
use store::{Item, Map, PageRequest, PageResponse, Set};

use crate::state::{ALSO, FRAMES, INHERITED_THROUGH, TALLIES, THREADS};
use crate::{Frame, Place, Tally, ThreadRow, Usage};

pub(crate) const BY_CHANNEL: Set<(String, u64)> = Set::new("by-channel/");
pub(crate) const INDEXED: Item<Vec<u8>> = Item::new("by-channel-indexed");
pub(crate) const INDEX_DONE: Item<bool> = Item::new("by-channel-done");
pub(crate) const INHERITED: Map<u64, Tally> = Map::new("inherited-tally/");
pub(crate) const INHERITING: Item<Option<(u64, u64, Tally)>> = Item::new("inherited-tally-at");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct InChannel {
    pub channel: String,
    pub conversation: u64,
    pub agent: AccountNumber,
    pub tally: Option<Tally>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ThreadPlace {
    pub conversation: u64,
    pub agent: AccountNumber,
    pub channel: Option<String>,
}

pub(crate) fn bound_title(id: u64, place: &Place) -> String {
    format!("conversation {id}, bound to {}", place.words())
}

pub(crate) fn bound(ctx: &ExecCtx, place: &Place, conversation: u64) {
    BY_CHANNEL.insert(ctx, &(place.channel().to_owned(), conversation));
}

fn place_of(key: &str) -> Option<Place> {
    let rest = key.strip_prefix(chat::PROGRAM)?.strip_prefix('/')?;
    let in_a_thread = rest
        .rsplit_once('/')
        .and_then(|(channel, root)| Some((channel, root.parse::<u64>().ok()?)));
    Some(match in_a_thread {
        Some((channel, root)) => Place::Thread {
            channel: channel.into(),
            root,
        },
        None => Place::Channel {
            channel: rest.into(),
        },
    })
}

pub(crate) fn opened_bound(row: &ThreadRow) -> Option<Place> {
    place_of(&row.place).filter(|place| {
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
                channel: opened_bound(&row).map(|place| place.channel().to_owned()),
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
            bound(ctx, &place, id);
        }
        for (_, place) in ALSO.scan(ctx, ALSO.prefix_of(&id))? {
            bound(ctx, &place, id);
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
