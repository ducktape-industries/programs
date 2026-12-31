//! What the council votes for: one row a motion, the people asked to vote for it, and what came of it.
use abi::BlobId;
use approvals_trait::{Choice, Settled};
use awaits_role::{Ending, Ends as _, Unhindered, WorkEnd};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::within::{call, filled_by, wanted_of};
use program::{
    AccountNumber, Error, ExecCtx, Origin, Principal, QueryCtx, Reply, code, invalid, not_found,
    unauthorized, wrong_state,
};
use store::{Item, Map};
use subscriptions_trait::Announced;
use validators_role::web::{KIND, WEB, Web};
use validators_role::{
    ADOPTED_KIND, Adopted, Decision, Motion, OBJECT, Op, Outcome, PassedVote, Setting, VOTED_KIND,
    VoteCame, VoteEnd, Voted, request_key,
};

use crate::seats::{self, MEMBERS, RUNS_BY, RunsBy, council, runs_by};

pub const VOTES: Map<Vec<u8>, Vote> = Map::new("vote/");
pub const PASSED: Item<u64> = Item::new("passed");
/// The motion whose op was sent as this message.
pub const SENT: Map<u64, Vec<u8>> = Map::new("sent/");

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Vote {
    pub motion: Motion,
    pub voters: Vec<Vec<u8>>,
    pub asked: Option<Asked>,
    /// How many motions had passed once this one did, and what came of it.
    pub came: Option<(u64, PassedVote)>,
}

#[derive(Clone, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub by: AccountNumber,
    pub note: String,
    pub declined: Vec<AccountNumber>,
}

impl Vote {
    pub fn is_open(&self) -> bool {
        self.asked.is_some() || !self.voters.is_empty()
    }
}

pub fn id_of(ctx: &QueryCtx, motion: &Motion) -> Vec<u8> {
    ctx.sha256(abi::encode(motion)).to_vec()
}

pub fn needed(ctx: &QueryCtx) -> Result<usize, Error> {
    Ok(council(ctx)?.len() / 2 + 1)
}

/// The account a validator's key sits on, which votes for it.
pub fn account_of(ctx: &QueryCtx, key: &[u8]) -> Result<Option<AccountNumber>, Error> {
    ctx.ask_role(identity_role::ask::OfKey { key: key.to_vec() })
}

fn seats_of(ctx: &QueryCtx, account: AccountNumber) -> Result<Vec<Vec<u8>>, Error> {
    let mut seats = Vec::new();
    for key in council(ctx)? {
        if account_of(ctx, &key)? == Some(account) {
            seats.push(key);
        }
    }
    Ok(seats)
}

/// Whose votes the sender casts, and the person who does.
fn voices(ctx: &QueryCtx) -> Result<(Vec<Vec<u8>>, Option<AccountNumber>), Error> {
    let env = ctx.env();
    let council = council(ctx)?;
    let person = env.sender.as_ref().and_then(Principal::account);
    let voices = match (&env.origin, person) {
        (Origin::Signed(key), _) if council.contains(key) => vec![key.clone()],
        (_, Some(person)) => seats_of(ctx, person)?,
        (_, None) => Vec::new(),
    };
    match voices.is_empty() {
        true => Err(unauthorized("no validator's vote is yours to cast")),
        false => Ok((voices, person)),
    }
}

/// Who was asked and did not answer yet.
pub fn waits_on(ctx: &QueryCtx, vote: &Vote) -> Result<Vec<AccountNumber>, Error> {
    let declined = vote.asked.as_ref().map(|asked| asked.declined.as_slice());
    let declined = declined.unwrap_or_default();
    let mut waits_on = Vec::new();
    for key in council(ctx)? {
        let has_voted = vote.voters.contains(&key);
        let person = account_of(ctx, &key)?.filter(|person| !declined.contains(person));
        waits_on.extend(person.filter(|_| !has_voted));
    }
    waits_on.sort_unstable();
    waits_on.dedup();
    Ok(waits_on)
}

fn kept(ctx: &QueryCtx, id: &Vec<u8>, motion: Motion) -> Result<Vote, Error> {
    let anew = Vote {
        motion,
        voters: Vec::new(),
        asked: None,
        came: None,
    };
    Ok(VOTES.get(ctx, id)?.unwrap_or(anew))
}

pub fn vote(ctx: &ExecCtx, motion: Motion, since: Option<u64>) -> Result<(), Error> {
    let (voices, person) = voices(ctx)?;
    let id = id_of(ctx, &motion);
    let mut vote = kept(ctx, &id, motion)?;
    let passed = vote.came.as_ref().map(|(_, came)| came.decision.height);
    let passed_since = passed
        .zip(since)
        .is_some_and(|(passed, since)| passed > since);
    if passed_since {
        ctx.set_return_data(abi::encode(&Voted::Enacted));
        return Unhindered(ctx).ending(Ending::Now);
    }
    admissible(ctx, &vote.motion)?;
    vote.voters.extend(voices);
    vote.voters.sort();
    vote.voters.dedup();
    let council = council(ctx)?;
    vote.voters.retain(|voter| council.contains(voter));
    if let Some(person) = person {
        settled(ctx, &id, &vote, person, Settled::Approved { by: person });
    }
    let needed = needed(ctx)?;
    if vote.voters.len() < needed {
        VOTES.put(ctx, &id, &vote);
        let counted = Voted::Counted {
            votes: vote.voters.len() as u64,
            needed: needed as u64,
        };
        ctx.set_return_data(abi::encode(&counted));
        return Unhindered(ctx).ending(Ending::later(&id, None));
    }
    ctx.set_return_data(abi::encode(&Voted::Enacted));
    pass(ctx, id, vote)
}

fn pass(ctx: &ExecCtx, id: Vec<u8>, mut vote: Vote) -> Result<(), Error> {
    if vote.asked.is_some() {
        for person in waits_on(ctx, &vote)? {
            settled(ctx, &id, &vote, person, Settled::TakenBack);
        }
    }
    let env = ctx.env();
    let asked = vote.asked.take();
    vote.voters.clear();
    let outcome = carry_out(ctx, &id, &vote.motion)?;
    let turn = PASSED.get(ctx)?.unwrap_or_default() + 1;
    PASSED.put(ctx, &turn);
    let came = PassedVote {
        asked_by: asked.map(|asked| asked.by),
        at: Some(env.time),
        decision: Decision {
            height: env.height,
            outcome: outcome.clone(),
        },
        answered: env.height,
        left_out: Vec::new(),
    };
    vote.came = Some((turn, came));
    VOTES.put(ctx, &id, &vote);
    let awaits = Unhindered(ctx);
    match outcome {
        Outcome::Sent => awaits.ending(Ending::later(&id, None)),
        _ => {
            awaits.end(&id, WorkEnd::done("the council passed it"))?;
            awaits.ending(Ending::Now)
        }
    }
}

pub fn unvote(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    let (voices, person) = voices(ctx)?;
    let id = id_of(ctx, motion);
    let mut vote = kept(ctx, &id, motion.clone())?;
    let passed = vote.came.as_ref().filter(|_| !vote.is_open());
    if let Some((_, came)) = passed {
        return Err(wrong_state(format!(
            "it passed at block {}: another vote undoes it",
            came.decision.height
        )));
    }
    vote.voters.retain(|voter| !voices.contains(voter));
    if let Some(person) = person {
        settled(ctx, &id, &vote, person, Settled::Declined { by: person });
        if let Some(asked) = &mut vote.asked {
            asked.declined.retain(|declined| *declined != person);
            asked.declined.push(person);
        }
    }
    let counted = Voted::Counted {
        votes: vote.voters.len() as u64,
        needed: needed(ctx)? as u64,
    };
    ctx.set_return_data(abi::encode(&counted));
    match (vote.is_open(), vote.came.is_some()) {
        (false, false) => VOTES.remove(ctx, &id),
        _ => VOTES.put(ctx, &id, &vote),
    }
    Ok(())
}

/// Each person who votes for a validator still to vote gets one request, answered by a vote or by an
/// `Unvote`, which turns it down.
pub fn ask(ctx: &ExecCtx, motion: Motion, note: String) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    admissible(ctx, &motion)?;
    let id = id_of(ctx, &motion);
    let mut vote = kept(ctx, &id, motion)?;
    let declined = Vec::new();
    let why = format!("{note}\nThe council decides it, and your vote is one of its.");
    vote.asked = Some(Asked { by, note, declined });
    let people = waits_on(ctx, &vote)?;
    if people.is_empty() {
        return Err(wrong_state("nobody is left to ask"));
    }
    let approve = Op::VoteSince {
        motion: vote.motion.clone(),
        since: ctx.env().height.saturating_sub(1),
    };
    for person in people {
        let choice = Choice {
            key: request_key(&id, person),
            approve: abi::encode(&approve),
            decline: abi::encode(&Op::Unvote(vote.motion.clone())),
            why: why.clone(),
            signers: vec![person],
            from: None,
        };
        call(ctx, &approvals_trait::Op::Ask(choice))?;
    }
    VOTES.put(ctx, &id, &vote);
    Unhindered(ctx).ending(Ending::later(&id, None))
}

fn settled(ctx: &ExecCtx, id: &[u8], vote: &Vote, person: AccountNumber, settled: Settled) {
    let approvals = filled_by::<approvals_trait::Op>(ctx).filter(|_| vote.asked.is_some());
    if let Some(approvals) = approvals {
        let key = request_key(id, person);
        wanted_of(
            ctx,
            approvals,
            &approvals_trait::Op::Settle { key, settled },
        );
    }
}

fn no_change() -> Error {
    wrong_state("the network runs so already")
}

/// Whether the council could carry the motion out now.
pub fn admissible(ctx: &QueryCtx, motion: &Motion) -> Result<(), Error> {
    match motion {
        Motion::Promote { key } => seats::seated(ctx, key).map(drop),
        Motion::Demote { key } => seats::unseated(ctx, key).map(drop),
        Motion::Remove { key } => {
            seats::member(ctx, key)?;
            match seats::come(ctx)?.contains(key) {
                true => seats::unseated(ctx, key).map(drop),
                false => Ok(()),
            }
        }
        Motion::Role { role, .. } => ctx.env().role(role).map(drop),
        Motion::Door { .. } | Motion::Queries { .. } | Motion::Setting(_) => {
            let mut runs_by = runs_by(ctx)?;
            set(ctx, &mut runs_by, motion)
        }
        Motion::Web { archive } => archived(ctx, *archive),
        Motion::WebUpdate(update) => {
            let served = WEB.get(ctx)?.map(|web| web.archive);
            if served != update.previous {
                return Err(wrong_state("the network serves another web app by now"));
            }
            archived(ctx, update.archive)
        }
        Motion::ImportProtocol(_)
        | Motion::Upgrade(_)
        | Motion::UpgradeVouched(_)
        | Motion::Begin(_)
        | Motion::Core(_)
        | Motion::CoreUpdate(_) => Err(left_alone(
            "a council leaves what its computers run to whoever runs them",
        )),
        Motion::Together(_) => Err(left_alone("a council votes for one thing at a time")),
        Motion::End { .. } => Err(left_alone(
            "a council has no word for the end of its network",
        )),
    }
}

fn left_alone(why: &str) -> Error {
    Error::new(code::UNSUPPORTED, why)
}

fn archived(ctx: &QueryCtx, archive: BlobId) -> Result<(), Error> {
    if WEB.get(ctx)?.is_some_and(|web| web.archive == archive) {
        return Err(no_change());
    }
    let header = ctx.blob_stat(archive);
    let header = header.ok_or_else(|| not_found("put the web app's archive here first"))?;
    match header.kind == KIND {
        true => Ok(()),
        false => Err(invalid(format!("a web app is a {KIND} blob"))),
    }
}

/// What such a motion makes of what the network runs by.
fn set(ctx: &QueryCtx, runs_by: &mut RunsBy, motion: &Motion) -> Result<(), Error> {
    let before = abi::encode(runs_by);
    match motion {
        Motion::Door { open } => runs_by.door = *open,
        Motion::Queries { policy } => runs_by.queries = *policy,
        Motion::Setting(Setting::Limits(limits)) => {
            if let Some((name, least)) = limits.and_then(|limits| limits.short()) {
                return Err(invalid(format!("{name} is {least} at least")));
            }
            runs_by.limits.change(ctx, *limits)?;
        }
        Motion::Setting(Setting::BlockTime { millis: 0 }) => {
            return Err(invalid("blocks are some time apart"));
        }
        Motion::Setting(Setting::BlockTime { millis }) => {
            runs_by.block_time.change(ctx, Some(*millis))?;
        }
        Motion::Setting(Setting::MemberCap { members }) => {
            if MEMBERS.all(ctx)?.len() > *members as usize {
                return Err(invalid("the network has more computers than that"));
            }
            runs_by.cap = *members;
        }
        Motion::Setting(Setting::PreparationMemory { .. }) => {
            return Err(left_alone(
                "a council leaves what a preparation may hold as it is",
            ));
        }
        other => return Err(left_alone(&format!("{other:?} sets nothing"))),
    }
    match abi::encode(runs_by) == before {
        true => Err(no_change()),
        false => Ok(()),
    }
}

fn carry_out(ctx: &ExecCtx, id: &Vec<u8>, motion: &Motion) -> Result<Outcome, Error> {
    match motion {
        Motion::Promote { key } => seats::reseat(ctx, seats::seated(ctx, key)?)?,
        Motion::Demote { key } => seats::reseat(ctx, seats::unseated(ctx, key)?)?,
        Motion::Remove { key } => seats::leave(ctx, key)?,
        Motion::Role { role, op } => {
            let program = ctx.env().role(role)?.clone();
            let sent = ctx.emit_raw(program, op.clone(), Reply::Wanted);
            SENT.put(ctx, &sent.seq, id);
            return Ok(Outcome::Sent);
        }
        Motion::Web { archive } => serve(ctx, *archive)?,
        Motion::WebUpdate(update) => serve(ctx, update.archive)?,
        settings => {
            let mut runs_by = runs_by(ctx)?;
            set(ctx, &mut runs_by, settings)?;
            RUNS_BY.put(ctx, &runs_by);
        }
    }
    Ok(Outcome::Applied)
}

/// The web app from now on. The one before it stays held, so that a vote can go back to it.
fn serve(ctx: &ExecCtx, archive: BlobId) -> Result<(), Error> {
    let served = WEB.get(ctx)?;
    let older = served.and_then(|web| web.before);
    if let Some(older) = older.filter(|older| *older != archive) {
        ctx.blob_release_lines(abi::encode(&older));
    }
    ctx.blob_hold_on(archive, abi::encode(&archive))?;
    let web = Web {
        archive,
        before: served.map(|web| web.archive),
    };
    WEB.put(ctx, &web);
    let event = abi::encode(&Adopted::Web(web));
    let text = "the council put up a web app".to_owned();
    announce(ctx, &["web"], ADOPTED_KIND, text, event);
    Ok(())
}

/// What the program an op was sent to made of it.
pub fn answered(ctx: &ExecCtx, message: u64, answer: &program::Outcome) -> Result<(), Error> {
    let Some(id) = SENT.get(ctx, &message)? else {
        return Ok(());
    };
    SENT.remove(ctx, &message);
    let Some(mut vote) = VOTES.get(ctx, &id)? else {
        return Ok(());
    };
    let (outcome, came, end) = match answer {
        program::Outcome::Applied { .. } => {
            let end = WorkEnd::done("the council passed it, and its op applied");
            (Outcome::Applied, VoteCame::Applied, end)
        }
        program::Outcome::Rejected(refusal) => {
            let why = refusal.message.clone();
            let refused = Outcome::Refused {
                code: refusal.code.clone(),
                why: why.clone(),
            };
            let end = WorkEnd::failed(why.clone());
            (refused, VoteCame::Refused { why }, end)
        }
    };
    if let Some((_, told)) = &mut vote.came {
        told.decision.outcome = outcome;
        told.answered = ctx.env().height;
    }
    VOTES.put(ctx, &id, &vote);
    if let Motion::Role { role, op } = vote.motion {
        let event = abi::encode(&VoteEnd { role, op, came });
        let named = abi::hex(&id);
        announce(ctx, &[OBJECT, &named], VOTED_KIND, end.said.clone(), event);
    }
    Unhindered(ctx).end(&id, end)
}

fn announce(ctx: &ExecCtx, below: &[&str], kind: &str, text: String, event: Vec<u8>) {
    let address = ducklink::path(&ctx.env().program, below);
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: kind.to_owned(),
        by: None,
        text,
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event,
    };
    subscriptions_trait::announce(ctx, announced, None);
}
