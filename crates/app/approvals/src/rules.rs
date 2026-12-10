//! Each op and query of approvals: who may ask, approve, decline or withdraw a request, what an
//! approval sends and as whom, what each answer tells the asker through attribution, and what a
//! request's link shows and offers.
use ::program::preview::PreviewBody;
use ::program::{
    Cause, Error, ExecCtx, MessageId, Origin, Outcome, QueryCtx, invalid, not_found, unauthorized,
    wrong_state,
};
use attribution::{Actor, Object, Reason, Relation, Update};

use crate::state::{APPROVALS, ASKED, NEXT, SENT, WAITING};
use crate::{
    AccountNumber, Answer, Answered, Approval, LinkAction, OBJECT, Op, PageRequest, PageResponse,
    Preview, ProgramId, State, Target,
};

pub(crate) fn ask(
    ctx: &ExecCtx,
    target: Target,
    why: String,
    mut signers: Vec<AccountNumber>,
) -> Result<(), Error> {
    let asker = ctx.sender_account()?;
    let names_approvals_itself = match &target {
        Target::Op { program, .. } => *program == ctx.env().program,
        Target::Vote { .. } => false,
    };
    if names_approvals_itself {
        return Err(invalid(
            "a request asks for an op of another program: approvals sends none of its own",
        ));
    }
    signers.sort_unstable();
    signers.dedup();
    if signers.is_empty() {
        return Err(invalid("a request names at least one signer"));
    }
    let n = NEXT.get(ctx)?.unwrap_or(1);
    NEXT.put(ctx, &(n + 1));
    let approval = Approval {
        n,
        asker,
        target,
        why,
        signers,
        height: ctx.env().height,
        state: State::Open,
        answers: Vec::new(),
    };
    for signer in &approval.signers {
        WAITING.insert(ctx, &(*signer, n));
    }
    ASKED.insert(ctx, &(asker, n));
    keep(ctx, &approval);
    ctx.set_return_data(abi::encode(&n));
    Ok(())
}

pub(crate) fn approve(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let (mut approval, signer) = open_to_answer(ctx, n)?;
    signed_by_the_signer(ctx, n)?;
    let (program, payload) = sent_op(ctx, &approval.target)?;
    answer(ctx, &mut approval, signer, Answered::Sent);
    let sent = ctx.emit_raw_as(signer, program, payload, ::program::Reply::Wanted);
    SENT.put(ctx, &sent.seq, &(n, signer));
    Ok(())
}

pub(crate) fn decline(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let (mut approval, signer) = open_to_answer(ctx, n)?;
    answer(ctx, &mut approval, signer, Answered::Declined);
    Ok(())
}

pub(crate) fn withdraw(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let mut approval = found(ctx, n)?;
    let sender = ctx.sender_account()?;
    if sender != approval.asker {
        return Err(unauthorized(format!(
            "only account {}, who asked request {n}, withdraws it",
            approval.asker
        )));
    }
    if approval.state != State::Open {
        return Err(wrong_state(format!(
            "request {n} is {:?}: only an open request is withdrawn",
            approval.state
        )));
    }
    approval.state = State::Withdrawn;
    stop_waiting(ctx, &approval);
    keep(ctx, &approval);
    Ok(())
}

pub(crate) fn replied(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
    let Some((n, by)) = SENT.get(ctx, &id.seq)? else {
        return Err(not_found(format!(
            "approvals sent no op that waits on message {}",
            id.seq
        )));
    };
    SENT.remove(ctx, &id.seq);
    let mut approval = found(ctx, n)?;
    let answered = match outcome {
        Outcome::Applied { .. } => Answered::Applied {
            height: ctx.env().height,
        },
        Outcome::Rejected(refusal) => Answered::Failed {
            why: refusal.message.clone(),
        },
    };
    for answer in approval.answers.iter_mut().filter(|answer| answer.by == by) {
        answer.answered = answered.clone();
    }
    keep(ctx, &approval);
    Ok(())
}

pub(crate) fn approval(ctx: &QueryCtx, n: u64) -> Result<Option<Approval>, Error> {
    APPROVALS.get(ctx, &n)
}

pub(crate) fn waiting(
    ctx: &QueryCtx,
    signer: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Approval>, Error> {
    let keys = WAITING.range_of(ctx, &signer, page)?;
    rows(ctx, keys)
}

pub(crate) fn asked(
    ctx: &QueryCtx,
    by: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Approval>, Error> {
    let keys = ASKED.range_of(ctx, &by, page)?;
    rows(ctx, keys)
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let Some(approval) = linked(ctx, path)? else {
        return Ok(None);
    };
    Ok(Some(format!("Approval {}: {}", approval.n, approval.why)))
}

pub(crate) fn preview(ctx: &QueryCtx, path: &[String]) -> Result<Option<Preview>, Error> {
    let Some(approval) = linked(ctx, path)? else {
        return Ok(None);
    };
    let (program, payload) = sent_op(ctx, &approval.target)?;
    Ok(Some(Preview {
        title: format!("Approval {} · {}", approval.n, standing(&approval)),
        caption: approval.why,
        body: PreviewBody::Op { program, payload },
    }))
}

pub(crate) fn actions(
    ctx: &QueryCtx,
    path: &[String],
    reader: AccountNumber,
) -> Result<Vec<LinkAction>, Error> {
    let Some(approval) = linked(ctx, path)? else {
        return Ok(Vec::new());
    };
    let n = approval.n;
    let action = |label: &str, op: Op| LinkAction {
        label: label.to_owned(),
        op: abi::encode(&op),
    };
    if approval.state != State::Open {
        return Ok(Vec::new());
    }
    let as_a_signer = match may_answer(&approval, reader) {
        true => vec![
            action("Approve", Op::Approve { n }),
            action("Decline", Op::Decline { n }),
        ],
        false => Vec::new(),
    };
    let as_the_asker = match reader == approval.asker {
        true => vec![action("Withdraw", Op::Withdraw { n })],
        false => Vec::new(),
    };
    Ok([as_a_signer, as_the_asker].concat())
}

fn found(ctx: &QueryCtx, n: u64) -> Result<Approval, Error> {
    APPROVALS
        .get(ctx, &n)?
        .ok_or_else(|| not_found(format!("no approval request {n}")))
}

fn linked(ctx: &QueryCtx, path: &[String]) -> Result<Option<Approval>, Error> {
    let [number] = path else {
        return Ok(None);
    };
    let Ok(n) = number.parse::<u64>() else {
        return Ok(None);
    };
    APPROVALS.get(ctx, &n)
}

fn may_answer(approval: &Approval, account: AccountNumber) -> bool {
    let asked = approval.signers.contains(&account);
    let answered = approval.answers.iter().any(|answer| answer.by == account);
    asked && !answered
}

fn open_to_answer(ctx: &ExecCtx, n: u64) -> Result<(Approval, AccountNumber), Error> {
    let approval = found(ctx, n)?;
    let signer = ctx.sender_account()?;
    if approval.state != State::Open {
        return Err(wrong_state(format!(
            "request {n} is {:?}: it takes no answer",
            approval.state
        )));
    }
    if !may_answer(&approval, signer) {
        return Err(unauthorized(format!(
            "account {signer} is no signer of request {n} still to answer it"
        )));
    }
    Ok((approval, signer))
}

fn signed_by_the_signer(ctx: &QueryCtx, n: u64) -> Result<(), Error> {
    let env = ctx.env();
    let signed = matches!(&env.origin, Origin::Signed(key) if !key.is_empty());
    let sent_straight_here = env.cause == Cause::Direct;
    let in_the_signers_own_frame = signed && sent_straight_here;
    if !in_the_signers_own_frame {
        return Err(unauthorized(format!(
            "request {n} is approved in a frame its signer signs and sends straight to approvals: the op goes out as that signer"
        )));
    }
    Ok(())
}

fn sent_op(ctx: &QueryCtx, target: &Target) -> Result<(ProgramId, Vec<u8>), Error> {
    match target {
        Target::Op { program, payload } => Ok((program.clone(), payload.clone())),
        Target::Vote { role, op } => {
            let valset = ctx.env().role(abi::role::VALIDATORS)?.clone();
            let vote = valset_contract::Op::Vote(valset_contract::Motion::Role {
                role: role.clone(),
                op: op.clone(),
            });
            Ok((valset, abi::encode(&vote)))
        }
    }
}

fn answer(ctx: &ExecCtx, approval: &mut Approval, by: AccountNumber, answered: Answered) {
    approval.answers.push(Answer {
        by,
        height: ctx.env().height,
        answered,
    });
    let every_signer_answered = approval.answers.len() == approval.signers.len();
    let closes = match approval.target {
        Target::Op { .. } => true,
        Target::Vote { .. } => every_signer_answered,
    };
    match closes {
        true => {
            approval.state = State::Closed;
            stop_waiting(ctx, approval);
        }
        false => WAITING.remove(ctx, &(by, approval.n)),
    }
    keep(ctx, approval);
}

fn stop_waiting(ctx: &ExecCtx, approval: &Approval) {
    for signer in &approval.signers {
        WAITING.remove(ctx, &(*signer, approval.n));
    }
}

fn keep(ctx: &ExecCtx, approval: &Approval) {
    APPROVALS.put(ctx, &approval.n, approval);
    let update = Update {
        object: Object {
            kind: OBJECT.to_owned(),
            id: approval.n.to_string(),
        },
        revision: revision(approval),
        actor: Actor::Program(ctx.env().program.clone()),
        relations: relations(ctx, approval),
        transfers: Vec::new(),
    };
    ctx.emit(
        attribution::PROGRAM,
        &attribution::Op::Attribute(update),
        ::program::Reply::None,
    );
}

fn revision(approval: &Approval) -> u64 {
    let resolved = approval
        .answers
        .iter()
        .filter(|answer| {
            matches!(
                answer.answered,
                Answered::Applied { .. } | Answered::Failed { .. }
            )
        })
        .count();
    let withdrawn = usize::from(approval.state == State::Withdrawn);
    (1 + approval.answers.len() + resolved + withdrawn) as u64
}

fn relations(ctx: &QueryCtx, approval: &Approval) -> Vec<Relation> {
    let relation = |recipient, reason| Relation {
        recipient,
        reason,
        detail: Vec::new(),
    };
    let still_to_answer = approval
        .signers
        .iter()
        .filter(|signer| WAITING.has(ctx, &(**signer, approval.n)))
        .map(|signer| relation(*signer, Reason::Mention));
    let outcome = approval.answers.last().map(|answer| {
        relation(
            approval.asker,
            Reason::Defined(outcome_word(&answer.answered)),
        )
    });
    std::iter::once(relation(approval.asker, Reason::Authorship))
        .chain(still_to_answer)
        .chain(outcome)
        .collect()
}

fn outcome_word(answered: &Answered) -> String {
    match answered {
        Answered::Sent => "sent",
        Answered::Applied { .. } => "applied",
        Answered::Failed { .. } => "failed",
        Answered::Declined => "declined",
    }
    .to_owned()
}

fn standing(approval: &Approval) -> String {
    let last = approval.answers.last();
    match (&approval.state, last) {
        (State::Withdrawn, _) => "withdrawn".to_owned(),
        (State::Open, _) => "open".to_owned(),
        (State::Closed, None) => "closed".to_owned(),
        (State::Closed, Some(answer)) => match &answer.answered {
            Answered::Sent => format!("approved by account {}, its op not yet answered", answer.by),
            Answered::Applied { .. } => format!("approved by account {}, applied", answer.by),
            Answered::Failed { why } => {
                format!("approved by account {}, refused: {why}", answer.by)
            }
            Answered::Declined => format!("declined by account {}", answer.by),
        },
    }
}

fn rows(
    ctx: &QueryCtx,
    keys: PageResponse<(AccountNumber, u64)>,
) -> Result<PageResponse<Approval>, Error> {
    let mut items = Vec::with_capacity(keys.items.len());
    for (_, n) in &keys.items {
        items.extend(APPROVALS.get(ctx, n)?);
    }
    Ok(PageResponse {
        items,
        next: keys.next,
        height: keys.height,
    })
}
