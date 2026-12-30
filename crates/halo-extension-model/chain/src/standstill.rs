//! Why no account of a provider takes a call now, read off the pool a call is routed by.
use super::*;

pub(super) fn of(ctx: &QueryCtx, provider: &str) -> Result<Option<Standstill>, Error> {
    let pool = destinations(ctx, provider, Purpose::Route, None)?;
    let may_answer = pool.count > 0 || !pool.waiting_on.is_empty();
    if may_answer {
        return Ok(None);
    }
    let limited = pool.limited.first().map(|(until, _)| LimitReached {
        until: (*until != u64::MAX).then_some(*until),
    });
    let mut out = Vec::new();
    for (key, kept) in pool.out {
        out.push(OutOfUse {
            label: LABELS.get(ctx, &key)?,
            account: account_of(key, kept),
        });
    }
    Ok(Some(Standstill {
        provider: provider.to_owned(),
        provider_name: adapters::name_of(ctx, provider)?,
        limited,
        out,
    }))
}
