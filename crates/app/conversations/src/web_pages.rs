//! The web pages messages link, each as the app of whoever wrote the message read it: kept beside the
//! message, its picture held on a line of it, for as long as the message links the page.
use ::program::{BlobId, Error, ExecCtx, Principal, QueryCtx, invalid};
use abi::open::Open;
use store::Map;

use crate::reader::Reader;
use crate::state::{RootKey, message, stored};
use crate::{Block, LinkedPage, MsgRow, WEB_PICTURE, WebPage, rules, web_links};

type At = (RootKey, u64, String);

pub(crate) const WEB_PAGES: Map<At, WebPage> = Map::new("web-page/");

fn line(at: &At) -> Vec<u8> {
    let mut line = b"w".to_vec();
    line.extend(abi::encode(at));
    line
}

fn held_on(at: &At, picture: &BlobId) -> Vec<u8> {
    let mut line = line(at);
    line.extend_from_slice(picture.digest());
    line
}

pub(crate) fn show(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    seq: u64,
    address: String,
    page: Option<Open<WebPage>>,
) -> Result<(), Error> {
    crate::opened::may_post(ctx, root_key, sender)?;
    let row = message(ctx, root_key, seq)?;
    rules::standing(&row)?;
    crate::ops::touch_message_for_author_policy(ctx, &row)?;
    let is_linked = web_links(&row.blocks).contains(&address.as_str());
    let at = (row.root_key, seq, address);
    let Some(page) = page else {
        return forget(ctx, &at);
    };
    let page = page.read().ok_or_else(|| {
        invalid("the page is of a newer shape than this network reads: send its title, description and picture")
    })?;
    if !is_linked {
        return Err(invalid(format!(
            "message {seq} writes no https:// link that reads as its own address to {}: EditOver puts the address itself in it, then show the page",
            at.2
        )));
    }
    keep(ctx, &at, &page)
}

fn keep(ctx: &ExecCtx, at: &At, page: &WebPage) -> Result<(), Error> {
    let shown = |page: &WebPage| page.picture.as_ref().map(|picture| picture.blob);
    let before = WEB_PAGES.get(ctx, at)?.as_ref().and_then(shown);
    let now = shown(page);
    if before != now {
        if let Some(picture) = now {
            ctx.blob_unread(WEB_PICTURE);
            ctx.blob_hold_on(picture, held_on(at, &picture))?;
        }
        if let Some(picture) = before {
            ctx.blob_release_lines(held_on(at, &picture));
        }
    }
    WEB_PAGES.put(ctx, at, page);
    Ok(())
}

fn forget(ctx: &ExecCtx, at: &At) -> Result<(), Error> {
    if WEB_PAGES.has(ctx, at) {
        WEB_PAGES.remove(ctx, at);
        ctx.blob_release_lines(line(at));
    }
    Ok(())
}

pub(crate) fn rewrite(ctx: &ExecCtx, before: Option<&[Block]>, row: &MsgRow) -> Result<(), Error> {
    let before = before.unwrap_or_default();
    let now = web_links(&row.blocks);
    for address in web_links(before) {
        if !now.contains(&address) {
            forget(ctx, &(row.root_key.clone(), row.seq, address.to_owned()))?;
        }
    }
    Ok(())
}

pub(crate) fn of(
    ctx: &QueryCtx,
    reader: &Reader,
    resource_key: &str,
    seqs: &[u64],
) -> Result<Vec<Open<LinkedPage>>, Error> {
    let mut pages = Vec::new();
    for &seq in seqs {
        let root_key = crate::state::place_of(ctx, resource_key, seq)?;
        let row = stored(ctx, &(root_key, seq))?.map(|kept| kept.row());
        let Some(row) = crate::blocked::shown_row(ctx, reader, row)? else {
            continue;
        };
        for address in web_links(&row.blocks) {
            let at = (row.root_key.clone(), seq, address.to_owned());
            if let Some(page) = WEB_PAGES.get(ctx, &at)? {
                let (_, seq, address) = at;
                pages.push(Open::from(LinkedPage { seq, address, page }));
            }
        }
    }
    Ok(pages)
}
