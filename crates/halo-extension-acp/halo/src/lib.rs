//! The acp extension's placed code. It follows two things on the chain: the turns handed to this
//! computer, each a run of its own beside the others (`run`), and the turns whose person answered or
//! that were taken back. What a turn's stage says decides what is done with it here, however it comes.
mod hosted;
mod mcp;
mod run;
mod said;
mod talk;
#[cfg(test)]
mod tests;

use abi::role::halo::{Event, FollowAsk, Heads};
use acp::{Op, PROGRAM, STOPPING, Stage, TOLD, TURNS};
use halo_queue::{Call, Come};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, all};

const TOLD_OR_TAKEN_BACK: u32 = 1;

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
        if let Some(assigned) = halo_queue::placed_assigned(&ctx, event)? {
            let turns = assigned.each();
            all(turns.map(|(call, come)| turn(&ctx, &node, call, come))).await;
        }
        Ok(())
    }
}

async fn follows(ctx: &Ctx, node: &Vec<u8>) -> Result<(), Error> {
    halo_queue::placed_follow_assigned(ctx, node).await?;
    let ask = FollowAsk {
        id: TOLD_OR_TAKEN_BACK,
        program: ctx.env().program.clone(),
        prefixes: vec![TOLD.key(node), STOPPING.key(node)],
    };
    halo_queue::placed_follow(ctx, &ask).await?;
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::placed_hears(ctx, &lost, &Op::Hear).await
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
