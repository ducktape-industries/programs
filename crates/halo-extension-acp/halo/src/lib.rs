//! The acp extension's placed code. It follows on the chain the turns handed to this computer, each a run
//! of its own beside the others (`run`), which says once it is over how much of its person's plan is used
//! (`plan`), the commands that stay open between two turns, which it answers meanwhile (`staying`), those
//! whose person answered or that were taken back, and those that wait for a computer with a
//! command for them, which it takes where one is approved here and ends where none is waited for any more.
//! While a turn has not begun it follows what that rests on, on the computer the turn is at too: another may
//! begin an agent's talks only once the one the agent stays on may not, and that one may be off for good.
//! What a turn's stage says decides what is done with it here, however it comes.
mod adapting;
mod hosted;
mod kinds;
mod lines;
mod mcp;
mod plan;
mod run;
mod said;
mod staying;
mod talk;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use abi::role::halo::{Event, FollowAsk, Heads, MAX_PAGE};
use acp::{HOMES, Op, PROGRAM, Query, Reply, STAYING, STOPPING, Stage, TOLD, TURNS};
use followed_trait::{follow, follow_each, is_of};
use halo_queue::{Call, Come};
use identity_role::Reference;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, all, unexpected_reply};

const TOLD_OR_TAKEN_BACK: u32 = 1;
const WAITING: u32 = 2;
const CHOSEN_ADAPTERS: u32 = 3;
const STAY_OPEN: u32 = 4;
/// The questions to other programs whose answers may make a turn that has not begun one to take here, one
/// that waits in vain or one to ask for anew, as this code's choice of adapters may.
const WHAT_RUNS: u32 = 1;
const WHO_WAITS: u32 = 2;
const WHERE_THEY_RUN: u32 = 3;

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
        if let Some(written) = halo_queue::written(&event, STAY_OPEN) {
            let stands = written.into_iter().filter(|(_, stands)| *stands);
            follows_what_they_rest_on(&ctx, &node).await?;
            all(stands.map(|(key, _)| staying::answers(&ctx, key))).await;
            return Ok(());
        }
        if is_of(&event, WHO_WAITS) | is_of(&event, WHERE_THEY_RUN) {
            staying::ends_what_may_not_go_on(&ctx, &node).await?;
        }
        let waiting = may_be_taken(&ctx, &event)?;
        if !waiting.is_empty() {
            takes(&ctx, &node, &waiting).await?;
            return follows_what_they_rest_on(&ctx, &node).await;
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
    let turns = TURNS.prefix().as_bytes().to_vec();
    let follow = [
        (
            TOLD_OR_TAKEN_BACK,
            own.clone(),
            vec![TOLD.key(node), STOPPING.key(node)],
        ),
        (WAITING, own.clone(), vec![turns]),
        (CHOSEN_ADAPTERS, own.clone(), vec![acp::chosen_rows()]),
        (STAY_OPEN, own, vec![STAYING.key(node)]),
    ];
    for (id, program, prefixes) in follow {
        let ask = FollowAsk {
            id,
            program,
            prefixes,
        };
        halo_queue::placed_follow(ctx, &ask).await?;
    }
    Ok(())
}

/// The turns that have not begun, whether they wait for a computer or one has them, each with its agent.
fn not_begun(ctx: &Ctx) -> Result<BTreeMap<u64, u64>, Error> {
    let turns = TURNS.rows_of(ctx, &ctx.env().program, TURNS.prefix_of(&()))?;
    let handed = (turns.into_iter()).filter(|(_, turn)| turn.stage == Stage::Handed);
    Ok(handed.map(|(id, turn)| (id, turn.agent)).collect())
}

/// Follows what such turns rest on, and the commands that stay open here: which adapters run; what is known
/// of each one's agent, since who manages it and whom it answers decide on whose computers it runs, and
/// whether it does; and whether acp is placed here and on the computer each is at, and by which commands.
async fn follows_what_they_rest_on(ctx: &Ctx, node: &[u8]) -> Result<(), Error> {
    let turns = not_begun(ctx)?;
    let stay_open = staying::on(ctx, node)?;
    if turns.is_empty() & stay_open.is_empty() {
        return Ok(());
    }
    let running = programs_role::Query::Roster;
    follow::<programs_role::Contract>(ctx, WHAT_RUNS, &running).await?;
    let own = &ctx.env().program;
    let mut computers = BTreeSet::from([node.to_vec()]);
    for (id, agent) in &turns {
        computers.extend(is_at(ctx, *id, *agent)?);
    }
    let stay_open = stay_open.into_iter().map(|((_, agent, _), _)| agent);
    let agents = BTreeSet::from_iter(turns.into_values().chain(stay_open));
    let agents: Vec<Reference> = agents.into_iter().map(Reference::Account).collect();
    let who = agents.chunks(MAX_PAGE as usize);
    let who = who.map(|some| identity_role::Query::Who { are: some.to_vec() });
    follow_each::<identity_role::Contract>(ctx, WHO_WAITS, &who.collect::<Vec<_>>()).await?;
    let there = computers.iter().flat_map(|node| {
        [
            halo_role::standing_asked(own, node),
            halo_role::commands_asked(own, node, ""),
        ]
    });
    follow_each::<halo_role::Contract>(ctx, WHERE_THEY_RUN, &there.collect::<Vec<_>>())
        .await
        .map(drop)
}

/// The computer a turn was handed to, or else the one its agent stays on.
fn is_at(ctx: &Ctx, id: u64, agent: u64) -> Result<Option<Vec<u8>>, Error> {
    match halo_queue::placed_call(ctx, id)? {
        Some(call) => Ok(Some(call.node)),
        None => HOMES.row_of(ctx, &ctx.env().program, &agent),
    }
}

/// Those of them to look at after an event: the ones it brings, or each where it may change what becomes of
/// any.
fn may_be_taken(ctx: &Ctx, event: &Event) -> Result<Vec<u64>, Error> {
    let of_answers = [WHAT_RUNS, WHO_WAITS, WHERE_THEY_RUN];
    let is_of_an_answer = of_answers.into_iter().any(|asked| is_of(event, asked));
    if is_of_an_answer | halo_queue::written(event, CHOSEN_ADAPTERS).is_some() {
        return Ok(not_begun(ctx)?.into_keys().collect());
    }
    let Some(written) = halo_queue::written(event, WAITING) else {
        return Ok(Vec::new());
    };
    let brings = |id: &u64| written.iter().any(|(key, _)| *key == TURNS.key(id));
    Ok(not_begun(ctx)?.into_keys().filter(brings).collect())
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
    run::left(ctx, node, call.id, &stage, why).await;
}

/// A talk whose turn was taken back is asked again at once, and its session is not to be open twice.
async fn stops_what_was_taken_back(ctx: &Ctx, node: &[u8]) {
    let program = &ctx.env().program;
    let here = STOPPING.prefix_of(&node.to_vec());
    let stopping = STOPPING.rows_of(ctx, program, here).unwrap_or_default();
    all(stopping.into_iter().map(|(_, id)| run::stops(ctx, id))).await;
}

async fn goes_on(ctx: &Ctx, key: Vec<u8>) {
    if let Ok((_, id)) = STOPPING.key_of(&key) {
        return drop(run::stops(ctx, id).await);
    }
    let Ok((_, id)) = TOLD.key_of(&key) else {
        return;
    };
    let call = halo_queue::placed_call(ctx, id).ok().flatten();
    if let Some((call, Stage::Told { yes, kept })) = call.zip(stage(ctx, id)) {
        run::told(ctx, &call, yes, &kept).await;
    }
}
