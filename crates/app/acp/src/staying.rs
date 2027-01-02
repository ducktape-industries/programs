//! The commands that stay open between the turns of a talk, each known by the turn that started it. One that
//! runs is covered by the open turn it was started for, by its row here or by one of those to be stopped
//! (`STOPPING`), so none is forgotten and a talk's session is never open in two. None ends by a clock: one
//! ends because its talk is over, which whoever asks for the turns announces, because its agent may not run
//! by it any more, or because the talk goes on somewhere else.
use ::program::within::wanted_of;
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};
use abi::ProgramId;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_queue::Call;
use store::{Map, PageRequest, PageResponse};
use subscriber_trait::Announcement;
use subscriptions_trait::{Hears, Place, seated};

use crate::{AccountNumber, Handed, SESSIONS, STOPPING, Session, StandsOpen, commands};

/// Whoever asks for turns announces at `talks/<agent>` below its own name that a talk is over, and names
/// the talk in the announcement's own bytes (`docs/harness-wire.md`, "A talk that is over").
const TALKS: &str = "talks";
const IS_OVER: &str = "talk-over";

/// A command that stays open for a talk.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stays {
    /// The turn that started it, whose number names it on its computer.
    pub started_by: u64,
    pub command: String,
    pub by: AccountNumber,
    pub since: u64,
    /// The turn that goes on in it. None: it waits for the next.
    pub turn: Option<u64>,
    /// What its computer goes on from with the next turn.
    pub kept: Vec<u8>,
    /// Its talk is over, and its computer is to stop it. A turn that comes all the same begins in another.
    pub is_over: bool,
    /// Who asked for its last turn, and alone says that the talk is over.
    pub asked_by: ProgramId,
}

/// By computer, agent and talk.
pub const STAYING: Map<At, Stays> = Map::new("staying/");

type At = (Vec<u8>, AccountNumber, String);

fn of_turn(
    ctx: &QueryCtx,
    call: &Call,
    agent: AccountNumber,
) -> Result<Option<(At, Stays)>, Error> {
    let its_agents = STAYING.prefix_of(&(call.node.clone(), agent));
    let mut rows = STAYING.scan(ctx, its_agents)?.into_iter();
    Ok(rows.find(|(_, stays)| stays.turn == Some(call.id)))
}

fn stops(ctx: &ExecCtx, at: &At, stays: &Stays) {
    STAYING.remove(ctx, at);
    STOPPING.insert(ctx, &(at.0.clone(), stays.started_by));
}

/// A turn begins in the command that stays open for its talk, or else in the one it started itself.
pub(crate) fn begins(
    ctx: &ExecCtx,
    call: &Call,
    handed: &Handed,
    talk: &str,
    before: Option<&Session>,
) -> Result<(), Error> {
    let at = |node: &Vec<u8>| (node.clone(), handed.agent, talk.to_owned());
    if let Some(elsewhere) = before.filter(|before| before.node != call.node) {
        let there = at(&elsewhere.node);
        if let Some(stays) = STAYING.get(ctx, &there)? {
            stops(ctx, &there, &stays);
        }
    }
    let here = at(&call.node);
    let turn = Some(call.id);
    let asked_by = call.requester.clone();
    let stood = STAYING.get(ctx, &here)?;
    if stood.as_ref().map(|stays| &stays.asked_by) != Some(&asked_by) {
        hears_when_it_is_over(ctx, &asked_by);
    }
    let stays = match stood {
        Some(Stays {
            turn: Some(other), ..
        }) => {
            return Err(wrong_state(format!(
                "turn {other} goes on in this talk, and turn {} would write beside it",
                call.id
            )));
        }
        Some(stays) if stays.is_over => {
            return Err(wrong_state(format!(
                "the command that turn {} started for this talk is to stop: say Stopped of it, and begin turn {} in another",
                stays.started_by, call.id
            )));
        }
        Some(stays) if stays.command == handed.command => Stays {
            turn,
            asked_by,
            ..stays
        },
        other => {
            if let Some(stays) = other {
                stops(ctx, &here, &stays);
            }
            Stays {
                started_by: call.id,
                command: handed.command.clone(),
                by: handed.by,
                since: ctx.env().time,
                turn,
                kept: Vec::new(),
                is_over: false,
                asked_by,
            }
        }
    };
    STAYING.put(ctx, &here, &stays);
    Ok(())
}

/// Refused, the turn goes on all the same, and its command stays open until its agent may not run by it.
fn hears_when_it_is_over(ctx: &ExecCtx, asked_by: &str) {
    let talks = ducklink::path(asked_by, &[TALKS]);
    if let Some((seat, talks)) = seated(ctx).zip(talks) {
        let subscribe = subscriptions_trait::Op::Subscribe {
            at: Place::Address(talks),
            hears: Hears::All,
        };
        wanted_of(ctx, seat, &subscribe);
    }
}

/// A turn is over, and its command waits for the next.
pub(crate) fn rests(
    ctx: &ExecCtx,
    call: &Call,
    handed: &Handed,
    kept: Vec<u8>,
) -> Result<(), Error> {
    let Some((at, stays)) = of_turn(ctx, call, handed.agent)? else {
        return Err(wrong_state(format!(
            "no command stays open that turn {} goes on in: End it",
            call.id
        )));
    };
    match commands::is_its_agents(ctx, &call.node, handed.agent, stays.by, &stays.command)? {
        true => {
            let turn = None;
            STAYING.put(
                ctx,
                &at,
                &Stays {
                    turn,
                    kept,
                    ..stays
                },
            );
        }
        false => stops(ctx, &at, &stays),
    }
    Ok(())
}

/// The command of a turn stays open no more. Answers the number that names it on its computer.
pub(crate) fn ends(ctx: &ExecCtx, call: &Call, agent: AccountNumber) -> Result<u64, Error> {
    Ok(match of_turn(ctx, call, agent)? {
        Some((at, stays)) => {
            STAYING.remove(ctx, &at);
            stays.started_by
        }
        None => call.id,
    })
}

/// A command that waited for its next turn runs no more.
pub(crate) fn stopped(ctx: &ExecCtx, node: &Vec<u8>, started_by: u64) -> Result<(), Error> {
    let on_it = STAYING.scan(ctx, STAYING.prefix_of(node))?.into_iter();
    let waits = |stays: &Stays| (stays.started_by, stays.turn) == (started_by, None);
    for (at, _) in on_it.filter(|(_, stays)| waits(stays)) {
        STAYING.remove(ctx, &at);
    }
    Ok(())
}

/// This program runs on a computer no more, and nothing it had started does. Answers whether more is left.
pub(crate) fn lost(ctx: &ExecCtx, node: &Vec<u8>, limit: u64) -> Result<bool, Error> {
    let page = STAYING.prefix_of(node).limit(limit + 1);
    let rows = STAYING.scan(ctx, page)?;
    for (at, _) in rows.iter().take(limit as usize) {
        STAYING.remove(ctx, at);
    }
    Ok(rows.len() as u64 > limit)
}

/// Taken only from who asked for the talk's turns, since acp hears whoever ever asked for one of any talk.
/// A talk in which a turn goes on is not over: another began in it since that was announced.
pub(crate) fn heard(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let address = activity.addresses.first();
    let address = address.filter(|_| activity.kind == IS_OVER);
    let Some((_, tail)) = address.and_then(|address| ducklink::parts(address)) else {
        return Ok(());
    };
    let [talks, agent] = tail.as_slice() else {
        return Ok(());
    };
    let Some(agent) = agent.parse().ok().filter(|_| talks == TALKS) else {
        return Ok(());
    };
    let talk: String =
        abi::decode(&activity.event).map_err(|unread| invalid(unread.to_string()))?;
    let Some(session) = SESSIONS.get(ctx, &(agent, talk.clone()))? else {
        return Ok(());
    };
    let at = (session.node, agent, talk);
    let stays = STAYING.get(ctx, &at)?;
    let Some(stays) = stays.filter(|stays| stays.turn.is_none()) else {
        return Ok(());
    };
    let asked_for_it = match activity.program() {
        Some(program) => ctx.same_program(&program, &stays.asked_by)?,
        None => false,
    };
    if asked_for_it {
        STOPPING.insert(ctx, &(at.0.clone(), stays.started_by));
        // it stands until it is stopped, since a turn may be about to go on in it
        let is_over = true;
        STAYING.put(ctx, &at, &Stays { is_over, ..stays });
    }
    Ok(())
}

pub(crate) fn open(
    ctx: &QueryCtx,
    node: &Vec<u8>,
    page: &PageRequest,
) -> Result<PageResponse<Open<StandsOpen>>, Error> {
    let page = STAYING.range_of(ctx, node, page)?;
    page.try_map(|((node, agent, talk), stays)| {
        let may_run = commands::is_its_agents(ctx, &node, agent, stays.by, &stays.command)?;
        let goes_on = may_run & !stays.is_over;
        Ok(Open::of(&StandsOpen {
            agent,
            talk,
            command: stays.command,
            started_by: stays.started_by,
            since: stays.since,
            turn: stays.turn,
            goes_on,
        }))
    })
}
