//! What each op checks and writes: an announcement numbered and handed once to each program
//! subscribed at or above one of its addresses or to a related one, a refusal kept as undelivered,
//! and the newest activity each account caused.
use std::collections::{BTreeMap, BTreeSet};

use ::program::abi::open::{Later, Open};
use ::program::{
    Error, ExecCtx, MessageId, Outcome, ProgramId, QueryCtx, Reply as Wanted, invalid, unauthorized,
};

use crate::state::{HANDING, LAST, NAMES, NEWEST, NEWEST_OF, SUBSCRIBED, UNDELIVERED};
use crate::{
    Announced, Announcement, Newest, PageRequest, PageResponse, Seeded, Undelivered, canonical,
    lineage, program_of, under,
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

pub(crate) fn subscribe(ctx: &ExecCtx, address: &str, deliver: Vec<u8>) -> Result<(), Error> {
    let subscriber = ctx.env().sending_program()?;
    SUBSCRIBED.put(ctx, &subscription(ctx, address, &subscriber)?, &deliver);
    Ok(())
}

pub(crate) fn unsubscribe(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let subscriber = ctx.env().sending_program()?;
    SUBSCRIBED.remove(ctx, &subscription(ctx, address, &subscriber)?);
    Ok(())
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

fn hearing(ctx: &QueryCtx, activity: &Announcement) -> Result<BTreeMap<ProgramId, Vec<u8>>, Error> {
    let named = activity.addresses.iter().chain(&activity.related);
    let mut above = BTreeSet::new();
    for at in named {
        above.extend(lineage(&kept(ctx, at)?).unwrap_or_default());
    }
    let mut hearing = BTreeMap::new();
    for address in above {
        for (subscriber, deliver) in subscribed_to(ctx, &address)? {
            hearing.insert(subscriber, deliver);
        }
    }
    Ok(hearing)
}

fn newest_first(n: u64) -> u64 {
    u64::MAX - n
}

fn keep_newest(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let caused = activity.by.zip(activity.addresses.first());
    let Some((by, address)) = caused else {
        return Ok(());
    };
    if let Some(last) = NEWEST_OF.get(ctx, &by)? {
        NEWEST.remove(ctx, &newest_first(last));
    }
    NEWEST_OF.put(ctx, &by, &activity.n);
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
    NEWEST.put(ctx, &newest_first(activity.n), &newest);
    LAST.put(ctx, &activity.n);
    Ok(())
}

pub(crate) fn announce(ctx: &ExecCtx, announced: Announced) -> Result<(), Error> {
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
    keep_newest(ctx, &activity)?;
    let hearing = hearing(ctx, &activity)?;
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
    }
    ctx.set_return_data(abi::encode(&Some(n)));
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some((subscriber, activity)) = HANDING.get(ctx, &id.seq)? else {
        return Ok(());
    };
    HANDING.remove(ctx, &id.seq);
    if let Outcome::Rejected(refused) = outcome {
        let key = (subscriber, activity.n);
        let undelivered = Undelivered {
            activity,
            refusal: refused.message.clone(),
        };
        UNDELIVERED.put(ctx, &key, &undelivered);
    }
    Ok(())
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
    NEWEST.range(ctx, page)?.try_map(|(_, newest)| {
        let address = now(ctx, &newest.address)?;
        Ok(Open::of(&Newest { address, ..newest }))
    })
}
