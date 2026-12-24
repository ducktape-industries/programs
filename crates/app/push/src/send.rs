//! A sender's batch leaves through egress to the route's relay, and the relay's receipt names the
//! wakes whose provider called the device gone, which retire their registrations. A batch the relay
//! will never take ends here with no receipt.
use abi::{BlobId, HashKind};
use egress_contract::{Delivery, HTTP, Op as Egress, Request, http};
use program::{Ctx, Error, ExecCtx, unauthorized, wrong_state};
use push_contract::{
    BATCH_HEADER, BATCH_TARGET, Receipt, Routed, Signed, header_value, never_taken,
};

use crate::ROUTED;
use crate::devices::{Retired, retire_gone};

const BODY: &str = "push-batch";
const THE_BATCH_ON_ITS_WAY_OUT: &[u8] = b"batch";

pub(crate) fn sending(ctx: &ExecCtx) -> Result<Routed, Error> {
    let route = ROUTED
        .get(ctx)?
        .ok_or_else(|| unauthorized("this network has no push sender"))?;
    let signer = ctx.env().signer()?;
    if signer != route.key {
        return Err(unauthorized(
            "only the sending node hands the relay a batch",
        ));
    }
    Ok(route)
}

fn asked_of(at: &str) -> (String, String) {
    let is_a_url = at.contains("://");
    match is_a_url {
        true => (HTTP.into(), format!("{at}{BATCH_TARGET}")),
        false => (at.into(), BATCH_TARGET.into()),
    }
}

pub(crate) fn request(route: &Routed, signed: &Signed, body: BlobId) -> Egress {
    let (service, target) = asked_of(&route.relay.at);
    Egress::Request {
        request: Request::Http {
            service,
            head: http::Head {
                method: http::Method::Post,
                target,
                headers: vec![(BATCH_HEADER.into(), header_value(signed))],
            },
            body: vec![body],
        },
        delivery: Delivery::Whole,
        wait: None,
    }
}

pub(crate) async fn send(
    ctx: &Ctx,
    signed: &Signed,
    body: BlobId,
    wakes: Vec<Retired>,
) -> Result<(), Error> {
    let route = sending(ctx)?;
    let egress = ctx.env().role(abi::role::EGRESS)?.clone();
    let answer = ctx
        .call_raw(egress, abi::encode(&request(&route, signed, body)))
        .await?;
    let response: http::Response = abi::decode(&answer).map_err(|fault| {
        wrong_state(format!(
            "egress answered the push relay with no HTTP answer: {}",
            fault.sentence
        ))
    })?;
    if never_taken(response.status) {
        return Ok(());
    }
    if response.status != 200 {
        return Err(wrong_state(format!(
            "the push relay answered {}",
            response.status
        )));
    }
    let receipt: Receipt = abi::decode(&response.body).map_err(|fault| {
        wrong_state(format!(
            "the push relay answered no receipt: {}",
            fault.sentence
        ))
    })?;
    retire_gone(ctx, &wakes, &receipt.gone)
}

pub(crate) async fn send_batch(
    ctx: &Ctx,
    signed: &Signed,
    body: Vec<u8>,
    wakes: Vec<Retired>,
) -> Result<(), Error> {
    let body = ctx.blob_put_on(HashKind::Sha256, BODY, body, THE_BATCH_ON_ITS_WAY_OUT)?;
    send(ctx, signed, body, wakes).await?;
    ctx.blob_release_lines(THE_BATCH_ON_ITS_WAY_OUT);
    Ok(())
}
