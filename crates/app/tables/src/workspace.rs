//! What tables tells whoever keeps the hierarchy: each table as it is made, with who makes it, and as it
//! is taken off and brought back.
use hierarchy_trait::Made;
use program::{AccountNumber, ExecCtx};

fn address(ctx: &ExecCtx, table: u64) -> Option<String> {
    ducklink::path(&ctx.env().program, &[&table.to_string()])
}

pub(crate) fn made(ctx: &ExecCtx, table: u64, by: AccountNumber) {
    let made = address(ctx, table).map(|address| Made {
        address,
        members: Vec::new(),
        under: None,
        by: Some(by),
    });
    hierarchy_trait::made(ctx, made.into_iter().collect());
}

pub(crate) fn ended(ctx: &ExecCtx, table: u64) {
    hierarchy_trait::ended(ctx, address(ctx, table).into_iter().collect());
}

pub(crate) fn brought_back(ctx: &ExecCtx, table: u64) {
    if let Some(address) = address(ctx, table) {
        hierarchy_trait::brought_back(ctx, address);
    }
}
