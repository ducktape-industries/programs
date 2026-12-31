//! A request whose words stand encrypted, over the lane `<model's name>/talk`: an app of the person's whose
//! words they are brings them, the first run to say the attempt's feed answers it there, and each app that
//! hears the whole answer may have it landed, encrypted. The key an app signs with has to act as that
//! person, the words come sealed to this computer, and the answer goes back signed by it, so what lands is
//! what it made whichever app encrypted it. Nothing of it stays here once the run is over.
use abi::Scheme;
use abi::role::halo::http::Response;
use abi::role::halo::{LaneAsk, Placement, StreamId};
use contract::feed::{self, Hearing};
use contract::talk::{self, Landed, OwnAsk, PURPOSE, Signed, Talk, Telling, Told};
use contract::{Answer, Ask, Op, Query, Reply, Report};
use encryption_role::{KEY_BEHIND, Sealed};
use harness_provider_trait::LookedUp;
use program::lane_follow::Followed;
use program::view_sign::{VIEW_SIGN, statement};
use program::{Ctx, Error, code, decoded, invalid, unexpected_reply};
use sealed_words::filled;

use crate::reply::Replying;
use crate::speaking::Speaking;
use crate::words::Words;
use crate::{answer, hearing, hosted, lookups};

/// What an ask is beside the words it brings.
const BESIDE: usize = 64 * 1024;
const KEEPS_NONE: &str = "this computer lets model keep no secrets, which a talk nobody on the network reads needs: its owner lets it on the Nodes screen";
const ENDED: &str = "the answer ended before it was whole: ask again";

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

async fn ends(ctx: &Ctx, stream: StreamId) -> Result<(), Error> {
    hosted::lane(ctx, &LaneAsk::Finish { stream })
        .await
        .map(drop)
}

pub(crate) async fn asked(ctx: &Ctx, on: &Placement, stream: StreamId) -> Result<(), Error> {
    let body = hosted::lane_read(ctx, stream, talk::MOST + BESIDE).await?;
    let followed: Followed = decoded(contract::PROGRAM, "Followed", &body)?;
    let talk: Talk = decoded(contract::PROGRAM, "Talk", &followed.ask)?;
    let at = talk.at();
    let Some(telling) = telling(ctx, &on.node, at, followed.key.clone()).await? else {
        return ends(ctx, stream).await;
    };
    let lane = talk::lane(&ctx.env().program);
    if !hearing::is_signed(ctx, (&lane, &on.node), telling.scheme, followed)? {
        return ends(ctx, stream).await;
    }
    match talk {
        Talk::Brings { told, .. } => brought(ctx, on, (at, telling), told, stream).await,
        Talk::Lands { signed, sealed, .. } => {
            let landed = landed(ctx, on, telling, signed, sealed).await;
            let landed = landed.unwrap_or_else(|why| Landed::Refused(why.message));
            let bytes = abi::encode(&landed);
            hosted::lane(ctx, &LaneAsk::Write { stream, bytes }).await?;
            ends(ctx, stream).await
        }
        Talk::Broke { .. } => {
            if !Speaking::is_said(ctx, &telling.attempt).await {
                let replying = &mut Replying::new(telling.attempt, false);
                replying.broke(ctx, ENDED.to_owned()).await?;
            }
            ends(ctx, stream).await
        }
    }
}

async fn opened(ctx: &Ctx, told: Vec<u8>) -> Result<Told, Error> {
    decoded(contract::PROGRAM, "Told", &hosted::opened(ctx, told).await?)
}

/// Answers what `told` brings, heard by the app of this `stream` and every other that brings the same
/// attempt: whichever run says the feed first answers, and the others only have their stream hear it.
async fn brought(
    ctx: &Ctx,
    on: &Placement,
    (at, Telling { call, attempt, .. }): (Hearing, Telling),
    told: Vec<u8>,
    stream: StreamId,
) -> Result<(), Error> {
    let mut replying = Replying::new(attempt, false);
    if !hosted::keeps_secrets(on) {
        replying.failed(ctx, KEEPS_NONE.to_owned()).await?;
        return ends(ctx, stream).await;
    }
    let told = match opened(ctx, told).await {
        Ok(told) => told,
        Err(why) => {
            replying.failed(ctx, why.message).await?;
            return ends(ctx, stream).await;
        }
    };
    let ask: Ask = decoded(contract::PROGRAM, "Ask", &call.ask)?;
    let Some(OwnAsk { own, looks_up }) = ask.own.0.clone() else {
        return Err(invalid(
            "an app tells the words of a request that has them encrypted",
        ));
    };
    let hears = LaneAsk::Hear {
        feed: feed::named(at.call, at.turn),
        stream,
    };
    hosted::lane(ctx, &hears).await?;
    let begun = talk::begun(&own, &told, hosted::drawn(ctx).await?);
    let speaking = Speaking::encrypted(ctx, &replying.attempt, &told.key, &begun).await;
    let speaking = match speaking {
        Ok(speaking) => speaking,
        Err(refused) if refused.code == code::WRONG_STATE => return Ok(()),
        Err(refused) => return replying.failed(ctx, refused.message).await,
    };
    let words = Words::told(own, &told, hosted::drawn(ctx).await?);
    drop(told);
    replying.tells(words, speaking);
    let answered = match looks_up {
        Some(lookup) => lookups::answered(ctx, &call.requester, &lookup, &mut replying).await,
        None => answer::answer(ctx, &call, &ask, &mut replying).await,
    };
    crate::ended(ctx, &call, &mut replying, answered).await
}

/// Lands what this computer signed, with what an app encrypted in its blank parts.
async fn landed(
    ctx: &Ctx,
    on: &Placement,
    Telling { call, attempt, .. }: Telling,
    Signed { report, signature }: Signed,
    sealed: Vec<Sealed>,
) -> Result<Landed, Error> {
    let message = Signed::message(&attempt, &report);
    let signed = statement(&ctx.env().program, PURPOSE, &message);
    let node = on.node.clone();
    if !ctx.verify(Scheme::Ed25519, node, VIEW_SIGN, signed, signature)? {
        return Ok(Landed::Refused(
            "this computer made no such answer".to_owned(),
        ));
    }
    let report: Report = decoded(contract::PROGRAM, "Report", &report)?;
    let ask: Ask = decoded(contract::PROGRAM, "Ask", &call.ask)?;
    let looks_up = ask.own.0.is_some_and(|own| own.looks_up.is_some());
    let Some(report) = whole(report, looks_up, sealed) else {
        return Ok(Landed::Refused(
            "each blank part of the answer takes what an app made of its text, in their order"
                .to_owned(),
        ));
    };
    match hosted::land(ctx, &Op::Report { attempt, report }).await {
        Ok(_) => Ok(Landed::Over),
        Err(refused) if refused.code == KEY_BEHIND => Ok(Landed::KeyBehind),
        Err(refused) => Ok(Landed::Refused(refused.message)),
    }
}

/// `report` with `sealed` in the blank parts of its answer. None unless there are as many of both.
fn whole(report: Report, looks_up: bool, sealed: Vec<Sealed>) -> Option<Report> {
    let Report::Answer(Answer::Output(output), evidence) = report else {
        return None;
    };
    let mut sealed = sealed.into_iter();
    let mut filled = |text: &str| filled(text, &mut || sealed.next());
    let output = match looks_up {
        true => {
            let looked_up: LookedUp = abi::decode(&output).ok()?;
            let found = filled(&looked_up.found)?;
            abi::encode(&LookedUp { found, ..looked_up })
        }
        false => {
            let response: Response = abi::decode(&output).ok()?;
            let body = filled(std::str::from_utf8(&response.body).ok()?)?;
            abi::encode(&Response {
                body: body.into_bytes(),
                ..response
            })
        }
    };
    let is_whole = sealed.next().is_none();
    is_whole.then_some(Report::Answer(Answer::Output(output), evidence))
}
