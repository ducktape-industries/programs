//! What an upgrade does before anyone meets the new code: it makes task's registrations again and
//! brings the rows earlier builds kept to what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::attributed::report_a_page;
use crate::discussed::{register_answers, withdraw_a_page};
use crate::filed::register_a_page;
use crate::heard::{forget_old, hear_a_page, leave_a_page_no_link_names, subscribe};
use crate::rules::file_a_page;
use crate::{Op, PageRequest};

fn page(after: Option<Vec<u8>>) -> PageRequest {
    PageRequest { after, limit: None }
}

pub(crate) const ASKS: &[&str] = &[
    hierarchy_contract::ROLE,
    subscriptions_contract::ROLE,
    notifications_contract::ROLE,
];

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "listed by status",
        page: |ctx, after| file_a_page(ctx, &page(after)),
    },
    Move {
        name: "old link rows let go",
        page: |ctx, _| Ok(moves::more(forget_old(ctx, 50)?)),
    },
    Move {
        name: "links heard",
        page: |ctx, after| hear_a_page(ctx, &page(after)),
    },
    Move {
        name: "places no link names left",
        page: |ctx, after| leave_a_page_no_link_names(ctx, &page(after)),
    },
    Move {
        name: "in the workspace",
        page: |ctx, after| register_a_page(ctx, &page(after)),
    },
    Move {
        name: "open tasks reported",
        page: |ctx, after| {
            let from = moves::cursor(after)?;
            let next = report_a_page(ctx, from, None)?;
            Ok(next.map(|next| abi::encode(&next)))
        },
    },
    Move {
        name: "notices of posts withdrawn",
        page: |ctx, after| withdraw_a_page(ctx, &page(after)),
    },
    Move {
        name: "messages linked under names task keeps",
        page: |ctx, after| crate::said::keep_a_page(ctx, &page(after)),
    },
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    register_answers(ctx);
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    subscribe(ctx);
    crate::kept::keep(ctx);
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
