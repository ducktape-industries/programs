//! Whom this computer answers, followed where that is kept, and the calls held for it looked at again at each
//! answer: the first as model begins here, for what was held while it was away, and every other as its owner or
//! the network says another.
use halo_role::{Contract, slot_asked};
use program::{Ctx, Error};

use crate::{hosted, taking};

pub(crate) const FOLLOWED: u32 = 4;

pub(crate) async fn followed(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    let slot = slot_asked(&ctx.env().program, node, None);
    followed_trait::follow::<Contract>(ctx, FOLLOWED, &slot)
        .await
        .map(drop)
}

pub(crate) async fn changed(ctx: &Ctx) -> Result<(), Error> {
    let placement = hosted::placement(ctx).await?;
    followed(ctx, &placement.node).await?;
    let held = taking::on_node(ctx, &placement.node)?;
    taking::offered(ctx, &held).await
}
