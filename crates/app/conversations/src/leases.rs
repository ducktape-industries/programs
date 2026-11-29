//! A place's hold: `Take` grants an account a conversation's foot or one thread while no one else holds
//! it; its post there, `Release`, `Break`, or losing the right to post there ends
//! it, `Busy` names who else is there and `Holders` everyone, and each end is told to watchers.
use programs_contract::renames::ReadRenames as _;
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Reply, wrong_state};

use programs_contract::renames::Renames;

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
    format!("busy: {who} holds {at}")
}

pub(crate) fn release(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    thread: Option<u64>,
) -> Result<(), Error> {
    let thread = rooted(ctx, root_key, thread)?;
    let key = place(root_key, thread);
    let held = LEASES.get(ctx, &key)?;
    if held.is_none_or(|lease| lease.holder != *sender) {
        return Ok(());
    }
    LEASES.remove(ctx, &key);
    cleared(ctx, root_key, thread)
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
    if held {
        LEASES.remove(ctx, &key);
    }
    match held {
        true => cleared(ctx, root_key, thread),
        false => Ok(()),
    }
}

pub(crate) fn vacate(ctx: &ExecCtx, root_key: &str, who: Option<&Principal>) -> Result<(), Error> {
    let room = crate::state::seq_key(root_key);
    let theirs = |principal: &Principal| who.is_none_or(|who| who == principal);
    let mut places = BTreeSet::new();
    for (key, lease) in LEASES.scan(ctx, LEASES.prefix_of(&room))? {
        if theirs(&lease.holder) {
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

pub(crate) fn watch_places(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    match deliver.is_empty() {
        true => PLACE_WATCHERS.remove(ctx, &program),
        false => PLACE_WATCHERS.put(ctx, &program, &deliver),
    }
    Ok(())
}

pub(crate) fn cleared(ctx: &ExecCtx, root_key: &str, thread: Option<u64>) -> Result<(), Error> {
    let event = PlaceEvent::Cleared {
        root_key: root_key.to_owned(),
        thread,
    };
    let encoded = abi::encode(&event);
    for (program, deliver) in PLACE_WATCHERS.all(ctx)? {
        let mut payload = deliver;
        payload.extend_from_slice(&encoded);
        ctx.emit_raw(program, payload, Reply::Wanted);
    }
    Ok(())
}

pub(crate) fn migrate(
    ctx: &ExecCtx,
    height: u64,
    first: Option<ProgramId>,
    last: Option<ProgramId>,
) -> Result<(), Error> {
    follow(ctx, &ctx.renames(height)?, first, last)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let only = Some(from.to_owned());
    follow(ctx, &Renames::of(from, to), only.clone(), only)
}

fn follow(
    ctx: &ExecCtx,
    renamed: &Renames,
    first: Option<ProgramId>,
    last: Option<ProgramId>,
) -> Result<(), Error> {
    let mut range = PLACE_WATCHERS.prefix_of(&());
    if let Some(first) = first {
        range.start = PLACE_WATCHERS.key(&first);
    }
    if let Some(last) = last {
        range.end = Some([PLACE_WATCHERS.key(&last), vec![0]].concat());
    }
    for (program, deliver) in PLACE_WATCHERS.scan(ctx, range)? {
        let Some(to) = renamed.moved(&program) else {
            continue;
        };
        PLACE_WATCHERS.remove(ctx, &program);
        if !PLACE_WATCHERS.has(ctx, to) {
            PLACE_WATCHERS.put(ctx, to, &deliver);
        }
    }
    Ok(())
}
