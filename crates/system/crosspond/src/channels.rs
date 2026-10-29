//! The router: the ports programs bind, the channels opened between ports of two networks, the
//! packets on them, and the callbacks crosspond sends the program a channel's port is bound to.
use ::program::{
    Ctx, Error, ExecCtx, Origin, Outcome, QueryCtx, Reply as Wanted, already_exists, code,
    not_found, unauthorized, wrong_state,
};
use abi::Refusal;

use crate::queries::home;
use crate::rules::{Arrived, Sending, commit, settle};
use crate::state::{
    BOUND, CHANNELS, HELD, Held, OPENING, Opening, PORTS, Parked, RECEIPTS, RECEIVING,
};
use crate::{
    AccountNumber, Body, Bound, Callback, Channel, ChannelId, ChannelState, Foreign, NetworkId,
    Packet, Received,
};

pub(crate) fn channel_key(channel: &ChannelId) -> (NetworkId, String, u64) {
    (channel.opener, channel.port.clone(), channel.number)
}

fn bound_by_sender(ctx: &QueryCtx, port: &str) -> Result<(), Error> {
    let sender = ctx.env().sending_program()?;
    let Some(bound) = BOUND.get(ctx, &port.to_owned())? else {
        return Err(not_found(format!("no program is bound to port {port}")));
    };
    match bound.owner == sender {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "port {port} is bound to {}, not {sender}",
            bound.owner
        ))),
    }
}

fn speaker(
    ctx: &ExecCtx,
    port: &str,
    account: Option<AccountNumber>,
) -> Result<AccountNumber, Error> {
    let Some(account) = account else {
        return ctx.sender_account();
    };
    let env = ctx.env();
    let role_program = env.roles.get(port);
    let by_role_program =
        matches!(&env.origin, Origin::Program(sender) if Some(sender) == role_program);
    match by_role_program {
        true => Ok(account),
        false => Err(unauthorized(format!(
            "only the program bound to the {port} role sends on port {port} for an account, not {:?}",
            env.origin
        ))),
    }
}

fn channel_row(ctx: &QueryCtx, channel: &ChannelId) -> Result<Channel, Error> {
    CHANNELS.get(ctx, &channel_key(channel))?.ok_or_else(|| {
        not_found(format!(
            "no channel {} of port {} opened by network {}",
            channel.number,
            channel.port,
            abi::hex(&channel.opener)
        ))
    })
}

fn called(bound: &Bound, callback: &Callback) -> Vec<u8> {
    [bound.callback.as_slice(), &abi::encode(callback)].concat()
}

fn tell(ctx: &ExecCtx, port: &str, callback: &Callback) -> Result<(), Error> {
    let Some(bound) = BOUND.get(ctx, &port.to_owned())? else {
        return Ok(());
    };
    ctx.emit_raw(bound.owner.clone(), called(&bound, callback), Wanted::Wanted);
    Ok(())
}

pub(crate) fn bind(ctx: &ExecCtx, port: String, callback: Vec<u8>) -> Result<(), Error> {
    let env = ctx.env();
    let owner = env.sending_program()?;
    let role_program = env.roles.get(&port);
    if let Some(program) = role_program.filter(|program| **program != owner) {
        return Err(unauthorized(format!(
            "port {port} is named like the {port} role, which {program} fills: only it binds the port"
        )));
    }
    let fills_the_role = role_program.is_some();
    if let Some(bound) = BOUND.get(ctx, &port)? {
        let bound_to_another = bound.owner != owner;
        let taken = bound_to_another && !fills_the_role;
        if taken {
            return Err(already_exists(format!(
                "port {port} is bound to {}",
                bound.owner
            )));
        }
    }
    BOUND.put(ctx, &port, &Bound { owner, callback });
    Ok(())
}

pub(crate) struct Opened {
    pub(crate) port: String,
    pub(crate) number: u64,
    pub(crate) to: NetworkId,
    pub(crate) to_port: String,
}

pub(crate) async fn open_channel(
    ctx: &Ctx,
    opened: Opened,
    account: Option<AccountNumber>,
) -> Result<(), Error> {
    let Opened {
        port,
        number,
        to,
        to_port,
    } = opened;
    bound_by_sender(ctx, &port)?;
    let author = speaker(ctx, &port, account)?;
    let channel = ChannelId {
        opener: home(ctx)?,
        port: port.clone(),
        number,
    };
    let key = channel_key(&channel);
    if CHANNELS.has(ctx, &key) {
        return Err(already_exists(format!(
            "port {port} opened its channel {number} already"
        )));
    }
    let row = Channel {
        port,
        network: to,
        counterparty_port: to_port.clone(),
        state: ChannelState::Opening,
    };
    CHANNELS.put(ctx, &key, &row);
    let sending = Sending {
        to,
        body: Body::Open { channel, to_port },
        deadline: None,
    };
    commit(ctx, sending, author).await
}

pub(crate) async fn transmit(
    ctx: &Ctx,
    channel: ChannelId,
    data: Vec<u8>,
    deadline: Option<u64>,
    account: Option<AccountNumber>,
) -> Result<(), Error> {
    let row = channel_row(ctx, &channel)?;
    bound_by_sender(ctx, &row.port)?;
    let author = speaker(ctx, &row.port, account)?;
    if let ChannelState::Refused(refusal) = &row.state {
        return Err(wrong_state(format!(
            "channel {} of port {} was refused: {refusal}",
            channel.number, channel.port
        )));
    }
    let sending = Sending {
        to: row.network,
        body: Body::Data { channel, data },
        deadline,
    };
    commit(ctx, sending, author).await
}

pub(crate) fn take_open(
    ctx: &ExecCtx,
    arrived: &Arrived,
    channel: ChannelId,
    to_port: String,
) -> Result<(), Error> {
    let from = arrived.key.0;
    if arrived.late {
        let late = Refusal::new(code::STALE, "the channel's Open arrived past its deadline");
        return arrived.settle(ctx, Err(late));
    }
    let opened_by_sender = channel.opener == from;
    if !opened_by_sender {
        let foreign = Refusal::new(
            code::UNAUTHORIZED,
            format!(
                "network {} opens channels under its own id alone, not {}",
                abi::hex(&from),
                abi::hex(&channel.opener)
            ),
        );
        return arrived.settle(ctx, Err(foreign));
    }
    let Some(bound) = BOUND.get(ctx, &to_port)? else {
        let unbound = Refusal::new(
            code::NOT_FOUND,
            format!("no program is bound to port {to_port} on this network"),
        );
        return arrived.settle(ctx, Err(unbound));
    };
    let open = PORTS
        .get(ctx, &to_port)?
        .is_some_and(|from_networks| from_networks.contains(&from));
    if !open {
        let closed = Refusal::new(
            code::UNAUTHORIZED,
            format!(
                "port {to_port} takes no channels from network {}",
                abi::hex(&from)
            ),
        );
        return arrived.settle(ctx, Err(closed));
    }
    let key = channel_key(&channel);
    if CHANNELS.has(ctx, &key) {
        let opened = Refusal::new(
            code::ALREADY_EXISTS,
            format!(
                "channel {} of port {} is open already",
                channel.number, channel.port
            ),
        );
        return arrived.settle(ctx, Err(opened));
    }
    let row = Channel {
        port: to_port.clone(),
        network: from,
        counterparty_port: channel.port.clone(),
        state: ChannelState::Accepting,
    };
    CHANNELS.put(ctx, &key, &row);
    let callback = Callback::Open {
        channel: channel.clone(),
        port: to_port,
        network: from,
    };
    let payload = called(&bound, &callback);
    let id = ctx.emit_raw_foreign(arrived.author.into(), bound.owner, payload, Wanted::Wanted);
    let opening = Opening {
        parked: arrived.parked(),
        channel,
    };
    OPENING.put(ctx, &(id.program, id.seq), &opening);
    Ok(())
}

pub(crate) fn take_data(
    ctx: &ExecCtx,
    arrived: &Arrived,
    channel: ChannelId,
    data: Vec<u8>,
) -> Result<(), Error> {
    let from = arrived.key.0;
    let key = channel_key(&channel);
    let held = CHANNELS.get(ctx, &key)?.filter(|row| row.network == from);
    let Some(mut row) = held else {
        let unknown = Refusal::new(
            code::NOT_FOUND,
            format!(
                "this network holds no channel {} of port {} with network {}",
                channel.number,
                channel.port,
                abi::hex(&from)
            ),
        );
        return arrived.settle(ctx, Err(unknown));
    };
    if arrived.late {
        return arrived.settle(ctx, Ok(abi::encode(&Received::Late)));
    }
    match row.state.clone() {
        ChannelState::Refused(refusal) => {
            let refused = Refusal::new(
                code::WRONG_STATE,
                format!("the channel was refused: {refusal}"),
            );
            return arrived.settle(ctx, Err(refused));
        }
        ChannelState::Accepting => {
            let waiting = Held {
                parked: arrived.parked(),
                author: arrived.author,
                data,
            };
            HELD.put(ctx, &(key.0, key.1, key.2, arrived.key.1), &waiting);
            return Ok(());
        }
        ChannelState::Opening => {
            row.state = ChannelState::Open;
            CHANNELS.put(ctx, &key, &row);
            let opened = Callback::Opened {
                channel: channel.clone(),
                result: Ok(()),
            };
            tell(ctx, &row.port, &opened)?;
        }
        ChannelState::Open => {}
    }
    recv(ctx, &row.port, channel, arrived.parked(), arrived.author, data)
}

fn recv(
    ctx: &ExecCtx,
    port: &str,
    channel: ChannelId,
    parked: Parked,
    author: Foreign,
    data: Vec<u8>,
) -> Result<(), Error> {
    let Some(bound) = BOUND.get(ctx, &port.to_owned())? else {
        let unbound = Refusal::new(
            code::NOT_FOUND,
            format!("no program is bound to port {port} on this network"),
        );
        return settle(ctx, &parked.key, &home(ctx)?, parked.packet, Err(unbound));
    };
    let callback = Callback::Recv {
        channel,
        seq: parked.key.1,
        data,
    };
    let payload = called(&bound, &callback);
    let id = ctx.emit_raw_foreign(author.into(), bound.owner, payload, Wanted::Wanted);
    RECEIVING.put(ctx, &(id.program, id.seq), &parked);
    Ok(())
}

fn result_of(outcome: &Outcome) -> Result<Vec<u8>, Refusal> {
    match outcome {
        Outcome::Applied { output } => Ok(output.clone()),
        Outcome::Rejected(error) => Err(::program::kernel::refusal_from(error.clone())),
    }
}

pub(crate) fn accepted(ctx: &ExecCtx, opening: Opening, outcome: &Outcome) -> Result<(), Error> {
    let Opening { parked, channel } = opening;
    let key = channel_key(&channel);
    let Some(mut row) = CHANNELS.get(ctx, &key)? else {
        return Ok(());
    };
    let answer = result_of(outcome);
    row.state = match &answer {
        Ok(_) => ChannelState::Open,
        Err(refusal) => ChannelState::Refused(refusal.clone()),
    };
    CHANNELS.put(ctx, &key, &row);
    if RECEIPTS.has(ctx, &parked.key) {
        let settled = answer.clone().map(|_| Vec::new());
        settle(ctx, &parked.key, &home(ctx)?, parked.packet, settled)?;
    }
    let waiting = HELD.scan(ctx, HELD.prefix_of(&key))?;
    for (held_key, held) in waiting {
        HELD.remove(ctx, &held_key);
        let Held {
            parked,
            author,
            data,
        } = held;
        match &answer {
            Ok(_) => recv(ctx, &row.port, channel.clone(), parked, author, data)?,
            Err(refusal) => {
                let refused = Refusal::new(
                    code::WRONG_STATE,
                    format!("the channel was refused: {refusal}"),
                );
                settle(ctx, &parked.key, &home(ctx)?, parked.packet, Err(refused))?;
            }
        }
    }
    Ok(())
}

pub(crate) fn ran(ctx: &ExecCtx, parked: Parked, outcome: &Outcome) -> Result<(), Error> {
    if !RECEIPTS.has(ctx, &parked.key) {
        return Ok(());
    }
    let received = Received::Ran(result_of(outcome));
    let home = home(ctx)?;
    settle(
        ctx,
        &parked.key,
        &home,
        parked.packet,
        Ok(abi::encode(&received)),
    )
}

pub(crate) fn acked(
    ctx: &ExecCtx,
    packet: Packet,
    result: &Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    match packet.body {
        Body::Op { .. } => Ok(()),
        Body::Open { channel, .. } => opened(ctx, channel, result),
        Body::Data { channel, data } => delivered(ctx, channel, packet.seq, data, result),
    }
}

fn opened(
    ctx: &ExecCtx,
    channel: ChannelId,
    result: &Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    let key = channel_key(&channel);
    let Some(mut row) = CHANNELS.get(ctx, &key)? else {
        return Ok(());
    };
    let opening = row.state == ChannelState::Opening;
    if !opening {
        return Ok(());
    }
    let told = match result {
        Ok(_) => {
            row.state = ChannelState::Open;
            Ok(())
        }
        Err(refusal) => {
            row.state = ChannelState::Refused(refusal.clone());
            Err(refusal.clone())
        }
    };
    CHANNELS.put(ctx, &key, &row);
    let callback = Callback::Opened {
        channel,
        result: told,
    };
    tell(ctx, &row.port, &callback)
}

fn delivered(
    ctx: &ExecCtx,
    channel: ChannelId,
    seq: u64,
    data: Vec<u8>,
    result: &Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    let Some(row) = CHANNELS.get(ctx, &channel_key(&channel))? else {
        return Ok(());
    };
    let received = match result {
        Ok(bytes) => {
            abi::decode::<Received>(bytes).unwrap_or_else(|undecoded| Received::Ran(Err(undecoded)))
        }
        Err(refusal) => Received::Ran(Err(refusal.clone())),
    };
    let callback = match received {
        Received::Ran(result) => Callback::Ack {
            channel,
            seq,
            data,
            result,
        },
        Received::Late => Callback::Timeout { channel, seq, data },
    };
    tell(ctx, &row.port, &callback)
}
