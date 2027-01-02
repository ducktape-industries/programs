//! crashes' placed code. Its door takes one JSON report in a plain HTTP POST from an app anywhere, asks crashes
//! whether it is of something made here, and keeps it in this placement's own folder (`kept`). Of what comes
//! over it the network is told one thing alone: that something is unread. It answers the reads its computer is
//! asked for.
mod kept;
mod sent;
#[cfg(test)]
mod tests;

use abi::open::Open;
use abi::role::halo::{
    Arrived, Event, HOLD, Heads, HttpAsked, LAND, PLACEMENT, Placement, QUERY, QueryAsk,
};
use crashes_contract::{Found, LANE, Op, PROGRAM, Page, Query, Reply, Report, Takes};
use halo_http::Answer;
use halo_queue::{Call, Come};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, decoded, unexpected_reply};
use sent::Sending;

const MOST_BYTES: usize = 16 * 1024;

pub struct Door;

impl Program for Door {
    const NAME: &'static str = PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Placed for Door {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for Door {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => {
                halo_role::placed_opens(&ctx, &[LANE], &Op::OpenLanes).await?;
                let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
                let placement: Placement = decoded(PLACEMENT, "Placement", &answer)?;
                halo_queue::placed_follow_assigned(&ctx, &placement.node).await?;
                alone(&ctx).await?;
                kept::tell_again(&ctx).await
            }
            Event::Lane {
                lane,
                arrived: Arrived::Http { stream, asked },
            } if lane == LANE => {
                let answer = match halo_http::body_within(&ctx, stream, MOST_BYTES).await? {
                    Some(body) => answered(&ctx, &asked, &body).await,
                    None => plain(413, "a report is 16 KiB at most"),
                };
                halo_http::answer(&ctx, stream, answer).await
            }
            event => {
                let Some(assigned) = halo_queue::placed_assigned(&ctx, event)? else {
                    return Ok(());
                };
                let mut ended = Ok(());
                for (call, come) in assigned.each() {
                    ended = ended.and(read(&ctx, call, come).await);
                }
                ended
            }
        }
    }
}

/// One run of this placement at a time from here on, so that two reports never take one number and none comes
/// between a read of the newest and the word that nothing is unread.
async fn alone(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, Vec::new()).await.map(drop)
}

async fn land(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let landing = (ctx.env().program.clone(), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&landing)).await.map(drop)
}

async fn read(ctx: &Ctx, call: Call, come: Come) -> Result<(), Error> {
    alone(ctx).await?;
    let page = match come {
        Come::Due | Come::Left => page(ctx, &call).await.map_err(|error| error.message),
        Come::Refused(why) => Err(why),
    };
    let found = page.map_or_else(Found::Failed, |page| Found::Page(Open::from(page)));
    let id = call.id;
    land(ctx, &Op::Answer { id, found }).await
}

async fn page(ctx: &Ctx, call: &Call) -> Result<Page, Error> {
    let from = decoded(PROGRAM, "Read", &call.ask)?;
    kept::page(ctx, from).await
}

fn plain(status: u16, said: &str) -> Answer {
    let said = said.as_bytes().to_vec();
    Answer::typed(status, "text/plain; charset=utf-8", said)
}

async fn answered(ctx: &Ctx, asked: &HttpAsked, body: &[u8]) -> Answer {
    let is_a_report = asked.method.eq_ignore_ascii_case("POST") && asked.path == "/";
    if !is_a_report {
        return plain(
            404,
            "POST a crash report to this address, with nothing after it",
        );
    }
    let sending = match sent::sending(body) {
        Ok(sending) => sending,
        Err(refused) => return plain(400, &refused.message),
    };
    let taken = taken(ctx, sending).await;
    taken.unwrap_or_else(|_| plain(503, "the report could not be taken now"))
}

async fn taken(ctx: &Ctx, sending: Sending) -> Result<Answer, Error> {
    if let Takes::NotOurs { why } = takes(ctx, &sending.report).await? {
        return Ok(plain(403, &why));
    }
    alone(ctx).await?;
    kept::take(ctx, sending).await?;
    Ok(Answer::empty(200))
}

async fn takes(ctx: &Ctx, report: &Report) -> Result<Takes, Error> {
    let asked = Query::Takes {
        app: report.app.clone(),
        program: report.program.clone(),
    };
    let ask = QueryAsk {
        program: ctx.env().program.clone(),
        query: abi::encode(&asked),
    };
    let answer = ctx.call_raw(QUERY, abi::encode(&ask)).await?;
    match decoded::<Reply>(PROGRAM, "Reply", &answer)? {
        Reply::Takes(takes) => Ok(takes),
        other => Err(unexpected_reply(PROGRAM, "Takes", &other)),
    }
}
