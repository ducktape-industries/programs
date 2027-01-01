//! connect's door: a node that places connect answers each plain HTTP request on connect's lane, OAuth
//! (`oauth.rs`, its two pages in `pages.rs`) and MCP (`mcp.rs`, what an op answers later in
//! `calls.rs`), on the request's own stream (`wire.rs`), signing only connect's ops.
#[macro_use(say)]
extern crate design as _;

mod calls;
mod hosted;
mod mcp;
mod oauth;
mod pages;
#[cfg(test)]
mod tests;
mod wire;

use abi::role::halo::{Arrived, Event, Heads, StreamId};
use connect::{LANE, PROGRAM};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};
use serde_json::json;

use wire::{Answer, Asked};

const RESOURCE: &str = "/.well-known/oauth-protected-resource";
const RESOURCE_OF_MCP: &str = "/.well-known/oauth-protected-resource/mcp";
const SERVER: &str = "/.well-known/oauth-authorization-server";
const OPENID: &str = "/.well-known/openid-configuration";
const KEYS: &str = "/jwks";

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
            Event::Placed { .. } => {
                halo_role::placed_opens(&ctx, &[LANE], &connect::Op::OpenLanes).await
            }
            Event::Lane {
                lane,
                arrived: Arrived::Http { stream, asked },
            } if lane == LANE => {
                let (answer, handed) = served(&ctx, stream, Asked::of(&asked)).await?;
                wire::write(&ctx, stream, answer).await?;
                let kept_no_more = match handed {
                    Some(op) => hosted::submit(&ctx, &op).await,
                    None => Ok(()),
                };
                wire::finish(&ctx, stream).await?;
                kept_no_more
            }
            Event::Head { .. }
            | Event::Unfinished { .. }
            | Event::Lane { .. }
            | Event::Seeded { .. }
            | Event::Changed { .. }
            | Event::Cut { .. }
            | Event::Unanswered { .. } => Ok(()),
        }
    }
}

/// A product's own call is read whole, once its token is known. Everything else is asked by whoever reaches
/// the door, so it is read up to `wire::FORM_BYTES`.
async fn served(ctx: &Ctx, stream: StreamId, mut door: Asked) -> Result<mcp::Served, Error> {
    if (door.method.as_str(), door.path.as_str()) == ("POST", "/mcp") {
        let Some(session) = mcp::session(ctx, &door).await else {
            return Ok((mcp::unauthorized(&door), None));
        };
        door.body = wire::body(ctx, stream).await?;
        return Ok(mcp::answered(ctx, &door, &session).await);
    }
    let answer = match wire::body_within(ctx, stream, wire::FORM_BYTES).await? {
        Some(body) => {
            door.body = body;
            open_to_anyone(ctx, &door).await
        }
        None => wire::too_long(),
    };
    Ok((answer, None))
}

async fn open_to_anyone(ctx: &Ctx, door: &Asked) -> Answer {
    let served = match (door.method.as_str(), door.path.as_str()) {
        ("GET", RESOURCE | RESOURCE_OF_MCP) => Ok(oauth::resource(door)),
        ("GET", SERVER | OPENID) => Ok(oauth::server(door)),
        ("GET", KEYS) => Ok(oauth::keys()),
        ("POST", "/register") => oauth::register(door),
        ("GET", "/authorize") => oauth::form(ctx, door).await,
        ("POST", "/authorize") => oauth::asked(ctx, door).await,
        ("GET", "/authorize/continue") => oauth::resumed(ctx, door).await,
        ("GET", "/authorize/standing") => oauth::told(ctx, door).await,
        ("POST", "/token") => oauth::token(ctx, door).await,
        ("POST", "/revoke") => oauth::revoke(ctx, door).await,
        (_, "/mcp") => Ok(Answer::empty(405).with("allow", "POST")),
        _ => Ok(Answer::json(404, &json!({ "error": "not_found" }))),
    };
    match served {
        Ok(answer) | Err(answer) => answer,
    }
}

design::sentences!();
