//! What this network calls each network it is linked with: a name no other goes by here, given with
//! the first link to it and never moved by a later one.
use ::program::{Error, ExecCtx, QueryCtx};
use ducklink::ChainId;

use crate::LinkId;
use crate::queries::{Links, home, to};
use crate::state::{BY_CALLED, CALLED_HERE, CALLED_WHOLE, LINKS, LinkRow};

const FEWEST_ID_BYTES: usize = 4;

pub(crate) fn call(ctx: &ExecCtx, row: &LinkRow) -> Result<(), Error> {
    match CALLED_WHOLE.whole(ctx)? {
        true => name(ctx, row),
        false => Ok(()),
    }
}

pub(crate) fn call_older(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    CALLED_WHOLE.page(ctx, &LINKS, limit, |_, row| name(ctx, &row))
}

fn name(ctx: &ExecCtx, row: &LinkRow) -> Result<(), Error> {
    let is_named = CALLED_HERE.has(ctx, &row.network);
    let begins_no_link = ducklink::network_label(&row.name).is_err();
    if is_named | begins_no_link {
        return Ok(());
    }
    let home = home(ctx)?;
    let is_our_name = ctx.env().chain_id == row.name.as_bytes();
    let ends_like_an_id = row.name.parse::<ChainId>().is_ok();
    let with_id = (FEWEST_ID_BYTES..=row.network.len()).map(Some);
    let plain = (!ends_like_an_id).then_some(None);
    for id_bytes in plain.into_iter().chain(with_id) {
        let shown = &row.network[..id_bytes.unwrap_or(0)];
        let is_ours = is_our_name & home.starts_with(shown);
        let called = match id_bytes {
            None => row.name.clone(),
            Some(_) => with_digits(&row.name, shown),
        };
        if is_ours | BY_CALLED.has(ctx, &called) {
            continue;
        }
        CALLED_HERE.put(ctx, &row.network, &called);
        BY_CALLED.put(ctx, &called, &row.network);
        break;
    }
    Ok(())
}

fn with_digits(name: &str, id: &[u8]) -> String {
    ChainId {
        label: name.to_owned(),
        salt: id.to_vec(),
    }
    .authority()
}

pub(crate) fn called(ctx: &QueryCtx, link: LinkId) -> Result<Option<String>, Error> {
    match LINKS.get(ctx, &link)? {
        Some(row) => CALLED_HERE.get(ctx, &row.network),
        None => Ok(None),
    }
}

pub(crate) fn linked_as(
    ctx: &QueryCtx,
    called: &str,
    after: Option<LinkId>,
    limit: Option<u32>,
) -> Result<Links, Error> {
    match BY_CALLED.get(ctx, &called.to_owned())? {
        Some(network) => to(ctx, network, after, limit),
        None => Ok((Vec::new(), None)),
    }
}
