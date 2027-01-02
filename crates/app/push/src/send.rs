//! A sender's batch leaves through egress to the route's relay, and `HANDED` keeps how it stands: a failed
//! one is handed again, and one that is over is gone past. The relay answers which devices are gone, whose
//! registrations end, and in a header that this network reached its limit of the day.
use abi::role::halo::http;
use abi::{BlobId, HashKind};
use borsh::BorshDeserialize;
use egress_trait::{Request, WEB};
use pending_trait::Delivery;
use program::{Ctx, Error, ExecCtx, unauthorized, wrong_state};
use push_contract::{
    BATCH_HEADER, BATCH_TARGET, Handed, LIMIT_REACHED_HEADER, LimitReached, Receipt, Routed,
    Signed, Stands, header_value, never_taken,
};
use store::Item;

use crate::devices::{Retired, retire_gone};
use crate::{ROUTED, limit};

pub(crate) const HANDED: Item<Handed> = Item::new("handed");
const BODY: &str = "push-batch";
const THE_BATCH_ON_ITS_WAY_OUT: &[u8] = b"batch";

pub(crate) fn sending(ctx: &ExecCtx) -> Result<Routed, Error> {
    let route = ROUTED
        .get(ctx)?
        .ok_or_else(|| unauthorized("phone notices are off here: SetRoute turns them on"))?;
    let signer = ctx.env().signer()?;
    if signer != route.key {
        return Err(unauthorized("only the computer Routed names sends this"));
    }
    Ok(route)
}

fn asked_of(at: &str) -> (String, String) {
    let is_a_url = at.contains("://");
    match is_a_url {
        true => (WEB.into(), format!("{at}{BATCH_TARGET}")),
        false => (at.into(), BATCH_TARGET.into()),
    }
}

pub(crate) fn request(route: &Routed, signed: &Signed, body: BlobId) -> Request {
    let (service, target) = asked_of(&route.relay.at);
    Request {
        service,
        head: http::Head {
            method: http::Method::Post,
            target,
            headers: vec![(BATCH_HEADER.into(), header_value(signed))],
        },
        body: vec![body],
        delivery: Delivery::Whole,
    }
}

/// The relay took the batch, or never will. What a later relay writes behind the receipt is passed over.
fn receipt(response: &http::Response) -> Result<Receipt, Error> {
    match response.status {
        200 => Receipt::deserialize(&mut response.body.as_slice())
            .map_err(|fault| wrong_state(format!("the push relay answered no receipt: {fault}"))),
        status if never_taken(status) => Ok(Receipt { gone: Vec::new() }),
        status => Err(wrong_state(format!("the push relay answered {status}"))),
    }
}

fn limit_reached(response: &http::Response) -> Option<LimitReached> {
    let mut headers = response.headers.iter();
    let (_, said) = headers.find(|(name, _)| name.eq_ignore_ascii_case(LIMIT_REACHED_HEADER))?;
    LimitReached::read(said)
}

/// How the batch stands by what came of this try. A batch has two where no computer answered the first:
/// it is over by the answer of either, and failed by the newest alone.
fn stands(ctx: &ExecCtx, tried: &Handed, stands: Stands) -> Result<(), Error> {
    let Some(newest) = HANDED.get(ctx)? else {
        return Ok(());
    };
    let is_this_try = newest == *tried;
    let is_this_batch = (newest.key, newest.sequence) == (tried.key, tried.sequence);
    let is_told = match stands {
        Stands::Failed { .. } => is_this_try,
        Stands::Out | Stands::Over => is_this_batch,
    };
    if is_told {
        HANDED.put(ctx, &Handed { stands, ..newest });
        ctx.blob_release_lines(THE_BATCH_ON_ITS_WAY_OUT);
    }
    Ok(())
}

pub(crate) async fn send_batch(
    ctx: &Ctx,
    signed: &Signed,
    body: Vec<u8>,
    wakes: Vec<Retired>,
) -> Result<(), Error> {
    let route = sending(ctx)?;
    let tried = Handed {
        key: route.key,
        sequence: signed.header.sequence,
        at: ctx.env().height,
        stands: Stands::Out,
    };
    HANDED.put(ctx, &tried);
    let body = ctx.blob_put_on(HashKind::Sha256, BODY, body, THE_BATCH_ON_ITS_WAY_OUT)?;
    let answer = egress_trait::request(ctx, request(&route, signed, body)).await;
    match answer.and_then(|response| Ok((receipt(&response)?, limit_reached(&response)))) {
        Ok((receipt, reached)) => {
            stands(ctx, &tried, Stands::Over)?;
            limit::relay_answered(ctx, &route, reached)?;
            retire_gone(ctx, &wakes, &receipt.gone)
        }
        Err(Error { message: why, .. }) => stands(ctx, &tried, Stands::Failed { why }),
    }
}

/// This program's new code ends every run that waited, with no word to it, so a batch on its way fails here.
pub(crate) fn cut_off(ctx: &ExecCtx) -> Result<(), Error> {
    match HANDED.get(ctx)? {
        Some(tried) if tried.stands == Stands::Out => {
            let why = "this program's code changed while the batch was on its way".into();
            stands(ctx, &tried, Stands::Failed { why })
        }
        _ => Ok(()),
    }
}
