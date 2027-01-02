//! The most wakes the relay may hand on for a linked network in a day, and what it counted of each. The
//! relay asks for both before a batch, and tells what it counted by its own key, which may say that and
//! nothing else here. A network that sends through another's relay keeps what that one said of its limit.
use std::collections::BTreeMap;

use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use crosspond_contract::lets::by_whoever_holds_links;
use program::{Error, ExecCtx, QueryCtx, invalid, not_found};
use push_contract::{
    Counted, DAY_MS, LimitReached, Limits, LinkId, MaySend, NetworkId, ROLE, Routed, SentBy,
    Tallied,
};
use store::{Item, Map, PageRequest, PageResponse};

use crate::{ROUTED, sender};

const DAYS: usize = 31;
const PAGE: u64 = 500;

pub(crate) const FOR_ALL: Item<u64> = Item::new("limit");
pub(crate) const OF_ONE: Map<NetworkId, u64> = Map::new("limits/");
pub(crate) const SENT: Map<NetworkId, Relayed> = Map::new("sent/");
pub(crate) const REACHED: Item<LimitReached> = Item::new("limit-reached");

/// What the relay told of one network.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Relayed {
    link: LinkId,
    total: Counted,
    days: BTreeMap<u64, Counted>,
}

pub(crate) fn set_limit(
    ctx: &ExecCtx,
    a_day: Option<u64>,
    network: Option<NetworkId>,
) -> Result<(), Error> {
    let holder = crosspond_trait::here(ctx)?.holder;
    let does = "says how many phone notifications another workspace may send through this one";
    by_whoever_holds_links(ctx, &holder, ROLE, does)?;
    if a_day == Some(0) {
        return Err(invalid(
            "a limit of 0 is no limit but an end: crosspond's Decide turns off a network's phone notifications, and its people see that it did",
        ));
    }
    let Some(network) = network else {
        match a_day {
            Some(most) => FOR_ALL.put(ctx, &most),
            None => FOR_ALL.remove(ctx),
        }
        return Ok(());
    };
    if crosspond_trait::links_to(ctx, network)?.is_empty() {
        return Err(not_found(format!(
            "this network was never linked with {}: crosspond's Connections lists those it is, each with its network",
            abi::hex(&network)
        )));
    }
    match a_day {
        Some(most) => OF_ONE.put(ctx, &network, &most),
        None => OF_ONE.remove(ctx, &network),
    }
    Ok(())
}

pub(crate) fn limits(ctx: &QueryCtx) -> Result<Limits, Error> {
    Ok(Limits {
        for_all: FOR_ALL.get(ctx)?,
        of_one: OF_ONE.all(ctx)?.into_iter().collect(),
    })
}

pub(crate) fn may_send(ctx: &QueryCtx, link: Option<LinkId>) -> Result<MaySend, Error> {
    let day = ctx.env().time / DAY_MS;
    let over = match link {
        Some(link) => crosspond_trait::link(ctx, link)?,
        None => None,
    };
    let (a_day, counted) = match over.map(|over| over.network) {
        Some(network) => (limits(ctx)?.on(&network), counted_on(ctx, &network, day)?),
        None => (None, Counted::default()),
    };
    Ok(MaySend {
        sender: sender(ctx, link)?,
        a_day,
        day,
        counted,
    })
}

pub(crate) fn relay_answered(
    ctx: &ExecCtx,
    route: &Routed,
    reached: Option<LimitReached>,
) -> Result<(), Error> {
    if ROUTED.get(ctx)?.as_ref() == Some(route) {
        match reached {
            Some(reached) => REACHED.put(ctx, &reached),
            None => REACHED.remove(ctx),
        }
    }
    Ok(())
}

pub(crate) fn reached(ctx: &QueryCtx) -> Result<Option<LimitReached>, Error> {
    let today = ctx.env().time / DAY_MS;
    Ok(REACHED.get(ctx)?.filter(|reached| reached.day >= today))
}

fn counted_on(ctx: &QueryCtx, network: &NetworkId, day: u64) -> Result<Counted, Error> {
    let told = SENT.get(ctx, network)?;
    let counted = told.and_then(|told| told.days.get(&day).copied());
    Ok(counted.unwrap_or_default())
}

pub(crate) fn signed_by_this_networks_relay(ctx: &ExecCtx) -> Result<bool, Error> {
    let runs_here = ROUTED.get(ctx)?.filter(|route| route.link.is_none());
    let Ok(signer) = ctx.env().signer() else {
        return Ok(false);
    };
    Ok(runs_here.is_some_and(|route| signer == route.relay.key))
}

pub(crate) fn tally(ctx: &ExecCtx, tallied: Vec<Tallied>) -> Result<(), Error> {
    let today = ctx.env().time / DAY_MS;
    for Tallied { link, day, counted } in tallied {
        if day > today {
            return Err(invalid(format!(
                "day {day} has not begun here: count by the day MaySend answers"
            )));
        }
        let Some(over) = crosspond_trait::link(ctx, link)? else {
            continue;
        };
        let mut sent = SENT.get(ctx, &over.network)?.unwrap_or_else(|| Relayed {
            link,
            total: Counted::default(),
            days: BTreeMap::new(),
        });
        sent.link = sent.link.max(link);
        sent.take(day, counted);
        SENT.put(ctx, &over.network, &sent);
    }
    Ok(())
}

impl Relayed {
    fn take(&mut self, day: u64, counted: Counted) {
        let first_kept = self.days.keys().next().copied();
        let is_let_go = self.days.len() == DAYS && first_kept > Some(day);
        if is_let_go {
            return;
        }
        let known = self.days.entry(day).or_default();
        let more = counted.beyond(*known);
        *known += more;
        self.total += more;
        while self.days.len() > DAYS {
            self.days.pop_first();
        }
    }
}

pub(crate) fn sent(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Open<SentBy>>, Error> {
    let rows = SENT.range(ctx, &page.bounded(PAGE))?;
    rows.try_map(|(network, Relayed { link, total, days })| {
        Ok(Open::from(SentBy {
            network,
            link,
            name: crosspond_trait::called(ctx, link)?,
            total,
            days,
        }))
    })
}
