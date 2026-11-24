//! The workspace extension's placed code: on each head the requests made for this node since the last
//! one run here (bash, stop, read, write, edit, grep, glob in the placement's folder) and their
//! answers go back as the node; a load fails what an earlier run may have left half done.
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

pub fn due(rows: Vec<Row>, since: u64, height: u64) -> Vec<Row> {
    rows.into_iter()
        .filter(|row| (since < row.assigned) & (row.assigned <= height))
        .collect()
}

pub fn left(rows: Vec<Row>, loaded: u64) -> Vec<Row> {
    rows.into_iter()
        .filter(|row| row.assigned <= loaded)
        .collect()
}

fn pending(ctx: &Ctx, node: &[u8]) -> Result<Vec<Row>, Error> {
    halo_queue::placed_pending(ctx, contract::PROGRAM, node)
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
        let placement: Placement = hosted::placement(&ctx).await?;
        let loaded = ctx.env().height;
        match event {
            Event::Placed { .. } => {
                let rows = left(pending(&ctx, &placement.node)?, loaded);
                let cuts = rows
                    .into_iter()
                    .map(|row| cut(&ctx, row, RESTARTED.to_owned()));
                first_refusal(program::all(cuts).await)
            }
            Event::Head { height, since } => {
                let rows = due(pending(&ctx, &placement.node)?, since, height);
                first_refusal(program::all(rows.into_iter().map(|row| handled(&ctx, row))).await)
            }
            Event::Unfinished { since, height, why } => {
                let rows = due(pending(&ctx, &placement.node)?, since, height);
                let cuts = rows.into_iter().map(|row| cut(&ctx, row, why.clone()));
                first_refusal(program::all(cuts).await)
            }
            Event::Lane { .. } => Ok(()),
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(WorkspaceHalo);

#[cfg(test)]
mod tests;
