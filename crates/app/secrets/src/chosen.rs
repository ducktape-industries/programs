//! The owner's answer to each ask, as one choice in the approvals role: asked while the ask waits
//! for them, settled in the frame its approve or decline op applies, withdrawn when the ask goes.
use ::program::{Error, ExecCtx, ProgramId, Reply, invalid};

use crate::state::CHOSEN;
use crate::{AskRow, AskState, Op, noticed};

pub(crate) fn waiting(state: &AskState) -> bool {
    matches!(state, AskState::WaitingOwner | AskState::WaitingValue)
}

fn seat(ctx: &ExecCtx) -> Option<ProgramId> {
    ctx.env().role(abi::role::APPROVALS).ok().cloned()
}

pub(crate) fn seated(ctx: &ExecCtx) -> Result<(), Error> {
    match seat(ctx) {
        Some(_) => Ok(()),
        None => Err(invalid(
            "no program fills the approvals role, so no owner could answer an ask here",
        )),
    }
}

fn unasked(ctx: &ExecCtx, id: u64, row: &AskRow) -> bool {
    waiting(&row.state) & !CHOSEN.has(ctx, &id)
}

fn withdraw_notice(ctx: &ExecCtx, id: u64, before: &AskRow) -> Result<(), Error> {
    match unasked(ctx, id, before) {
        true => noticed::clear(ctx, id, before.revision + 1),
        false => Ok(()),
    }
}

fn send(ctx: &ExecCtx, op: &approvals_contract::Op) {
    if let Some(seat) = seat(ctx) {
        ctx.emit(seat, op, Reply::None);
    }
}

pub(crate) fn ask(
    ctx: &ExecCtx,
    id: u64,
    before: Option<&AskRow>,
    row: &AskRow,
) -> Result<(), Error> {
    if let Some(before) = before {
        withdraw_notice(ctx, id, before)?;
    }
    let Some(seat) = seat(ctx).filter(|_| unasked(ctx, id, row)) else {
        return Ok(());
    };
    let who = match row.by {
        Some(account) => noticed::name_of(ctx, account)?,
        None => "A device".to_owned(),
    };
    let target = approvals_contract::Target::Choice {
        program: ctx.env().program.clone(),
        key: id.to_string(),
        approve: abi::encode(&Op::Approve { id }),
        decline: abi::encode(&Op::Decline { id }),
    };
    let asked = approvals_contract::Op::Ask {
        target,
        why: noticed::title(&who, row),
        signers: vec![row.owner],
    };
    ctx.emit(seat, &asked, Reply::None);
    CHOSEN.insert(ctx, &id);
    Ok(())
}

pub(crate) fn settle(ctx: &ExecCtx, id: u64, was: &AskRow, approved: bool) -> Result<(), Error> {
    if !CHOSEN.has(ctx, &id) {
        return withdraw_notice(ctx, id, was);
    }
    CHOSEN.remove(ctx, &id);
    let settled = approvals_contract::Op::Settle {
        key: id.to_string(),
        by: was.owner,
        approved,
    };
    send(ctx, &settled);
    Ok(())
}

pub(crate) fn withdraw(ctx: &ExecCtx, id: u64, row: &AskRow) -> Result<(), Error> {
    if !CHOSEN.has(ctx, &id) {
        return withdraw_notice(ctx, id, row);
    }
    CHOSEN.remove(ctx, &id);
    send(
        ctx,
        &approvals_contract::Op::WithdrawChoice {
            key: id.to_string(),
        },
    );
    Ok(())
}
