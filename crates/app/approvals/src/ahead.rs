//! A request whose signer agreed ahead to whatever its asker asks (identity's `AgreeAhead`): nobody is
//! asked. identity does it as them (`DoAgreed`), and what came of it is their answer here, so the request
//! says afterwards what was done, as whom and who asked. What still wants their own signature comes back
//! as unauthorized, and then it waits for the signers as any other. So does one whose asker has a guard
//! and asked with another key, to whomever it is passed on: a yes given ahead is to that person's word.
//!
//! A signer who agreed to nothing yet may do so from a request that waits (`to_agree`), so that whoever
//! approves the same agent every day meets it there.
use ::program::{Error, ExecCtx, MessageId, Outcome, QueryCtx, code, unexpected_reply};
use identity_contract::{Query as Asks, Reply, Sort, WholeOp, agreed_to, face_of};
use ownership_contract::{Party, accounts_of, network_owners};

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

/// The op by which `reader` agrees ahead to whatever else the request's asker asks, for a person who is
/// offered it beside Approve. The asker is an agent that acts for them or for one of the network's owners:
/// were a stranger's offered, one harmless request would stand to win it all a person can do. Nor is it
/// offered on a request like which the next would wait for the reader all the same.
pub(crate) fn to_agree(
    ctx: &QueryCtx,
    approval: &Approval,
    reader: AccountNumber,
) -> Result<Option<ProgramOp>, Error> {
    let asked_for = match &approval.target {
        Target::Choice { program, key, .. } => ahead_trait::asked_for(ctx, program, key.clone())?,
        Target::Op { .. } | Target::Vote { .. } | Target::Ops(_) => Some(approval.asker),
    };
    let Some(by) = asked_for else {
        return Ok(None);
    };
    let is_known = is_a(ctx, by, Sort::Agent)? && acts_for_one_of_us(ctx, by, reader)?;
    let may_agree = is_known && is_a(ctx, reader, Sort::Person)?;
    if !may_agree || !agreed_to(ctx, &[reader], by)?.is_empty() {
        return Ok(None);
    }
    for WholeOp { program, op } in whole_ops(ctx, approval)? {
        if ahead_trait::in_person(ctx, &program, reader, op)? {
            return Ok(None);
        }
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let agrees = abi::encode(&identity_contract::Op::AgreeAheadTo { by });
    // one from before the op doesn't say that it waits for the person
    let takes_it = ahead_trait::in_person(ctx, &identity, reader, agrees.clone())?;
    Ok(takes_it.then_some(ProgramOp {
        program: identity,
        payload: agrees,
    }))
}

fn is_a(ctx: &QueryCtx, account: AccountNumber, sort: Sort) -> Result<bool, Error> {
    let face = face_of(ctx, account)?;
    Ok(face.is_some_and(|face| Sort::of(&face.kind) == sort))
}

fn acts_for_one_of_us(
    ctx: &QueryCtx,
    agent: AccountNumber,
    reader: AccountNumber,
) -> Result<bool, Error> {
    let mut any_of = vec![reader];
    if let Some(owners) = network_owners(ctx)? {
        any_of.extend(accounts_of(ctx, &Party::Group(owners))?);
    }
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let account = agent;
    match ctx.query::<Asks, Reply>(&identity, &Asks::ActsFor { account, any_of })? {
        Reply::ActsFor(acts) => Ok(acts),
        other => Err(unexpected_reply(&identity, "ActsFor", &other)),
    }
}

fn whole_ops(ctx: &QueryCtx, approval: &Approval) -> Result<Vec<WholeOp>, Error> {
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
