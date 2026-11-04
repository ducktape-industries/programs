//! A model service's endpoint, run by a halo node: harness's ask in the harness wire is spelled in
//! its provider's wire, sent as an account the node keeps in the service's secrets, and its answer
//! read back, a turn's events streamed as they fold.
mod accounts;
mod answer;
mod hosted;
mod split;

use abi::role::egress::{Request, RequestRow};
use program::{Awaiting, Ctx, Error, Program, QueryCtx, invalid};

const HARNESS: &str = "harness";

pub struct ModelEndpoint;

impl Program for ModelEndpoint {
    const NAME: &'static str = "model-endpoint";
    type Op = (RequestRow, Vec<u8>);
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for ModelEndpoint {
    async fn execute(ctx: Ctx, (row, body): (RequestRow, Vec<u8>)) -> Result<(), Error> {
        let Request::Http { service, head, .. } = &row.request else {
            return Err(invalid("a model endpoint answers http requests only"));
        };
        let from_harness = row.requester == HARNESS;
        if !from_harness {
            return Err(invalid(format!(
                "{service} answers harness's requests only, and this one is {}'s",
                row.requester
            )));
        }
        answer::answer(&ctx, service, head, &body).await
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(ModelEndpoint);

#[cfg(test)]
mod tests;
