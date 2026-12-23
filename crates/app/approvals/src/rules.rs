//! Each op and query of approvals: who may ask, record a run, decline, settle or withdraw a request,
//! what each answer tells the asker through the notifications role, and what a request's link shows and
//! offers.
use ::program::preview::PreviewBody;
use ::program::{
    Error, ExecCtx, Origin, QueryCtx, corrupt, invalid, not_found, unauthorized, wrong_state,
};
use ::store::standings::{On, Stage, Standing};
use identity_contract::CallsAccount as _;
use notifications_contract::{
    Actor, Change, Object, Reason, Relation, Report, Strength, Words, WordsAsk, for_the_seat,
};

use crate::state::{ANSWERED, APPROVALS, ASKED, CHOICES, MOVED, NEXT, WAITING};
use crate::{
    APPROVE, AccountNumber, Answer, Answered, AnsweredRequest, Approval, DECLINE, LinkAction,
    LinkOp, LinkStatus, OBJECT, Op, PageRequest, PageResponse, Preview, ProgramId, ProgramOp,
    State, Target, Tone, as_one,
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
        Target::Choice { program, .. } => *program == ctx.env().program,
        Target::Ops(ops) => ops.iter().any(|op| op.program == ctx.env().program),
    };
    if names_approvals_itself {
        return Err(invalid(
            "a request suggests an op of another program: approvals takes only its signers' answers",
        ));
    }
    if matches!(&target, Target::Ops(ops) if ops.is_empty()) {
        return Err(invalid("a request of several ops names at least one"));
    }
    signers.sort_unstable();
    signers.dedup();
    if signers.is_empty() {
        return Err(invalid("a request names at least one signer"));
    }
    let choice = choice_key(ctx, &target)?;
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
    if let Some(held) = choice {
        CHOICES.put(ctx, &held, &n);
    }
    keep(ctx, &approval, asker)?;
    ctx.set_return_data(abi::encode(&n));
    Ok(())
}

pub(crate) fn approve(n: u64) -> Result<(), Error> {
    Err(invalid(format!(
        "approvals sends no op: run request {n}'s op yourself, then record it with ran"
    )))
}

pub(crate) fn ran(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let (mut approval, signer) = open_to_answer(ctx, n)?;
    answer(ctx, &mut approval, signer, Answered::Ran)
}

pub(crate) fn decline(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    let (mut approval, signer) = open_to_answer(ctx, n)?;
    answer(ctx, &mut approval, signer, Answered::Declined)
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
    keep(ctx, &approval, sender)
}

pub(crate) fn settle(
    ctx: &ExecCtx,
    key: String,
    by: AccountNumber,
    approved: bool,
) -> Result<(), Error> {
    let Some(mut approval) = open_choice(ctx, key)? else {
        return Ok(());
    };
    let n = approval.n;
    if !may_answer(&approval, by) {
        return Err(unauthorized(format!(
            "account {by} is no signer of request {n} still to answer it"
        )));
    }
    let answered = match approved {
        true => Answered::Approved,
        false => Answered::Declined,
    };
    answer(ctx, &mut approval, by, answered)
}

pub(crate) fn withdraw_choice(ctx: &ExecCtx, key: String) -> Result<(), Error> {
    let Some(mut approval) = open_choice(ctx, key)? else {
        return Ok(());
    };
    approval.state = State::Withdrawn;
    stop_waiting(ctx, &approval);
    keep(ctx, &approval, ctx.sender_account()?)
}

pub(crate) fn index_history(ctx: &ExecCtx, page: &PageRequest) -> Result<(), Error> {
    let walked = APPROVALS.range(ctx, page)?;
    for (n, approval) in &walked.items {
        for answer in &approval.answers {
            ANSWERED.insert(ctx, &newest_answer_first(answer.by, answer.height, *n));
        }
    }
    ctx.set_return_data(abi::encode(&walked.next));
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

pub(crate) fn history(
    ctx: &QueryCtx,
    signer: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<AnsweredRequest>, Error> {
    ANSWERED
        .range_of(ctx, &signer, page)?
        .try_map(|listed| answered_request(ctx, listed))
}

pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let Some(approval) = linked(ctx, path)? else {
        return Ok(None);
    };
    Ok(Some(titled(&approval)))
}

fn titled(approval: &Approval) -> String {
    format!("Approval {}: {}", approval.n, approval.why)
}

pub(crate) fn preview(ctx: &QueryCtx, path: &[String]) -> Result<Option<Preview>, Error> {
    let Some(approval) = linked(ctx, path)? else {
        return Ok(None);
    };
    let body = match &approval.target {
        Target::Ops(ops) => PreviewBody::Words(several(ops)),
        one => {
            let (program, payload) = sent_op(ctx, one)?;
            PreviewBody::Op { program, payload }
        }
    };
    Ok(Some(Preview {
        caption: format!(
            "Asked by account {} · {}",
            approval.asker,
            standing(&approval)
        ),
        title: approval.why,
        body,
    }))
}

pub(crate) fn status(ctx: &QueryCtx, path: &[String]) -> Result<Option<LinkStatus>, Error> {
    Ok(linked(ctx, path)?.as_ref().and_then(ended))
}

pub(crate) fn stands(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    let Some(approval) = linked(ctx, path)? else {
        return Ok(None);
    };
    let Some(since) = MOVED.get(ctx, &approval.n)? else {
        return Ok(None);
    };
    let stage = match ended(&approval) {
        Some(LinkStatus { word, tone }) => Stage::Over { word, tone },
        None => Stage::Waiting {
            on: match still_to_answer(ctx, &approval).as_slice() {
                [signer] => On::Account(*signer),
                signers => On::Accounts(signers.to_vec()),
            },
        },
    };
    Ok(Some(Standing { stage, since }))
}

fn ended(approval: &Approval) -> Option<LinkStatus> {
    let status = |word: &str, tone| {
        Some(LinkStatus {
            word: word.to_owned(),
            tone,
        })
    };
    let last = approval.answers.last().map(|answer| &answer.answered);
    match (&approval.state, &approval.target, last) {
        (State::Open, _, _) => None,
        (State::Withdrawn, _, _) => status("Withdrawn", Tone::Quiet),
        (State::Closed, Target::Vote { .. }, _) => status("Answered", Tone::Quiet),
        (State::Closed, _, Some(Answered::Declined)) => status("Declined", Tone::Danger),
        (State::Closed, _, _) => status("Approved", Tone::Good),
    }
}

fn still_to_answer(ctx: &QueryCtx, approval: &Approval) -> Vec<AccountNumber> {
    let signers = approval.signers.iter().copied();
    signers
        .filter(|signer| WAITING.has(ctx, &(*signer, approval.n)))
        .collect()
}

pub(crate) fn actions(
    ctx: &QueryCtx,
    path: &[String],
    reader: AccountNumber,
) -> Result<Vec<LinkAction>, Error> {
    let Some(approval) = linked(ctx, path)? else {
        return Ok(Vec::new());
    };
    if approval.state != State::Open {
        return Ok(Vec::new());
    }
    let n = approval.n;
    let here = |op: Op| LinkOp {
        program: ctx.env().program.clone(),
        op: abi::encode(&op),
    };
    let action = |label: &str, sends: Vec<LinkOp>| LinkAction {
        label: label.to_owned(),
        sends,
    };
    let as_a_signer = match may_answer(&approval, reader) {
        true => match &approval.target {
            Target::Choice {
                program,
                approve,
                decline,
                ..
            } => {
                let sent = |op: &Vec<u8>| LinkOp {
                    program: program.clone(),
                    op: op.clone(),
                };
                vec![
                    action(APPROVE, vec![sent(approve)]),
                    action(DECLINE, vec![sent(decline)]),
                ]
            }
            target => {
                let approve = match target {
                    Target::Ops(ops) => {
                        let ran = ProgramOp {
                            program: ctx.env().program.clone(),
                            payload: abi::encode(&Op::Ran { n }),
                        };
                        let (program, op) = as_one(ops.iter().cloned().chain([ran]));
                        vec![LinkOp { program, op }]
                    }
                    one => {
                        let (program, op) = sent_op(ctx, one)?;
                        vec![LinkOp { program, op }, here(Op::Ran { n })]
                    }
                };
                vec![
                    action(APPROVE, approve),
                    action(DECLINE, vec![here(Op::Decline { n })]),
                ]
            }
        },
        false => Vec::new(),
    };
    let as_the_asker = match reader == approval.asker {
        true => vec![action("Withdraw", vec![here(Op::Withdraw { n })])],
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
    if let Target::Choice { program, .. } = &approval.target {
        return Err(invalid(format!(
            "request {n} is a choice {program} settles once its approve or decline op applies"
        )));
    }
    Ok((approval, signer))
}

fn choice_key(ctx: &ExecCtx, target: &Target) -> Result<Option<(ProgramId, String)>, Error> {
    let Target::Choice { program, key, .. } = target else {
        return Ok(None);
    };
    let asked_by_it = matches!(&ctx.env().origin, Origin::Program(sender) if sender == program);
    if !asked_by_it {
        return Err(unauthorized(format!(
            "only {program} asks a choice of its own ops"
        )));
    }
    let held = (program.clone(), key.clone());
    if CHOICES.get(ctx, &held)?.is_some() {
        return Err(wrong_state(format!(
            "{program} already waits on choice {key}"
        )));
    }
    Ok(Some(held))
}

fn open_choice(ctx: &ExecCtx, key: String) -> Result<Option<Approval>, Error> {
    let Origin::Program(program) = &ctx.env().origin else {
        return Err(unauthorized(
            "only the program that asked a choice settles it",
        ));
    };
    let held = (program.clone(), key);
    let Some(n) = CHOICES.get(ctx, &held)? else {
        return Ok(None);
    };
    found(ctx, n).map(Some)
}

fn sent_op(ctx: &QueryCtx, target: &Target) -> Result<(ProgramId, Vec<u8>), Error> {
    target
        .sent(|| -> Result<ProgramId, Error> { Ok(ctx.env().role(abi::role::VALIDATORS)?.clone()) })
}

fn several(ops: &[ProgramOp]) -> String {
    let mut programs: Vec<&str> = Vec::new();
    for op in ops {
        if !programs.contains(&op.program.as_str()) {
            programs.push(&op.program);
        }
    }
    let (count, programs) = (ops.len(), programs.join(", "));
    format!("{count} ops run as one, kept all or none: {programs}")
}

fn answer(
    ctx: &ExecCtx,
    approval: &mut Approval,
    by: AccountNumber,
    answered: Answered,
) -> Result<(), Error> {
    let height = ctx.env().height;
    approval.answers.push(Answer {
        by,
        height,
        answered,
    });
    ANSWERED.insert(ctx, &newest_answer_first(by, height, approval.n));
    let every_signer_answered = approval.answers.len() == approval.signers.len();
    let closes = match approval.target {
        Target::Op { .. } => true,
        Target::Ops(_) => true,
        Target::Choice { .. } => true,
        Target::Vote { .. } => every_signer_answered,
    };
    match closes {
        true => {
            approval.state = State::Closed;
            stop_waiting(ctx, approval);
        }
        false => WAITING.remove(ctx, &(by, approval.n)),
    }
    keep(ctx, approval, by)
}

fn newest_answer_first(by: AccountNumber, height: u64, n: u64) -> (AccountNumber, u64, u64) {
    (by, u64::MAX - height, u64::MAX - n)
}

fn answered_request(
    ctx: &QueryCtx,
    listed: (AccountNumber, u64, u64),
) -> Result<AnsweredRequest, Error> {
    let (by, newest_answer_first, newest_request_first) = listed;
    let height = u64::MAX - newest_answer_first;
    let n = u64::MAX - newest_request_first;
    let unlisted = |what: &str| corrupt(ANSWERED.prefix(), &ANSWERED.key(&listed), what);
    let approval = APPROVALS
        .get(ctx, &n)?
        .ok_or_else(|| unlisted("lists a request with no row"))?;
    let answer = approval
        .answers
        .into_iter()
        .find(|answer| answer.by == by && answer.height == height)
        .ok_or_else(|| unlisted("lists an answer its request does not hold"))?;
    Ok(AnsweredRequest {
        n,
        asker: approval.asker,
        why: approval.why,
        height: answer.height,
        answered: answer.answered,
    })
}

fn stop_waiting(ctx: &ExecCtx, approval: &Approval) {
    for signer in &approval.signers {
        WAITING.remove(ctx, &(*signer, approval.n));
    }
    if let Target::Choice { program, key, .. } = &approval.target {
        CHOICES.remove(ctx, &(program.clone(), key.clone()));
    }
}

fn keep(ctx: &ExecCtx, approval: &Approval, actor: AccountNumber) -> Result<(), Error> {
    APPROVALS.put(ctx, &approval.n, approval);
    MOVED.put(ctx, &approval.n, &ctx.env().time);
    let Some(seat) = notifications_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let actor = Actor::Account(actor);
    let made = Strength::of_act_by(&actor, true);
    let told = relations(ctx, approval).into_iter();
    let report = Report {
        object: Object::new(OBJECT, approval.n.to_string())?,
        revision: revision(approval),
        actor,
        relations: told.map(|related| related.noted(Some(made))).collect(),
        transfers: Vec::new(),
    };
    let ask = WordsAsk::of(
        |change| crate::Query::Words { change },
        &crate::Reply::Words(None),
    )?;
    let op = notifications_contract::Op::ReportWorded { report, ask };
    ctx.emit(&seat, &op, ::program::Reply::None);
    Ok(())
}

fn revision(approval: &Approval) -> u64 {
    let withdrawn = usize::from(approval.state == State::Withdrawn);
    (1 + approval.answers.len() + withdrawn) as u64
}

fn relations(ctx: &QueryCtx, approval: &Approval) -> Vec<Relation> {
    let relation = |recipient, reason| Relation {
        recipient,
        reason,
        detail: Vec::new(),
    };
    let still_to_answer = still_to_answer(ctx, approval)
        .into_iter()
        .map(|signer| relation(signer, Reason::Mention));
    let closed_on_answers = approval.state == State::Closed && !approval.answers.is_empty();
    let outcome = closed_on_answers.then(|| Relation {
        recipient: approval.asker,
        reason: Reason::Result,
        detail: outcome_of(&approval.answers).into_bytes(),
    });
    std::iter::once(relation(approval.asker, Reason::Authorship))
        .chain(still_to_answer)
        .chain(outcome)
        .collect()
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    for_the_seat(ctx)?;
    let object = &change.source.object;
    let named = object.id().parse::<u64>().ok();
    let Some(n) = named.filter(|_| object.kind() == OBJECT) else {
        return Ok(None);
    };
    let Some(approval) = approval(ctx, n)? else {
        return Ok(None);
    };
    let title = match (&change.reason, approval.answers.last()) {
        (Reason::Mention, _) => format!("{} asks you to approve", ctx.called(approval.asker)?),
        (Reason::Result, Some(last)) => {
            let answered = outcome_word(&last.answered);
            format!("{} {answered} what you asked", ctx.called(last.by)?)
        }
        _ => return Ok(None),
    };
    let program = &ctx.env().program;
    let item = [n.to_string()];
    let called = titled(&approval);
    Ok(Some(Words {
        waits: change.reason == Reason::Mention,
        ..Words::of(program, &item, called, title, approval.why)
    }))
}

fn outcome_of(answers: &[Answer]) -> String {
    let each = answers
        .iter()
        .map(|answer| format!("{} by {}", outcome_word(&answer.answered), answer.by));
    each.collect::<Vec<_>>().join(", ")
}

fn outcome_word(answered: &Answered) -> String {
    match answered {
        Answered::Sent => "sent",
        Answered::Applied { .. } => "applied",
        Answered::Failed { .. } => "failed",
        Answered::Declined => "declined",
        Answered::Ran => "ran",
        Answered::Approved => "approved",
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
            Answered::Ran => format!("run by account {}", answer.by),
            Answered::Approved => format!("approved by account {}", answer.by),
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
