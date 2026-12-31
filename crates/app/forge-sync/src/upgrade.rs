//! What an upgrade does with the rows earlier builds kept. Those builds gave every repository to each
//! network the role was open to, so each that this network named for it keeps all of them, and whoever
//! else has it, by the door, gets what somebody picks from now on.
use ::program::{Error, ExecCtx};
use crosspond_contract::lets::named_for;
use moves::Move;

use crate::rules::{PORT, hears_its_role};
use crate::state::{NEXT_PACK, NUMBERED_BEFORE, SHARES};
use crate::{Op, Shared};

const NO_NUMBER_LEFT: u64 = u64::MAX;

pub(crate) const MOVES: &[Move] = &[
    Move::new(
        "packs numbered apart from those of earlier builds",
        |ctx, _| {
            numbered_apart(ctx)?;
            Ok(moves::more(false))
        },
    )
    .part_of_landing()
    .out_of(&["next_pack"]),
    Move::new("what each linked network may copy, by its id", |ctx, _| {
        named_keep_all(ctx)?;
        Ok(moves::more(false))
    })
    .into(&[SHARES.table()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}

/// Builds that know nothing of who may copy what would give every repository to any network they hear.
/// They number a pack from here before they make one, and refuse to once no number is left: so whoever
/// puts one of them back shares nothing by it.
pub(crate) fn shut_to_older_builds(ctx: &ExecCtx) {
    NUMBERED_BEFORE.put(ctx, &NO_NUMBER_LEFT);
}

fn numbered_apart(ctx: &ExecCtx) -> Result<(), Error> {
    let kept = NUMBERED_BEFORE.get(ctx)?;
    if let Some(next) = kept.filter(|next| *next != NO_NUMBER_LEFT) {
        NEXT_PACK.put(ctx, &next);
    }
    shut_to_older_builds(ctx);
    Ok(())
}

fn named_keep_all(ctx: &ExecCtx) -> Result<(), Error> {
    if crosspond_trait::seated(ctx).is_none() {
        return Ok(());
    }
    for network in named_for(ctx, PORT)? {
        if !SHARES.has(ctx, &network) {
            SHARES.put(ctx, &network, &Shared::All);
            hears_its_role(ctx, &network)?;
        }
    }
    Ok(())
}
