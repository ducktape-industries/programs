//! What each op checks and writes: a service its owner registers and assigns (the access list on
//! `services/<name>`), a key serving (nobody, anyone or the keys of the accounts an ownership policy admits, or an Assign list, narrowed by its endpoint's needs, or the key a `box-<key>` name names), a program's call and the elected key's answer (whole, or as events in `seq` order, then the stream's end) or expiry.
//! A node that declines, or lets a request it held for a default wait expire unheard and signed no `Serve` since, is taken off that service.
use ::program::kernel::error_from;
use ::program::{
    BlobId, Cause, Ctx, Error, ExecCtx, Need, Origin, Ownership, Party, QueryCtx, Renames, Reply,
    Resource, code, invalid, not_found, unauthorized, wrong_state,
};
use store::{Listing, PageRequest, PageResponse};

use crate::state::{
    ASSIGNED, CAPABILITIES, COUNT, EARLY, ELECTED, ELIGIBLE, ENDPOINTS, EXPIRIES, Ending, HANDED,
    NODES, REQUESTS, RESERVED_NODES, RETIRED, SENDERS, SERVED, SERVERS, SERVICES, SERVING, STREAMS,
    Stored, Stream,
};
use crate::{
    AccountNumber, Answer, CROSSPOND, Capability, DEFAULT_WAIT, Delivery, Endpoint, Event, HTTP,
    NodeRow, Op, PROGRAM, RELAY, RESERVED, RegisteredService, Request, RequestRow, Servers,
    ServiceRow, StreamEnd, box_key, box_service, http, names_a_key,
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
    crate::state::ROUTES.remove(ctx, &name);
    crate::state::UNLABELLED.remove(ctx, &name);
    SERVERS.remove(ctx, &name);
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
    follow(ctx, &ctx.renames(height)?, first, last)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    follow(ctx, &Renames::of(from, to), None, None)
}

fn follow(
    ctx: &ExecCtx,
    renamed: &Renames,
    first: Option<u64>,
    last: Option<u64>,
) -> Result<(), Error> {
    let mut range = REQUESTS.prefix_of(&());
    if let Some(first) = first {
        range.start = REQUESTS.key(&first);
    }
    if let Some(last) = last {
        range.end = Some([REQUESTS.key(&last), vec![0]].concat());
    }
    for (id, mut stored) in REQUESTS.scan(ctx, range)? {
        let Some(to) = renamed.moved(&stored.row.requester) else {
            continue;
        };
        stored.row.requester = to.clone();
        REQUESTS.put(ctx, &id, &stored);
    }
    Ok(())
}

pub fn service_key(name: &str) -> String {
    format!("services/{name}")
}

pub(crate) fn needs(ctx: &QueryCtx, op: &Op) -> Result<Vec<Need>, Error> {
    if let Op::Unregister { service } = op {
        registered(ctx, service)?;
    }
    Ok(match op {
        Op::Assign { service, .. } | Op::Servers { service, .. }
            if RESERVED.contains(&service.as_str()) =>
        {
            Vec::new()
        }
        Op::Assign { service, .. }
        | Op::Servers { service, .. }
        | Op::Unregister { service }
        | Op::Route { service, .. }
        | Op::Endpoint { service, .. } => vec![Need::write(service_key(service))],
        Op::Register { .. }
        | Op::Serve { .. }
        | Op::Offer { .. }
        | Op::Request { .. }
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
        ownership::Party::Foreign(foreign) => Some(Party::Foreign(foreign)),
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
    if ctx.env().authority().is_err() {
        return Err(unauthorized(format!(
            "{name} is egress's own service: only the validators' vote chooses who serves it"
        )));
    }
    match nodes.is_empty() {
        true => RESERVED_NODES.remove(ctx, &name),
        false => RESERVED_NODES.put(ctx, &name, &nodes),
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
) -> Result<Option<Servers>, Error> {
    if let Some(servers) = SERVERS.get(ctx, &service.to_owned())? {
        return Ok(Some(servers));
    }
    Ok(match (admitted.is_empty(), RESERVED.contains(&service)) {
        (false, _) => None,
        (true, true) => Some(Servers::Anyone),
        (true, false) => Some(Servers::Nobody),
    })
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
    let stopping = services.is_empty();
    let offered = offered_mask(ctx, &key)?;
    let since = match NODES.get(ctx, &key)? {
        Some(previous) => {
            for service in previous.services {
                ELIGIBLE.remove(ctx, &(service.clone(), offered, key.clone()));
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
        ELIGIBLE.insert(ctx, &(service.clone(), offered, key.clone()));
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

pub(crate) fn offer(ctx: &ExecCtx, mut capabilities: Vec<Capability>) -> Result<(), Error> {
    let key = ctx.env().signer()?;
    capabilities.sort();
    capabilities.dedup();
    let was = offered_mask(ctx, &key)?;
    let now = mask(&capabilities);
    if was != now
        && let Some(node) = NODES.get(ctx, &key)?
    {
        for service in node.services {
            ELIGIBLE.remove(ctx, &(service.clone(), was, key.clone()));
            ELIGIBLE.insert(ctx, &(service, now, key.clone()));
        }
    }
    if capabilities.is_empty() {
        CAPABILITIES.remove(ctx, &key);
    } else {
        CAPABILITIES.put(ctx, &key, &capabilities);
    }
    Ok(())
}

pub(crate) fn set_endpoint(
    ctx: &ExecCtx,
    name: String,
    endpoint: Option<Endpoint>,
) -> Result<(), Error> {
    steered(ctx, &name)?;
    let Some(mut endpoint) = endpoint else {
        ENDPOINTS.remove(ctx, &name);
        return Ok(());
    };
    check_parts(ctx, &[endpoint.code])?;
    endpoint.needs.sort();
    endpoint.needs.dedup();
    ENDPOINTS.put(ctx, &name, &endpoint);
    Ok(())
}

pub(crate) fn endpoint(ctx: &QueryCtx, name: &str) -> Result<Option<Endpoint>, Error> {
    ENDPOINTS.get(ctx, &name.to_owned())
}

pub(crate) fn capabilities(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Vec<Capability>, Error> {
    Ok(CAPABILITIES.get(ctx, key)?.unwrap_or_default())
}

fn covers(ctx: &QueryCtx, key: &Vec<u8>, needs: &[Capability]) -> Result<bool, Error> {
    if needs.is_empty() {
        return Ok(true);
    }
    let offered = capabilities(ctx, key)?;
    Ok(needs.iter().all(|need| offered.contains(need)))
}

pub(crate) fn bit(capability: &Capability) -> u32 {
    match capability {
        Capability::Http => 1,
        Capability::Stream => 1 << 1,
        Capability::Files => 1 << 2,
        Capability::Chain => 1 << 3,
        Capability::Submit => 1 << 4,
        Capability::Process => 1 << 5,
        Capability::Secrets => 1 << 6,
        Capability::Workdir => 1 << 7,
    }
}

fn mask(capabilities: &[Capability]) -> u32 {
    capabilities
        .iter()
        .fold(0, |mask, capability| mask | bit(capability))
}

fn covering(needs: &[Capability]) -> Vec<u32> {
    let need = mask(needs);
    let free = mask(&Capability::ALL) & !need;
    let mut covering = vec![need];
    let mut more = free;
    while more != 0 {
        covering.push(need | more);
        more = (more - 1) & free;
    }
    covering.sort_unstable();
    covering
}

fn offered_mask(ctx: &QueryCtx, key: &[u8]) -> Result<u32, Error> {
    Ok(mask(&capabilities(ctx, &key.to_vec())?))
}

struct Eligible {
    service: String,
    boxed: Option<Vec<u8>>,
    admitted: Vec<Vec<u8>>,
    servers: Option<Servers>,
    listed: bool,
    needs: Vec<Capability>,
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
        let needs = endpoint(ctx, &service)?
            .map(|endpoint| endpoint.needs)
            .unwrap_or_default();
        let servers = servers_of(ctx, &service, &admitted)?;
        let listed = servers.is_none();
        Ok(Eligible {
            boxed: box_key(&service),
            service,
            admitted,
            servers,
            listed,
            needs,
        })
    }

    fn serves(&self, ctx: &QueryCtx, key: &[u8]) -> bool {
        SERVING.has(ctx, &(self.service.clone(), key.to_vec()))
    }

    fn admits(&self, ctx: &QueryCtx, key: &Vec<u8>) -> Result<bool, Error> {
        if let Some(boxed) = &self.boxed {
            return Ok(boxed == key);
        }
        if !covers(ctx, key, &self.needs)? {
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
            if self.serves(ctx, key) && covers(ctx, key, &self.needs)? {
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
            if self.serves(ctx, key) && covers(ctx, key, &self.needs)? {
                return Ok(Some(key.clone()));
            }
        }
        Ok(None)
    }

    fn next_open(&self, ctx: &QueryCtx, last: Option<&Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
        if self.needs.is_empty() {
            let all = SERVING.prefix_of(&self.service);
            if let Some(last) = last {
                let key = SERVING.key(&(self.service.clone(), last.clone()));
                if let Some((_, next)) = SERVING.scan(ctx, all.clone().after(key).limit(1))?.pop() {
                    return Ok(Some(next));
                }
            }
            return Ok(SERVING.scan(ctx, all.limit(1))?.pop().map(|(_, key)| key));
        }
        let covering = covering(&self.needs);
        if let Some(last) = last {
            let at = offered_mask(ctx, last)?;
            for &offered in covering.iter().filter(|offered| **offered >= at) {
                let after = (offered == at).then_some(last);
                if let Some(next) = self.first_offering(ctx, offered, after)? {
                    return Ok(Some(next));
                }
            }
        }
        for &offered in &covering {
            if let Some(next) = self.first_offering(ctx, offered, None)? {
                return Ok(Some(next));
            }
        }
        Ok(None)
    }

    fn first_offering(
        &self,
        ctx: &QueryCtx,
        offered: u32,
        after: Option<&Vec<u8>>,
    ) -> Result<Option<Vec<u8>>, Error> {
        let offering = ELIGIBLE.prefix_of(&(self.service.clone(), offered));
        let from = match after {
            Some(key) => {
                offering.after(ELIGIBLE.key(&(self.service.clone(), offered, key.clone())))
            }
            None => offering,
        };
        Ok(ELIGIBLE
            .scan(ctx, from.limit(1))?
            .pop()
            .map(|(_, _, key)| key))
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
            false => "key admitted with the capabilities its endpoint needs".to_owned(),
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
    let offered = offered_mask(ctx, node)?;
    ELIGIBLE.remove(ctx, &(service.to_owned(), offered, node.to_vec()));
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

fn hand_to(ctx: &ExecCtx, mut stored: Stored, node: Vec<u8>) {
    let id = stored.row.id;
    ASSIGNED.remove(ctx, &(stored.row.node.clone(), id));
    ASSIGNED.insert(ctx, &(node.clone(), id));
    stored.row.node = node;
    REQUESTS.put(ctx, &id, &stored);
    HANDED.put(ctx, &id, &ctx.env().height);
}

fn expiry_height(made: u64, wait: u64) -> Result<u64, Error> {
    if wait == 0 {
        return Err(invalid("a request waits at least one block"));
    }
    made.checked_add(wait).ok_or_else(|| {
        invalid(format!(
            "a wait of {wait} blocks from height {made} passes the last height: reduce the wait to fit the remaining heights"
        ))
    })
}

pub(crate) async fn request(
    ctx: &Ctx,
    request: Request,
    delivery: Delivery,
    wait: Option<u64>,
) -> Result<(), Error> {
    let requester = ctx.env().sending_program()?;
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
    let made = ctx.env().height;
    let wait = wait.unwrap_or(DEFAULT_WAIT);
    let expires = expiry_height(made, wait)?;
    let (request, placed) = crate::routes::resolve(ctx, request).await?;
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
    let id = COUNT.get(ctx)?.unwrap_or(0) + 1;
    COUNT.put(ctx, &id);
    crate::routes::picked(ctx, id, placed);
    let expiry = ctx.schedule(expires, PROGRAM, &Op::Expire { id }).await?;
    let ticket = ctx.defer()?;
    let row = RequestRow {
        id,
        requester,
        request,
        delivery,
        node,
        made,
        expiry,
    };
    ASSIGNED.insert(ctx, &(row.node.clone(), id));
    REQUESTS.put(ctx, &id, &Stored { row, ticket, wait });
    if let Some(account) = ctx.env().sender.clone().and_then(|sender| sender.account()) {
        SENDERS.put(ctx, &id, &account);
    }
    Ok(())
}

fn expiry_of(ctx: &QueryCtx, row: &RequestRow) -> Result<u64, Error> {
    Ok(EXPIRIES.get(ctx, &row.id)?.unwrap_or(row.expiry))
}

fn current(ctx: &QueryCtx, mut row: RequestRow) -> Result<RequestRow, Error> {
    row.expiry = expiry_of(ctx, &row)?;
    Ok(row)
}

fn open(ctx: &QueryCtx, id: u64) -> Result<Stored, Error> {
    REQUESTS
        .get(ctx, &id)?
        .ok_or_else(|| not_found(format!("no open request {id}")))
}

fn close(ctx: &ExecCtx, stored: Stored, answer: Result<Vec<u8>, Error>) -> Result<(), Error> {
    let row = stored.row;
    REQUESTS.remove(ctx, &row.id);
    SENDERS.remove(ctx, &row.id);
    EXPIRIES.remove(ctx, &row.id);
    HANDED.remove(ctx, &row.id);
    ASSIGNED.remove(ctx, &(row.node.clone(), row.id));
    STREAMS.remove(ctx, &row.id);
    drop_early(ctx, row.id)?;
    crate::routes::settle(ctx, row.id, &answer)?;
    ctx.resolve(stored.ticket, answer)?;
    Ok(())
}

fn drop_early(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    for (key, _) in EARLY.scan(ctx, EARLY.prefix_of(&id))? {
        EARLY.remove(ctx, &key);
    }
    Ok(())
}

fn from_its_node(ctx: &Ctx, id: u64) -> Result<Stored, Error> {
    let key = ctx.env().signer()?;
    let stored = open(ctx, id)?;
    if stored.row.node != key {
        return Err(unauthorized(format!(
            "request {id} was elected to another node"
        )));
    }
    let same_block = ctx.env().height <= stored.row.made;
    if same_block {
        return Err(wrong_state(format!(
            "request {id} is answered in a later block than the one that made it: wait for the next block before answering"
        )));
    }
    Ok(stored)
}

fn stream_event_prefix(stored: &Stored) -> Result<&[u8], Error> {
    match &stored.row.delivery {
        Delivery::Events { deliver } | Delivery::Batches { deliver } => Ok(deliver),
        Delivery::Whole => Err(wrong_state(format!(
            "request {} asked for its answer whole: send a whole answer instead of events",
            stored.row.id
        ))),
    }
}

pub(crate) async fn answer(ctx: &Ctx, id: u64, answer: Answer) -> Result<(), Error> {
    let stored = from_its_node(ctx, id)?;
    let service = stored.row.request.service().to_owned();
    let answered = match answer {
        Answer::Output(output) => Ok(output),
        Answer::Failed(reason) => Err(failed(&service, &reason)),
        Answer::Declined(reason) => {
            let heard = STREAMS.get(ctx, &id)?.is_some();
            if !heard {
                evict(ctx, &stored.row.node, &service)?;
                if let Some(node) = elected(ctx, &service)? {
                    hand_to(ctx, stored, node);
                    return Ok(());
                }
            }
            Err(failed(&service, &reason))
        }
    };
    ctx.cancel(expiry_of(ctx, &stored.row)?).await?;
    close(ctx, stored, answered)
}

pub(crate) async fn events(ctx: &Ctx, events: Vec<Event>) -> Result<(), Error> {
    if events.is_empty() {
        return Err(invalid("an Events op carries at least one event"));
    }
    let mut events = events.into_iter().peekable();
    while let Some(first) = events.next() {
        let id = first.id;
        let stored = from_its_node(ctx, id)?;
        let deliver = stream_event_prefix(&stored)?.to_vec();
        let mut stream = STREAMS.get(ctx, &id)?.unwrap_or_default();
        let height = ctx.env().height;
        let unmoved = stream.moved != height;
        if unmoved {
            let expires = expiry_height(height, stored.wait)?;
            ctx.cancel(expiry_of(ctx, &stored.row)?).await?;
            let expiry = ctx.schedule(expires, PROGRAM, &Op::Expire { id }).await?;
            EXPIRIES.put(ctx, &id, &expiry);
            stream.moved = height;
        }
        let same_request = std::iter::once(first).chain(std::iter::from_fn(|| {
            events.next_if(|event| event.id == id)
        }));
        let mut ready = Vec::new();
        for event in same_request {
            hear(ctx, &stored.row, &mut ready, &mut stream, event)?;
        }
        if !ready.is_empty() {
            match stored.row.delivery {
                Delivery::Batches { .. } => {
                    let mut payload = deliver;
                    payload.extend(abi::encode(&ready));
                    ctx.emit_raw(stored.row.requester.clone(), payload, Reply::Wanted);
                }
                Delivery::Events { .. } => {
                    for event in ready {
                        ctx.emit_raw(
                            stored.row.requester.clone(),
                            event.payload(&deliver),
                            Reply::Wanted,
                        );
                    }
                }
                Delivery::Whole => unreachable!(),
            }
        }
        let heard_out = stream
            .ending
            .clone()
            .filter(|ending| stream.next >= ending.events);
        match heard_out {
            Some(ending) => finish(ctx, stored, ending).await?,
            None => STREAMS.put(ctx, &id, &stream),
        }
    }
    Ok(())
}

enum Arrival {
    Restart,
    Repeat,
    Due,
    Early,
}

fn arrival(next: u64, seq: u64) -> Arrival {
    let restarted = seq == 0 && next > 0;
    if restarted {
        return Arrival::Restart;
    }
    match seq.cmp(&next) {
        std::cmp::Ordering::Less => Arrival::Repeat,
        std::cmp::Ordering::Equal => Arrival::Due,
        std::cmp::Ordering::Greater => Arrival::Early,
    }
}

fn hear(
    ctx: &ExecCtx,
    row: &RequestRow,
    ready: &mut Vec<Event>,
    stream: &mut Stream,
    event: Event,
) -> Result<(), Error> {
    match arrival(stream.next, event.seq) {
        Arrival::Restart => restart(ctx, row, ready, stream, event),
        Arrival::Repeat => Ok(()),
        Arrival::Due => due(ctx, row, ready, stream, event),
        Arrival::Early => {
            EARLY.put(ctx, &(row.id, event.seq), &event.data);
            Ok(())
        }
    }
}

fn restart(
    ctx: &ExecCtx,
    row: &RequestRow,
    ready: &mut Vec<Event>,
    stream: &mut Stream,
    event: Event,
) -> Result<(), Error> {
    drop_early(ctx, row.id)?;
    stream.next = 0;
    stream.ending = None;
    due(ctx, row, ready, stream, event)
}

fn due(
    ctx: &ExecCtx,
    row: &RequestRow,
    ready: &mut Vec<Event>,
    stream: &mut Stream,
    event: Event,
) -> Result<(), Error> {
    let mut event = event;
    loop {
        stream.next = event.seq + 1;
        ready.push(event);
        let following = (row.id, stream.next);
        let Some(data) = EARLY.get(ctx, &following)? else {
            return Ok(());
        };
        EARLY.remove(ctx, &following);
        event = Event {
            id: row.id,
            seq: stream.next,
            data,
        };
    }
}

pub(crate) async fn end_stream(
    ctx: &Ctx,
    id: u64,
    events: u64,
    end: StreamEnd,
) -> Result<(), Error> {
    let stored = from_its_node(ctx, id)?;
    stream_event_prefix(&stored)?;
    let mut stream = STREAMS.get(ctx, &id)?.unwrap_or_default();
    let ending = Ending { events, end };
    let unheard = stream.next < events;
    if unheard {
        stream.ending = Some(ending);
        STREAMS.put(ctx, &id, &stream);
        return Ok(());
    }
    finish(ctx, stored, ending).await
}

async fn finish(ctx: &Ctx, stored: Stored, ending: Ending) -> Result<(), Error> {
    ctx.cancel(expiry_of(ctx, &stored.row)?).await?;
    let Ending { events, end } = ending;
    let ended = match &end {
        StreamEnd::Complete { status, headers } => Ok(abi::encode(&http::Response {
            status: *status,
            headers: headers.clone(),
            body: Vec::new(),
        })),
        StreamEnd::Cut { reason } => Err(Error::new(
            crate::STREAM_CUT,
            format!("the stream broke off, the node sent {events} events: {reason}"),
        )),
    };
    close(ctx, stored, ended)
}

fn failed(service: &str, reason: &str) -> Error {
    wrong_state(format!("the {service} service failed: {reason}"))
}

pub(crate) fn expire(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let env = ctx.env();
    let Cause::Scheduled { entry } = env.cause else {
        return Err(unauthorized(
            "a request expires only by its own scheduled run",
        ));
    };
    let from_itself = env.origin == Origin::Program(env.program.clone());
    if !from_itself {
        return Err(unauthorized(
            "a request expires only by the run egress scheduled",
        ));
    }
    let stored = open(ctx, id)?;
    let its_expiry = expiry_of(ctx, &stored.row)? == entry;
    if !its_expiry {
        return Err(unauthorized(format!(
            "entry {entry} is not request {id}'s expiry"
        )));
    }
    let given = HANDED.get(ctx, &id)?.unwrap_or(stored.row.made);
    let held = env.height.saturating_sub(given) >= DEFAULT_WAIT;
    let unheard = STREAMS.get(ctx, &id)?.is_none();
    let signed_since = SERVED
        .get(ctx, &stored.row.node)?
        .is_some_and(|served| served > given);
    let deaf = held && unheard && !signed_since;
    if deaf {
        evict(ctx, &stored.row.node, stored.row.request.service())?;
    }
    let waited = env.height.saturating_sub(stored.row.made);
    let expired = Error::new(
        crate::EXPIRED,
        format!("request {id} expired after {waited} blocks"),
    );
    close(ctx, stored, Err(expired))
}

pub(crate) fn assigned(ctx: &QueryCtx, key: &Vec<u8>) -> Result<Vec<RequestRow>, Error> {
    ASSIGNED
        .scan(ctx, ASSIGNED.prefix_of(key))?
        .into_iter()
        .map(|(_, id)| current(ctx, open(ctx, id)?.row))
        .collect()
}

pub(crate) fn request_row(ctx: &QueryCtx, id: u64) -> Result<Option<RequestRow>, Error> {
    REQUESTS
        .get(ctx, &id)?
        .map(|stored| current(ctx, stored.row))
        .transpose()
}

pub(crate) fn sender(ctx: &QueryCtx, id: u64) -> Result<Option<AccountNumber>, Error> {
    SENDERS.get(ctx, &id)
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
