//! Tools over `chat`: channels, messages, threads and search read as the agent reads them, and
//! posts and reactions the agent makes as itself. A post lands whole once its call runs (its draft
//! shows the text as it arrives), a reaction once its input is whole.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{BlobId, Error, ExecCtx, Principal, QueryCtx, invalid};
use borsh_json::Interface;
use chat_contract::{ChannelInfo, Query, Reply};
use conversations_contract::{MsgRow, Reaction, Resource, SomeReactors};
use identity_contract::AccountNumber;
use json_render_spec::misfit;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use store::PageRequest;

use super::prefix::prefix;
use super::{
    LISTED, Names, ReadTool, Run, Seat, Show, Tool, Undo, Write, cursor_schema, listed_page, next,
    object, page, unexpected,
};
use crate::network_list::say_elsewhere;
use crate::schema::schema_of;

fn ask(ctx: &QueryCtx, seat: &Seat, query: Query) -> Result<Reply, Error> {
    crate::reading::chat_for(ctx, seat.agent, &query)
}

fn said(
    ctx: &QueryCtx,
    seat: &Seat,
    query: conversations_contract::Query,
) -> Result<conversations_contract::Reply, Error> {
    crate::reading::said_for(ctx, seat.agent, &query)
}

fn agent(seat: &Seat) -> Principal {
    Principal::Account(seat.agent)
}

fn channel(ctx: &QueryCtx, names: &Names, info: &ChannelInfo, member: bool) -> Value {
    json!({
        "id": info.channel.id,
        "name": info.channel.name,
        "owner": names.said(ctx, &info.channel.owner),
        "member": member,
        "members_only": info.channel.members_only(),
        "archived": info.channel.archived,
    })
}

// How many who chose an emoji are named beside it; its count says how many there are.
const REACTORS_NAMED: u64 = 10;
const NEWEST_REPLY_CHARS: usize = 200;

fn message(
    ctx: &QueryCtx,
    seat: &Seat,
    names: &Names,
    reactors: &[SomeReactors],
    row: &MsgRow,
) -> Result<Value, Error> {
    let by = |emoji: &str| -> Vec<Value> {
        (reactors.iter())
            .filter(|some| some.seq == row.seq && some.emoji == emoji)
            .flat_map(|some| &some.by)
            .map(|who| names.said(ctx, who))
            .collect()
    };
    let reactions: Vec<Value> = (row.reactions.iter())
        .map(|reaction| {
            let Reaction { emoji, count, .. } = reaction;
            json!({ "emoji": emoji, "count": count, "by": by(emoji) })
        })
        .collect();
    Ok(json!({
        "seq": row.seq,
        "author": names.said(ctx, &row.author),
        "time": row.time,
        "text": crate::voices::text(ctx, seat.agent, row)?,
        "reply_to": row.thread,
        "replies": row.reply_count,
        "reactions": reactions,
        "edited": row.edited,
        "deleted": row.deleted,
    }))
}

fn listed(ctx: &QueryCtx, seat: &Seat, rows: &[MsgRow]) -> Result<Vec<Value>, Error> {
    let reactors = reactors(ctx, seat, rows)?;
    let authors = rows.iter().map(|row| &row.author);
    let names = Names::of(
        ctx,
        authors.chain(reactors.iter().flat_map(|some| &some.by)),
    );
    rows.iter()
        .map(|row| message(ctx, seat, &names, &reactors, row))
        .collect()
}

fn reactors(ctx: &QueryCtx, seat: &Seat, rows: &[MsgRow]) -> Result<Vec<SomeReactors>, Error> {
    let reacted = || rows.iter().filter(|row| !row.reactions.is_empty());
    let resource = reacted().find_map(|row| Resource::of_key(&row.root_key));
    let Some(resource) = resource else {
        return Ok(Vec::new());
    };
    let asked = conversations_contract::Query::SomeReactors {
        resource,
        seqs: reacted().map(|row| row.seq).collect(),
        each: REACTORS_NAMED,
    };
    match said(ctx, seat, asked)? {
        conversations_contract::Reply::SomeReactors(some) => Ok(some),
        other => Err(unexpected(
            conversations_contract::PROGRAM,
            "SomeReactors",
            &other,
        )),
    }
}

// A count of replies says that there is a thread, not that its last word is a question to the reader.
fn newest_reply(ctx: &QueryCtx, seat: &Seat, row: &MsgRow) -> Result<Option<Value>, Error> {
    let resource = Resource::of_key(&row.root_key).filter(|_| row.reply_count > 0);
    let Some(resource) = resource else {
        return Ok(None);
    };
    let asked = conversations_contract::Query::RepliesBetween {
        resource,
        root_seq: row.seq,
        viewer: Vec::new(),
        from: 0,
        before: None,
        page: PageRequest::first(1),
    };
    let conversations_contract::Reply::Thread { replies, .. } = said(ctx, seat, asked)? else {
        return Ok(None);
    };
    let Some(newest) = replies.items.first().filter(|row| !row.deleted) else {
        return Ok(None);
    };
    let text = crate::voices::text(ctx, seat.agent, newest)?;
    let mut shown: String = text.chars().take(NEWEST_REPLY_CHARS).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    let author = Names::of(ctx, [&newest.author]).said(ctx, &newest.author);
    Ok(Some(
        json!({ "seq": newest.seq, "author": author, "text": shown }),
    ))
}

fn messages(
    ctx: &QueryCtx,
    seat: &Seat,
    rows: &chat_contract::PageResponse<MsgRow>,
) -> Result<Value, Error> {
    let mut messages = listed(ctx, seat, &rows.items)?;
    for (message, row) in messages.iter_mut().zip(&rows.items) {
        if let Some(newest) = newest_reply(ctx, seat, row)? {
            message["newest_reply"] = newest;
        }
    }
    Ok(json!({ "messages": messages, "next": next(&rows.next) }))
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
) -> Result<chat_contract::PageResponse<ChannelInfo>, Error> {
    match ask(ctx, seat, Query::Channels { page })? {
        Reply::Channels(rows) => Ok(rows),
        other => Err(unexpected(chat_contract::PROGRAM, "Channels", &other)),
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
        other => Err(unexpected(chat_contract::PROGRAM, "Seated", &other)),
    }
}

// the rooms chat finds by name, and first the one whose id the name is, as a link to a room holds it
fn named(
    ctx: &ExecCtx,
    seat: &Seat,
    name: &str,
    page: PageRequest,
) -> Result<(Vec<ChannelInfo>, Option<Vec<u8>>), Error> {
    let name = name.trim().trim_start_matches('#');
    let is_first_page = page.after.is_none();
    let starts = name.to_owned();
    let found = match ask(ctx, seat, Query::RoomsNamed { starts, page })? {
        Reply::RoomNames(found) => found,
        other => return Err(unexpected(chat_contract::PROGRAM, "RoomsNamed", &other)),
    };
    let mut ids: Vec<String> = found.items.into_iter().map(|room| room.id).collect();
    if is_first_page && !ids.iter().any(|id| id == name) {
        ids.insert(0, name.to_owned());
    }
    let reader = Some(agent(seat));
    match ask(ctx, seat, Query::RoomsOf { reader, ids })? {
        Reply::RoomsOf(rooms) => {
            let rooms = rooms.into_iter().map(|room| room.info).collect();
            Ok((rooms, found.next))
        }
        other => Err(unexpected(chat_contract::PROGRAM, "RoomsOf", &other)),
    }
}

pub(crate) struct Channels;

impl Tool for Channels {
    const NAME: &'static str = "chat_channels";
    const DOING: &'static str = "reading chat";
    const ICON: &'static str = "messages-square";
    const DESCRIPTION: &'static str = "List the network's chat channels: id, name, owner, whether you (or account) hold a member seat there, and whether only members post. Only the owner and seated members post in a members-only room. The app shows a direct room only to its two seated peers, but what is written there is public on chain, as every message is: never put a secret in a chat message. Only a sealed room hides one: the two people of a direct room or the people of a members-only room seal theirs, and one an agent sits in is never sealed. With name, only the rooms so named; with member, only those where you (or account) hold a seat, or don't.";
    type Args = ChannelsArgs;

    fn schema() -> Value {
        object(
            json!({
                "name": { "type": "string", "description": "only the rooms whose name starts with this or has a word that does, in any case, and the one with this id, like design or engineering; no archived or direct room is found by its name" },
                "account": { "type": "integer", "minimum": 1, "description": "whose seat each channel's member says, like the account you mean to point there; you if omitted" },
                "member": { "type": "boolean", "description": "true: only the rooms where you (or account) hold a member seat; false: only the rooms where not; every room if omitted" },
                "limit": { "type": "integer", "minimum": 1, "description": "at most this many rooms read a page; the normal chat page if omitted" },
                "cursor": cursor_schema(),
            }),
            &[],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: ChannelsArgs) -> Result<Run, Error> {
        let mut asked = page(&args.cursor)?;
        asked.limit = args.limit;
        let (rooms, more) = match &args.name {
            Some(name) => named(ctx, seat, name, asked)?,
            None => {
                let rows = channels(ctx, seat, asked)?;
                (rows.items, rows.next)
            }
        };
        let account = args.account.map_or_else(|| agent(seat), Principal::Account);
        let seats = seated(ctx, seat, account, &rooms)?;
        let names = Names::of(ctx, rooms.iter().map(|info| &info.channel.owner));
        let listed: Vec<Value> = rooms
            .iter()
            .filter_map(|info| {
                let member = seats.contains(&info.channel.id);
                let is_listed = args.member.is_none_or(|asked| asked == member);
                is_listed.then(|| channel(ctx, &names, info, member))
            })
            .collect();
        let is_whole = args.cursor.is_none() && more.is_none();
        let none_so_named = args.name.is_some() && is_whole && rooms.is_empty();
        let mut answer = listed_page("channels", listed, &more);
        if none_so_named {
            say_elsewhere(ctx, chat_contract::PROGRAM, &mut answer);
        }
        Ok(Run::Done(answer))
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
    const DOING: &'static str = "reading chat";
    const ICON: &'static str = "messages-square";
    const DESCRIPTION: &'static str = "Who is in a chat channel: its owner, who posts there seated or not, and a page of its seated members, limit of them (the normal chat page if omitted), and `next` reads on. A direct room's members are its two peers. Only they see it in the app, but its text is public on chain: never put a secret in a chat message. Only a sealed room hides one: the two people of a direct room or the people of a members-only room seal theirs, and one an agent sits in is never sealed.";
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
            other => return Err(unexpected(chat_contract::PROGRAM, "Channel", &other)),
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
            other => return Err(unexpected(chat_contract::PROGRAM, "Members", &other)),
        };
        let seated = rows.items.iter().map(|row| &row.principal);
        let names = Names::of(ctx, seated.clone().chain([&room.channel.owner]));
        let members: Vec<Value> = seated.map(|one| names.said(ctx, one)).collect();
        Ok(Run::Done(json!({
            "owner": names.said(ctx, &room.channel.owner),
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
    const DOING: &'static str = "reading chat";
    const ICON: &'static str = "messages-square";
    const DESCRIPTION: &'static str = "Read a chat channel's messages, newest first, with the count of each one's thread replies and the newest of them, cut short (chat_thread reads them all): the newest limit of them (20 if omitted), and `next` reads the older ones. A reaction names who gave it, the first ten; conversations' ReactorsOf lists everyone.";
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
        let asked = conversations_contract::Query::Roots {
            at: conversations_contract::Address::of(chat_contract::room(&args.channel)),
            viewer: vec![agent(seat)],
            page,
        };
        match said(ctx, seat, asked)? {
            conversations_contract::Reply::Roots(rows) => {
                Ok(Run::Done(messages(ctx, seat, &rows)?))
            }
            other => Err(unexpected(conversations_contract::PROGRAM, "Roots", &other)),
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
    const DOING: &'static str = "reading chat";
    const ICON: &'static str = "messages-square";
    const DESCRIPTION: &'static str = "Read a chat message and the replies in its thread. A reaction names who gave it, the first ten; conversations' ReactorsOf lists everyone.";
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
        let asked = conversations_contract::Query::Thread {
            resource: chat_contract::room(&args.channel),
            root_seq: args.root,
            viewer: vec![agent(seat)],
            page: page(&args.cursor)?,
        };
        match said(ctx, seat, asked)? {
            conversations_contract::Reply::Thread { root, replies } => Ok(Run::Done(json!({
                "root": listed(ctx, seat, root.as_slice())?.pop(),
                "replies": listed(ctx, seat, &replies.items)?,
                "next": next(&replies.next),
            }))),
            other => Err(unexpected(
                conversations_contract::PROGRAM,
                "Thread",
                &other,
            )),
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

fn hit(
    ctx: &QueryCtx,
    seat: &Seat,
    row: &MsgRow,
    terms: &[String],
    around: Option<usize>,
) -> Result<Value, Error> {
    let text = crate::voices::text(ctx, seat.agent, row)?;
    let mut snippets = match around {
        Some(bytes) => conversations_contract::around_matches(&text, terms, bytes),
        None => conversations_contract::sentences_holding(&text, terms),
    };
    let snippets_truncated = json!(&snippets).to_string().len() > SEARCH_SNIPPET_BYTES;
    if snippets_truncated {
        let excerpts =
            conversations_contract::around_matches(&text, terms, around.unwrap_or(180).min(180));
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
    Ok(json!({
        "channel": crate::rooms::room(row),
        "seq": row.seq,
        "author": crate::agents::name_of(ctx, &row.author),
        "time": row.time,
        "reply_to": row.thread,
        "snippets": snippets,
        "snippets_truncated": snippets_truncated,
    }))
}

pub(crate) struct Search;

impl ReadTool for Search {
    const NAME: &'static str = "chat_search";
    const DOING: &'static str = "reading chat";
    const ICON: &'static str = "messages-square";
    const DESCRIPTION: &'static str = "Search chat messages for words, across every channel or in one: each hit's channel, seq, author and time, and matching sentences (with around, bytes around matches instead). At most 20 hits and 32768 UTF-8 bytes of result JSON per call, even with a larger limit; next continues after the last returned hit, and a page may hold no hit and still have next: go on with cursor while next is there. Each hit's snippets are at most 4096 JSON bytes; snippets_truncated marks omitted content, including narrowed context. chat_thread or chat_messages reads the original message at its channel and seq.";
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
        let terms = conversations_contract::search_terms(&args.text);
        let resource = args.channel.as_deref().map(chat_contract::room);
        let scope = resource.as_ref().map(conversations_contract::Resource::key);
        let asked = conversations_contract::Query::TextSearch {
            text: args.text.clone(),
            viewer: vec![agent(seat)],
            resource,
            page: page.clone(),
        };
        let rows = match said(ctx, seat, asked)? {
            conversations_contract::Reply::TextHits(rows) => rows,
            other => {
                return Err(unexpected(
                    conversations_contract::PROGRAM,
                    "TextSearch",
                    &other,
                ));
            }
        };
        let mut hits = Vec::new();
        let mut answer = listed_page("hits", Vec::new(), &rows.next);
        if args.cursor.is_none() & rows.items.is_empty() {
            say_elsewhere(ctx, conversations_contract::PROGRAM, &mut answer);
        }
        for (at, row) in rows.items.iter().enumerate() {
            hits.push(hit(ctx, seat, row, &terms, args.around)?);
            let ends_the_page = at + 1 == rows.items.len();
            let resume = match ends_the_page {
                true => rows.next.clone(),
                false => Some(conversations_contract::text_search_after(
                    &args.text,
                    scope.as_deref(),
                    &page,
                    row,
                )?),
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
struct At {
    resource: conversations_contract::Resource,
    #[serde(default)]
    anchor: Vec<conversations_contract::Part>,
}

impl At {
    fn address(self) -> conversations_contract::Address {
        conversations_contract::Address::at(self.resource, self.anchor)
    }
}

#[derive(Deserialize)]
struct PostInput {
    at: At,
    text: Option<String>,
    reply_to: Option<u64>,
    #[serde(default)]
    citations: Vec<conversations_contract::Citation>,
    #[serde(default)]
    attachments: Vec<AttachmentInput>,
}

#[derive(Deserialize)]
struct AttachmentInput {
    path: String,
    snapshot: Option<String>,
    content_type: String,
}

#[derive(Deserialize)]
#[serde(try_from = "PostInput")]
pub(crate) struct PostArgs {
    at: conversations_contract::Address,
    text: String,
    reply_to: Option<u64>,
    citations: Vec<conversations_contract::Citation>,
    attachments: Vec<AttachmentInput>,
}

impl TryFrom<PostInput> for PostArgs {
    type Error = String;

    fn try_from(input: PostInput) -> Result<Self, String> {
        let Some(text) = input.text else {
            return Err("a post gives text".into());
        };
        Ok(PostArgs {
            at: input.at.address(),
            text,
            reply_to: input.reply_to,
            citations: input.citations,
            attachments: input.attachments,
        })
    }
}

fn shaped(args: &PostArgs) -> Vec<conversations_contract::Block> {
    conversations_contract::citations::normalize(
        &conversations_contract::parse_message(&args.text),
        &args.citations,
    )
}

fn screen_source(block: &conversations_contract::Block) -> Option<&str> {
    match block {
        conversations_contract::Block::Code {
            lang: Some(lang),
            text,
        } if json_render_spec::is_fence(lang) => Some(text),
        _ => None,
    }
}

/// Refuses a post whose screen does not read whole, or asks what the program it names, as
/// `interface_of` reads it, would not take from `author`. Nothing is asked: what its author may not
/// read, a reader may.
fn screens_read(
    blocks: &[conversations_contract::Block],
    author: AccountNumber,
    interface_of: impl Fn(&str) -> Result<Interface, Error>,
) -> Result<(), Error> {
    let mut said = Vec::new();
    let mut interfaces: BTreeMap<String, Result<Interface, Error>> = BTreeMap::new();
    for (index, source) in blocks.iter().filter_map(screen_source).enumerate() {
        let block = format!("{} block {}", json_render_spec::FENCE, index + 1);
        for issue in json_render_spec::check(source) {
            let place = match issue.element.is_empty() {
                true => block.clone(),
                false => format!("{block}, element {}", issue.element),
            };
            said.push(format!("{place}: {}", issue.message));
        }
        let Ok(screen) = json_render_spec::read_whole(source) else {
            continue;
        };
        for (path, question) in &screen.queries {
            let Ok(question) = question else {
                continue;
            };
            let interface = interfaces.entry(question.program.clone());
            let interface = interface.or_insert_with(|| interface_of(&question.program));
            let why = match interface {
                Ok(interface) => misfit(&screen, path, question, interface, Some(author)),
                Err(refusal) => Some(refusal.message.clone()),
            };
            let why = why.map(|why| json_render_spec::queries::named(path, &why));
            said.extend(why.map(|why| format!("{block}: {why}")));
        }
    }
    match said.is_empty() {
        true => Ok(()),
        false => Err(invalid(format!(
            "nothing was posted, since a screen in the text does not read: {}",
            said.join("; ")
        ))),
    }
}

fn text_schema() -> Value {
    let components: Vec<&str> = json_render_spec::CATALOG
        .iter()
        .map(|component| component.name)
        .collect();
    let extended: Vec<String> = json_render_spec::EXTENDED
        .into_iter()
        .filter_map(json_render_spec::component)
        .map(json_render_spec::Component::signature)
        .collect();
    let description = format!(
        "the message, in Markdown. A fenced block whose language is `mermaid` draws as its \
         diagram, here and in a page. One whose language is `{}` holds json-render {} \
         JSON, which readers see drawn as a screen in its place: {{\"root\": \"<key>\", \
         \"elements\": {{\"<key>\": {{\"type\": \"<component>\", \"props\": {{..}}, \
         \"children\": [\"<key>\", ..]}}}}, \"state\": {{..}}}}. Its components: {}. These \
         take props of ours beside json-render's: {} To show present values, put beside `state` \
         \"queries\": {{\"/rows\": {{\"program\": \"<program id>\", \"query\": <as \
         network_query takes it>, \"at\": \"/tasks/items\", \"each\": [{{\"$item\": \
         \"title\"}}, {{\"$item\": \"now\"}}]}}}}: whoever reads the post asks it as \
         themselves, sees what they may read, and sees it change. The key is the path of `state` \
         the answer stands at, read like any other, as {{\"$state\": \"/rows\"}}; `at` is the \
         part of the reply to take, as network_query answers it; `each`, for a list, is what each \
         item becomes, from {{\"$item\": \"<field>\"}}, {{\"$index\": true}} and \
         {{\"$template\": \"${{<field>}}\"}}; and \"$me\" in a query is the reader's own \
         account number. What `state` holds at that path is drawn until the answer comes and is as \
         public as the rest of the post, so leave it out where the value is not yours to publish or \
         the query says \"$me\". An element that reads an answer, and all under it, opens no link \
         and sends no op. A post whose screen does not read whole, names what the catalog lacks, or \
         asks what its program would not take, is refused saying why.",
        json_render_spec::FENCE,
        json_render_spec::VERSION,
        components.join(", "),
        extended.join(" "),
    );
    json!({ "type": "string", "description": description })
}

fn attached(
    ctx: &QueryCtx,
    seat: &Seat,
    files_named: &[AttachmentInput],
) -> Result<Vec<conversations_contract::Block>, Error> {
    let mut blocks = Vec::new();
    for named in files_named {
        let at = files_contract::client::snapshot(&named.snapshot)?;
        let Some(BlobId::Sha256(snapshot)) = super::files::resolved(ctx, seat.agent, at)? else {
            return Err(invalid(format!(
                "{} names no sha256 snapshot of files",
                named.path
            )));
        };
        let at = BlobId::Sha256(snapshot);
        let entry = super::files::stat(ctx, seat.agent, &named.path, Some(&at))?;
        let Some(files_contract::Node::File { size, .. }) = entry.map(|entry| entry.node) else {
            return Err(invalid(format!("no file at {} to attach", named.path)));
        };
        let name = named.path.rsplit('/').next().unwrap_or_default().to_owned();
        let file = conversations_contract::message::Attachment {
            content_type: named.content_type.clone(),
            name,
            path: named.path.clone(),
            size,
            snapshot,
        };
        blocks.push(conversations_contract::Block::Attachment(file));
    }
    Ok(blocks)
}

struct Placed {
    at: conversations_contract::Address,
    reply_to: Option<u64>,
    blocks: Vec<conversations_contract::Block>,
}

pub(crate) fn message_id(thread: u64, call: &str) -> String {
    format!("harness-{thread}-{call}")
}

fn record<T: serde::de::DeserializeOwned>(seat: &Seat) -> Option<T> {
    seat.shown
        .and_then(|shown| serde_json::from_value(shown.clone()).ok())
}

fn standing(ctx: &ExecCtx, seat: &Seat, message_id: String) -> Result<Option<MsgRow>, Error> {
    match said(
        ctx,
        seat,
        conversations_contract::Query::MessageById { message_id },
    )? {
        conversations_contract::Reply::Message(row) => Ok(row.filter(|row| !row.deleted)),
        other => Err(unexpected(
            conversations_contract::PROGRAM,
            "MessageById",
            &other,
        )),
    }
}

fn moved_id(own: &str) -> String {
    format!("{own}-moved")
}

fn post(message_id: String, placed: &Placed) -> Write {
    let op = conversations_contract::Op::Post {
        at: crate::rooms::thread_at(placed.at.clone(), placed.reply_to),
        message_id,
        blocks: placed.blocks.clone(),
        in_timeline: false,
    };
    Write {
        target: conversations_contract::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    }
}

fn edit(row: &MsgRow, placed: &Placed) -> Result<Write, Error> {
    let op = conversations_contract::Op::Edit {
        resource: crate::rooms::address(row)?.resource,
        seq: row.seq,
        blocks: placed.blocks.clone(),
        base_rev: None,
    };
    Ok(Write {
        target: conversations_contract::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    })
}

fn delete(row: &MsgRow) -> Result<Write, Error> {
    let op = conversations_contract::Op::Delete {
        resource: crate::rooms::address(row)?.resource,
        seq: row.seq,
    };
    Ok(Write {
        target: conversations_contract::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    })
}

// the message id a call's message stands under and the writes that make it say what placed says,
// none when it already does
fn placing(ctx: &ExecCtx, seat: &Seat, placed: &Placed) -> Result<(String, Vec<Write>), Error> {
    let own = message_id(seat.thread, seat.call);
    let Some(row) = standing(ctx, seat, own.clone())? else {
        return Ok((own.clone(), vec![post(own, placed)]));
    };
    let same_place =
        crate::rooms::room(&row) == crate::rooms::of(&placed.at) && row.thread == placed.reply_to;
    let same_blocks = row.blocks == placed.blocks;
    match (same_place, same_blocks) {
        (true, true) => Ok((own, Vec::new())),
        (true, false) => Ok((own, vec![edit(&row, placed)?])),
        (false, _) => {
            let moved = moved_id(&own);
            Ok((moved.clone(), vec![delete(&row)?, post(moved, placed)]))
        }
    }
}

fn unpost(ctx: &ExecCtx, seat: &Seat) -> Result<Undo, Error> {
    let own = message_id(seat.thread, seat.call);
    let mut writes = Vec::new();
    for id in [moved_id(&own), own] {
        if let Some(row) = standing(ctx, seat, id)? {
            writes.push(delete(&row)?);
        }
    }
    Ok(Undo::Writes(writes))
}

// where a post call's input says it posts, once it says so, and its text so far: under its
// reply_to's thread as soon as reply_to is whole, at the place's foot once the text begins without
// one
pub(crate) fn posting_at(input: &str) -> Option<(crate::Place, String)> {
    let input = prefix(input);
    let at: At = serde_json::from_value(input.settled("at")?.clone()).ok()?;
    let reply_to = input.settled("reply_to").and_then(Value::as_u64);
    let text = input.arriving("text").and_then(Value::as_str);
    if reply_to.is_none() && text.is_none() {
        return None;
    }
    let place = crate::Place::of(at.address(), reply_to);
    Some((place, text.unwrap_or_default().to_owned()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Destination {
    Unsaid,
    At(crate::Place),
    Nowhere,
}

pub(crate) fn destination(input: &str) -> Destination {
    let input = prefix(input);
    let text_began = input.arriving("text").is_some();
    let Some(at) = input.settled("at") else {
        return match text_began {
            true => Destination::Nowhere,
            false => Destination::Unsaid,
        };
    };
    let Ok(at) = serde_json::from_value::<At>(at.clone()) else {
        return Destination::Nowhere;
    };
    let reply_to = input.settled("reply_to").and_then(Value::as_u64);
    if reply_to.is_none() && !text_began {
        return Destination::Unsaid;
    }
    Destination::At(crate::Place::of(at.address(), reply_to))
}

pub(crate) struct Post;

impl Tool for Post {
    const NAME: &'static str = "post";
    const DOING: &'static str = "posting";
    const ICON: &'static str = "send";
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "Post a message at a conversation's place, or a reply in a message's thread there. It only adds a new message: changing or deleting one, saving one or taking a question on is an op of conversations' own (network_call), done before you say that it is. Only whoever reads that place sees it, so `at` is where the words are for: an answer goes where you were asked, and words for someone else to a room they sit in or your direct room with them (chat create_dm_channel), without `owed`. A thread, or a block's comments on a page, is buried once 5 newer posts were started at the top level since a person last wrote there: a post there is refused, so say it at the top level with the thread's link in the text, which counts as said in that thread. `at` names the place as conversations does: a chat channel is {\"resource\": {\"program\": \"ducktape-industries/chat\", \"kind\": \"room\", \"id\": \"<channel id>\"}}, and any other place (a page, a block of it) is the `post at` its heard message names. Markdown works; `<@N>` mentions account N, and `@name` mentions the one account named so. In a room `@all`, `@everyone` or `@channel` calls every person in it and `@here` those in the app now; no other word calls a group, and `@agents` or `@here` wakes its agents only where a person writes it, so tag each agent you want an answer from. A mention calls that account, and notifies a person, wherever in the prose it stands; inside code it is only text. To write about someone without calling them, as a record or a quote does, write their name without the @. The message is yours, and the place's program allows it where it allows your account. Link a message citation as duck://<network-label>-<salt>/@ducktape-industries/chat/<channel-id>/<seq> (plain or a Markdown target), built from the known network, channel id and seq without a lookup, and code as duck://<network-label>-<salt>/@ducktape-industries/forge/<repo>/blob/<commit>/<path>/L<first>-L<last> with the full commit id. To give a result first and fold its explanation under it, as a report or a discussion does, put the explanation between a `<details>` line and a `</details>` line, with a `<summary>label</summary>` line right after `<details>`: readers see the text above it and the label, and open the rest. A file of files goes under the text as an attachment (attachments: its path, its snapshot or the newest, and its content type). Figures, comparisons, status and charts read better drawn than told: a fenced block in `text` draws as a screen of cards, tables, metrics and graphs, as `text` says. It lands whole once you finish it, and your draft shows where it goes as soon as at and reply_to are given, then its text as you write it, so give at and reply_to before text. A post wakes every agent it tags, and each then owes an answer, so tag only whom you want one from; one that tags no agent hands the turn back to each agent whose tag gave you a turn there, if any did, and to no one else: an agent hears you in a direct room with it too only where you tag it. A call runs as soon as it is written, while the rest of the turn is still being written, so tell the person who asked, where they asked, that you are on it, never that it is done while the call that does it has no answer, before you read anything, put the calls that do the work after it, words they asked you to say elsewhere among them, and post what came of it once it is known. Where the rest waits on someone else, say there what you found so far and whom you wait on before the turn ends. Answer an agent's message once, with the result, when the work is done: only your first post there goes back to that agent untagged. A turn that posts ends with it unless another of its calls brings a result back, so a post alone that promises something leaves it undone.";
    const WRITES: bool = true;
    type Args = PostArgs;

    fn schema() -> Value {
        object(
            json!({
                "at": {
                    "type": "object",
                    "description": "where it posts: a resource and the parts inside it (anchor, empty for the resource's own conversation); a chat channel is {\"resource\": {\"program\": \"ducktape-industries/chat\", \"kind\": \"room\", \"id\": \"<channel id>\"}}",
                    "properties": {
                        "resource": {
                            "type": "object",
                            "properties": {
                                "program": { "type": "string" },
                                "kind": { "type": "string" },
                                "id": { "type": "string" }
                            },
                            "required": ["program", "kind", "id"],
                            "additionalProperties": false
                        },
                        "anchor": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "kind": { "type": "string" },
                                    "id": { "type": "string" }
                                },
                                "required": ["kind", "id"],
                                "additionalProperties": false
                            }
                        }
                    },
                    "required": ["resource"],
                    "additionalProperties": false
                },
                "reply_to": { "type": "integer", "description": "the seq of the message whose thread this replies in; left out where that thread is buried" },
                "text": text_schema(),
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
                "attachments": {
                    "type": "array",
                    "description": "files of files placed under the text, each by its path, the snapshot it is read at (the newest if omitted) and its content type, such as text/html for a design board; harness reads each one's size and names it by its last path segment",
                    "items": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "snapshot": { "type": "string", "description": "a snapshot id (64 hex digits); the newest if omitted" },
                            "content_type": { "type": "string" }
                        },
                        "required": ["path", "content_type"],
                        "additionalProperties": false
                    }
                },
                "owed": crate::owed::schema(),
            }),
            &["at"],
        )
    }

    fn run(ctx: &ExecCtx, seat: &Seat, args: PostArgs) -> Result<Run, Error> {
        let mut blocks = shaped(&args);
        screens_read(&blocks, seat.agent, |program| schema_of(ctx, program))?;
        blocks.extend(attached(ctx, seat, &args.attachments)?);
        let placed = Placed {
            at: args.at,
            reply_to: args.reply_to,
            blocks,
        };
        let (_, writes) = placing(ctx, seat, &placed)?;
        match writes.is_empty() {
            true => Ok(Run::Done(json!({ "ok": true }))),
            false => Ok(Run::Write(writes)),
        }
    }

    fn void(ctx: &ExecCtx, seat: &Seat) -> Result<Undo, Error> {
        unpost(ctx, seat)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ReactArgs {
    channel: String,
    seq: u64,
    emoji: String,
}

fn reaction(args: &ReactArgs, on: bool) -> Write {
    let op = conversations_contract::Op::React {
        resource: chat_contract::room(&args.channel),
        seq: args.seq,
        emoji: args.emoji.clone(),
        on,
    };
    Write {
        target: conversations_contract::PROGRAM.into(),
        payload: abi::encode(&op),
        rollback: false,
    }
}

pub(crate) struct React;

impl Tool for React {
    const NAME: &'static str = "chat_react";
    const DOING: &'static str = "reacting";
    const ICON: &'static str = "face-slightly-smiling";
    const OWN_AFFAIR: bool = true;
    const ANSWER: crate::tools::Answer = crate::tools::Answer::Nil;
    const DESCRIPTION: &'static str = "React to a chat message with one emoji, as yourself: a fully-qualified Unicode emoji, like 👍, or a custom emoji the network holds, written :name: (conversations' Emojis lists them, and its AddEmoji makes one of a picture). Anything else is refused.";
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

    fn run(_: &ExecCtx, seat: &Seat, args: ReactArgs) -> Result<Run, Error> {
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

#[cfg(test)]
mod tests {
    use ::program::schema::interface;

    use super::*;
    use crate::agents::{ANY_NETWORK, CODE_TAIL, chat_at, link_to};

    #[test]
    fn the_post_tool_teaches_chat_and_forge_by_their_contract_ids() {
        let taught = [Post::DESCRIPTION.to_owned(), Post::schema().to_string()];
        let at = serde_json::to_string(&chat::room("<channel id>")).unwrap();
        assert_eq!(chat_at(), format!("{{\"resource\": {at}}}"));
        let chat_link = link_to(ANY_NETWORK, chat::PROGRAM, "<channel-id>/<seq>");
        assert!(Post::DESCRIPTION.contains(&chat_link));
        let code_link = link_to(ANY_NETWORK, forge::PROGRAM, CODE_TAIL);
        assert!(Post::DESCRIPTION.contains(&code_link));
        for text in taught {
            let named = format!("\\\"program\\\": \\\"{}\\\"", chat::PROGRAM);
            let spelled = format!("\"program\": \"{}\"", chat::PROGRAM);
            assert!(text.contains(&named) || text.contains(&spelled), "{text}");
        }
    }

    #[test]
    fn the_post_tool_names_the_json_render_fence_alone_and_every_component_it_may_hold() {
        let taught = Post::schema().to_string();
        assert!(taught.contains("whose language is `json-render` holds"));
        let mut words = taught.split(|letter: char| !letter.is_alphanumeric());
        assert!(!words.any(|word| word == "spec"), "{taught}");
        for component in json_render_spec::CATALOG {
            assert!(taught.contains(component.name), "{}", component.name);
        }
        let text = text_schema();
        let said = text["description"].as_str().unwrap();
        for name in json_render_spec::EXTENDED {
            let signature = json_render_spec::component(name).unwrap().signature();
            assert!(said.contains(&signature), "{name}");
        }
    }

    fn refusal(text: &str) -> Option<String> {
        let blocks = conversations::parse_message(text);
        let section = borsh::to_vec(&interface::<chat::Chat>()).unwrap();
        let read = screens_read(&blocks, 7, |program| match program == chat::PROGRAM {
            true => Ok(Interface::read(&section).unwrap()),
            false => Err(invalid(format!("no program {program} runs"))),
        });
        read.err().map(|error| error.message)
    }

    #[test]
    fn a_post_that_asks_is_refused_where_its_program_would_not_take_it() {
        let asking = |question: Value| {
            let screen = json!({
                "root": "t",
                "elements": {"t": {"type": "Text", "props": {"text": {"$state": "/name"}}}},
                "queries": {"/name": question},
            });
            refusal(&format!("```json-render\n{screen}\n```\n"))
        };
        let channel = json!({"channel": {"channel_id": "general"}});
        let name = "/channel/channel/name";
        let good = json!({"program": chat::PROGRAM, "query": channel, "at": name});
        assert_eq!(asking(good), None);
        let begins = |question: Value, why: &str| {
            let said = asking(question);
            let named = format!("json-render block 1: queries /name: {why}");
            assert!(
                said.as_ref().is_some_and(|said| said.contains(&named)),
                "{said:?}"
            );
        };
        let nowhere = json!({"program": "nowhere", "query": channel});
        begins(nowhere, "no program nowhere runs");
        let no_query = json!({"program": chat::PROGRAM, "query": {"chanel": {}}});
        begins(no_query, "at query: there is no variant named chanel");
        let no_field = json!({"program": chat::PROGRAM, "query": channel, "at": "/channel/nome"});
        begins(no_field, "at reply.channel");
    }

    #[test]
    fn a_post_whose_screen_does_not_read_is_refused_saying_why() {
        let unknown = concat!(
            "This week:\n\n```json-render\n",
            "{\"root\":\"a\",\"elements\":{\"a\":{\"type\":\"Marquee\",\"props\":{}}}}\n```\n",
        );
        let marquee = "json-render block 1, element a: Marquee is not a component of the catalog";
        assert!(refusal(unknown).is_some_and(|said| said.contains(marquee)));
        let under_its_earlier_name = unknown.replace("```json-render", "```spec");
        assert_eq!(refusal(&under_its_earlier_name), refusal(unknown));
        let cut = "```json-render\n{\"root\":\"a\",\"elements\":{\n```\n";
        let not_whole = "json-render block 1: the JSON is not whole";
        assert!(refusal(cut).is_some_and(|said| said.contains(not_whole)));
        let drawn = concat!(
            "```json-render\n{\"root\":\"t\",\"elements\":{\"t\":",
            "{\"type\":\"Text\",\"props\":{\"text\":\"hi\"}}}}\n```\n",
        );
        assert_eq!(refusal(drawn), None);
        assert_eq!(refusal("```json\n{\"root\":\n```\n"), None);
    }
}
