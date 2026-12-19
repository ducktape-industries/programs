//! What chat answers conversations about its rooms (who reads and posts in each, the room and seq
//! a chat link names) and what it does as a write lands in one: seat its author and whom it
//! mentions, and send the write over the room's link.
use ::program::{Error, ExecCtx, Origin, Principal, QueryCtx, unauthorized, unexpected_reply};
use borsh::BorshSerialize;
use conversations::{Access, Event, Hand, Held, Hooks, Posting, Readers, Tags, Told};
use identity_contract as role;

use crate::state::{CHANNELS, MEMBERS};
use crate::{ChannelRow, Op, Query, Reply, dm_peers, is_direct, rules};

pub const ROOM: &str = "room";
const CONVERSATIONS: &str = conversations::PROGRAM;

fn tag(value: &impl BorshSerialize) -> u8 {
    abi::encode(value)[0]
}

fn tags(query: &Query, reply: &Reply) -> Tags {
    Tags {
        query: tag(query),
        reply: tag(reply),
    }
}

pub(crate) fn hooks() -> Hooks {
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
        hand: Some(Hand {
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

fn told_tag() -> u8 {
    tag(&Op::Told(Told {
        kind: String::new(),
        id: String::new(),
        seq: 0,
        message_id: String::new(),
        author: Principal::Account(0),
        event: Event::Deleted,
    }))
}

pub(crate) fn send(ctx: &ExecCtx, op: &conversations::Op) {
    send_answered(ctx, op, ::program::Reply::None);
}

pub(crate) fn send_answered(ctx: &ExecCtx, op: &conversations::Op, reply: ::program::Reply) {
    ctx.emit(CONVERSATIONS, op, reply);
}

pub(crate) fn kept(ctx: &QueryCtx) -> Result<String, Error> {
    kept_as(ctx, &ctx.env().program)
}

pub(crate) fn kept_as(ctx: &QueryCtx, program: &str) -> Result<String, Error> {
    let asked = conversations::Query::KeptAs {
        program: program.to_owned(),
    };
    match ctx.query(CONVERSATIONS, &asked)? {
        conversations::Reply::KeptAs(kept) => Ok(kept),
        other => Err(unexpected_reply(CONVERSATIONS, "KeptAs", &other)),
    }
}

pub fn resource(room: &str) -> conversations::Resource {
    conversations::Resource::new(crate::PROGRAM, ROOM, room)
}

pub fn room_of(key: &str) -> Option<String> {
    if conversations::address::part_key(key).is_some() {
        return None;
    }
    let resource = conversations::Resource::of_key(key)?;
    (resource.program == crate::PROGRAM && resource.kind == ROOM).then_some(resource.id)
}

pub fn place(at: &conversations::Address) -> String {
    let own = at.timeline().is_empty();
    match own.then(|| room_of(&at.resource.key())).flatten() {
        Some(room) => room,
        None => at.place_key(),
    }
}

pub fn address_of_place(place: &str) -> conversations::Address {
    conversations::Address::of_place_key(place)
        .unwrap_or_else(|| conversations::Address::of(resource(place)))
}

pub fn address_of_root_key(root_key: &str) -> conversations::Address {
    conversations::Address::of_root_key(root_key)
        .unwrap_or_else(|| conversations::Address::of(resource(root_key)))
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

pub(crate) fn register(ctx: &ExecCtx) {
    send(ctx, &conversations::Op::Register { hooks: hooks() });
    let hearing = hearing_tags();
    send(ctx, &conversations::Op::RegisterHearing { hearing });
    let members = members_tags();
    send(ctx, &conversations::Op::RegisterMembers { members });
    let naming = naming_tags();
    send(ctx, &conversations::Op::RegisterNaming { naming });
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
    register(ctx);
    if crate::held::holds_history(ctx)? {
        let offer = ownership::Op::Offer {
            to: CONVERSATIONS.into(),
        };
        crate::held::tell_ownership(ctx, &offer)?;
    }
    Ok(())
}

pub(crate) fn retell(ctx: &ExecCtx, room: &str) {
    send(
        ctx,
        &conversations::Op::Retell {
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
        &conversations::Op::Follow {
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
        group: sealable.then(|| crate::group_id(&ctx.env().chain_id, &room.id)),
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
    let seated = MEMBERS.has(ctx, &(room.id.clone(), sender.clone()));
    Ok(room.admits(sender, seated))
}

pub(crate) fn link(tail: &[String]) -> Option<conversations::Linked> {
    let (room, seq) = match tail {
        [room] => (room, None),
        [room, seq] => (room, Some(seq.parse().ok()?)),
        _ => return None,
    };
    Some(conversations::Linked {
        kind: ROOM.to_owned(),
        id: room.clone(),
        seq,
    })
}

pub(crate) fn told(ctx: &ExecCtx, told: Told) -> Result<(), Error> {
    let from_conversations =
        matches!(&ctx.env().origin, Origin::Program(program) if program.as_str() == CONVERSATIONS);
    if !from_conversations {
        return Err(unauthorized(
            "only conversations tells chat what was written in a room",
        ));
    }
    if told.kind != ROOM || !CHANNELS.has(ctx, &told.id) {
        return Ok(());
    }
    let room = crate::state::channel(ctx, &told.id)?;
    if let Event::Posted {
        notice, mentions, ..
    } = &told.event
    {
        if rules::seats_by_anyone(&room, true) && !notice {
            crate::ops::seat(ctx, &room.id, told.author.clone())?;
        }
        if crate::ops::lists_for_involved(ctx, &room.id)? && !room.members_only() {
            for account in mentions {
                crate::ops::seat(ctx, &room.id, Principal::Account(*account))?;
            }
            crate::ops::seat(ctx, &room.id, told.author.clone())?;
        }
    }
    crate::linked::told(ctx, &room, &told)
}

pub(crate) fn label(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<conversations::Label>, Error> {
    if kind != ROOM || !CHANNELS.has(ctx, &id.to_owned()) {
        return Ok(None);
    }
    let room = crate::state::channel(ctx, id)?;
    Ok(Some(conversations::Label {
        title: room.name,
        path: vec![room.id],
    }))
}

pub(crate) fn hearing(
    ctx: &QueryCtx,
    kind: &str,
    id: &str,
) -> Result<Option<conversations::Hearing>, Error> {
    let is_a_room = kind == ROOM;
    let Some(peers_here) = peers_here(id).filter(|_| is_a_room) else {
        return Ok(None);
    };
    let mut agents = Vec::new();
    for peer in peers_here {
        if is_an_agent(ctx, peer)? {
            agents.push(peer);
        }
    }
    let [agent] = agents[..] else {
        return Ok(None);
    };
    Ok(Some(conversations::Hearing {
        owner: Some(agent),
        level: conversations::Level::All,
    }))
}

fn peers_here(id: &str) -> Option<Vec<role::AccountNumber>> {
    if let Some((one, other)) = dm_peers(id) {
        return Some(vec![one, other]);
    }
    crate::foreign_dm_peers(id).map(|(account, _, _)| vec![account])
}

fn is_an_agent(ctx: &QueryCtx, account: role::AccountNumber) -> Result<bool, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = role::Query::Profile { number: account };
    match ctx.query::<role::Query, role::Reply>(&identity, &asked)? {
        role::Reply::Profile(profile) => Ok(matches!(
            profile.map(|profile| profile.kind),
            Some(role::Kind::Program { .. })
        )),
        other => Err(unexpected_reply(&identity, "Profile", &other)),
    }
}
