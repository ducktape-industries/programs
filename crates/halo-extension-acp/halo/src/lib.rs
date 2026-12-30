//! The acp extension's placed code. It follows on the chain the turns handed to this computer, each a run
//! of its own beside the others (`run`), which says once it is over how much of its person's plan is used
//! (`plan`), those whose person answered or that were taken back, and those that wait for a computer with a
//! command for them, which it takes where one is approved here and ends where none is waited for any more.
//! What a turn's stage says decides what is done with it here, however it comes.
mod adapting;
mod hosted;
mod lines;
mod mcp;
mod plan;
mod run;
mod said;
mod talk;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use abi::role::halo::{Event, FollowAsk, Heads, MAX_PAGE};
use acp::{Op, PROGRAM, Query, Reply, STOPPING, Stage, TOLD, TURNS, Wanted};
use halo_contract::tables::APPROVED;
use halo_queue::{Call, Come};
use identity_contract::tables::{ACCOUNTS, ANSWERS};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, all, decoded, unexpected_reply};

const TOLD_OR_TAKEN_BACK: u32 = 1;
const WAITING: u32 = 2;
const CHOSEN_ADAPTERS: u32 = 3;
const RUNNING_ADAPTERS: u32 = 4;
const APPROVED_HERE: u32 = 5;
const WHO_WAITS: u32 = 6;
/// What may make a turn that waited already one to take here, or one that waits in vain.
const MAY_CHANGE_IT: [u32; 4] = [CHOSEN_ADAPTERS, RUNNING_ADAPTERS, APPROVED_HERE, WHO_WAITS];

pub struct AcpHalo;

impl Program for AcpHalo {
    const NAME: &'static str = PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Placed for AcpHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for AcpHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let node = hosted::placement(&ctx).await?.node;
        if matches!(event, Event::Placed { .. } | Event::Unfinished { .. }) {
            return follows(&ctx, &node).await;
        }
        if let Some(written) = halo_queue::written(&event, TOLD_OR_TAKEN_BACK) {
            let stands = written.into_iter().filter(|(_, stands)| *stands);
            all(stands.map(|(key, _)| goes_on(&ctx, key))).await;
            return Ok(());
        }
        if let Some(waiting) = may_be_taken(&ctx, &event)? {
            takes(&ctx, &node, &waiting).await?;
            return follows_who_waits(&ctx).await;
        }
        if let Some(assigned) = halo_queue::placed_assigned(&ctx, event)? {
            let turns = assigned.each();
            all(turns.map(|(call, come)| turn(&ctx, &node, call, come))).await;
        }
        Ok(())
    }
}

async fn follows(ctx: &Ctx, node: &Vec<u8>) -> Result<(), Error> {
    halo_queue::placed_follow_assigned(ctx, node).await?;
    let own = ctx.env().program.clone();
    let role = |role| ctx.env().role(role).cloned();
    let here = APPROVED.key(&(node.clone(), own.clone()));
    let follow = [
        (
            TOLD_OR_TAKEN_BACK,
            own.clone(),
            vec![TOLD.key(node), STOPPING.key(node)],
        ),
        (WAITING, own.clone(), vec![halo_queue::queued_rows()]),
        (CHOSEN_ADAPTERS, own, vec![acp::chosen_rows()]),
        (
            RUNNING_ADAPTERS,
            role(abi::role::PROGRAMS)?,
            vec![acp::running_rows(ctx)],
        ),
        (APPROVED_HERE, role(abi::role::HALO)?, vec![here]),
    ];
    for (id, program, prefixes) in follow {
        let ask = FollowAsk {
            id,
            program,
            prefixes,
        };
        halo_queue::placed_follow(ctx, &ask).await?;
    }
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::placed_hears(ctx, &lost, &Op::Hear).await
}

/// Follows what identity says of each agent a turn waits for: who manages it and whom it answers decide on
/// whose computers it runs, and whether it does.
async fn follows_who_waits(ctx: &Ctx) -> Result<(), Error> {
    let mut agents = BTreeSet::new();
    for queued in halo_queue::placed_queued(ctx)? {
        let wanted: Wanted = decoded(PROGRAM, "Wanted", &queued.ask)?;
        agents.insert(wanted.agent);
    }
    if agents.is_empty() {
        return Ok(());
    }
    let rows = |agent: u64| [ACCOUNTS.key(&agent), ANSWERS.key(&agent)];
    let ask = FollowAsk {
        id: WHO_WAITS,
        program: ctx.env().role(abi::role::IDENTITY)?.clone(),
        prefixes: agents.into_iter().flat_map(rows).collect(),
    };
    halo_queue::placed_follow(ctx, &ask).await
}

/// The waiting turns to look at after an event: those it brings, or each where it may change what becomes
/// of any of them.
fn may_be_taken(ctx: &Ctx, event: &Event) -> Result<Option<Vec<u64>>, Error> {
    let is_of = |follow: u32| halo_queue::written(event, follow).is_some();
    let waiting = if MAY_CHANGE_IT.into_iter().any(is_of) {
        halo_queue::placed_queued(ctx)?
    } else if is_of(WAITING) {
        halo_queue::placed_queued_in(ctx, event, WAITING)?
    } else {
        return Ok(None);
    };
    Ok(Some(waiting.iter().map(|queued| queued.id).collect()))
}

async fn takes(ctx: &Ctx, node: &[u8], waiting: &[u64]) -> Result<(), Error> {
    for ids in waiting.chunks(MAX_PAGE as usize) {
        let asked = Query::Takes {
            node: node.to_vec(),
            ids: ids.to_vec(),
        };
        let takes = match hosted::asked(ctx, &asked).await? {
            Reply::Takes(takes) => takes,
            other => return Err(unexpected_reply(PROGRAM, "Takes", &other)),
        };
        for id in takes {
            // refused where another computer sent it first
            let _ = hosted::land(ctx, &Op::Take { id }).await;
        }
    }
    Ok(())
}

fn stage(ctx: &Ctx, id: u64) -> Option<Stage> {
    let turn = TURNS.row_of(ctx, &ctx.env().program, &id);
    turn.ok().flatten().map(|turn| turn.stage)
}

/// A turn is begun by whoever finds it not begun with nothing standing for it here. Otherwise an earlier
/// load left it, which nothing goes on from but a person's answer.
async fn turn(ctx: &Ctx, node: &[u8], call: Call, come: Come) {
    let Some(stage) = stage(ctx, call.id) else {
        return;
    };
    let why = match (&stage, come) {
        (Stage::Asking { .. } | Stage::Told { .. }, _) => return,
        (_, Come::Refused(why)) => Some(why),
        (Stage::Begun, Come::Due | Come::Left) => None,
        (Stage::Handed, Come::Due | Come::Left) => match hosted::held(ctx, call.id).await {
            Ok(None) => {
                stops_what_was_taken_back(ctx, node).await;
                return run::handed(ctx, node, &call).await;
            }
            Ok(Some(_)) => None,
            Err(error) => Some(error.message),
        },
    };
    run::left(ctx, call.id, &stage, why).await;
}

/// A talk whose turn was taken back is asked again at once, and its session is not to be open twice.
async fn stops_what_was_taken_back(ctx: &Ctx, node: &[u8]) {
    let program = &ctx.env().program;
    let here = STOPPING.prefix_of(&node.to_vec());
    let stopping = STOPPING.rows_of(ctx, program, here).unwrap_or_default();
    all(stopping.into_iter().map(|(_, id)| run::taken_back(ctx, id))).await;
}

async fn goes_on(ctx: &Ctx, key: Vec<u8>) {
    if let Ok((_, id)) = STOPPING.key_of(&key) {
        return run::taken_back(ctx, id).await;
    }
    let Ok((_, id)) = TOLD.key_of(&key) else {
        return;
    };
    let call = halo_queue::placed_call(ctx, id).ok().flatten();
    if let Some((call, Stage::Told { yes, kept })) = call.zip(stage(ctx, id)) {
        run::told(ctx, &call, yes, &kept).await;
    }
}
