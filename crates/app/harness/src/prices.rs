//! What providers charge for their models, set by whoever read it at its source: a row a model and
//! the time its price holds from, so a price announced ahead is set ahead.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found};
use store::{PageRequest, PageRows};

use crate::state::PRICES;
use crate::{ModelPrice, Price};

pub(crate) fn prices(ctx: &QueryCtx, page: &PageRequest) -> Result<PageRows<ModelPrice>, Error> {
    Ok(PRICES.range(ctx, page)?.map(|(_, row)| row).into())
}

pub(crate) fn set(
    ctx: &ExecCtx,
    provider: String,
    model: String,
    from: u64,
    price: Option<Price>,
    source: String,
) -> Result<(), Error> {
    let provider = crate::model_program::word(ctx, &provider)?;
    let key = (provider, model, from);
    let Some(price) = price else {
        let (provider, model, _) = &key;
        if PRICES.get(ctx, &key)?.is_none() {
            return Err(not_found(format!(
                "no price of {provider}'s {model} is set from {from}"
            )));
        }
        PRICES.remove(ctx, &key);
        return Ok(());
    };
    if key.0.is_empty() || key.1.is_empty() {
        return Err(invalid("a price names its provider and model"));
    }
    if source.trim().is_empty() {
        return Err(invalid("a price names the source it was read at"));
    }
    let row = ModelPrice {
        provider: key.0.clone(),
        model: key.1.clone(),
        from,
        price,
        source,
        by: ctx.sender()?,
        set_at: ctx.env().time,
    };
    PRICES.put(ctx, &key, &row);
    Ok(())
}
