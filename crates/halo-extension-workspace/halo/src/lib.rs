//! The workspace extension's placed code: it claims each routed call its placement takes as it
//! queues, and all still waiting when its terms move, runs each request its node is handed (shell
//! tools as far as the agent reaches, screen, mouse, keyboard), and stops what the chain says to.
mod answer;
mod ask;
mod desktop;
mod files;
mod hosted;
mod in_answer;
mod long;
mod named;
mod picture;
mod runs;
mod search;

use abi::role::halo::{Capability, Event, FollowAsk, Heads, Placement, ProcessAsk, Started};
use contract::{Answer, Calling, End, Op, Tool, Want};
use halo_queue::{Come, Queued};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};

use answer::{Answering, Refused, Whole};
use hosted::Shell;
use named::LettingGo;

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

struct Called {
    agent: u64,
    shell: Shell,
    tool: Tool,
    bound: Vec<u8>,
}

async fn routed(
    ctx: &Ctx,
    called: Called,
    kept: runs::Kept,
    answering: Answering,
) -> Result<(), Error> {
    let Called {
        agent,
        shell,
        tool,
        bound,
    } = called;
    let shell = &shell;
    let answered = match tool {
        Tool::Bash {
            command,
            background,
        } => {
            return match runs::bash(ctx, shell, kept, &command, background).await {
                Ok(command) => waited(ctx, shell, &command, background, answering).await,
                Err(refused) => answering.whole(ctx, &Whole::refused(&refused)).await,
            };
        }
        Tool::Stop { id } => runs::stop(ctx, &kept.node, id, agent).await,
        Tool::Read {
            path,
            offset,
            limit,
            pages,
        } => {
            let read = files::read(ctx, shell, kept.call, path, (offset, limit), pages).await;
            match (answering.streams(), read) {
                (false, Ok(read)) if read.is_picture() => {
                    let picture = picture::named(ctx, read).await;
                    return named::answered(ctx, answering, picture).await;
                }
                (true, Ok(read)) if read.is_picture() => {
                    let why =
                        "a picture is answered whole: read it with a call that does not stream";
                    Err(Refused::new(400, why))
                }
                (_, read) => read,
            }
        }
        Tool::Write { path, content } => files::write(ctx, shell, path, content).await,
        Tool::Edit {
            path,
            old,
            new,
            all,
        } => {
            let edit = files::Edit {
                old: &old,
                new: &new,
                all: all.unwrap_or(false),
            };
            files::edit(ctx, shell, path, &edit).await
        }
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
            search::grep(ctx, shell, kept.call, asked).await
        }
        Tool::Glob { pattern, path } => search::glob(ctx, shell, kept.call, pattern, path).await,
        Tool::Screenshot { longest } => {
            let shot = desktop::screenshot(ctx, longest, bound).await;
            return named::answered(ctx, answering, shot).await;
        }
        tool @ (Tool::Move { .. }
        | Tool::Click { .. }
        | Tool::Drag { .. }
        | Tool::Scroll { .. }
        | Tool::Type { .. }
        | Tool::Key { .. }) => desktop::input(ctx, tool).await,
    };
    let whole = answered.unwrap_or_else(|refused| Whole::refused(&refused));
    answering.whole(ctx, &whole).await
}

async fn waited(
    ctx: &Ctx,
    shell: &Shell,
    command: &runs::Command,
    background: bool,
    mut answering: Answering,
) -> Result<(), Error> {
    if background {
        answering.noted_first(ctx, runs::begun(command)).await?;
    }
    let mut letting_go = LettingGo::none_yet(ctx);
    let ran = runs::answered(ctx, shell, command, &mut letting_go).await;
    let whole = ran.unwrap_or_else(|refused| Whole::refused(&refused));
    let answered = answering.whole(ctx, &whole).await;
    let let_go = letting_go.over().await;
    answered.and(let_go)
}

async fn called(ctx: &Ctx, row: &halo_queue::Call) -> Result<Called, Refused> {
    let Calling { agent, call } = abi::decode(&row.ask).map_err(|fault| {
        Refused::new(400, format!("the call did not decode: {}", fault.sentence))
    })?;
    let reach = workspace::placed_reach(ctx, row.id, &row.node, agent).map_err(Refused::of)?;
    let shell = Shell::of(agent, Some(reach));
    let bound = model_wire::unseal::bound(&row.requester, agent, &abi::hex(&row.node));
    Ok(Called {
        agent,
        shell,
        tool: call.tool,
        bound,
    })
}

pub(crate) fn untaken(
    terms: &halo_queue::Terms,
    grants: &[Capability],
    want: &Want,
    row: &halo_queue::Call,
) -> Option<Refused> {
    let calling: Calling = abi::decode(&row.ask).ok()?;
    if workspace::takes(terms, grants, want, &calling) {
        return None;
    }
    let why = workspace::not_taken(&row.node, row.id, want, &calling);
    Some(Refused::new(403, why))
}

async fn still_taken(ctx: &Ctx, row: &halo_queue::Call) -> Result<(), Refused> {
    let want = workspace::ROUTED.row_of(ctx, &ctx.env().program, &row.id);
    let Some(want) = want.map_err(Refused::of)? else {
        return Ok(());
    };
    let placement: Placement = hosted::placement(ctx).await.map_err(Refused::of)?;
    let terms = halo_queue::placed_terms(ctx, placement.id).map_err(Refused::of)?;
    untaken(&terms, &placement.grants, &want, row).map_or(Ok(()), Err)
}

async fn taken_up(ctx: &Ctx, row: halo_queue::Call, come: Come) -> Result<(), Error> {
    match come {
        Come::Due => handled(ctx, row).await,
        Come::Left => resumed(ctx, row, None).await,
        Come::Refused(why) => resumed(ctx, row, Some(why)).await,
    }
}

async fn handled(ctx: &Ctx, row: halo_queue::Call) -> Result<(), Error> {
    let withdrawn = halo_queue::placed_call(ctx, row.id)?.is_none();
    if withdrawn {
        return Ok(());
    }
    let streamed = !row.delivery.whole();
    let answering = Answering::new(row.id, streamed);
    if let Err(refused) = still_taken(ctx, &row).await {
        return answering.whole(ctx, &Whole::refused(&refused)).await;
    }
    let called = match called(ctx, &row).await {
        Ok(called) => called,
        Err(refused) => return answering.whole(ctx, &Whole::refused(&refused)).await,
    };
    let kept = match runs::kept(ctx, &row) {
        Ok(kept) => kept,
        Err(refused) => return answering.whole(ctx, &Whole::refused(&refused)).await,
    };
    routed(ctx, called, kept, answering).await
}

async fn resumed(ctx: &Ctx, row: halo_queue::Call, refused: Option<String>) -> Result<(), Error> {
    let streamed = !row.delivery.whole();
    let Called { shell, tool, .. } = match called(ctx, &row).await {
        Ok(called) => called,
        Err(refused) => return cut(ctx, row, refused.error).await,
    };
    let Some(background) = resumes(&tool) else {
        return cut(ctx, row, refused.unwrap_or_else(|| REPLACED.to_owned())).await;
    };
    let name = runs::named(&row);
    let held = hosted::process(ctx, &ProcessAsk::Held { name }).await;
    let started = match left(held) {
        Left::Held(started) => started,
        Left::Cut(why) => return cut(ctx, row, refused.unwrap_or(why)).await,
    };
    let at = halo_queue::placed_stream_at(ctx, row.id)?;
    let answering = Answering::resumed(row.id, streamed, at.next);
    let command = runs::Command {
        call: row.id,
        requester: row.requester,
        node: row.node,
        started,
    };
    waited(ctx, &shell, &command, background, answering).await
}

async fn cut(ctx: &Ctx, row: halo_queue::Call, reason: String) -> Result<(), Error> {
    let op = match row.delivery.whole() {
        true => Op::Answer {
            id: row.id,
            answer: Answer::Failed(reason),
        },
        false => Op::End {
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

fn claimable(ctx: &Ctx, event: &Event) -> Result<Vec<Queued>, Error> {
    match halo_queue::terms_read(event) {
        true => halo_queue::placed_queued(ctx),
        false => halo_queue::placed_queued_in(ctx, event, CLAIMS_FOLLOWED),
    }
}

async fn claims(ctx: &Ctx, event: &Event) -> Result<(), Error> {
    let queued = claimable(ctx, event)?;
    if queued.is_empty() {
        return Ok(());
    }
    let placement: Placement = hosted::placement(ctx).await?;
    let terms = halo_queue::placed_terms(ctx, placement.id)?;
    let mut taken = Vec::new();
    for queued in queued {
        let Some(want) = workspace::ROUTED.row_of(ctx, &ctx.env().program, &queued.id)? else {
            continue;
        };
        let Ok(calling) = abi::decode::<Calling>(&queued.ask) else {
            continue;
        };
        if workspace::takes(&terms, &placement.grants, &want, &calling) {
            taken.push(claim(ctx, queued.id));
        }
    }
    first_refusal(program::all(taken).await)
}

async fn claim(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let landed = hosted::land(ctx, &Op::Claim { id }).await;
    match halo_queue::placed_waiting(ctx, id)? {
        Some(_) => landed.map(drop),
        None => Ok(()),
    }
}

const CLAIMS_FOLLOWED: u32 = 3;

pub(crate) fn claims_followed(program: &str) -> FollowAsk {
    FollowAsk {
        id: CLAIMS_FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![halo_queue::queued_rows()],
    }
}

async fn followed(ctx: &Ctx) -> Result<(), Error> {
    let Placement { id, node, .. } = hosted::placement(ctx).await?;
    let program = &ctx.env().program;
    halo_queue::placed_follow_assigned(ctx, &node).await?;
    halo_queue::placed_follow(ctx, &runs::followed(program, &node)).await?;
    halo_queue::placed_follow_terms(ctx, id).await?;
    halo_queue::placed_follow(ctx, &claims_followed(program)).await?;
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::placed_hears(ctx, &lost, &Op::Hear).await
}

fn claims_moved(event: &Event) -> bool {
    halo_queue::terms_read(event) || halo_queue::followed_read(event, CLAIMS_FOLLOWED)
}

impl Placed for WorkspaceHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for WorkspaceHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        if let Event::Placed { .. } = event {
            desktop::let_go_every(&ctx).await?;
        }
        if let Event::Placed { .. } | Event::Unfinished { .. } = event {
            return followed(&ctx).await;
        }
        if claims_moved(&event) {
            return claims(&ctx, &event).await;
        }
        if let Some(stopping) = runs::stopping(&event)? {
            let node = hosted::placement(&ctx).await?.node;
            let stopped = (stopping.into_iter()).map(|command| runs::stopped(&ctx, &node, command));
            return first_refusal(program::all(stopped).await);
        }
        let assigned = halo_queue::placed_assigned(&ctx, event)?;
        let Some(assigned) = assigned else {
            return Ok(());
        };
        let taken_up = assigned.each().map(|(row, come)| taken_up(&ctx, row, come));
        first_refusal(program::all(taken_up).await)
    }
}

#[cfg(test)]
mod tests;
