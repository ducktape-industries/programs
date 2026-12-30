//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::state::{
    BY_EXTENSION, COMMITS, DATED_TO, EXTENSION_OF, EXTENSION_WALK, ExtensionWalk, FOLDERS, NAMED,
    NAMED_BY_PATH, NAMED_BY_PATH_WHOLE, NAMES_WALK, NamesWalk, STANDS, STANDS_WHOLE, WITHIN_A_WORD,
};

const LOST: &[&str] = &["lost/"];

pub(crate) const MOVES: &[Move] = &[
    Move::new("files by extension", |ctx, _| {
        Ok(moves::more(crate::extensions::index_page(
            ctx,
            crate::tour::ROWS_A_RUN,
        )?))
    })
    .whole_at(EXTENSION_WALK.table(), |ctx| {
        EXTENSION_WALK.put(ctx, &ExtensionWalk::Done)
    })
    .into(&[BY_EXTENSION.table(), EXTENSION_OF.table()])
    .clearing(&[BY_EXTENSION.table(), EXTENSION_OF.table(), DATED_TO.table()]),
    Move::new("the head on its lines", |ctx, after| {
        let next = crate::hold::hold_next(ctx, moves::cursor(after)?)?;
        Ok(next.map(|folder| abi::encode(&folder)))
    }),
    Move::new("names by word", |ctx, _| {
        Ok(moves::more(crate::names::index_page(ctx)?))
    })
    .whole_at(NAMES_WALK.table(), |ctx| {
        NAMES_WALK.put(ctx, &NamesWalk::Done)
    })
    .refilling(&[NAMED.table(), WITHIN_A_WORD.table()]),
    Move::new("names by path", crate::names::by_path_page)
        .whole_at(NAMED_BY_PATH_WHOLE.table(), |ctx| {
            NAMED_BY_PATH_WHOLE.put(ctx, &true)
        })
        .refilling(&[NAMED_BY_PATH.table()]),
    Move::new("files that lost a chunk let go", |ctx, after| {
        Ok(moves::clear(ctx, LOST, after, 200))
    })
    .out_of(LOST),
    Move::new("commits to read", crate::commits::walk).refilling(&[COMMITS.table()]),
    Move::new("what stands at each path", crate::now::walk)
        .whole_at(STANDS_WHOLE.table(), |ctx| STANDS_WHOLE.put(ctx, &true))
        .refilling(&[STANDS.table(), FOLDERS.table()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
