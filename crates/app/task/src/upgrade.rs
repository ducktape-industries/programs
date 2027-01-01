//! What an upgrade does before anyone meets the new code: it says again what
//! task keeps for others and brings the rows earlier builds kept to what this one reads, a page a run.
use ::program::{Error, ExecCtx, Outcome};
use moves::Move;

use crate::attributed::report_a_page;
use crate::discussed::withdraw_a_page;
use crate::filed::register_a_page;
use crate::heard::{OLD_LINKS, hear_a_page, leave_a_page_no_link_names, subscribe};
use crate::rules::{file_a_page, list_a_page_finished};
use crate::search::TITLED;
use crate::state::{
    COUNTS, FINISHED, FINISHED_BY_TIME, LINKING, LISTENED, MESSAGES_LINKED, NEWEST_BY_STATUS, NOWS,
    SHELVES, WORDS,
};
use crate::{Op, PageRequest};

const TASKS_A_PAGE: u64 = 100;

fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest { after, limit: None }
}

const BY_HAND: &[&str] = &[
    "b/",
    "filing",
    "heard",
    "leaving",
    "reporting",
    "withdrawing",
];

pub(crate) const ASKS: &[&str] = &[
    hierarchy_trait::NAME,
    subscriptions_trait::NAME,
    notifications_trait::NAME,
    messaging_trait::NAME,
];

const LINKS_HEARD: &str = "links heard, a place's talk by the name its program has now";
const PLACES_LEFT: &str = "places no link names any more left";

pub(crate) const MOVES: &[Move] = &[
    Move::new("listed by status", |ctx, after| {
        file_a_page(ctx, &page(after))
    })
    .refilling(&[NEWEST_BY_STATUS.table(), COUNTS.table(), FINISHED.table()]),
    Move::new("old link rows let go", |ctx, after| {
        Ok(moves::clear(ctx, OLD_LINKS, after, 200))
    })
    .out_of(OLD_LINKS),
    Move::new(LINKS_HEARD, |ctx, after| hear_a_page(ctx, &page(after))).into(&[LISTENED.table()]),
    Move::new(PLACES_LEFT, |ctx, after| {
        leave_a_page_no_link_names(ctx, &page(after))
    }),
    Move::new(
        "in the workspace, told of again as one ends",
        |ctx, after| register_a_page(ctx, &page(after)),
    ),
    Move::new("open tasks reported, newest first", |ctx, after| {
        let from = moves::cursor(after)?;
        let next = report_a_page(ctx, from, None)?;
        Ok(next.map(|next| abi::encode(&next)))
    }),
    Move::new("notices of posts withdrawn", |ctx, after| {
        withdraw_a_page(ctx, &page(after))
    }),
    Move::new(
        "messages linked by the name their program has now",
        |ctx, after| crate::said::keep_a_page(ctx, &page(after)),
    )
    .into(&[LINKING.table(), MESSAGES_LINKED.table()]),
    Move::new("finished tasks listed for everyone", |ctx, after| {
        list_a_page_finished(ctx, &PageRequest::resume(after, TASKS_A_PAGE))
    })
    .refilling(&[FINISHED_BY_TIME.table()]),
    Move::new("each task's NOW lines listed", crate::nows::keep_a_page).refilling(&[NOWS.table()]),
    Move::new("tasks found by their words", crate::search::keep_a_page).refilling(&[WORDS.table()]),
    Move::new(
        "tasks found by their titles",
        crate::search::keep_a_page_of_titles,
    )
    .whole_at(TITLED.table(), |ctx| TITLED.begun(ctx))
    .refilling(&[crate::state::TITLE_WORDS.table()]),
    Move::new("ends task kept of what it links let go", |ctx, after| {
        Ok(moves::clear(ctx, &["ks/"], after, 200))
    })
    .out_of(&["ks/"]),
    Move::new("tasks by number in each status let go", |ctx, after| {
        Ok(moves::clear(ctx, BY_HAND, after, 200))
    })
    .out_of(BY_HAND),
    Move::new("tasks shelved by whether they are done", |ctx, after| {
        crate::panels::shelve_a_page(ctx, &page(after))
    })
    .refilling(&[SHELVES.table()]),
    Move::new("how far the first shelving came let go", |ctx, after| {
        Ok(moves::clear(ctx, &["shelved"], after, 200))
    })
    .out_of(&["shelved"]),
    Move::new("old recommendations let go", |ctx, after| {
        Ok(moves::clear(ctx, &["wr/"], after, 200))
    })
    .out_of(&["wr/"]),
    Move::new(
        "people decide in approvals, tasks wait for the decision",
        |ctx, after| crate::waits::retire_questions(ctx, &PageRequest::resume(after, TASKS_A_PAGE)),
    ),
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

/// Every link is heard again where its program is named so now, in the next block, when each program
/// has followed the rename.
pub(crate) fn renamed(ctx: &ExecCtx) -> Result<(), Error> {
    for walk in [LINKS_HEARD, PLACES_LEFT] {
        moves::begin_again(ctx, MOVES, walk);
    }
    moves::book_apart(ctx, &Op::CarryOn)
}

/// A rename stands though the scheduler books no run for its walks: the next `CarryOn` or upgrade
/// walks them. What any other program refuses undoes the op that asked it.
pub(crate) fn answered(ctx: &ExecCtx, outcome: &Outcome) -> Result<(), Error> {
    let answered_by = ctx.env().sending_program()?;
    let is_of_a_booking = ctx.env().roles.get(abi::role::SCHEDULER) == Some(&answered_by);
    match outcome {
        Outcome::Rejected(refusal) if !is_of_a_booking => Err(refusal.clone()),
        Outcome::Rejected(_) | Outcome::Applied { .. } => Ok(()),
    }
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    subscribe(ctx)?;
    notifications_trait::introduce(ctx);
    messaging_trait::keeps_links(ctx);
    moves::carry_on(ctx, MOVES, &Op::CarryOn)?;
    if moves::are_done(ctx, MOVES)? {
        hierarchy_trait::told_all(ctx);
    }
    Ok(())
}
