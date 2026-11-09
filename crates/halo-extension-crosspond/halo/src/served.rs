//! The far end of a linked network's relay: a stream from a relay this network names for that
//! link, each ask answered from crosspond's own rows and each landing submitted as this node.
use abi::role::crosspond::Op;
use abi::role::halo::StreamId;
use abi::{NetworkId, Refusal, reason};
use crosspond::placed;
use program::{Ctx, Error};

use crate::hosted;
use crate::relay::relays_of;
use crate::wire::{Ask, Stream, Told};

pub(crate) async fn serve(
    ctx: &Ctx,
    stream: StreamId,
    from: &[u8],
    meta: &[u8],
) -> Result<(), Error> {
    let Ok(link) = NetworkId::try_from(meta) else {
        return hosted::finish(ctx, stream).await;
    };
    let named = relays_of(ctx, &link)?.iter().any(|relay| relay.key == from);
    if !named {
        return hosted::finish(ctx, stream).await;
    }
    let mut stream = Stream::new(stream);
    while let Some(ask) = stream.next::<Ask>(ctx).await? {
        let told = answered(ctx, &link, ask).await?;
        stream.send(ctx, &told).await?;
    }
    hosted::finish(ctx, stream.id).await
}

async fn answered(ctx: &Ctx, link: &NetworkId, ask: Ask) -> Result<Told, Error> {
    match ask {
        Ask::Link => linked(ctx, link).map(Told::Link),
        Ask::Outbound => owed(ctx, link).map(Told::Outbound),
        Ask::Land(op) => Ok(Told::Landed(landed(ctx, link, *op).await)),
    }
}

fn linked(ctx: &Ctx, link: &NetworkId) -> Result<Option<abi::role::crosspond::Link>, Error> {
    placed::link(ctx, &hosted::crosspond(ctx)?, link)
}

fn owed(ctx: &Ctx, link: &NetworkId) -> Result<Vec<u64>, Error> {
    let packets = placed::outbound(ctx, &hosted::crosspond(ctx)?, link)?;
    Ok(packets.iter().map(|packet| packet.seq).collect())
}

pub fn landable(op: &Op, link: &NetworkId) -> bool {
    match op {
        Op::Header { from, .. } | Op::DeliverProven { from, .. } | Op::Acked { from, .. } => {
            from == link
        }
        Op::Open { .. }
        | Op::Repin { .. }
        | Op::Close { .. }
        | Op::Port { .. }
        | Op::Hold { .. }
        | Op::Send { .. }
        | Op::SendFor { .. }
        | Op::Relays { .. } => false,
    }
}

async fn landed(ctx: &Ctx, link: &NetworkId, op: Op) -> Result<(), Refusal> {
    if !landable(&op, link) {
        return Err(Refusal::new(
            reason::UNAUTHORIZED,
            "a linked network's relay lands its own headers, deliveries and acks, and nothing else",
        ));
    }
    hosted::submit(ctx, &op)
        .await
        .map_err(program::kernel::refusal_from)
}
