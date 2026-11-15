//! One function per [`Query`](crate::Query), each named by [`Chat::query`](crate::Chat)'s
//! match and each a read of the tables in `state.rs`. Chat's listings only grow, so a page cursor from any height
//! resumes where it left off.
use ::program::{Error, QueryCtx, invalid};
use std::collections::BTreeSet;
use store::{KeyCodec, PageRequest, PageResponse};

use crate::index::{Lists, Place, Wanted};
use crate::reader::Reader;
use crate::state::{
    ANSWERED, CHANNEL_META, CHANNELS, HEADS, MESSAGE_IDS, REACTIONS, REPLIES, ROOTS, Stored,
    message, messages, newest_first, stored, stored_between,
};
use crate::text::{fold, search_terms, tag_label};
use crate::{ChannelInfo, ChannelRow, MsgRow, Principal, ReactedBy, Reply, plain_text, tags};

pub(crate) fn seen_by(
    ctx: &QueryCtx,
    reader: &Reader,
    mut reply: Reply,
    viewer: Vec<Principal>,
) -> Result<Reply, Error> {
    let mut quoting = crate::quoted::Quoting::new(ctx, reader);
    for row in rows_in(&mut reply) {
        mark_reacted(ctx, &viewer, row);
        quoting.fill(row)?;
    }
    Ok(reply)
}

/// The `Roots` cursor that resumes below `seq`: `PageRequest::after` for the page
/// of roots older than the one on screen.
pub fn roots_below(channel_id: &str, seq: u64) -> Vec<u8> {
    let channel_id = channel_id.to_owned();
    abi::encode(&store::Cursor {
        height: 0,
        scope: ROOTS.key(&channel_id),
        after: ROOTS.key(&(channel_id.clone(), newest_first(seq))),
    })
}

pub fn replies_after(channel_id: &str, root: u64, seq: u64) -> Vec<u8> {
    let channel_id = channel_id.to_owned();
    abi::encode(&store::Cursor {
        height: 0,
        scope: REPLIES.key(&(channel_id.clone(), root)),
        after: REPLIES.key(&(channel_id, root, seq)),
    })
}

pub fn text_search_after(text: &str, channel_id: Option<&str>, hit: &MsgRow) -> Vec<u8> {
    let terms = search_terms(text);
    let channel_id = channel_id.map(str::to_owned);
    let at: Place = (
        newest_first(hit.time),
        newest_first(hit.seq),
        hit.channel_id.clone(),
    );
    abi::encode(&store::Cursor {
        height: 0,
        scope: PageRequest::scope_of(&(&terms, &channel_id)),
        after: at.key_bytes(),
    })
}

fn info(ctx: &QueryCtx, channel: ChannelRow) -> Result<ChannelInfo, Error> {
    let head_seq = HEADS.get(ctx, &channel.id)?.unwrap_or(0);
    let meta = CHANNEL_META.get(ctx, &channel.id)?.unwrap_or_default();
    Ok(ChannelInfo {
        channel,
        head_seq,
        meta,
    })
}

pub(crate) fn channels(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<ChannelInfo>, Error> {
    CHANNELS
        .range(ctx, page)?
        .try_map(|(_, channel)| info(ctx, channel))
}

pub(crate) fn channel(ctx: &QueryCtx, id: &String) -> Result<Option<ChannelInfo>, Error> {
    CHANNELS
        .get(ctx, id)?
        .map(|channel| info(ctx, channel))
        .transpose()
}

pub(crate) fn names(ctx: &QueryCtx, ids: &[String]) -> Result<Vec<(String, String)>, Error> {
    let mut named = Vec::new();
    for id in ids {
        if let Some(channel) = CHANNELS.get(ctx, id)? {
            named.push((channel.id, channel.name));
        }
    }
    Ok(named)
}

pub(crate) fn by_id(ctx: &QueryCtx, message_id: &String) -> Result<Option<MsgRow>, Error> {
    MESSAGE_IDS
        .get(ctx, message_id)?
        .map(|(channel_id, seq)| message(ctx, &channel_id, seq))
        .transpose()
}

pub(crate) fn attention(
    ctx: &QueryCtx,
    channel_id: &str,
    author: Principal,
) -> Result<Option<MsgRow>, Error> {
    let channel_id = channel_id.to_owned();
    let mut newest = ANSWERED.prefix_of(&(channel_id.clone(), author)).limit(1);
    while let Some((key, root)) = ANSWERED.scan(ctx, newest.clone())?.into_iter().next() {
        let row = message(ctx, &channel_id, root)?;
        if !row.deleted {
            return Ok(Some(row));
        }
        newest = newest.after(ANSWERED.key(&key));
    }
    Ok(None)
}

pub(crate) fn roots(
    ctx: &QueryCtx,
    channel_id: String,
    page: &PageRequest,
) -> Result<PageResponse<MsgRow>, Error> {
    let keys = ROOTS.range_of(ctx, &channel_id, page)?;
    rows_at(
        ctx,
        keys.map(|(channel_id, newest)| (channel_id, newest_first(newest))),
    )
}

pub(crate) fn thread(
    ctx: &QueryCtx,
    channel_id: String,
    root: u64,
    page: &PageRequest,
) -> Result<Reply, Error> {
    let keys = REPLIES.range_of(ctx, &(channel_id.clone(), root), page)?;
    Ok(Reply::Thread {
        root: stored(ctx, &(channel_id, root))?.map(Stored::row),
        replies: rows_at(ctx, keys.map(|(channel_id, _, reply)| (channel_id, reply)))?,
    })
}

// The stored messages from `seq - page.limit / 2` through `seq + page.limit / 2`.
pub(crate) fn around(
    ctx: &QueryCtx,
    channel_id: String,
    seq: u64,
    page: &PageRequest,
) -> Result<Vec<MsgRow>, Error> {
    let half = page.limit() / 2;
    let (lo, hi) = (seq.saturating_sub(half), seq.saturating_add(half + 1));
    let rows = stored_between(ctx, &channel_id, lo, hi)?;
    Ok(rows.into_iter().map(Stored::row).collect())
}

pub(crate) fn text_search(
    ctx: &QueryCtx,
    reader: &Reader,
    text: &str,
    channel_id: Option<String>,
    page: &PageRequest,
) -> Result<PageResponse<MsgRow>, Error> {
    let terms = terms(text)?;
    let wanted = crate::index::wanted(&terms)?;
    let scope = PageRequest::scope_of(&(&terms, &channel_id));
    let lists = wanted.lists();
    paged(ctx, reader, scope, channel_id, page, lists, |row| {
        holds_every(&terms, &wanted, row)
    })
}

pub(crate) fn tagged(
    ctx: &QueryCtx,
    reader: &Reader,
    tag: &str,
    channel_id: Option<String>,
    page: &PageRequest,
) -> Result<PageResponse<MsgRow>, Error> {
    let label = tag_label(tag);
    let scope = PageRequest::scope_of(&(&label, &channel_id));
    let lists = Lists::Words(vec![format!("#{label}")]);
    paged(ctx, reader, scope, channel_id, page, lists, |row| {
        tags(&row.blocks).contains(&label)
    })
}

// The whitespace-separated terms of `text`, folded as a message's text is.
fn terms(text: &str) -> Result<Vec<String>, Error> {
    let terms = search_terms(text);
    match terms.is_empty() {
        true => Err(invalid("nothing to search for")),
        false => Ok(terms),
    }
}

fn holds_every(terms: &[String], wanted: &Wanted, row: &Stored) -> bool {
    let flat = fold(&plain_text(&row.blocks));
    let as_typed = terms.iter().all(|term| flat.contains(term.as_str()));
    as_typed && wanted.held_by(&flat)
}

// One page of the messages `keep` admits, newest first, resumed from the cursor `page` carries
// in the listing `scope` names.
fn paged(
    ctx: &QueryCtx,
    reader: &Reader,
    scope: Vec<u8>,
    channel_id: Option<String>,
    page: &PageRequest,
    lists: Lists,
    keep: impl Fn(&Stored) -> bool,
) -> Result<PageResponse<MsgRow>, Error> {
    let listing = page.listing(ctx, scope.clone())?;
    let after =
        match page.open(&scope)? {
            None => None,
            Some(cursor) => Some(Place::decode_key(&mut cursor.after.as_slice()).ok_or_else(
                || invalid("a search page cursor does not decode: search again without a cursor"),
            )?),
        };
    let want = usize::try_from(listing.limit())
        .unwrap_or(usize::MAX)
        .saturating_add(1);
    let rows = match crate::index::built(ctx)? {
        true => {
            let channel = channel_id.as_deref();
            crate::index::joined(ctx, reader, lists, channel, after.as_ref(), want, keep)?
        }
        false => newest(ctx, reader, channel_id, after.as_ref(), want, keep)?,
    };
    Ok(listing.reply((rows.into_iter()).map(|row| (place(&row).key_bytes(), row.row()))))
}

fn place(row: &Stored) -> Place {
    crate::index::place(row.time, row.seq, &row.channel_id)
}

fn newest(
    ctx: &QueryCtx,
    reader: &Reader,
    channel_id: Option<String>,
    after: Option<&Place>,
    want: usize,
    keep: impl Fn(&Stored) -> bool,
) -> Result<Vec<Stored>, Error> {
    let heads = match channel_id {
        Some(id) => HEADS
            .get(ctx, &id)?
            .map(|head| (id, head))
            .into_iter()
            .collect(),
        None => HEADS.all(ctx)?,
    };
    let heads = heads
        .into_iter()
        .filter(|(channel_id, _)| !crate::sealed::is_sealed(ctx, channel_id));
    let mut found = Vec::new();
    for (channel_id, head) in heads {
        if !reader.may_read(ctx, &channel_id)? {
            continue;
        }
        let from = match after {
            Some((_, seq, at)) if *at == channel_id => newest_first(*seq).saturating_sub(1),
            _ => head,
        };
        let admitted = |row: &Result<Stored, Error>| match row {
            Ok(row) => after.is_none_or(|after| place(row) > *after) && keep(row),
            Err(_) => true,
        };
        let hits = walk(ctx, &channel_id, from).filter(admitted).take(want);
        found.extend(hits.collect::<Result<Vec<_>, _>>()?);
    }
    found.sort_by_cached_key(place);
    found.truncate(want);
    Ok(found)
}

const STRIDE: u64 = 128;

fn walk<'a>(
    ctx: &'a QueryCtx,
    channel_id: &'a str,
    from: u64,
) -> impl Iterator<Item = Result<Stored, Error>> + 'a {
    let mut below = from.saturating_add(1);
    let mut batch: Vec<Stored> = Vec::new();
    std::iter::from_fn(move || {
        while batch.is_empty() && below > 1 {
            let lo = below.saturating_sub(STRIDE).max(1);
            let rows = stored_between(ctx, channel_id, lo, below);
            below = lo;
            match rows {
                Ok(rows) => batch = rows,
                Err(fault) => {
                    below = 0;
                    return Some(Err(fault));
                }
            }
        }
        batch.pop().map(Ok)
    })
}

fn rows_at(
    ctx: &QueryCtx,
    keys: PageResponse<(String, u64)>,
) -> Result<PageResponse<MsgRow>, Error> {
    Ok(PageResponse {
        height: keys.height,
        items: messages(ctx, keys.items)?,
        next: keys.next,
    })
}

pub(crate) fn reactors(
    ctx: &QueryCtx,
    channel_id: String,
    seqs: &[u64],
) -> Result<Vec<ReactedBy>, Error> {
    let mut reactors: Vec<ReactedBy> = Vec::new();
    for seq in seqs.iter().copied().collect::<BTreeSet<_>>() {
        let chosen = REACTIONS.scan(ctx, REACTIONS.prefix_of(&(channel_id.clone(), seq)))?;
        for (_, _, emoji, principal) in chosen {
            match reactors.last_mut() {
                Some(last) if last.seq == seq && last.emoji == emoji => last.by.push(principal),
                _ => reactors.push(ReactedBy {
                    seq,
                    emoji,
                    by: vec![principal],
                }),
            }
        }
    }
    Ok(reactors)
}

pub(crate) fn clients(
    ctx: &QueryCtx,
    channel_id: &str,
    seqs: &[u64],
) -> Result<Vec<(u64, Option<String>)>, Error> {
    seqs.iter()
        .map(|&seq| {
            let client = crate::state::CLIENTS.get(ctx, &(channel_id.to_owned(), seq))?;
            Ok((seq, client))
        })
        .collect()
}

pub(crate) fn in_timeline(ctx: &QueryCtx, channel_id: &str, seqs: &[u64]) -> Vec<u64> {
    let channel_id = channel_id.to_owned();
    let shown = |seq: &u64| ROOTS.has(ctx, &(channel_id.clone(), newest_first(*seq)));
    seqs.iter().copied().filter(shown).collect()
}

// who is answering in `channel_id`, each draft's pieces folded into its text
/// Every message row a reply carries.
fn rows_in(reply: &mut Reply) -> Vec<&mut MsgRow> {
    match reply {
        Reply::Roots(page) | Reply::TagHits(page) | Reply::TextHits(page) => {
            page.items.iter_mut().collect()
        }
        Reply::Messages(rows) => rows.iter_mut().collect(),
        Reply::Thread { root, replies } => root.iter_mut().chain(&mut replies.items).collect(),
        Reply::Message(row) | Reply::Attention(row) => row.iter_mut().collect(),
        Reply::Unreads(page) | Reply::ForMe(page) => (page.items.iter_mut())
            .flat_map(|place| place.root.iter_mut().chain(&mut place.rows))
            .collect(),
        Reply::Asks(page) => (page.items.iter_mut())
            .flat_map(|place| {
                (place.root.iter_mut())
                    .chain(&mut place.asks)
                    .chain(&mut place.rows)
            })
            .collect(),
        Reply::Saved(page) => (page.items.iter_mut())
            .map(|saved| &mut saved.message)
            .collect(),
        Reply::Answered(page) => (page.items.iter_mut())
            .flat_map(|answer| {
                (answer.root.iter_mut())
                    .chain(&mut answer.asks)
                    .chain(std::iter::once(&mut answer.answer))
            })
            .collect(),
        Reply::Channels(_)
        | Reply::Channel(_)
        | Reply::Members(_)
        | Reply::Accounts(_)
        | Reply::Reactors(_)
        | Reply::Clients(_)
        | Reply::Listening(_)
        | Reply::Notices(_)
        | Reply::Followed(_)
        | Reply::Watching(_)
        | Reply::Chosen { .. }
        | Reply::Names(_)
        | Reply::PostedIn(_)
        | Reply::ChosenBy(_)
        | Reply::ReadCounts(_)
        | Reply::Unread(_)
        | Reply::Busy(_)
        | Reply::Holders(_)
        | Reply::Seated(_)
        | Reply::Repliers(_)
        | Reply::Peer(_)
        | Reply::Deliveries(_)
        | Reply::Sealing(_)
        | Reply::Wraps(_)
        | Reply::Sealed(_)
        | Reply::Group(_)
        | Reply::Commits(_)
        | Reply::Welcome(_)
        | Reply::KeyPackages(_)
        | Reply::MlsSealed(_)
        | Reply::Swept { .. }
        | Reply::Quoted(_)
        | Reply::LinkPreviews(_)
        | Reply::LinkPreview(_)
        | Reply::InTimeline(_)
        | Reply::Emojis(_)
        | Reply::Concerned(_)
        | Reply::Attached(_)
        | Reply::SavedIn(_)
        | Reply::MemberCounts(_) => vec![],
    }
}

fn mark_reacted(ctx: &QueryCtx, viewer: &[Principal], row: &mut MsgRow) {
    for reaction in &mut row.reactions {
        reaction.reacted_by_me = viewer.iter().any(|principal| {
            let key = (
                row.channel_id.clone(),
                row.seq,
                reaction.emoji.clone(),
                principal.clone(),
            );
            REACTIONS.has(ctx, &key)
        });
    }
}

pub(crate) fn repliers(
    ctx: &QueryCtx,
    channel_id: &str,
    roots: Vec<u64>,
) -> Result<Vec<(u64, Vec<MsgRow>)>, Error> {
    let every = PageRequest::every();
    roots
        .into_iter()
        .map(|root| {
            let thread = REPLIES.range_of(ctx, &(channel_id.to_owned(), root), &every)?;
            let at = thread
                .items
                .into_iter()
                .map(|(channel, _, seq)| (channel, seq));
            let mut answered: Vec<MsgRow> = Vec::new();
            for row in messages(ctx, at)? {
                let first = answered.iter().all(|kept| kept.author != row.author);
                let answers = first && row.notice().is_none();
                if answers {
                    answered.push(row);
                }
            }
            Ok((root, answered))
        })
        .collect()
}

pub(crate) fn quotes(
    ctx: &QueryCtx,
    reader: &Reader,
    mut sources: Vec<(String, u64)>,
    page: &PageRequest,
) -> Result<PageResponse<crate::QuoteRow>, Error> {
    sources.sort();
    sources.dedup();
    let page = PageRequest {
        after: page.after.clone(),
        limit: Some(page.limit.unwrap_or(1)),
    };
    let scope = abi::encode(&("quotes", &sources));
    let listing = page.listing(ctx, scope.clone())?;
    let after = page.open(&scope)?.map(|cursor| cursor.after);
    let want = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
    let keys = sources.into_iter().filter_map(|source| {
        let key = abi::encode(&source);
        after
            .as_ref()
            .is_none_or(|after| key > *after)
            .then_some((key, source))
    });
    let mut keys: Vec<_> = keys.collect();
    keys.sort_by(|a, b| a.0.cmp(&b.0));
    let mut rows = Vec::new();
    for (key, source) in keys.into_iter().take(want.saturating_add(1)) {
        let row = if reader.may_read(ctx, &source.0)? {
            stored(ctx, &source)?
                .map(|row| row.row())
                .filter(|row| !row.deleted)
        } else {
            None
        };
        rows.push((key, (source, row)));
    }
    Ok(listing.reply(rows))
}
