//! What an upgrade does with the rows of the builds in which each agent was tied to one command: the
//! talks and the open turns are brought to what this one reads before anyone meets it, and then each tie's
//! yes to every step goes to the command it was said of. An agent whose talks began before anybody kept
//! which computer it stays on stays where they are.
use std::collections::BTreeMap;

use ::program::{BlobId, Error, ExecCtx, ProgramId};
use abi::role::halo::MAX_PAGE;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use moves::Move;
use store::Map;

use crate::commands::{self, Place};
use crate::questions::{ALLOWED, Allowed};
use crate::{AccountNumber, HOMES, Handed, Op, SESSIONS, Session, TURNS};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Tie {
    pub node: Vec<u8>,
    pub command: String,
    pub questions_allowed: bool,
    pub by: AccountNumber,
    /// The block it was tied to this command in, which the talks begun by it name.
    pub since: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Remembered {
    pub session: String,
    pub since: u64,
}

#[derive(BorshSerialize, BorshDeserialize)]
pub(crate) struct HandedByTie {
    pub agent: AccountNumber,
    pub command: String,
    pub by: AccountNumber,
    pub questions_allowed: bool,
    pub since: u64,
    pub body: Vec<BlobId>,
}

pub(crate) const TIES: Map<AccountNumber, Tie> = Map::new("ties/");
pub(crate) const TALKS: Map<(AccountNumber, String), Remembered> = Map::new("talks/");

pub(crate) const MOVES: &[Move] = &[
    Move::new("talks and open turns by command", |ctx, _| {
        talks(ctx)?;
        open_turns(ctx)?;
        Ok(None)
    })
    .into(&[SESSIONS.table()])
    .out_of(&[TALKS.prefix()])
    .part_of_landing(),
    Move::new("a yes to every step by command", |ctx, after| {
        steps_allowed(ctx, after)
    })
    .into(&[ALLOWED.table()])
    .out_of(&[TIES.prefix()]),
    Move::new("computers agents stay on", |ctx, _| {
        homes(ctx)?;
        Ok(None)
    })
    .into(&[HOMES.table()])
    .part_of_landing(),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}

fn talks(ctx: &ExecCtx) -> Result<(), Error> {
    for (talk, remembered) in TALKS.all(ctx)? {
        let tie = TIES.get(ctx, &talk.0)?;
        if let Some(tie) = tie.filter(|tie| tie.since == remembered.since) {
            let session = Session {
                session: remembered.session,
                node: tie.node,
                command: tie.command,
            };
            SESSIONS.put(ctx, &talk, &session);
        }
        TALKS.remove(ctx, &talk);
    }
    Ok(())
}

fn open_turns(ctx: &ExecCtx) -> Result<(), Error> {
    let own = ctx.env().program.clone();
    for (id, _) in TURNS.all(ctx)? {
        halo_queue::recode_asks(ctx, id.checked_sub(1), 1, |ask| Ok(handed(&own, ask)))?;
    }
    Ok(())
}

/// None: it is no ask of those builds.
fn handed(own: &ProgramId, ask: &[u8]) -> Option<Vec<u8>> {
    let is_moved = abi::decode::<Handed>(ask).is_ok();
    let before: HandedByTie = abi::decode(ask).ok().filter(|_| !is_moved)?;
    let HandedByTie {
        agent,
        command,
        by,
        questions_allowed,
        body,
        ..
    } = before;
    Some(abi::encode(&Handed {
        agent,
        provider: own.clone(),
        command,
        by,
        questions_allowed,
        body,
    }))
}

fn steps_allowed(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let ties = TIES.batch(ctx, moves::row(after).as_deref(), u64::from(MAX_PAGE))?;
    for (agent, tie) in ties.rows {
        TIES.remove(ctx, &agent);
        let allowed_by = tie.questions_allowed.then_some(tie.by);
        let approved = commands::approved(ctx, &tie.node, &tie.command)?;
        let Some(command) = approved.filter(|command| Some(command.by) == allowed_by) else {
            continue;
        };
        let place = Place {
            node: tie.node,
            command,
        };
        let allowed = Allowed::of(&place);
        ALLOWED.put(ctx, &(agent, place.node, tie.command), &allowed);
    }
    Ok(ties.next)
}

/// A session doesn't say when it began. So where an agent's talks are on several computers, it stays on the
/// one that keeps most of them.
fn homes(ctx: &ExecCtx) -> Result<(), Error> {
    let mut talks: BTreeMap<AccountNumber, BTreeMap<Vec<u8>, u64>> = BTreeMap::new();
    for ((agent, _), session) in SESSIONS.all(ctx)? {
        let on_each = talks.entry(agent).or_default();
        *on_each.entry(session.node).or_default() += 1;
    }
    for (agent, on_each) in talks {
        let most = on_each.into_iter().max_by_key(|(_, talks)| *talks);
        if let Some((node, _)) = most.filter(|_| !HOMES.has(ctx, &agent)) {
            HOMES.put(ctx, &agent, &node);
        }
    }
    Ok(())
}
