//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::change_lists::note_page;
use crate::held::link_page;
use crate::listing::{has_hand_overs_told, index_repos};
use crate::state::{
    CALLED, CALLED_WHOLE, CHANGES_BY_AUTHOR, CHANGES_BY_STATE, CHANGES_LISTED, COUNTED, IndexWalk,
    LINKS, MERGE_STAGED, NAMED, NAMED_BY_CHANGES, REPO_COUNT, REPO_INDEX, REPOS_BY_OWNER,
    REPOS_INDEXED, REVIEWS_ASKED, SPINES, STAGED_IN, TO_COUNT, TO_SETTLE, WAITING,
};
use crate::told::tell_reviews_page;

pub(crate) const ASKS: &[&str] = &[notifications_trait::NAME];

const OLD_COLLECTION: [&str; 3] = ["collection", "collect-again", "collect-swept"];
const NAMED_WHILE_COLLECTED: [&str; 2] = ["unreached-named/", "unreached-newest"];
const STAGES_BY_OBJECT: [&str; 2] = ["collect-staged/", "collect-staged-by/"];
const REPOSITORIES_LISTED: &str = "repositories listed";

pub(crate) const MOVES: &[Move] = &[
    Move::new("staged squashes by place", |ctx, after| {
        crate::line::keep_staged_by_place(ctx, moves::row(after), 100)
    })
    .out_of(&[MERGE_STAGED.prefix()]),
    Move::new("reviews asked, told", |ctx, after| {
        tell_reviews_page(ctx, after, None)
    }),
    Move::new(REPOSITORIES_LISTED, |ctx, _| {
        Ok(moves::more(!index_repos(ctx, 128)?))
    })
    .whole_at(REPOS_INDEXED.table(), |ctx| {
        REPOS_INDEXED.put(ctx, &IndexWalk::Done)
    })
    .refilling(&[
        REPOS_BY_OWNER.table(),
        REPO_INDEX.table(),
        REPO_COUNT.table(),
    ]),
    Move::new(
        "the collection forge ran in its blocks let go",
        |ctx, after| Ok(moves::clear(ctx, &OLD_COLLECTION, after, 200)),
    )
    .out_of(&OLD_COLLECTION),
    Move::new("changes by state and author", |ctx, _| {
        Ok(moves::more(!note_page(ctx, 100)?))
    })
    .whole_at(CHANGES_LISTED.table(), |ctx| CHANGES_LISTED.begun(ctx))
    .refilling(&[
        CHANGES_BY_STATE.table(),
        CHANGES_BY_AUTHOR.table(),
        REVIEWS_ASKED.table(),
    ]),
    Move::new("commits and tags linked", link_page).into(&[LINKS.table()]),
    Move::new("commits on their spines", crate::placing::queue_refs).into(&[SPINES.table()]),
    Move::new(
        "names noted while a collection was open let go",
        |ctx, after| Ok(moves::clear(ctx, &NAMED_WHILE_COLLECTED, after, 200)),
    )
    .out_of(&NAMED_WHILE_COLLECTED),
    Move::new("stages by object let go", |ctx, after| {
        Ok(moves::clear(ctx, &STAGES_BY_OBJECT, after, 100))
    })
    .out_of(&STAGES_BY_OBJECT),
    Move::new(
        "names of what forge lacks counted",
        names_of_what_forge_lacks,
    )
    .refilling(&[
        WAITING.table(),
        NAMED.table(),
        TO_COUNT.table(),
        TO_SETTLE.table(),
        NAMED_BY_CHANGES.table(),
        STAGED_IN.table(),
    ])
    .whole_at(COUNTED.table(), counting_begins),
    Move::new(
        "commits of other open changes left out of what a squash was made from",
        crate::made_from::corrected_page,
    ),
    Move::new(
        "repositories and changes found by their names",
        crate::finding::name_page,
    )
    .refilling(&[CALLED.table()])
    .whole_at(CALLED_WHOLE.table(), |ctx| CALLED_WHOLE.begun(ctx)),
];

// Every object forge holds as this begins stays for good, whatever names it. What it lacks may come later
// beneath a commit it holds, or beside a review: that is counted before anything is let go of.
fn names_of_what_forge_lacks(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
) -> Result<Option<Vec<u8>>, Error> {
    let (of_changes, after): (bool, Option<Vec<u8>>) = moves::cursor(after)?.unwrap_or_default();
    let next = match of_changes {
        false => crate::counts::awaited_page(ctx, after.as_deref(), 100)?,
        true => crate::roots::open_changes_page(ctx, after.as_deref(), 100)?,
    };
    let after = match (of_changes, next) {
        (_, Some(next)) => (of_changes, Some(next)),
        (false, None) => (true, None),
        (true, None) => {
            counting_begins(ctx);
            return Ok(None);
        }
    };
    Ok(Some(abi::encode(&after)))
}

fn counting_begins(ctx: &ExecCtx) {
    COUNTED.put(ctx, &ctx.env().height);
}

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    let is_told_only_from_now = has_hand_overs_told(ctx)?;
    if is_told_only_from_now {
        moves::begin_again(ctx, MOVES, REPOSITORIES_LISTED);
    }
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    let moved = moves::are_done(ctx, MOVES)?;
    moves::carry_on(ctx, MOVES, &Op::CarryOn)?;
    if moved {
        let placed = crate::placing::page(ctx)?;
        crate::counts::page(ctx, placed)?;
    }
    let more_waits = crate::placing::has_more(ctx)? || crate::counts::has_more(ctx)?;
    if more_waits {
        scheduler_contract::again_in_turn(ctx, &Op::CarryOn);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
