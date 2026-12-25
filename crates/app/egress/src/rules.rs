//! What each op checks and writes: a service its owner registers and says who may answer (the access
//! list on `services/<name>`), a program's call, elected to the node with the fewest open among those
//! halo places egress on now with what the service's endpoint needs, that node's answer (whole, or as
//! events in `seq` order, then the stream's end), and what ends a call early. Egress keeps no list of nodes.
use ::program::kernel::error_from;
use ::program::{
    BlobId, Cause, Ctx, Error, ExecCtx, Need, Ownership, Party, QueryCtx, Resource, invalid,
    not_found, unauthorized, wrong_state,
};
use abi::role::halo::{Capability, MAX_PAGE, Placement};
use halo_queue::{Terms, node_label};
use store::{PageRequest, PageResponse};

use crate::state::{Asked, CODED, ELECTED, ENDPOINTS, RESERVED_NODES, RETIRED, SERVERS, SERVICES};
use crate::{
    AccountNumber, Answer, CROSSPOND, Delivery, Endpoint, Event, HTTP, Op, RELAY, RESERVED,
    RegisteredService, Request, RequestRow, Servers, ServiceRow, StreamEnd, WEB_OFF,
    WEB_TAKES_NO_ENDPOINT, http,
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
        .ok_or_else(|| not_found(format!("no service named {name} is registered: Services lists those that are, and http asks any address of the web")))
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
    let Some(reserved_to) = ownership_contract::acting_account(ctx, &owner)? else {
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
        | Op::Request { .. }
        | Op::RequestInjecting { .. }
        | Op::Answer { .. }
        | Op::Events(_)
        | Op::EndStream { .. }
        | Op::Expire { .. }
        | Op::Migrate { .. }
        | Op::Rejoin { .. }
        | Op::Withdraw { .. }
        | Op::Lost { .. }
        | Op::Hear
        | Op::CarryOn => Vec::new(),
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

fn owner_of(ctx: &QueryCtx, row: &ServiceRow) -> Result<ownership_contract::Party, Error> {
    let recorded = ownership_contract::recorded_owner(ctx, SERVICES.key(&row.name))?;
    Ok(recorded.unwrap_or(ownership_contract::Party::Account(row.owner)))
}

fn listed(owner: ownership_contract::Party) -> Option<Party> {
    match owner {
        ownership_contract::Party::Account(number) => Some(Party::Account(number)),
        ownership_contract::Party::Program(program) => Some(Party::Program(program)),
        ownership_contract::Party::Group(_) | ownership_contract::Party::Vote => None,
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
            "{name} is egress's own service: only the validators' vote chooses who serves it. {}",
            ctx.env().ask_to_vote(abi::role::EGRESS)
        )));
    }
    Ok(())
}

fn live_policy(ctx: &QueryCtx, id: ownership_contract::PolicyId) -> Result<(), Error> {
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership_contract::Query::Policy { id };
    match ctx.query::<ownership_contract::Query, ownership_contract::Reply>(guardian, &asked)? {
        ownership_contract::Reply::Policy(Some(policy)) if !policy.retired => Ok(()),
        _ => Err(not_found(format!("no live ownership policy {id}"))),
    }
}

fn admitted(
    ctx: &QueryCtx,
    policy: ownership_contract::PolicyId,
    key: &[u8],
) -> Result<bool, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::OfKey { key: key.to_vec() };
    let account =
        match ctx.query::<identity_contract::Query, identity_contract::Reply>(identity, &asked) {
            Ok(identity_contract::Reply::Number(Some(account))) => account,
            _ => return Ok(false),
        };
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership_contract::Query::Admits { policy, account };
    match ctx.query::<ownership_contract::Query, ownership_contract::Reply>(guardian, &asked)? {
        ownership_contract::Reply::Admits(admits) => Ok(admits),
        _ => Err(invalid("ownership answers Admits with Admits")),
    }
}

pub(crate) fn servers(ctx: &QueryCtx, name: &str) -> Result<Option<Servers>, Error> {
    if !RESERVED.contains(&name) {
        registered(ctx, name)?;
    }
    Ok(Eligible::of(ctx, name)?.servers)
}

fn check_parts(ctx: &QueryCtx, parts: &[BlobId]) -> Result<(), Error> {
    let missing = parts.iter().find(|part| ctx.blob_stat(**part).is_none());
    match missing {
        Some(part) => Err(ctx.env().unheld("part", *part)),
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
        HTTP => head.check().map_err(error_from)?,
        RELAY => return Err(invalid("relay is asked with Request::Relay")),
        CROSSPOND => return Err(invalid("crosspond is asked with Request::Crosspond")),
        named => {
            registered(ctx, named)?;
            head.check_path().map_err(error_from)?;
        }
    }
    check_parts(ctx, body)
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
    if name == HTTP {
        return Err(invalid(WEB_TAKES_NO_ENDPOINT));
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

pub(crate) fn open_web(ctx: &ExecCtx) {
    SERVERS.put(ctx, &HTTP.to_owned(), &Servers::Anyone);
}

fn check_base(service: &str, base: &str) -> Result<(), Error> {
    let catalog = base == crate::CATALOG_BASE && !RESERVED.contains(&service);
    if catalog {
        return Ok(());
    }
    let head = abi::role::halo::http::Head {
        method: abi::role::halo::http::Method::Get,
        target: base.to_owned(),
        headers: Vec::new(),
    };
    head.check().map_err(error_from)?;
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

enum Answers {
    Never,
    Refuses(Terms),
    Yes,
}

struct Eligible {
    service: String,
    needs: Option<Vec<Capability>>,
    listed: Option<Vec<Vec<u8>>>,
    servers: Option<Servers>,
}

impl Eligible {
    fn of(ctx: &QueryCtx, service: &str) -> Result<Eligible, Error> {
        let service = service.to_owned();
        let listed = match RESERVED.contains(&service.as_str()) {
            true => RESERVED_NODES.get(ctx, &service)?.unwrap_or_default(),
            false => SERVICES
                .get(ctx, &service)?
                .map(|row| row.nodes)
                .unwrap_or_default(),
        };
        let the_web = service == HTTP;
        let needs = match the_web {
            true => Some(vec![Capability::Http]),
            false => endpoint(ctx, &service)?.map(|endpoint| endpoint.needs),
        };
        let (listed, servers) = match SERVERS.get(ctx, &service)? {
            Some(servers) => (None, Some(servers)),
            None if !listed.is_empty() => (Some(listed), None),
            None if !the_web && needs.is_some() => (None, Some(Servers::Anyone)),
            None => (None, Some(Servers::Nobody)),
        };
        Ok(Eligible {
            service,
            needs,
            listed,
            servers,
        })
    }

    fn closed(&self) -> bool {
        self.needs.is_none() | (self.servers == Some(Servers::Nobody))
    }

    fn admits(&self, ctx: &QueryCtx, placed: &Placement) -> Result<bool, Error> {
        let mut needs = self.needs.iter().flatten();
        let granted = needs.all(|need| placed.grants.contains(need));
        if self.closed() | !granted {
            return Ok(false);
        }
        match &self.servers {
            Some(Servers::Policy(policy)) => admitted(ctx, *policy, &placed.node),
            _ => Ok(true),
        }
    }

    fn placed_after(
        &self,
        ctx: &QueryCtx,
        after: Option<Vec<u8>>,
        limit: u32,
    ) -> Result<(Vec<Placement>, Option<Vec<u8>>), Error> {
        if self.closed() {
            return Ok((Vec::new(), None));
        }
        let Some(listed) = &self.listed else {
            return halo_queue::slots(ctx, after, limit);
        };
        let from = after.map_or(0, |after| listed.partition_point(|node| *node <= after));
        let to = listed.len().min(from + limit as usize);
        let mut placed = Vec::new();
        for node in &listed[from..to] {
            placed.extend(halo_queue::placed_on(ctx, node)?);
        }
        let next = (to < listed.len()).then(|| listed[to - 1].clone());
        Ok((placed, next))
    }

    fn next(&self, ctx: &QueryCtx, mut after: Option<Vec<u8>>) -> Result<Option<Placement>, Error> {
        loop {
            let (placed, next) = self.placed_after(ctx, after, 1)?;
            if let Some(placed) = placed.into_iter().next() {
                return Ok(Some(placed));
            }
            if next.is_none() {
                return Ok(None);
            }
            after = next;
        }
    }

    fn turn_after(
        &self,
        ctx: &QueryCtx,
        last: Option<Vec<u8>>,
    ) -> Result<Option<Placement>, Error> {
        match self.next(ctx, last)? {
            Some(next) => Ok(Some(next)),
            None => self.next(ctx, None),
        }
    }

    fn wanted(&self, terms: &Terms, node: &[u8]) -> Vec<String> {
        let label = node_label(node);
        let named_by_key = self.listed.is_some() & terms.labels.contains(&label);
        named_by_key.then_some(label).into_iter().collect()
    }

    fn takes(&self, terms: &Terms, node: &[u8], caller: Option<AccountNumber>) -> bool {
        terms.takes(&self.wanted(terms, node), caller)
    }

    fn answers_someone(&self, ctx: &QueryCtx, placed: &Placement) -> Result<bool, Error> {
        if !self.admits(ctx, placed)? {
            return Ok(false);
        }
        let terms = halo_queue::terms_of(ctx, placed.id)?;
        let first_named = terms.callers.iter().flatten().next().copied();
        Ok(self.takes(&terms, &placed.node, first_named))
    }

    fn answers(
        &self,
        ctx: &QueryCtx,
        placed: &Placement,
        caller: Option<AccountNumber>,
    ) -> Result<Answers, Error> {
        if !self.admits(ctx, placed)? {
            return Ok(Answers::Never);
        }
        let terms = halo_queue::terms_of(ctx, placed.id)?;
        Ok(match self.takes(&terms, &placed.node, caller) {
            true => Answers::Yes,
            false => Answers::Refuses(terms),
        })
    }

    fn least_busy(
        &self,
        ctx: &QueryCtx,
        last: Option<Vec<u8>>,
        caller: Option<AccountNumber>,
    ) -> Result<Vec<u8>, Error> {
        let mut turn = self.turn_after(ctx, last)?;
        let first = turn.as_ref().map(|placed| placed.node.clone());
        let mut least: Option<(u64, Vec<u8>)> = None;
        let mut refusal: Option<Error> = None;
        while let Some(placed) = turn {
            let fewer_than = least
                .as_ref()
                .map_or(u64::from(MAX_PAGE), |(open, _)| *open);
            match self.answers(ctx, &placed, caller)? {
                Answers::Never => {}
                Answers::Refuses(terms) => {
                    refusal.get_or_insert_with(|| self.refused(&placed, &terms, caller));
                }
                Answers::Yes => {
                    let open = halo_queue::held(ctx, &placed.node, fewer_than)?;
                    let fewest = least.is_none() | (open < fewer_than);
                    if fewest {
                        least = Some((open, placed.node.clone()));
                    }
                    if open == 0 {
                        break;
                    }
                }
            }
            turn = self
                .turn_after(ctx, Some(placed.node))?
                .filter(|next| Some(&next.node) != first.as_ref());
        }
        match least {
            Some((_, node)) => Ok(node),
            None => Err(refusal.unwrap_or_else(|| self.unanswered())),
        }
    }

    fn refused(&self, placed: &Placement, terms: &Terms, caller: Option<AccountNumber>) -> Error {
        let unnamed = terms.reserved & self.wanted(terms, &placed.node).is_empty();
        let why = match (unnamed, caller) {
            (true, _) => format!(
                "is reserved to requests that name one of its labels ({}), and a request names one only where its service's Assign list names the node by key: the validators' vote opens the slot to every request with halo's Terms, once the node's owner lets the network place there with Attach",
                terms.labels.join(", ")
            ),
            (false, Some(account)) => format!(
                "takes calls only from the accounts its terms name, and account {account} is not one: whoever rules the slot adds it with halo's ChangeTerms"
            ),
            (false, None) => {
                "takes calls only from the accounts its terms name, and this one was sent as none"
                    .to_owned()
            }
        };
        unauthorized(format!(
            "no node that may answer {} takes this request: egress's slot {} on node {} {why}",
            self.service,
            placed.id,
            abi::hex(&placed.node)
        ))
    }

    fn web_is_off(&self) -> bool {
        self.service == HTTP && self.servers == Some(Servers::Nobody)
    }

    fn unanswered(&self) -> Error {
        if self.web_is_off() {
            return not_found(WEB_OFF);
        }
        let service = &self.service;
        not_found(match (&self.needs, &self.servers) {
            (None, _) => format!(
                "{service} has no endpoint, so no node can answer it: its owner sends Endpoint with its address as base"
            ),
            (Some(_), Some(Servers::Nobody)) => {
                format!(
                    "no one chose who answers {service}: its owner sends Servers with servers anyone, for any node that runs egress, or Assign with the nodes that may"
                )
            }
            (Some(_), None) => format!(
                "none of the nodes Assign named for {service} runs egress with the grants it needs: Servers or Assign chooses again"
            ),
            (Some(needs), _) => {
                let needs: Vec<&str> = needs.iter().map(|need| need.as_str()).collect();
                format!(
                    "no node that may answer {service} runs egress with the grants it needs ({})",
                    needs.join(", ")
                )
            }
        })
    }
}

pub(crate) fn serving(
    ctx: &QueryCtx,
    service: &str,
    page: &PageRequest,
) -> Result<PageResponse<Vec<u8>>, Error> {
    let eligible = Eligible::of(ctx, service)?;
    let listing = page
        .bounded(u64::from(MAX_PAGE))
        .listing(ctx, PageRequest::scope_of(&eligible.service))?;
    let after = listing.after().map(<[u8]>::to_vec);
    let (placed, next) = eligible.placed_after(ctx, after, listing.limit() as u32)?;
    let mut nodes = Vec::new();
    for placed in placed {
        if eligible.answers_someone(ctx, &placed)? {
            nodes.push(placed.node);
        }
    }
    Ok(listing.page(nodes, next))
}

fn elect(ctx: &ExecCtx, service: &str, caller: Option<AccountNumber>) -> Result<Vec<u8>, Error> {
    let eligible = Eligible::of(ctx, service)?;
    let last = ELECTED.get(ctx, &eligible.service)?;
    let node = eligible.least_busy(ctx, last, caller)?;
    ELECTED.put(ctx, &eligible.service, &node);
    Ok(node)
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

fn placed_row_of(call: halo_queue::Call) -> Result<RequestRow, Error> {
    request_row_of(halo_queue::Row::of(call, halo_queue::NO_EXPIRY))
}

pub(crate) async fn request(
    ctx: &Ctx,
    request: Request,
    delivery: Delivery,
    wait: Option<u64>,
) -> Result<(), Error> {
    ctx.env().sending_program().map_err(|_| {
        unauthorized("a request is answered to the program that asks for it: an agent sends one with network_call, which harness makes such a call")
    })?;
    let called = matches!(ctx.env().cause, Cause::Call { .. });
    if !called {
        return Err(wrong_state(
            "a request is a call: the program awaits egress with ctx.call",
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
    let sender = ctx.env().sender.clone().and_then(|sender| sender.account());
    let node = elect(ctx, request.service(), sender)?;
    let parts = request.parts().to_vec();
    let asked = halo_queue::Asked {
        ask: abi::encode(&Asked { request, sender }),
        node,
        delivery,
        wait,
    };
    let id = halo_queue::request(ctx, asked, expiring).await?;
    halo_queue::hold(ctx, id, &parts)
}

pub(crate) async fn answer(ctx: &Ctx, id: u64, answer: Answer) -> Result<(), Error> {
    match answer {
        Answer::Output(output) => {
            halo_queue::answer(ctx, id, halo_queue::Answer::Output(output)).await
        }
        Answer::Failed(reason) => {
            halo_queue::answer(ctx, id, halo_queue::Answer::Failed(reason)).await
        }
        Answer::Declined(_) => Err(invalid(
            "Declined is retired: a request stays with the node it was elected to; answer Output or Failed",
        )),
    }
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
    halo_queue::end(ctx, id, events, end).await
}

pub(crate) fn expire(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    halo_queue::expire(ctx, id)
}

pub(crate) async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    let (ids, left) = halo_queue::left_by(ctx, &node, limit)?;
    for id in ids {
        halo_queue::lose_left(ctx, &node, id).await?;
    }
    halo_queue::lost_on(ctx, left, &Op::Lost { node, limit }).await?;
    ctx.set_return_data(abi::encode(&left));
    Ok(())
}

pub(crate) fn hear(ctx: &ExecCtx) -> Result<(), Error> {
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::hear_lost(ctx, &lost)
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
    halo_queue::placed_follow_assigned(ctx, key).await?;
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::placed_hears(ctx, &lost, &Op::Hear).await
}

pub fn placed_assigned(
    ctx: &QueryCtx,
    event: abi::role::halo::Event,
    restarted: &str,
) -> Result<Option<Placed>, Error> {
    let Some(mut assigned) = halo_queue::placed_assigned(ctx, event)? else {
        return Ok(None);
    };
    let lost = assigned.lost(restarted);
    let due = (assigned.due.into_iter())
        .map(placed_row_of)
        .collect::<Result<_, _>>()?;
    let lost = (lost.into_iter())
        .map(|(call, why)| placed_row_of(call).map(|row| (row, why)))
        .collect::<Result<_, _>>()?;
    Ok(Some((due, lost)))
}

pub fn placed_endpoint(ctx: &QueryCtx, name: &str) -> Result<Option<Endpoint>, Error> {
    ENDPOINTS.row_of(ctx, &ctx.env().program, &name.to_owned())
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
