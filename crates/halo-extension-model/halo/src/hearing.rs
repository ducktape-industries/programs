//! A listener on the live-model-feed lane: the ask its app signed (`program::lane_follow`) names the
//! attempt, model says whether the key's account may hear it here, and the halo then writes the
//! attempt's feed on the stream from its first byte. Anyone else's stream ends with nothing said.
use abi::Scheme;
use abi::role::halo::{LaneAsk, StreamId};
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

pub(crate) async fn asked(ctx: &Ctx, node: &[u8], stream: StreamId) -> Result<(), Error> {
    let body = hosted::lane_read(ctx, stream).await?;
    let followed: Followed = decoded(contract::PROGRAM, "Followed", &body)?;
    let hearing: Hearing = decoded(contract::PROGRAM, "Hearing", &followed.ask)?;
    let env = ctx.env();
    let lane = feed::lane(&env.program);
    let signed = statement(&env.chain_id, &lane, node, &followed.ask);
    let admits = match admitted(ctx, node, hearing, followed.key.clone()).await? {
        Some(scheme) => ctx.verify(
            scheme,
            followed.key,
            LANE_FOLLOW,
            signed,
            followed.signature,
        )?,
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
