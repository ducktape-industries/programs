//! That the network is over: who said so and when, and the notice of it to every person of the network
//! (README, "When a network is over").
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, wrong_state};
use abi::open::Later;
use identity_role::{CallsAccount as _, Sort, Which, ask, known};
use notifications_trait::{Relation, Report, Strength};
use notifier_trait::{Actor, Object, Reason, Words};
use scheduler_role::{When, run_apart, run_apart_at};
use store::{Item, PageRequest};

use crate::voters::Seat;
use crate::{Ended, Op};

/// The object a notice of the end is about, one for each person told, since a report of an object says anew
/// whom all of it concerns.
pub(crate) const ENDED: &str = "ended";

pub(crate) const OVER: Item<Ended> = Item::new("ended");

const TOLD_IN_ONE_BLOCK: u64 = 50;

/// From the last notice until everybody had the time to hear theirs. push gives a person a minute to see one on another
/// device of theirs before it wakes their phone (`push_contract::WAIT_MS`).
const HEARD_IN_MS: u64 = 90_000;

pub(crate) fn ended(ctx: &QueryCtx) -> Result<Option<Ended>, Error> {
    OVER.get(ctx)
}

pub(crate) fn moves(ctx: &QueryCtx, ends: bool) -> Result<(), Error> {
    let is_over = OVER.get(ctx)?.is_some();
    match (is_over, ends) {
        (true, true) => Err(wrong_state("the network has ended already")),
        (false, false) => Err(wrong_state("the network goes on: nobody ended it")),
        _ => Ok(()),
    }
}

/// `by` is whose word was the last the vote took.
pub(crate) fn says(ctx: &ExecCtx, ends: bool, by: Option<AccountNumber>) -> Result<(), Error> {
    match ends {
        true => {
            let ended = Ended {
                by: person(ctx, by)?,
                at: ctx.env().time,
                height: ctx.env().height,
                told: Later(ctx.env().role(abi::role::SCHEDULER).is_err()),
            };
            OVER.put(ctx, &ended);
        }
        false => OVER.remove(ctx),
    }
    tell_apart(ctx, None);
    Ok(())
}

/// Whoever votes for the computer, where its own account cast the vote.
fn person(ctx: &QueryCtx, by: Option<AccountNumber>) -> Result<Option<AccountNumber>, Error> {
    let Some(by) = by else {
        return Ok(None);
    };
    let voter = known(ctx, by)?.and_then(|known| Seat::of(&known).voter);
    Ok(voter.or(Some(by)))
}

/// In runs of their own, so that nothing refused there costs the vote.
fn tell_apart(ctx: &ExecCtx, after: Option<Vec<u8>>) {
    let itself = ctx.env().program.clone();
    run_apart(ctx, itself, abi::encode(&Op::TellEnded { after }));
}

fn book_told(ctx: &ExecCtx, ended: &Ended, somebody_hears: bool) {
    let env = ctx.env();
    let when = match somebody_hears {
        true => When::Time(env.time.saturating_add(HEARD_IN_MS)),
        false => When::Height(env.height.saturating_add(1)),
    };
    let height = ended.height;
    let op = abi::encode(&Op::EndedTold { height });
    run_apart_at(ctx, when, env.program.clone(), op);
}

/// An end taken back meanwhile, and one said anew after it, keep their own word.
pub(crate) fn told(ctx: &ExecCtx, height: u64) -> Result<(), Error> {
    if let Some(ended) = OVER.get(ctx)?.filter(|ended| ended.height == height) {
        OVER.put(
            ctx,
            &Ended {
                told: Later(true),
                ..ended
            },
        );
    }
    Ok(())
}

/// Each run says how it stands as it runs, so what was taken back meanwhile is told to nobody after it.
pub(crate) fn tell(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<(), Error> {
    let ended = OVER.get(ctx)?;
    let is_the_first_run = after.is_none();
    let people = ctx.ask_role(ask::Find {
        which: Which::Of(Sort::Person),
        page: PageRequest::resume(after, TOLD_IN_ONE_BLOCK),
    })?;
    let actor = match ended.and_then(|ended| ended.by) {
        Some(by) => Actor::Account(by),
        None => Actor::Program(ctx.env().program.clone()),
    };
    let known = people.accounts.items.iter();
    let known = known.filter_map(|known| known.read());
    let mut reports = Vec::new();
    for person in known {
        let is_told = ended.is_some_and(|ended| ended.by != Some(person.number));
        let concerned = Relation {
            recipient: person.number,
            reason: Reason::Result,
            detail: Vec::new(),
        };
        let relations = is_told.then(|| concerned.noted(Some(Strength::Alert)));
        reports.push(Report {
            object: Object::new(ENDED, abi::hex(&person.number.to_be_bytes()))?,
            actor: actor.clone(),
            relations: relations.into_iter().collect(),
        });
    }
    let nobody_here_hears = reports.iter().all(|report| report.relations.is_empty());
    notifications_trait::try_report(ctx, reports);
    match (people.accounts.next, ended) {
        (Some(next), _) => tell_apart(ctx, Some(next)),
        (None, Some(ended)) => {
            let nobody_hears = is_the_first_run && nobody_here_hears;
            book_told(ctx, &ended, !nobody_hears);
        }
        (None, None) => {}
    }
    Ok(())
}

pub(crate) fn words(ctx: &QueryCtx) -> Result<Option<Words>, Error> {
    let Some(ended) = OVER.get(ctx)? else {
        return Ok(None);
    };
    let network = String::from_utf8_lossy(&ctx.env().chain_id).into_owned();
    let goes = "Its messages, pages and files go once its computers are off.";
    let body = match ended.by {
        Some(by) => format!("{} ended it. {goes}", ctx.called(by)?),
        None => goes.to_owned(),
    };
    Ok(Some(Words {
        title: format!("{network} has ended"),
        body,
        link: None,
        filed: None,
        leave: None,
        waits: false,
    }))
}
