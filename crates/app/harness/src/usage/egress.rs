//! Egress request evidence linked to the model response or tool execution that made it.
use crate::{PageRequest, PageResponse};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, QueryCtx};
use store::Map;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageEgress {
    pub service: String,
    pub method: String,
    pub target: String,
    pub started: u64,
    pub answered: u64,
    pub failed: Option<bool>,
    pub status: Option<u16>,
}

pub(crate) const REQUESTS: Map<(u64, String, u64), super::UsageKey> = Map::new("usage-egress/");
pub(crate) const COUNTS: Map<(u64, String), u64> = Map::new("usage-egress-count/");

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
    request: &abi::role::egress::Request,
    started: u64,
    finished: u64,
    answer: &Result<Vec<u8>, Error>,
) -> Option<UsageEgress> {
    let abi::role::egress::Request::Http { service, head, .. } = request else {
        return None;
    };
    let status = answer
        .as_ref()
        .ok()
        .and_then(|bytes| abi::decode::<abi::role::egress::http::Response>(bytes).ok())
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
    request: &abi::role::egress::Request,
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
) -> Option<abi::role::egress::Request> {
    let is_egress = ctx
        .env()
        .roles
        .get(abi::role::EGRESS)
        .is_some_and(|program| program == target);
    if !is_egress {
        return None;
    }
    match abi::decode::<::egress::Op>(payload).ok()? {
        ::egress::Op::Request { request, .. } => Some(request),
        _ => None,
    }
}
