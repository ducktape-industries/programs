//! The workspace extension's placed code: each head claims the routed calls its placement takes; it
//! runs each request made for or claimed by this node here (shell tools as far as the agent reaches,
//! the screen, mouse and keyboard), answering as the node; a load takes up the commands left to it.
mod answer;
mod ask;
mod desktop;
mod files;
mod hosted;
mod runs;
mod search;

use abi::role::halo::{Event, MAX_PAGE, Placement, ProcessAsk, Started};
use contract::{Answer, Call, Calling, Delivery, End, Op, Row, Tool};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

use answer::{Answering, Refused, Whole};
use hosted::Shell;

pub const GONE: &str = "this request's command is not on this computer any more";
pub const REPLACED: &str = "the code that served this request stopped before it answered";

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

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Left {
    Held(Started),
    Cut(String),
}

pub(crate) fn left(held: Result<Option<Started>, Refused>) -> Left {
    match held {
        Ok(Some(started)) => Left::Held(started),
        Ok(None) => Left::Cut(GONE.to_owned()),
        Err(refused) => Left::Cut(refused.error),
    }
}

pub(crate) fn resumes(tool: &Tool) -> Option<bool> {
    match tool {
        Tool::Bash { background, .. } => Some(*background),
        _ => None,
    }
}

async fn routed(
    ctx: &Ctx,
    shell: &Shell,
    tool: Tool,
    beats: bool,
    bound: Vec<u8>,
    kept: runs::Kept,
) -> Result<Outcome, Refused> {
    let whole = match tool {
        Tool::Bash {
            command,
            background,
        } => return runs::bash(ctx, shell, kept, &command, background, beats).await,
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

async fn called(ctx: &Ctx, row: &Row) -> Result<(Shell, Call, Vec<u8>), Refused> {
    let Calling { agent, call, .. } = abi::decode(&row.ask).map_err(|fault| {
        Refused::new(400, format!("the call did not decode: {}", fault.sentence))
    })?;
    let reached = workspace::REACHES.row_of(ctx, &ctx.env().program, &(row.node.clone(), agent));
    let halo = hosted::halo(ctx).await;
    let shell = Shell::of(agent, reached.map_err(Refused::of)?, halo)?;
    let bound = model_wire::unseal::bound(&row.requester, agent, &abi::hex(&row.node));
    Ok((shell, call, bound))
}

async fn handled(ctx: &Ctx, row: Row) -> Result<(), Error> {
    let streamed = !matches!(row.delivery, Delivery::Whole);
    let answering = Answering::new(row.id, streamed);
    let (shell, Call { tool, every }, bound) = match called(ctx, &row).await {
        Ok(called) => called,
        Err(refused) => return answering.whole(ctx, &Whole::refused(&refused)).await,
    };
    let kept = match runs::kept(ctx, &row) {
        Ok(kept) => kept,
        Err(refused) => return answering.whole(ctx, &Whole::refused(&refused)).await,
    };
    match routed(ctx, &shell, tool, streamed & every.is_some(), bound, kept).await {
        Ok(Outcome::Whole(whole)) => answering.whole(ctx, &whole).await,
        Ok(Outcome::Streamed(command)) => {
            runs::streamed(ctx, &shell, answering, row.id, command, every).await
        }
        Ok(Outcome::Shown(shown)) => {
            let answered = answering.whole(ctx, &shown.whole).await;
            let released = desktop::let_go(ctx, shown.bundle).await;
            answered.and(released)
        }
        Err(refused) => answering.whole(ctx, &Whole::refused(&refused)).await,
    }
}

async fn resumed(ctx: &Ctx, row: Row) -> Result<(), Error> {
    let streamed = !matches!(row.delivery, Delivery::Whole);
    let (shell, Call { tool, every }, _) = match called(ctx, &row).await {
        Ok(called) => called,
        Err(refused) => return cut(ctx, row, refused.error).await,
    };
    let Some(background) = resumes(&tool) else {
        return cut(ctx, row, REPLACED.to_owned()).await;
    };
    let name = runs::named(&row);
    let held = hosted::process(ctx, &ProcessAsk::Held { name }).await;
    let started = match left(held) {
        Left::Held(started) => started,
        Left::Cut(why) => return cut(ctx, row, why).await,
    };
    let at = halo_queue::placed_stream_at(ctx, row.id)?;
    let command = started.id;
    let answering = Answering::resumed(ctx, row.id, streamed, at.next, command).await?;
    match (background, streamed & every.is_some()) {
        (true, _) => answering.whole(ctx, &runs::in_background(&started)).await,
        (false, true) => runs::streamed(ctx, &shell, answering, row.id, command, every).await,
        (false, false) => {
            let answered = runs::answered(ctx, &shell, row.id, command).await;
            let whole = answered.unwrap_or_else(|refused| Whole::refused(&refused));
            answering.whole(ctx, &whole).await
        }
    }
}

async fn served(ctx: &Ctx, row: Row, left: bool) -> Result<(), Error> {
    match left {
        true => resumed(ctx, row).await,
        false => handled(ctx, row).await,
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
    let queued = halo_queue::placed_queued(ctx, None, u64::from(MAX_PAGE))?;
    let mut taken = Vec::new();
    for queued in queued {
        let Some(want) = workspace::ROUTED.row_of(ctx, &ctx.env().program, &queued.id)? else {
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
            return halo_queue::placed_follow_assigned(&ctx, &placement.node).await;
        }
        if let Event::Head { .. } = event {
            return claims(&ctx).await;
        }
        let assigned = halo_queue::placed_assigned(&ctx, event)?;
        let Some(assigned) = assigned else {
            return Ok(());
        };
        let cuts = (assigned.refused.into_iter()).map(|(row, why)| cut(&ctx, row, why));
        let mut ran = program::all(cuts).await;
        let left = assigned.left.into_iter().map(|row| (row, true));
        let rows = left.chain(assigned.due.into_iter().map(|row| (row, false)));
        ran.extend(program::all(rows.map(|(row, left)| served(&ctx, row, left))).await);
        first_refusal(ran)
    }
}

#[cfg(test)]
mod tests;
