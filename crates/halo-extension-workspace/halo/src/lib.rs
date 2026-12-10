//! The workspace extension's placed code: each head claims the routed calls its placement takes; it
//! runs each request made for or claimed by this node here (shell tools as far as the agent reaches,
//! the screen, mouse and keyboard), answering as the node; a load fails what a run left half done.
mod answer;
mod desktop;
mod files;
mod hosted;
mod runs;
mod search;

use abi::role::halo::{Event, MAX_PAGE, Placement};
use contract::{Answer, Call, Calling, Delivery, End, Op, Row, Tool};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

use answer::{Answering, Refused, Whole};
use hosted::Shell;

pub const RESTARTED: &str = "the halo restarted while this request ran";

pub struct WorkspaceHalo;

impl Program for WorkspaceHalo {
    const NAME: &'static str = contract::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

pub(crate) enum Outcome {
    Whole(Whole),
    Streamed(u64),
    Shown(desktop::Shown),
}

async fn routed(
    ctx: &Ctx,
    shell: &Shell,
    tool: Tool,
    beats: bool,
    bound: Vec<u8>,
) -> Result<Outcome, Refused> {
    let whole = match tool {
        Tool::Bash {
            command,
            background,
        } => return runs::bash(ctx, shell, &command, background, beats).await,
        Tool::Stop { id } => runs::stop(ctx, shell, id).await?,
        Tool::Read {
            path,
            offset,
            limit,
            pages,
        } => files::read(ctx, shell, path, offset, limit, pages).await?,
        Tool::Write { path, content } => files::write(ctx, shell, path, content).await?,
        Tool::Edit {
            path,
            old,
            new,
            all,
        } => files::edit(ctx, shell, path, &old, &new, all.unwrap_or(false)).await?,
        Tool::Grep {
            pattern,
            path,
            glob,
            ignore_case,
            output_mode,
            before,
            after,
            context,
            multiline,
        } => {
            let asked = search::Grep {
                pattern,
                path,
                glob,
                ignore_case: ignore_case.unwrap_or(false),
                output_mode,
                before,
                after,
                context,
                multiline: multiline.unwrap_or(false),
            };
            search::grep(ctx, shell, asked).await?
        }
        Tool::Glob { pattern, path } => search::glob(ctx, shell, pattern, path).await?,
        Tool::Screenshot { longest } => {
            return Ok(Outcome::Shown(
                desktop::screenshot(ctx, longest, bound).await?,
            ));
        }
        tool @ (Tool::Move { .. }
        | Tool::Click { .. }
        | Tool::Drag { .. }
        | Tool::Scroll { .. }
        | Tool::Type { .. }
        | Tool::Key { .. }) => desktop::input(ctx, tool).await?,
    };
    Ok(Outcome::Whole(whole))
}

async fn handled(ctx: &Ctx, row: Row) -> Result<(), Error> {
    let streamed = !matches!(row.delivery, Delivery::Whole);
    let answering = Answering::new(row.id, streamed);
    let Calling {
        agent,
        call: Call { tool, every },
        ..
    } = match abi::decode(&row.ask) {
        Ok(call) => call,
        Err(fault) => {
            let why = format!("the call did not decode: {}", fault.sentence);
            return answering
                .whole(ctx, &Whole::refused(&Refused::new(400, why)))
                .await;
        }
    };
    let reached = workspace::REACHES.row_of(ctx, contract::PROGRAM, &(row.node.clone(), agent));
    let reach = match reached {
        Ok(reach) => reach,
        Err(error) => {
            return answering
                .whole(ctx, &Whole::refused(&Refused::of(error)))
                .await;
        }
    };
    let shell = Shell::of(agent, reach);
    let bound = model_wire::unseal::bound(&row.requester, agent, &abi::hex(&row.node));
    match routed(ctx, &shell, tool, streamed & every.is_some(), bound).await {
        Ok(Outcome::Whole(whole)) => answering.whole(ctx, &whole).await,
        Ok(Outcome::Streamed(command)) => {
            runs::streamed(ctx, &shell, answering, command, every).await
        }
        Ok(Outcome::Shown(shown)) => {
            let answered = answering.whole(ctx, &shown.whole).await;
            let released = desktop::let_go(ctx, shown.bundle).await;
            answered.and(released)
        }
        Err(refused) => answering.whole(ctx, &Whole::refused(&refused)).await,
    }
}

async fn cut(ctx: &Ctx, row: Row, reason: String) -> Result<(), Error> {
    let op = match row.delivery {
        Delivery::Whole => Op::Answer {
            id: row.id,
            answer: Answer::Failed(reason),
        },
        _ => Op::End {
            id: row.id,
            events: 0,
            end: End::Cut(reason),
        },
    };
    hosted::submit(ctx, &op).await
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

async fn claims(ctx: &Ctx) -> Result<(), Error> {
    let placement: Placement = hosted::placement(ctx).await?;
    let terms = halo_queue::placed_terms(ctx, placement.id)?;
    let queued = halo_queue::placed_queued(ctx, contract::PROGRAM, None, u64::from(MAX_PAGE))?;
    let mut taken = Vec::new();
    for queued in queued {
        let Some(want) = workspace::ROUTED.row_of(ctx, contract::PROGRAM, &queued.id)? else {
            continue;
        };
        let Ok(calling) = abi::decode::<Calling>(&queued.ask) else {
            continue;
        };
        if workspace::takes(&terms, &placement.grants, &want, &calling) {
            taken.push(Op::Claim { id: queued.id });
        }
    }
    first_refusal(program::all(taken.iter().map(|claim| hosted::submit(ctx, claim))).await)
}

impl Awaiting for WorkspaceHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        if let Event::Placed { .. } = event {
            desktop::let_go_every(&ctx).await?;
        }
        if let Event::Placed { .. } | Event::Unfinished { .. } = event {
            let placement: Placement = hosted::placement(&ctx).await?;
            return halo_queue::placed_follow_assigned(&ctx, contract::PROGRAM, &placement.node)
                .await;
        }
        if let Event::Head { .. } = event {
            return claims(&ctx).await;
        }
        let assigned = halo_queue::placed_assigned(&ctx, contract::PROGRAM, event)?;
        let Some(mut assigned) = assigned else {
            return Ok(());
        };
        let cuts = (assigned.lost(RESTARTED).into_iter()).map(|(row, why)| cut(&ctx, row, why));
        let mut ran = program::all(cuts).await;
        ran.extend(program::all(assigned.due.into_iter().map(|row| handled(&ctx, row))).await);
        first_refusal(ran)
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(workspace::Workspace);
#[cfg(feature = "program")]
program::export_halo!(WorkspaceHalo);

#[cfg(test)]
mod tests;
