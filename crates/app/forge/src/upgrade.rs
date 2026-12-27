//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::change_lists::note_page;
use crate::collect::link_page;
use crate::listing::{has_hand_overs_told, index_repos};
use crate::state::{
    CHANGES_BY_AUTHOR, CHANGES_BY_STATE, CHANGES_LISTED, IndexWalk, LINKS, MERGE_STAGED,
    REPO_COUNT, REPO_INDEX, REPOS_BY_OWNER, REPOS_INDEXED, REVIEWS_ASKED, SORTED, SPINES, STAYING,
    UNSETTLED,
};
use crate::told::tell_reviews_page;

pub(crate) const ASKS: &[&str] = &[notifications_contract::ROLE];

const OLD_COLLECTION: [&str; 3] = ["collection", "collect-again", "collect-swept"];
const NAMED_WHILE_COLLECTED: [&str; 2] = ["unreached-named/", "unreached-newest"];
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
    Move::new(
        "objects to sort into those that stay and those that may go",
        |ctx, _| {
            crate::unsettled::begun(ctx);
            Ok(None)
        },
    )
    .into(&[UNSETTLED.table(), STAYING.table()])
    .whole_at(SORTED.table(), crate::unsettled::begun),
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    crate::conversation::discuss(ctx);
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
        crate::placing::page(ctx)?;
    }
    let commits_wait = crate::placing::has_more(ctx)?;
    if commits_wait {
        scheduler_contract::again_in_turn(ctx, &Op::CarryOn);
    }
    Ok(())
}
