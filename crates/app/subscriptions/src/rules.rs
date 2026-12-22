//! What each op checks and writes: a subscription kept per address and program, an announcement at
//! addresses of the announcer's own numbered and handed once to each program subscribed to one of
//! them, above them or to a related address, and each subscriber's refusal kept as undelivered.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{
    Error, ExecCtx, MessageId, Outcome, ProgramId, QueryCtx, Reply as Wanted, invalid, unauthorized,
};

use crate::state::{HANDING, LAST, SUBSCRIBED, UNDELIVERED};
use crate::{
    Announced, Announcement, PageRequest, PageResponse, Seeded, Undelivered, canonical,
    canonical_in, lineage, program_of, renames,
};

fn not_a_path(address: &str) -> Error {
    invalid(format!(
        "`{address}` is not a duck:// path: write a program and its tail without the network, like @ducktape-industries/forge/programs/change/12"
    ))
}

fn address_of(ctx: &QueryCtx, address: &str) -> Result<String, Error> {
    canonical(ctx, address)?.ok_or_else(|| not_a_path(address))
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
        SUBSCRIBED.put(ctx, &(address_of(ctx, &address)?, subscriber), &deliver);
    }
    Ok(())
}

pub(crate) fn subscribe(ctx: &ExecCtx, address: &str, deliver: Vec<u8>) -> Result<(), Error> {
    let subscriber = ctx.env().sending_program()?;
    SUBSCRIBED.put(ctx, &(address_of(ctx, address)?, subscriber), &deliver);
    Ok(())
}

pub(crate) fn unsubscribe(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let subscriber = ctx.env().sending_program()?;
    SUBSCRIBED.remove(ctx, &(address_of(ctx, address)?, subscriber));
    Ok(())
}

fn own_addresses(
    ctx: &ExecCtx,
    announcer: &str,
    renames: &[(String, String)],
    named: &[String],
) -> Result<Vec<String>, Error> {
    let mut owners = BTreeSet::new();
    let mut addresses = Vec::new();
    for address in named {
        let address = canonical_in(renames, address).ok_or_else(|| not_a_path(address))?;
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
    let above: BTreeSet<String> = named.filter_map(|at| lineage(at)).flatten().collect();
    let mut hearing = BTreeMap::new();
    for address in above {
        for (subscriber, deliver) in subscribed_to(ctx, &address)? {
            hearing.insert(subscriber, deliver);
        }
    }
    Ok(hearing)
}

pub(crate) fn announce(ctx: &ExecCtx, announced: Announced) -> Result<(), Error> {
    if announced.addresses.is_empty() {
        return Err(invalid(
            "an announcement names at least one address of the announcer's own",
        ));
    }
    let announcer = ctx.env().sending_program()?;
    let renamed = renames(ctx)?;
    let addresses = own_addresses(ctx, &announcer, &renamed, &announced.addresses)?;
    let related = own_addresses(ctx, &announcer, &renamed, &announced.related)?;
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
    let hearing = hearing(ctx, &activity)?;
    if hearing.is_empty() {
        ctx.set_return_data(abi::encode(&None::<u64>));
        return Ok(());
    }
    LAST.put(ctx, &n);
    for (subscriber, deliver) in hearing {
        let payload = Announcement::payload(&deliver, &activity);
        let handed = ctx.emit_raw(subscriber.clone(), payload, Wanted::Wanted);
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
    let listed = SUBSCRIBED.range_of(ctx, &address_of(ctx, address)?, page)?;
    Ok(listed.map(|((_, subscriber), _)| subscriber))
}

pub(crate) fn undelivered(
    ctx: &QueryCtx,
    subscriber: &ProgramId,
    page: &PageRequest,
) -> Result<PageResponse<Undelivered>, Error> {
    let listed = UNDELIVERED.range_of(ctx, subscriber, page)?;
    Ok(listed.map(|(_, refused)| refused))
}
