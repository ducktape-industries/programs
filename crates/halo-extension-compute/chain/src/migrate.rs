//! The rows earlier builds kept, which an upgrade walks: offers and runs are brought to what this build
//! reads, the runs that are checks are told of as every run is, and runs still stopping are ended.
use ::program::kernel::error_from;
use ::program::{Ctx, Error, ExecCtx, Range};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use forge_ci_contract::runner::RunEvent;
use halo_queue::Delivery;
use identity_contract::AccountNumber;
use store::{Map, PageRequest, Set};

use crate::{Kind, OFFERS, Offer, OwnersOffer, Run, Want, run_of, turn, waiting_line};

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

/// Where the walk over offers and runs goes on: a page stores it as its cursor, so its tags stay.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) enum Stage {
    Offers { after: Option<Vec<u8>> },
    Runs { after: Option<u64> },
    Unreported,
    Waiting { after: Option<u64> },
}

pub(crate) const OFFERED: Map<Vec<u8>, LabeledOwnersOffer> = Map::new("offered/");
pub(crate) const UNREPORTED: Set<(Vec<u8>, u64)> = Set::new("unreported/");
pub(crate) const STOPPING: Set<u64> = Set::new("stopping/");

/// The runs that are a check of forge-ci's, kept while compute claimed and reported each itself. Each
/// is told of from now on as any other run is, by the op forge-ci hears of its runs with.
pub(crate) const CHECK_OF: Map<u64, u64> = Map::new("check_of/");
pub(crate) const RUN_OF: Map<(AccountNumber, u64), u64> = Map::new("run_of/");
pub(crate) const UNCLAIMED: Set<u64> = Set::new("unclaimed/");

/// What the events of the run of `check` follow: forge-ci's op up to its event.
fn told_of(check: u64) -> Vec<u8> {
    let event = RunEvent {
        id: 0,
        seq: 0,
        data: Vec::new(),
    };
    let unsaid = abi::encode(&event).len();
    let mut op = abi::encode(&forge_ci_contract::Op::Told { check, event });
    op.truncate(op.len() - unsaid);
    op
}

pub(crate) fn told_as_runs(ctx: &ExecCtx, limit: u32) -> Result<bool, Error> {
    let page = PageRequest::first(u64::from(limit));
    let checks = CHECK_OF.range(ctx, &page)?;
    for (run, check) in checks.items {
        let deliver = told_of(check);
        halo_queue::redeliver(ctx, run, Delivery::Events { deliver })?;
        CHECK_OF.remove(ctx, &run);
        UNCLAIMED.remove(ctx, &run);
    }
    let by_check = RUN_OF.range(ctx, &page)?;
    for (check, _) in by_check.items {
        RUN_OF.remove(ctx, &check);
    }
    Ok(checks.next.is_some() || by_check.next.is_some())
}

pub(crate) fn page(ctx: &ExecCtx, from: Stage, limit: u32) -> Result<Option<Stage>, Error> {
    match from {
        Stage::Offers { after } => offers(ctx, after, limit),
        Stage::Runs { after } => {
            let next = halo_queue::recode_asks(ctx, after, limit, recoded)?;
            let runs = next.map(|after| Stage::Runs { after: Some(after) });
            Ok(Some(runs.unwrap_or(Stage::Unreported)))
        }
        Stage::Unreported => unreported(ctx, limit),
        Stage::Waiting { after } => waiting(ctx, after, limit),
    }
}

/// Whether runs are left to end. Ending one waits on other programs, which no upgrade can, so each
/// `CarryOn` ends a page of them (`end_stopping`) before its walks go on.
pub(crate) fn still_stopping(ctx: &ExecCtx) -> Result<bool, Error> {
    let left = STOPPING.range(ctx, &PageRequest::first(1))?;
    Ok(!left.items.is_empty())
}

pub(crate) async fn end_stopping(ctx: &Ctx, limit: u32) -> Result<(), Error> {
    let left = STOPPING.range(ctx, &PageRequest::first(u64::from(limit)))?;
    for id in left.items {
        STOPPING.remove(ctx, &id);
        if halo_queue::call_of(ctx, id)?.is_some() {
            crate::cancelled(ctx, id).await?;
        }
    }
    Ok(())
}

fn unreported(ctx: &ExecCtx, limit: u32) -> Result<Option<Stage>, Error> {
    let left = UNREPORTED.range(ctx, &PageRequest::first(u64::from(limit.max(1))))?;
    for report in &left.items {
        UNREPORTED.remove(ctx, report);
    }
    Ok(Some(match left.next {
        Some(_) => Stage::Unreported,
        None => Stage::Waiting { after: None },
    }))
}

fn waiting(ctx: &ExecCtx, after: Option<u64>, limit: u32) -> Result<Option<Stage>, Error> {
    let size = u64::from(limit.max(1));
    let queued = halo_queue::queued_after(ctx, after, size)?;
    for waiting in &queued {
        let run = run_of(&waiting.ask)?;
        waiting_line(turn(&run)).insert(ctx, &(Kind::of(&run).key(), waiting.id));
    }
    let last = queued.last().map(|waiting| waiting.id);
    Ok(match ((queued.len() as u64) < size, last) {
        (false, Some(after)) => Some(Stage::Waiting { after: Some(after) }),
        _ => None,
    })
}

fn offers(ctx: &ExecCtx, after: Option<Vec<u8>>, limit: u32) -> Result<Option<Stage>, Error> {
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
        (false, Some(after)) => Stage::Offers { after: Some(after) },
        _ => Stage::Runs { after: None },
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
