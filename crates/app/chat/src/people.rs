//! Whether people sit in a room, noted as each seat is taken and given up, so whoever asks reads one
//! row however many sit there. The seats from before are noted a page a run; until then a room's own
//! seats are read.
use ::program::{Error, ExecCtx, QueryCtx};
use messaging_trait::foreign::is_a_person;
use store::{Indexed, Set};

use crate::state::{CHANNELS, ChannelId, MEMBERS, PEERS};
use crate::{AccountNumber, Principal};

pub(crate) const SEATED: Set<(ChannelId, AccountNumber)> = Set::new("seated-person/");
pub(crate) const NOTED: Indexed = Indexed::new("seated-person-noted");

pub(crate) fn seated(ctx: &ExecCtx, id: &str, principal: &Principal) -> Result<(), Error> {
    if let Some(person) = person(ctx, principal)? {
        SEATED.insert(ctx, &(id.to_owned(), person));
    }
    Ok(())
}

pub(crate) fn unseated(ctx: &ExecCtx, id: &str, principal: &Principal) {
    if let Some(account) = principal.account() {
        SEATED.remove(ctx, &(id.to_owned(), account));
    }
}

pub(crate) fn note_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    NOTED.page(ctx, &MEMBERS, limit, |(id, principal), _| {
        seated(ctx, &id, &principal)
    })
}

/// None where there is no such room.
pub(crate) fn sit_in(ctx: &QueryCtx, id: &ChannelId) -> Result<Option<bool>, Error> {
    if !CHANNELS.has(ctx, id) {
        return Ok(None);
    }
    let one = SEATED.scan(ctx, SEATED.prefix_of(id).limit(1))?;
    let do_sit = PEERS.has(ctx, id) || !one.is_empty();
    if do_sit || NOTED.whole(ctx)? {
        return Ok(Some(do_sit));
    }
    for ((_, principal), _) in MEMBERS.scan(ctx, MEMBERS.prefix_of(id))? {
        if person(ctx, &principal)?.is_some() {
            return Ok(Some(true));
        }
    }
    Ok(Some(false))
}

fn person(ctx: &QueryCtx, principal: &Principal) -> Result<Option<AccountNumber>, Error> {
    match principal.account() {
        Some(account) if is_a_person(ctx, account)? => Ok(Some(account)),
        _ => Ok(None),
    }
}
