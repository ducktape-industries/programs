//! Moves the offers compute kept in `offered/` while a want also named owners into `offers/`, recodes
//! such runs to name labels alone, drops the start reports `unreported/` kept while a node claimed
//! again once it reported, indexes by kind, in the line each waits in, the runs queued before, and
//! ends the runs `stopping/` kept while a cancelled run waited for its node.
use ::program::kernel::error_from;
use ::program::{Ctx, Error, ExecCtx, Range, Reply};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use store::{Map, PageRequest, Set};

use crate::{
    Kind, Migrating, OFFERS, Offer, Op, OwnersOffer, Run, Want, run_of, runs_ahead, waiting_line,
};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct LabeledOffer {
    pub labels: Vec<String>,
    pub reserved: bool,
    pub read: Vec<String>,
    pub toolchains: Vec<(String, String)>,
    pub connect: Option<Vec<u16>>,
    pub cache_bound: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct LabeledOwnersOffer {
    pub owner: AccountNumber,
    pub offer: LabeledOffer,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct OldWant {
    labels: Vec<String>,
    owners: Option<u64>,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct OldRun {
    account: AccountNumber,
    body: Vec<u8>,
    want: OldWant,
    every: u64,
    keep: String,
}

pub(crate) const OFFERED: Map<Vec<u8>, LabeledOwnersOffer> = Map::new("offered/");
pub(crate) const UNREPORTED: Set<(Vec<u8>, u64)> = Set::new("unreported/");
pub(crate) const STOPPING: Set<u64> = Set::new("stopping/");

pub(crate) async fn migrate(
    ctx: &Ctx,
    rows: Migrating,
    limit: u32,
) -> Result<Option<Migrating>, Error> {
    match rows {
        Migrating::Cancelled => stopping(ctx, limit).await,
        kept => page(ctx, kept, limit),
    }
}

pub(crate) fn page(ctx: &ExecCtx, rows: Migrating, limit: u32) -> Result<Option<Migrating>, Error> {
    match rows {
        Migrating::Offers { after } => offers(ctx, after, limit),
        Migrating::Runs { after } => {
            let next = halo_queue::recode_asks(ctx, after, limit, recoded)?;
            let runs = next.map(|after| Migrating::Runs { after: Some(after) });
            Ok(Some(runs.unwrap_or(Migrating::Unreported)))
        }
        Migrating::Unreported => unreported(ctx, limit),
        Migrating::Waiting { after } => waiting(ctx, after, limit),
        Migrating::Cancelled => Ok(Some(Migrating::Cancelled)),
    }
}

pub(crate) fn cancelled_page(ctx: &ExecCtx, limit: u32) -> Result<bool, Error> {
    let left = STOPPING.range(ctx, &PageRequest::first(u64::from(limit)))?;
    if !left.items.is_empty() {
        let rows = Migrating::Cancelled;
        let own = ctx.env().program.clone();
        ctx.emit(own, &Op::Migrate { rows, limit }, Reply::None);
    }
    Ok(left.next.is_some())
}

async fn stopping(ctx: &Ctx, limit: u32) -> Result<Option<Migrating>, Error> {
    let left = STOPPING.range(ctx, &PageRequest::first(u64::from(limit.max(1))))?;
    for id in &left.items {
        STOPPING.remove(ctx, id);
        if halo_queue::call_of(ctx, *id)?.is_some() {
            crate::cancelled(ctx, *id).await?;
        }
    }
    Ok(left.next.map(|_| Migrating::Cancelled))
}

fn unreported(ctx: &ExecCtx, limit: u32) -> Result<Option<Migrating>, Error> {
    let left = UNREPORTED.range(ctx, &PageRequest::first(u64::from(limit.max(1))))?;
    for report in &left.items {
        UNREPORTED.remove(ctx, report);
    }
    Ok(Some(match left.next {
        Some(_) => Migrating::Unreported,
        None => Migrating::Waiting { after: None },
    }))
}

fn waiting(ctx: &ExecCtx, after: Option<u64>, limit: u32) -> Result<Option<Migrating>, Error> {
    let size = u64::from(limit.max(1));
    let queued = halo_queue::queued_after(ctx, after, size)?;
    for waiting in &queued {
        let run = run_of(&waiting.ask)?;
        waiting_line(runs_ahead(&run)).insert(ctx, &(Kind::of(&run).key(), waiting.id));
    }
    let last = queued.last().map(|waiting| waiting.id);
    Ok(match ((queued.len() as u64) < size, last) {
        (false, Some(after)) => Some(Migrating::Waiting { after: Some(after) }),
        _ => Some(Migrating::Cancelled),
    })
}

fn offers(ctx: &ExecCtx, after: Option<Vec<u8>>, limit: u32) -> Result<Option<Migrating>, Error> {
    let size = u64::from(limit.max(1));
    let mut range = Range::prefix(OFFERED.prefix());
    if let Some(after) = &after {
        range = range.after(OFFERED.key(after));
    }
    let rows = OFFERED.scan(ctx, range.limit(size))?;
    let every_offer_read = (rows.len() as u64) < size;
    let last = rows.last().map(|(node, _)| node.clone());
    for (node, old) in rows {
        if OFFERS.get(ctx, &node)?.is_none() {
            let offer = Offer {
                read: old.offer.read,
                toolchains: old.offer.toolchains,
                connect: old.offer.connect,
            };
            let owner = old.owner;
            crate::keep_offer(ctx, &node, Some(OwnersOffer { owner, offer }))?;
        }
        OFFERED.remove(ctx, &node);
    }
    let next = match (every_offer_read, last) {
        (false, Some(after)) => Migrating::Offers { after: Some(after) },
        _ => Migrating::Runs { after: None },
    };
    Ok(Some(next))
}

fn recoded(ask: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    if abi::decode::<Run>(ask).is_ok() {
        return Ok(None);
    }
    let old: OldRun = abi::decode(ask).map_err(error_from)?;
    let labels = old.want.labels;
    let run = Run {
        account: old.account,
        body: old.body,
        want: Want { labels },
        every: old.every,
        keep: old.keep,
    };
    Ok(Some(abi::encode(&run)))
}
