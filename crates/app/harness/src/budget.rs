//! The model budget's harness side: how often harness called each service in the last whole minute
//! and the login each account's answers name, kept for the accounts a gate's pool names. What an
//! account has used is model's to read.
use ::program::{Error, ExecCtx, QueryCtx};
use abi::role::halo::http;
use model_wire::budget as harness_words;

use crate::resume::header;
use crate::state::{BUDGET_FACTS, BudgetFacts, FLIGHTS, MODEL_ASKS, PACES, Pace};
use crate::{BudgetFact, BudgetFactsReport, BudgetReport, ServicePace};

pub(crate) const ORGANIZATION: &str = "anthropic-organization-id";
const MINUTE: u64 = 60_000;

fn named<'a>(response: &'a http::Response, name: &str) -> Option<&'a str> {
    header(response, name).filter(|value| !value.is_empty())
}

pub(crate) fn learned(
    held: BudgetFacts,
    provider: &str,
    identity: Option<&str>,
    time: u64,
) -> BudgetFacts {
    let provider = Some(provider.to_owned());
    let Some(identity) = identity else {
        return BudgetFacts { provider, ..held };
    };
    let swapped = held
        .identity
        .as_deref()
        .is_some_and(|before| before != identity);
    let identity = Some(identity.to_owned());
    match swapped {
        true => BudgetFacts {
            provider,
            identity,
            previous: held.identity,
            changed: Some(time),
        },
        false => BudgetFacts {
            provider,
            identity,
            ..held
        },
    }
}

pub(crate) fn seen(ctx: &ExecCtx, service: &str, provider: &str, response: &http::Response) {
    let env = ctx.env();
    paced(ctx, service, env.time);
    if let Some(pool) = harness_words::Budget::read(&response.headers).pool {
        pooled(ctx, service, provider, &pool);
    }
    let organization = named(response, ORGANIZATION);
    let label = named(response, harness_words::ACCOUNT);
    let Some(account) = label.or(organization) else {
        return;
    };
    let key = (service.to_owned(), account.to_owned());
    if let (Some(_), Some(organization)) = (label, organization) {
        let unnamed = (service.to_owned(), organization.to_owned());
        if unnamed != key {
            BUDGET_FACTS.remove(ctx, &unnamed);
        }
    }
    let identity = named(response, harness_words::IDENTITY);
    let held = BUDGET_FACTS
        .get(ctx, &key)
        .ok()
        .flatten()
        .unwrap_or_default();
    BUDGET_FACTS.put(ctx, &key, &learned(held, provider, identity, env.time));
}

fn pooled(ctx: &ExecCtx, service: &str, provider: &str, pool: &[String]) {
    let service = service.to_owned();
    let held = BUDGET_FACTS.scan(ctx, BUDGET_FACTS.prefix_of(&service));
    for (key, _) in held.unwrap_or_default() {
        if !pool.contains(&key.1) {
            BUDGET_FACTS.remove(ctx, &key);
        }
    }
    for member in pool {
        let key = (service.clone(), member.clone());
        if BUDGET_FACTS.has(ctx, &key) {
            continue;
        }
        let facts = BudgetFacts {
            provider: Some(provider.to_owned()),
            ..BudgetFacts::default()
        };
        BUDGET_FACTS.put(ctx, &key, &facts);
    }
}

pub(crate) fn forget(ctx: &ExecCtx, service: &str) -> Result<(), Error> {
    let service = service.to_owned();
    for (key, _) in BUDGET_FACTS.scan(ctx, BUDGET_FACTS.prefix_of(&service))? {
        BUDGET_FACTS.remove(ctx, &key);
    }
    PACES.remove(ctx, &service);
    Ok(())
}

fn paced(ctx: &ExecCtx, service: &str, time: u64) {
    let minute = time / MINUTE;
    let service = service.to_owned();
    let pace = match PACES.get(ctx, &service).ok().flatten() {
        Some(pace) if pace.minute == minute => Pace {
            calls: pace.calls + 1,
            ..pace
        },
        Some(pace) if pace.minute + 1 == minute => Pace {
            minute,
            calls: 1,
            before: pace.calls,
        },
        _ => Pace {
            minute,
            calls: 1,
            before: 0,
        },
    };
    PACES.put(ctx, &service, &pace);
}

fn calls_in_adjacent_minutes(pace: &Pace, time: u64) -> (u64, u64) {
    let minute = time / MINUTE;
    match minute.checked_sub(pace.minute) {
        Some(0) => (pace.before, pace.calls),
        Some(1) => (pace.calls, 0),
        _ => (0, 0),
    }
}

pub(crate) fn report(ctx: &QueryCtx) -> Result<BudgetReport, Error> {
    let time = ctx.env().time;
    let services = PACES
        .all(ctx)?
        .into_iter()
        .map(|(service, pace)| {
            let (last_minute, this_minute) = calls_in_adjacent_minutes(&pace, time);
            ServicePace {
                service,
                last_minute,
                this_minute,
            }
        })
        .collect();
    Ok(BudgetReport {
        time,
        turns: (FLIGHTS.all(ctx)?.len() + MODEL_ASKS.all(ctx)?.len()) as u64,
        services,
        reads: Vec::new(),
    })
}

pub(crate) fn facts(ctx: &QueryCtx) -> Result<BudgetFactsReport, Error> {
    let budget = report(ctx)?;
    let facts = BUDGET_FACTS
        .all(ctx)?
        .into_iter()
        .map(|((service, account), held)| BudgetFact {
            service,
            account,
            provider: held.provider,
            identity: held.identity,
            previous: held.previous,
            changed: held.changed,
        })
        .collect();
    Ok(BudgetFactsReport { budget, facts })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_count_by_whole_minute() {
        let pace = Pace {
            minute: 10,
            calls: 4,
            before: 7,
        };
        assert_eq!(calls_in_adjacent_minutes(&pace, 10 * MINUTE + 5), (7, 4));
        assert_eq!(calls_in_adjacent_minutes(&pace, 11 * MINUTE), (4, 0));
        assert_eq!(calls_in_adjacent_minutes(&pace, 12 * MINUTE), (0, 0));
        assert_eq!(calls_in_adjacent_minutes(&pace, 9 * MINUTE), (0, 0));
    }
}
