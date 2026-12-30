//! Sealed rooms, whose groups conversations keeps with chat: all that chat and conversations say to
//! each other by name stands here, for no trait says it, and beside another keeper of the
//! conversations no room is sealed. Conversations asks which room has a group and which takes sealed
//! posts alone. What it tells of the group of a direct room between two networks goes to the other in
//! crosspond/messaging, as its posts do, and what that network tells of its own group is handed to
//! conversations, from the program filling the role there alone.
use ::program::{
    Error, ExecCtx, MessageId, Principal, QueryCtx, Reply as Answer, code, invalid, kernel,
    unauthorized, unexpected_reply,
};
use abi::Refusal;
use abi::open::Open;
use borsh::BorshSerialize;
use conversations_contract::{
    Access, Carried, Hooks, News, NewsTold, PROGRAM as CONVERSATIONS, SEALED, Tags, Undone,
};
use identity_role::RequireAccount as _;
use messaging_protocol::Op as Wire;
use messaging_trait::Block;
use messaging_trait::foreign::{is_a_person, issued};
use protocol::Peer;

use crate::delivery::{self, Sent};
use crate::discussed::{ROOM, resource};
use crate::linked::{ToPeer, direct_peer, enters, writes_in};
use crate::{
    AccountNumber, LinkId, Op, Query, Reply, SealsAcross, dm_peers, foreign_dm_peers, is_direct,
};

fn are_kept_here(ctx: &QueryCtx) -> Result<bool, Error> {
    match messaging_trait::seated(ctx) {
        Some(keeper) => ctx.same_program(&keeper, CONVERSATIONS),
        None => Ok(false),
    }
}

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
        discussable: tags(&Query::Discussable { kind, id }, &Reply::Discussable(None)),
        may_post: None,
        told: None,
        link: None,
        hand: None,
        label: None,
    }
}

pub(crate) fn sealing_tags() -> (Tags, u8) {
    let (kind, id) = (String::new(), String::new());
    let sealed_only = tags(&Query::SealedOnly { kind, id }, &Reply::SealedOnly(false));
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
    if !are_kept_here(ctx)? {
        return Ok(());
    }
    send(
        ctx,
        &conversations_contract::Op::Register { hooks: hooks() },
    );
    let (sealed_only, news) = sealing_tags();
    send(
        ctx,
        &conversations_contract::Op::RegisterSealing { sealed_only, news },
    );
    Ok(())
}

fn send(ctx: &ExecCtx, op: &conversations_contract::Op) {
    ctx.emit(CONVERSATIONS, op, Answer::None);
}

pub(crate) fn discussable(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Access>, Error> {
    let Some(access) = crate::discussed::access(ctx, kind, id)? else {
        return Ok(None);
    };
    let room = crate::state::channel(ctx, id)?;
    let is_sealable = is_direct(&room.id) || room.members_only();
    Ok(Some(Access {
        group: match is_sealable {
            true => Some(group_id(ctx, &room.id)?),
            false => None,
        },
        hears_posts: true,
        ..access.into()
    }))
}

/// Has a sealed post of another network stand in its room.
pub(crate) fn relay(
    ctx: &ExecCtx,
    room: &str,
    author: &Principal,
    write: Carried,
    answer: Answer,
) -> Result<MessageId, Error> {
    keeps_sealed_rooms(ctx)?;
    let relay = conversations_contract::Op::Relay {
        resource: resource(room),
        author: author.clone(),
        write,
    };
    Ok(ctx.emit(CONVERSATIONS, &relay, answer))
}

fn keeps_sealed_rooms(ctx: &QueryCtx) -> Result<(), Error> {
    match are_kept_here(ctx)? {
        true => Ok(()),
        false => Err(Error::new(
            code::UNSUPPORTED,
            "this network keeps no sealed rooms",
        )),
    }
}

pub(crate) fn sealed_only(ctx: &QueryCtx, kind: &str, id: &str) -> Result<bool, Error> {
    if kind != ROOM {
        return Ok(false);
    }
    let peers = match (dm_peers(id), foreign_dm_peers(id)) {
        (Some(peers), _) => Some(peers),
        (None, Some((ours, link, theirs))) => {
            issued(ctx, link, theirs)?.map(|theirs| (ours, theirs))
        }
        (None, None) => None,
    };
    let Some((one, other)) = peers else {
        return Ok(false);
    };
    Ok(is_a_person(ctx, one)? && is_a_person(ctx, other)?)
}

pub(crate) fn group_id(ctx: &QueryCtx, id: &str) -> Result<Vec<u8>, Error> {
    let network = match (foreign_dm_peers(id), crosspond_trait::seated(ctx)) {
        (Some(_), Some(_)) => crosspond_trait::here(ctx)?.network.to_vec(),
        _ => ctx.env().chain_id.clone(),
    };
    Ok(crate::group_id(&network, id))
}

fn hears_of_no_removal(ctx: &QueryCtx, link: LinkId) -> Result<Option<Refusal>, Error> {
    Ok(match crosspond_trait::hears_changed_keys(ctx, link)? {
        true => None,
        false => Some(Refusal::new(
            code::UNSUPPORTED,
            format!(
                "the network over link {link} takes no changed card, so it would never hear that a device was removed: no key to seal by goes between the two until it does"
            ),
        )),
    })
}

pub(crate) fn has_told(ctx: &QueryCtx, link: LinkId) -> Result<bool, Error> {
    if !are_kept_here(ctx)? {
        return Ok(false);
    }
    let common = protocol::common::<Wire>(ctx, link)?;
    let carries = common.is_some_and(|version| messaging_protocol::carries_sealed(&version));
    Ok(carries && crosspond_trait::hears_changed_keys(ctx, link)?)
}

fn over(ctx: &QueryCtx, link: LinkId) -> Result<SealsAcross, Error> {
    if !crosspond_trait::is_open(ctx, link)? {
        return Ok(SealsAcross::Closed);
    }
    Ok(match has_told(ctx, link)? {
        true => SealsAcross::Ready,
        false => SealsAcross::Untold,
    })
}

pub(crate) fn seals_across(
    ctx: &QueryCtx,
    channel_id: &str,
) -> Result<Option<Open<SealsAcross>>, Error> {
    let Some((_, link, _)) = foreign_dm_peers(channel_id) else {
        return Ok(None);
    };
    Ok(Some(over(ctx, link)?.into()))
}

pub(crate) fn body_of(
    ctx: &QueryCtx,
    room: &str,
    seq: u64,
    blocks: &[Block],
) -> Result<Option<Vec<u8>>, Error> {
    let placeholder = matches!(blocks, [block] if *block == Block::paragraph(SEALED));
    let between_networks = foreign_dm_peers(room).is_some();
    let stands_for_a_sealed_one = placeholder && between_networks && are_kept_here(ctx)?;
    if !stands_for_a_sealed_one {
        return Ok(None);
    }
    let asked = conversations_contract::Query::MlsSealed {
        resource: resource(room),
        after: seq.saturating_sub(1),
        limit: 1,
    };
    match ctx.query(CONVERSATIONS, &asked)? {
        conversations_contract::Reply::MlsSealed(rows) => Ok(rows
            .into_iter()
            .find(|row| row.seq == seq)
            .map(|row| row.message)),
        other => Err(unexpected_reply(CONVERSATIONS, "MlsSealed", &other)),
    }
}

pub(crate) fn tell(ctx: &ExecCtx, told: NewsTold) -> Result<(), Error> {
    if !ctx.sent_by_program(CONVERSATIONS)? {
        return Err(unauthorized(
            "only conversations tells chat what a sealed room's group became",
        ));
    }
    let NewsTold {
        ours,
        theirs,
        news,
        undone,
        ..
    } = told;
    let lent = matches!(news, News::Lent { .. });
    match send_on(ctx, (ours, theirs), news, undone) {
        Err(_) if lent => Ok(()),
        sent => sent,
    }
}

fn send_on(
    ctx: &ExecCtx,
    (ours, theirs): (AccountNumber, AccountNumber),
    news: News,
    undone: Option<Undone>,
) -> Result<(), Error> {
    let direct = direct_peer(ctx, ours, theirs)?;
    let link = direct.peer.link;
    let held_back = match news {
        News::Asked { .. } => hears_of_no_removal(ctx, link)?,
        News::Lent { .. } | News::Committed { .. } => None,
    };
    let to_peer = ToPeer {
        channel_id: &direct.id,
        link,
        account: ours,
        op: Wire::News {
            room: direct.peer.channel_id,
            news,
        },
        sent: Sent::News(undone),
        about: Vec::new(),
    };
    if let Some(refusal) = to_peer.carried_nowhere(ctx)? {
        return Err(kernel::error_from(refusal));
    }
    match held_back {
        Some(why) => delivery::became(ctx, &direct.id, to_peer.sent, link, Err(why)),
        None => to_peer.go(ctx),
    }
}

/// The peer took no news of a sealed room: conversations undoes what it stood for.
pub(crate) fn refused(
    ctx: &ExecCtx,
    room: &str,
    undone: Undone,
    why: Refusal,
    link: LinkId,
) -> Result<(), Error> {
    let refused = conversations_contract::Op::NewsRefused {
        resource: resource(room),
        undone,
        why,
        told: has_told(ctx, link)?,
    };
    send(ctx, &refused);
    Ok(())
}

pub(crate) fn hear(ctx: &ExecCtx, peer: &Peer, room: &str, news: News) -> Result<(), Error> {
    keeps_sealed_rooms(ctx)?;
    let Some((ours, link, _)) = foreign_dm_peers(room) else {
        return Err(invalid(format!(
            "#{room} is no direct room: two networks seal only a direct room together"
        )));
    };
    match &news {
        News::Committed { .. } => enters(ctx, peer, room)?,
        News::Asked { .. } => {
            writes_in(ctx, peer, room)?;
            ctx.require_account(ours)?;
            crate::ops::reaches(ctx, peer.here, ours)?;
            if let Some(why) = hears_of_no_removal(ctx, link)? {
                return Err(kernel::error_from(why));
            }
        }
        News::Lent { .. } => writes_in(ctx, peer, room)?,
    }
    let take = conversations_contract::Op::TakeNews {
        resource: resource(room),
        ours,
        theirs: peer.here,
        news,
    };
    send(ctx, &take);
    Ok(())
}
