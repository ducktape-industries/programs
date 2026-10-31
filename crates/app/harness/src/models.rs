//! A provider's own list of the models its route reaches: asked through the first service of the
//! route that answers it, spelled and read by model-adapter, and kept per provider, replacing the
//! list asked before.
use ::program::{Ctx, Error, QueryCtx, not_found, wrong_state};
use abi::role::egress::{self, http};
use model_adapter::{Ask, Query, Reply};
use model_wire::{Offered, Target};
use store::{PageRequest, PageResponse};

use crate::state::{PROVIDER_MODELS, PROVIDER_ROUTES};
use crate::{ProviderModel, Wire};

const HEADER: &[u8] = b"{\"model\":\"\",\"max_tokens\":0,\"messages\":[";

pub(crate) fn listed(
    ctx: &QueryCtx,
    provider: &str,
    page: &PageRequest,
) -> Result<PageResponse<ProviderModel>, Error> {
    let models = PROVIDER_MODELS.range_of(ctx, &provider.to_owned(), page)?;
    Ok(models.map(|(_, row)| row))
}

pub(crate) async fn list(ctx: &Ctx, provider: String) -> Result<(), Error> {
    let Some(route) = PROVIDER_ROUTES.get(ctx, &provider)? else {
        return Err(not_found(format!("no route for provider {provider}")));
    };
    let mut refusals = Vec::new();
    let spelled = route
        .services
        .iter()
        .filter(|entry| entry.wire != Wire::Harness);
    for entry in spelled {
        match asked(ctx, &provider, &entry.service).await {
            Ok(offered) => {
                let count = kept(ctx, &provider, offered);
                ctx.set_return_data(abi::encode(&count));
                return Ok(());
            }
            Err(refused) => refusals.push(format!("{}: {refused}", entry.service)),
        }
    }
    Err(wrong_state(format!(
        "no service of provider {provider}'s route listed its models: {}",
        refusals.join("; ")
    )))
}

async fn asked(ctx: &Ctx, provider: &str, service: &str) -> Result<Vec<Offered>, String> {
    let provider = crate::providers::spoken(provider);
    let target = serde_json::to_vec(&Target::Unnamed).map_err(|error| error.to_string())?;
    let spell = Query::Head {
        provider: provider.to_owned(),
        ask: Ask::Models,
        header: HEADER.to_vec(),
        sealed: false,
        target,
    };
    let head = match adapter(ctx, spell)? {
        Reply::Head(head) => head,
        other => return Err(format!("model-adapter answered {other:?}")),
    };
    let method = match head.method.as_str() {
        "GET" => http::Method::Get,
        _ => http::Method::Post,
    };
    let request = egress::Op::Request {
        request: egress::Request::Http {
            service: service.to_owned(),
            head: http::Head {
                method,
                target: head.target,
                headers: head.headers,
            },
            body: Vec::new(),
        },
        delivery: egress::Delivery::Whole,
        wait: None,
    };
    let env = ctx.env();
    let role = env
        .role(abi::role::EGRESS)
        .map_err(|error| error.to_string())?
        .clone();
    let answer = ctx.call_raw(role, abi::encode(&request)).await;
    let answer = answer.map_err(|error| error.to_string())?;
    let response: http::Response = abi::decode(&answer).map_err(|error| error.to_string())?;
    let read = Query::Read {
        provider: provider.to_owned(),
        ask: Ask::Models,
        model: String::new(),
        status: response.status,
        headers: response.headers,
        body: response.body,
        now: ctx.env().time / 1000,
    };
    let read = match adapter(ctx, read)? {
        Reply::Read(read) => read,
        other => return Err(format!("model-adapter answered {other:?}")),
    };
    if read.status != 200 {
        let said = String::from_utf8_lossy(&read.body);
        return Err(format!("status {}: {said}", read.status));
    }
    serde_json::from_slice(&read.body).map_err(|error| error.to_string())
}

fn adapter(ctx: &Ctx, query: Query) -> Result<Reply, String> {
    let asked = ctx.query::<Query, Reply>(model_adapter::PROGRAM, &query);
    asked.map_err(|error| error.to_string())
}

fn kept(ctx: &Ctx, provider: &str, offered: Vec<Offered>) -> u64 {
    let held = PROVIDER_MODELS.scan(ctx, PROVIDER_MODELS.prefix_of(&provider.to_owned()));
    for (key, _) in held.unwrap_or_default() {
        PROVIDER_MODELS.remove(ctx, &key);
    }
    let mut count = 0;
    for Offered { id, name } in offered {
        let key = (provider.to_owned(), id.clone());
        let row = ProviderModel {
            provider: provider.to_owned(),
            id,
            name,
        };
        PROVIDER_MODELS.put(ctx, &key, &row);
        count += 1;
    }
    count
}
