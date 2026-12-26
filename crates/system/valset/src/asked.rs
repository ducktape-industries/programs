//! The votes people are asked for through the approvals role: one choice for each person whose
//! validators have not voted, settled in the frame their vote lands in and withdrawn once the motion
//! passes or can pass no more (README, "Asking for a vote").
use ::program::{
    AccountNumber, BlobId, Error, ExecCtx, Principal, ProgramId, QueryCtx, Reply, wrong_state,
};
use approvals_contract::{Op as Approvals, Target};
use awaits_contract::{Ending, Ends as _, Unhindered, WorkEnd};
use identity_contract::CallsAccount as _;
use scheduler_contract::run_apart;
use store::{Map, PageRequest};
use valset_contract::request_key;

use crate::notices::{managed, proposed, tell_apart};
use crate::rules::{self, VOTES, fits_here, named, quorum, scheduled, validators};
use crate::schedule::{self, Schedule};
use crate::{Asked, CoreUpdate, Motion, Op, Open};

pub(crate) const ASKED: Map<Vec<u8>, Asked> = Map::new("asked/");
/// The one motion of each of these kinds that people are asked for.
pub(crate) const NEWEST: Map<String, Vec<u8>> = Map::new("asked-newest/");

const PAGE: u64 = 20;

fn of_one_at_a_time(motion: &Motion) -> Option<String> {
    let kind = match motion {
        Motion::CoreUpdate(_) => "core",
        Motion::Begin(_) => "rules",
        _ => return None,
    };
    Some(kind.to_owned())
}

/// Whether people can approve a motion in this block.
enum Stands {
    Now,
    /// From the block the last decision on what the nodes run is active.
    From(u64),
    Over(Error),
}

fn stands(ctx: &QueryCtx, motion: &Motion) -> Result<Stands, Error> {
    if let Err(refusal) = fits_here(ctx, motion) {
        return Ok(Stands::Over(refusal));
    }
    let Err(refusal) = scheduled(ctx, motion) else {
        return Ok(Stands::Now);
    };
    let from = Schedule::read(ctx)?.permits_from(ctx.env().height, motion);
    Ok(from.map_or(Stands::Over(refusal), Stands::From))
}

fn seat(ctx: &QueryCtx) -> Option<ProgramId> {
    ctx.env().role(abi::role::APPROVALS).ok().cloned()
}

fn at_once(ctx: &ExecCtx, op: &Approvals) {
    if let Some(seat) = seat(ctx) {
        ctx.emit(seat, op, Reply::Wanted);
    }
}

fn apart(ctx: &ExecCtx, op: &Approvals) {
    if let Some(seat) = seat(ctx) {
        run_apart(ctx, seat, abi::encode(op));
    }
}

pub(crate) fn is_asked(ctx: &QueryCtx, motion: &[u8]) -> bool {
    seat(ctx).is_some() && ASKED.has(ctx, &ctx.sha256(motion).to_vec())
}

pub(crate) fn ask(ctx: &ExecCtx, motion: Motion, note: String) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    ctx.env().role(abi::role::APPROVALS)?;
    let stands = stands(ctx, &motion)?;
    match stands {
        Stands::Now => {}
        Stands::From(block) => schedule::book(ctx, block, &Op::TellAsked { after: None })?,
        Stands::Over(refusal) => return Err(refusal),
    }
    let id = named(ctx, &motion);
    hold_files(ctx, &id, &motion)?;
    withdraw(ctx, &id, at_once)?;
    if let Some(kind) = of_one_at_a_time(&motion) {
        if let Some(before) = NEWEST.get(ctx, &kind)?.filter(|before| *before != id) {
            take_back(ctx, &before, at_once)?;
            let replaced =
                "one motion of this kind is asked for at a time, and another took its place";
            given_up(ctx, &before, replaced)?;
        }
        NEWEST.put(ctx, &kind, &id);
    }
    let asked = Asked {
        motion: Open::of(&motion),
        by,
        note,
        waits_on: Vec::new(),
        declined: Vec::new(),
    };
    let waits_on = ask_who_is_left(ctx, &id, asked, &motion, &stands)?;
    let asks_nobody = matches!(stands, Stands::Now) && waits_on.is_empty();
    if asks_nobody {
        return Err(wrong_state(
            "nobody is left to ask: each validator whose node key is on an account someone manages has voted, and any other votes with its node's own key (ducktape vote)",
        ));
    }
    tell_apart(ctx);
    Unhindered(ctx).ending(Ending::later(&id, None))
}

/// Whoever asked for the motion, or voted for it, hears that nothing is left to wait for.
fn given_up(ctx: &ExecCtx, id: &Vec<u8>, why: &str) -> Result<(), Error> {
    Unhindered(ctx).end(id, WorkEnd::failed(why))
}

fn ask_who_is_left(
    ctx: &ExecCtx,
    id: &[u8],
    mut asked: Asked,
    motion: &Motion,
    stands: &Stands,
) -> Result<Vec<AccountNumber>, Error> {
    let left = match stands {
        Stands::Now => still_to_vote(ctx, motion, &asked.declined)?,
        Stands::From(_) | Stands::Over(_) => Vec::new(),
    };
    let gone = asked.waits_on.iter().filter(|who| !left.contains(who));
    for who in gone {
        at_once(ctx, &withdrawal(id, *who));
    }
    let unasked: Vec<AccountNumber> = left
        .iter()
        .filter(|who| !asked.waits_on.contains(who))
        .copied()
        .collect();
    if !unasked.is_empty() {
        let why = words(ctx, motion, &asked)?;
        let approvals = ctx.env().role(abi::role::APPROVALS)?.clone();
        for who in unasked {
            let request = request(ctx, id, motion, &why, who);
            ctx.emit(approvals.clone(), &request, Reply::None);
        }
    }
    asked.waits_on.clone_from(&left);
    ASKED.put(ctx, &id.to_vec(), &asked);
    Ok(left)
}

fn still_to_vote(
    ctx: &QueryCtx,
    motion: &Motion,
    declined: &[AccountNumber],
) -> Result<Vec<AccountNumber>, Error> {
    let voters = VOTES.get(ctx, &abi::encode(motion))?.unwrap_or_default();
    let mut left = managed(ctx)?.still_to_vote(&voters);
    left.retain(|who| !declined.contains(who));
    Ok(left)
}

fn request(ctx: &QueryCtx, id: &[u8], motion: &Motion, why: &str, who: AccountNumber) -> Approvals {
    let since = ctx.env().height.saturating_sub(1);
    let motion = motion.clone();
    Approvals::Ask {
        target: Target::Choice {
            program: ctx.env().program.clone(),
            key: request_key(id, who),
            decline: abi::encode(&Op::Decline(motion.clone())),
            approve: abi::encode(&Op::VoteSince { motion, since }),
        },
        why: why.to_owned(),
        signers: vec![who],
    }
}

fn withdrawal(id: &[u8], who: AccountNumber) -> Approvals {
    let key = request_key(id, who);
    Approvals::WithdrawChoice { key }
}

fn files_line(id: &[u8]) -> Vec<u8> {
    [b"asked/", id, b"/"].concat()
}

/// Holds the files a motion puts in force for as long as people are asked for it, however soon whoever
/// brought them lets go.
fn hold_files(ctx: &ExecCtx, id: &[u8], motion: &Motion) -> Result<(), Error> {
    let files: Vec<BlobId> = match motion {
        Motion::Core(core) => schedule::files(&core.platforms).collect(),
        Motion::CoreUpdate(update) => {
            schedule::files(&schedule::asked(update)?.platforms).collect()
        }
        Motion::Web { archive } => vec![*archive],
        _ => Vec::new(),
    };
    for file in files {
        let line = [files_line(id), abi::encode(&file)].concat();
        ctx.blob_hold_on(file, line)?;
    }
    Ok(())
}

fn withdraw(
    ctx: &ExecCtx,
    id: &Vec<u8>,
    send: fn(&ExecCtx, &Approvals),
) -> Result<Option<Asked>, Error> {
    let Some(asked) = ASKED.get(ctx, id)? else {
        return Ok(None);
    };
    for who in &asked.waits_on {
        send(ctx, &withdrawal(id, *who));
    }
    ASKED.remove(ctx, id);
    if let Some(kind) = of_one_at_a_time(&rules::motion_of(asked.motion.bytes())?) {
        NEWEST.remove(ctx, &kind);
    }
    Ok(Some(asked))
}

fn take_back(ctx: &ExecCtx, id: &Vec<u8>, send: fn(&ExecCtx, &Approvals)) -> Result<(), Error> {
    if withdraw(ctx, id, send)?.is_some() {
        ctx.blob_release_lines(files_line(id));
    }
    Ok(())
}

pub(crate) fn tell(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<(), Error> {
    let page = ASKED.range(
        ctx,
        &PageRequest {
            after,
            limit: Some(PAGE),
        },
    )?;
    for (id, asked) in page.items {
        let motion = rules::motion_of(asked.motion.bytes())?;
        let stands = stands(ctx, &motion)?;
        match stands {
            Stands::Over(refusal) => {
                take_back(ctx, &id, at_once)?;
                given_up(ctx, &id, &refusal.message)?;
            }
            Stands::Now | Stands::From(_) => {
                let declined = asked.declined.clone();
                ask_who_is_left(ctx, &id, asked, &motion, &stands)?;
                if passes_only_with(ctx, &declined, &motion)? {
                    given_up(ctx, &id, &needs(&declined))?;
                }
            }
        }
    }
    if page.next.is_some() {
        tell_page_apart(ctx, page.next);
    }
    Ok(())
}

fn passes_only_with(
    ctx: &QueryCtx,
    declined: &[AccountNumber],
    motion: &Motion,
) -> Result<bool, Error> {
    if declined.is_empty() {
        return Ok(false);
    }
    let voters = VOTES.get(ctx, &abi::encode(motion))?.unwrap_or_default();
    let seated = validators(ctx)?.len();
    let held_back = managed(ctx)?.held_back_by(declined, &voters);
    Ok(seated - held_back < quorum(seated))
}

fn needs(declined: &[AccountNumber]) -> String {
    let who: Vec<String> = declined.iter().map(ToString::to_string).collect();
    let who = who.join(", ");
    format!(
        "account {who} declined, and the motion passes only with their vote: it stays open, should they vote after all"
    )
}

fn tell_page_apart(ctx: &ExecCtx, after: Option<Vec<u8>>) {
    let itself = ctx.env().program.clone();
    run_apart(ctx, itself, abi::encode(&Op::TellAsked { after }));
}

pub(crate) fn tell_from_the_first(ctx: &ExecCtx) {
    if seat(ctx).is_some() {
        tell_page_apart(ctx, None);
    }
}

pub(crate) fn passed(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    take_back(ctx, &named(ctx, motion), apart)
}

/// Puts a core that was asked for beside the decision just made in place of the one before it, and asks
/// again once that decision is active.
pub(crate) fn go_on(ctx: &ExecCtx, active_from: u64) -> Result<(), Error> {
    let Some(before) = NEWEST.get(ctx, &"core".to_owned())? else {
        return Ok(());
    };
    let Some(asked) = withdraw(ctx, &before, apart)? else {
        return Ok(());
    };
    let Motion::CoreUpdate(update) = rules::motion_of(asked.motion.bytes())? else {
        return Ok(());
    };
    let update = schedule::asked(&update)?;
    let decisions = schedule::decisions(ctx)?;
    let stood_until_now = update.previous + 1 == decisions;
    if !stood_until_now {
        ctx.blob_release_lines(files_line(&before));
        return given_up(ctx, &before, "something else was decided meanwhile");
    }
    let renumbered = "something else was decided first: its voters are asked again, under the new number of decisions, once that is active";
    given_up(ctx, &before, renumbered)?;
    let motion = Motion::CoreUpdate(Open::of(&CoreUpdate {
        previous: decisions,
        ..update
    }));
    let id = named(ctx, &motion);
    hold_files(ctx, &id, &motion)?;
    ctx.blob_release_lines(files_line(&before));
    let asked = Asked {
        motion: Open::of(&motion),
        waits_on: Vec::new(),
        ..asked
    };
    NEWEST.put(ctx, &"core".to_owned(), &id);
    ASKED.put(ctx, &id, &asked);
    schedule::book(ctx, active_from, &Op::TellAsked { after: None })
}

pub(crate) fn voted(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    answered(ctx, motion, true)
}

pub(crate) fn unvoted(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    answered(ctx, motion, false)
}

pub(crate) fn decline(ctx: &ExecCtx, motion: &Motion) -> Result<(), Error> {
    let who = ctx.sender_account()?;
    let asked = ASKED.get(ctx, &named(ctx, motion))?;
    let was_asked =
        asked.is_some_and(|asked| [asked.waits_on, asked.declined].concat().contains(&who));
    if !was_asked {
        return Err(wrong_state(
            "no request to vote for this motion waits on you: it passed, it can pass no more, or you voted for it (Unvote takes a vote back)",
        ));
    }
    answered(ctx, motion, false)?;
    tell_from_the_first(ctx);
    Ok(())
}

fn answered(ctx: &ExecCtx, motion: &Motion, approved: bool) -> Result<(), Error> {
    let id = named(ctx, motion);
    let sender = ctx.env().sender.as_ref().and_then(Principal::account);
    let (Some(who), Some(mut asked)) = (sender, ASKED.get(ctx, &id)?) else {
        return Ok(());
    };
    let waited = asked.waits_on.contains(&who);
    asked.waits_on.retain(|other| *other != who);
    asked.declined.retain(|other| *other != who);
    if !approved {
        asked.declined.push(who);
    }
    ASKED.put(ctx, &id, &asked);
    if waited {
        let key = request_key(&id, who);
        let by = who;
        at_once(ctx, &Approvals::Settle { key, by, approved });
    }
    Ok(())
}

fn words(ctx: &QueryCtx, motion: &Motion, asked: &Asked) -> Result<String, Error> {
    let name = ctx.called(asked.by)?;
    let by = name.rsplit('/').next().unwrap_or(&name);
    let seated = validators(ctx)?.len();
    let once = match quorum(seated) {
        1 => "Approving casts your vote, and yours is enough.".to_owned(),
        needed => format!("Approving casts your vote. It passes once {needed} of {seated} are in."),
    };
    let (asks, then, otherwise) = match motion {
        Motion::CoreUpdate(_) => (
            "to update the software this network runs".to_owned(),
            "Each computer then restarts into the new version by itself, and the network may pause for a moment. Its rules stay the same, so another vote can take it back to the version before.",
            "If you decline, nothing changes.",
        ),
        Motion::Begin(_) => (
            "to begin the new rules of this network's software".to_owned(),
            "The new rules then begin for every computer a little later. This cannot be undone, and a computer still on an older version stops following the network until it is updated.",
            "If you decline, the network keeps the rules it has.",
        ),
        other => {
            let proposed = proposed(ctx, other)?;
            let instead = proposed.instead.unwrap_or_default();
            let asks = format!("for {}. {instead}", proposed.called);
            let asks = asks.trim_end_matches(['.', ' ']).to_owned();
            (asks, "", "If you decline, nothing changes.")
        }
    };
    let headline = format!("{by} asks for your vote {asks}");
    let lines = [&headline, asked.note.trim(), &once, then, otherwise];
    let said: Vec<&str> = lines.into_iter().filter(|line| !line.is_empty()).collect();
    Ok(said.join("\n"))
}
