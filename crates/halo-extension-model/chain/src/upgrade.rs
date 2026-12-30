//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx, decoded};
use awaits_contract::WorkEnd;
use contract::on_chain::{GONE, Login};
use moves::Move;
use store::Map;

use crate::steered::{ANSWERED, NOTED, PAST, PAST_NOTED};
use crate::{CHECKED_FOR, Key, Op};

const PAGE: u64 = abi::role::halo::MAX_PAGE as u64;

pub(crate) const MOVES: &[Move] = &[
    Move::new(
        "calls asked before their attempts were numbered",
        |ctx, after| crate::attempts::numbered(ctx, after, PAGE),
    ),
    Move::new("accounts into the pool", |ctx, after| {
        crate::accounts_moved(ctx, after, PAGE)
    })
    .out_of(&[crate::BEFORE.prefix()]),
    Move::new("switches", |ctx, after| {
        Ok(moves::clear(ctx, &[crate::MEMBERS.prefix()], after, PAGE))
    })
    .out_of(&[crate::MEMBERS.prefix()]),
    Move::new("last picks", |ctx, after| {
        Ok(moves::clear(ctx, &[crate::USED.prefix()], after, PAGE))
    })
    .out_of(&[crate::USED.prefix()]),
    Move::new("nodes passed over", |ctx, after| {
        Ok(moves::clear(ctx, &[crate::UNHEARD.prefix()], after, PAGE))
    })
    .out_of(&[crate::UNHEARD.prefix()]),
    Move::new("sign-ins that went by ops", signed_in_by_ops_gone).out_of(BY_OPS),
    Move::new("number of the last report let go", |ctx, after| {
        Ok(moves::clear(ctx, &["reports"], after, 1))
    })
    .out_of(&["reports"]),
    Move::new("key that opened screenshots", |ctx, after| {
        Ok(moves::clear(ctx, OPENER, after, PAGE))
    })
    .out_of(OPENER),
    Move::new(
        "what each window says apart from how it became known",
        crate::readings::rows::moved_apart,
    )
    .out_of(&[crate::readings::rows::TOGETHER.prefix()])
    .part_of_landing(),
    Move::new(
        "whom a computer the network did not choose answered",
        crate::steered::note,
    )
    .whole_at(NOTED.table(), |ctx| NOTED.begun(ctx))
    .refilling(&[ANSWERED.table()]),
    Move::new(
        "whom the terms named of a computer that answered anyone",
        crate::steered::note_past,
    )
    .whole_at(PAST_NOTED.table(), |ctx| PAST_NOTED.begun(ctx))
    .refilling(&[PAST.table()]),
];

const OPENER: &[&str] = &["opener/", "opener-key"];
const SIGN_INS: &str = "sign-in/";
const LOGINS: &str = "login/";
const BY_OPS: &[&str] = &[
    SIGN_INS,
    LOGINS,
    "to-sign-in/",
    "sign-in-of/",
    "last-sign-in",
    "to-name/",
];

/// A code a page gave back and a login's sealed email stood in these rows. Whoever still waits on one
/// hears that it is over.
fn signed_in_by_ops_gone(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let taken = moves::take(ctx, BY_OPS, after, PAGE);
    for (table, row) in taken.rows {
        if table == SIGN_INS {
            let number = Map::<u64, ()>::new(SIGN_INS).key_of(&row.key)?;
            let sign_in = ("sign-in", number);
            CHECKED_FOR.over(ctx, &sign_in, WorkEnd::withdrawn(GONE))?;
        }
        if table == LOGINS {
            let account = Map::<Key, Login>::new(LOGINS).key_of(&row.key)?;
            let asked: Login = decoded(contract::PROGRAM, "a login asked for", &row.value)?;
            let login = ("login", account, asked.to);
            CHECKED_FOR.over(ctx, &login, WorkEnd::withdrawn(GONE))?;
        }
    }
    Ok(taken.next)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
