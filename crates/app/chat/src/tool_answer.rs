//! The chat_* tools, whose tool files come with chat's code: the rooms and who sits in them are read
//! here, and what is said in one is conversations', which those tool files ask by the room's resource.
use std::collections::BTreeSet;

use ::program::{Error, Principal, QueryCtx, invalid, unexpected_reply};
use chat_contract::tool::{ChannelsArgs, MembersArgs, ToolQuery};
use serde_json::{Value, json};
use store::PageRequest;
use tool_answers::{Names, listed_page, next, page};

use crate::program::answer as asked;
use crate::reader::Reader;
use crate::{ChannelInfo, PROGRAM, Query, Reply};

pub const FILES: [(&str, &str); 6] = [
    ("chat_channels", include_str!("../tools/chat_channels.toml")),
    ("chat_members", include_str!("../tools/chat_members.toml")),
    ("chat_messages", include_str!("../tools/chat_messages.toml")),
    ("chat_thread", include_str!("../tools/chat_thread.toml")),
    ("chat_search", include_str!("../tools/chat_search.toml")),
    ("chat_react", include_str!("../tools/chat_react.toml")),
];

pub(crate) fn answer(ctx: &QueryCtx, reader: &Reader, tool: ToolQuery) -> Result<Reply, Error> {
    let (answer, found_nothing) = match tool {
        ToolQuery::Channels(args) => channels(ctx, reader, args)?,
        ToolQuery::Members(args) => (members(ctx, reader, args)?, false),
    };
    Ok(Reply::Tool {
        json: answer.to_string(),
        found_nothing,
    })
}

fn paged(cursor: &Option<String>, limit: Option<u64>) -> Result<PageRequest, Error> {
    Ok(PageRequest {
        limit,
        ..page(cursor)?
    })
}

fn channels(ctx: &QueryCtx, reader: &Reader, args: ChannelsArgs) -> Result<(Value, bool), Error> {
    let page = paged(&args.cursor, args.limit)?;
    let (rooms, more) = match &args.name {
        Some(name) => named(ctx, reader, name, page)?,
        None => match asked(ctx, reader, Query::Channels { page })? {
            Reply::Channels(rows) => (rows.items, rows.next),
            other => return Err(unexpected_reply(PROGRAM, "Channels", &other)),
        },
    };
    let whose = match args.account {
        Some(account) => Some(Principal::Account(account)),
        None => reader.account(ctx)?,
    };
    let seats = match whose {
        Some(whose) => seated(ctx, reader, whose, &rooms)?,
        None => BTreeSet::new(),
    };
    let names = Names::of(ctx, rooms.iter().map(|info| &info.channel.owner));
    let ids: Vec<String> = rooms.iter().map(|info| info.channel.id.clone()).collect();
    let spoken = crate::things::spoken_at(ctx, &ids)?;
    let listed: Vec<Value> = rooms
        .iter()
        .filter_map(|info| {
            let member = seats.contains(&info.channel.id);
            let is_listed = args.member.is_none_or(|asked| asked == member);
            is_listed.then(|| room(&names, info, member, spoken.get(&info.channel.id)))
        })
        .collect();
    let is_whole = args.cursor.is_none() && more.is_none();
    let none_so_named = args.name.is_some() && is_whole && rooms.is_empty();
    Ok((listed_page("channels", listed, &more), none_so_named))
}

fn room(names: &Names, info: &ChannelInfo, member: bool, spoken_at: Option<&u64>) -> Value {
    json!({
        "id": info.channel.id,
        "name": info.channel.name,
        "owner": names.said(&info.channel.owner),
        "member": member,
        "members_only": info.channel.members_only(),
        "archived": info.channel.archived,
        "last_said": spoken_at.map(|time| tool_answers::utc(*time)),
    })
}

fn seated(
    ctx: &QueryCtx,
    reader: &Reader,
    principal: Principal,
    rooms: &[ChannelInfo],
) -> Result<BTreeSet<String>, Error> {
    let seated = Query::Seated {
        principal,
        channel_ids: rooms.iter().map(|info| info.channel.id.clone()).collect(),
    };
    match asked(ctx, reader, seated)? {
        Reply::Seated(ids) => Ok(ids.into_iter().collect()),
        other => Err(unexpected_reply(PROGRAM, "Seated", &other)),
    }
}

// the rooms found by name, and first the one whose id the name is, as a link to a room holds it
fn named(
    ctx: &QueryCtx,
    reader: &Reader,
    name: &str,
    page: PageRequest,
) -> Result<(Vec<ChannelInfo>, Option<Vec<u8>>), Error> {
    let name = name.trim().trim_start_matches('#');
    let is_first_page = page.after.is_none();
    let starts = name.to_owned();
    let found = match asked(ctx, reader, Query::RoomsNamed { starts, page })? {
        Reply::RoomNames(found) => found,
        other => return Err(unexpected_reply(PROGRAM, "RoomsNamed", &other)),
    };
    let mut ids: Vec<String> = found.items.into_iter().map(|room| room.id).collect();
    if is_first_page && !ids.iter().any(|id| id == name) {
        ids.insert(0, name.to_owned());
    }
    let rooms = Query::RoomsOf {
        reader: reader.account(ctx)?,
        ids,
    };
    match asked(ctx, reader, rooms)? {
        Reply::RoomsOf(rooms) => {
            let rooms = rooms.into_iter().map(|room| room.info).collect();
            Ok((rooms, found.next))
        }
        other => Err(unexpected_reply(PROGRAM, "RoomsOf", &other)),
    }
}

fn members(ctx: &QueryCtx, reader: &Reader, args: MembersArgs) -> Result<Value, Error> {
    let room = Query::Channel {
        channel_id: args.channel.clone(),
    };
    let room = match asked(ctx, reader, room)? {
        Reply::Channel(room) => room,
        other => return Err(unexpected_reply(PROGRAM, "Channel", &other)),
    };
    let room = room.ok_or_else(|| invalid(format!("no channel {}", args.channel)))?;
    let members = Query::Members {
        channel_id: args.channel,
        page: paged(&args.cursor, args.limit)?,
    };
    let rows = match asked(ctx, reader, members)? {
        Reply::Members(rows) => rows,
        other => return Err(unexpected_reply(PROGRAM, "Members", &other)),
    };
    let seated = rows.items.iter().map(|row| &row.principal);
    let names = Names::of(ctx, seated.clone().chain([&room.channel.owner]));
    let members: Vec<Value> = seated.map(|one| names.said(one)).collect();
    Ok(json!({
        "owner": names.said(&room.channel.owner),
        "members": members,
        "next": next(&rows.next),
    }))
}
