//! One function per [`Query`](crate::Query), each named by the program's match and each a read of
//! the tables in `state.rs`. Listings only grow, so a page cursor from any height resumes where it
//! left off.
use ::program::{Error, QueryCtx, Range, invalid};

use std::collections::BTreeSet;
use store::{PageRequest, PageResponse};

use words::{Budget, Lists};

use crate::index::{Hits, SearchAt, joined};
use crate::reader::Reader;
use crate::searched::{search_terms, tag_label};
use crate::state::{
    ANSWERED, MESSAGE_IDS, REACTIONS, REPLIES, ROOTS, Stored, message, messages, newest_first,
    stored,
};
use crate::{MsgRow, Principal, ReactedBy, Reply, SomeReactors, tags};

pub(crate) fn seen_by(
    ctx: &QueryCtx,
    reader: &Reader,
    mut reply: Reply,
    viewer: Vec<Principal>,
) -> Result<Reply, Error> {
    crate::blocked::threads_shown(ctx, reader, rows_in(&mut reply))?;
    let mut quoting = crate::quoted::Quoting::new(ctx, reader);
    for row in rows_in(&mut reply) {
        mark_reacted(ctx, &viewer, row);
        quoting.fill(row)?;
    }
    Ok(reply)
}

pub(crate) fn by_id(ctx: &QueryCtx, message_id: &String) -> Result<Option<MsgRow>, Error> {
    MESSAGE_IDS
        .get(ctx, message_id)?
        .map(|(root_key, seq)| message(ctx, &root_key, seq))
        .transpose()
}

pub(crate) fn attention(
    ctx: &QueryCtx,
    root_key: &str,
    author: Principal,
) -> Result<Option<MsgRow>, Error> {
    let root_key = crate::state::seq_key(root_key);
    let mut newest = ANSWERED.prefix_of(&(root_key.clone(), author)).limit(1);
    while let Some((key, root)) = ANSWERED.scan(ctx, newest.clone())?.into_iter().next() {
        let row = message(ctx, &root_key, root)?;
        if !row.deleted {
            return Ok(Some(row));
        }
        newest = newest.after(ANSWERED.key(&key));
    }
    Ok(None)
}

pub(crate) fn roots(
    ctx: &QueryCtx,
    reader: &Reader,
    root_key: String,
    page: &PageRequest,
) -> Result<PageResponse<MsgRow>, Error> {
    let keys = ROOTS.range_of(ctx, &root_key, page)?;
    let rows = rows_at(
        ctx,
        keys.map(|(root_key, newest)| (root_key, newest_first(newest))),
    )?;
    crate::blocked::shown_page(ctx, reader, rows)
}

pub(crate) fn roots_between(
    ctx: &QueryCtx,
    reader: &Reader,
    root_key: String,
    (from, before): (u64, Option<u64>),
    limit: u64,
) -> Result<PageResponse<MsgRow>, Error> {
    let at = |seq: u64| ROOTS.key(&(root_key.clone(), newest_first(seq)));
    let newest = before.map_or(u64::MAX, |before| before.saturating_sub(1));
    let below_the_oldest = from.saturating_sub(1);
    let listing = PageRequest::first(limit).listing(ctx, ROOTS.key(&root_key))?;
    let range = Range::new(at(newest), Some(at(below_the_oldest)));
    let keys = ctx.scan(range.limit(limit.saturating_add(1)));
    let rows = (keys.into_iter())
        .map(|entry| {
            let (root_key, newest) = ROOTS.key_of(&entry.key)?;
            Ok((entry.key, (root_key, newest_first(newest))))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    crate::blocked::shown_page(ctx, reader, rows_at(ctx, listing.reply(rows))?)
}

pub(crate) fn thread(
    ctx: &QueryCtx,
    reader: &Reader,
    root_key: String,
    root: u64,
    page: &PageRequest,
) -> Result<Reply, Error> {
    let head = (crate::state::seq_key(&root_key), root);
    let keys = REPLIES.range_of(ctx, &head, page)?;
    let replies = rows_at(ctx, keys.map(|(root_key, _, reply)| (root_key, reply)))?;
    let replies = crate::blocked::shown_page(ctx, reader, replies)?;
    let root = stored(ctx, &(root_key, root))?.map(Stored::row);
    Ok(Reply::Thread {
        root: crate::blocked::shown_row(ctx, reader, root)?,
        replies,
    })
}

pub(crate) fn replies_between(
    ctx: &QueryCtx,
    reader: &Reader,
    root_key: String,
    root: u64,
    (from, before): (u64, Option<u64>),
    page: &PageRequest,
) -> Result<Reply, Error> {
    let thread = (crate::state::seq_key(&root_key), root);
    let whole = REPLIES.prefix_of(&thread);
    let at = |reply: u64| REPLIES.key(&(thread.0.clone(), root, reply));
    let listing = page.listing(ctx, REPLIES.key(&thread))?;
    let read_to = listing.after().map(<[u8]>::to_vec);
    let end = read_to.or(before.map(at)).or(whole.end);
    let range = Range::new(at(from), end).reverse();
    let keys = ctx.scan(range.limit(listing.limit().saturating_add(1)));
    let rows = (keys.into_iter())
        .map(|entry| {
            let (root_key, _, reply) = REPLIES.key_of(&entry.key)?;
            Ok((entry.key, (root_key, reply)))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let replies = rows_at(ctx, listing.reply_descending(rows))?;
    let root = stored(ctx, &(root_key, root))?.map(Stored::row);
    Ok(Reply::Thread {
        root: crate::blocked::shown_row(ctx, reader, root)?,
        replies: crate::blocked::shown_page(ctx, reader, replies)?,
    })
}

pub(crate) fn around(
    ctx: &QueryCtx,
    reader: &Reader,
    root_key: String,
    seq: u64,
    page: &PageRequest,
) -> Result<Vec<MsgRow>, Error> {
    let rows = crate::state::around_place(ctx, &root_key, seq, page.limit())?;
    let rows = rows.into_iter().map(Stored::row).collect();
    crate::blocked::shown(ctx, reader, rows, |row| row)
}

pub(crate) fn text_search(
    ctx: &QueryCtx,
    reader: &Reader,
    text: &str,
    root_key: Option<String>,
    page: &PageRequest,
) -> Result<PageResponse<MsgRow>, Error> {
    let terms = terms(text)?;
    let wanted = words::wanted(&terms).map_err(invalid)?;
    let scope = PageRequest::scope_of(&(&terms, &root_key));
    let lists = wanted.lists();
    let keep = |_: &Stored, flat: &str, budget: &mut Budget| {
        let as_typed = terms.iter().all(|term| flat.contains(term.as_str()));
        as_typed && wanted.held_by(flat, budget)
    };
    let hits = paged(ctx, reader, scope, root_key, page, lists, keep)?;
    crate::blocked::shown_page(ctx, reader, hits)
}

pub(crate) fn tagged(
    ctx: &QueryCtx,
    reader: &Reader,
    tag: &str,
    root_key: Option<String>,
    page: &PageRequest,
) -> Result<PageResponse<MsgRow>, Error> {
    let label = tag_label(tag);
    let scope = PageRequest::scope_of(&(&label, &root_key));
    let lists = Lists::of(format!("#{label}"));
    let keep = |row: &Stored, flat: &str, budget: &mut Budget| {
        budget.cut(flat);
        tags(&row.blocks).contains(&label)
    };
    let hits = paged(ctx, reader, scope, root_key, page, lists, keep)?;
    crate::blocked::shown_page(ctx, reader, hits)
}

fn terms(text: &str) -> Result<Vec<String>, Error> {
    let terms = search_terms(text);
    match terms.is_empty() {
        true => Err(invalid("nothing to search for")),
        false => Ok(terms),
    }
}

fn paged(
    ctx: &QueryCtx,
    reader: &Reader,
    scope: Vec<u8>,
    root_key: Option<String>,
    page: &PageRequest,
    lists: Lists,
    keep: impl Fn(&Stored, &str, &mut Budget) -> bool,
) -> Result<PageResponse<MsgRow>, Error> {
    let listing = page.listing(ctx, scope.clone())?;
    let at = SearchAt::asked(page, &scope)?;
    let most = usize::try_from(listing.limit()).unwrap_or(usize::MAX);
    let room = root_key.as_deref();
    let Hits { rows, next } = joined(ctx, reader, lists, room, at, most, keep)?;
    let rows = rows.into_iter().map(Stored::row).collect();
    Ok(listing.page(rows, next.map(|at| at.key_bytes())))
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
    root_key: String,
    seqs: &[u64],
) -> Result<Vec<ReactedBy>, Error> {
    let mut reactors: Vec<ReactedBy> = Vec::new();
    for seq in seqs.iter().copied().collect::<BTreeSet<_>>() {
        let chosen = REACTIONS.scan(
            ctx,
            REACTIONS.prefix_of(&(crate::state::seq_key(&root_key), seq)),
        )?;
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

pub(crate) fn some_reactors(
    ctx: &QueryCtx,
    root_key: &str,
    seqs: &[u64],
    each: u64,
) -> Result<Vec<SomeReactors>, Error> {
    let root_key = crate::state::seq_key(root_key);
    let mut reactors = Vec::new();
    for seq in seqs.iter().copied().collect::<BTreeSet<_>>() {
        let mut next = REACTIONS.prefix_of(&(root_key.clone(), seq)).limit(1);
        while let Some((_, _, emoji, _)) = REACTIONS.scan(ctx, next.clone())?.into_iter().next() {
            let chose = REACTIONS.prefix_of(&(root_key.clone(), seq, emoji.clone()));
            let mut by: Vec<Principal> = REACTIONS
                .scan(ctx, chose.clone().limit(each.max(1).saturating_add(1)))?
                .into_iter()
                .map(|(_, _, _, principal)| principal)
                .collect();
            let more = by.len() as u64 > each.max(1);
            by.truncate(each.max(1) as usize);
            reactors.push(SomeReactors {
                seq,
                emoji,
                by,
                more,
            });
            let Some(past_this_emoji) = chose.end else {
                break;
            };
            next.start = past_this_emoji;
        }
    }
    Ok(reactors)
}

pub(crate) fn reactors_of(
    ctx: &QueryCtx,
    root_key: &str,
    (seq, emoji): (u64, String),
    page: &PageRequest,
) -> Result<PageResponse<Principal>, Error> {
    let chose = (crate::state::seq_key(root_key), seq, emoji);
    let page = REACTIONS.range_of(ctx, &chose, page)?;
    Ok(page.map(|(_, _, _, principal)| principal))
}

pub(crate) fn clients(
    ctx: &QueryCtx,
    root_key: &str,
    seqs: &[u64],
) -> Result<Vec<(u64, Option<String>)>, Error> {
    seqs.iter()
        .map(|&seq| {
            let client = crate::state::CLIENTS.get(ctx, &(crate::state::seq_key(root_key), seq))?;
            Ok((seq, client))
        })
        .collect()
}

pub(crate) fn in_timeline(ctx: &QueryCtx, root_key: &str, seqs: &[u64]) -> Vec<u64> {
    let root_key = root_key.to_owned();
    let shown = |seq: &u64| ROOTS.has(ctx, &(root_key.clone(), newest_first(*seq)));
    seqs.iter().copied().filter(shown).collect()
}

fn rows_in(reply: &mut Reply) -> Vec<&mut MsgRow> {
    match reply {
        Reply::Roots(page) | Reply::TagHits(page) | Reply::TextHits(page) => {
            page.items.iter_mut().collect()
        }
        Reply::Messages(rows) => rows.iter_mut().collect(),
        Reply::Thread { root, replies } => root.iter_mut().chain(&mut replies.items).collect(),
        Reply::Message(row) | Reply::Attention(row) => row.iter_mut().collect(),
        Reply::Saved(page) => (page.items.iter_mut())
            .map(|saved| &mut saved.message)
            .collect(),
        Reply::Access(_)
        | Reply::Reactors(_)
        | Reply::SomeReactors(_)
        | Reply::ReactorsOf(_)
        | Reply::Writers(_)
        | Reply::Clients(_)
        | Reply::Listening(_)
        | Reply::Notices(_)
        | Reply::Followed(_)
        | Reply::Watching(_)
        | Reply::Chosen { .. }
        | Reply::HasPosted(_)
        | Reply::PostedIn(_)
        | Reply::ChosenBy(_)
        | Reply::Busy(_)
        | Reply::Holders(_)
        | Reply::Repliers(_)
        | Reply::Sealing(_)
        | Reply::Heads(_)
        | Reply::Newest(_)
        | Reply::SpokenAt(_)
        | Reply::Label(_)
        | Reply::Parts(_)
        | Reply::Wraps(_)
        | Reply::Sealed(_)
        | Reply::Group(_)
        | Reply::Commits(_)
        | Reply::Restarts(_)
        | Reply::Welcome(_)
        | Reply::KeyPackages(_)
        | Reply::MlsSealed(_)
        | Reply::Swept { .. }
        | Reply::Quoted(_)
        | Reply::LinkPreviews(_)
        | Reply::LinkPreview(_)
        | Reply::InTimeline(_)
        | Reply::Emojis(_)
        | Reply::Attached(_)
        | Reply::AttachedIn(_)
        | Reply::Voices(_)
        | Reply::SavedIn(_)
        | Reply::Switches(_)
        | Reply::Linked(_)
        | Reply::LinkedAt(_)
        | Reply::ArchiveChain(_)
        | Reply::Archived(_)
        | Reply::DeviceGroup(_)
        | Reply::AccountKey(_)
        | Reply::AccountUploads(_)
        | Reply::AccountPool(_)
        | Reply::PoolUploads(_)
        | Reply::LeafKeys(_)
        | Reply::Hearing(_)
        | Reply::Reached(_)
        | Reply::Place(_)
        | Reply::Renamed(_)
        | Reply::KeptAs(_)
        | Reply::Hears(_)
        | Reply::Hearers(_)
        | Reply::Members(_)
        | Reply::Nameable(_)
        | Reply::Reports(_)
        | Reply::NewReports(_)
        | Reply::KeptDrafts(_)
        | Reply::Linking(_)
        | Reply::OldSeats { .. }
        | Reply::Refused(_)
        | Reply::ThreadLinks(_)
        | Reply::Speakers(_)
        | Reply::Started(_)
        | Reply::Reread { .. }
        | Reply::Words(_)
        | Reply::Drawn(_)
        | Reply::Unread(_) => vec![],
    }
}

fn mark_reacted(ctx: &QueryCtx, viewer: &[Principal], row: &mut MsgRow) {
    for reaction in &mut row.reactions {
        reaction.reacted_by_me = viewer.iter().any(|principal| {
            let key = (
                crate::state::seq_key(&row.root_key),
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
    reader: &Reader,
    root_key: &str,
    roots: Vec<u64>,
) -> Result<Vec<(u64, Vec<MsgRow>)>, Error> {
    let every = PageRequest::every();
    roots
        .into_iter()
        .map(|root| {
            let thread = REPLIES.range_of(ctx, &(crate::state::seq_key(root_key), root), &every)?;
            let at = thread
                .items
                .into_iter()
                .map(|(channel, _, seq)| (channel, seq));
            let mut answered: Vec<MsgRow> = Vec::new();
            let rows = crate::blocked::shown(ctx, reader, messages(ctx, at)?, |row| row)?;
            for row in rows {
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
        let row = crate::blocked::shown_row(ctx, reader, row)?;
        rows.push((key, (source, row)));
    }
    Ok(listing.reply(rows))
}

pub(crate) fn parts(
    ctx: &QueryCtx,
    root_key: &str,
    page: &PageRequest,
) -> Result<PageResponse<crate::PartHead>, Error> {
    let heads = crate::state::PART_HEADS.range_of(ctx, &root_key.to_owned(), page)?;
    let items = (heads.items.into_iter())
        .filter_map(|((_, anchor), (count, head))| {
            let anchor = crate::address::anchor_of(&anchor)?;
            Some(crate::PartHead {
                anchor,
                count,
                head,
            })
        })
        .collect();
    Ok(PageResponse {
        height: heads.height,
        items,
        next: heads.next,
    })
}

pub(crate) fn part_heads(
    ctx: &QueryCtx,
    root_key: &str,
    parts: &[Vec<crate::Part>],
    page: &PageRequest,
) -> Result<PageResponse<crate::PartHead>, Error> {
    let scope = PageRequest::scope_of(&(root_key, parts));
    let asked = page.listing(ctx, scope)?.slice(parts)?;
    let mut items = Vec::new();
    for anchor in asked.items {
        let key = (root_key.to_owned(), crate::address::anchor_key(&anchor));
        if let Some((count, head)) = crate::state::PART_HEADS.get(ctx, &key)? {
            items.push(crate::PartHead {
                anchor,
                count,
                head,
            });
        }
    }
    Ok(PageResponse {
        height: asked.height,
        items,
        next: asked.next,
    })
}
