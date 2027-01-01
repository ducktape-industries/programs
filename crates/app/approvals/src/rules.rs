//! Each op and query of approvals: who may ask, record a run, decline, settle or withdraw a request,
//! what each answer tells the asker (the last one as the end of the call it asked by, any other
//! through the notifications role), and what a request's link shows and offers.
use ::program::preview::PreviewBody;
use ::program::{
    Error, ExecCtx, Origin, QueryCtx, corrupt, invalid, not_found, unauthorized, wrong_state,
};
use ::store::ends::WaitEnd;
use ::store::glance::{Glance, GlanceMark};
use ::store::standings::{On, Stage, Standing};
use abi::open::Later;
use awaits_role::{BringTo, Ending, Ends as _, WorkEnd};
use identity_role::{
    CallsAccount as _, Reading, ReadingAccount as _, account_of, in_person, is_by_guard,
};
use notifications_trait::{Relation, Report, Strength};
use notifier_trait::{Actor, Change, Object, Reason, Words};
use scheduler_role::again_next_block;
use subscriber_trait::Announcement;
use subscriptions_trait::{Hears, Place};
use validators_role::{VoteCame as Came, VoteEnd};

use crate::ahead::{have_it_done, put_to, to_agree};
use crate::reads::{each_casts_a_vote, ops_read, somebody_signs};
use crate::state::{
    ANSWERED, APPROVALS, ASKED, CALLED, CHOICES, FROM, MOVED, NAMES, NEXT, PASSED, VOTES, WAITING,
    WITHOUT_GUARD,
};
use crate::{
    ALWAYS_APPROVE, APPROVE, AccountNumber, Answer, Called, DECLINE, LinkAction, LinkOp,
    LinkStatus, Moved, OBJECT, Op, OpenRequest, PageRequest, PageResponse, PassedOn, PastAnswer,
    Preview, ProgramId, ProgramOp, Request, Response, State, Subject, Suggestion, Tone, VoteCame,
    WITHDRAW, as_one, ended, headline,
};
use crate::{DecisionAnswer, decisions};

pub(crate) fn ask(
    ctx: &ExecCtx,
    target: crate::Target,
    why: String,
    signers: Vec<AccountNumber>,
) -> Result<u64, Error> {
    if !matches!(target, crate::Target::Choice { .. }) {
        return Err(invalid(
            "ask takes a program's own choice alone: ask this with ask_from, whose from is the duck:// link of the message, task or page it came from",
        ));
    }
    open(ctx, target.into(), why, signers, None)
}

pub(crate) fn ask_from(
    ctx: &ExecCtx,
    target: crate::Target,
    why: String,
    signers: Vec<AccountNumber>,
    from: String,
) -> Result<u64, Error> {
    if came_from_link(&from)?.tail.is_empty() {
        return Err(invalid(format!(
            "from names the message, task or page a request came from, and {from} names only a program"
        )));
    }
    ask_from_anywhere(ctx, target, why, signers, from)
}

/// What a program or an app on a person's device asks: it may come from a program's first screen, which the
/// link to the program alone opens.
pub(crate) fn ask_from_anywhere(
    ctx: &ExecCtx,
    target: crate::Target,
    why: String,
    signers: Vec<AccountNumber>,
    from: String,
) -> Result<u64, Error> {
    // had somebody else sent this, what a signer agreed to ahead of the sender would go to that one
    in_person(ctx)?;
    came_from_link(&from)?;
    ops_read(ctx, &target)?;
    let target = Subject::from(target);
    each_casts_a_vote(ctx, &target, &signers)?;
    somebody_signs(ctx, &target, &signers)?;
    open(ctx, target, why, signers, Some(from))
}

fn came_from_link(from: &str) -> Result<ducklink::Link, Error> {
    ducklink::Link::parse(from).map_err(|refused| {
        invalid(format!(
            "from is the duck:// link of the message, task or page a request came from: {refused}"
        ))
    })
}

pub(crate) fn open(
    ctx: &ExecCtx,
    target: Subject,
    why: String,
    mut signers: Vec<AccountNumber>,
    from: Option<String>,
) -> Result<u64, Error> {
    let asker = ctx.sender_account()?;
    let names_approvals_itself = match &target {
        Subject::Op { program, .. } => *program == ctx.env().program,
        Subject::Vote { .. } | Subject::Decision(_) => false,
        Subject::Choice { program, .. } => *program == ctx.env().program,
        Subject::Ops(ops) => ops.iter().any(|op| op.program == ctx.env().program),
    };
    if names_approvals_itself {
        return Err(invalid(
            "a request suggests an op of another program: approvals takes only its signers' answers",
        ));
    }
    if matches!(&target, Subject::Ops(ops) if ops.is_empty()) {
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
    if let Subject::Decision(decision) = &target {
        let origin = from
            .as_deref()
            .ok_or_else(|| invalid("give from, the exact original post"))?;
        decisions::register(ctx, n, origin, decision, &signers)?;
    }
    if let Some(from) = from {
        FROM.put(ctx, &n, &from);
    }
    let approval = Request {
        n,
        asker,
        target,
        why,
        signers,
        height: ctx.env().height,
        state: State::Open,
        answers: Vec::new(),
    };
    if !is_by_guard(ctx)? {
        WITHOUT_GUARD.insert(ctx, &n);
    }
    let ahead = put_to(ctx, &approval, &approval.signers)?;
    ASKED.insert(ctx, &(asker, n));
    if let Some(held) = choice {
        CHOICES.put(ctx, &held, &n);
    }
    wait_for_the_vote(ctx, &approval)?;
    keep(ctx, &approval, asker, Told::Itself)?;
    ctx.set_return_data(abi::encode(&n));
    ctx.ending(Ending::later(&decisions::first(ctx, n)?, address(ctx, n)))?;
    have_it_done(ctx, &approval, ahead)?;
    Ok(n)
}

fn address(ctx: &QueryCtx, n: u64) -> Option<String> {
    ducklink::path(&ctx.env().program, &[&n.to_string()])
}

/// Asks for the answer of an account that agreed ahead, once what the request asks wants their signature
/// all the same: of every signer where it was to be done once.
pub(crate) fn ask_again(
    ctx: &ExecCtx,
    approval: &Request,
    account: AccountNumber,
) -> Result<(), Error> {
    let each_answers = matches!(approval.target, Subject::Vote { .. });
    let asked = |signer: &&AccountNumber| !each_answers || **signer == account;
    for signer in approval.signers.iter().filter(asked) {
        WAITING.insert(ctx, &(*signer, approval.n));
    }
    keep(ctx, approval, approval.asker, Told::Itself)
}

fn not_done(answer: &Answer<Response>) -> bool {
    match answer.answered {
        Response::Declined | Response::Failed { .. } => true,
        Response::Sent
        | Response::Applied { .. }
        | Response::Ran
        | Response::Approved
        | Response::Decided { .. }
        | Response::Said { .. }
        | Response::Wrote { .. }
        | Response::Cleared => false,
    }
}

fn end(ctx: &ExecCtx, approval: &Request, actor: AccountNumber) -> Result<(), Error> {
    let came = outcome_of(approval);
    let outcome = match &approval.state {
        State::Open | State::Withdrawn => WorkEnd::withdrawn("the request was withdrawn"),
        State::Decided { refused: Some(_) } => WorkEnd::failed(came.unwrap_or_default()),
        State::Closed if approval.answers.iter().any(not_done) => {
            WorkEnd::failed(came.unwrap_or_default())
        }
        State::Decided { refused: None } | State::Closed => WorkEnd::done(came.unwrap_or_default()),
    };
    let work = decisions::first(ctx, approval.n)?;
    let told = match ctx.awaited(&work)? {
        true => Told::ItsCall,
        false => Told::Itself,
    };
    ctx.end(&work, outcome.at(address(ctx, approval.n)))?;
    decisions::earlier(ctx, approval)?;
    keep(ctx, approval, actor, told)
}

pub(crate) fn ran(ctx: &ExecCtx, n: u64, called: Vec<Called>) -> Result<(), Error> {
    let (mut approval, signer) = open_to_answer(ctx, n, &Response::Ran)?;
    let came_before_the_op = approval.state == State::Open && !CALLED.has(ctx, &n);
    if came_before_the_op && !called.is_empty() {
        CALLED.put(ctx, &n, &called);
    }
    answer(ctx, &mut approval, signer, Response::Ran)
}

pub(crate) fn pass_on(ctx: &ExecCtx, n: u64, mut to: Vec<AccountNumber>) -> Result<(), Error> {
    let (mut approval, signer) = open_to_answer(ctx, n, &Response::Declined)?;
    if !approval.target.may_be_passed_on() {
        return Err(invalid(format!(
            "request {n} asks each of its signers for an answer of their own, which nobody gives for another: decline it"
        )));
    }
    to.sort_unstable();
    to.dedup();
    if to.is_empty() {
        return Err(invalid("a request is passed on to at least one account"));
    }
    if to.contains(&signer) {
        return Err(invalid(format!(
            "account {signer} passes request {n} on to someone else"
        )));
    }
    let mut passed = passes(ctx, n)?;
    if let Some(before) = passed.iter().find(|pass| to.contains(&pass.by)) {
        return Err(wrong_state(format!(
            "{}, and is not asked twice",
            passed_it_on(n, before)
        )));
    }
    somebody_signs(ctx, &approval.target, &to)?;
    approval.signers.retain(|asked| *asked != signer);
    approval.signers.extend(&to);
    approval.signers.sort_unstable();
    approval.signers.dedup();
    WAITING.remove(ctx, &(signer, n));
    let ahead = put_to(ctx, &approval, &to)?;
    let height = ctx.env().height;
    passed.push(PassedOn {
        by: signer,
        height,
        to,
    });
    PASSED.put(ctx, &n, &passed);
    keep(ctx, &approval, signer, Told::Itself)?;
    have_it_done(ctx, &approval, ahead)
}

fn passes(ctx: &QueryCtx, n: u64) -> Result<Vec<PassedOn>, Error> {
    Ok(PASSED.get(ctx, &n)?.unwrap_or_default())
}

fn passed_it_on(n: u64, pass: &PassedOn) -> String {
    let to: Vec<String> = pass.to.iter().map(ToString::to_string).collect();
    format!(
        "account {} passed request {n} on to {} at block {}",
        pass.by,
        to.join(" and "),
        pass.height
    )
}

pub(crate) fn decline(ctx: &ExecCtx, n: u64) -> Result<(), Error> {
    if declined_already(&found(ctx, n)?, ctx.sender_account()?) {
        return Ok(());
    }
    let (mut approval, signer) = open_to_answer(ctx, n, &Response::Declined)?;
    answer(ctx, &mut approval, signer, Response::Declined)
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
    match approval.state {
        State::Open if still_to_answer(ctx, &approval).is_empty() => {
            return Err(being_done(&approval));
        }
        State::Open => {}
        State::Withdrawn => return Ok(()),
        State::Closed | State::Decided { .. } => return Err(over(&approval)),
    }
    approval.state = State::Withdrawn;
    stop_waiting(ctx, &approval)?;
    forget_the_vote(ctx, &approval);
    end(ctx, &approval, sender)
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
    if !may_answer(ctx, &approval, by) {
        return Err(takes_no_answer_of(ctx, &approval, by)?);
    }
    let answered = match approved {
        true => Response::Approved,
        false => Response::Declined,
    };
    answer(ctx, &mut approval, by, answered)
}

pub(crate) fn withdraw_choice(ctx: &ExecCtx, key: String) -> Result<(), Error> {
    let Some(mut approval) = open_choice(ctx, key)? else {
        return Ok(());
    };
    approval.state = State::Withdrawn;
    stop_waiting(ctx, &approval)?;
    end(ctx, &approval, ctx.sender_account()?)
}

fn from_the_vote(ctx: &ExecCtx) -> Result<(), Error> {
    let from_the_validators = ctx.sent_by_program(ctx.env().role(abi::role::VALIDATORS)?)?;
    let from_itself = ctx.sent_by_program(&ctx.env().program)?;
    let may_say_so = from_the_validators || from_itself;
    if !may_say_so {
        return Err(unauthorized(
            "only the program that counts the validators' votes says what came of one",
        ));
    }
    Ok(())
}

pub(crate) fn voted(ctx: &ExecCtx, role: String, op: Vec<u8>, came: VoteCame) -> Result<(), Error> {
    from_the_vote(ctx)?;
    match came {
        VoteCame::GoesOn(call) => came_of(
            ctx,
            ctx.sender_account()?,
            Subject::Vote { role, op },
            None,
            Some(call),
        ),
        VoteCame::Dropped { why, after } => dropped(ctx, role, op, why, after),
    }
}

pub(crate) fn decided(
    ctx: &ExecCtx,
    role: String,
    op: Vec<u8>,
    refused: Option<String>,
) -> Result<(), Error> {
    from_the_vote(ctx)?;
    came_of(
        ctx,
        ctx.sender_account()?,
        Subject::Vote { role, op },
        refused,
        None,
    )
}

/// What came of a vote, as the program at the validators role announces it.
pub(crate) fn heard(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    if activity.kind == messaging_trait::POSTED_KIND {
        return decisions::heard(ctx, activity);
    }
    let validators = ctx.env().role(abi::role::VALIDATORS)?.clone();
    let from_the_vote = match activity.program() {
        Some(program) => ctx.same_program(&program, &validators)?,
        None => false,
    };
    if !from_the_vote {
        return Ok(());
    }
    let VoteEnd { role, op, came } =
        abi::decode(&activity.event).map_err(|unread| invalid(unread.to_string()))?;
    let target = |role, op| Subject::Vote { role, op };
    let actor = || match account_of(ctx, &validators)? {
        Some(account) => Ok(account),
        None => Err(not_found(format!("{validators} has no account"))),
    };
    match came {
        Came::Applied => came_of(ctx, actor()?, target(role, op), None, None),
        Came::Refused { why } => came_of(ctx, actor()?, target(role, op), Some(why), None),
        Came::GoesOn(call) => came_of(ctx, actor()?, target(role, op), None, Some(call)),
        Came::Dropped { why } => dropped(ctx, role, op, why, None),
    }
}

/// Has the end of each vote told here, where a request waits on one.
pub(crate) fn hear_the_votes(ctx: &ExecCtx) -> Result<(), Error> {
    if subscriptions_trait::seated(ctx).is_none() {
        return Ok(());
    }
    let votes = Place::Role {
        role: abi::role::VALIDATORS.to_owned(),
        tail: vec![validators_role::OBJECT.to_owned()],
    };
    subscriptions_trait::subscribe(ctx, votes, Hears::All).map(drop)
}

pub(crate) fn waits_on_a_vote(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(!VOTES.range(ctx, &PageRequest::first(1))?.items.is_empty())
}

fn dropped(
    ctx: &ExecCtx,
    role: String,
    op: Vec<u8>,
    why: String,
    after: Option<Vec<u8>>,
) -> Result<(), Error> {
    let target = Subject::Vote { role, op };
    let page = PageRequest { after, limit: None };
    let asked = VOTES.range_of(ctx, &vote_key(ctx, &target), &page)?;
    for (_, n) in &asked.items {
        if found(ctx, *n)?.state == State::Closed {
            let outcome = WorkEnd::failed(why.clone());
            ctx.end(n, outcome.at(address(ctx, *n)))?;
        }
    }
    match (asked.next, target) {
        (Some(after), Subject::Vote { role, op }) => {
            let after = Some(after);
            let came = VoteCame::Dropped { why, after };
            again_next_block(ctx, &Op::Voted { role, op, came })
        }
        _ => Ok(()),
    }
}

fn came_of(
    ctx: &ExecCtx,
    actor: AccountNumber,
    target: Subject,
    refused: Option<String>,
    goes_on: Option<awaits_role::AwaitedCall>,
) -> Result<(), Error> {
    let goes_on = match goes_on {
        Some(call) => ctx.ends_later(call.ticket)?.map(|_| call),
        None => None,
    };
    let open = VOTES.range_of(ctx, &vote_key(ctx, &target), &PageRequest::default())?;
    for (_, n) in &open.items {
        let mut approval = found(ctx, *n)?;
        approval.state = State::Decided {
            refused: refused.clone(),
        };
        stop_waiting(ctx, &approval)?;
        forget_the_vote(ctx, &approval);
        match &goes_on {
            Some(call) => {
                ctx.hold(call.clone(), BringTo::Work(abi::encode(n)))?;
                keep(ctx, &approval, actor, Told::Itself)?;
            }
            None => end(ctx, &approval, actor)?,
        }
    }
    match (open.next, target) {
        (Some(_), Subject::Vote { role, op }) => {
            let rest = match goes_on {
                Some(call) => Op::Voted {
                    role,
                    op,
                    came: VoteCame::GoesOn(call),
                },
                None => Op::Decided { role, op, refused },
            };
            again_next_block(ctx, &rest)
        }
        _ => Ok(()),
    }
}

fn vote_key(ctx: &QueryCtx, target: &Subject) -> Vec<u8> {
    ctx.sha256(abi::encode(target)).to_vec()
}

fn wait_for_the_vote(ctx: &ExecCtx, approval: &Request) -> Result<(), Error> {
    if let Subject::Vote { .. } = &approval.target {
        VOTES.insert(ctx, &(vote_key(ctx, &approval.target), approval.n));
        hear_the_votes(ctx)?;
    }
    Ok(())
}

fn forget_the_vote(ctx: &ExecCtx, approval: &Request) {
    if let Subject::Vote { .. } = &approval.target {
        VOTES.remove(ctx, &(vote_key(ctx, &approval.target), approval.n));
    }
}

fn as_now(ctx: &QueryCtx, mut approval: Request) -> Result<Request, Error> {
    if let Subject::Choice { program, .. } = &mut approval.target {
        *program = NAMES.now(ctx, program)?;
    }
    Ok(approval)
}

pub(crate) fn index_history_page(
    ctx: &ExecCtx,
    page: &PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let walked = APPROVALS.range(ctx, page)?;
    for (n, approval) in &walked.items {
        if approval.state == State::Open {
            wait_for_the_vote(ctx, approval)?;
        }
        for answer in &approval.answers {
            ANSWERED.insert(ctx, &newest_answer_first(answer.by, answer.height, *n));
        }
    }
    Ok(walked.next)
}

pub(crate) fn approval(ctx: &QueryCtx, n: u64) -> Result<Option<Request>, Error> {
    let kept = APPROVALS.get(ctx, &n)?;
    kept.map(|kept| as_now(ctx, kept)).transpose()
}

pub(crate) fn waiting(
    ctx: &QueryCtx,
    signer: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Request>, Error> {
    let keys = WAITING.range_of(ctx, &signer, page)?;
    rows(ctx, keys)
}

pub(crate) fn waiting_for(
    ctx: &QueryCtx,
    signer: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<OpenRequest>, Error> {
    let keys = WAITING.range_of(ctx, &signer, page)?;
    keys.try_map(|(_, n)| {
        let approval = found(ctx, n)?;
        Ok(OpenRequest {
            n,
            asker: approval.asker,
            why: approval.why,
            height: approval.height,
        })
    })
}

pub(crate) fn glance(ctx: &QueryCtx, path: &[String]) -> Result<Option<Glance>, Error> {
    let (Reading::Account(Some(reader)), []) = (ctx.reading()?, path) else {
        return Ok(None);
    };
    let words = match WAITING.scan(ctx, WAITING.prefix_of(&reader))?.len() {
        0 => return Ok(None),
        1 => "1 waits on you".to_owned(),
        waiting => format!("{waiting} wait on you"),
    };
    Ok(Some(Glance {
        words,
        mark: GlanceMark::Due,
        who: Vec::new(),
    }))
}

pub(crate) fn suggestions(
    ctx: &QueryCtx,
    requests: &[u64],
    page: &PageRequest,
) -> Result<PageResponse<Suggestion>, Error> {
    let asked = page
        .listing(ctx, PageRequest::scope_of(&requests))?
        .slice(requests)?;
    let rows = asked.items.iter().map(|n| suggestion(ctx, *n));
    let rows: Vec<Option<Suggestion>> = rows.collect::<Result<_, _>>()?;
    Ok(PageResponse {
        height: asked.height,
        items: rows.into_iter().flatten().collect(),
        next: asked.next,
    })
}

fn suggestion(ctx: &QueryCtx, n: u64) -> Result<Option<Suggestion>, Error> {
    let Some(approval) = approval(ctx, n)? else {
        return Ok(None);
    };
    let passed_on = passes(ctx, n)?;
    let last_pass = passed_on.last().map(|pass| pass.height);
    let last_answer = approval.answers.last().map(|answer| answer.height);
    let moved_at = match approval.state {
        State::Open | State::Closed => Some(last_answer.or(last_pass).unwrap_or(approval.height)),
        State::Withdrawn | State::Decided { .. } => None,
    };
    let moved = moved_at.zip(MOVED.get(ctx, &n)?);
    Ok(Some(Suggestion {
        n,
        target: approval.target,
        from: FROM.get(ctx, &n)?,
        moved: moved.map(|(height, time)| Moved { height, time }),
        called: Later(CALLED.get(ctx, &n)?.unwrap_or_default()),
        passed_on: Later(passed_on),
    }))
}

pub(crate) fn asked(
    ctx: &QueryCtx,
    by: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Request>, Error> {
    let keys = ASKED.range_of(ctx, &by, page)?;
    rows(ctx, keys)
}

pub(crate) fn history(
    ctx: &QueryCtx,
    signer: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<PastAnswer>, Error> {
    ANSWERED
        .range_of(ctx, &signer, page)?
        .try_map(|listed| answered_request(ctx, listed))
}

/// What approvals calls what it keeps at `path`: a request by its number, and `yes` or `no` under a
/// decision that asks one thing by the words on that button.
pub(crate) fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    if let [_, side] = path {
        return button(ctx, &path[..1], side);
    }
    let Some(approval) = linked(ctx, path)? else {
        return Ok(None);
    };
    Ok(Some(titled(&approval)))
}

fn button(ctx: &QueryCtx, request: &[String], side: &str) -> Result<Option<String>, Error> {
    let yes = match side {
        "yes" => true,
        "no" => false,
        _ => return Ok(None),
    };
    let Some(approval) = linked(ctx, request)? else {
        return Ok(None);
    };
    let Subject::Decision(decision) = &approval.target else {
        return Ok(None);
    };
    Ok(match decision.points.as_slice() {
        [point] => Some(point.side(yes).says.clone()),
        _ => None,
    })
}

fn titled(approval: &Request) -> String {
    let kind = if matches!(approval.target, Subject::Decision(_)) {
        "Decision"
    } else {
        "Approval"
    };
    format!("{kind} {}: {}", approval.n, headline(&approval.why))
}

pub(crate) fn came_from(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    match numbered(path) {
        Some(n) => FROM.get(ctx, &n),
        None => Ok(None),
    }
}

pub(crate) fn preview(ctx: &QueryCtx, path: &[String]) -> Result<Option<Preview>, Error> {
    let Some(approval) = linked(ctx, path)? else {
        return Ok(None);
    };
    let body = match &approval.target {
        Subject::Decision(d) => PreviewBody::Words(decisions::words(d)),
        Subject::Ops(ops) => PreviewBody::Words(several(ops)),
        one => {
            let (program, payload) = sent_op(ctx, one, approval.height)?;
            PreviewBody::Op { program, payload }
        }
    };
    Ok(Some(Preview {
        caption: format!(
            "Asked by account {} · {}",
            approval.asker,
            standing(&approval)
        ),
        title: headline(&approval.why).to_owned(),
        body,
    }))
}

fn following(ctx: &QueryCtx, path: &[String]) -> Result<Option<Request>, Error> {
    let Some(n) = numbered(path) else {
        return Ok(None);
    };
    approval(ctx, decisions::current(ctx, n)?)
}

pub(crate) fn status(ctx: &QueryCtx, path: &[String]) -> Result<Option<LinkStatus>, Error> {
    Ok(following(ctx, path)?.as_ref().and_then(ended_as))
}

pub(crate) fn stands(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    let Some(approval) = following(ctx, path)? else {
        return Ok(None);
    };
    let Some(since) = MOVED.get(ctx, &approval.n)? else {
        return Ok(None);
    };
    let waits_on = |on| Stage::Waiting { on };
    let stage = match (
        ended_as(&approval),
        still_to_answer(ctx, &approval).as_slice(),
    ) {
        (Some(LinkStatus { word, tone }), _) => Stage::Over { word, tone },
        (None, []) => Stage::UnderWay,
        (None, [signer]) => waits_on(On::Account(*signer)),
        (None, signers) => waits_on(On::Accounts(signers.to_vec())),
    };
    Ok(Some(Standing { stage, since }))
}

fn ended_as(approval: &Request) -> Option<LinkStatus> {
    let status = |word: &str, tone| {
        Some(LinkStatus {
            word: word.to_owned(),
            tone,
        })
    };
    let last = approval.answers.last().map(|answer| &answer.answered);
    match (&approval.state, &approval.target, last) {
        (State::Open, _, _) => None,
        (State::Withdrawn, _, _) => status(ended::WITHDRAWN, Tone::Quiet),
        (State::Decided { refused: None }, _, _) => status(ended::APPROVED, Tone::Good),
        (State::Decided { refused: Some(_) }, _, _) => status(ended::REFUSED, Tone::Danger),
        (State::Closed, Subject::Decision(d), answer) => {
            let word = d.status(answer);
            let tone = if matches!(answer,Some(Response::Decided{yes}) if yes.len()==d.points.len())
            {
                Tone::Good
            } else {
                Tone::Quiet
            };
            status(&word, tone)
        }
        (State::Closed, Subject::Vote { .. }, _) => status(ended::ANSWERED, Tone::Quiet),
        (State::Closed, _, Some(Response::Declined)) => status(ended::DECLINED, Tone::Danger),
        (State::Closed, _, Some(Response::Failed { .. })) => status(ended::REFUSED, Tone::Danger),
        (State::Closed, _, Some(Response::Applied { .. })) => status(ended::DONE, Tone::Good),
        (State::Closed, _, _) => status(ended::APPROVED, Tone::Good),
    }
}

fn still_to_answer(ctx: &QueryCtx, approval: &Request) -> Vec<AccountNumber> {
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
    let as_a_signer = match may_answer(ctx, &approval, reader) {
        true => answers(ctx, &approval, reader)?,
        false => Vec::new(),
    };
    let may_be_withdrawn = !still_to_answer(ctx, &approval).is_empty();
    let ends_it_alone = may_answer(ctx, &approval, reader) & (approval.signers == [reader]);
    let as_the_asker = match (reader == approval.asker) & may_be_withdrawn & !ends_it_alone {
        true => vec![action(WITHDRAW, vec![sent(own(ctx, &Op::Withdraw { n }))])],
        false => Vec::new(),
    };
    Ok([as_a_signer, as_the_asker].concat())
}

fn action(label: &str, sends: Vec<LinkOp>) -> LinkAction {
    LinkAction {
        label: label.to_owned(),
        sends,
    }
}

fn sent(op: ProgramOp) -> LinkOp {
    LinkOp {
        program: op.program,
        op: op.payload,
    }
}

fn own(ctx: &QueryCtx, op: &Op) -> ProgramOp {
    ProgramOp {
        program: ctx.env().program.clone(),
        payload: abi::encode(op),
    }
}

/// What a signer may answer. Whoever may agree ahead to the asker is offered that after both answers, with
/// the yes to this one: it goes first, so that one refused or taken back leaves the request as it was.
fn answers(
    ctx: &QueryCtx,
    approval: &Request,
    reader: AccountNumber,
) -> Result<Vec<LinkAction>, Error> {
    let n = approval.n;
    let declined = own(ctx, &Op::Decline { n });
    let (approves, declines) = match &approval.target {
        Subject::Decision(d) => {
            let Some(point) = d.quick() else {
                return Ok(Vec::new());
            };
            let pick = |yes| {
                let op = Op::AnswerDecision {
                    n,
                    answer: DecisionAnswer::single(yes),
                };
                action(&point.side(yes).says, vec![sent(own(ctx, &op))])
            };
            return Ok(vec![pick(true), pick(false)]);
        }
        Subject::Choice { program, .. } if ctx.root(program.clone()).is_none() => {
            return Ok(vec![action(DECLINE, vec![sent(declined)])]);
        }
        Subject::Choice {
            program,
            approve,
            decline,
            ..
        } => {
            let theirs = |op: &Vec<u8>| ProgramOp {
                program: program.clone(),
                payload: op.clone(),
            };
            (vec![theirs(approve)], theirs(decline))
        }
        Subject::Ops(ops) => {
            let ran = own(ctx, &Op::Ran { n });
            (ops.iter().cloned().chain([ran]).collect(), declined)
        }
        one => {
            let (program, payload) = sent_op(ctx, one, approval.height)?;
            let one = ProgramOp { program, payload };
            (vec![one, own(ctx, &Op::Ran { n })], declined)
        }
    };
    let sends = |ops: Vec<ProgramOp>| match &approval.target {
        Subject::Ops(_) => {
            let (program, op) = as_one(ops);
            vec![LinkOp { program, op }]
        }
        _ => ops.into_iter().map(sent).collect(),
    };
    let mut answers = vec![
        action(APPROVE, sends(approves.clone())),
        action(DECLINE, vec![sent(declines)]),
    ];
    // where that can't be read, the two stand by themselves
    if let Ok(Some(agrees)) = to_agree(ctx, approval, reader) {
        let sends = sends([vec![agrees], approves].concat());
        answers.push(action(ALWAYS_APPROVE, sends));
    }
    Ok(answers)
}

pub(crate) fn found(ctx: &QueryCtx, n: u64) -> Result<Request, Error> {
    approval(ctx, n)?.ok_or_else(|| not_found(format!("no approval request {n}")))
}

fn linked(ctx: &QueryCtx, path: &[String]) -> Result<Option<Request>, Error> {
    match numbered(path) {
        Some(n) => approval(ctx, n),
        None => Ok(None),
    }
}

pub(crate) fn ends(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let spelled_as_announced = numbered(path).is_some_and(|n| [n.to_string()] == *path);
    let Some(approval) = following(ctx, path)?.filter(|_| spelled_as_announced) else {
        return Ok(None);
    };
    Ok(Some(match approval.state {
        State::Open => WaitEnd::Comes,
        State::Closed | State::Withdrawn | State::Decided { .. } => WaitEnd::Came {
            text: how_it_stands(&approval),
        },
    }))
}

pub(crate) fn how_it_stands(approval: &Request) -> String {
    let ordinary = || format!("request {} is {}", approval.n, standing(approval));
    match approval.target {
        Subject::Decision(_) => outcome_of(approval).unwrap_or_else(ordinary),
        _ => ordinary(),
    }
}

fn numbered(path: &[String]) -> Option<u64> {
    let [number] = path else {
        return None;
    };
    number.parse().ok()
}

fn may_answer(ctx: &QueryCtx, approval: &Request, account: AccountNumber) -> bool {
    let asked = approval.signers.contains(&account);
    let answered = approval.answers.iter().any(|answer| answer.by == account);
    match approval.state {
        State::Open => WAITING.has(ctx, &(account, approval.n)),
        State::Closed | State::Withdrawn | State::Decided { .. } => asked && !answered,
    }
}

/// What a request that was asked of nobody and isn't over refuses.
fn being_done(approval: &Request) -> Error {
    wrong_state(format!(
        "request {} waits for nobody's answer: its signer agreed ahead to what account {} asks, and it is being done",
        approval.n, approval.asker
    ))
}

fn still_takes(state: &State, answered: &Response) -> bool {
    match state {
        State::Open => true,
        State::Decided { .. } => *answered == Response::Ran,
        State::Closed | State::Withdrawn => false,
    }
}

fn declined_already(approval: &Request, signer: AccountNumber) -> bool {
    let each_answers = matches!(approval.target, Subject::Vote { .. });
    let mut declined = approval
        .answers
        .iter()
        .filter(|answer| answer.answered == Response::Declined);
    let counts = declined.any(|answer| !each_answers || answer.by == signer);
    counts && approval.signers.contains(&signer)
}

fn over(approval: &Request) -> Error {
    let how = match (&approval.state, approval.answers.last()) {
        (State::Withdrawn, _) => format!("account {}, who asked it, took it back", approval.asker),
        (State::Closed, Some(last)) => {
            format!("{} at block {}", standing(approval), last.height)
        }
        _ => standing(approval),
    };
    wrong_state(format!("request {} is over: {how}", approval.n))
}

fn takes_no_answer_of(
    ctx: &QueryCtx,
    approval: &Request,
    account: AccountNumber,
) -> Result<Error, Error> {
    let n = approval.n;
    let own = approval.answers.iter().find(|answer| answer.by == account);
    let passed = passes(ctx, n)?;
    let passed = passed.iter().find(|pass| pass.by == account);
    Ok(match (own, passed) {
        (Some(own), _) => wrong_state(format!(
            "account {account} answered request {n} at block {}: {}",
            own.height,
            outcome_word(&own.answered)
        )),
        (None, Some(pass)) => wrong_state(passed_it_on(n, pass)),
        (None, None) if approval.signers.contains(&account) => being_done(approval),
        (None, None) => unauthorized(format!(
            "account {account} is no signer of request {n}: Request names whose answer it takes"
        )),
    })
}

fn open_to_answer(
    ctx: &ExecCtx,
    n: u64,
    answered: &Response,
) -> Result<(Request, AccountNumber), Error> {
    let approval = found(ctx, n)?;
    if matches!(approval.target, Subject::Decision(_)) {
        return Err(invalid(format!(
            "answer decision {n} with answer_decision, not an approval, decline or handover"
        )));
    }
    let signer = ctx.sender_account()?;
    if !still_takes(&approval.state, answered) {
        return Err(over(&approval));
    }
    if !may_answer(ctx, &approval, signer) {
        return Err(takes_no_answer_of(ctx, &approval, signer)?);
    }
    if let Some(program) = settled_by(ctx, &approval.target, answered) {
        return Err(invalid(format!(
            "request {n} is a choice {program} settles once its approve or decline op applies"
        )));
    }
    Ok((approval, signer))
}

fn settled_by<'a>(
    ctx: &QueryCtx,
    target: &'a Subject,
    answered: &Response,
) -> Option<&'a ProgramId> {
    let Subject::Choice { program, .. } = target else {
        return None;
    };
    let nobody_settles_it = ctx.root(program.clone()).is_none();
    match (answered, nobody_settles_it) {
        (Response::Declined, true) => None,
        _ => Some(program),
    }
}

fn choice_key(ctx: &ExecCtx, target: &Subject) -> Result<Option<(ProgramId, String)>, Error> {
    let Subject::Choice { program, key, .. } = target else {
        return Ok(None);
    };
    let asked_by_it = matches!(&ctx.env().origin, Origin::Program(sender) if sender == program);
    if !asked_by_it {
        return Err(unauthorized(format!(
            "only {program} asks a choice of its own ops"
        )));
    }
    let held = (NAMES.stored(ctx, program)?, key.clone());
    if CHOICES.get(ctx, &held)?.is_some() {
        return Err(wrong_state(format!(
            "{program} already waits on choice {key}"
        )));
    }
    Ok(Some(held))
}

fn open_choice(ctx: &ExecCtx, key: String) -> Result<Option<Request>, Error> {
    let Origin::Program(program) = &ctx.env().origin else {
        return Err(unauthorized(
            "only the program that asked a choice settles it",
        ));
    };
    let Some(n) = choice(ctx, program, key)? else {
        return Ok(None);
    };
    found(ctx, n).map(Some)
}

pub(crate) fn choice(
    ctx: &QueryCtx,
    program: &ProgramId,
    key: String,
) -> Result<Option<u64>, Error> {
    CHOICES.get(ctx, &(NAMES.stored(ctx, program)?, key))
}

pub(crate) fn sent_op(
    ctx: &QueryCtx,
    target: &Subject,
    asked_at: u64,
) -> Result<(ProgramId, Vec<u8>), Error> {
    target
        .sent(asked_at, || -> Result<ProgramId, Error> {
            Ok(ctx.env().role(abi::role::VALIDATORS)?.clone())
        })?
        .ok_or_else(|| invalid("a decision sends no op"))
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

pub(crate) fn answer(
    ctx: &ExecCtx,
    approval: &mut Request,
    by: AccountNumber,
    answered: Response,
) -> Result<(), Error> {
    let height = ctx.env().height;
    approval.answers.push(Answer {
        by,
        height,
        answered,
    });
    ANSWERED.insert(ctx, &newest_answer_first(by, height, approval.n));
    let every_signer_answered = approval.answers.len() == approval.signers.len();
    let closes = match (&approval.state, &approval.target) {
        (State::Decided { .. }, _) => false,
        (_, Subject::Op { .. }) => true,
        (_, Subject::Ops(_)) => true,
        (_, Subject::Choice { .. } | Subject::Decision(_)) => true,
        (_, Subject::Vote { .. }) => every_signer_answered,
    };
    let waits_for_the_vote = match approval.target {
        Subject::Vote { .. } => !approval.answers.iter().any(not_done),
        _ => false,
    };
    match closes {
        true => {
            approval.state = State::Closed;
            stop_waiting(ctx, approval)?;
            if !waits_for_the_vote {
                return end(ctx, approval, by);
            }
        }
        false => WAITING.remove(ctx, &(by, approval.n)),
    }
    keep(ctx, approval, by, Told::Itself)
}

fn newest_answer_first(by: AccountNumber, height: u64, n: u64) -> (AccountNumber, u64, u64) {
    (by, u64::MAX - height, u64::MAX - n)
}

fn answered_request(
    ctx: &QueryCtx,
    listed: (AccountNumber, u64, u64),
) -> Result<PastAnswer, Error> {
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
    Ok(PastAnswer {
        n,
        asker: approval.asker,
        why: approval.why,
        height: answer.height,
        answered: answer.answered,
    })
}

pub(crate) fn stop_waiting(ctx: &ExecCtx, approval: &Request) -> Result<(), Error> {
    decisions::forget(ctx, approval)?;
    for signer in &approval.signers {
        WAITING.remove(ctx, &(*signer, approval.n));
    }
    if let Subject::Choice { program, key, .. } = &approval.target {
        CHOICES.remove(ctx, &(NAMES.stored(ctx, program)?, key.clone()));
    }
    Ok(())
}

/// Who tells the asker how its request ended.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Told {
    /// The end of the call it asked with.
    ItsCall,
    /// The request's own notice.
    Itself,
}

fn keep(ctx: &ExecCtx, approval: &Request, actor: AccountNumber, told: Told) -> Result<(), Error> {
    let before = APPROVALS.get(ctx, &approval.n)?;
    APPROVALS.put(ctx, &approval.n, approval);
    MOVED.put(ctx, &approval.n, &ctx.env().time);
    crate::announced::moved(ctx, before.as_ref(), approval, actor);
    let actor = Actor::Account(actor);
    let made = Strength::of_act_by(&actor, true);
    let object = Object::new(OBJECT, approval.n.to_string())?;
    let report = |told: Vec<Relation>| Report {
        object: object.clone(),
        actor: actor.clone(),
        relations: (told.into_iter())
            .map(|related| related.noted(Some(made)))
            .collect(),
    };
    let mut now = relations(ctx, approval);
    if told == Told::ItsCall {
        now.retain(|related| related.reason != Reason::Result);
    }
    let mut reports = Vec::new();
    if told_another_outcome(before.as_ref(), approval) {
        let mut without = now.clone();
        without.retain(|related| related.reason != Reason::Result);
        reports.push(report(without));
    }
    reports.push(report(now));
    notifications_trait::report(ctx, reports);
    Ok(())
}

/// A relation that stands is told once: an outcome that changed is withdrawn first, then told.
fn told_another_outcome(before: Option<&Request>, now: &Request) -> bool {
    match (before.and_then(outcome_of), outcome_of(now)) {
        (Some(told), Some(outcome)) => told != outcome,
        _ => false,
    }
}

fn relations(ctx: &QueryCtx, approval: &Request) -> Vec<Relation> {
    let relation = |recipient, reason| Relation {
        recipient,
        reason,
        detail: Vec::new(),
    };
    let still_to_answer = still_to_answer(ctx, approval)
        .into_iter()
        .filter(|_| !matches!(approval.target, Subject::Decision(_)))
        .map(|signer| relation(signer, Reason::Mention));
    let outcome = outcome_of(approval).map(|outcome| Relation {
        recipient: approval.asker,
        reason: Reason::Result,
        detail: outcome.into_bytes(),
    });
    std::iter::once(relation(approval.asker, Reason::Authorship))
        .chain(still_to_answer)
        .chain(outcome)
        .collect()
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Words>, Error> {
    let object = &change.source.object;
    let named = object.id().parse::<u64>().ok();
    let Some(n) = named.filter(|_| object.kind() == OBJECT) else {
        return Ok(None);
    };
    let Some(approval) = approval(ctx, n)? else {
        return Ok(None);
    };
    let ask = approval.why.clone();
    let (title, body) = match (&change.reason, &approval.state, approval.answers.last()) {
        (Reason::Mention, _, _) => {
            let asker = ctx.called(approval.asker)?;
            (format!("{asker} asks you to approve"), ask)
        }
        (Reason::Result, State::Decided { refused: None }, _) => {
            ("What you asked for was approved".to_owned(), ask)
        }
        (Reason::Result, State::Decided { refused: Some(why) }, _) => {
            let passed = "What you asked for was approved, and then refused";
            (passed.to_owned(), why.clone())
        }
        (Reason::Result, _, Some(last)) => {
            let by = ctx.called(last.by)?;
            match &last.answered {
                Response::Applied { .. } => (format!("What you asked {by} for is done"), ask),
                Response::Failed { why } => {
                    (format!("What you asked {by} for was refused"), why.clone())
                }
                answered => (
                    format!("{by} {} what you asked", outcome_word(answered)),
                    ask,
                ),
            }
        }
        _ => return Ok(None),
    };
    let program = &ctx.env().program;
    let item = [n.to_string()];
    let called = titled(&approval);
    Ok(Some(Words {
        waits: change.reason == Reason::Mention,
        ..Words::of(program, &item, called, title, body)
    }))
}

// an agent that read "ran" as a go sent the signer's op once more, as itself
const NOTHING_LEFT_TO_SEND: &str = ": they sent the op themselves and recorded that it applied, so it is done and there is nothing left for you to send";
const DONE_ALREADY: &str = ": it was done as them, so there is nothing left for you to send";

fn outcome_of(approval: &Request) -> Option<String> {
    if let Subject::Decision(d) = &approval.target {
        let answer = approval.answers.last()?;
        return Some(format!(
            "decision {} ({}), account {}: {}",
            approval.n,
            approval.why,
            answer.by,
            d.outcome(&answer.answered)
        ));
    }
    let is_vote = matches!(approval.target, Subject::Vote { .. });
    let each = || {
        let answers = approval.answers.iter();
        let each = answers.map(|given| {
            let by = given.by;
            let said = format!("{} by {by}", outcome_word(&given.answered));
            match &given.answered {
                Response::Ran if !is_vote => format!("{said}{NOTHING_LEFT_TO_SEND}"),
                Response::Applied { .. } if !is_vote => format!("{said}{DONE_ALREADY}"),
                Response::Failed { why } => format!("{said}: {why}"),
                _ => said,
            }
        });
        each.collect::<Vec<_>>().join(", ")
    };
    match &approval.state {
        State::Open | State::Withdrawn => None,
        State::Closed => Some(each()).filter(|answers| !answers.is_empty()),
        State::Decided { refused } => Some(passed(refused)),
    }
}

fn passed(refused: &Option<String>) -> String {
    match refused {
        None => "it was approved, and its op applied".to_owned(),
        Some(why) => format!("it was approved, and its op was refused: {why}"),
    }
}

fn outcome_word(answered: &Response) -> String {
    match answered {
        Response::Sent => "sent",
        Response::Applied { .. } => "agreed to ahead",
        Response::Failed { .. } => "agreed to ahead, and refused as it was sent,",
        Response::Declined => "declined",
        Response::Ran => "ran",
        Response::Approved => "approved",
        Response::Decided { .. } => "decided",
        Response::Wrote { .. } | Response::Said { .. } => "answered",
        Response::Cleared => "cleared",
    }
    .to_owned()
}

fn standing(approval: &Request) -> String {
    let last = approval.answers.last();
    match (&approval.state, last) {
        (State::Withdrawn, _) => "withdrawn".to_owned(),
        (State::Open, _) => "open".to_owned(),
        (State::Decided { refused }, _) => passed(refused),
        (State::Closed, None) => "closed".to_owned(),
        (State::Closed, Some(answer)) => match &answer.answered {
            Response::Sent => format!("approved by account {}, its op not yet answered", answer.by),
            Response::Applied { .. } => {
                format!("done as account {}, who agreed to it ahead", answer.by)
            }
            Response::Failed { why } => {
                format!(
                    "agreed to ahead by account {}, and refused: {why}",
                    answer.by
                )
            }
            Response::Declined => format!("declined by account {}", answer.by),
            Response::Ran => format!("run by account {}", answer.by),
            Response::Approved => format!("approved by account {}", answer.by),
            Response::Decided { .. }
            | Response::Said { .. }
            | Response::Wrote { .. }
            | Response::Cleared => outcome_of(approval).unwrap_or_default(),
        },
    }
}

fn rows(
    ctx: &QueryCtx,
    keys: PageResponse<(AccountNumber, u64)>,
) -> Result<PageResponse<Request>, Error> {
    let mut items = Vec::with_capacity(keys.items.len());
    for (_, n) in &keys.items {
        items.extend(approval(ctx, *n)?);
    }
    Ok(PageResponse {
        items,
        next: keys.next,
        height: keys.height,
    })
}
