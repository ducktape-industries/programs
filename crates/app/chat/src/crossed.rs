//! chat's crosspond channels: one from chat's port to chat's port on each network a direct room
//! reaches, opened by the room's first write there, and what crosspond calls back on them.
use ::program::{
    Error, ExecCtx, Origin, Principal, ProgramId, QueryCtx, Reply as Answer, code, invalid,
    unauthorized, unexpected_reply,
};
use abi::Refusal;
use abi::role::crosspond::{self as role, Callback, ChannelId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::state::{CROSSED, CROSSED_NEXT};
use crate::{AccountNumber, NetworkId, Op, Peer, PeerWrite};

pub const CALLBACK: u8 = 52;

/// One write of a direct room, for the room `channel_id` names on the other network.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct DmWrite {
    pub channel_id: String,
    pub write: PeerWrite,
}

/// The event of a write the other network refused, or took past its deadline.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Undelivered {
    pub channel_id: String,
    pub write: PeerWrite,
    pub refusal: Refusal,
}

fn crosspond(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    Ok(ctx.env().role(abi::role::CROSSPOND)?.clone())
}

pub(crate) fn bind(ctx: &ExecCtx) -> Result<(), Error> {
    let bind = role::Op::Bind {
        port: crate::ROLE.into(),
        callback: vec![CALLBACK],
    };
    ctx.emit(crosspond(ctx)?, &bind, Answer::None);
    Ok(())
}

fn channel_to(
    ctx: &ExecCtx,
    crosspond: &ProgramId,
    home: NetworkId,
    network: NetworkId,
    account: AccountNumber,
) -> Result<ChannelId, Error> {
    if let Some(channel) = CROSSED.get(ctx, &network)? {
        return Ok(channel);
    }
    let number = CROSSED_NEXT.get(ctx)?.unwrap_or(0);
    CROSSED_NEXT.put(ctx, &(number + 1));
    bind(ctx)?;
    let open = role::Op::OpenChannel {
        port: crate::ROLE.into(),
        number,
        to: network,
        to_port: crate::ROLE.into(),
        account: Some(account),
    };
    ctx.emit(crosspond.clone(), &open, Answer::None);
    let channel = ChannelId {
        opener: home,
        port: crate::ROLE.into(),
        number,
    };
    CROSSED.put(ctx, &network, &channel);
    Ok(channel)
}

pub(crate) fn transmit(
    ctx: &ExecCtx,
    crosspond: &ProgramId,
    home: NetworkId,
    peer: Peer,
    account: AccountNumber,
    write: PeerWrite,
) -> Result<(), Error> {
    let channel = channel_to(ctx, crosspond, home, peer.network, account)?;
    let sent = DmWrite {
        channel_id: peer.channel_id,
        write,
    };
    let transmit = role::Op::Transmit {
        channel,
        data: abi::encode(&sent),
        deadline: None,
        account: Some(account),
    };
    ctx.emit(crosspond.clone(), &transmit, Answer::None);
    Ok(())
}

fn by_crosspond(ctx: &QueryCtx) -> Result<(), Error> {
    let crosspond = crosspond(ctx)?;
    let by_crosspond = matches!(&ctx.env().origin, Origin::Program(sender) if *sender == crosspond);
    match by_crosspond {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "only crosspond ({crosspond}) calls chat back on its channels"
        ))),
    }
}

pub(crate) fn written(data: &[u8]) -> Result<DmWrite, Error> {
    abi::decode(data).map_err(|refusal| {
        invalid(format!(
            "a direct room's write from another network did not decode: {}",
            refusal.sentence
        ))
    })
}

pub(crate) fn called(ctx: &ExecCtx, sender: &Principal, callback: Callback) -> Result<(), Error> {
    by_crosspond(ctx)?;
    match callback {
        Callback::Open {
            channel, network, ..
        } => adopted(ctx, network, channel),
        Callback::Opened { channel, result } => opened(ctx, channel, result),
        Callback::Recv { channel, data, .. } => received(ctx, sender, &channel, &data),
        Callback::Ack { data, result, .. } => acked(ctx, &data, result),
        Callback::Timeout { data, .. } => {
            let late = Refusal::new(code::STALE, "it reached the other network past its deadline");
            acked(ctx, &data, Err(late))
        }
    }
}

fn chats(channel: &ChannelId) -> Result<(), Error> {
    match channel.port == crate::ROLE {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "chat takes channels from chat's port {} alone, not from port {}",
            crate::ROLE,
            channel.port
        ))),
    }
}

fn adopted(ctx: &ExecCtx, network: NetworkId, channel: ChannelId) -> Result<(), Error> {
    chats(&channel)?;
    if !CROSSED.has(ctx, &network) {
        CROSSED.put(ctx, &network, &channel);
    }
    Ok(())
}

fn opened(ctx: &ExecCtx, channel: ChannelId, result: Result<(), Refusal>) -> Result<(), Error> {
    if result.is_ok() {
        return Ok(());
    }
    let crosspond = crosspond(ctx)?;
    let asked = role::Query::Channel(channel.clone());
    let network = match ctx.query::<role::Query, role::Reply>(&crosspond, &asked)? {
        role::Reply::Channel(Some(row)) => row.network,
        role::Reply::Channel(None) => return Ok(()),
        other => return Err(unexpected_reply(&crosspond, "Channel", &other)),
    };
    let held = CROSSED.get(ctx, &network)?;
    if held == Some(channel) {
        CROSSED.remove(ctx, &network);
    }
    Ok(())
}

fn received(
    ctx: &ExecCtx,
    sender: &Principal,
    channel: &ChannelId,
    data: &[u8],
) -> Result<(), Error> {
    chats(channel)?;
    let DmWrite { channel_id, write } = written(data)?;
    let op = Op::FromPeer {
        channel_id: channel_id.clone(),
        write: write.clone(),
    };
    crate::linked::admitted(ctx, sender, &op)?;
    crate::sealed::admitted(ctx, &op)?;
    crate::linked::from_peer(ctx, sender, channel_id, write)
}

fn acked(ctx: &ExecCtx, data: &[u8], result: Result<Vec<u8>, Refusal>) -> Result<(), Error> {
    let Err(refusal) = result else {
        return Ok(());
    };
    let DmWrite { channel_id, write } = written(data)?;
    let undelivered = Undelivered {
        channel_id,
        write,
        refusal,
    };
    ctx.event(abi::encode(&undelivered));
    Ok(())
}
