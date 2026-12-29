//! What a room program asks through the `sessions` trait, answered from the rows the leading nodes
//! write.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx};
use abi::session::{Declared, Session};
use sessions_trait::Status;

use crate::{Sessions, rules};

impl sessions_trait::Sessions for Sessions {
    fn declare(ctx: &ExecCtx, room: String, declared: Option<Declared>) -> Result<(), Error> {
        rules::declare(ctx, room, declared)
    }

    fn session(ctx: &QueryCtx, program: ProgramId, room: String) -> Result<Option<Status>, Error> {
        let session = Session { program, room };
        let Some(row) = rules::session(ctx, &session)?.filter(|row| !row.ended) else {
            return Ok(None);
        };
        Ok(Some(Status {
            declared: row.declared,
            is_led: row.leader.is_some(),
            is_recovering: !row.redo.is_empty(),
            failure: rules::failure(ctx, &session)?,
        }))
    }
}
