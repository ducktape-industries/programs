//! Routes per provider: the egress services, in order and each with its wire, that reach a
//! provider's models, owned by the first account to set one, after any services an agent's manager
//! prefers for it; an agent's window is learned per provider and vendor's name.
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, unauthorized, unexpected_reply};
use store::{PageRequest, PageResponse};

use crate::state::{
    KeptRoute, MANAGED_SERVICES, PREFERRED_SERVICES, PROVIDER_ROUTES, PROVIDER_WINDOWS,
    SHARED_SERVICES,
};
use crate::{AccountNumber, ProviderRouteRow, RouteService, ServiceKept, Window, Wire};

pub(crate) struct Reach {
    pub provider: String,
    pub name: String,
    pub services: Vec<RouteService>,
    pub window: Window,
}

pub(crate) fn lowercase_name(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
        })
}

pub(crate) fn spoken(provider: &str) -> &str {
    provider.split_once('.').map_or(provider, |(word, _)| word)
}

pub(crate) fn route(ctx: &QueryCtx, provider: &str) -> Result<Option<ProviderRouteRow>, Error> {
    PROVIDER_ROUTES
        .get(ctx, &provider.to_owned())?
        .map(|kept| answered(ctx, kept))
        .transpose()
}

pub(crate) fn routes(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<ProviderRouteRow>, Error> {
    PROVIDER_ROUTES
        .range(ctx, page)?
        .try_map(|(_, kept)| answered(ctx, kept))
}

fn answered(ctx: &QueryCtx, kept: KeptRoute) -> Result<ProviderRouteRow, Error> {
    let recorded = ownership::recorded_owner(ctx, PROVIDER_ROUTES.key(&kept.provider))?;
    Ok(ProviderRouteRow {
        provider: kept.provider,
        owner: recorded.unwrap_or(ownership::Party::Account(kept.owner)),
        services: kept.services,
    })
}

pub(crate) fn window(ctx: &QueryCtx, provider: &str, name: &str) -> Result<Window, Error> {
    let key = (provider.to_owned(), name.to_owned());
    Ok(PROVIDER_WINDOWS.get(ctx, &key)?.unwrap_or(Window::Unasked))
}

pub(crate) fn forget_unreported(ctx: &ExecCtx) -> Result<(), Error> {
    for (key, window) in PROVIDER_WINDOWS.all(ctx)? {
        if window == Window::Unreported {
            PROVIDER_WINDOWS.remove(ctx, &key);
        }
    }
    Ok(())
}

pub(crate) fn learned(
    ctx: &ExecCtx,
    reach: &Reach,
    service: &str,
    window: Window,
    provider: String,
) -> Result<Option<String>, Error> {
    let routed = &reach.provider;
    let speaks = spoken(routed);
    if provider != speaks {
        return Ok(Some(format!(
            "service {service} answers for provider {provider}, not {routed}: provider {routed}'s route lists a service that reaches another provider"
        )));
    }
    PROVIDER_WINDOWS.put(ctx, &(routed.clone(), reach.name.clone()), &window);
    Ok(None)
}

fn checked(provider: &str, services: Vec<RouteService>) -> Result<Vec<RouteService>, Error> {
    if !lowercase_name(provider) {
        return Err(invalid(
            "a provider is lowercase letters, digits, -, _ and .",
        ));
    }
    let anthropic = provider == model_wire::anthropic::PROVIDER;
    let mut listed: Vec<RouteService> = Vec::new();
    for entry in services {
        let reserved = abi::role::egress::RESERVED.contains(&entry.service.as_str());
        if !lowercase_name(&entry.service) || reserved {
            return Err(invalid(
                "a provider is reached through registered egress services, not http or relay",
            ));
        }
        let retired = entry.wire == Wire::Adapted;
        if retired {
            return Err(invalid(
                "the adapted wire is retired: a provider's service speaks the harness wire",
            ));
        }
        if entry.wire == Wire::AnthropicMessages && !anthropic {
            return Err(invalid(format!(
                "the Anthropic Messages wire reaches anthropic only, not {provider}"
            )));
        }
        if !listed.iter().any(|kept| kept.service == entry.service) {
            listed.push(entry);
        }
    }
    Ok(listed)
}

pub(crate) fn set_route(
    ctx: &ExecCtx,
    provider: String,
    services: Vec<RouteService>,
) -> Result<(), Error> {
    let listed = checked(&provider, services)?;
    if listed.is_empty() {
        return Err(invalid(
            "a provider is reached through at least one service",
        ));
    }
    let owner = match PROVIDER_ROUTES.get(ctx, &provider)? {
        Some(kept) => kept.owner,
        None => ctx.sender_account()?,
    };
    let row = KeptRoute {
        provider: provider.clone(),
        owner,
        services: listed,
    };
    PROVIDER_ROUTES.put(ctx, &provider, &row);
    crate::budget::routed_only(ctx)
}

fn service_owner(ctx: &QueryCtx, service: &str) -> Result<Option<ownership::Party>, Error> {
    let program = crate::turns::bound(ctx)?;
    let asked = egress::Query::Service {
        name: service.into(),
    };
    match ctx.query(program.clone(), &asked)? {
        egress::Reply::Service(row) => Ok(row.map(|row| row.owner)),
        other => Err(unexpected_reply(&program, "Service", &other)),
    }
}

pub(crate) fn refused_to<'a>(
    ctx: &QueryCtx,
    services: impl IntoIterator<Item = &'a str>,
    agent: AccountNumber,
    manager: AccountNumber,
) -> Result<Option<String>, Error> {
    for service in services {
        if !MANAGED_SERVICES.has(ctx, &service.to_owned()) {
            continue;
        }
        let owner = service_owner(ctx, service)?;
        let managers_own = match &owner {
            Some(owner) => ownership::acts_for(ctx, owner, manager)?,
            None => false,
        };
        if managers_own {
            continue;
        }
        let shared =
            |account: AccountNumber| SHARED_SERVICES.has(ctx, &(service.to_owned(), account));
        let named = shared(agent) || shared(manager);
        if named {
            continue;
        }
        let owner = owner.map_or("no account".to_owned(), |owner| owner.to_string());
        return Ok(Some(format!(
            "service {service} serves only the agents its owner ({owner}) manages, and this agent's manager is account {manager}: the model was not asked"
        )));
    }
    Ok(None)
}

fn owned_by_sender(ctx: &ExecCtx, service: &str, only: &str) -> Result<(), Error> {
    let Some(owner) = service_owner(ctx, service)? else {
        return Err(not_found(format!("no egress service {service}")));
    };
    let sender = ctx.sender_account()?;
    let senders_own = ownership::acts_for(ctx, &owner, sender)?;
    if !senders_own {
        return Err(unauthorized(format!(
            "service {service} is {owner}'s: only its owner {only}"
        )));
    }
    Ok(())
}

pub(crate) fn serve_managed(
    ctx: &ExecCtx,
    service: String,
    managed_only: bool,
) -> Result<(), Error> {
    owned_by_sender(ctx, &service, "keeps it for the agents they manage")?;
    match managed_only {
        true => MANAGED_SERVICES.insert(ctx, &service),
        false => MANAGED_SERVICES.remove(ctx, &service),
    }
    Ok(())
}

pub(crate) fn share_service(
    ctx: &ExecCtx,
    service: String,
    accounts: Vec<AccountNumber>,
) -> Result<(), Error> {
    owned_by_sender(ctx, &service, "names whom it shares it with")?;
    for (_, account) in SHARED_SERVICES.scan(ctx, SHARED_SERVICES.prefix_of(&service))? {
        SHARED_SERVICES.remove(ctx, &(service.clone(), account));
    }
    for account in accounts {
        SHARED_SERVICES.insert(ctx, &(service.clone(), account));
    }
    Ok(())
}

pub(crate) fn kept(
    ctx: &QueryCtx,
    service: String,
    page: &PageRequest,
) -> Result<ServiceKept, Error> {
    let managed_only = MANAGED_SERVICES.has(ctx, &service);
    let shares = SHARED_SERVICES
        .range_of(ctx, &service, page)?
        .try_map(|(_, account)| Ok(account))?;
    Ok(ServiceKept {
        service,
        managed_only,
        shares,
    })
}

pub(crate) fn prefer_services(
    ctx: &ExecCtx,
    provider: String,
    services: Vec<RouteService>,
) -> Result<(), Error> {
    let listed = checked(&provider, services)?;
    let key = (ctx.sender_account()?, provider);
    match listed.is_empty() {
        true => PREFERRED_SERVICES.remove(ctx, &key),
        false => PREFERRED_SERVICES.put(ctx, &key, &listed),
    }
    Ok(())
}

pub(crate) fn preferred(
    ctx: &QueryCtx,
    manager: AccountNumber,
    provider: &str,
) -> Result<Vec<RouteService>, Error> {
    let key = (manager, provider.to_owned());
    Ok(PREFERRED_SERVICES.get(ctx, &key)?.unwrap_or_default())
}

pub(crate) fn reached_by(
    ctx: &QueryCtx,
    manager: AccountNumber,
    provider: &str,
    route: Vec<RouteService>,
) -> Result<Vec<RouteService>, Error> {
    let first = preferred(ctx, manager, provider)?;
    let rest = route
        .into_iter()
        .filter(|entry| !first.iter().any(|kept| kept.service == entry.service));
    let rest: Vec<RouteService> = rest.collect();
    Ok(first.into_iter().chain(rest).collect())
}

pub(crate) fn remove_route(ctx: &ExecCtx, provider: String) -> Result<(), Error> {
    if !PROVIDER_ROUTES.has(ctx, &provider) {
        return Err(not_found(format!("no route for provider {provider}")));
    }
    PROVIDER_ROUTES.remove(ctx, &provider);
    crate::budget::routed_only(ctx)
}
