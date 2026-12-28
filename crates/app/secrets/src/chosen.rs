//! The owner's answer to each ask, as one choice in the approvals role: asked while the ask is theirs
//! to answer, settled in the frame its approve or decline op applies, withdrawn when the ask goes or
//! they pick the account that asks.
use ::program::{Error, ExecCtx, ProgramId, QueryCtx, Reply, invalid};
use identity_contract::CallsAccount as _;

use crate::readers::asker_is_picked;
use crate::state::CHOSEN;
use crate::upgrade::MOVES;
use crate::{AskRow, AskState, Op, choice_key, noticed};

pub(crate) fn waiting(state: &AskState) -> bool {
    matches!(state, AskState::WaitingOwner | AskState::WaitingValue)
}

fn seat(ctx: &QueryCtx) -> Option<ProgramId> {
    ctx.env().role(abi::role::APPROVALS).ok().cloned()
}

pub(crate) fn seated(ctx: &QueryCtx) -> Result<(), Error> {
    match seat(ctx) {
        Some(_) => Ok(()),
        None => Err(invalid(
            "no program fills the approvals role, so no owner could answer an ask here",
        )),
    }
}

fn is_the_owners(ctx: &ExecCtx, row: &AskRow) -> bool {
    waiting(&row.state) & !asker_is_picked(ctx, row)
}

pub(crate) fn unasked(ctx: &ExecCtx, id: u64, row: &AskRow) -> bool {
    is_the_owners(ctx, row) & !CHOSEN.has(ctx, &id)
}

/// Whether a choice is open for the ask just where its owner is to answer it.
pub(crate) fn is_in_step(ctx: &ExecCtx, id: u64, row: &AskRow) -> bool {
    is_the_owners(ctx, row) == CHOSEN.has(ctx, &id)
}

/// An ask from before choices keeps a notice until the upgrade's walk has come to every one.
fn withdraw_notice(ctx: &ExecCtx, id: u64, before: &AskRow) -> Result<(), Error> {
    let is_unasked = waiting(&before.state) & !CHOSEN.has(ctx, &id);
    match is_unasked && !moves::are_done(ctx, MOVES)? {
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
    if !is_the_owners(ctx, row) {
        take_back(ctx, id);
    }
    let Some(seat) = seat(ctx).filter(|_| unasked(ctx, id, row)) else {
        return Ok(());
    };
    let who = match row.by {
        Some(account) => ctx.called(account)?,
        None => "A device".to_owned(),
    };
    let target = approvals_contract::Target::Choice {
        program: ctx.env().program.clone(),
        key: choice_key(id),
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
        key: choice_key(id),
        by: was.owner,
        approved,
    };
    send(ctx, &settled);
    Ok(())
}

fn take_back(ctx: &ExecCtx, id: u64) {
    if !CHOSEN.has(ctx, &id) {
        return;
    }
    CHOSEN.remove(ctx, &id);
    let withdrawn = approvals_contract::Op::WithdrawChoice {
        key: choice_key(id),
    };
    send(ctx, &withdrawn);
}

pub(crate) fn withdraw(ctx: &ExecCtx, id: u64, row: &AskRow) -> Result<(), Error> {
    withdraw_notice(ctx, id, row)?;
    take_back(ctx, id);
    Ok(())
}
