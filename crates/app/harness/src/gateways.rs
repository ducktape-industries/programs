//! Sealed model gateways: an egress service that opens a turn sealed to its key, asks its model on
//! the accounts it holds and seals the answer to the one-time key the turn names. A conversation
//! its agent keeps outside harness asks a model through one (`Ask`) and keeps the sealed answer.
use ::program::{Ctx, Error, ExecCtx, HashKind, QueryCtx, invalid, not_found, unauthorized};
use egress_contract::{self as egress, http};
use store::{PageRequest, PageResponse};

use crate::state::{GATEWAYS, SEALED_ANSWERS};
use crate::{Gateway, SealedAnswer, Usage};

const ONE_TIME_KEY: usize = 32;
const UNANSWERED: u16 = 502;

pub(crate) fn gateway(ctx: &QueryCtx, name: &str) -> Result<Option<Gateway>, Error> {
    GATEWAYS.get(ctx, &name.to_owned())
}

pub(crate) fn gateways(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Gateway>, Error> {
    Ok(GATEWAYS.range(ctx, page)?.map(|(_, row)| row))
}

pub(crate) fn sealed_answer(ctx: &QueryCtx, thread: u64) -> Result<Option<SealedAnswer>, Error> {
    SEALED_ANSWERS.get(ctx, &thread)
}

pub(crate) fn forget(ctx: &ExecCtx, thread: u64) {
    SEALED_ANSWERS.remove(ctx, &thread);
}

pub(crate) fn set(
    ctx: &ExecCtx,
    name: String,
    service: String,
    key: [u8; 32],
    model: String,
) -> Result<(), Error> {
    crate::network_context::by_the_vote_or_the_names_holder(ctx, "names a sealed gateway")?;
    let named = crate::providers::lowercase_name(&name);
    if !named {
        return Err(invalid(
            "a gateway's name is lowercase letters, digits, -, _ and .",
        ));
    }
    let reserved = egress::RESERVED.contains(&service.as_str());
    let registered_name = crate::providers::lowercase_name(&service);
    let reaches_a_registered_service = registered_name && !reserved;
    if !reaches_a_registered_service {
        return Err(invalid(
            "a gateway is a registered egress service, not http or relay",
        ));
    }
    if model.is_empty() {
        return Err(invalid("a gateway names the model it asks"));
    }
    let row = Gateway {
        name: name.clone(),
        service,
        key,
        model,
    };
    GATEWAYS.put(ctx, &name, &row);
    Ok(())
}

pub(crate) async fn ask(
    ctx: &Ctx,
    thread: u64,
    name: String,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    let row = crate::external::kept_outside(ctx, thread)?;
    let Some(gateway) = GATEWAYS.get(ctx, &name)? else {
        return Err(not_found(format!("no gateway {name}")));
    };
    let Some((turn, _)) = sealed.split_first_chunk::<ONE_TIME_KEY>() else {
        return Err(invalid(
            "a sealed turn starts with the 32-byte one-time key it was sealed with",
        ));
    };
    let turn = *turn;
    let services = [gateway.service.as_str()];
    if let Some(refused) = crate::providers::refused_to(ctx, services, row.agent, row.manager)? {
        return Err(unauthorized(refused));
    }
    let held_while_asked = crate::turns::held_on(thread, &[b"gateway/".as_slice(), &turn].concat());
    let part = ctx.blob_put_on(
        HashKind::Sha256,
        crate::PART,
        sealed,
        held_while_asked.clone(),
    )?;
    let request = egress::Op::Request {
        request: egress::Request::Http {
            service: gateway.service,
            head: http::Head {
                method: http::Method::Post,
                target: model_wire::SEALED_TURN.to_owned(),
                headers: Vec::new(),
            },
            body: vec![part],
        },
        delivery: egress::Delivery::Whole,
        wait: None,
    };
    let program = crate::turns::bound(ctx)?;
    let answered = match ctx.call_raw(program, abi::encode(&request)).await {
        Ok(answer) => abi::decode::<http::Response>(&answer).map_err(|fault| {
            format!(
                "egress answered gateway {name} with no HTTP answer: {}",
                fault.sentence
            )
        }),
        Err(error) => Err(format!(
            "gateway {name} was not answered: {}: {}",
            error.code, error.message
        )),
    };
    ctx.blob_release_lines(held_while_asked);
    let ask = SEALED_ANSWERS
        .get(ctx, &thread)?
        .map_or(0, |answered| answered.ask + 1);
    let answer = match answered {
        Ok(response) => {
            if let Some(usage) = reported_usage(&response.headers) {
                crate::tallies::turned(ctx, thread, &usage)?;
            }
            SealedAnswer {
                ask,
                turn,
                status: response.status,
                body: response.body,
            }
        }
        Err(unanswered) => SealedAnswer {
            ask,
            turn,
            status: UNANSWERED,
            body: unanswered.into_bytes(),
        },
    };
    SEALED_ANSWERS.put(ctx, &thread, &answer);
    ctx.set_return_data(abi::encode(&ask));
    Ok(())
}

fn reported_usage(headers: &[(String, String)]) -> Option<Usage> {
    let (_, value) = headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(model_wire::USAGE_HEADER))?;
    let usage: model_wire::Usage = serde_json::from_str(value).ok()?;
    Some(Usage {
        input: usage.input,
        output: usage.output,
        cache_read: usage.cache_read,
        cache_write: usage.cache_write,
    })
}
