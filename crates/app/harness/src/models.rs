//! A provider's own list of the models its accounts reach: the harness wire's `GET /models` asked
//! of model for the provider, which picks a ready account, and kept per provider: only the models
//! that changed since the list asked before are written.
use std::collections::BTreeMap;

use ::program::{Ctx, Error, ExecCtx, QueryCtx, wrong_state};
use abi::role::halo::http;
use model_wire::{LISTED, Offered};
use store::{PageRequest, PageResponse};

use crate::ProviderModel;
use crate::state::PROVIDER_MODELS;

pub(crate) fn listed(
    ctx: &QueryCtx,
    provider: &str,
    page: &PageRequest,
) -> Result<PageResponse<ProviderModel>, Error> {
    let models = PROVIDER_MODELS.range_of(ctx, &provider.to_owned(), page)?;
    Ok(models.map(|(_, row)| row))
}

pub(crate) async fn list(ctx: &Ctx, provider: String) -> Result<(), Error> {
    match asked(ctx, &provider).await {
        Ok(offered) => {
            let count = kept(ctx, &provider, offered)?;
            ctx.set_return_data(abi::encode(&count));
            Ok(())
        }
        Err(refused) => Err(wrong_state(format!(
            "provider {provider} listed no models: {refused}"
        ))),
    }
}

async fn asked(ctx: &Ctx, provider: &str) -> Result<Vec<Offered>, String> {
    let request = model_contract::Op::Request {
        provider: provider.to_owned(),
        prefer: None,
        head: http::Head {
            method: http::Method::Get,
            target: LISTED.to_owned(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery: model_contract::Delivery::Whole,
        wait: None,
    };
    crate::turns::answerable(ctx, provider).map_err(|error| error.message)?;
    let answer = ctx
        .call_raw(model_contract::PROGRAM, abi::encode(&request))
        .await;
    let answer = answer.map_err(|error| error.to_string())?;
    let response: http::Response = abi::decode(&answer).map_err(|error| error.to_string())?;
    if response.status != 200 {
        let said = String::from_utf8_lossy(&response.body);
        return Err(format!("status {}: {said}", response.status));
    }
    serde_json::from_slice(&response.body).map_err(|error| error.to_string())
}

pub(crate) fn kept(ctx: &ExecCtx, provider: &str, offered: Vec<Offered>) -> Result<u64, Error> {
    let held = PROVIDER_MODELS.scan(ctx, PROVIDER_MODELS.prefix_of(&provider.to_owned()))?;
    let mut no_longer_listed: BTreeMap<_, _> = held.into_iter().collect();
    let count = offered.len() as u64;
    for Offered { id, name, .. } in offered {
        let key = (provider.to_owned(), id.clone());
        let row = ProviderModel {
            provider: provider.to_owned(),
            id,
            name,
        };
        let held = no_longer_listed.remove(&key);
        if held.as_ref() != Some(&row) {
            PROVIDER_MODELS.put(ctx, &key, &row);
        }
    }
    for key in no_longer_listed.keys() {
        PROVIDER_MODELS.remove(ctx, key);
    }
    Ok(count)
}
