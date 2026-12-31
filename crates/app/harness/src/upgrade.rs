//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::schema::Table;
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::moments::{MOMENTS, STEPS};
use crate::private_work::{HANDOFF_FROM, NOTED_AGAIN, PRIVATE_FROM, PRIVATE_WORK, TOPIC_SET};
use crate::respelled::{RESPELLING, Respelling};
use crate::state::{
    ANSWERED, CALL_POSITIONS, CALLS, CARRIED, FRAMES, HELD, LANES, LIVE, POST_THINKING, POST_TURNS,
};
use crate::stood::{STANDS, STOOD};
use crate::threads::{LASTING, NOW, TURNS};
use crate::{Op, apart, channels, usage};

pub(crate) const ASKS: &[&str] = &[
    notifications_trait::NAME,
    subscriptions_trait::NAME,
    messaging_trait::NAME,
];

const IN_BLOBS: &[Table] = &[FRAMES.tables()[0], HELD.blob_ids_table(), LIVE.tables()[0]];
const IN_RUNS: &[Table] = &[FRAMES.tables()[2]];
const COPIED: &[&str] = &["inherited-tally/", "inherited-tally-at"];
const RESUMED_LINES: &[&str] = &["resume-lines-after", "resume-lines-done"];
const PLACES_PASSED: &[&str] = &["relined/next", "taken-over"];
const NOTED_AS_PRIVATE: &[Table] = &[
    PRIVATE_FROM.table(),
    PRIVATE_WORK.table(),
    TOPIC_SET.table(),
    HANDOFF_FROM.table(),
];
const NOTED_AS_KEPT: &[Table] = &[MOMENTS.packs_table(), STEPS.packs_table()];
const NOTED_AS_WORK: &[Table] = &[STOOD.table(), STOOD.packs_table(), STANDS.table()];

pub(crate) const MOVES: &[Move] = &[
    Move::new("calls shown before their input was whole", |ctx, _| {
        crate::earlier_calls::let_go(ctx)?;
        Ok(None)
    })
    .part_of_landing(),
    Move::new("waits cleared", |ctx, after| {
        crate::waits::cleared_page(ctx, moves::row(after), 64)
    })
    .out_of(crate::waits::TABLES),
    Move::new("conversations apart by what moves them", |ctx, after| {
        apart::joined_page(ctx, moves::row(after), 8)
    })
    .into(&[LASTING.table(), NOW.table(), TURNS.table()])
    .out_of(apart::PREFIXES),
    Move::new("every agent that handed a turn", |ctx, after| {
        crate::posted::handers_page(ctx, after, 64)
    })
    .into(&[crate::posted::HANDERS.table()])
    .out_of(&[crate::posted::THE_ONE_HANDER_KEPT_BEFORE.prefix()]),
    Move::new("transcripts in blobs", |ctx, after| {
        crate::payloads::store_transcripts_page(ctx, after, 64)
    })
    .into(IN_BLOBS),
    Move::new("watches of compute runs", |ctx, after| {
        let after = moves::cursor(after)?;
        let next = crate::recode::recode_page(ctx, after, 64)?;
        Ok(next.map(|next| abi::encode(&next)))
    }),
    Move::new("pictures by source", |ctx, after| {
        Ok(crate::moved_pictures::moved_page(ctx, after, 64)?.next)
    })
    .out_of(crate::moved_pictures::TABLES),
    Move::new("shown pictures by blob", |ctx, after| {
        Ok(crate::moved_pictures::parts_page(ctx, after, 64)?.next)
    })
    .out_of(crate::moved_pictures::PARTS),
    Move::new("place keys", |ctx, _| {
        Ok(moves::more(crate::respelled::respell_page(ctx, 64)?))
    })
    .whole_at(RESPELLING.table(), |ctx| {
        RESPELLING.put(ctx, &Respelling::Done)
    }),
    Move::new("sealed parts on lines", |ctx, after| {
        let from = moves::cursor(after)?;
        let next = crate::relined::hold_page(ctx, from.unwrap_or(0))?;
        Ok(next.map(|next| abi::encode(&next)))
    }),
    Move::new("conversations by channel", |ctx, _| {
        Ok(moves::more(crate::channels::index_page(ctx, 64)?))
    })
    .whole_at(channels::INDEX_DONE.table(), |ctx| {
        channels::INDEX_DONE.put(ctx, &true)
    })
    .refilling(&[channels::INDEXED.table(), channels::BY_CHANNEL.table()]),
    Move::new("open conversations by place", |ctx, _| {
        Ok(moves::more(crate::channels::fill_open_page(ctx, 64)?))
    })
    .whole_at(channels::OPEN_FILL_DONE.table(), |ctx| {
        channels::OPEN_FILL_DONE.put(ctx, &true)
    })
    .refilling(&[
        channels::OPEN_FILLED.table(),
        channels::OPEN_AT.table(),
        channels::OPEN_ROOMS.table(),
    ]),
    Move::new("tallies", |ctx, after| {
        crate::tallies::adopt_page(ctx, after, 100)
    }),
    Move::new("usage windows by provider let go", |ctx, after| {
        Ok(usage::windows_let_go(ctx, after, 64))
    }),
    Move::new("usage", |ctx, _| {
        Ok(moves::more(usage::index_page(ctx, 64)?))
    })
    .whole_at(usage::COMPLETE.table(), |ctx| {
        usage::COMPLETE.put(ctx, &true)
    })
    .refilling(&[usage::CURSOR.table()]),
    Move::new("usage by hour", |ctx, _| {
        Ok(moves::more(usage::hours::fill_page(ctx, 64)?))
    })
    .whole_at(usage::hours::FILL_DONE.table(), |ctx| {
        usage::hours::FILL_DONE.put(ctx, &true)
    })
    .refilling(&[
        usage::hours::FILLED.table(),
        usage::hours::SINCE.table(),
        usage::hours::BY_MODEL.table(),
        usage::hours::BY_THREAD.table(),
    ]),
    Move::new("usage left unsummed", |ctx, after| {
        usage::unsummed::sum_page(ctx, moves::row(after), 8)
    })
    .into(&[usage::unsummed::UNSUMMED.table()]),
    Move::new("usage stats", |ctx, _| {
        Ok(moves::more(usage::stats::fill_page(ctx, 64)?))
    })
    .whole_at(usage::stats::FILL_DONE.table(), |ctx| {
        usage::stats::FILL_DONE.put(ctx, &true)
    })
    .into(&[
        usage::stats::FILLED.table(),
        usage::stats::SINCE.table(),
        usage::stats::STATS.table(),
    ])
    .clearing(&[
        usage::stats::FILLED.table(),
        usage::stats::SINCE.table(),
        usage::stats::STATS.table(),
        usage::unsummed::UNSUMMED.table(),
    ]),
    Move::new("promises retired", |ctx, after| {
        let next = crate::promises::retire_page(ctx, moves::cursor(after)?, 20)?;
        Ok(next.map(|next| abi::encode(&next)))
    }),
    Move::new("routes retired", |ctx, after| {
        Ok(moves::clear(ctx, crate::retired::OF_ROUTES, after, 64))
    })
    .out_of(crate::retired::OF_ROUTES),
    Move::new("notice queue retired", |ctx, after| {
        let tables = crate::retired::OF_THE_NOTICE_QUEUE;
        Ok(moves::clear(ctx, tables, after, 64))
    })
    .out_of(crate::retired::OF_THE_NOTICE_QUEUE),
    Move::new(
        "where the search for resumed lines stood let go",
        |ctx, after| Ok(moves::clear(ctx, RESUMED_LINES, after, 64)),
    )
    .out_of(RESUMED_LINES),
    Move::new("when each agent last moved", |ctx, after| {
        crate::sessions::moved_page(ctx, after, 64)
    })
    .refilling(&[crate::threads::MOVED.table()]),
    Move::new(crate::moments::WALK, |ctx, after| {
        crate::moments::note_page(ctx, after, 64)
    })
    .into(NOTED_AS_KEPT),
    Move::new(crate::stood::WALK, |ctx, after| {
        crate::stood::note_page(ctx, after, 64)
    })
    .into(NOTED_AS_WORK)
    .behind_the_rest(),
    Move::new(crate::private_work::WALK_AGAIN, |ctx, after| {
        crate::private_work::note_again_page(ctx, after, 64)
    })
    .refilling(&[NOTED_AGAIN.table()]),
    Move::new(crate::private_work::WALK, |ctx, after| {
        crate::private_work::note_page(ctx, after, 64)
    })
    .into(NOTED_AS_PRIVATE)
    .clearing(&[PRIVATE_FROM.table(), PRIVATE_WORK.table()]),
    Move::new(
        "whole turns share the ordinary conversation",
        |ctx, after| crate::conversations::shared_talks_page(ctx, after, 16),
    ),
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
    })
    .behind_the_rest(),
    Move::new("accounts of sealed parts let go", |ctx, after| {
        Ok(moves::clear(ctx, &["sealed-for/"], after, 64))
    })
    .out_of(&["sealed-for/"]),
    Move::new("notes of what branches copied let go", |ctx, after| {
        Ok(moves::clear(ctx, COPIED, after, 64))
    })
    .out_of(COPIED),
    Move::new("places finished passes stopped at let go", |ctx, after| {
        Ok(moves::clear(ctx, PLACES_PASSED, after, 64))
    })
    .out_of(PLACES_PASSED),
    Move::new("tool lists kept whole let go", |ctx, after| {
        let tables = crate::retired::OF_WHOLE_TOOL_LISTS;
        Ok(moves::clear(ctx, tables, after, 64))
    })
    .out_of(crate::retired::OF_WHOLE_TOOL_LISTS),
    Move::new("settings read before light let go", |ctx, after| {
        let tables = crate::retired::OF_SETTINGS_BEFORE_LIGHT;
        Ok(moves::clear(ctx, tables, after, 64))
    })
    .out_of(crate::retired::OF_SETTINGS_BEFORE_LIGHT),
    Move::new(
        "settings read before they named tools let go",
        |ctx, after| {
            let tables = crate::retired::OF_SETTINGS_BEFORE_TOOLS;
            Ok(moves::clear(ctx, tables, after, 64))
        },
    )
    .out_of(crate::retired::OF_SETTINGS_BEFORE_TOOLS),
    Move::new("what is waited for by its program", |ctx, after| {
        crate::let_go::asked_of_page(ctx, after, 64)
    })
    .into(&[
        crate::let_go::CALL_ASKS.table(),
        crate::let_go::RUN_ASKS.table(),
    ])
    .out_of(crate::let_go::HELD),
    Move::new("programs that told of what they cover", |ctx, after| {
        crate::covers::told_before_page(ctx, after, 64)
    })
    .into(&[crate::covers::GIVERS.table()])
    .out_of(crate::covers::TOLD_BEFORE),
    Move::new("programs that gave work", |ctx, after| {
        crate::covers::givers_page(ctx, after, 64)
    })
    .into(&[crate::covers::GIVERS.table()]),
    Move::new("searches by program let go", |ctx, after| {
        let tables = crate::retired::OF_SEARCHES_BY_PROGRAM;
        Ok(moves::clear(ctx, tables, after, 64))
    })
    .out_of(crate::retired::OF_SEARCHES_BY_PROGRAM),
    Move::new("blocks answers were read from let go", |ctx, after| {
        let tables = crate::retired::OF_ANSWERS_READ_FROM;
        Ok(moves::clear(ctx, tables, after, 64))
    })
    .out_of(crate::retired::OF_ANSWERS_READ_FROM),
    Move::new("code that ran let go", |ctx, after| {
        let tables = crate::retired::OF_THE_CODE_THAT_RAN;
        Ok(moves::clear(ctx, tables, after, 64))
    })
    .out_of(crate::retired::OF_THE_CODE_THAT_RAN),
    Move::new("calls gone on without let go", |ctx, after| {
        let tables = crate::retired::OF_CALLS_GONE_ON_WITHOUT;
        Ok(moves::clear(ctx, tables, after, 64))
    })
    .out_of(crate::retired::OF_CALLS_GONE_ON_WITHOUT),
    Move::new(
        "openings made before they named who keeps the rooms let go",
        |ctx, after| {
            let tables = crate::retired::OF_OPENINGS_BEFORE_ROOMS;
            Ok(moves::clear(ctx, tables, after, 64))
        },
    )
    .out_of(crate::retired::OF_OPENINGS_BEFORE_ROOMS),
    Move::new("models chosen before work had sizes", |ctx, after| {
        crate::sizes::chosen_before_page(ctx, after, 64)
    })
    .into(&[crate::sizes::BY_HAND.table()]),
    Move::new(
        "network context told apart joins the system prompt",
        |ctx, after| crate::context_told_before::page(ctx, after, 16),
    )
    .out_of(&[crate::context_told_before::TOLD.prefix()]),
    Move::new(
        "readings of the network context told apart let go",
        |ctx, after| {
            let tables = crate::retired::OF_THE_CONTEXT_TOLD_APART;
            Ok(moves::clear(ctx, tables, after, 64))
        },
    )
    .out_of(crate::retired::OF_THE_CONTEXT_TOLD_APART),
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    crate::cut_off::landed(ctx)?;
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    crate::place_names::taken(ctx)?;
    crate::program::registrations(ctx)?;
    crate::cut_off::begins(ctx)?;
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
