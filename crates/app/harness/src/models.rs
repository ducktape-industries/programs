//! A provider's own list of the models its accounts reach: the harness wire's `GET /models` asked
//! of model for the provider, which picks a ready account, and kept by the provider's word: only the
//! models that changed since the list asked before are written.
use std::collections::BTreeMap;

use ::program::{Ctx, Error, ExecCtx, QueryCtx, wrong_state};
use abi::role::halo::http;
use model_wire::{LISTED, Offered};
use pending_trait::Delivery;
use store::{PageRequest, PageResponse};

use crate::ProviderModel;
use crate::model_program;
use crate::state::PROVIDER_MODELS;

pub(crate) fn listed(
    ctx: &QueryCtx,
    provider: &str,
    page: &PageRequest,
) -> Result<PageResponse<ProviderModel>, Error> {
    let word = model_program::word(ctx, provider)?;
    let models = PROVIDER_MODELS.range_of(ctx, &word, page)?;
    Ok(models.map(|(_, row)| row))
}

/// What an agent reads of a model that the list last read of its provider leaves out. A provider may
/// take one all the same, so a settings file naming it is written, and this said beside it.
pub(crate) fn unlisted(ctx: &QueryCtx, provider: &str, model: &str) -> Option<String> {
    let word = model_program::word(ctx, provider).ok()?;
    let of_it = PROVIDER_MODELS.prefix_of(&word);
    let listed = PROVIDER_MODELS.scan(ctx, of_it).ok()?;
    if listed.is_empty() || listed.iter().any(|(_, row)| row.id == model) {
        return None;
    }
    let ids: Vec<_> = listed.into_iter().map(|(_, row)| row.id).collect();
    Some(format!(
        "{provider} lists no model {model}, and an agent on a model its provider does not take answers nobody. It lists {}",
        ids.join(", ")
    ))
}

pub(crate) async fn list(ctx: &Ctx, provider: String) -> Result<(), Error> {
    match asked(ctx, &provider).await {
        Ok(offered) => {
            let count = kept(ctx, model_program::word(ctx, &provider)?, offered)?;
            ctx.set_return_data(abi::encode(&count));
            Ok(())
        }
        Err(refused) => Err(wrong_state(format!(
            "provider {provider} listed no models: {refused}"
        ))),
    }
}

async fn asked(ctx: &Ctx, provider: &str) -> Result<Vec<Offered>, String> {
    let request = harness_provider_trait::Request {
        provider: provider.to_owned(),
        talk: None,
        needs: None,
        head: http::Head {
            method: http::Method::Get,
            target: LISTED.to_owned(),
            headers: Vec::new(),
        },
        body: Vec::new(),
        delivery: Delivery::Whole,
    };
    let asker = ctx.sender_account().map_err(|error| error.message)?;
    crate::turns::answerable(ctx, provider, None).map_err(|error| error.message)?;
    let program = model_program::of(ctx, provider).map_err(|error| error.message)?;
    let answer = model_program::asked(ctx, asker, program, request, None).await;
    let answer = answer.map_err(|error| error.to_string())?;
    let response: http::Response = abi::decode(&answer).map_err(|error| error.to_string())?;
    if response.status != 200 {
        let said = String::from_utf8_lossy(&response.body);
        return Err(format!("status {}: {said}", response.status));
    }
    serde_json::from_slice(&response.body).map_err(|error| error.to_string())
}

pub(crate) fn kept(ctx: &ExecCtx, provider: String, offered: Vec<Offered>) -> Result<u64, Error> {
    let held = PROVIDER_MODELS.scan(ctx, PROVIDER_MODELS.prefix_of(&provider))?;
    let mut no_longer_listed: BTreeMap<_, _> = held.into_iter().collect();
    let count = offered.len() as u64;
    for Offered { id, name, .. } in offered {
        let key = (provider.clone(), id.clone());
        let row = ProviderModel {
            provider: provider.clone(),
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
