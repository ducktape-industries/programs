//! Whose words a message carries. A message is read as its author's own, so an op that writes one is
//! refused where somebody else had it sent as them, even by leave they gave (identity's `Entrust`).
use ::program::{Error, QueryCtx};

use crate::Op;

#[allow(deprecated)]
pub(crate) fn writes_words(op: &Op) -> bool {
    matches!(
        op,
        Op::Post { .. }
            | Op::PostText { .. }
            | Op::PostSealed { .. }
            | Op::Notify { .. }
            | Op::Edit { .. }
            | Op::EditOver { .. }
    )
}

pub(crate) fn said(ctx: &QueryCtx, op: &Op) -> Result<(), Error> {
    match writes_words(op) {
        true => identity_role::in_person(ctx),
        false => Ok(()),
    }
}
