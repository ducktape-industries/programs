//! Whose words a message carries. A message is read as its author's own, so an op that writes one is
//! refused where somebody else had it sent as them, even by leave they gave (identity's `Entrust`).
use ::program::{Error, QueryCtx};

use crate::Op;

#[allow(deprecated)]
pub(crate) fn said(ctx: &QueryCtx, op: &Op) -> Result<(), Error> {
    let writes_words = matches!(
        op,
        Op::Post { .. }
            | Op::PostText { .. }
            | Op::Notify { .. }
            | Op::Edit { .. }
            | Op::EditOver { .. }
    );
    match writes_words {
        true => identity_contract::in_person(ctx),
        false => Ok(()),
    }
}
