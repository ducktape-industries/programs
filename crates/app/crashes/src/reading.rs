//! What of a computer's crashes nobody has read, and a read of them, which waits for that computer. The
//! program at the role `halo` tells it of one that keeps them no more (the `placed` trait).
use std::future::Future;

use ::program::schema::{Table, joined};
use ::program::{Ctx, Error, ExecCtx, QueryCtx, not_found};
use abi::open::Open;
use abi::role::halo::MAX_PAGE;
use halo_queue::{Asked, Delivery};
use placed_trait::Placed;
use store::Map;

use crate::{Crashes, Found, Op, Page, Unread, made_here};

/// The computers that said so, by key.
pub const UNREAD: Map<Vec<u8>, Unread> = Map::new("unread/");
const OWN: &[Table] = &[UNREAD.table()];
pub const TABLES: &[Table] =
    &joined::<{ OWN.len() + halo_queue::TABLES.len() }>(&[OWN, halo_queue::TABLES]);

fn mark(ctx: &ExecCtx, node: Vec<u8>, from: u64) -> Result<(), Error> {
    let marked = UNREAD.get(ctx, &node)?;
    let since = marked.map_or(ctx.env().time, |marked| marked.since);
    let unread = Unread {
        node: node.clone(),
        from,
        since,
    };
    UNREAD.put(ctx, &node, &unread);
    Ok(())
}

/// A computer that says so while its mark stands changes nothing, unless its folder was lost and it counts from
/// 1 again.
pub(crate) fn arrived(ctx: &ExecCtx, from: u64) -> Result<(), Error> {
    let node = made_here::door(ctx)?;
    match UNREAD.get(ctx, &node)? {
        Some(marked) if marked.from <= from => Ok(()),
        _ => mark(ctx, node, from),
    }
}

pub(crate) fn unread(ctx: &QueryCtx) -> Result<Vec<Open<Unread>>, Error> {
    let every = UNREAD.prefix_of(&()).limit(u64::from(MAX_PAGE));
    let rows = UNREAD.scan(ctx, every)?;
    Ok(rows.into_iter().map(|(_, unread)| unread.into()).collect())
}

pub(crate) async fn read(ctx: &Ctx, node: Vec<u8>, from: u64) -> Result<(), Error> {
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(not_found(
            "no computer of that key takes crash reports: halo's slots names those that do",
        ));
    }
    let asked = Asked {
        ask: abi::encode(&from),
        node,
        delivery: Delivery::Whole,
        wait: None,
    };
    halo_queue::request(ctx, asked, |_| ()).await.map(drop)
}

pub(crate) async fn answer(ctx: &Ctx, id: u64, found: Found) -> Result<(), Error> {
    let (answer, page) = match found {
        Found::Page(page) => (halo_queue::Answer::Output(abi::encode(&page)), page.read()),
        Found::Failed(why) => (halo_queue::Answer::Failed(why), None),
    };
    halo_queue::answer(ctx, id, answer).await?;
    let node = ctx.env().signer()?;
    match page.map(|page: Page| page.unread) {
        Some(Some(from)) => mark(ctx, node, from),
        Some(None) => {
            UNREAD.remove(ctx, &node);
            Ok(())
        }
        None => Ok(()),
    }
}

impl Placed for Crashes {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { lost(&ctx, node, u64::from(MAX_PAGE)).await }
    }
}

pub(crate) async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        UNREAD.remove(ctx, &node);
    }
    let (ids, left) = halo_queue::left_by(ctx, &node, limit)?;
    for id in ids {
        halo_queue::lose_left(ctx, &node, id).await?;
    }
    halo_queue::lost_on(ctx, left, &Op::Lost { node, limit }).await?;
    ctx.set_return_data(abi::encode(&left));
    Ok(())
}
