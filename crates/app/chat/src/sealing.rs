//! A sealed direct room between two networks: what conversations tells of the group this network
//! orders goes to the other in crosspond/messaging, as its posts do, and what that network tells of
//! its own group is handed to conversations, from the program filling the role there alone.
use ::program::{
    Error, ExecCtx, ProgramId, QueryCtx, code, invalid, kernel, unauthorized, unexpected_reply,
};
use abi::Refusal;
use abi::open::Open;
use conversations_contract::foreign::{home, is_a_person, issued};
use conversations_contract::{Block, News, NewsTold, SEALED, Undone};
use crosspond_contract as role;
use identity_contract::RequireAccount as _;
use messaging_protocol::Op as Wire;
use protocol::{Peer, Protocol as _};

use crate::delivery::{self, Sent};
use crate::discussed::{CONVERSATIONS, ROOM, resource};
use crate::linked::{ToPeer, crosspond, direct_peer, enters, link_of, writes_in};
use crate::{AccountNumber, LinkId, SealsAcross, dm_peers, foreign_dm_peers};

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
    let network = match (foreign_dm_peers(id), crosspond(ctx)) {
        (Some(_), Some(crosspond)) => home(ctx, &crosspond)?.to_vec(),
        _ => ctx.env().chain_id.clone(),
    };
    Ok(crate::group_id(&network, id))
}

fn takes_changed_cards(ctx: &QueryCtx, crosspond: &ProgramId, link: LinkId) -> Result<bool, Error> {
    let asked = role::Query::PeerReads { link };
    match ctx.query::<role::Query, role::Reply>(crosspond, &asked)? {
        role::Reply::PeerReads(level) => {
            Ok(level.is_some_and(|level| level >= role::READS_CHANGES))
        }
        other => Err(unexpected_reply(crosspond, "PeerReads", &other)),
    }
}

fn hears_of_no_removal(
    ctx: &QueryCtx,
    crosspond: &ProgramId,
    link: LinkId,
) -> Result<Option<Refusal>, Error> {
    Ok(match takes_changed_cards(ctx, crosspond, link)? {
        true => None,
        false => Some(Refusal::new(
            code::UNSUPPORTED,
            format!(
                "the network over link {link} takes no changed card, so it would never hear that a device was removed: no key to seal by goes between the two until it does"
            ),
        )),
    })
}

pub(crate) fn has_told(ctx: &QueryCtx, crosspond: &ProgramId, link: LinkId) -> Result<bool, Error> {
    let common = protocol::common::<Wire>(ctx, link)?;
    let carries = common.is_some_and(|version| messaging_protocol::carries_sealed(&version));
    Ok(carries && takes_changed_cards(ctx, crosspond, link)?)
}

fn over(ctx: &QueryCtx, crosspond: &ProgramId, link: LinkId) -> Result<SealsAcross, Error> {
    let open = link_of(ctx, crosspond, link)?.is_some_and(|row| !row.closed);
    if !open {
        return Ok(SealsAcross::Closed);
    }
    Ok(match has_told(ctx, crosspond, link)? {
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
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    Ok(Some(over(ctx, &crosspond, link)?.into()))
}

pub(crate) fn body_of(
    ctx: &QueryCtx,
    room: &str,
    seq: u64,
    blocks: &[Block],
) -> Result<Option<Vec<u8>>, Error> {
    let placeholder = matches!(blocks, [block] if *block == Block::paragraph(SEALED));
    let between_networks = foreign_dm_peers(room).is_some();
    if !(placeholder && between_networks) {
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
    crate::discussed::by_conversations(ctx)?;
    let NewsTold {
        ours,
        theirs,
        news,
        undone,
        ..
    } = told;
    let lent = matches!(news, News::Lent { .. });
    match send(ctx, (ours, theirs), news, undone) {
        Err(_) if lent => Ok(()),
        sent => sent,
    }
}

fn send(
    ctx: &ExecCtx,
    (ours, theirs): (AccountNumber, AccountNumber),
    news: News,
    undone: Option<Undone>,
) -> Result<(), Error> {
    let direct = direct_peer(ctx, ours, theirs)?;
    let link = direct.peer.link;
    let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
    let held_back = match news {
        News::Asked { .. } => hears_of_no_removal(ctx, &crosspond, link)?,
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
    if let Some(refusal) = to_peer.carried_nowhere(ctx, &crosspond)? {
        return Err(kernel::error_from(refusal));
    }
    match held_back {
        Some(why) => delivery::became(ctx, &direct.id, to_peer.sent, link, Err(why)),
        None => to_peer.go(ctx),
    }
}

pub(crate) fn from_its_network(peer: &Peer) -> Result<(), Error> {
    match peer.speaks_for_its_network {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "what a sealed direct room holds crosses only from the program filling {} there, not from one of its accounts",
            Wire::ROLE
        ))),
    }
}

pub(crate) fn hear(ctx: &ExecCtx, peer: &Peer, room: &str, news: News) -> Result<(), Error> {
    from_its_network(peer)?;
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
            let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
            if let Some(why) = hears_of_no_removal(ctx, &crosspond, link)? {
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
    crate::discussed::send(ctx, &take);
    Ok(())
}
