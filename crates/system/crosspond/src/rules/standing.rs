//! What a link is told of the network at its other end until that end proves it took it: how it
//! reads packets, where its nodes meet and which halos relay for it, told once a change, and this
//! end's own standing, said anew once an epoch passed over a letter the other end never spoke of.
use ::program::{Error, ExecCtx, QueryCtx};

use super::{open_link, open_or_untold, peer_of, proving_root, put_link, put_taken, since, stand};
use crate::admit::named;
use crate::light;
use crate::placed::{behind, epoch_passed, told_last};
use crate::state::{
    GENESIS, MEETS, PEER_READS, RELAYED, RELAYS, REPORTED, SPOKE, STANDS, STANDS_FROM, TAKEN, WROTE,
};
use crate::{Coordinators, Header, LinkId, Relay, StandingRow, Taken};

pub(super) fn moved(ctx: &ExecCtx) {
    STANDS.put(ctx, &ctx.env().height);
}

pub(super) fn told_from(ctx: &QueryCtx, id: LinkId) -> Result<u64, Error> {
    let network = STANDS.get(ctx)?.unwrap_or(0);
    let roles = SPOKE.get(ctx)?.unwrap_or(0);
    let link = STANDS_FROM.get(ctx, &id)?.unwrap_or(0);
    Ok(network.max(roles).max(link))
}

pub(super) fn tell_anew(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    STANDS_FROM.put(ctx, &id, &ctx.env().height);
    stand(ctx, id, &open_link(ctx, id)?)
}

pub(crate) fn raise(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    let row = open_link(ctx, id)?;
    if STANDS.get(ctx)?.is_none() {
        moved(ctx);
    }
    stand(ctx, id, &row)?;
    let Some(mine) = TAKEN.get(ctx, &id)? else {
        return Ok(());
    };
    let letters = WROTE.scan(ctx, WROTE.prefix_of(&id))?;
    let letters = letters.into_iter().map(|(_, wrote)| wrote).collect();
    let Some(told) = told_last(letters, mine.at) else {
        return Ok(());
    };
    let theirs = REPORTED.get(ctx, &id)?.map(|(_, taken)| taken);
    let since = since(ctx, id, &mine)?;
    let height = ctx.env().height;
    let unheard = behind(theirs.as_ref(), since)
        && epoch_passed(GENESIS.get(ctx)?, row.epoch_length, told, height);
    if !unheard {
        return Ok(());
    }
    put_taken(ctx, id, &Taken { at: height, ..mine }, since);
    Ok(())
}

pub(crate) fn stands(
    ctx: &ExecCtx,
    id: LinkId,
    height: u64,
    header: Option<Header>,
    rows: Vec<StandingRow>,
) -> Result<(), Error> {
    let mut row = open_or_untold(ctx, id)?;
    peer_of(id, &row)?;
    let root = proving_root(ctx, id, &mut row, height, header.as_ref())?;
    put_link(ctx, id, &row)?;
    for standing in rows {
        light::standing(&root, &standing)?;
        match standing {
            StandingRow::Reads { level, .. } => reads(ctx, id, level)?,
            StandingRow::Meeting { meeting, .. } => met(ctx, id, meeting)?,
            StandingRow::Halos { halos, .. } => relayed(ctx, id, height, halos)?,
        }
    }
    Ok(())
}

pub(super) fn reads(ctx: &ExecCtx, id: LinkId, level: u8) -> Result<(), Error> {
    let kept = PEER_READS.get(ctx, &id)?.unwrap_or(0);
    if level > kept {
        PEER_READS.put(ctx, &id, &level);
    }
    Ok(())
}

pub(super) fn met(ctx: &ExecCtx, id: LinkId, meeting: Coordinators) -> Result<(), Error> {
    let kept = MEETS.get(ctx, &id)?;
    let newer = kept.is_none_or(|kept| meeting.sequence > kept.sequence);
    if newer {
        MEETS.put(ctx, &id, &meeting);
    }
    Ok(())
}

fn relayed(ctx: &ExecCtx, id: LinkId, height: u64, halos: Vec<Relay>) -> Result<(), Error> {
    let newer = RELAYED.get(ctx, &id)?.is_none_or(|kept| height > kept);
    if halos.is_empty() || !newer {
        return Ok(());
    }
    RELAYED.put(ctx, &id, &height);
    RELAYS.put(ctx, &id, &named(halos)?);
    Ok(())
}
