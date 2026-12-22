use ::program::QueryCtx;
use ducklink::ChainId;

pub fn this_chain(ctx: &QueryCtx) -> Option<ChainId> {
    let crosspond = crate::foreign::crosspond(ctx)?;
    let genesis = crate::foreign::home(ctx, &crosspond).ok()?;
    let label = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    ChainId::of(&label, &genesis)
}
