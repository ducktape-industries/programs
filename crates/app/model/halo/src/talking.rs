//! The words of a talk told to this computer, over the lane `<model's name>/talk`: an app of the person's
//! whose words they are brings them for a round, or what the person said since that round was asked, while the
//! chain says that nobody told them yet. The key it signs with has to act as that person, and the words come
//! sealed to this computer. The run that hears them ends with the app's stream, so it hands them on to the one
//! that answers (`holding`) and says nothing back: the chain says that the round is told.
use abi::role::halo::{LaneAsk, Placement, StreamId};
use contract::feed::Hearing;
use contract::talk::{self, Talk, Telling, Told};
use contract::{Query, Reply};
use program::lane_follow::Followed;
use program::{Ctx, Error, decoded, unexpected_reply, wrong_state};

use crate::reply::Replying;
use crate::{hearing, holding, hosted};

/// What an ask is beside the words it brings.
const BESIDE: usize = 64 * 1024;
const KEEPS_NONE: &str = "this computer lets model keep no secrets, which a talk nobody on the workspace reads needs: its owner lets it on the Computers screen";
const UNTOLD: &str =
    "none of your devices could tell the computer that answers what was said: ask again";

async fn telling(
    ctx: &Ctx,
    node: &[u8],
    at: Hearing,
    key: Vec<u8>,
) -> Result<Option<Telling>, Error> {
    let program = ctx.env().program.clone();
    let asked = Query::MayTell {
        call: at.call,
        turn: at.turn,
        node: node.to_vec(),
        key,
    };
    match hosted::asked_from(ctx, at.since, &program, &asked).await? {
        Reply::MayTell(telling) => Ok(telling),
        other => Err(unexpected_reply(&program, "MayTell", &other)),
    }
}

/// The attempt that whoever signed `followed` may tell the words of. None for anybody else.
async fn admitted(
    ctx: &Ctx,
    node: &[u8],
    at: Hearing,
    followed: Followed,
) -> Result<Option<Telling>, Error> {
    let Some(telling) = telling(ctx, node, at, followed.key.clone()).await? else {
        return Ok(None);
    };
    let lane = talk::lane(&ctx.env().program);
    let is_theirs = hearing::is_signed(ctx, (&lane, node), telling.scheme, followed)?;
    Ok(is_theirs.then_some(telling))
}

pub(crate) async fn asked(ctx: &Ctx, on: &Placement, stream: StreamId) -> Result<(), Error> {
    let body = hosted::lane_read(ctx, stream, talk::MOST + BESIDE).await?;
    let followed: Followed = decoded(contract::PROGRAM, "Followed", &body)?;
    let talk: Talk = decoded(contract::PROGRAM, "Talk", &followed.ask)?;
    if let Some(Telling { attempt, .. }) = admitted(ctx, &on.node, talk.at(), followed).await? {
        let mut replying = Replying::new(attempt, false);
        match talk {
            Talk::Brings { told, upto, .. } => brought(ctx, on, replying, (told, upto)).await?,
            Talk::CannotTell { .. } => replying.failed(ctx, UNTOLD.to_owned()).await?,
        }
    }
    let ends = LaneAsk::Finish { stream };
    hosted::lane(ctx, &ends).await.map(drop)
}

async fn opened(ctx: &Ctx, told: Vec<u8>) -> Result<Vec<u8>, Error> {
    let told = hosted::opened(ctx, told).await?;
    decoded::<Told>(contract::PROGRAM, "Told", &told).map(|_| told)
}

/// Hands on what was told. Where that can't be, the round it was told for fails, and one that is answered
/// already goes on: the next holds what it was told beside, and is told whole.
async fn brought(
    ctx: &Ctx,
    on: &Placement,
    mut replying: Replying,
    (told, upto): (Vec<u8>, Option<u64>),
) -> Result<(), Error> {
    let attempt = replying.attempt.clone();
    let handed = async {
        if !hosted::keeps_secrets(on) {
            return Err(wrong_state(KEEPS_NONE));
        }
        let told = opened(ctx, told).await?;
        holding::handed(ctx, &on.node, (attempt, upto), &told).await
    };
    match handed.await {
        Err(why) if upto.is_none() => replying.failed(ctx, why.message).await,
        handed => handed,
    }
}
