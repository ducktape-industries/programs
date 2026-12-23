//! Ends the custody harness's own bundles still keep of reads it was answered: until the kernel ended
//! it itself, every read a turn asked stayed in blobs for good.
use ::program::{Ctx, Error};
use blob::contract::{Op as Blobs, Released};
use scheduler_contract::Schedule as _;

pub(crate) async fn end(ctx: &Ctx, from: u64, to: u64) -> Result<(), Error> {
    let own = ctx.env().program.clone();
    if !identity_contract::by_itself(ctx)? {
        crate::network_context::by_the_vote_or_the_names_holder(
            ctx,
            "ends the custody of its answered reads",
        )?;
    }
    let blobs = ctx.env().role(abi::role::BLOBS)?.clone();
    let release = Blobs::Release {
        from,
        to,
        kind: abi::role::reads::KIND.to_owned(),
    };
    let released: Released = ctx.call(blobs, &release).await?;
    let Some(from) = released.next else {
        return Ok(());
    };
    let height = ctx.env().height + 1;
    ctx.schedule(height, &own, &crate::Op::EndReadCustody { from, to })
        .await?;
    Ok(())
}
