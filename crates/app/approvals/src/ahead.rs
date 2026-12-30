//! A request whose signer agreed ahead to whatever its asker asks (identity's `AgreeAhead`): nobody is
//! asked. identity does it as them (`DoAgreed`), and what came of it is their answer here, so the request
//! says afterwards what was done, as whom and who asked. What still wants their own signature comes back
//! as unauthorized, and then it waits for the signers as any other. So does one whose asker has a guard
//! and asked with another key, to whomever it is passed on: a yes given ahead is to that person's word.
use ::program::{Error, ExecCtx, MessageId, Outcome, code};
use identity_contract::{WholeOp, agreed_to};

use crate::rules::{answer, ask_again, found, sent_op};
use crate::state::{AHEAD, WAITING, WITHOUT_GUARD};
use crate::{AccountNumber, Answered, Approval, ProgramOp, State, Target};

/// Lists the request as waiting for each of `signers`, but for whoever agreed ahead, whom this returns:
/// each of them for a vote, and for an op one, as whom it is done with no signer asked.
pub(crate) fn put_to(
    ctx: &ExecCtx,
    approval: &Approval,
    signers: &[AccountNumber],
) -> Result<Vec<AccountNumber>, Error> {
    let agreed = || match WITHOUT_GUARD.has(ctx, &approval.n) {
        true => Ok(Vec::new()),
        false => agreed_to(ctx, signers, approval.asker),
    };
    let (is_done_once, ahead) = match approval.target {
        Target::Choice { .. } => (false, Vec::new()),
        Target::Vote { .. } => (false, agreed()?),
        Target::Op { .. } | Target::Ops(_) => (true, agreed()?.into_iter().take(1).collect()),
    };
    if is_done_once && !ahead.is_empty() {
        for signer in &approval.signers {
            WAITING.remove(ctx, &(*signer, approval.n));
        }
        return Ok(ahead);
    }
    for signer in signers.iter().filter(|signer| !ahead.contains(signer)) {
        WAITING.insert(ctx, &(*signer, approval.n));
    }
    Ok(ahead)
}

/// Has the request done as each of `ahead`. The last thing an op of approvals sends: where nothing it
/// does waits on anyone, what came of it is back (`came_back`) before the asker's own call returns.
pub(crate) fn have_it_done(
    ctx: &ExecCtx,
    approval: &Approval,
    ahead: Vec<AccountNumber>,
) -> Result<(), Error> {
    for account in ahead {
        let done = identity_contract::Op::DoAgreed {
            account,
            by: approval.asker,
            ops: whole_ops(ctx, approval)?,
        };
        let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
        let sent = ctx.emit(identity, &done, ::program::Reply::Wanted);
        AHEAD.put(ctx, &sent.seq, &(approval.n, account));
    }
    Ok(())
}

fn whole_ops(ctx: &ExecCtx, approval: &Approval) -> Result<Vec<WholeOp>, Error> {
    let whole = |program, op| WholeOp { program, op };
    let one = match &approval.target {
        Target::Ops(ops) => {
            let ops = ops.iter().cloned();
            return Ok(ops
                .map(|ProgramOp { program, payload }| whole(program, payload))
                .collect());
        }
        one => sent_op(ctx, one, approval.height)?,
    };
    Ok(vec![whole(one.0, one.1)])
}

/// What came of a request done as somebody who agreed ahead; any other message is told nothing of.
pub(crate) fn came_back(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some((n, account)) = AHEAD.get(ctx, &id.seq)? else {
        return Ok(());
    };
    AHEAD.remove(ctx, &id.seq);
    let mut approval = found(ctx, n)?;
    let answered = match (&approval.state, outcome) {
        // its asker took the vote back, or everyone else's answers closed it meanwhile
        (State::Withdrawn | State::Closed, _) => return Ok(()),
        (_, Outcome::Applied { .. }) => Answered::Applied {
            height: ctx.env().height,
        },
        (State::Open, Outcome::Rejected(refused)) if refused.code == code::UNAUTHORIZED => {
            return ask_again(ctx, &approval, account);
        }
        (_, Outcome::Rejected(refused)) => Answered::Failed {
            why: refused.message.clone(),
        },
    };
    answer(ctx, &mut approval, account, answered)
}
