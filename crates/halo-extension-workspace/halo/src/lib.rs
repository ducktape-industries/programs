//! The workspace extension's placed code: it follows the requests made for this node and runs each
//! new one here (bash, stop, read, write, edit, grep, glob in the placement's folder), its answers
//! going back as the node; a load fails what an earlier run may have left half done.
mod answer;
mod files;
mod hosted;
mod runs;
mod search;

use abi::role::halo::{Event, Placement};
use contract::{Answer, Call, Delivery, End, Op, Row, Tool};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

use answer::{Answering, Refused, Whole};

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
}

async fn routed(ctx: &Ctx, tool: Tool, beats: bool) -> Result<Outcome, Refused> {
    let whole = match tool {
        Tool::Bash {
            command,
            background,
        } => return runs::bash(ctx, &command, background, beats).await,
        Tool::Stop { id } => runs::stop(ctx, id).await?,
        Tool::Read {
            path,
            offset,
            limit,
            pages,
        } => files::read(ctx, path, offset, limit, pages).await?,
        Tool::Write { path, content } => files::write(ctx, path, content).await?,
        Tool::Edit {
            path,
            old,
            new,
            all,
        } => files::edit(ctx, path, &old, &new, all.unwrap_or(false)).await?,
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
            search::grep(ctx, asked).await?
        }
        Tool::Glob { pattern, path } => search::glob(ctx, pattern, path).await?,
    };
    Ok(Outcome::Whole(whole))
}

async fn handled(ctx: &Ctx, row: Row) -> Result<(), Error> {
    let streamed = !matches!(row.delivery, Delivery::Whole);
    let answering = Answering::new(row.id, streamed);
    let Call { tool, every } = match abi::decode(&row.ask) {
        Ok(call) => call,
        Err(fault) => {
            let why = format!("the call did not decode: {}", fault.sentence);
            return answering
                .whole(ctx, &Whole::refused(&Refused::new(400, why)))
                .await;
        }
    };
    match routed(ctx, tool, streamed & every.is_some()).await {
        Ok(Outcome::Whole(whole)) => answering.whole(ctx, &whole).await,
        Ok(Outcome::Streamed(command)) => runs::streamed(ctx, answering, command, every).await,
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

impl Awaiting for WorkspaceHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        if let Event::Placed { .. } | Event::Unfinished { .. } = event {
            let placement: Placement = hosted::placement(&ctx).await?;
            return halo_queue::placed_follow_assigned(&ctx, contract::PROGRAM, &placement.node)
                .await;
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
program::export_awaiting!(WorkspaceHalo);

#[cfg(test)]
mod tests;
