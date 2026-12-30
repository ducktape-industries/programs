//! What the agents' tools that read a conversation show: a page of its messages, a thread, or what a
//! search finds, each as the JSON the tool answers. Every row is read as `answer` reads it for the
//! same reader.
use ::program::{Error, QueryCtx, invalid, unexpected_reply};
use conversations_contract::tool::{MessagesArgs, SearchArgs, ThreadArgs, ToolQuery};
use conversations_contract::{around_matches, search_terms, sentences_holding, text_search_after};
use heard_text::text_read_alone;
use serde_json::{Value, json};
use store::PageRequest;
use tool_answers::{LISTED, Names, limited, listed_page, next, page, principal_named};

use crate::names::Names as ProgramNames;
use crate::program::answer as asked;
use crate::reader::Reader;
use crate::{Address, MsgRow, PROGRAM, Query, Reaction, Reply, Resource, SomeReactors};

// How many who chose an emoji are named beside it; its count says how many there are.
const REACTORS_NAMED: u64 = 10;
const NEWEST_REPLY_CHARS: usize = 200;
const SEARCH_RESULT_BYTES: usize = 32_768;
const SEARCH_SNIPPET_BYTES: usize = 4096;
const NARROWED_TO: usize = 180;

pub(crate) fn answer(ctx: &QueryCtx, reader: &Reader, tool: ToolQuery) -> Result<Reply, Error> {
    let (answer, found_nothing) = match tool {
        ToolQuery::Messages(args) => (messages(ctx, reader, args)?, false),
        ToolQuery::Thread(args) => (thread(ctx, reader, args)?, false),
        ToolQuery::Search(args) => search(ctx, reader, args)?,
    };
    Ok(Reply::Tool {
        json: answer.to_string(),
        found_nothing,
    })
}

fn messages(ctx: &QueryCtx, reader: &Reader, args: MessagesArgs) -> Result<Value, Error> {
    let roots = Query::Roots {
        at: Address::of(args.resource),
        viewer: Vec::new(),
        page: limited(&args.cursor, args.limit)?,
    };
    let rows = match asked(ctx, reader, roots)? {
        Reply::Roots(rows) => rows,
        other => return Err(unexpected_reply(PROGRAM, "Roots", &other)),
    };
    let mut messages = listed(ctx, reader, &rows.items)?;
    for (message, row) in messages.iter_mut().zip(&rows.items) {
        if let Some(newest) = newest_reply(ctx, reader, row)? {
            message["newest_reply"] = newest;
        }
    }
    Ok(json!({ "messages": messages, "next": next(&rows.next) }))
}

fn thread(ctx: &QueryCtx, reader: &Reader, args: ThreadArgs) -> Result<Value, Error> {
    let thread = Query::Thread {
        resource: args.resource,
        root_seq: args.root,
        viewer: Vec::new(),
        page: page(&args.cursor)?,
    };
    match asked(ctx, reader, thread)? {
        Reply::Thread { root, replies } => Ok(json!({
            "root": listed(ctx, reader, root.as_slice())?.pop(),
            "replies": listed(ctx, reader, &replies.items)?,
            "next": next(&replies.next),
        })),
        other => Err(unexpected_reply(PROGRAM, "Thread", &other)),
    }
}

fn message(ctx: &QueryCtx, names: &Names, reactors: &[SomeReactors], row: &MsgRow) -> Value {
    let by = |emoji: &str| -> Vec<Value> {
        (reactors.iter())
            .filter(|some| some.seq == row.seq && some.emoji == emoji)
            .flat_map(|some| &some.by)
            .map(|who| names.said(who))
            .collect()
    };
    let reactions: Vec<Value> = (row.reactions.iter())
        .map(|reaction| {
            let Reaction { emoji, count, .. } = reaction;
            json!({ "emoji": emoji, "count": count, "by": by(emoji) })
        })
        .collect();
    json!({
        "seq": row.seq,
        "author": names.said(&row.author),
        "time": row.time,
        "text": text_read_alone(ctx, &row.blocks),
        "reply_to": row.thread,
        "replies": row.reply_count,
        "reactions": reactions,
        "edited": row.edited,
        "deleted": row.deleted,
    })
}

fn listed(ctx: &QueryCtx, reader: &Reader, rows: &[MsgRow]) -> Result<Vec<Value>, Error> {
    let reactors = reactors(ctx, reader, rows)?;
    let authors = rows.iter().map(|row| &row.author);
    let who_reacted = reactors.iter().flat_map(|some| &some.by);
    let names = Names::of(ctx, authors.chain(who_reacted));
    let shown = rows
        .iter()
        .map(|row| message(ctx, &names, &reactors, row))
        .collect();
    Ok(shown)
}

fn reactors(ctx: &QueryCtx, reader: &Reader, rows: &[MsgRow]) -> Result<Vec<SomeReactors>, Error> {
    let reacted = || rows.iter().filter(|row| !row.reactions.is_empty());
    let Some(resource) = reacted().find_map(|row| Resource::of_key(&row.root_key)) else {
        return Ok(Vec::new());
    };
    let some = Query::SomeReactors {
        resource,
        seqs: reacted().map(|row| row.seq).collect(),
        each: REACTORS_NAMED,
    };
    match asked(ctx, reader, some)? {
        Reply::SomeReactors(some) => Ok(some),
        other => Err(unexpected_reply(PROGRAM, "SomeReactors", &other)),
    }
}

// A count of replies says that there is a thread, not that its last word is a question to the reader.
fn newest_reply(ctx: &QueryCtx, reader: &Reader, row: &MsgRow) -> Result<Option<Value>, Error> {
    let resource = Resource::of_key(&row.root_key).filter(|_| row.reply_count > 0);
    let Some(resource) = resource else {
        return Ok(None);
    };
    let newest = Query::RepliesBetween {
        resource,
        root_seq: row.seq,
        viewer: Vec::new(),
        from: 0,
        before: None,
        page: PageRequest::first(1),
    };
    let replies = match asked(ctx, reader, newest)? {
        Reply::Thread { replies, .. } => replies,
        other => return Err(unexpected_reply(PROGRAM, "RepliesBetween", &other)),
    };
    let Some(newest) = replies.items.first().filter(|row| !row.deleted) else {
        return Ok(None);
    };
    let text = text_read_alone(ctx, &newest.blocks);
    let mut shown: String = text.chars().take(NEWEST_REPLY_CHARS).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    let author = principal_named(ctx, &newest.author);
    Ok(Some(
        json!({ "seq": newest.seq, "author": author, "text": shown }),
    ))
}

// The page, as long as it stays within `SEARCH_RESULT_BYTES`, and whether the search found nothing.
fn search(ctx: &QueryCtx, reader: &Reader, args: SearchArgs) -> Result<(Value, bool), Error> {
    let limit = args.limit.unwrap_or(LISTED).min(LISTED);
    let page = limited(&args.cursor, Some(limit))?;
    let terms = search_terms(&args.text);
    let of_the_kind = |id: &str| Resource::new(&args.program, &args.kind, id);
    let resource = args.id.as_deref().map(of_the_kind);
    let scope = resource.as_ref().map(Resource::key);
    let search = Query::TextSearch {
        text: args.text.clone(),
        viewer: Vec::new(),
        resource,
        page: page.clone(),
    };
    let rows = match asked(ctx, reader, search)? {
        Reply::TextHits(rows) => rows,
        other => return Err(unexpected_reply(PROGRAM, "TextSearch", &other)),
    };
    let found_nothing = args.cursor.is_none() && rows.items.is_empty();
    let mut hits = Vec::new();
    let mut answer = listed_page("hits", Vec::new(), &rows.next);
    let authors = Names::of(ctx, rows.items.iter().map(|row| &row.author));
    for (at, row) in rows.items.iter().enumerate() {
        let mut found = hit(ctx, row, &terms, args.around)?;
        found["author"] = authors.said(&row.author);
        found[&args.called] = json!(place(ctx, row, &args)?);
        hits.push(found);
        let ends_the_page = at + 1 == rows.items.len();
        let resume = match ends_the_page {
            true => rows.next.clone(),
            false => Some(text_search_after(&args.text, scope.as_deref(), &page, row)?),
        };
        let candidate = json!({ "hits": hits, "next": next(&resume) });
        if candidate.to_string().len() > SEARCH_RESULT_BYTES {
            hits.pop();
            if hits.is_empty() {
                return Err(invalid(format!(
                    "search result metadata exceeds {SEARCH_RESULT_BYTES} bytes; narrow the search terms or {}",
                    args.called
                )));
            }
            break;
        }
        answer = candidate;
    }
    Ok((answer, found_nothing))
}

// a resource of the kind asked for by its id, any other place by its whole key
fn place(ctx: &QueryCtx, row: &MsgRow, args: &SearchArgs) -> Result<String, Error> {
    let is_a_part = crate::address::part_key(&row.root_key).is_some();
    let whole = Resource::of_key(&row.root_key).filter(|_| !is_a_part);
    let of_the_kind = whole.filter(|at| at.program == args.program && at.kind == args.kind);
    if let Some(resource) = of_the_kind {
        return Ok(resource.id);
    }
    let mut key = row.root_key.clone();
    ProgramNames::current(ctx).key(&mut key)?;
    Ok(format!("/{key}"))
}

fn hit(
    ctx: &QueryCtx,
    row: &MsgRow,
    terms: &[String],
    around: Option<u64>,
) -> Result<Value, Error> {
    let text = text_read_alone(ctx, &row.blocks);
    let around = around.map(|bytes| usize::try_from(bytes).unwrap_or(usize::MAX));
    let as_asked = match around {
        Some(bytes) => around_matches(&text, terms, bytes),
        None => sentences_holding(&text, terms),
    };
    let is_cut = json_len(&as_asked) > SEARCH_SNIPPET_BYTES;
    let snippets = match is_cut {
        true => {
            let narrowed = around.unwrap_or(NARROWED_TO).min(NARROWED_TO);
            as_many_as_fit(around_matches(&text, terms, narrowed))
        }
        false => as_asked,
    };
    Ok(json!({
        "seq": row.seq,
        "time": row.time,
        "reply_to": row.thread,
        "snippets": snippets,
        "snippets_truncated": is_cut,
    }))
}

fn json_len(snippets: &[String]) -> usize {
    json!(snippets).to_string().len()
}

// the first excerpts that fit a hit together, the last of them cut by halves until it does
fn as_many_as_fit(excerpts: Vec<String>) -> Vec<String> {
    let mut kept = Vec::new();
    for excerpt in excerpts {
        kept.push(excerpt);
        if json_len(&kept) <= SEARCH_SNIPPET_BYTES {
            continue;
        }
        while json_len(&kept) > SEARCH_SNIPPET_BYTES {
            let Some(last) = kept.last_mut() else {
                break;
            };
            let half = last.floor_char_boundary(last.len() / 2);
            last.truncate(half);
            if last.is_empty() {
                kept.pop();
            }
        }
        break;
    }
    kept
}
