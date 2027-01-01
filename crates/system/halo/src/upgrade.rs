//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use crate::tables::{GIVEN, GIVEN_BY_NAME, MAY, OPEN_SLOTS, OWNER_GRANTS};
use ::program::{Error, ExecCtx, QueryCtx};
use abi::BlobId;
use moves::Move;
use programs_role::{Change, PageRequest, Which, ask};

use crate::counts;
use crate::gave::{self, all_noted as all_given};
use crate::may::{self, ALL_SAID, all_said};
use crate::older::{self, CHAIN_PLACES, FOR_OWNERS, LENT, OWNERS_SLOTS, SET_ASIDE};
use crate::open_slots::{ALL_NOTED, all_noted, note_a_page};
use crate::placements::{
    ASKING, CODES, PLACED, askings_noted, codes_dropped, owned_nodes_given_accounts,
    unslotted_taken_away,
};
use crate::{MAX_PAGE, Op};

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;
/// A page asks identity about each agent under one owner, or reads one program's code.
const ONE_BY_ONE: u64 = 1;
const WHAT_EACH_WAS_GIVEN: &str = "what each program was given on a computer";
/// Neither is the name of an earlier walk: the halo that ended that one went on making what it walks.
pub(crate) const LISTS_WRITTEN_OUT: &str = "slots that name nobody of their computer's owner";
pub(crate) const ROWS_LET_GO: &str = "whom owners lent to and where the network placed";

pub(crate) const MOVES: &[Move] = &[
    Move::new("placements before slots", |ctx, after| {
        unslotted_taken_away(ctx, moves::row(after), PAGE)
    })
    .out_of(&[PLACED.prefix()]),
    Move::new("codes the vote approved", |ctx, after| {
        codes_dropped(ctx, after, PAGE)
    })
    .out_of(&[CODES.prefix()]),
    Move::new(
        "accounts of nodes owned before a claim gave one",
        |ctx, after| owned_nodes_given_accounts(ctx, moves::row(after), PAGE),
    ),
    Move::new("slots open to everyone", |ctx, after| {
        note_a_page(ctx, moves::row(after), PAGE)
    })
    .refilling(&[OPEN_SLOTS.table()])
    .whole_at(ALL_NOTED.table(), all_noted),
    Move::new("nodes that ask for an owner", |ctx, after| {
        askings_noted(ctx, moves::row(after), PAGE)
    })
    .into(&[ASKING.table()]),
    Move::new(
        "what each computer's owner lets a program do",
        |ctx, after| may::note_a_page(ctx, moves::row(after), PAGE),
    )
    .into(&[MAY.table()])
    .whole_at(ALL_SAID.table(), all_said),
    Move::new(LISTS_WRITTEN_OUT, |ctx, after| {
        older::lists_written_out(ctx, moves::row(after), ONE_BY_ONE)
    })
    .out_of(&[OWNERS_SLOTS.prefix()]),
    Move::new("what each computer takes by its slots", |ctx, after| {
        may::kept_with_slots(ctx, moves::row(after), PAGE)
    })
    .into(&[OWNER_GRANTS.table()]),
    Move::new(ROWS_LET_GO, |ctx, after| {
        Ok(older::rows_let_go(ctx, after, PAGE))
    })
    .out_of(&[
        FOR_OWNERS.prefix(),
        SET_ASIDE.prefix(),
        LENT.prefix(),
        CHAIN_PLACES.prefix(),
    ]),
    Move::new(
        "programs told what the others did on a computer",
        |ctx, after| counts::named_where_read(ctx, moves::row(after), ONE_BY_ONE),
    ),
    Move::new(
        "permissions still named in a program's code",
        |ctx, after| crate::surplus::of_earlier_code(ctx, moves::row(after), ONE_BY_ONE),
    ),
    Move::new(
        "powers that opened with others before they had names",
        |ctx, after| crate::surplus::asks_by_name(ctx, moves::row(after), PAGE),
    ),
    Move::new(WHAT_EACH_WAS_GIVEN, |ctx, after| {
        gave::note_a_page(ctx, moves::row(after), PAGE)
    })
    .into(&[GIVEN.table()])
    .whole_at(GIVEN_BY_NAME.table(), all_given),
];

/// In the block this code lands in. The rows of `given` stay whole where the code right before kept them:
/// a computer goes on reading them. Where other code ran since, they are noted again before any computer does.
pub(crate) fn landed(ctx: &ExecCtx, before: BlobId) -> Result<(), Error> {
    moves::upgraded(ctx, MOVES, before)?;
    if let Some(kept_by) = gave::kept_by(ctx)? {
        let goes_on = match kept_by == before {
            true => code_that_lands(ctx, before)?,
            false => None,
        };
        match goes_on {
            Some(code) => GIVEN_BY_NAME.put(ctx, &code),
            None => moves::begin_again(ctx, MOVES, WHAT_EACH_WAS_GIVEN),
        }
    }
    moves::land(ctx, &[], &Op::CarryOn, carry_on)
}

/// The code that lands now over `before`. One that waited to be prepared lands while the programs role still
/// names the code before it and has it wait. None where that role doesn't say so.
pub(crate) fn code_that_lands(ctx: &QueryCtx, before: BlobId) -> Result<Option<BlobId>, Error> {
    let own = &ctx.env().program;
    let named = ctx.code_of(own)?;
    if named != Some(before) {
        return Ok(named);
    }
    let waiting = ask::Changes {
        of: Which::Waiting,
        page: PageRequest::first(u64::from(MAX_PAGE)),
    };
    let Ok((_, waiting)) = ctx.ask_role(waiting) else {
        return Ok(None);
    };
    let due = (waiting.items.iter())
        .filter_map(|course| course.read())
        .filter(|course| course.height <= ctx.env().height);
    let brought = due.filter_map(|course| match course.change {
        Change::Set(entry) | Change::Publish { entry, .. } => Some(entry),
        _ => None,
    });
    let mut own_code = brought.filter(|entry| entry.program == *own);
    Ok(own_code.next().map(|entry| entry.code))
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
