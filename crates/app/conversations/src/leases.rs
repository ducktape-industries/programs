//! A place's hold: `Take` grants an account a conversation's foot or one thread while no one else holds
//! it; its post there, `Release`, `Break`, or losing the right to post there ends
//! it, `Busy` names who else is there and `Holders` everyone, and each end is announced.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, wrong_state};

use crate::rules;
use crate::state::{LEASES, Lease, PLACE_WATCHERS, rooted};
use crate::{Holder, Holding, PageRequest, PageResponse, PlaceEvent, Principal};

fn place(root_key: &str, thread: Option<u64>) -> (String, Option<u64>) {
    (crate::state::seq_key(root_key), thread)
}

pub(crate) fn take(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    thread: Option<u64>,
) -> Result<(), Error> {
    crate::opened::may_post(ctx, root_key, sender)?;
    let thread = rooted(ctx, root_key, thread)?;
    let key = place(root_key, thread);
    let held_by_sender = (LEASES.get(ctx, &key)?).is_some_and(|lease| lease.holder == *sender);
    if held_by_sender {
        return Ok(());
    }
    if let Some(holder) = busy(ctx, root_key, thread, sender)? {
        return Err(wrong_state(refusal(ctx, &holder, root_key, thread)));
    }
    let lease = Lease {
        holder: sender.clone(),
        height: ctx.env().height,
    };
    LEASES.put(ctx, &key, &lease);
    Ok(())
}

fn refusal(ctx: &QueryCtx, holder: &Holder, root_key: &str, thread: Option<u64>) -> String {
    let at = match thread {
        Some(root) => format!("thread {root} of {root_key}"),
        None => root_key.to_owned(),
    };
    let who = rules::handle(ctx, &holder.principal);
    format!(
        "busy: {who} holds {at}, until they post there, Release it, or someone who may post there sends Break: a hold keeps nobody from posting"
    )
}

pub(crate) fn release(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    thread: Option<u64>,
) -> Result<bool, Error> {
    let thread = rooted(ctx, root_key, thread)?;
    let key = place(root_key, thread);
    let held = LEASES.get(ctx, &key)?;
    let held_here = held.is_some_and(|lease| lease.holder == *sender);
    if held_here {
        LEASES.remove(ctx, &key);
        cleared(ctx, root_key, thread)?;
    }
    Ok(held_here)
}

pub(crate) fn break_place(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    thread: Option<u64>,
) -> Result<(), Error> {
    crate::opened::may_post(ctx, root_key, sender)?;
    let thread = rooted(ctx, root_key, thread)?;
    let key = place(root_key, thread);
    let held = LEASES.has(ctx, &key);
    ctx.set_return_data(abi::encode(&held));
    if held {
        LEASES.remove(ctx, &key);
    }
    match held {
        true => cleared(ctx, root_key, thread),
        false => Ok(()),
    }
}

pub(crate) fn vacate_who_may_not_post(ctx: &ExecCtx, root_key: &str) -> Result<(), Error> {
    vacate(ctx, root_key, |holder| {
        crate::opened::admits(ctx, root_key, holder).is_err()
    })
}

pub(crate) fn vacate(
    ctx: &ExecCtx,
    root_key: &str,
    ends: impl Fn(&Principal) -> bool,
) -> Result<(), Error> {
    let room = crate::state::seq_key(root_key);
    let mut places = BTreeSet::new();
    for (key, lease) in LEASES.scan(ctx, LEASES.prefix_of(&room))? {
        if ends(&lease.holder) {
            LEASES.remove(ctx, &key);
            places.insert(key.1);
        }
    }
    for thread in places {
        cleared(ctx, root_key, thread)?;
    }
    Ok(())
}

pub(crate) fn busy(
    ctx: &QueryCtx,
    root_key: &str,
    thread: Option<u64>,
    me: &Principal,
) -> Result<Option<Holder>, Error> {
    let everyone = everyone(ctx, root_key, thread)?.into_iter();
    Ok(everyone
        .map(|(_, holder)| holder)
        .find(|holder| holder.principal != *me))
}

pub(crate) fn holders(
    ctx: &QueryCtx,
    root_key: &str,
    thread: Option<u64>,
    page: &PageRequest,
) -> Result<PageResponse<Holder>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&(root_key, thread)))?;
    Ok(listing.reply(everyone(ctx, root_key, thread)?))
}

fn everyone(
    ctx: &QueryCtx,
    root_key: &str,
    thread: Option<u64>,
) -> Result<Vec<(Vec<u8>, Holder)>, Error> {
    let lease = LEASES.get(ctx, &place(root_key, thread))?;
    let held = lease.into_iter().map(|lease| {
        let holder = Holder {
            principal: lease.holder,
            kind: Holding::Lease,
            height: lease.height,
        };
        (Vec::new(), holder)
    });
    Ok(held.collect())
}

pub(crate) fn cleared(ctx: &ExecCtx, root_key: &str, thread: Option<u64>) -> Result<(), Error> {
    let mut current = root_key.to_owned();
    crate::names::Names::current(ctx).key(&mut current)?;
    let event = PlaceEvent::Cleared {
        root_key: current,
        thread,
    };
    let event = abi::encode(&event);
    crate::watchers::tell(ctx, &PLACE_WATCHERS, &event)?;
    let said = crate::watchers::Said {
        root_key: root_key.to_owned(),
        thread,
        kind: crate::CLEARED_KIND,
        by: None,
        text: "no one holds this place or drafts in it now".to_owned(),
        event,
    };
    crate::watchers::announce(ctx, said)
}
