//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::state::{ANSWERED, CALL_POSITIONS, CALLS, CARRIED, LANES, POST_THINKING, POST_TURNS};
use crate::{Op, usage};

pub(crate) const ASKS: &[&str] = &[notifications_contract::ROLE, ::subscriptions_contract::ROLE];

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "transcripts in blobs",
        page: |ctx, after| crate::payloads::store_transcripts_page(ctx, after, 64),
    },
    Move {
        name: "watches of compute runs",
        page: |ctx, after| {
            let after = moves::cursor(after)?;
            let next = crate::recode::recode_page(ctx, after, 64)?;
            Ok(next.map(|next| abi::encode(&next)))
        },
    },
    Move {
        name: "pictures by source",
        page: |ctx, _| {
            Ok(moves::more(
                crate::moved_pictures::moved_page(ctx, 64)? == 64,
            ))
        },
    },
    Move {
        name: "place keys",
        page: |ctx, _| Ok(moves::more(crate::respelled::respell_page(ctx, 64)?)),
    },
    Move {
        name: "sealed parts on lines",
        page: |ctx, after| {
            let from = moves::cursor(after)?;
            let next = crate::relined::hold_page(ctx, from.unwrap_or(0))?;
            Ok(next.map(|next| abi::encode(&next)))
        },
    },
    Move {
        name: "conversations by channel",
        page: |ctx, _| Ok(moves::more(crate::channels::index_page(ctx, 64)?)),
    },
    Move {
        name: "open conversations by place",
        page: |ctx, _| Ok(moves::more(crate::channels::fill_open_page(ctx, 64)?)),
    },
    Move {
        name: "waits not over",
        page: |ctx, _| Ok(moves::more(crate::waits::fill_not_over_page(ctx, 64)?)),
    },
    Move {
        name: "tallies",
        page: |ctx, after| crate::tallies::adopt_page(ctx, after, 100),
    },
    Move {
        name: "usage windows by provider let go",
        page: |ctx, _| Ok(usage::windows_let_go(ctx, 64)),
    },
    Move {
        name: "usage",
        page: |ctx, _| Ok(moves::more(usage::index_page(ctx, 64)?)),
    },
    Move {
        name: "usage by hour",
        page: |ctx, _| Ok(moves::more(usage::hours::fill_page(ctx, 64)?)),
    },
    Move {
        name: "usage stats",
        page: |ctx, _| Ok(moves::more(usage::stats::fill_page(ctx, 64)?)),
    },
    Move {
        name: "promises retired",
        page: |ctx, _| Ok(moves::more(crate::promises::retire_page(ctx, 20)?)),
    },
    Move {
        name: "routes retired",
        page: |ctx, _| Ok(moves::more(crate::retired::retire_page(ctx, 64)? == 64)),
    },
    Move {
        name: "notice queue retired",
        page: |ctx, _| {
            Ok(moves::more(
                crate::retired::retire_unanswered_page(ctx, 64)? == 64,
            ))
        },
    },
    Move {
        name: "waits that no longer read",
        page: |ctx, after| crate::waits::retire_unreadable_page(ctx, after, 64),
    },
    Move {
        name: "resumed lines withdrawn",
        page: |ctx, _| Ok(moves::more(crate::resumed_lines::withdraw_page(ctx, 64)?)),
    },
    Move {
        name: "when each agent last moved",
        page: |ctx, after| crate::sessions::moved_page(ctx, after, 64),
    },
    Move {
        name: "frames in runs",
        page: |ctx, after| crate::transcript::gather_page(ctx, after, 96),
    },
    Move {
        name: CALLS.walk(),
        page: |ctx, after| CALLS.bring(ctx, after),
    },
    Move {
        name: CALL_POSITIONS.walk(),
        page: |ctx, after| CALL_POSITIONS.bring(ctx, after),
    },
    Move {
        name: POST_TURNS.walk(),
        page: |ctx, after| POST_TURNS.bring(ctx, after),
    },
    Move {
        name: POST_THINKING.walk(),
        page: |ctx, after| POST_THINKING.bring(ctx, after),
    },
    Move {
        name: LANES.walk(),
        page: |ctx, after| LANES.bring(ctx, after),
    },
    Move {
        name: ANSWERED.walk(),
        page: |ctx, after| ANSWERED.bring(ctx, after),
    },
    Move {
        name: CARRIED.walk(),
        page: |ctx, after| CARRIED.bring(ctx, after),
    },
    Move {
        name: usage::RECORDS.walk(),
        page: |ctx, after| usage::RECORDS.bring(ctx, after),
    },
    Move {
        name: usage::FRAME_KEYS.walk(),
        page: |ctx, after| usage::FRAME_KEYS.bring(ctx, after),
    },
    Move {
        name: usage::tools::KEYS.walk(),
        page: |ctx, after| usage::tools::KEYS.bring(ctx, after),
    },
    Move {
        name: usage::egress::REQUESTS.walk(),
        page: |ctx, after| usage::egress::REQUESTS.bring(ctx, after),
    },
    Move {
        name: usage::egress::COUNTS.walk(),
        page: |ctx, after| usage::egress::COUNTS.bring(ctx, after),
    },
    Move {
        name: crate::transcript::READS_HELD,
        page: |ctx, after| crate::transcript::hold_reads_page(ctx, after, 96),
    },
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    crate::program::registrations(ctx);
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
