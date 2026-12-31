//! A listener on the live-model-feed lane: the ask its app signed (`program::lane_follow`) names the
//! attempt, model says whether the key's account may hear it here, and the halo then writes the
//! attempt's feed on the stream from its first byte. Anyone else's stream ends with nothing said.
use abi::role::halo::{LaneAsk, StreamId};
use abi::{BLOCK_BYTES, Scheme};
use contract::feed::{self, Hearing};
use contract::{Query, Reply};
use program::lane_follow::{Followed, LANE_FOLLOW, statement};
use program::{Ctx, Error, decoded, unexpected_reply};

use crate::hosted;

async fn admitted(
    ctx: &Ctx,
    node: &[u8],
    hearing: Hearing,
    key: Vec<u8>,
) -> Result<Option<Scheme>, Error> {
    let program = ctx.env().program.clone();
    let asked = Query::MayHear {
        call: hearing.call,
        turn: hearing.turn,
        node: node.to_vec(),
        key,
    };
    match hosted::asked_from(ctx, hearing.since, &program, &asked).await? {
        Reply::MayHear(scheme) => Ok(scheme),
        other => Err(unexpected_reply(&program, "MayHear", &other)),
    }
}

/// Whether the key that `followed` names signed it for this lane of this node.
pub(crate) fn is_signed(
    ctx: &Ctx,
    (lane, node): (&str, &[u8]),
    scheme: Scheme,
    Followed {
        ask,
        key,
        signature,
        ..
    }: Followed,
) -> Result<bool, Error> {
    let signed = statement(&ctx.env().chain_id, lane, node, &ask);
    ctx.verify(scheme, key, LANE_FOLLOW, signed, signature)
}

pub(crate) async fn asked(ctx: &Ctx, node: &[u8], stream: StreamId) -> Result<(), Error> {
    let body = hosted::lane_read(ctx, stream, BLOCK_BYTES).await?;
    let followed: Followed = decoded(contract::PROGRAM, "Followed", &body)?;
    let hearing: Hearing = decoded(contract::PROGRAM, "Hearing", &followed.ask)?;
    let lane = feed::lane(&ctx.env().program);
    let admits = match admitted(ctx, node, hearing, followed.key.clone()).await? {
        Some(scheme) => is_signed(ctx, (&lane, node), scheme, followed)?,
        None => false,
    };
    let answer = match admits {
        true => LaneAsk::Hear {
            feed: feed::named(hearing.call, hearing.turn),
            stream,
        },
        false => LaneAsk::Finish { stream },
    };
    hosted::lane(ctx, &answer).await.map(drop)
}
