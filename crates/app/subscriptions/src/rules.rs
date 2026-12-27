//! What each op checks and writes: an announcement numbered and handed once to each program that
//! subscribed to what it names, a refusal kept as undelivered or, of a program that no longer runs,
//! its subscriptions dropped, and each account's newest, told to those who may read it.
use std::collections::{BTreeMap, BTreeSet};

use ::program::abi::open::{Later, Open};
use ::program::{
    Error, ExecCtx, MessageId, Outcome, ProgramId, QueryCtx, Reply as Wanted, invalid, roster,
    unauthorized,
};

use identity_contract::ReadingAccount as _;

use crate::state::{
    HANDING, HANDING_TO_SOME, LAST, NAMES, NEWEST, NEWEST_OF, NEWEST_TO, SUBSCRIBED, TO_PUBLIC,
    UNDELIVERED,
};
use crate::{
    AccountNumber, Announced, Announcement, Newest, PageRequest, PageResponse, Seeded, Undelivered,
    canonical, lineage, program_of, under,
};

fn not_a_path(address: &str) -> Error {
    invalid(format!(
        "`{address}` is not a duck:// path: write a program and its tail without the network, like @ducktape-industries/forge/programs/change/12"
    ))
}

fn address_of(ctx: &QueryCtx, address: &str) -> Result<String, Error> {
    canonical(ctx, address)?.ok_or_else(|| not_a_path(address))
}

fn kept(ctx: &QueryCtx, address: &str) -> Result<String, Error> {
    let program = program_of(address).ok_or_else(|| not_a_path(address))?;
    under(address, &NAMES.stored(ctx, &program)?).ok_or_else(|| not_a_path(address))
}

fn now(ctx: &QueryCtx, address: &str) -> Result<String, Error> {
    let program = program_of(address).ok_or_else(|| not_a_path(address))?;
    under(address, &NAMES.now(ctx, &program)?).ok_or_else(|| not_a_path(address))
}

fn subscription(
    ctx: &QueryCtx,
    address: &str,
    subscriber: &str,
) -> Result<(String, ProgramId), Error> {
    let address = kept(ctx, &address_of(ctx, address)?)?;
    Ok((address, NAMES.stored(ctx, subscriber)?))
}

pub(crate) fn seed(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
    if params.is_empty() {
        return Ok(());
    }
    let seeded: Vec<Seeded> = abi::decode(params)
        .map_err(|_| invalid("subscriptions' params are a borsh list of Seeded"))?;
    for Seeded {
        address,
        subscriber,
        deliver,
    } in seeded
    {
        SUBSCRIBED.put(ctx, &subscription(ctx, &address, &subscriber)?, &deliver);
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hears {
    All,
    WhatAnyoneMayRead,
}

pub(crate) fn subscribe(
    ctx: &ExecCtx,
    address: &str,
    deliver: Vec<u8>,
    hears: Hears,
) -> Result<(), Error> {
    let subscriber = ctx.env().sending_program().map_err(|refused| {
        unauthorized(format!(
            "{}: an activity is handed to a program's own code. What wakes an agent when something happens is in the guide of the program that runs it",
            refused.message
        ))
    })?;
    let subscription = subscription(ctx, address, &subscriber)?;
    SUBSCRIBED.put(ctx, &subscription, &deliver);
    match hears {
        Hears::All => TO_PUBLIC.remove(ctx, &subscription),
        Hears::WhatAnyoneMayRead => TO_PUBLIC.insert(ctx, &subscription),
    }
    Ok(())
}

pub(crate) fn unsubscribe(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let subscriber = ctx.env().sending_program()?;
    end(ctx, &subscription(ctx, address, &subscriber)?);
    Ok(())
}

fn end(ctx: &ExecCtx, subscription: &(String, ProgramId)) {
    SUBSCRIBED.remove(ctx, subscription);
    TO_PUBLIC.remove(ctx, subscription);
}

fn own_addresses(ctx: &ExecCtx, announcer: &str, named: &[String]) -> Result<Vec<String>, Error> {
    let mut owners = BTreeSet::new();
    let mut addresses = Vec::new();
    for address in named {
        let address = address_of(ctx, address)?;
        owners.insert(program_of(&address).unwrap_or_default());
        addresses.push(address);
    }
    for owner in owners {
        let is_its_own = ctx.same_program(&owner, announcer)?;
        if !is_its_own {
            return Err(unauthorized(format!(
                "{announcer} announces only at its own addresses, and {owner}'s are not"
            )));
        }
    }
    Ok(addresses)
}

fn subscribed_to(ctx: &QueryCtx, address: &str) -> Result<Vec<(ProgramId, Vec<u8>)>, Error> {
    let rows = SUBSCRIBED.scan(ctx, SUBSCRIBED.prefix_of(&address.to_owned()))?;
    Ok(rows
        .into_iter()
        .map(|((_, subscriber), deliver)| (subscriber, deliver))
        .collect())
}

fn heard_at(ctx: &QueryCtx, activity: &Announcement) -> Result<BTreeSet<String>, Error> {
    let named = activity.addresses.iter().chain(&activity.related);
    let mut above = BTreeSet::new();
    for at in named {
        above.extend(lineage(&kept(ctx, at)?).unwrap_or_default());
    }
    Ok(above)
}

fn hearing(
    ctx: &QueryCtx,
    activity: &Announcement,
    is_for_some: bool,
) -> Result<BTreeMap<ProgramId, Vec<u8>>, Error> {
    let mut hearing = BTreeMap::new();
    for address in heard_at(ctx, activity)? {
        for (subscriber, deliver) in subscribed_to(ctx, &address)? {
            let subscription = (address.clone(), subscriber);
            let is_kept_from_it = is_for_some && TO_PUBLIC.has(ctx, &subscription);
            if !is_kept_from_it {
                hearing.insert(subscription.1, deliver);
            }
        }
    }
    Ok(hearing)
}

fn newest_first(n: u64) -> u64 {
    u64::MAX - n
}

fn keep_newest(
    ctx: &ExecCtx,
    activity: &Announcement,
    readers: Option<&[AccountNumber]>,
) -> Result<(), Error> {
    let caused = activity.by.zip(activity.addresses.first());
    let Some((by, address)) = caused else {
        return Ok(());
    };
    let newest = Newest {
        by,
        n: activity.n,
        height: activity.height,
        address: address.clone(),
        kind: activity.kind.clone(),
        text: activity.text.clone(),
        event: activity.event.clone(),
        time: Later(Some(ctx.env().time)),
    };
    LAST.put(ctx, &activity.n);
    let Some(readers) = readers else {
        if let Some(last) = NEWEST_OF.get(ctx, &by)? {
            NEWEST.remove(ctx, &newest_first(last));
        }
        NEWEST_OF.put(ctx, &by, &activity.n);
        NEWEST.put(ctx, &newest_first(activity.n), &newest);
        return Ok(());
    };
    for reader in readers {
        NEWEST_TO.put(ctx, &(*reader, by), &newest);
    }
    Ok(())
}

pub(crate) fn announce(
    ctx: &ExecCtx,
    announced: Announced,
    readers: Option<Vec<AccountNumber>>,
) -> Result<(), Error> {
    if announced.addresses.is_empty() {
        return Err(invalid(
            "an announcement names at least one address of the announcer's own",
        ));
    }
    let announcer = ctx.env().sending_program()?;
    let addresses = own_addresses(ctx, &announcer, &announced.addresses)?;
    let related = own_addresses(ctx, &announcer, &announced.related)?;
    let n = LAST.get(ctx)?.unwrap_or(0) + 1;
    let activity = Announcement {
        n,
        addresses,
        kind: announced.kind,
        by: announced.by,
        height: ctx.env().height,
        text: announced.text,
        settles: announced.settles,
        asks: announced.asks,
        closed: announced.closed,
        related,
        event: announced.event,
    };
    keep_newest(ctx, &activity, readers.as_deref())?;
    let hearing = hearing(ctx, &activity, readers.is_some())?;
    if hearing.is_empty() {
        ctx.set_return_data(abi::encode(&None::<u64>));
        return Ok(());
    }
    LAST.put(ctx, &n);
    for (subscriber, deliver) in hearing {
        let payload = Announcement::payload(&deliver, &activity);
        let runs_as = NAMES.now(ctx, &subscriber)?;
        let handed = ctx.emit_raw(runs_as, payload, Wanted::Wanted);
        HANDING.put(ctx, &handed.seq, &(subscriber, activity.clone()));
        if readers.is_some() {
            HANDING_TO_SOME.insert(ctx, &handed.seq);
        }
    }
    ctx.set_return_data(abi::encode(&Some(n)));
    Ok(())
}

fn without_what_it_was(activity: Announcement) -> Announcement {
    Announcement {
        addresses: Vec::new(),
        by: None,
        text: String::new(),
        related: Vec::new(),
        event: Vec::new(),
        ..activity
    }
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some((subscriber, activity)) = HANDING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    HANDING.remove(ctx, &id.seq);
    let only_some_may_read_it = HANDING_TO_SOME.has(ctx, &id.seq);
    if only_some_may_read_it {
        HANDING_TO_SOME.remove(ctx, &id.seq);
    }
    let Outcome::Rejected(refused) = outcome else {
        return Ok(());
    };
    if !runs(ctx, &subscriber)? {
        for address in heard_at(ctx, &activity)? {
            end(ctx, &(address, subscriber.clone()));
        }
        return Ok(());
    }
    let key = (subscriber, activity.n);
    let undelivered = Undelivered {
        activity: match only_some_may_read_it {
            true => without_what_it_was(activity),
            false => activity,
        },
        refusal: refused.message.clone(),
    };
    UNDELIVERED.put(ctx, &key, &undelivered);
    Ok(())
}

fn runs(ctx: &QueryCtx, subscriber: &str) -> Result<bool, Error> {
    let role = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = roster::Read::Program(NAMES.now(ctx, subscriber)?);
    let roster::Reply::Program { entry, .. } = ctx.query(role, &asked)?;
    Ok(entry.is_some())
}

pub(crate) fn subscribers(
    ctx: &QueryCtx,
    address: &str,
    page: &PageRequest,
) -> Result<PageResponse<ProgramId>, Error> {
    let listed = SUBSCRIBED.range_of(ctx, &kept(ctx, &address_of(ctx, address)?)?, page)?;
    listed.try_map(|((_, subscriber), _)| NAMES.now(ctx, &subscriber))
}

pub(crate) fn undelivered(
    ctx: &QueryCtx,
    subscriber: &ProgramId,
    page: &PageRequest,
) -> Result<PageResponse<Undelivered>, Error> {
    let subscriber = NAMES.stored(ctx, &ctx.runs_as(subscriber)?)?;
    let listed = UNDELIVERED.range_of(ctx, &subscriber, page)?;
    Ok(listed.map(|(_, refused)| refused))
}

pub(crate) fn newest(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<Open<Newest>>, Error> {
    let told = match ctx.reading()?.account() {
        Some(reader) => told_alone(ctx, reader)?,
        None => BTreeMap::new(),
    };
    let every = NEWEST.key(&());
    let listing = page.listing(ctx, every.clone())?;
    let passed_over = told.len() as u64;
    let ahead = listing
        .limit()
        .saturating_add(passed_over)
        .saturating_add(1);
    let anyones = NEWEST.scan(ctx, listing.scan(&every).limit(ahead))?;
    let anyones = anyones.into_iter().map(|(_, newest)| newest);
    let anyones = anyones.filter(|newest| !told.contains_key(&newest.by));
    let mut rows: Vec<Newest> = anyones.chain(told.values().cloned()).collect();
    rows.sort_by_key(|newest| newest_first(newest.n));
    let placed = |newest: Newest| (NEWEST.key(&newest_first(newest.n)), newest);
    listing
        .reply(rows.into_iter().map(placed))
        .try_map(|newest| {
            let address = now(ctx, &newest.address)?;
            Ok(Open::of(&Newest { address, ..newest }))
        })
}

fn told_alone(
    ctx: &QueryCtx,
    reader: AccountNumber,
) -> Result<BTreeMap<AccountNumber, Newest>, Error> {
    let mut told = BTreeMap::new();
    for ((_, by), newest) in NEWEST_TO.scan(ctx, NEWEST_TO.prefix_of(&reader))? {
        let anyones = NEWEST_OF.get(ctx, &by)?;
        if anyones.is_none_or(|anyones| anyones < newest.n) {
            told.insert(by, newest);
        }
    }
    Ok(told)
}
