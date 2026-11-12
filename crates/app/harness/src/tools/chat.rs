//! Tools over `chat`: channels, messages, threads and search read as the agent reads them, and
//! posts and reactions the agent makes as itself. A post lands whole once its call runs (its draft
//! shows the text as it arrives), a reaction once its input is whole.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, Principal, QueryCtx};
use abi::role::identity::{AccountNumber, Kind};
use chat::{ChannelInfo, MsgRow, Query, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use store::PageRequest;

use super::prefix::prefix;
use super::{
    LISTED, ReadTool, Run, Seat, Show, Tool, Undo, Write, cursor_schema, next, object, page,
    principal, unexpected,
};

fn ask(ctx: &QueryCtx, seat: &Seat, query: Query) -> Result<Reply, Error> {
    crate::reading::chat_for(ctx, seat.agent, &query)
}

fn agent(seat: &Seat) -> Principal {
    Principal::Account(seat.agent)
}

fn channel(ctx: &QueryCtx, info: &ChannelInfo, member: bool) -> Value {
    json!({
        "id": info.channel.id,
        "name": info.channel.name,
        "owner": principal(ctx, &info.channel.owner),
        "member": member,
        "members_only": info.channel.members_only(),
        "archived": info.channel.archived,
        "newest_seq": info.head_seq,
    })
}

fn message(ctx: &QueryCtx, row: &MsgRow) -> Value {
    let reactions: Vec<Value> = row
        .reactions
        .iter()
        .map(|reaction| json!({ "emoji": reaction.emoji, "count": reaction.count }))
        .collect();
    json!({
        "seq": row.seq,
        "author": principal(ctx, &row.author),
        "time": row.time,
        "text": row.text,
        "reply_to": row.thread,
        "replies": row.reply_count,
        "reactions": reactions,
        "edited": row.edited,
        "deleted": row.deleted,
    })
}

fn messages(ctx: &QueryCtx, rows: &chat::PageResponse<MsgRow>) -> Value {
    json!({
        "messages": rows.items.iter().map(|row| message(ctx, row)).collect::<Vec<_>>(),
        "next": next(&rows.next),
    })
}

fn channel_schema() -> Value {
    json!({ "type": "string", "description": "a channel id, as chat_channels lists them" })
}

#[derive(Deserialize)]
pub(crate) struct ChannelsArgs {
    name: Option<String>,
    account: Option<AccountNumber>,
    member: Option<bool>,
    cursor: Option<String>,
    limit: Option<u64>,
}

fn channels(
    ctx: &ExecCtx,
    seat: &Seat,
    page: PageRequest,
) -> Result<chat::PageResponse<ChannelInfo>, Error> {
    match ask(ctx, seat, Query::Channels { page })? {
        Reply::Channels(rows) => Ok(rows),
        other => Err(unexpected(chat::PROGRAM, "Channels", &other)),
    }
}

fn seated(
    ctx: &ExecCtx,
    seat: &Seat,
    principal: Principal,
    rows: &[ChannelInfo],
) -> Result<BTreeSet<String>, Error> {
    let channel_ids = rows.iter().map(|info| info.channel.id.clone()).collect();
    let asked = Query::Seated {
        principal,
        channel_ids,
    };
    match ask(ctx, seat, asked)? {
        Reply::Seated(ids) => Ok(ids.into_iter().collect()),
        other => Err(unexpected(chat::PROGRAM, "Seated", &other)),
    }
}

fn named(info: &ChannelInfo, wanted: &str) -> bool {
    info.channel.name.to_lowercase().contains(wanted)
        || info.channel.id.to_lowercase().contains(wanted)
}

pub(crate) struct Channels;

impl Tool for Channels {
    const NAME: &'static str = "chat_channels";
    const DESCRIPTION: &'static str = "List the network's chat channels: id, name, owner, whether you (or account) hold a member seat there, whether only members post, and the newest message's seq. Only the owner and seated members post in a members-only room. The app shows a direct room only to its two seated peers, but what is written there is public on chain, as every message is: never put a secret in a chat message. Only a sealed room hides one, and only two people seal a room. With name, filter each page to channels whose name or id holds it; with member, to the rooms where you (or account) hold a seat, or don't. A page can be empty with a next cursor.";
    type Args = ChannelsArgs;

    fn schema() -> Value {
        object(
            json!({
                "name": { "type": "string", "description": "only the channels whose name or id holds this text, in any case, like j-071 or engineering" },
                "account": { "type": "integer", "minimum": 1, "description": "whose seat each channel's member says, like the account you mean to point there; you if omitted" },
                "member": { "type": "boolean", "description": "true: only the rooms where you (or account) hold a member seat; false: only the rooms where not; every room if omitted" },
                "limit": { "type": "integer", "minimum": 1, "description": "at most this many channels examined per page; the normal chat page if omitted" },
                "cursor": cursor_schema(),
            }),
            &[],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ChannelsArgs) -> Result<Run, Error> {
        let mut asked = page(&args.cursor)?;
        asked.limit = args.limit;
        let rows = channels(ctx, seat, asked)?;
        let account = args.account.map_or_else(|| agent(seat), Principal::Account);
        let seats = seated(ctx, seat, account, &rows.items)?;
        let wanted = args.name.map(|name| name.to_lowercase());
        let listed: Vec<Value> = rows
            .items
            .iter()
            .filter_map(|info| {
                let member = seats.contains(&info.channel.id);
                let is_named = wanted.as_ref().is_none_or(|name| named(info, name));
                let is_seated_as_asked = args.member.is_none_or(|asked| asked == member);
                let is_listed = is_named && is_seated_as_asked;
                is_listed.then(|| channel(ctx, info, member))
            })
            .collect();
        Ok(Run::Done(json!({
            "channels": listed,
            "next": next(&rows.next),
        })))
    }
}

#[derive(Deserialize)]
pub(crate) struct MembersArgs {
    channel: String,
    limit: Option<u64>,
    cursor: Option<String>,
}

pub(crate) struct Members;

impl Tool for Members {
    const NAME: &'static str = "chat_members";
    const DESCRIPTION: &'static str = "Who is in a chat channel: its owner, who posts there seated or not, and a page of its seated members, limit of them (the normal chat page if omitted), and `next` reads on. A direct room's members are its two peers. Only they see it in the app, but its text is public on chain: never put a secret in a chat message. Only a sealed room hides one, and only two people seal a room.";
    type Args = MembersArgs;

    fn schema() -> Value {
        object(
            json!({
                "channel": channel_schema(),
                "limit": { "type": "integer", "minimum": 1, "description": "at most this many members; the normal chat page if omitted" },
                "cursor": cursor_schema(),
            }),
            &["channel"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: MembersArgs) -> Result<Run, Error> {
        let asked = Query::Channel {
            channel_id: args.channel.clone(),
        };
        let room = match ask(ctx, seat, asked)? {
            Reply::Channel(room) => room,
            other => return Err(unexpected(chat::PROGRAM, "Channel", &other)),
        };
        let Some(room) = room else {
            return Err(::program::invalid(format!("no channel {}", args.channel)));
        };
        let mut page = page(&args.cursor)?;
        page.limit = args.limit;
        let asked = Query::Members {
            channel_id: args.channel,
            page,
        };
        let rows = match ask(ctx, seat, asked)? {
            Reply::Members(rows) => rows,
            other => return Err(unexpected(chat::PROGRAM, "Members", &other)),
        };
        let members: Vec<Value> = rows
            .items
            .iter()
            .map(|row| principal(ctx, &row.principal))
            .collect();
        Ok(Run::Done(json!({
            "owner": principal(ctx, &room.channel.owner),
            "members": members,
            "next": next(&rows.next),
        })))
    }
}

#[derive(Deserialize)]
pub(crate) struct MessagesArgs {
    channel: String,
    limit: Option<u64>,
    cursor: Option<String>,
}

pub(crate) struct Messages;

impl Tool for Messages {
    const NAME: &'static str = "chat_messages";
    const DESCRIPTION: &'static str = "Read a chat channel's messages, newest first, without their thread replies (chat_thread reads those): the newest limit of them (20 if omitted), and `next` reads the older ones.";
    type Args = MessagesArgs;

    fn schema() -> Value {
        object(
            json!({
                "channel": channel_schema(),
                "limit": { "type": "integer", "minimum": 1, "description": "at most this many messages, the newest; 20 if omitted" },
                "cursor": cursor_schema(),
            }),
            &["channel"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: MessagesArgs) -> Result<Run, Error> {
        let limit = args.limit.unwrap_or(LISTED);
        if limit == 0 {
            return Err(::program::invalid("a limit is a number of messages from 1"));
        }
        let mut page = page(&args.cursor)?;
        page.limit = Some(limit);
        let asked = Query::Roots {
            channel_id: args.channel,
            viewer: vec![agent(seat)],
            page,
        };
        match ask(ctx, seat, asked)? {
            Reply::Roots(rows) => Ok(Run::Done(messages(ctx, &rows))),
            other => Err(unexpected(chat::PROGRAM, "Roots", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct ThreadArgs {
    channel: String,
    root: u64,
    cursor: Option<String>,
}

pub(crate) struct Thread;

impl Tool for Thread {
    const NAME: &'static str = "chat_thread";
    const DESCRIPTION: &'static str = "Read a chat message and the replies in its thread.";
    type Args = ThreadArgs;

    fn schema() -> Value {
        object(
            json!({
                "channel": channel_schema(),
                "root": { "type": "integer", "description": "the seq of the message that opened the thread" },
                "cursor": cursor_schema(),
            }),
            &["channel", "root"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ThreadArgs) -> Result<Run, Error> {
        let asked = Query::Thread {
            channel_id: args.channel,
            root_seq: args.root,
            viewer: vec![agent(seat)],
            page: page(&args.cursor)?,
        };
        match ask(ctx, seat, asked)? {
            Reply::Thread { root, replies } => Ok(Run::Done(json!({
                "root": root.as_ref().map(|row| message(ctx, row)),
                "replies": replies.items.iter().map(|row| message(ctx, row)).collect::<Vec<_>>(),
                "next": next(&replies.next),
            }))),
            other => Err(unexpected(chat::PROGRAM, "Thread", &other)),
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct SearchArgs {
    text: String,
    channel: Option<String>,
    limit: Option<u64>,
    around: Option<usize>,
    cursor: Option<String>,
}

const SEARCH_RESULT_BYTES: usize = 32_768;
const SEARCH_SNIPPET_BYTES: usize = 4096;

fn hit(ctx: &QueryCtx, row: &MsgRow, terms: &[String], around: Option<usize>) -> Value {
    let mut snippets = match around {
        Some(bytes) => chat::around_matches(&row.text, terms, bytes),
        None => chat::sentences_holding(&row.text, terms),
    };
    let snippets_truncated = json!(&snippets).to_string().len() > SEARCH_SNIPPET_BYTES;
    if snippets_truncated {
        let excerpts = chat::around_matches(&row.text, terms, around.unwrap_or(180).min(180));
        snippets.clear();
        for excerpt in excerpts {
            snippets.push(excerpt);
            if json!(&snippets).to_string().len() > SEARCH_SNIPPET_BYTES {
                while json!(&snippets).to_string().len() > SEARCH_SNIPPET_BYTES {
                    let last = snippets.last_mut().expect("the excerpt just added");
                    let mut end = last.len() / 2;
                    while !last.is_char_boundary(end) {
                        end -= 1;
                    }
                    last.truncate(end);
                    if last.is_empty() {
                        snippets.pop();
                        break;
                    }
                }
                break;
            }
        }
    }
    json!({
        "channel": row.channel_id,
        "seq": row.seq,
        "author": principal(ctx, &row.author),
        "time": row.time,
        "reply_to": row.thread,
        "snippets": snippets,
        "snippets_truncated": snippets_truncated,
    })
}

pub(crate) struct Search;

impl ReadTool for Search {
    const NAME: &'static str = "chat_search";
    const DESCRIPTION: &'static str = "Search chat messages for words, across every channel or in one: each hit's channel, seq, author and time, and matching sentences (with around, bytes around matches instead). At most 20 hits and 32768 UTF-8 bytes of result JSON per call, even with a larger limit; next continues after the last returned hit. Each hit's snippets are at most 4096 JSON bytes; snippets_truncated marks omitted content, including narrowed context. chat_thread or chat_messages reads the original message at its channel and seq.";
    type Args = SearchArgs;

    fn schema() -> Value {
        object(
            json!({
                "text": { "type": "string", "description": "the words to find" },
                "channel": channel_schema(),
                "limit": { "type": "integer", "minimum": 1, "maximum": LISTED, "description": "at most this many matching messages, the newest; 20 if omitted or larger, and fewer when the result byte bound is reached" },
                "around": { "type": "integer", "minimum": 0, "description": "instead of the sentences: this many bytes on each side of each match" },
                "cursor": cursor_schema(),
            }),
            &["text"],
        )
    }

    fn read(ctx: &QueryCtx, seat: &Seat, args: SearchArgs) -> Result<Value, Error> {
        let limit = args.limit.unwrap_or(LISTED).min(LISTED);
        if limit == 0 {
            return Err(::program::invalid(
                "a limit is a number of matching messages from 1",
            ));
        }
        let mut page = page(&args.cursor)?;
        page.limit = Some(limit);
        let terms = chat::search_terms(&args.text);
        let asked = Query::TextSearch {
            text: args.text.clone(),
            viewer: vec![agent(seat)],
            channel_id: args.channel.clone(),
            page,
        };
        let rows = match ask(ctx, seat, asked)? {
            Reply::TextHits(rows) => rows,
            other => return Err(unexpected(chat::PROGRAM, "TextSearch", &other)),
        };
        let mut hits = Vec::new();
        let mut answer = json!({ "hits": [], "next": null });
        for (at, row) in rows.items.iter().enumerate() {
            hits.push(hit(ctx, row, &terms, args.around));
            let ends_the_page = at + 1 == rows.items.len();
            let resume = match ends_the_page {
                true => rows.next.clone(),
                false => Some(chat::text_search_after(
                    &args.text,
                    args.channel.as_deref(),
                    row,
                )),
            };
            let candidate = json!({ "hits": hits, "next": next(&resume) });
            if candidate.to_string().len() > SEARCH_RESULT_BYTES {
                hits.pop();
                if hits.is_empty() {
                    return Err(::program::invalid(
                        "search result metadata exceeds 32768 bytes; narrow the search terms or channel",
                    ));
                }
                break;
            }
            answer = candidate;
        }
        Ok(answer)
    }
}

#[derive(Deserialize)]
struct PostInput {
    channel: String,
    text: Option<String>,
    reply_to: Option<u64>,
    #[serde(default)]
    citations: Vec<chat::Citation>,
    ask: Option<AskInput>,
    #[serde(default)]
    ends: bool,
    #[serde(default)]
    closes_asks: Vec<AskAt>,
}

#[derive(Deserialize)]
#[serde(try_from = "PostInput")]
pub(crate) struct PostArgs {
    channel: String,
    text: String,
    reply_to: Option<u64>,
    citations: Vec<chat::Citation>,
    ask: Option<chat::asking::Ask>,
    ends: bool,
    closes_asks: Vec<AskAt>,
}

impl TryFrom<PostInput> for PostArgs {
    type Error = String;

    fn try_from(input: PostInput) -> Result<Self, String> {
        let ask = input.ask.map(AskInput::checked).transpose()?;
        let says_nothing = input.text.is_none() && ask.is_none();
        if says_nothing {
            return Err("a post gives text, an ask or both".into());
        }
        Ok(PostArgs {
            channel: input.channel,
            text: input.text.unwrap_or_default(),
            reply_to: input.reply_to,
            citations: input.citations,
            ask,
            ends: input.ends,
            closes_asks: input.closes_asks,
        })
    }
}

#[derive(Deserialize)]
struct AskAt {
    channel: String,
    seq: u64,
}

/// How a post goes up.
enum Put {
    /// As an ask to these accounts.
    Ask(Vec<AccountNumber>),
    /// Plain, though it names a person and asks something after its first line.
    QuestionNotFirst,
    /// Plain, though its first line asks a person: the numbered lines under it don't read as options.
    OptionsUnread,
    /// Plain.
    Plain,
}

const UNDIRECTED: &str = "Not posted: it mentions no account (an @name counts only when one account holds that name), so it hands the turn to no one. Tag who answers next (<@N> or @name), give an ask, or set ends: true when this post ends the chain on purpose.";

const QUESTION_NOT_FIRST: &str = "Not posted as an ask: put the question first. A post whose first line is the person's <@N> mention and then one line of question ending in ? goes up as an ask in their open asks.";

const OPTIONS_UNREAD: &str = "Not posted as an ask: the numbered lines right under its question read as its options, and an ask offers 2 to 4 of them numbered from 1. Put a line of other words before a list that isn't options, or give the choices as ask.";

/// What a post's first line makes of it.
enum Head {
    /// Not mentions of a person and then a question.
    NoQuestionToAPerson,
    /// A question to a person whose numbered lines under it don't read as its options.
    OptionsUnread,
    /// An ask: its blocks tagged, and the accounts asked.
    Ask(Vec<chat::Block>, Vec<AccountNumber>),
}

fn mentioned(span: &chat::Span) -> Option<AccountNumber> {
    span.marks.iter().find_map(|mark| match mark {
        chat::Mark::Mention(chat::Principal::Account(number)) => Some(*number),
        _ => None,
    })
}

fn worded(span: &chat::Span) -> bool {
    (span.marks.iter()).all(|mark| matches!(mark, chat::Mark::Bold | chat::Mark::Italic))
}

fn paragraph_spans(blocks: &[chat::Block]) -> impl Iterator<Item = &chat::Span> {
    blocks.iter().flat_map(|block| match block {
        chat::Block::Paragraph(spans) => spans.as_slice(),
        _ => [].as_slice(),
    })
}

fn people_named(ctx: &QueryCtx, blocks: &[chat::Block]) -> Result<BTreeSet<AccountNumber>, Error> {
    let named: BTreeSet<AccountNumber> = paragraph_spans(blocks).filter_map(mentioned).collect();
    let mut people = BTreeSet::new();
    for account in named {
        let profile = crate::agents::profile(ctx, account)?;
        if profile.is_some_and(|profile| matches!(profile.kind, Kind::User)) {
            people.insert(account);
        }
    }
    Ok(people)
}

fn mentions_end(head: &[chat::Span]) -> usize {
    (head.iter())
        .position(|span| mentioned(span).is_none() && !span.text.trim().is_empty())
        .unwrap_or(head.len())
}

fn tagged_as_ask(said: &[chat::Block], people: &BTreeSet<AccountNumber>) -> Head {
    let Some((chat::Block::Paragraph(first), rest)) = said.split_first() else {
        return Head::NoQuestionToAPerson;
    };
    let (head, rest) = match (mentions_end(first) == first.len(), rest.split_first()) {
        (true, Some((chat::Block::Paragraph(question), after))) => {
            let joined = [
                first.as_slice(),
                &[chat::Span::plain(" ")],
                question.as_slice(),
            ];
            (joined.concat(), after)
        }
        _ => (first.clone(), rest),
    };
    let words_at = mentions_end(&head);
    let to: Vec<AccountNumber> = head[..words_at].iter().filter_map(mentioned).collect();
    let words: String = head[words_at..]
        .iter()
        .map(|span| span.text.as_str())
        .collect();
    let puts_it_to_a_person = to.iter().any(|account| people.contains(account));
    let asks_a_person = puts_it_to_a_person && words.trim_end().ends_with('?');
    if !asks_a_person {
        return Head::NoQuestionToAPerson;
    }
    let mut tagged_head = head;
    tagged_head.push(chat::Span::plain(format!(" #{}", chat::asking::TAG)));
    let tagged = [vec![chat::Block::Paragraph(tagged_head)], rest.to_vec()].concat();
    match chat::asking::read(&tagged) {
        Some(ask) => Head::Ask(tagged, ask.to),
        None => Head::OptionsUnread,
    }
}

fn put(said: Vec<chat::Block>, people: &BTreeSet<AccountNumber>) -> (Vec<chat::Block>, Put) {
    if let Some(ask) = chat::asking::read(&said) {
        return (said, Put::Ask(ask.to));
    }
    match tagged_as_ask(&said, people) {
        Head::Ask(tagged, to) => return (tagged, Put::Ask(to)),
        Head::OptionsUnread => return (said, Put::OptionsUnread),
        Head::NoQuestionToAPerson => {}
    }
    let names_a_person =
        (paragraph_spans(&said).filter_map(mentioned)).any(|account| people.contains(&account));
    let asks_something =
        (paragraph_spans(&said).filter(|span| worded(span))).any(|span| span.text.contains('?'));
    let question_not_first = names_a_person && asks_something;
    match question_not_first {
        true => (said, Put::QuestionNotFirst),
        false => (said, Put::Plain),
    }
}

fn shaped(ctx: &QueryCtx, args: &PostArgs) -> Result<(Vec<chat::Block>, Put), Error> {
    let says_only_the_ask = args.ask.is_some() && args.text.trim().is_empty();
    let said = match says_only_the_ask {
        true => Vec::new(),
        false => chat::citations::normalize(&chat::parse_message(&args.text), &args.citations),
    };
    if let Some(ask) = &args.ask {
        let asked = chat::asking::blocks(ask);
        let alone = chat::asking::read(&asked);
        let together = [asked.clone(), said.clone()].concat();
        let reads_as_the_ask = chat::asking::read(&together) == alone;
        let blocks = match reads_as_the_ask {
            true => together,
            false => [asked, vec![chat::Block::Divider], said].concat(),
        };
        return Ok((blocks, Put::Ask(ask.to.clone())));
    }
    let people = people_named(ctx, &said)?;
    Ok(put(said, &people))
}

pub(crate) fn noted(ctx: &QueryCtx, input: &Value) -> Option<String> {
    let args: PostArgs = serde_json::from_value(input.clone()).ok()?;
    let (_, put) = shaped(ctx, &args).ok()?;
    match put {
        Put::Ask(to) => {
            let to: Vec<String> = to.iter().map(|account| format!("<@{account}>")).collect();
            Some(format!(
                "It goes up as an ask to {}: it stays in their open asks until they reply in its thread.",
                to.join(" ")
            ))
        }
        Put::QuestionNotFirst => Some(QUESTION_NOT_FIRST.to_owned()),
        Put::OptionsUnread => Some(OPTIONS_UNREAD.to_owned()),
        Put::Plain => None,
    }
}

struct Placed {
    channel: String,
    reply_to: Option<u64>,
    blocks: Vec<chat::Block>,
}

pub(crate) fn message_id(thread: u64, call: &str) -> String {
    format!("harness-{thread}-{call}")
}

fn record<T: serde::de::DeserializeOwned>(seat: &Seat) -> Option<T> {
    seat.shown
        .and_then(|shown| serde_json::from_value(shown.clone()).ok())
}

fn standing(ctx: &ExecCtx, seat: &Seat, message_id: String) -> Result<Option<MsgRow>, Error> {
    match ask(ctx, seat, Query::MessageById { message_id })? {
        Reply::Message(row) => Ok(row.filter(|row| !row.deleted)),
        other => Err(unexpected(chat::PROGRAM, "MessageById", &other)),
    }
}

fn moved_id(own: &str) -> String {
    format!("{own}-moved")
}

fn post(message_id: String, placed: &Placed) -> Write {
    let op = chat::Op::PostMessage {
        channel_id: placed.channel.clone(),
        message_id,
        blocks: placed.blocks.clone(),
        thread: placed.reply_to,
    };
    Write {
        target: chat::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    }
}

fn edit(row: &MsgRow, placed: &Placed) -> Write {
    let op = chat::Op::EditMessage {
        channel_id: row.channel_id.clone(),
        seq: row.seq,
        blocks: placed.blocks.clone(),
        base_rev: None,
    };
    Write {
        target: chat::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    }
}

fn delete(row: &MsgRow) -> Write {
    let op = chat::Op::DeleteMessage {
        channel_id: row.channel_id.clone(),
        seq: row.seq,
    };
    Write {
        target: chat::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    }
}

fn close_ask(ask: &AskAt) -> Write {
    let op = chat::Op::CloseAsk {
        channel_id: ask.channel.clone(),
        seq: ask.seq,
    };
    Write {
        target: chat::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    }
}

// the message id a call's message stands under and the writes that make it say what placed says,
// none when it already does
fn placing(ctx: &ExecCtx, seat: &Seat, placed: &Placed) -> Result<(String, Vec<Write>), Error> {
    let own = message_id(seat.thread, seat.call);
    let Some(row) = standing(ctx, seat, own.clone())? else {
        return Ok((own.clone(), vec![post(own, placed)]));
    };
    let same_place = row.channel_id == placed.channel && row.thread == placed.reply_to;
    let same_blocks = row.blocks == placed.blocks;
    match (same_place, same_blocks) {
        (true, true) => Ok((own, Vec::new())),
        (true, false) => Ok((own, vec![edit(&row, placed)])),
        (false, _) => {
            let moved = moved_id(&own);
            Ok((moved.clone(), vec![delete(&row), post(moved, placed)]))
        }
    }
}

fn unpost(ctx: &ExecCtx, seat: &Seat) -> Result<Undo, Error> {
    let own = message_id(seat.thread, seat.call);
    let mut writes = Vec::new();
    for id in [moved_id(&own), own] {
        if let Some(row) = standing(ctx, seat, id)? {
            writes.push(delete(&row));
        }
    }
    Ok(Undo::Writes(writes))
}

// where a chat_post call's input says it posts, once it says so, and its text so far: under its
// reply_to's thread as soon as reply_to is whole, at the room's foot once the text begins without
// one
pub(crate) fn posting_at(input: &str) -> Option<(String, Option<u64>, String)> {
    let input = prefix(input);
    let channel = input.settled("channel")?.as_str()?.to_owned();
    let reply_to = input.settled("reply_to").and_then(Value::as_u64);
    let text = input.arriving("text").and_then(Value::as_str);
    if reply_to.is_none() && text.is_none() {
        return None;
    }
    Some((channel, reply_to, text.unwrap_or_default().to_owned()))
}

pub(crate) struct Post;

impl Tool for Post {
    const NAME: &'static str = "chat_post";
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "Post a message to a chat channel, or a reply in a message's thread. Markdown works; `<@N>` mentions account N, and `@name` mentions the one account named so. The message is yours, and chat allows it where it allows your account. Link a message citation as duck://<network-label>-<salt>/chat/<channel-id>/<seq> (plain or a Markdown target), built from the known network, channel id and seq without a lookup, and code as duck://<network-label>-<salt>/forge/<repo>/blob/<commit>/<path>/L<first>-L<last> with the full commit id. To give a result first and fold its explanation under it, as a report or a discussion does, put the explanation between a `<details>` line and a `</details>` line, with a `<summary>label</summary>` line right after `<details>`: readers see the text above it and the label, and open the rest. It lands whole once you finish it, and your draft shows where it goes as soon as channel and reply_to are given, then its text as you write it, so give channel and reply_to before text. A post whose first line is mentions of people (`<@N>`, not agents) and then one line of question ending in ? goes up as an ask: chat lists it in their open asks until they reply in its thread. For a question with choices give ask (to, question, 2 to 4 options, default): the ask comes first and text, if any, follows it, and a reply that is an option's number or label picks it. An ask of yours answered somewhere other than its thread stays open for those it names until the post that records its answer gives it in closes_asks. Every post hands the turn on: it tags who answers next or gives an ask, or it sets ends to end the chain on purpose; a post with none of these is refused.";
    const WRITES: bool = true;
    const READS_FORMING_INPUT: bool = true;
    type Args = PostArgs;

    fn schema() -> Value {
        object(
            json!({
                "channel": channel_schema(),
                "reply_to": { "type": "integer", "description": "the seq of the message whose thread this replies in" },
                "text": { "type": "string" },
                "citations": {
                    "type": "array",
                    "description": "Sources for [^reference] in text. Carry recorded source titles and URLs; a provider turn ID alone is not a URL. Omit unavailable sources or set source to null.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "reference": { "type": "string" },
                            "source": { "anyOf": [
                                { "type": "null" },
                                { "type": "object", "properties": {
                                    "title": { "type": "string" },
                                    "url": { "type": "string" }
                                }, "required": ["title", "url"], "additionalProperties": false }
                            ] }
                        },
                        "required": ["reference"],
                        "additionalProperties": false
                    }
                },
                "ask": ask_schema(),
                "closes_asks": {
                    "type": "array",
                    "description": "asks of yours answered somewhere other than their thread, whose answer this post records: each closes for everyone it names, so it leaves their open asks",
                    "items": {
                        "type": "object",
                        "properties": {
                            "channel": channel_schema(),
                            "seq": { "type": "integer", "description": "the ask's seq" }
                        },
                        "required": ["channel", "seq"],
                        "additionalProperties": false
                    }
                },
                "ends": { "type": "boolean", "description": "true when this post tags no one on purpose and ends the chain; false if omitted, and then a post that tags no one and gives no ask is refused" },
            }),
            &["channel"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: PostArgs) -> Result<Run, Error> {
        let (blocks, put) = shaped(ctx, &args)?;
        let asks = matches!(put, Put::Ask(_));
        let directed = args.ends || asks || chat::names_an_account(ctx, &blocks)?;
        if !directed {
            return Err(::program::wrong_state(UNDIRECTED));
        }
        let placed = Placed {
            channel: args.channel,
            reply_to: args.reply_to,
            blocks,
        };
        let (_, posting) = placing(ctx, seat, &placed)?;
        let closing = args.closes_asks.iter().map(close_ask);
        let writes: Vec<Write> = closing.chain(posting).collect();
        match writes.is_empty() {
            true => Ok(Run::Done(json!({ "ok": true }))),
            false => Ok(Run::Write(writes)),
        }
    }

    fn void(ctx: &ExecCtx, seat: &Seat) -> Result<Undo, Error> {
        unpost(ctx, seat)
    }
}

#[derive(Deserialize)]
struct ChoiceInput {
    label: String,
    detail: Option<String>,
}

#[derive(Deserialize)]
struct AskInput {
    to: Vec<AccountNumber>,
    question: String,
    options: Option<Vec<ChoiceInput>>,
    default: Option<usize>,
}

impl AskInput {
    fn checked(self) -> Result<chat::asking::Ask, String> {
        let options = (self.options.unwrap_or_default().into_iter())
            .map(|choice| chat::asking::Choice {
                label: choice.label,
                detail: choice.detail.unwrap_or_default(),
            })
            .collect();
        let ask = chat::asking::Ask {
            to: self.to,
            question: self.question,
            options,
            default: self.default,
        };
        chat::asking::check(&ask)?;
        Ok(ask)
    }
}

fn ask_schema() -> Value {
    let mut schema = object(
        json!({
            "to": { "type": "array", "items": { "type": "integer" }, "description": "the account numbers asked, at least one" },
            "question": { "type": "string", "description": "the question, one line" },
            "options": {
                "type": "array",
                "description": "none for an open question, else 2 to 4 answers to pick from, each label told apart from the others",
                "items": {
                    "type": "object",
                    "properties": {
                        "label": { "type": "string", "description": "the answer, one line" },
                        "detail": { "type": "string", "description": "what picking it means, one line" }
                    },
                    "required": ["label"],
                    "additionalProperties": false
                }
            },
            "default": { "type": "integer", "description": "the option you go on with unless they pick another, counted from 0" },
        }),
        &["to", "question"],
    );
    schema["description"] = json!(
        "a question put to people, posted first as an ask; a malformed one is refused, never posted"
    );
    schema
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReactArgs {
    channel: String,
    seq: u64,
    emoji: String,
}

fn reaction(args: &ReactArgs, on: bool) -> Write {
    let (channel_id, seq, emoji) = (args.channel.clone(), args.seq, args.emoji.clone());
    let op = match on {
        true => chat::Op::AddReaction {
            channel_id,
            seq,
            emoji,
        },
        false => chat::Op::RemoveReaction {
            channel_id,
            seq,
            emoji,
        },
    };
    Write {
        target: chat::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    }
}

pub(crate) struct React;

impl Tool for React {
    const NAME: &'static str = "chat_react";
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "React to a chat message with one emoji, as yourself: a fully-qualified Unicode emoji, like 👍, or a custom emoji the network holds, written :name: (chat Emojis lists them). Anything else is refused.";
    const WRITES: bool = true;
    const READS_FORMING_INPUT: bool = true;
    type Args = ReactArgs;

    fn schema() -> Value {
        object(
            json!({
                "channel": channel_schema(),
                "seq": { "type": "integer" },
                "emoji": { "type": "string" },
            }),
            &["channel", "seq", "emoji"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ReactArgs) -> Result<Run, Error> {
        if let Err(refused) = crate::unanswered::reacted(ctx, seat.agent, &args.channel, args.seq) {
            let why = crate::calls::refusal(&refused);
            let (seq, channel) = (args.seq, &args.channel);
            let text = format!(
                "reacting to message {seq} in {channel} let go of nothing said there, as reading it failed: {why}"
            );
            crate::calls::notice(ctx, seat.thread, text)?;
        }
        match record::<ReactArgs>(seat) {
            Some(shown) if shown == args => Ok(Run::Done(json!({ "ok": true }))),
            Some(shown) => Ok(Run::Write(vec![
                reaction(&shown, false),
                reaction(&args, true),
            ])),
            None => Ok(Run::Write(vec![reaction(&args, true)])),
        }
    }

    fn show(_: &ExecCtx, seat: &Seat, input: &str) -> Result<Show, Error> {
        let input = prefix(input);
        let settled = |key| input.settled(key).cloned();
        let (Some(channel), Some(seq), Some(emoji)) =
            (settled("channel"), settled("seq"), settled("emoji"))
        else {
            return Ok(Show::Wait);
        };
        let whole = json!({ "channel": channel, "seq": seq, "emoji": emoji });
        let Ok(args) = serde_json::from_value::<ReactArgs>(whole) else {
            return Ok(Show::Wait);
        };
        if seat.shown.is_some() {
            return Ok(Show::Wait);
        }
        Ok(Show::Write {
            writes: vec![reaction(&args, true)],
            shown: json!(args),
        })
    }

    fn void(_: &ExecCtx, seat: &Seat) -> Result<Undo, Error> {
        let writes = record::<ReactArgs>(seat)
            .map(|shown| reaction(&shown, false))
            .into_iter()
            .collect();
        Ok(Undo::Writes(writes))
    }
}
