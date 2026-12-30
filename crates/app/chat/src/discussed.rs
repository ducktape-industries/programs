//! What chat answers conversations about its rooms (who reads and posts in each, the room and seq
//! a chat link names) and what it does as a write lands in one: seat its author and whom it
//! mentions, and send the write over the room's link.
use ::program::{Error, ExecCtx, Origin, Principal, QueryCtx, unauthorized, unexpected_reply};
pub(crate) use chat_contract::{ROOM, resource};

use borsh::BorshSerialize;
use conversations_contract::{
    Access, Event, Hand, Held, Hooks, News, NewsTold, Posting, Readers, Tags, Told, Writing,
    Written,
};
use identity_contract::{
    AsksAccount as _, CallsAccount as _, Moderation as _, ReadingAccount as _,
};
use resource_trait::{Address, Described, To, What};

use crate::state::{CHANNELS, MEMBERS};
use identity_contract as role;

use crate::{ChannelRow, Op, Query, Reply, dm_peers, is_direct, rules};

pub(crate) const CONVERSATIONS: &str = conversations_contract::PROGRAM;

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

pub(crate) fn hooks(handing: bool) -> Hooks {
    let (kind, id) = (String::new(), String::new());
    Hooks {
        discussable: tags(
            &Query::Discussable {
                kind: kind.clone(),
                id: id.clone(),
            },
            &Reply::Discussable(None),
        ),
        may_post: Some(tags(
            &Query::MayPost {
                kind,
                id,
                sender: Principal::Account(0),
            },
            &Reply::MayPost(false),
        )),
        told: Some(told_tag()),
        link: Some(tags(&Query::Link { tail: vec![] }, &Reply::Link(None))),
        hand: handing.then(|| Hand {
            held: tags(
                &Query::Held { limit: 0 },
                &Reply::Held(Held {
                    rows: vec![],
                    through: vec![],
                }),
            ),
            handed: tag(&Op::Handed { through: vec![] }),
            holds: tags(
                &Query::Holds {
                    message_id: String::new(),
                },
                &Reply::Holds(false),
            ),
        }),
        label: Some(tags(
            &Query::Label {
                kind: String::new(),
                id: String::new(),
            },
            &Reply::Label(None),
        )),
    }
}

fn deleted() -> Told {
    Told {
        kind: String::new(),
        id: String::new(),
        seq: 0,
        message_id: String::new(),
        author: Principal::Account(0),
        event: Event::Deleted,
    }
}

fn told_tag() -> u8 {
    tag(&Op::Told(deleted()))
}

pub(crate) fn written_tag() -> u8 {
    tag(&Op::Written(deleted().into()))
}

pub(crate) fn send(ctx: &ExecCtx, op: &conversations_contract::Op) {
    send_answered(ctx, op, ::program::Reply::None);
}

pub(crate) fn send_answered(
    ctx: &ExecCtx,
    op: &conversations_contract::Op,
    reply: ::program::Reply,
) -> ::program::MessageId {
    ctx.emit(CONVERSATIONS, op, reply)
}

pub(crate) fn kept(ctx: &QueryCtx) -> Result<String, Error> {
    kept_as(ctx, &ctx.env().program)
}

pub(crate) fn kept_as(ctx: &QueryCtx, program: &str) -> Result<String, Error> {
    let asked = conversations_contract::Query::KeptAs {
        program: program.to_owned(),
    };
    match ctx.query(CONVERSATIONS, &asked)? {
        conversations_contract::Reply::KeptAs(kept) => Ok(kept),
        other => Err(unexpected_reply(CONVERSATIONS, "KeptAs", &other)),
    }
}

pub(crate) fn hearing_tags() -> Tags {
    tags(
        &Query::Hearing {
            kind: String::new(),
            id: String::new(),
        },
        &Reply::Hearing(None),
    )
}

pub(crate) fn members_tags() -> Tags {
    tags(
        &Query::InRoom {
            kind: String::new(),
            id: String::new(),
            accounts: vec![],
        },
        &Reply::InRoom(vec![]),
    )
}

pub(crate) fn naming_tags() -> Tags {
    tags(
        &Query::Nameable {
            kind: String::new(),
            id: String::new(),
            accounts: vec![],
        },
        &Reply::Nameable(vec![]),
    )
}

pub(crate) fn sealing_tags() -> (Tags, u8) {
    let sealed_only = tags(
        &Query::SealedOnly {
            kind: String::new(),
            id: String::new(),
        },
        &Reply::SealedOnly(false),
    );
    let news = NewsTold {
        kind: String::new(),
        id: String::new(),
        ours: 0,
        theirs: 0,
        news: News::Asked { package: None },
        undone: None,
    };
    (sealed_only, tag(&Op::News(news)))
}

pub(crate) fn register(ctx: &ExecCtx) -> Result<(), Error> {
    let hooks = hooks(crate::held::holds_history(ctx)?);
    send(ctx, &conversations_contract::Op::Register { hooks });
    let hearing = hearing_tags();
    send(
        ctx,
        &conversations_contract::Op::RegisterHearing { hearing },
    );
    let members = members_tags();
    send(
        ctx,
        &conversations_contract::Op::RegisterMembers { members },
    );
    let naming = naming_tags();
    send(ctx, &conversations_contract::Op::RegisterNaming { naming });
    let written = written_tag();
    send(
        ctx,
        &conversations_contract::Op::RegisterWritten { written },
    );
    let (sealed_only, news) = sealing_tags();
    send(
        ctx,
        &conversations_contract::Op::RegisterSealing { sealed_only, news },
    );
    Ok(())
}

pub(crate) fn in_room(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    accounts: Vec<::program::AccountNumber>,
) -> Vec<::program::AccountNumber> {
    if kind != ROOM {
        return Vec::new();
    }
    let seated = |account: &::program::AccountNumber| {
        MEMBERS.has(ctx, &(id.to_owned(), Principal::Account(*account)))
    };
    accounts.into_iter().filter(seated).collect()
}

pub(crate) fn nameable(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    accounts: Vec<::program::AccountNumber>,
) -> Result<Vec<::program::AccountNumber>, Error> {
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

pub(crate) fn discuss(ctx: &ExecCtx) -> Result<(), Error> {
    register(ctx)?;
    if crate::held::holds_history(ctx)? {
        let offer = ownership_contract::Op::Offer {
            to: CONVERSATIONS.into(),
        };
        crate::held::tell_ownership(ctx, &offer)?;
    }
    Ok(())
}

pub(crate) fn hand_over(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<bool, Error> {
    let left = crate::held::holds_history(ctx)?;
    match (left, after) {
        (true, _) => {
            let take = conversations_contract::Op::Move {
                program: ctx.env().program.to_string(),
                limit: 50,
            };
            send(ctx, &take);
        }
        (false, Some(_)) => {
            crate::held::all_handed(ctx)?;
            register(ctx)?;
        }
        (false, None) => {}
    }
    Ok(left)
}

pub(crate) fn retell(ctx: &ExecCtx, room: &str) {
    send(
        ctx,
        &conversations_contract::Op::Retell {
            kind: ROOM.to_owned(),
            id: room.to_owned(),
        },
    );
}

pub(crate) fn follow(ctx: &ExecCtx, room: &str, principal: &Principal, following: bool) {
    let Principal::Account(account) = principal else {
        return;
    };
    send(
        ctx,
        &conversations_contract::Op::Follow {
            resource: resource(room),
            account: *account,
            following,
        },
    );
}

fn seated(ctx: &QueryCtx, room: &ChannelRow) -> Result<Vec<::program::AccountNumber>, Error> {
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

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    if kind != ROOM || !CHANNELS.has(ctx, &id.to_owned()) {
        return Ok(None);
    }
    let room = crate::state::channel(ctx, id)?;
    let direct = is_direct(&room.id);
    let readers = match direct {
        true => Readers::Peers(seated(ctx, &room)?),
        false => Readers::Anyone,
    };
    let sealable = direct || room.members_only();
    let posting = match (room.archived, room.members_only()) {
        (true, _) => Posting::Closed,
        (false, true) => Posting::Asked,
        (false, false) => Posting::Anyone,
    };
    Ok(Some(Access {
        readers,
        group: match sealable {
            true => Some(crate::sealing::group_id(ctx, &room.id)?),
            false => None,
        },
        posting,
        hears_posts: true,
        moving: crate::held::moving(ctx, &room.id),
    }))
}

pub(crate) fn may_post(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    sender: &Principal,
) -> Result<bool, Error> {
    if kind != ROOM || !CHANNELS.has(ctx, &id.to_owned()) {
        return Ok(false);
    }
    let room = crate::state::channel(ctx, id)?;
    let holds_a_seat = MEMBERS.has(ctx, &(room.id.clone(), sender.clone()));
    let admitted = room.admits(sender, holds_a_seat);
    let writes_to_a_peer = admitted && is_direct(&room.id);
    let Some(author) = sender.account().filter(|_| writes_to_a_peer) else {
        return Ok(admitted);
    };
    let peers = seated(ctx, &room)?
        .into_iter()
        .filter(|peer| *peer != author);
    Ok(ctx.those_who_block(author, peers)?.is_empty())
}

/// As `resource` asks of a room; conversations, which chat shares the keeping of a room with, asks
/// `discussable` instead, for the room's group and whether it is still moving over.
pub(crate) fn access(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<resource_trait::Access>, Error> {
    let Some(shared) = discussable(ctx, kind, id)? else {
        return Ok(None);
    };
    let meta = crate::queries::channel(ctx, &id.to_owned())?.map(|room| room.meta);
    let rules = meta.and_then(|meta| meta.get(chat_contract::RULES).cloned());
    Ok(Some(resource_trait::Access {
        readers: shared.readers,
        posting: shared.posting,
        hearing: hearing(ctx, kind, id)?,
        rules,
        ..resource_trait::Access::OPEN
    }))
}

pub(crate) fn admits(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
    to: To,
    who: Vec<Principal>,
) -> Result<Vec<Principal>, Error> {
    let shared = discussable(ctx, kind, id)?;
    let is_closed = shared.is_none_or(|room| room.posting == Posting::Closed);
    if to == To::Post && is_closed {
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
            Some(linked) => (linked.kind, linked.id, linked.seq),
            None => return Ok(None),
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
    match discussable(ctx, kind, id)?.map(|room| room.readers) {
        None | Some(Readers::Anyone) => Ok(true),
        Some(Readers::Peers(peers)) => {
            let reading = ctx.reading()?;
            Ok(peers.into_iter().any(|peer| reading.sees(Some(peer))))
        }
    }
}

pub(crate) fn link(tail: &[String]) -> Option<conversations_contract::Linked> {
    let (room, seq) = match tail {
        [room] => (room, None),
        [room, seq] => (room, Some(seq.parse().ok()?)),
        _ => return None,
    };
    Some(conversations_contract::Linked {
        kind: ROOM.to_owned(),
        id: room.clone(),
        seq,
    })
}

pub(crate) fn by_conversations(ctx: &ExecCtx) -> Result<(), Error> {
    match &ctx.env().origin {
        Origin::Program(program) if program.as_str() == CONVERSATIONS => Ok(()),
        _ => Err(unauthorized(
            "only conversations tells chat what a room's conversation became",
        )),
    }
}

pub(crate) fn written(ctx: &ExecCtx, written: Written) -> Result<(), Error> {
    by_conversations(ctx)?;
    if written.kind != ROOM || !CHANNELS.has(ctx, &written.id) {
        return Ok(());
    }
    let writing = written.writing.read();
    crate::arriving::written(ctx, &written.id, &written.message_id, writing.as_ref())?;
    let Some(writing) = writing else {
        return Ok(());
    };
    let room = crate::state::channel(ctx, &written.id)?;
    if let Writing::Posted {
        notice, mentions, ..
    } = &writing
    {
        if rules::seats_by_anyone(&room, true) && !notice {
            crate::ops::seat(ctx, &room.id, written.author.clone())?;
        }
        if crate::ops::lists_for_involved(ctx, &room.id)? && !room.members_only() {
            for account in mentions {
                crate::ops::seat(ctx, &room.id, Principal::Account(*account))?;
            }
            crate::ops::seat(ctx, &room.id, written.author.clone())?;
        }
    }
    crate::linked::send_on(ctx, &room, &written, &writing)
}

pub(crate) fn label(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<conversations_contract::Label>, Error> {
    if kind != ROOM || !CHANNELS.has(ctx, &id.to_owned()) {
        return Ok(None);
    }
    let room = crate::state::channel(ctx, id)?;
    Ok(Some(conversations_contract::Label {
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
    let known_here = conversations_contract::foreign::issued(ctx, link, theirs)?;
    Ok(known_here.map_or_else(Vec::new, |theirs| vec![account, theirs]))
}

pub(crate) fn hearing(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<conversations_contract::Hearing>, Error> {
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
    Ok(Some(conversations_contract::Hearing {
        owner: Some(agent),
        level: conversations_contract::Level::All,
    }))
}

fn peers_here(id: &str) -> Option<Vec<role::AccountNumber>> {
    if let Some((one, other)) = dm_peers(id) {
        return Some(vec![one, other]);
    }
    crate::foreign_dm_peers(id).map(|(account, _, _)| vec![account])
}
