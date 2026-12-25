//! The bundles an agent's ops put in blobs, by the conversation that sent them: whoever puts a bundle
//! ends it, so harness ends these for the agent once their conversation closed and nothing it sent goes
//! on. A part or a pack was used as an op named it; of other kinds only what a program holds is ended.
use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx};
use blob::contract::{Bundle, Op as Blobs, Query, Reply};
use store::Map;

use crate::Asking;
use crate::state::STREAMING;

pub(crate) const UPLOADS: Map<(u64, u64), AccountNumber> = Map::new("uploads/");
pub(crate) const ROWS_AN_UPLOAD: u64 = 8;

const USED_AS_NAMED: [&str; 2] = [crate::PART, forge_contract::PACK_KIND];

pub(crate) fn puts(ctx: &QueryCtx, target: &str, op: &[u8]) -> Result<bool, Error> {
    let put = abi::encode(&Blobs::Put { blobs: Vec::new() });
    if op.first() != put.first() {
        return Ok(false);
    }
    ctx.same_program(target, ctx.env().role(abi::role::BLOBS)?)
}

pub(crate) fn sent(
    ctx: &ExecCtx,
    thread: u64,
    agent: AccountNumber,
    output: &[u8],
) -> Result<(), Error> {
    let bundle: u64 = abi::decode(output).map_err(::program::kernel::error_from)?;
    UPLOADS.put(ctx, &(thread, bundle), &agent);
    leave_with_a_closed(ctx, thread)
}

pub(crate) fn leave_with_a_closed(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let uploads = UPLOADS.scan(ctx, UPLOADS.prefix_of(&id).limit(1))?;
    if uploads.is_empty() {
        return Ok(());
    }
    let thread = crate::agents::thread(ctx, id)?;
    match thread.closed && thread.asking == Asking::Idle {
        true => crate::leaving::leave(ctx, id),
        false => Ok(()),
    }
}

fn goes_on(ctx: &QueryCtx, thread: u64, agent: AccountNumber) -> Result<bool, Error> {
    let streams = STREAMING.scan(ctx, STREAMING.prefix_of(&thread).limit(1))?;
    Ok(!streams.is_empty() || crate::bookings::any_ahead_of(ctx, agent, thread)?)
}

pub(crate) fn leaving(
    ctx: &ExecCtx,
    thread: u64,
    limit: u64,
) -> Result<Vec<(u64, AccountNumber)>, Error> {
    let of_thread = UPLOADS.prefix_of(&thread).limit(limit);
    let rows = UPLOADS.scan(ctx, of_thread)?;
    let Some((_, agent)) = rows.first() else {
        return Ok(Vec::new());
    };
    if goes_on(ctx, thread, *agent)? {
        return Ok(Vec::new());
    }
    let ending = rows.into_iter().map(|((thread, bundle), agent)| {
        UPLOADS.remove(ctx, &(thread, bundle));
        (bundle, agent)
    });
    Ok(ending.collect())
}

pub(crate) async fn end(ctx: &Ctx, uploads: Vec<(u64, AccountNumber)>) -> Result<(), Error> {
    for (n, agent) in uploads {
        let custody = ctx.env().role(abi::role::BLOBS)?.clone();
        let Reply::Bundle(Some(bundle)) = ctx.query(&custody, &Query::Bundle { n })? else {
            continue;
        };
        for op in ends(n, bundle) {
            let _ = ctx
                .carry_raw_as(agent, custody.clone(), abi::encode(&op))
                .await;
        }
    }
    Ok(())
}

fn ends(n: u64, bundle: Bundle) -> Vec<Blobs> {
    let used = |kind: &str| USED_AS_NAMED.contains(&kind);
    let releases = USED_AS_NAMED
        .into_iter()
        .filter(|kind| bundle.blobs.iter().any(|entry| entry.kind == *kind))
        .map(|kind| Blobs::Release {
            from: n,
            to: n + 1,
            kind: kind.to_owned(),
        });
    let others = bundle.blobs.iter().filter(|entry| !used(&entry.kind));
    let blobs: Vec<_> = others.map(|entry| entry.id).collect();
    let taken = (!blobs.is_empty()).then_some(Blobs::Taken { blobs });
    releases.chain(taken).collect()
}
