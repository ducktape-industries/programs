//! A whole request to a health endpoint reads what its halo's node says of the chain, and nothing else of it.
#[cfg(test)]
mod tests;

use abi::role::halo::http::{Head, Method, Response};
use abi::role::halo::{HEALTH, HealthAsk};
use egress_contract::{Request, RequestRow};
use program::{Ctx, Error, invalid};

fn ask(head: &Head) -> Result<HealthAsk, Error> {
    let from = head.target.strip_prefix("/?since=").map(str::parse);
    let since = match (&head.method, head.target.as_str(), from) {
        (Method::Get, "/", _) => None,
        (Method::Get, _, Some(Ok(since))) => Some(since),
        _ => {
            let answered = "a node's health answers a whole GET / or GET /?since=<block>";
            return Err(invalid(answered));
        }
    };
    Ok(HealthAsk { since })
}

pub(crate) async fn read(ctx: &Ctx, row: &RequestRow) -> Result<Response, Error> {
    let Request::Http { head, .. } = &row.request else {
        return Err(invalid("expected an HTTP request"));
    };
    if !row.delivery.whole() {
        return Err(invalid("a node's health is answered whole"));
    }
    let bytes = ctx.call_raw(HEALTH, abi::encode(&ask(head)?)).await?;
    abi::decode(&bytes).map_err(program::kernel::error_from)
}
