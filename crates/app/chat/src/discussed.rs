//! What a room's conversation asks of chat, by the trait `resource`: who reads and posts in the room,
//! whom it seats, names and hears, what a chat link names. And what chat does as a write lands in one
//! (`written`): seat its author and whom it mentions, and send the write over the room's link.
use ::program::{Error, ExecCtx, Principal, ProgramId, QueryCtx};
pub(crate) use chat_contract::{ROOM, resource};

use identity_role::{AsksAccount as _, CallsAccount as _, Moderation as _, ReadingAccount as _};
use messaging_trait::News;
use resource_trait::{
    Access, Address, Described, Hearing, Label, Level, Posting, Readers, To, What,
};
use written_trait::{Did, Written};

use crate::state::{CHANNELS, FIRST_ID, MEMBERS};
use identity_role as role;

use crate::{ChannelRow, dm_peers, is_direct, rules};

/// The id chat came under first, which stays in the ids of the messages it names. No rename changes
/// it, so the programs role is asked once.
pub(crate) fn kept(ctx: &ExecCtx) -> Result<ProgramId, Error> {
    if let Some(first) = FIRST_ID.get(ctx)? {
        return Ok(first);
    }
    let now = &ctx.env().program;
    let first = ctx.ids_of(now)?.into_iter().next();
    let first = first.unwrap_or_else(|| now.clone());
    FIRST_ID.put(ctx, &first);
    Ok(first)
}

pub(crate) fn in_room(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    accounts: Vec<role::AccountNumber>,
) -> Vec<role::AccountNumber> {
    if kind != ROOM {
        return Vec::new();
    }
    let seated = |account: &role::AccountNumber| {
        MEMBERS.has(ctx, &(id.to_owned(), Principal::Account(*account)))
    };
    accounts.into_iter().filter(seated).collect()
}

pub(crate) fn nameable(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    accounts: Vec<role::AccountNumber>,
) -> Result<Vec<role::AccountNumber>, Error> {
    if kind != ROOM {
        return Ok(Vec::new());
    }
    let mut named = Vec::new();
    for account in accounts {
        if crate::linked::nameable(ctx, id, account)? {
            named.push(account);
        }
    }
    Ok(named)
}

pub(crate) fn retell(ctx: &ExecCtx, room: &str) {
    messaging_trait::changed(ctx, resource(room), News::Access);
}

pub(crate) fn follow(ctx: &ExecCtx, room: &str, principal: &Principal, following: bool) {
    let Principal::Account(account) = principal else {
        return;
    };
    let news = match following {
        true => News::Joined(*account),
        false => News::Left(*account),
    };
    messaging_trait::changed(ctx, resource(room), news);
}

fn seated(ctx: &QueryCtx, room: &ChannelRow) -> Result<Vec<role::AccountNumber>, Error> {
    let seats = MEMBERS.scan(ctx, MEMBERS.prefix_of(&room.id))?;
    let mut peers: Vec<_> = std::iter::once(&room.owner)
        .chain(seats.iter().map(|((_, principal), _)| principal))
        .filter_map(|principal| match principal {
            Principal::Account(account) => Some(*account),
            _ => None,
        })
        .collect();
    peers.sort();
    peers.dedup();
    Ok(peers)
}

pub(crate) fn is_a_room(ctx: &QueryCtx, kind: &str, id: &str) -> bool {
    kind == ROOM && CHANNELS.has(ctx, &id.to_owned())
}

fn readers(ctx: &QueryCtx, room: &ChannelRow) -> Result<Readers, Error> {
    Ok(match is_direct(&room.id) {
        true => Readers::Peers(seated(ctx, room)?),
        false => Readers::Anyone,
    })
}

fn posting(room: &ChannelRow) -> Posting {
    match (room.archived, room.members_only()) {
        (true, _) => Posting::Closed,
        (false, true) => Posting::Asked,
        (false, false) => Posting::Anyone,
    }
}

/// Chat says what a room hears under its own account, which holds no seat. The room's owner chose to
/// hear it, so that line stands whatever the post policy.
fn is_chat(ctx: &QueryCtx, sender: &Principal) -> Result<bool, Error> {
    let chat = identity_role::account_of(ctx, &ctx.env().program)?;
    Ok(chat.is_some() && sender.account() == chat)
}

pub(crate) fn may_post(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    sender: &Principal,
) -> Result<bool, Error> {
    if !is_a_room(ctx, kind, id) {
        return Ok(false);
    }
    let room = crate::state::channel(ctx, id)?;
    let holds_a_seat = MEMBERS.has(ctx, &(room.id.clone(), sender.clone()));
    let admitted = room.admits(sender, holds_a_seat) || is_chat(ctx, sender)?;
    let writes_to_a_peer = admitted && is_direct(&room.id);
    let Some(author) = sender.account().filter(|_| writes_to_a_peer) else {
        return Ok(admitted);
    };
    let peers = seated(ctx, &room)?
        .into_iter()
        .filter(|peer| *peer != author);
    Ok(ctx.those_who_block(author, peers)?.is_empty())
}

pub(crate) fn access(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    if !is_a_room(ctx, kind, id) {
        return Ok(None);
    }
    let room = crate::state::channel(ctx, id)?;
    let meta = crate::queries::channel(ctx, &room.id)?.map(|room| room.meta);
    let rules = meta.and_then(|meta| meta.get(chat_contract::RULES).cloned());
    Ok(Some(Access {
        readers: readers(ctx, &room)?,
        posting: posting(&room),
        hearing: hearing(ctx, kind, id)?,
        rules,
        ..Access::OPEN
    }))
}

pub(crate) fn admits(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    to: To,
    who: Vec<Principal>,
) -> Result<Vec<Principal>, Error> {
    let room = crate::state::room(ctx, &id.to_owned())?.filter(|_| kind == ROOM);
    let is_closed = room.is_none_or(|room| posting(&room) == Posting::Closed);
    let nobody_posts = to == To::Post && is_closed;
    if nobody_posts {
        return Ok(Vec::new());
    }
    let mut admitted = Vec::new();
    for one in who {
        let accounts = one.account().into_iter().collect();
        let is_let = match to {
            To::Post => may_post(ctx, kind, id, &one)?,
            To::TakePart => !in_room(ctx, kind, id, accounts).is_empty(),
            To::BeNamed => !nameable(ctx, kind, id, accounts)?.is_empty(),
            To::Answer => true,
        };
        if is_let {
            admitted.push(one);
        }
    }
    Ok(admitted)
}

pub(crate) fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
    let (kind, id, seq) = match what {
        What::Object { kind, id, part } if part.is_empty() => (kind, id, None),
        What::Object { .. } => return Ok(None),
        What::Link { tail } => match link(&tail) {
            Some(linked) => (ROOM.to_owned(), linked.id, linked.seq),
            None => return Ok(None),
        },
        What::Item { key } => match CHANNELS.key_of(&key) {
            Ok(room) => (ROOM.to_owned(), room, None),
            Err(_) => return Ok(None),
        },
    };
    let Some(label) = label(ctx, &kind, &id)? else {
        return Ok(None);
    };
    let program = &ctx.env().program;
    Ok(Some(Described {
        at: Address::of(resource_trait::Resource::new(program, &kind, &id)),
        seq,
        label: is_told_what_it_is_called(ctx, &kind, &id)?.then_some(label),
    }))
}

/// What a direct room is called is said to its peers, as what is said in it is.
fn is_told_what_it_is_called(ctx: &QueryCtx, kind: &str, id: &str) -> Result<bool, Error> {
    if resource_trait::asked_by_a_program(ctx) {
        return Ok(true);
    }
    if !is_a_room(ctx, kind, id) {
        return Ok(true);
    }
    match readers(ctx, &crate::state::channel(ctx, id)?)? {
        Readers::Anyone => Ok(true),
        Readers::Peers(peers) => {
            let reading = ctx.reading()?;
            Ok(peers.into_iter().any(|peer| reading.sees(Some(peer))))
        }
    }
}

pub(crate) struct Linked {
    pub(crate) id: String,
    pub(crate) seq: Option<u64>,
}

pub(crate) fn link(tail: &[String]) -> Option<Linked> {
    let (room, seq) = match tail {
        [room] => (room, None),
        [room, seq] => (room, Some(seq.parse().ok()?)),
        _ => return None,
    };
    Some(Linked {
        id: room.clone(),
        seq,
    })
}

pub(crate) fn written(ctx: &ExecCtx, written: Written) -> Result<(), Error> {
    let at = &written.resource;
    if !is_a_room(ctx, &at.kind, &at.id) {
        return Ok(());
    }
    let did = written.did.read();
    crate::arriving::written(ctx, &at.id, &written.message_id, did.as_ref())?;
    let Some(did) = did else {
        return Ok(());
    };
    let room = crate::state::channel(ctx, &at.id)?;
    if let Did::Posted {
        notice, mentions, ..
    } = &did
    {
        let seats_its_author = rules::seats_by_anyone(&room, true) && !notice;
        if seats_its_author {
            crate::ops::seat(ctx, &room.id, written.author.clone())?;
        }
        let seats_the_involved = crate::ops::lists_for_involved(ctx, &room.id)?;
        if seats_the_involved && !room.members_only() {
            for account in mentions {
                crate::ops::seat(ctx, &room.id, Principal::Account(*account))?;
            }
            crate::ops::seat(ctx, &room.id, written.author.clone())?;
        }
    }
    crate::linked::send_on(ctx, &room, &written, &did)
}

pub(crate) fn label(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Label>, Error> {
    if !is_a_room(ctx, kind, id) {
        return Ok(None);
    }
    let room = crate::state::channel(ctx, id)?;
    Ok(Some(Label {
        title: called(ctx, &room, None)?,
        path: vec![room.id],
    }))
}

pub(crate) fn called(
    ctx: &QueryCtx,
    room: &ChannelRow,
    reader: Option<role::AccountNumber>,
) -> Result<String, Error> {
    let mut called = Vec::new();
    for peer in both_peers(ctx, &room.id)? {
        if Some(peer) != reader {
            called.push(ctx.called(peer)?);
        }
    }
    Ok(match called.is_empty() {
        true => room.name.clone(),
        false => called.join(" · "),
    })
}

fn both_peers(ctx: &QueryCtx, id: &str) -> Result<Vec<role::AccountNumber>, Error> {
    if let Some((one, other)) = dm_peers(id) {
        return Ok(vec![one, other]);
    }
    let Some((account, link, theirs)) = crate::foreign_dm_peers(id) else {
        return Ok(Vec::new());
    };
    let known_here = messaging_trait::foreign::issued(ctx, link, theirs)?;
    Ok(known_here.map_or_else(Vec::new, |theirs| vec![account, theirs]))
}

pub(crate) fn hearing(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Hearing>, Error> {
    let is_a_room = kind == ROOM;
    let Some(peers_here) = peers_here(id).filter(|_| is_a_room) else {
        return Ok(None);
    };
    let mut agents = Vec::new();
    for peer in peers_here {
        if ctx.is_an_agent(peer)? {
            agents.push(peer);
        }
    }
    let [agent] = agents[..] else {
        return Ok(None);
    };
    Ok(Some(Hearing {
        owner: Some(agent),
        level: Level::All,
    }))
}

fn peers_here(id: &str) -> Option<Vec<role::AccountNumber>> {
    if let Some((one, other)) = dm_peers(id) {
        return Some(vec![one, other]);
    }
    crate::foreign_dm_peers(id).map(|(account, _, _)| vec![account])
}
