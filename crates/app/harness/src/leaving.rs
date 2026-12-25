//! What closed conversations let go of: a close puts its conversation in `leaving/`, and harness's
//! own run walks what each one held, one page a block across all of them (`Op::LetGoClosed`), so
//! what a close costs a block does not grow with how long its conversation was.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, Range};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use scheduler_contract::again_next_block;
use store::{Item, Map};

use crate::Op;
use crate::state::{CALL_POSITIONS, PICTURES, SEALED, SEALED_PARTS};
use crate::turns::{held_on, sealed_line};
use crate::uploads::{self, ROWS_AN_UPLOAD};

pub(crate) const LET_GO_A_BLOCK: u64 = 64;

pub(crate) const LEAVING: Map<u64, Leaving> = Map::new("leaving/");
pub(crate) const BOOKED_FOR: Item<u64> = Item::new("leaving-booked-for");

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum Held {
    #[default]
    Sealed,
    Calls,
    Pictures,
}

impl Held {
    fn next(self) -> Option<Held> {
        match self {
            Held::Sealed => Some(Held::Calls),
            Held::Calls => Some(Held::Pictures),
            Held::Pictures => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Leaving {
    held: Held,
    after: Option<Vec<u8>>,
}

pub(crate) fn leave(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    if !LEAVING.has(ctx, &thread) {
        LEAVING.put(ctx, &thread, &Leaving::default());
    }
    book_while_any_is_left(ctx)
}

pub(crate) async fn let_go_closed(ctx: &Ctx) -> Result<(), Error> {
    let mut left = LET_GO_A_BLOCK;
    let mut ending = Vec::new();
    while left > 0 {
        let Some((thread, at)) = next_leaving(ctx)? else {
            break;
        };
        let uploads = uploads::leaving(ctx, thread, left.div_ceil(ROWS_AN_UPLOAD))?;
        left = left.saturating_sub(uploads.len() as u64 * ROWS_AN_UPLOAD);
        ending.extend(uploads);
        if left == 0 {
            break;
        }
        let let_go = page(ctx, thread, &at, left)?;
        left -= let_go.len() as u64;
        let next = match left {
            0 => Some(Leaving {
                after: let_go.last().cloned(),
                ..at
            }),
            _ => at.held.next().map(|held| Leaving { held, after: None }),
        };
        match next {
            Some(next) => LEAVING.put(ctx, &thread, &next),
            None => {
                ctx.blob_release_lines(held_on(thread, b""));
                LEAVING.remove(ctx, &thread);
                left -= 1;
            }
        }
    }
    book_while_any_is_left(ctx)?;
    uploads::end(ctx, ending).await
}

fn page(ctx: &ExecCtx, thread: u64, at: &Leaving, limit: u64) -> Result<Vec<Vec<u8>>, Error> {
    let here = |every: Range| match &at.after {
        Some(after) => every.after(after).limit(limit),
        None => every.limit(limit),
    };
    let mut let_go = Vec::new();
    match at.held {
        Held::Sealed => {
            for (key, _) in SEALED.scan(ctx, here(SEALED.prefix_of(&thread)))? {
                SEALED.remove(ctx, &key);
                SEALED_PARTS.remove(ctx, &key);
                ctx.blob_release_lines(held_on(thread, &sealed_line(key.1)));
                let_go.push(SEALED.key(&key));
            }
        }
        Held::Calls => {
            let every = CALL_POSITIONS.prefix_of(&thread);
            for (key, _) in CALL_POSITIONS.scan(ctx, here(every))? {
                ctx.blob_release_lines(crate::tools::held_for(thread, &key.1));
                let_go.push(CALL_POSITIONS.key(&key));
            }
        }
        Held::Pictures => {
            for (key, pictures) in PICTURES.scan(ctx, here(PICTURES.prefix_of(&thread)))? {
                crate::pictures::let_go_of_sources(ctx, thread, &pictures);
                let_go.push(PICTURES.key(&key));
            }
        }
    }
    Ok(let_go)
}

fn next_leaving(ctx: &QueryCtx) -> Result<Option<(u64, Leaving)>, Error> {
    let first = LEAVING.prefix_of(&()).limit(1);
    Ok(LEAVING.scan(ctx, first)?.pop())
}

fn book_while_any_is_left(ctx: &ExecCtx) -> Result<(), Error> {
    if next_leaving(ctx)?.is_none() {
        BOOKED_FOR.remove(ctx);
        return Ok(());
    }
    let height = ctx.env().height;
    let still_to_come = BOOKED_FOR.get(ctx)?.is_some_and(|at| at > height);
    if still_to_come {
        return Ok(());
    }
    BOOKED_FOR.put(ctx, &height.saturating_add(1));
    again_next_block(ctx, &Op::LetGoClosed)
}
