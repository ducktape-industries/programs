//! An agent's tools on the computer a halo node runs on: bash, stop, read, write, edit, grep and
//! glob in the folder the service's settings name, each call checked first against the chain: made
//! by harness, and sent by an active agent the settings name and their manager still manages.
mod answer;
mod check;
mod files;
mod hosted;
mod runs;
mod search;

use abi::role::egress::{Request, RequestRow};
use program::{Awaiting, Ctx, Error, Program, QueryCtx, invalid};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use answer::{Refused, Whole};

pub struct HarnessExtensionLocal;

impl Program for HarnessExtensionLocal {
    const NAME: &'static str = "harness-extension-local";
    type Op = (RequestRow, Vec<u8>);
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BashArgs {
    command: String,
    background: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StopArgs {
    id: u64,
}

fn args<T: DeserializeOwned>(body: &[u8]) -> Result<T, Refused> {
    serde_json::from_slice(body)
        .map_err(|error| Refused::new(400, format!("the body does not read: {error}")))
}

/// What one call answers: whole, or a command whose run it streams.
pub(crate) enum Outcome {
    Whole(Whole),
    Streamed(u64),
}

async fn routed(
    ctx: &Ctx,
    checked: &check::Checked,
    path: &str,
    body: &[u8],
) -> Result<Outcome, Refused> {
    let whole = match path {
        "/v1/bash" => {
            let BashArgs {
                command,
                background,
            } = args(body)?;
            return runs::bash(ctx, checked, &command, background.unwrap_or(false)).await;
        }
        "/v1/stop" => {
            let StopArgs { id } = args(body)?;
            runs::stop(ctx, id).await?
        }
        "/v1/read" => files::read(ctx, args(body)?).await?,
        "/v1/write" => files::write(ctx, args(body)?).await?,
        "/v1/edit" => files::edit(ctx, args(body)?).await?,
        "/v1/grep" => search::grep(ctx, args(body)?).await?,
        "/v1/glob" => search::glob(ctx, args(body)?).await?,
        other => return Err(Refused::new(404, format!("nothing answers POST {other}"))),
    };
    Ok(Outcome::Whole(whole))
}

impl Awaiting for HarnessExtensionLocal {
    async fn execute(ctx: Ctx, (row, body): (RequestRow, Vec<u8>)) -> Result<(), Error> {
        let Request::Http { service, head, .. } = &row.request else {
            return Err(invalid(
                "harness-extension-local answers http requests only",
            ));
        };
        let checked = match check::checked(&ctx, &row, service, head).await {
            Ok(checked) => checked,
            Err(refused) => {
                let every = check::every(head).ok().flatten();
                answer::refused(&ctx, &refused, every.is_some());
                return Ok(());
            }
        };
        let path = head.target.split('?').next().unwrap_or_default();
        let posted = matches!(head.method, abi::role::egress::http::Method::Post);
        let outcome = match posted {
            true => routed(&ctx, &checked, path, &body).await,
            false => Err(Refused::new(
                404,
                format!("nothing answers {:?} {path}", head.method),
            )),
        };
        let streamed = checked.every.is_some();
        match outcome {
            Ok(Outcome::Whole(whole)) => answer::whole(&ctx, &whole, streamed),
            Ok(Outcome::Streamed(id)) => runs::streamed(&ctx, id, checked.every).await,
            Err(refused) => answer::refused(&ctx, &refused, streamed),
        }
        Ok(())
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(HarnessExtensionLocal);

#[cfg(test)]
mod tests;
