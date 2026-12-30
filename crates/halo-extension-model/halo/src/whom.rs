//! Whom this computer answers, followed where halo keeps it: a call that waited for the owner's yes is
//! taken as that comes.
use abi::role::halo::{FollowAsk, PlacementId};
use program::{Ctx, Error};

use crate::{hosted, taking};

pub(crate) const FOLLOWED: u32 = 4;

pub(crate) fn following(halo: &str, slot: PlacementId) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        ..halo_queue::terms_followed(halo, slot)
    }
}

pub(crate) async fn changed(ctx: &Ctx) -> Result<(), Error> {
    let placement = hosted::placement(ctx).await?;
    let held = taking::on_node(ctx, &placement.node)?;
    taking::offered(ctx, &held).await
}
