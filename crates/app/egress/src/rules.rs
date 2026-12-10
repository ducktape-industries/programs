//! What each op checks and writes: a service its owner registers and assigns (the access list on
//! `services/<name>`), a key serving (nobody, anyone or the keys of the accounts an ownership policy admits, or an Assign list, narrowed by its endpoint's needs; with none chosen, the keys whose egress placement holds its endpoint's needs, or nobody while it has none; or the key a `box-<key>` name names), a program's call and the elected key's answer (whole, or as events in `seq` order, then the stream's end) or expiry.
//! A node that declines, or lets a request it held for a default wait expire unheard and signed no `Serve` since, is taken off that service.
use ::program::kernel::error_from;
use ::program::{
    BlobId, Cause, Ctx, Error, ExecCtx, Need, Ownership, Party, QueryCtx, Range, Resource, code,
    invalid, not_found, unauthorized, wrong_state,
};
use programs_contract::renames::ReadRenames as _;
use programs_contract::renames::Renames;
use store::{Listing, PageRequest, PageResponse};

use crate::state::{
    Asked, CODED, ELECTED, ENDPOINTS, INJECTS, NODES, RESERVED_NODES, RETIRED, SERVED, SERVERS,
    SERVICES, SERVING,
};
use crate::{
    AccountNumber, Answer, CROSSPOND, DEFAULT_WAIT, Delivery, Endpoint, Event, HTTP, Inject,
    NodeRow, Op, RELAY, RESERVED, RegisteredService, Request, RequestRow, Servers, ServiceRow,
    StreamEnd, box_key, box_service, http, names_a_key,
};

fn service_name(service: &str) -> Result<(), Error> {
    let named = !service.is_empty()
        && service.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
        });
    if !named {
        return Err(invalid(
            "a service is lowercase letters, digits, -, _ and .",
        ));
    }
    Ok(())
}

pub(crate) fn registered(ctx: &QueryCtx, name: &str) -> Result<ServiceRow, Error> {
    SERVICES
        .get(ctx, &name.to_owned())?
        .ok_or_else(|| not_found(format!("no service named {name} is registered")))
}

pub(crate) fn steered(ctx: &ExecCtx, name: &str) -> Result<(), Error> {
    let row = registered(ctx, name)?;
    SERVICES.put(ctx, &name.to_owned(), &row);
    Ok(())
}

pub(crate) fn register(ctx: &ExecCtx, name: String) -> Result<(), Error> {
    let retired = RETIRED.get(ctx, &name)?;
    let voted = ctx.env().authority().is_ok();
    let owner = match (retired, voted) {
        (Some(owner), true) => owner,
        _ => ctx.sender_account()?,
    };
    let taken = retired.is_some_and(|previous| previous != owner);
    if taken {
        return Err(unauthorized(format!(
            "service {name} stays reserved to its last owner: only that owner or the validators' vote may register it again"
        )));
    }
    service_name(&name)?;
    if names_a_key(&name) {
        return Err(invalid(format!(
            "{name} names the box with that key: that key serves it, with nothing registered or assigned"
        )));
    }
    if RESERVED.contains(&name.as_str()) {
        return Err(invalid(format!(
            "{name} is egress's own service, never registered: use the built-in service without registering it"
        )));
    }
    if SERVICES.has(ctx, &name) {
        return Err(wrong_state(format!("service {name} is registered")));
    }
    let row = ServiceRow {
        name: name.clone(),
        owner,
        nodes: Vec::new(),
        registered: ctx.env().height,
    };
    SERVICES.put(ctx, &name, &row);
    SERVERS.put(ctx, &name, &Servers::Nobody);
    RETIRED.remove(ctx, &name);
    Ok(())
}

pub(crate) fn unregister(ctx: &ExecCtx, name: String) -> Result<(), Error> {
    let row = registered(ctx, &name)?;
    let owner = owner_of(ctx, &row)?;
    let Some(reserved_to) = ownership::acting_account(ctx, &owner)? else {
        return Err(wrong_state(format!(
            "service {name} is {owner}'s, and an unregistered name stays reserved to one account: Transfer it to an account to unregister it"
        )));
    };
    RETIRED.put(ctx, &name, &reserved_to);
    SERVICES.remove(ctx, &name);
    SERVERS.remove(ctx, &name);
    uncoded(ctx, &name)?;
    ENDPOINTS.remove(ctx, &name);
    ELECTED.remove(ctx, &name);
    Ok(())
}

pub(crate) fn migrate(
    ctx: &ExecCtx,
    height: u64,
    first: Option<u64>,
    last: Option<u64>,
) -> Result<(), Error> {
    halo_queue::follow(ctx, &ctx.renames(height)?, first, last)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    halo_queue::follow(ctx, &Renames::of(from, to), None, None)
}

pub fn service_key(name: &str) -> String {
    format!("services/{name}")
}

pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    if let Op::Unregister { service } = op {
        registered(ctx, service)?;
    }
    Ok(match op {
        Op::Assign { service, .. } | Op::Servers { service, .. } | Op::Endpoint { service, .. }
            if RESERVED.contains(&service.as_str()) =>
        {
            Vec::new()
        }
        Op::Assign { service, .. }
        | Op::Servers { service, .. }
        | Op::Unregister { service }
        | Op::Endpoint { service, .. } => vec![Need::write(service_key(service))],
        Op::Register { .. }
        | Op::Serve { .. }
        | Op::Request { .. }
        | Op::RequestInjecting { .. }
        | Op::Answer { .. }
        | Op::Events(_)
        | Op::EndStream { .. }
        | Op::Expire { .. }
        | Op::Migrate { .. } => Vec::new(),
    })
}

pub(crate) fn resource(ctx: &QueryCtx, key: &str) -> Result<Resource, Error> {
    let Some(name) = key.strip_prefix("services/") else {
        return Ok(Resource::default());
    };
    let owner = match SERVICES.get(ctx, &name.to_owned())? {
        Some(row) => listed(owner_of(ctx, &row)?),
        None => None,
    };
    Ok(Resource {
        owner,
        default: Some(Ownership::Owner),
    })
}

fn owner_of(ctx: &QueryCtx, row: &ServiceRow) -> Result<ownership::Party, Error> {
    let recorded = ownership::recorded_owner(ctx, SERVICES.key(&row.name))?;
    Ok(recorded.unwrap_or(ownership::Party::Account(row.owner)))
}

fn listed(owner: ownership::Party) -> Option<Party> {
    match owner {
        ownership::Party::Account(number) => Some(Party::Account(number)),
        ownership::Party::Program(program) => Some(Party::Program(program)),
        ownership::Party::Group(_) | ownership::Party::Vote => None,
    }
}

fn answered(ctx: &QueryCtx, row: ServiceRow) -> Result<RegisteredService, Error> {
    let owner = owner_of(ctx, &row)?;
    Ok(RegisteredService {
        name: row.name,
        owner,
        nodes: row.nodes,
        registered: row.registered,
    })
}

pub(crate) fn assign(ctx: &ExecCtx, name: String, mut nodes: Vec<Vec<u8>>) -> Result<(), Error> {
    nodes.sort();
    nodes.dedup();
    let closed = nodes.is_empty();
    keys_of(ctx, &name, nodes)?;
    match closed {
        true => SERVERS.put(ctx, &name, &Servers::Nobody),
        false => SERVERS.remove(ctx, &name),
    }
    Ok(())
}

pub(crate) fn set_servers(ctx: &ExecCtx, name: String, servers: Servers) -> Result<(), Error> {
    if let Servers::Policy(policy) = &servers {
        live_policy(ctx, *policy)?;
    }
    keys_of(ctx, &name, Vec::new())?;
    SERVERS.put(ctx, &name, &servers);
    Ok(())
}

fn keys_of(ctx: &ExecCtx, name: &str, nodes: Vec<Vec<u8>>) -> Result<(), Error> {
    let name = name.to_owned();
    if !RESERVED.contains(&name.as_str()) {
        let mut row = registered(ctx, &name)?;
        row.nodes = nodes;
        SERVICES.put(ctx, &name, &row);
        return Ok(());
    }
    voted(ctx, &name)?;
    match nodes.is_empty() {
        true => RESERVED_NODES.remove(ctx, &name),
        false => RESERVED_NODES.put(ctx, &name, &nodes),
    }
    Ok(())
}

fn voted(ctx: &QueryCtx, name: &str) -> Result<(), Error> {
    if ctx.env().authority().is_err() {
        return Err(unauthorized(format!(
            "{name} is egress's own service: only the validators' vote chooses who serves it"
        )));
    }
    Ok(())
}

fn live_policy(ctx: &QueryCtx, id: ownership::PolicyId) -> Result<(), Error> {
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership::Query::Policy { id };
    match ctx.query::<ownership::Query, ownership::Reply>(guardian, &asked)? {
        ownership::Reply::Policy(Some(policy)) if !policy.retired => Ok(()),
        _ => Err(not_found(format!("no live ownership policy {id}"))),
    }
}

fn admitted(ctx: &QueryCtx, policy: ownership::PolicyId, key: &[u8]) -> Result<bool, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity::Query::OfKey { key: key.to_vec() };
    let account = match ctx.query::<identity::Query, identity::Reply>(identity, &asked) {
        Ok(identity::Reply::Number(Some(account))) => account,
        _ => return Ok(false),
    };
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership::Query::Admits { policy, account };
    match ctx.query::<ownership::Query, ownership::Reply>(guardian, &asked)? {
        ownership::Reply::Admits(admits) => Ok(admits),
        _ => Err(invalid("ownership answers Admits with Admits")),
    }
}

fn servers_of(
    ctx: &QueryCtx,
    service: &str,
    admitted: &[Vec<u8>],
    endpoint: Option<&Endpoint>,
) -> Result<Option<Servers>, Error> {
    if let Some(servers) = SERVERS.get(ctx, &service.to_owned())? {
        return Ok(Some(servers));
    }
    if !admitted.is_empty() {
        return Ok(None);
    }
    let unchosen = match endpoint {
        Some(_) => Servers::Anyone,
        None => Servers::Nobody,
    };
    Ok(Some(unchosen))
}

pub(crate) fn servers(ctx: &QueryCtx, name: &str) -> Result<Option<Servers>, Error> {
    if !RESERVED.contains(&name) {
        registered(ctx, name)?;
    }
    Ok(Eligible::of(ctx, name)?.servers)
}

pub(crate) fn serve(ctx: &ExecCtx, mut services: Vec<String>) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    services.sort();
    services.dedup();
    let own_box = box_service(&key);
    for service in &services {
        service_name(service)?;
        let anothers_box = names_a_key(service) && *service != own_box;
        if anothers_box {
            return Err(unauthorized(format!(
                "{service} is served by the key it names alone; this key's own is {own_box}"
            )));
        }
    }
    for service in &services {
        placed_to_serve(ctx, &key, service)?;
    }
    let stopping = services.is_empty();
    let since = match NODES.get(ctx, &key)? {
        Some(previous) => {
            for service in previous.services {
                SERVING.remove(ctx, &(service, key.clone()));
            }
            previous.since
        }
        None => ctx.env().height,
    };
    if stopping {
        NODES.remove(ctx, &key);
        SERVED.remove(ctx, &key);
        return Ok(());
    }
    for service in &services {
        SERVING.insert(ctx, &(service.clone(), key.clone()));
    }
    SERVED.put(ctx, &key, &ctx.env().height);
    NODES.put(
        ctx,
        &key,
        &NodeRow {
            key: key.clone(),
            services,
            since,
        },
    );
    Ok(())
}

fn check_parts(ctx: &QueryCtx, parts: &[BlobId]) -> Result<(), Error> {
    let missing = parts.iter().find(|part| ctx.blob_stat(**part).is_none());
    match missing {
        Some(part) => Err(not_found(format!(
            "part {} is not on the network: put it first",
            abi::hex(part.digest())
        ))),
        None => Ok(()),
    }
}

fn check(ctx: &QueryCtx, request: &Request) -> Result<(), Error> {
    let Request::Http {
        service,
        head,
        body,
    } = request
    else {
        return Ok(());
    };
    match service.as_str() {
        HTTP => head.check_url().map_err(error_from)?,
        RELAY => return Err(invalid("relay is asked with Request::Relay")),
        CROSSPOND => return Err(invalid("crosspond is asked with Request::Crosspond")),
        named => {
            let unregistered_box = names_a_key(named);
            if !unregistered_box {
                registered(ctx, named)?;
            }
            head.check_path().map_err(error_from)?;
        }
    }
    check_parts(ctx, body)
}

fn placement_covers(ctx: &QueryCtx, key: &[u8], endpoint: &Endpoint) -> Result<bool, Error> {
    let Some(placed) = halo_queue::placed_on(ctx, key)? else {
        return Ok(false);
    };
    let granted = endpoint
        .needs
        .iter()
        .all(|need| placed.grants.contains(need));
    Ok(granted)
}

fn placed_to_serve(ctx: &QueryCtx, key: &[u8], service: &str) -> Result<(), Error> {
    let Some(endpoint) = endpoint(ctx, service)? else {
        return Ok(());
    };
    match placement_covers(ctx, key, &endpoint)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "key {} serves {service} only with an egress placement on halo holding the grants its endpoint needs ({})",
            abi::hex(key),
            endpoint
                .needs
                .iter()
                .map(|need| need.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

fn uncoded(ctx: &ExecCtx, name: &str) -> Result<(), Error> {
    if let Some(old) = ENDPOINTS.get(ctx, &name.to_owned())? {
        CODED.remove(ctx, &(abi::encode(&old.code), name.to_owned()));
    }
    Ok(())
}

pub(crate) fn set_endpoint(
    ctx: &ExecCtx,
    name: String,
    endpoint: Option<Endpoint>,
) -> Result<(), Error> {
    let egress_own = RESERVED.contains(&name.as_str());
    match egress_own {
        true => voted(ctx, &name)?,
        false => steered(ctx, &name)?,
    }
    uncoded(ctx, &name)?;
    let Some(mut endpoint) = endpoint else {
        ENDPOINTS.remove(ctx, &name);
        return Ok(());
    };
    check_parts(ctx, &[endpoint.code])?;
    if let Some(base) = &endpoint.base {
        check_base(&name, base)?;
    }
    endpoint.needs.sort();
    endpoint.needs.dedup();
    CODED.insert(ctx, &(abi::encode(&endpoint.code), name.clone()));
    ENDPOINTS.put(ctx, &name, &endpoint);
    Ok(())
}

fn check_base(service: &str, base: &str) -> Result<(), Error> {
    if service == HTTP {
        return Err(invalid(
            "http is asked with whole urls: its endpoint names no base",
        ));
    }
    let head = abi::role::halo::http::Head {
        method: abi::role::halo::http::Method::Get,
        target: base.to_owned(),
        headers: Vec::new(),
    };
    head.check_url().map_err(error_from)?;
    if base.contains(['?', '#']) {
        return Err(invalid(
            "a service's base is a url with no query or fragment: each request's target adds its own",
        ));
    }
    Ok(())
}

pub(crate) fn coded(
    ctx: &QueryCtx,
    code: BlobId,
    page: &PageRequest,
) -> Result<PageResponse<String>, Error> {
    let code = abi::encode(&code);
    let listing = page.listing(ctx, CODED.key(&code))?;
    let page = CODED.page_of(ctx, &code, &listing)?;
    Ok(PageResponse {
        height: page.height,
        items: page.items.into_iter().map(|(_, name)| name).collect(),
        next: page.next,
    })
}

pub(crate) fn endpoint(ctx: &QueryCtx, name: &str) -> Result<Option<Endpoint>, Error> {
    ENDPOINTS.get(ctx, &name.to_owned())
}

struct Eligible {
    service: String,
    boxed: Option<Vec<u8>>,
    admitted: Vec<Vec<u8>>,
    servers: Option<Servers>,
    listed: bool,
    endpoint: Option<Endpoint>,
}

impl Eligible {
    fn of(ctx: &QueryCtx, service: &str) -> Result<Eligible, Error> {
        let service = service.to_owned();
        let admitted = match RESERVED.contains(&service.as_str()) {
            true => RESERVED_NODES.get(ctx, &service)?.unwrap_or_default(),
            false => SERVICES
                .get(ctx, &service)?
                .map(|row| row.nodes)
                .unwrap_or_default(),
        };
        let endpoint = endpoint(ctx, &service)?;
        let servers = servers_of(ctx, &service, &admitted, endpoint.as_ref())?;
        let listed = servers.is_none();
        Ok(Eligible {
            boxed: box_key(&service),
            service,
            admitted,
            servers,
            listed,
            endpoint,
        })
    }

    fn placed(&self, ctx: &QueryCtx, key: &[u8]) -> Result<bool, Error> {
        match &self.endpoint {
            Some(endpoint) => placement_covers(ctx, key, endpoint),
            None => Ok(true),
        }
    }

    fn serves(&self, ctx: &QueryCtx, key: &[u8]) -> bool {
        SERVING.has(ctx, &(self.service.clone(), key.to_vec()))
    }

    fn admits(&self, ctx: &QueryCtx, key: &Vec<u8>) -> Result<bool, Error> {
        if let Some(boxed) = &self.boxed {
            return Ok(boxed == key);
        }
        if !self.placed(ctx, key)? {
            return Ok(false);
        }
        if self.listed {
            return Ok(self.admitted.contains(key));
        }
        match &self.servers {
            Some(Servers::Anyone) => Ok(true),
            Some(Servers::Policy(policy)) => admitted(ctx, *policy, key),
            Some(Servers::Nobody) | None => Ok(false),
        }
    }

    fn listed_page(
        &self,
        ctx: &QueryCtx,
        listing: &Listing,
    ) -> Result<PageResponse<Vec<u8>>, Error> {
        let mut rows: Vec<(Vec<u8>, &Vec<u8>)> = self
            .admitted
            .iter()
            .map(|key| (SERVING.key(&(self.service.clone(), key.clone())), key))
            .filter(|(raw, _)| listing.after().is_none_or(|after| raw.as_slice() > after))
            .collect();
        rows.sort();
        let more = rows.len() as u64 > listing.limit();
        rows.truncate(listing.limit() as usize);
        let resume = rows.last().filter(|_| more).map(|(raw, _)| raw.clone());
        let mut items = Vec::new();
        for (_, key) in rows {
            if self.serves(ctx, key) && self.placed(ctx, key)? {
                items.push(key.clone());
            }
        }
        Ok(listing.page(items, resume))
    }

    fn next_listed(
        &self,
        ctx: &QueryCtx,
        last: Option<&Vec<u8>>,
    ) -> Result<Option<Vec<u8>>, Error> {
        let start = last.map_or(0, |last| self.admitted.partition_point(|key| key <= last));
        let (before, after) = self.admitted.split_at(start);
        for key in after.iter().chain(before) {
            if self.serves(ctx, key) && self.placed(ctx, key)? {
                return Ok(Some(key.clone()));
            }
        }
        Ok(None)
    }

    fn next_open(&self, ctx: &QueryCtx, last: Option<&Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
        let all = SERVING.prefix_of(&self.service);
        let mut at = last.cloned();
        let mut wrapped = last.is_none();
        loop {
            let from = match &at {
                Some(key) => all
                    .clone()
                    .after(SERVING.key(&(self.service.clone(), key.clone()))),
                None => all.clone(),
            };
            let next = SERVING.scan(ctx, from.limit(1))?.pop().map(|(_, key)| key);
            let Some(key) = next else {
                if wrapped {
                    return Ok(None);
                }
                wrapped = true;
                at = None;
                continue;
            };
            if self.placed(ctx, &key)? {
                return Ok(Some(key));
            }
            let around = wrapped & last.is_some_and(|last| key >= *last);
            if around {
                return Ok(None);
            }
            at = Some(key);
        }
    }
}

pub(crate) fn serving(
    ctx: &QueryCtx,
    service: &str,
    page: &PageRequest,
) -> Result<PageResponse<Vec<u8>>, Error> {
    let eligible = Eligible::of(ctx, service)?;
    let listing = page.listing(ctx, SERVING.key(&eligible.service))?;
    if eligible.boxed.is_none() && eligible.listed {
        return eligible.listed_page(ctx, &listing);
    }
    let page = SERVING.page_of(ctx, &eligible.service, &listing)?;
    let mut items = Vec::new();
    for (_, key) in page.items {
        if eligible.admits(ctx, &key)? {
            items.push(key);
        }
    }
    Ok(PageResponse {
        height: page.height,
        items,
        next: page.next,
    })
}

fn elect(ctx: &ExecCtx, service: &str) -> Result<Vec<u8>, Error> {
    elected(ctx, service)?.ok_or_else(|| {
        let who = match names_a_key(service) {
            true => format!("box with the key {service} names"),
            false => "key admitted and placed with the endpoint and grants it needs".to_owned(),
        };
        not_found(format!("no {who} serves {service}"))
    })
}

fn elected(ctx: &ExecCtx, service: &str) -> Result<Option<Vec<u8>>, Error> {
    let eligible = Eligible::of(ctx, service)?;
    if let Some(boxed) = &eligible.boxed {
        return Ok(eligible.serves(ctx, boxed).then(|| boxed.clone()));
    }
    let last = ELECTED.get(ctx, &eligible.service)?;
    let picked = match &eligible.servers {
        _ if eligible.listed => eligible.next_listed(ctx, last.as_ref())?,
        Some(Servers::Anyone) => eligible.next_open(ctx, last.as_ref())?,
        Some(Servers::Policy(policy)) => next_admitted(ctx, &eligible, *policy, last.as_ref())?,
        Some(Servers::Nobody) | None => None,
    };
    if let Some(key) = &picked {
        ELECTED.put(ctx, &eligible.service, key);
    }
    Ok(picked)
}

fn next_admitted(
    ctx: &QueryCtx,
    eligible: &Eligible,
    policy: ownership::PolicyId,
    last: Option<&Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    let Some(first) = eligible.next_open(ctx, last)? else {
        return Ok(None);
    };
    let mut key = first.clone();
    loop {
        if admitted(ctx, policy, &key)? {
            return Ok(Some(key));
        }
        key = match eligible.next_open(ctx, Some(&key))? {
            Some(next) if next != first => next,
            _ => return Ok(None),
        };
    }
}

fn evict(ctx: &ExecCtx, node: &[u8], service: &str) -> Result<(), Error> {
    SERVING.remove(ctx, &(service.to_owned(), node.to_vec()));
    let Some(mut row) = NODES.get(ctx, &node.to_vec())? else {
        return Ok(());
    };
    row.services.retain(|served| served != service);
    if row.services.is_empty() {
        NODES.remove(ctx, &row.key);
    } else {
        NODES.put(ctx, &row.key, &row);
    }
    Ok(())
}

fn expiring(id: u64) -> Op {
    Op::Expire { id }
}

fn asked(row: &halo_queue::Row) -> Result<Asked, Error> {
    abi::decode(&row.ask).map_err(error_from)
}

fn request_row_of(row: halo_queue::Row) -> Result<RequestRow, Error> {
    let Asked { request, .. } = asked(&row)?;
    Ok(RequestRow {
        id: row.id,
        requester: row.requester,
        request,
        delivery: row.delivery,
        node: row.node,
        made: row.assigned,
        expiry: row.expiry,
    })
}

fn open_row(ctx: &QueryCtx, id: u64) -> Result<halo_queue::Row, Error> {
    halo_queue::row(ctx, id)?.ok_or_else(|| not_found(format!("no open request {id}")))
}

pub(crate) async fn request(
    ctx: &Ctx,
    request: Request,
    delivery: Delivery,
    wait: Option<u64>,
) -> Result<(), Error> {
    requested(ctx, request, delivery, wait).await.map(drop)
}

pub(crate) async fn request_injecting(
    ctx: &Ctx,
    request: Request,
    delivery: Delivery,
    wait: Option<u64>,
    inject: Vec<Inject>,
) -> Result<(), Error> {
    if !matches!(request, Request::Http { .. }) {
        return Err(invalid("only an HTTP request takes secrets in its headers"));
    }
    if inject.is_empty() {
        return Err(invalid(
            "an injecting request names at least one secret: send Request for none",
        ));
    }
    let sent_as = ctx.env().sender.clone().and_then(|sender| sender.account());
    if sent_as.is_none() {
        return Err(invalid(
            "a secret is injected for the account a request is sent as, and this one is sent as none",
        ));
    }
    let id = requested(ctx, request, delivery, wait).await?;
    INJECTS.put(ctx, &id, &inject);
    Ok(())
}

fn closed(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if halo_queue::row(ctx, id)?.is_none() {
        INJECTS.remove(ctx, &id);
    }
    Ok(())
}

pub(crate) fn injects(ctx: &QueryCtx, id: u64) -> Result<Vec<Inject>, Error> {
    Ok(INJECTS.get(ctx, &id)?.unwrap_or_default())
}

async fn requested(
    ctx: &Ctx,
    request: Request,
    delivery: Delivery,
    wait: Option<u64>,
) -> Result<u64, Error> {
    ctx.env().sending_program()?;
    let called = matches!(ctx.env().cause, Cause::Call { .. });
    if !called {
        return Err(wrong_state(
            "a request is a call: the program awaits egress with ctx.call",
        ));
    }
    let unscheduled = ctx.env().roles.get(abi::role::SCHEDULER).is_none();
    if unscheduled {
        return Err(Error::new(
            code::UNSUPPORTED,
            "egress expires a request through the scheduler role, and this network binds no \
             scheduler: bind a scheduler before sending the request",
        ));
    }
    check(ctx, &request)?;
    let streams_a_relay = matches!(
        (&request, &delivery),
        (
            Request::Relay { .. },
            Delivery::Events { .. } | Delivery::Batches { .. }
        )
    );
    if streams_a_relay {
        return Err(invalid(
            "a relay is answered whole: ask it with Delivery::Whole",
        ));
    }
    let node = elect(ctx, request.service())?;
    let sender = ctx.env().sender.clone().and_then(|sender| sender.account());
    let asked = halo_queue::Asked {
        ask: abi::encode(&Asked { request, sender }),
        node,
        delivery,
        wait,
    };
    halo_queue::request(ctx, asked, expiring).await
}

pub(crate) async fn answer(ctx: &Ctx, id: u64, answer: Answer) -> Result<(), Error> {
    match answer {
        Answer::Output(output) => {
            halo_queue::answer(ctx, id, halo_queue::Answer::Output(output)).await?
        }
        Answer::Failed(reason) => {
            halo_queue::answer(ctx, id, halo_queue::Answer::Failed(reason)).await?
        }
        Answer::Declined(reason) => decline(ctx, id, reason).await?,
    }
    closed(ctx, id)
}

async fn decline(ctx: &Ctx, id: u64, reason: String) -> Result<(), Error> {
    let row = open_row(ctx, id)?;
    let service = asked(&row)?.request.service().to_owned();
    if !halo_queue::heard(ctx, id)? {
        evict(ctx, &row.node, &service)?;
        if let Some(node) = elected(ctx, &service)? {
            return halo_queue::hand(ctx, id, node, row.ask).map(drop);
        }
    }
    halo_queue::answer(ctx, id, halo_queue::Answer::Failed(reason)).await
}

pub(crate) async fn events(ctx: &Ctx, events: Vec<Event>) -> Result<(), Error> {
    halo_queue::events(ctx, events, expiring).await
}

pub(crate) async fn end_stream(
    ctx: &Ctx,
    id: u64,
    events: u64,
    end: StreamEnd,
) -> Result<(), Error> {
    let end = match end {
        StreamEnd::Complete { status, headers } => {
            halo_queue::End::Complete(abi::encode(&http::Response {
                status,
                headers,
                body: Vec::new(),
            }))
        }
        StreamEnd::Cut { reason } => halo_queue::End::Cut(reason),
    };
    halo_queue::end(ctx, id, events, end).await?;
    closed(ctx, id)
}

pub(crate) fn expire(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if let Some(row) = halo_queue::row(ctx, id)? {
        let held = ctx.env().height.saturating_sub(row.assigned) >= DEFAULT_WAIT;
        let unheard = !halo_queue::heard(ctx, id)?;
        let signed_since = SERVED
            .get(ctx, &row.node)?
            .is_some_and(|served| served > row.assigned);
        let injecting = INJECTS.has(ctx, &id);
        let idle = held && unheard && !signed_since && !injecting;
        if idle {
            evict(ctx, &row.node, asked(&row)?.request.service())?;
        }
    }
    halo_queue::expire(ctx, id)?;
    closed(ctx, id)
}

pub(crate) fn assigned(
    ctx: &QueryCtx,
    key: &[u8],
    page: &PageRequest,
) -> Result<PageResponse<RequestRow>, Error> {
    halo_queue::pending(ctx, key, page)?.try_map(request_row_of)
}

pub type Placed = (Vec<RequestRow>, Vec<(RequestRow, String)>);

pub async fn placed_follow(ctx: &Ctx, key: &[u8]) -> Result<(), Error> {
    halo_queue::placed_follow_assigned(ctx, crate::PROGRAM, key).await
}

pub fn placed_assigned(
    ctx: &QueryCtx,
    event: abi::role::halo::Event,
    restarted: &str,
) -> Result<Option<Placed>, Error> {
    let Some(mut assigned) = halo_queue::placed_assigned(ctx, crate::PROGRAM, event)? else {
        return Ok(None);
    };
    let lost = assigned.lost(restarted);
    let due = (assigned.due.into_iter())
        .map(request_row_of)
        .collect::<Result<_, _>>()?;
    let lost = (lost.into_iter())
        .map(|(row, why)| request_row_of(row).map(|row| (row, why)))
        .collect::<Result<_, _>>()?;
    Ok(Some((due, lost)))
}

pub fn placed_endpoints(ctx: &QueryCtx) -> Result<Vec<(String, Endpoint)>, Error> {
    ENDPOINTS.rows_of(ctx, crate::PROGRAM, Range::prefix(ENDPOINTS.prefix()))
}

pub fn placed_endpoint(ctx: &QueryCtx, name: &str) -> Result<Option<Endpoint>, Error> {
    ENDPOINTS.row_of(ctx, crate::PROGRAM, &name.to_owned())
}

pub fn placed_injects(ctx: &QueryCtx, id: u64) -> Result<Vec<Inject>, Error> {
    Ok(INJECTS
        .row_of(ctx, crate::PROGRAM, &id)?
        .unwrap_or_default())
}

pub fn placed_sender(ctx: &QueryCtx, id: u64) -> Result<Option<AccountNumber>, Error> {
    let row = halo_queue::placed_row(ctx, crate::PROGRAM, id)?;
    Ok(row
        .map(|row| asked(&row))
        .transpose()?
        .and_then(|asked| asked.sender))
}

pub fn placed_request(ctx: &QueryCtx, node: &[u8], id: u64) -> Result<Option<RequestRow>, Error> {
    let row = halo_queue::placed_row(ctx, crate::PROGRAM, id)?;
    (row.filter(|row| row.node == node))
        .map(request_row_of)
        .transpose()
}

pub fn placed_served(ctx: &QueryCtx, key: &[u8]) -> Result<Vec<String>, Error> {
    let row = NODES.row_of(ctx, crate::PROGRAM, &key.to_vec())?;
    Ok(row.map(|row| row.services).unwrap_or_default())
}

pub(crate) fn request_row(ctx: &QueryCtx, id: u64) -> Result<Option<RequestRow>, Error> {
    halo_queue::row(ctx, id)?.map(request_row_of).transpose()
}

pub(crate) fn sender(ctx: &QueryCtx, id: u64) -> Result<Option<AccountNumber>, Error> {
    let row = halo_queue::row(ctx, id)?;
    Ok(row
        .map(|row| asked(&row))
        .transpose()?
        .and_then(|asked| asked.sender))
}

pub(crate) fn node(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Option<NodeRow>, Error> {
    NODES.get(ctx, key)
}

pub(crate) fn nodes(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<NodeRow>, Error> {
    Ok(NODES.range(ctx, page)?.map(|(_, row)| row))
}

pub(crate) fn service(ctx: &QueryCtx, name: &str) -> Result<Option<RegisteredService>, Error> {
    SERVICES
        .get(ctx, &name.to_owned())?
        .map(|row| answered(ctx, row))
        .transpose()
}

pub(crate) fn services(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<RegisteredService>, Error> {
    SERVICES
        .range(ctx, page)?
        .try_map(|(_, row)| answered(ctx, row))
}
