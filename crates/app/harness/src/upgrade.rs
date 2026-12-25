//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::schema::Table;
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::moved_pictures::{CALL_FILE_PICTURES, FILE_PICTURES, HELD_FILE_PICTURES};
use crate::resumed_lines::{WITHDRAW_DONE, WITHDRAWN};
use crate::state::{
    ANSWERED, ARMED, CALL_POSITIONS, CALLS, CARRIED, FRAMES, HELD, LANES, LIVE, MESSAGE_WAITS,
    MESSAGE_WAITS_AT, NOT_OVER, POST_THINKING, POST_TURNS, TALLIES, WAIT_WAKES, WAITING, WAITS,
    WAKE_WAITS, WATCHED,
};
use crate::{Op, channels, usage};

pub(crate) const ASKS: &[&str] = &[notifications_contract::ROLE, ::subscriptions_contract::ROLE];

const IN_BLOBS: &[Table] = &[
    FRAMES.tables()[0],
    HELD.blob_ids_table(),
    LIVE.blob_ids_table(),
];
const IN_RUNS: &[Table] = &[FRAMES.tables()[2]];

pub(crate) const MOVES: &[Move] = &[
    Move::new("transcripts in blobs", |ctx, after| {
        crate::payloads::store_transcripts_page(ctx, after, 64)
    })
    .into(IN_BLOBS),
    Move::new("watches of compute runs", |ctx, after| {
        let after = moves::cursor(after)?;
        let next = crate::recode::recode_page(ctx, after, 64)?;
        Ok(next.map(|next| abi::encode(&next)))
    }),
    Move::new("pictures by source", |ctx, _| {
        Ok(moves::more(
            crate::moved_pictures::moved_page(ctx, 64)? == 64,
        ))
    })
    .out_of(&[
        FILE_PICTURES.prefix(),
        HELD_FILE_PICTURES.prefix(),
        CALL_FILE_PICTURES.prefix(),
    ]),
    Move::new("place keys", |ctx, _| {
        Ok(moves::more(crate::respelled::respell_page(ctx, 64)?))
    })
    .whole_at(crate::respelled::RESPELLING.table()),
    Move::new("sealed parts on lines", |ctx, after| {
        let from = moves::cursor(after)?;
        let next = crate::relined::hold_page(ctx, from.unwrap_or(0))?;
        Ok(next.map(|next| abi::encode(&next)))
    }),
    Move::new("conversations by channel", |ctx, _| {
        Ok(moves::more(crate::channels::index_page(ctx, 64)?))
    })
    .whole_at(channels::INDEX_DONE.table())
    .refilling(&[
        channels::INDEXED.table(),
        channels::INHERITING.table(),
        channels::BY_CHANNEL.table(),
    ]),
    Move::new("open conversations by place", |ctx, _| {
        Ok(moves::more(crate::channels::fill_open_page(ctx, 64)?))
    })
    .whole_at(channels::OPEN_FILL_DONE.table())
    .refilling(&[
        channels::OPEN_FILLED.table(),
        channels::OPEN_AT.table(),
        channels::OPEN_ROOMS.table(),
    ]),
    Move::new("tallies", |ctx, after| {
        crate::tallies::adopt_page(ctx, after, 100)
    })
    .refilling(&[TALLIES.table()]),
    Move::new("usage windows by provider let go", |ctx, _| {
        Ok(usage::windows_let_go(ctx, 64))
    }),
    Move::new("usage", |ctx, _| {
        Ok(moves::more(usage::index_page(ctx, 64)?))
    })
    .whole_at(usage::COMPLETE.table())
    .refilling(&[usage::CURSOR.table()]),
    Move::new("usage by hour", |ctx, _| {
        Ok(moves::more(usage::hours::fill_page(ctx, 64)?))
    })
    .whole_at(usage::hours::FILL_DONE.table())
    .refilling(&[
        usage::hours::FILLED.table(),
        usage::hours::SINCE.table(),
        usage::hours::BY_MODEL.table(),
        usage::hours::BY_THREAD.table(),
    ]),
    Move::new("usage stats", |ctx, _| {
        Ok(moves::more(usage::stats::fill_page(ctx, 64)?))
    })
    .whole_at(usage::stats::FILL_DONE.table())
    .refilling(&[
        usage::stats::FILLED.table(),
        usage::stats::SINCE.table(),
        usage::stats::STATS.table(),
    ]),
    Move::new("promises retired", |ctx, _| {
        Ok(moves::more(crate::promises::retire_page(ctx, 20)?))
    }),
    Move::new("routes retired", |ctx, _| {
        Ok(moves::more(crate::retired::retire_page(ctx, 64)? == 64))
    }),
    Move::new("notice queue retired", |ctx, _| {
        Ok(moves::more(
            crate::retired::retire_unanswered_page(ctx, 64)? == 64,
        ))
    }),
    Move::new("waits cleared", |ctx, _| {
        Ok(moves::more(crate::waits::cleared_page(ctx, 64)?))
    })
    .out_of(&[
        ARMED.prefix(),
        WAITS.prefix(),
        WAITING.prefix(),
        WAIT_WAKES.prefix(),
        WAKE_WAITS.prefix(),
        MESSAGE_WAITS.prefix(),
        MESSAGE_WAITS_AT.prefix(),
        WATCHED.prefix(),
        NOT_OVER.pairs_table().name,
        NOT_OVER.counts_table().name,
    ]),
    Move::new("resumed lines withdrawn", |ctx, _| {
        Ok(moves::more(crate::resumed_lines::withdraw_page(ctx, 64)?))
    })
    .whole_at(WITHDRAW_DONE.table())
    .clearing(&[WITHDRAWN.table()]),
    Move::new("when each agent last moved", |ctx, after| {
        crate::sessions::moved_page(ctx, after, 64)
    })
    .refilling(&[crate::threads::MOVED.table()]),
    Move::new("frames in runs", |ctx, after| {
        crate::transcript::gather_page(ctx, after, 96)
    })
    .into(IN_RUNS),
    Move::new(CALLS.walk(), |ctx, after| CALLS.bring(ctx, after)).into(&[CALLS.packs_table()]),
    Move::new(CALL_POSITIONS.walk(), |ctx, after| {
        CALL_POSITIONS.bring(ctx, after)
    })
    .into(&[CALL_POSITIONS.packs_table()]),
    Move::new(POST_TURNS.walk(), |ctx, after| POST_TURNS.bring(ctx, after))
        .into(&[POST_TURNS.packs_table()]),
    Move::new(POST_THINKING.walk(), |ctx, after| {
        POST_THINKING.bring(ctx, after)
    })
    .into(&[POST_THINKING.packs_table()]),
    Move::new(LANES.walk(), |ctx, after| LANES.bring(ctx, after)).into(&[LANES.packs_table()]),
    Move::new(ANSWERED.walk(), |ctx, after| ANSWERED.bring(ctx, after))
        .into(&[ANSWERED.packs_table()]),
    Move::new(CARRIED.walk(), |ctx, after| CARRIED.bring(ctx, after))
        .into(&[CARRIED.packs_table()]),
    Move::new(usage::RECORDS.walk(), |ctx, after| {
        usage::RECORDS.bring(ctx, after)
    })
    .into(&[usage::RECORDS.packs_table()]),
    Move::new(usage::FRAME_KEYS.walk(), |ctx, after| {
        usage::FRAME_KEYS.bring(ctx, after)
    })
    .into(&[usage::FRAME_KEYS.packs_table()]),
    Move::new(usage::tools::KEYS.walk(), |ctx, after| {
        usage::tools::KEYS.bring(ctx, after)
    })
    .into(&[usage::tools::KEYS.packs_table()]),
    Move::new(usage::egress::REQUESTS.walk(), |ctx, after| {
        usage::egress::REQUESTS.bring(ctx, after)
    })
    .into(&[usage::egress::REQUESTS.packs_table()]),
    Move::new(usage::egress::COUNTS.walk(), |ctx, after| {
        usage::egress::COUNTS.bring(ctx, after)
    })
    .into(&[usage::egress::COUNTS.packs_table()]),
    Move::new(crate::transcript::READS_HELD, |ctx, after| {
        crate::transcript::hold_reads_page(ctx, after, 96)
    }),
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
