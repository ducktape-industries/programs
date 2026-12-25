//! What secrets goes on with after an op's answer, and the words each ends with.
use ::program::{Error, ExecCtx};
use awaits_contract::{Ends as _, WorkEnd};
use borsh::BorshSerialize;

use crate::{AskRow, AskState};

#[derive(BorshSerialize)]
pub(crate) enum Work {
    /// A value on its way to the vault, by its number.
    Value(u64),
    Ask(u64),
}

pub(crate) fn ask_ended(ctx: &ExecCtx, id: u64, row: &AskRow) -> Result<(), Error> {
    let name = &row.name;
    let outcome = match &row.state {
        AskState::WaitingValue | AskState::WaitingOwner | AskState::Admitted => return Ok(()),
        AskState::Answered { sealed } => {
            WorkEnd::done(format!("the value of {name} was delivered")).with(sealed.clone())
        }
        AskState::Declined => {
            WorkEnd::failed(format!("account {} declined the ask for {name}", row.owner))
        }
        AskState::Failed { why } => {
            WorkEnd::failed(format!("the value of {name} cannot be delivered: {why}"))
        }
    };
    ctx.end(&Work::Ask(id), outcome)
}

pub(crate) fn ask_taken_away(ctx: &ExecCtx, id: u64, row: &AskRow) -> Result<(), Error> {
    let taken = format!("the ask for {} was taken away", row.name);
    ctx.end(&Work::Ask(id), WorkEnd::withdrawn(taken))
}
