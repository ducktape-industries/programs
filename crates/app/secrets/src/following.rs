//! What became of a secret reaches its rows: the first page in the run it happens in, each next one
//! as secrets' own run a block later, however many copies and readers there are.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::Op;
use crate::copies::{Went, let_go_page};
use crate::readers::let_out_page;
use crate::state::{BEHIND, Behind, Name};

pub(crate) const PAGE: u64 = 50;

pub(crate) fn replaced(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    next_page(ctx, name, Behind::Copies { through: None })
}

pub(crate) fn removed(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    next_page(ctx, name, Behind::Removed)
}

pub(crate) fn follow(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    match BEHIND.get(ctx, name)? {
        Some(behind) => next_page(ctx, name, behind),
        None => Ok(()),
    }
}

pub(crate) fn is_removed(ctx: &QueryCtx, name: &Name) -> Result<bool, Error> {
    Ok(BEHIND.get(ctx, name)? == Some(Behind::Removed))
}

fn next_page(ctx: &ExecCtx, name: &Name, behind: Behind) -> Result<(), Error> {
    let left = match behind {
        Behind::Removed => {
            let readers_left = let_out_page(ctx, name)?;
            let copies_left = matches!(let_go_page(ctx, name, None)?, Went::Through(_));
            (readers_left | copies_left).then_some(Behind::Removed)
        }
        Behind::Copies { through } => match let_go_page(ctx, name, through)? {
            Went::Through(reader) => Some(Behind::Copies {
                through: Some(reader),
            }),
            Went::All => None,
        },
        Behind::Value { .. } | Behind::Readers { .. } => None,
    };
    match left {
        Some(left) => {
            BEHIND.put(ctx, name, &left);
            let (owner, name) = name.clone();
            scheduler_contract::again_next_block(ctx, &Op::Follow { owner, name })
        }
        None => {
            BEHIND.remove(ctx, name);
            Ok(())
        }
    }
}
