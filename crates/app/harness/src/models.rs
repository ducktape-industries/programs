//! A provider's own list of the models its route reaches: the harness wire's `GET /models` asked of
//! the first service of the route that answers it, and kept per provider, replacing the list asked
//! before.
use ::program::{Ctx, Error, QueryCtx, not_found, wrong_state};
use abi::role::egress::{self, http};
use model_wire::{LISTED, Offered};
use store::{PageRequest, PageResponse};

use crate::ProviderModel;
use crate::state::{PROVIDER_MODELS, PROVIDER_ROUTES};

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
    let speaking = route
        .services
        .iter()
        .filter(|entry| entry.wire.speaks_harness_wire());
    for entry in speaking {
        match asked(ctx, &entry.service).await {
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

async fn asked(ctx: &Ctx, service: &str) -> Result<Vec<Offered>, String> {
    let request = egress::Op::Request {
        request: egress::Request::Http {
            service: service.to_owned(),
            head: http::Head {
                method: http::Method::Get,
                target: LISTED.to_owned(),
                headers: Vec::new(),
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
    if response.status != 200 {
        let said = String::from_utf8_lossy(&response.body);
        return Err(format!("status {}: {said}", response.status));
    }
    serde_json::from_slice(&response.body).map_err(|error| error.to_string())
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
