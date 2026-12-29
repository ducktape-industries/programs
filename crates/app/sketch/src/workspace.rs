//! What sketch tells the program filling the hierarchy role: each board as it is made, for everyone and
//! with who makes it. No op removes a board or puts it away, so there is nothing more to tell.
use hierarchy_trait::Made;
use program::{AccountNumber, ExecCtx};

use crate::Address;

pub(crate) fn made(ctx: &ExecCtx, board: u64, by: AccountNumber) {
    let path = Address::Board(board).path();
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    let made = ducklink::path(&ctx.env().program, &path).map(|address| Made {
        address,
        members: Vec::new(),
        under: None,
        by: Some(by),
    });
    hierarchy_trait::made(ctx, made.into_iter().collect());
}
