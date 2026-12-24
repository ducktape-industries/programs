//! Egress request evidence linked to the model response or tool execution that made it.
use crate::{PageRequest, PageResponse};
pub(crate) use harness_contract::UsageEgress;

use program::{Error, ExecCtx, QueryCtx};

use store::Map;

pub(crate) const REQUESTS: Map<(u64, String, u64), super::UsageKey> =
    Map::packed("usage-egress/", "usage-requests/").brought_by("usage by request in packs");
pub(crate) const COUNTS: Map<(u64, String), u64> =
    Map::packed("usage-egress-count/", "usage-request-counts/")
        .brought_by("counts of requests in packs");

pub(crate) fn keep(
    ctx: &ExecCtx,
    thread: u64,
    call: &str,
    request: UsageEgress,
) -> Result<(), Error> {
    let row = crate::agents::thread(ctx, thread)?;
    let identity = (thread, call.to_owned());
    let count = COUNTS.get(ctx, &identity)?.unwrap_or_default();
    let record = super::UsageRecord {
        attribution_known: true,
        agent: row.agent,
        conversation: thread,
        event: 0,
        frame: None,
        height: ctx.env().height,
        time: ctx.env().time,
        started: None,
        finished: None,
        execution: Some(call.to_owned()),
        kind: super::UsageKind::Egress {
            call: call.to_owned(),
            request,
        },
    };
    let key = super::insert(ctx, record)?;
    REQUESTS.put(ctx, &(thread, call.to_owned(), count), &key);
    COUNTS.put(ctx, &identity, &(count + 1));
    Ok(())
}

pub(crate) fn read(
    ctx: &QueryCtx,
    thread: u64,
    call: String,
    page: &PageRequest,
) -> Result<PageResponse<UsageEgress>, Error> {
    let key = (thread, call);
    let listing = page.listing(ctx, PageRequest::scope_of(&key))?;
    let rows = REQUESTS.scan(ctx, listing.scan_ahead(&REQUESTS.key(&key)))?;
    let records = rows
        .into_iter()
        .map(|(key, record)| {
            let record = super::RECORDS.get(ctx, &record)?.ok_or_else(|| {
                program::corrupt("usage-egress", &REQUESTS.key(&key), "points at no record")
            })?;
            let super::UsageKind::Egress { request, .. } = record.kind else {
                return Err(program::corrupt(
                    "usage-egress",
                    &REQUESTS.key(&key),
                    "points at another record kind",
                ));
            };
            Ok((REQUESTS.key(&key), request))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(listing.reply(records))
}

pub(crate) fn http(
    request: &egress_contract::Request,
    started: u64,
    finished: u64,
    answer: &Result<Vec<u8>, Error>,
) -> Option<UsageEgress> {
    let egress_contract::Request::Http { service, head, .. } = request else {
        return None;
    };
    let status = answer
        .as_ref()
        .ok()
        .and_then(|bytes| abi::decode::<abi::role::halo::http::Response>(bytes).ok())
        .map(|response| response.status);
    Some(UsageEgress {
        service: service.clone(),
        method: format!("{:?}", head.method),
        target: head.target.clone(),
        started,
        answered: finished,
        failed: if answer.is_err() {
            Some(true)
        } else {
            status.map(|status| status >= 400)
        },
        status,
    })
}

pub(crate) fn called(
    ctx: &ExecCtx,
    thread: u64,
    call: &str,
    request: &egress_contract::Request,
    started: u64,
    answer: &Result<Vec<u8>, Error>,
) -> Result<(), Error> {
    if let Some(record) = http(request, started, ctx.env().time, answer) {
        keep(ctx, thread, call, record)?;
    }
    Ok(())
}

pub(crate) fn request(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
) -> Option<egress_contract::Request> {
    let is_egress = ctx
        .env()
        .roles
        .get(abi::role::EGRESS)
        .is_some_and(|program| program == target);
    if !is_egress {
        return None;
    }
    match abi::decode::<::egress_contract::Op>(payload).ok()? {
        ::egress_contract::Op::Request { request, .. } => Some(request),
        _ => None,
    }
}
