//! Sends what one verb of one request means: its op and approvals' record of it as one op kept all
//! or none, so a request is never left waiting for an op that already ran. Where the two must go
//! apart, an op that ran without its record is told as that, and only the record is sent again.
use abi::bulk::Bulk;
use approvals_contract::{
    ALWAYS_APPROVE, APPROVE, Called, LinkAction, LinkOp, Op, PageRequest, Request, Response, State,
};
use futures::future::join_all;
use identity_role::Op as Identity;
use program::{Ending, Unsigned};
use view::accounts::{Names, Principal};
use view::bulk;
use view::host::{Ended, did_not_go, is_declined};
use view::methods::{BulkStep, Bulked, Call, NamedSubmit, OpSubmitEach, Submitted, refusal};
use view::prelude::*;

use crate::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verb {
    Approve,
    Decline,
    PassOn,
}

impl Verb {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Verb::Approve => APPROVE,
            Verb::Decline => approvals_contract::DECLINE,
            Verb::PassOn => say!(pass_on),
        }
    }
}

/// Whether an action has the request done, by itself or with whatever else its asker asks later.
pub(crate) fn is_a_yes(action: &LinkAction) -> bool {
    [APPROVE, ALWAYS_APPROVE].contains(&action.label.as_str())
}

/// Whose later requests an action has go through unasked, read from the op that does it, so that the reader
/// is told of nobody else than whom they sign for.
pub(crate) fn agrees_to(action: &LinkAction) -> Option<u64> {
    let first = (action.sends.first()).filter(|_| action.label == ALWAYS_APPROVE)?;
    let op = match first.program == abi::bulk::PROGRAM {
        true => {
            let bulk: Bulk = abi::decode(&first.op).ok()?;
            bulk.steps.into_iter().next()?.payload
        }
        false => first.op.clone(),
    };
    match abi::decode(&op).ok()? {
        Identity::AgreeAheadTo { by } => Some(by),
        _ => None,
    }
}

/// A request as its reader answers it: what they read the things its ops name as, and how their last
/// answer to it stopped.
#[derive(Clone, Debug)]
pub(crate) struct Signing {
    pub(crate) reader: u64,
    pub(crate) n: u64,
    pub(crate) called: Vec<Called>,
    pub(crate) held: Option<Stop>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stands {
    Refused,
    NeedsAnother,
    NeedsPress,
    Unrecorded,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stop {
    pub(crate) stands: Stands,
    pub(crate) step: Option<usize>,
    pub(crate) why: String,
    pub(crate) in_turn: bool,
    pub(crate) did_not_go: bool,
    /// The reader said no to it on the app's own question, which is no news to them.
    pub(crate) is_declined: bool,
    /// Whose signature the op needs in place of the reader's, of those who may be asked for it.
    pub(crate) needs: Vec<u64>,
    called_in_the_refusal: Option<String>,
    /// What the things its ops name were called before an op of them ran.
    ran_as: Vec<Called>,
}

/// How a request ended before the reader's answer reached it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Over {
    Answered { by: u64, answered: Response },
    TakenBack { by: u64 },
    Passed { refused: Option<String> },
}

/// Whether the request still waited as the reader's answer came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Came {
    InTime,
    TooLate(Over),
}

pub(crate) type Sent = Result<Came, Stop>;

impl Stop {
    fn at(stands: Stands, why: impl Into<String>) -> Stop {
        Stop {
            stands,
            step: None,
            why: why.into(),
            in_turn: false,
            did_not_go: stands != Stands::Unknown,
            is_declined: false,
            needs: Vec::new(),
            called_in_the_refusal: None,
            ran_as: Vec::new(),
        }
    }

    pub(crate) fn refused(refused: &Error) -> Stop {
        if refused.code == refusal::NEEDS_GESTURE {
            return Stop::at(Stands::NeedsPress, say!(app_asks_you_about_this));
        }
        if is_declined(refused) {
            return Stop {
                did_not_go: false,
                is_declined: true,
                ..Stop::at(Stands::NeedsPress, design::sentence(refused))
            };
        }
        let asks = Ending::of(&refused.message);
        let stands = match asks {
            Some(_) => Stands::NeedsAnother,
            None => Stands::Refused,
        };
        let same_op = asks.filter(|asks| asks.what == Unsigned::Itself);
        let needs = same_op.as_ref().map(Ending::signers).unwrap_or_default();
        let named = same_op.and_then(|asks| asks.signer.rsplit_once(" ("));
        Stop {
            did_not_go: did_not_go(refused),
            called_in_the_refusal: named
                .filter(|_| needs.len() == 1)
                .map(|(name, _)| name.to_owned()),
            needs,
            ..Stop::at(stands, design::sentence(refused))
        }
    }

    pub(crate) fn whom(&self, names: &Names) -> Vec<String> {
        let called = |account: &u64| {
            let account = Principal::Account(*account);
            match &self.called_in_the_refusal {
                Some(told) if names.member(&account).is_empty() => told.clone(),
                _ => names.spoken(&account),
            }
        };
        self.needs.iter().map(called).collect()
    }

    /// Those only a read of names can call by theirs.
    pub(crate) fn names(&self) -> impl Iterator<Item = u64> {
        let unnamed: &[u64] = match self.called_in_the_refusal {
            Some(_) => &[],
            None => &self.needs[..],
        };
        unnamed.iter().copied()
    }

    fn is_refused(&self) -> bool {
        matches!(self.stands, Stands::Refused | Stands::NeedsAnother)
    }

    /// Leaves of those its op needs the ones the request can still be passed on to: none who handed it on
    /// themselves.
    async fn asks_only_who_may_be(self, host: &Host, request: &Request) -> Stop {
        if self.needs.is_empty() {
            return self;
        }
        let asked = approvals_contract::ask::Numbered {
            requests: vec![request.n],
            page: PageRequest::first(1),
        };
        let page = host.query(asked).await.ok();
        let rows = page.into_iter().flat_map(|page| page.items);
        let passes = rows
            .filter_map(|row| row.read())
            .flat_map(|row| row.passed_on.0);
        let passed: Vec<u64> = passes.map(|pass| pass.by).collect();
        let mut needs = self.needs;
        needs.retain(|account| request.target.may_be_passed_on() && !passed.contains(account));
        Stop { needs, ..self }
    }

    fn has_run(&self) -> bool {
        self.stands == Stands::Unrecorded
    }

    fn unrecorded(self) -> Stop {
        Stop::at(Stands::Unrecorded, words::ran_unrecorded(&self.why))
    }
}

pub(crate) async fn answer(host: &Host, signing: &Signing, verb: Verb) -> Sent {
    match verb {
        Verb::PassOn => pass_on(host, signing).await,
        Verb::Decline if signing.has_run() => {
            Err(signing.stays_as_read(Stop::at(Stands::Unrecorded, say!(its_op_already_ran_so))))
        }
        Verb::Approve | Verb::Decline => offered(host, signing, verb.label()).await,
    }
}

/// Approves each by itself, all of them at one card, and says how each ended.
pub(crate) async fn approve_together(host: &Host, turns: &[Signing]) -> Vec<Sent> {
    let offered = join_all(turns.iter().map(|signing| approves(host, signing))).await;
    let acts = offered.iter().flatten().map(|(_, steps)| steps.clone());
    let acts: Vec<Vec<BulkStep>> = acts.collect();
    let host = &host.unfelt();
    let mut answers = match acts.is_empty() {
        true => Ok(Vec::new().into_iter()),
        false => host.ask::<OpSubmitEach>(acts).await.map(Vec::into_iter),
    };
    let mut sent = Vec::new();
    for (signing, offered) in turns.iter().zip(offered) {
        let action = match offered {
            Ok((action, _)) => action,
            Err(ended) => {
                sent.push(ended);
                continue;
            }
        };
        let answered = match &mut answers {
            Ok(ends) => ends.next().and_then(|end| end.answer),
            Err(refused) => Some(Err(refused.clone())),
        };
        let is_whole = action.sends.len() > 1 && !signing.has_run();
        let ended = match answered {
            Some(Ok(Bulked::Refused { refusal, .. })) if is_whole && waits_on_another(&refusal) => {
                in_turn(host, &action).await
            }
            Some(answered) => told(host, answered).await,
            None => stood(Ended::Unknown),
        };
        let ended = match signing.has_run() {
            true => ended.map_err(Stop::unrecorded),
            false => ended,
        };
        sent.push(match ended {
            Ok(()) => Ok(Came::InTime),
            Err(stop) => unless_over(host, signing, signing.stays_as_read(stop)).await,
        });
    }
    sent
}

/// What approving one sends, and as the steps of one frame.
async fn approves(host: &Host, signing: &Signing) -> Result<(LinkAction, Vec<BulkStep>), Sent> {
    let offered = offers(host, signing, APPROVE).await?;
    let action = signing.signs(&offered);
    match steps(&action, signing.held.as_ref()) {
        Ok(steps) => Ok((action, steps)),
        Err(stop) => Err(Err(signing.stays_as_read(stop))),
    }
}

/// Sends what the request offers under this label now.
async fn offered(host: &Host, signing: &Signing, label: &str) -> Sent {
    match offers(host, signing, label).await {
        Ok(action) => sends(host, signing, &action).await,
        Err(ended) => ended,
    }
}

/// What the request offers under this label now, or how it ended without it.
async fn offers(host: &Host, signing: &Signing, label: &str) -> Result<LinkAction, Sent> {
    let (reader, path) = (signing.reader, vec![signing.n.to_string()]);
    let offered = host.query(approvals_contract::ask::LinkActions { path, reader });
    let offered = offered.await;
    let unread = |refused| signing.stays(Stop::at(Stands::Refused, design::sentence(&refused)));
    let offered = offered.map_err(|refused| Err(unread(refused)))?;
    let action = offered.into_iter().find(|action| action.label == label);
    let Some(action) = action else {
        let gone = signing.stays(Stop::at(Stands::Refused, say!(it_no_longer_waits_for)));
        return Err(unless_over(host, signing, gone).await);
    };
    Ok(action)
}

/// The request to those its op needs. Refused itself, it leaves the reader where they stood, with why.
async fn pass_on(host: &Host, signing: &Signing) -> Sent {
    let needs = signing.held.as_ref().map(|held| held.needs.clone());
    let to = needs.unwrap_or_default();
    let op = Op::PassOn {
        n: signing.n,
        to: to.clone(),
    };
    let passes_on = LinkAction {
        label: say!(pass_on).to_owned(),
        sends: vec![LinkOp {
            program: approvals_contract::PROGRAM.to_owned(),
            op: abi::encode(&op),
        }],
    };
    let Err(stop) = send(host, &passes_on, None).await else {
        return Ok(Came::InTime);
    };
    let stop = match stop.stands {
        Stands::Refused => Stop {
            stands: Stands::NeedsAnother,
            needs: to,
            ..stop
        },
        _ => stop,
    };
    unless_over(host, signing, stop).await
}

/// Sends one of the request's actions. One drawn before the request was read holds nothing to send
/// yet.
pub(crate) async fn act(host: &Host, signing: &Signing, action: &LinkAction) -> Sent {
    match action.sends.is_empty() {
        true => offered(host, signing, &action.label).await,
        false => sends(host, signing, action).await,
    }
}

/// Sends the action, by itself or in turn where the network takes no bulk; the view says how it ended
/// to the hand, once for all it sent.
async fn sends(host: &Host, signing: &Signing, action: &LinkAction) -> Sent {
    let action = signing.signs(action);
    match send(host, &action, signing.held.as_ref()).await {
        Ok(()) => Ok(Came::InTime),
        Err(mut stop) => {
            if action.label == ALWAYS_APPROVE {
                stop.step = stop.step.and_then(|step| step.checked_sub(1));
            }
            unless_over(host, signing, signing.stays_as_read(stop)).await
        }
    }
}

impl Signing {
    fn has_run(&self) -> bool {
        self.held.as_ref().is_some_and(Stop::has_run)
    }

    fn stays(&self, stop: Stop) -> Stop {
        match self.has_run() {
            true => self.stays_as_read(stop.unrecorded()),
            false => stop,
        }
    }

    fn stays_as_read(&self, stop: Stop) -> Stop {
        let ran_as = match stop.has_run() {
            true => self.names(),
            false => Vec::new(),
        };
        Stop { ran_as, ..stop }
    }

    /// Once the op ran, what it names may go by another name.
    fn names(&self) -> Vec<Called> {
        let ran = self.held.as_ref().filter(|held| held.has_run());
        ran.map_or(&self.called, |held| &held.ran_as).clone()
    }

    /// The action with the record of it as this reader read it.
    fn signs(&self, action: &LinkAction) -> LinkAction {
        let called = self.names();
        if called.is_empty() {
            return action.clone();
        }
        let ran = abi::encode(&Op::Ran { n: self.n });
        let ran_as = abi::encode(&Op::RanAs { n: self.n, called });
        let signs = |program: &str, op: Vec<u8>| {
            let is_the_record = program == approvals_contract::PROGRAM && op == ran;
            match is_the_record {
                true => ran_as.clone(),
                false => op,
            }
        };
        let sends = action.sends.iter().map(|send| {
            let bulk = (send.program == abi::bulk::PROGRAM)
                .then(|| abi::decode::<Bulk>(&send.op).ok())
                .flatten();
            let op = match bulk {
                Some(mut bulk) => {
                    for step in &mut bulk.steps {
                        step.payload = signs(&step.target, std::mem::take(&mut step.payload));
                    }
                    abi::encode(&bulk)
                }
                None => signs(&send.program, send.op.clone()),
            };
            LinkOp {
                program: send.program.clone(),
                op,
            }
        });
        LinkAction {
            label: action.label.clone(),
            sends: sends.collect(),
        }
    }
}

async fn unless_over(host: &Host, signing: &Signing, stop: Stop) -> Sent {
    if !stop.is_refused() {
        return Err(stop);
    }
    let asked = approvals_contract::ask::Request { n: signing.n };
    let Some(request) = host
        .query(asked)
        .await
        .ok()
        .flatten()
        .and_then(|r| r.read())
    else {
        return Err(stop);
    };
    match over(&request, signing.reader) {
        Some(over) => Ok(Came::TooLate(over)),
        None => Err(stop.asks_only_who_may_be(host, &request).await),
    }
}

fn over(approval: &Request, reader: u64) -> Option<Over> {
    let own = approval.answers.iter().find(|answer| answer.by == reader);
    let told = match &approval.state {
        State::Withdrawn => {
            return Some(Over::TakenBack { by: approval.asker });
        }
        State::Decided { refused } => {
            let refused = refused.clone();
            return Some(Over::Passed { refused });
        }
        State::Closed => own.or(approval.answers.last()),
        State::Open => own,
    };
    told.map(|answer| Over::Answered {
        by: answer.by,
        answered: answer.answered.clone(),
    })
}

async fn send(host: &Host, action: &LinkAction, held: Option<&Stop>) -> Result<(), Stop> {
    let host = &host.unfelt();
    if held.is_some_and(Stop::has_run) {
        return record(host, action.sends.get(1..).unwrap_or_default()).await;
    }
    match action.sends.as_slice() {
        [one] if one.program == abi::bulk::PROGRAM => {
            told(host, bulk::send(host, steps(action, held)?).await).await
        }
        [_] => in_turn(host, action).await,
        _ if held.is_some_and(|held| held.in_turn) => in_turn(host, action).await,
        _ => match bulk::send(host, steps(action, held)?).await {
            Ok(Bulked::Refused { refusal, .. }) if waits_on_another(&refusal) => {
                in_turn(host, action).await
            }
            Err(refusal) if bulk::is_not_run_here(&refusal) => in_turn(host, action).await,
            answered => told(host, answered).await,
        },
    }
}

/// What one frame of the action holds: its op and the record of it, or the record alone where the op
/// ran already.
fn steps(action: &LinkAction, held: Option<&Stop>) -> Result<Vec<BulkStep>, Stop> {
    let step = |target: &str, body: &[u8]| BulkStep {
        target: target.to_owned(),
        body: body.to_vec(),
        fills: Vec::new(),
    };
    let from = usize::from(held.is_some_and(Stop::has_run));
    match action.sends.as_slice() {
        [one] if one.program == abi::bulk::PROGRAM => {
            let whole = abi::decode::<Bulk>(&one.op)
                .map_err(|unread| Stop::at(Stands::Refused, unread.sentence))?;
            let steps = whole.steps.iter();
            Ok(steps.map(|one| step(&one.target, &one.payload)).collect())
        }
        several => {
            let sends = several.iter().skip(from);
            Ok(sends.map(|send| step(&send.program, &send.op)).collect())
        }
    }
}

fn waits_on_another(refusal: &Error) -> bool {
    refusal.code == error::code::UNSUPPORTED
}

async fn told(host: &Host, answered: Result<Bulked, Error>) -> Result<(), Stop> {
    let answered = match answered {
        Ok(Bulked::Applied { .. }) => return Ok(()),
        Ok(Bulked::Refused { step, refusal, .. }) => return Err(refused_at(step, &refusal)),
        Ok(Bulked::InDoubt { frame, until }) => Ok(Submitted::InDoubt { frame, until }),
        Err(refused) => Err(refused),
    };
    stood(host.ended(approvals_contract::PROGRAM, answered).await)
}

fn stood(ended: Ended) -> Result<(), Stop> {
    match &ended {
        Ended::Applied(_) => Ok(()),
        Ended::Refused(refused) | Ended::Unsent(refused) => Err(Stop::refused(refused)),
        Ended::Lost => {
            let why = design::ended(&ended).unwrap_or_default();
            Err(Stop::at(Stands::Refused, why))
        }
        Ended::Unknown => Err(Stop::at(Stands::Unknown, say!(sent_but_whether_it_applied))),
    }
}

fn refused_at(step: u32, refusal: &Error) -> Stop {
    let named = as_is!("step {step}: ", step = step);
    let message = &refusal.message;
    let own = message.strip_prefix(&named).unwrap_or(message);
    Stop {
        step: usize::try_from(step).ok(),
        ..Stop::refused(&Error::new(&refusal.code, own))
    }
}

/// One op after another. What agrees to the asker's later requests is the first, and a no to it leaves the
/// request unanswered.
async fn in_turn(host: &Host, action: &LinkAction) -> Result<(), Stop> {
    let stays_in_turn = |stop| Stop {
        in_turn: true,
        ..stop
    };
    let mut answers = action.sends.as_slice();
    if action.label == ALWAYS_APPROVE
        && let Some((agrees, rest)) = answers.split_first()
    {
        alone(host, agrees).await.map_err(stays_in_turn)?;
        answers = rest;
    }
    let Some((op, records)) = answers.split_first() else {
        return Ok(());
    };
    alone(host, op).await.map_err(stays_in_turn)?;
    record(host, records).await
}

async fn record(host: &Host, records: &[LinkOp]) -> Result<(), Stop> {
    for send in records {
        alone(host, send).await.map_err(Stop::unrecorded)?;
    }
    Ok(())
}

pub(crate) async fn decision(host: &Host, op: Op) -> Sent {
    let send = LinkOp {
        program: approvals_contract::PROGRAM.to_owned(),
        op: abi::encode(&op),
    };
    alone(host, &send).await.map(|()| Came::InTime)
}

async fn alone(host: &Host, send: &LinkOp) -> Result<(), Stop> {
    let call = Call {
        target: send.program.clone(),
        body: send.op.clone(),
    };
    let answered = host.ask::<NamedSubmit>(call).await;
    stood(host.ended(&send.program, answered).await)
}
