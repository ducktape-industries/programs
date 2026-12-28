//! The model extension's placed code: it answers the calls model assigns to this node as its accounts
//! (one a restart left is lost, one whose run broke fails with why), takes added accounts, renews
//! grants, opens and finishes sign-ins, names a login to its owner, keeps the opener secret; and
//! does the work handed to an Antigravity account in that account's own folder.
mod accounts;
mod answer;
mod antigravity;
mod hearing;
mod hosted;
mod kept;
mod login;
mod named;
mod opening;
mod reply;
mod sealed;
mod sign_in;
mod speaking;
mod taking;
mod usage;

use abi::role::halo::{Arrived, Event, Heads};
use contract::{Ask, Call, handed};
use halo_queue::Assigned;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};

use reply::Replying;

pub const RESTARTED: &str = "the halo restarted while this call was answered";

pub struct ModelHalo;

impl Program for ModelHalo {
    const NAME: &'static str = contract::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn replying(ctx: &Ctx, row: &Call) -> Result<Option<Replying>, Error> {
    let assigned = model::ASSIGNMENTS.row_of(ctx, &ctx.env().program, &row.id)?;
    let streamed = !row.delivery.whole();
    Ok(assigned
        .and_then(model::AttemptState::active)
        .map(|assignment| Replying::new(assignment.attempt, streamed)))
}

fn no_attempt(row: &Call) -> Error {
    program::wrong_state(format!(
        "call {} names no attempt this node may answer by",
        row.id
    ))
}

async fn ended_lost(ctx: &Ctx, row: &Call, why: String) -> Result<(), Error> {
    match replying(ctx, row)? {
        Some(mut delivery) => delivery.lost(ctx, why).await,
        None => Err(no_attempt(row)),
    }
}

async fn ended_broken(ctx: &Ctx, row: &Call, why: String) -> Result<(), Error> {
    match replying(ctx, row)? {
        Some(mut delivery) => delivery.broke(ctx, why).await,
        None => Err(no_attempt(row)),
    }
}

async fn handled(ctx: &Ctx, row: Call) -> Result<(), Error> {
    let Some(mut replying) = replying(ctx, &row)? else {
        return Err(no_attempt(&row));
    };
    let ask: Ask = match abi::decode(&row.ask) {
        Ok(ask) => ask,
        Err(fault) => {
            let why = format!("the call did not decode: {}", fault.sentence);
            return replying.failed(ctx, why).await;
        }
    };
    if ask.provider == handed::PROVIDER {
        return antigravity::work(ctx, &replying).await;
    }
    match answer::answer(ctx, &row.requester, &ask, &mut replying).await {
        Ok(()) => Ok(()),
        Err(error) => replying.failed(ctx, error.message).await,
    }
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

async fn opened(ctx: &Ctx) -> Result<(), Error> {
    let lanes = [contract::feed::lane(&ctx.env().program)];
    halo_contract::placed_opens(ctx, &lanes, &contract::Op::OpenLanes).await
}

async fn taken_up(ctx: &Ctx) -> Result<(), Error> {
    followed(ctx).await?;
    let renewal = accounts::renew(ctx).await;
    accounts::announced(ctx, &renewal).await?;
    renewal.failed.map_or(Ok(()), Err)
}

async fn followed(ctx: &Ctx) -> Result<(), Error> {
    let placement = hosted::placement(ctx).await?;
    halo_queue::placed_follow_assigned(ctx, &placement.node).await?;
    halo_queue::placed_follow(ctx, &taking::following(&ctx.env().program, &placement.node)).await?;
    halo_queue::placed_follow(ctx, &usage::following(&ctx.env().program, &placement.node)).await?;
    halo_queue::placed_follow(ctx, &opening::following(&ctx.env().program)).await?;
    halo_queue::placed_follow(ctx, &antigravity::following(&ctx.env().program)).await?;
    halo_queue::placed_follow(ctx, &antigravity::leaving(&ctx.env().program)).await?;
    let sign_ins = sign_in::following(&ctx.env().program, &placement.node);
    halo_queue::placed_follow(ctx, &sign_ins).await?;
    halo_queue::placed_follow(ctx, &login::following(&ctx.env().program, &placement.node)).await?;
    let lost = contract::Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::placed_hears(ctx, &lost, &contract::Op::Hear).await
}

pub(crate) fn named_to(node: &[u8], mut assigned: Assigned) -> Assigned {
    assigned.due.retain(|row| row.node == node);
    assigned.left.retain(|row| row.node == node);
    assigned.refused.retain(|(row, _)| row.node == node);
    assigned
}

async fn answered(ctx: &Ctx, assigned: Assigned) -> Result<(), Error> {
    let placement = hosted::placement(ctx).await?;
    let here = named_to(&placement.node, assigned);
    let left = here.left.iter();
    let lost = program::all(left.map(|row| ended_lost(ctx, row, RESTARTED.to_owned()))).await;
    let broken = here.refused.iter();
    let broken = broken.map(|(row, why)| ended_broken(ctx, row, why.clone()));
    let broken = program::all(broken).await;
    let ran = program::all(here.due.into_iter().map(|row| handled(ctx, row))).await;
    first_refusal([lost, broken, ran].concat())
}

impl Placed for ModelHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for ModelHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } => {
                let opened = opened(&ctx).await;
                opened.and(taken_up(&ctx).await)
            }
            Event::Unfinished { .. } => taken_up(&ctx).await,
            Event::Seeded {
                id: taking::FOLLOWED,
                entries,
                ..
            } => {
                let placement = hosted::placement(&ctx).await?;
                let rows = entries.into_iter().map(|(key, value)| (key, Some(value)));
                taking::taken(&ctx, &placement.node, &rows.collect::<Vec<_>>()).await
            }
            Event::Changed {
                id: taking::FOLLOWED,
                writes,
                ..
            } => {
                let placement = hosted::placement(&ctx).await?;
                taking::taken(&ctx, &placement.node, &writes).await
            }
            Event::Unanswered {
                id: taking::FOLLOWED,
                writes,
                height,
                why,
                ..
            } => {
                let placement = hosted::placement(&ctx).await?;
                taking::unanswered(&ctx, &placement.node, height, &writes, why).await
            }
            Event::Seeded {
                id: opening::FOLLOWED,
                ..
            }
            | Event::Changed {
                id: opening::FOLLOWED,
                ..
            }
            | Event::Unanswered {
                id: opening::FOLLOWED,
                ..
            } => {
                let placement = hosted::placement(&ctx).await?;
                opening::given(&ctx, &placement.node).await
            }
            event @ (Event::Seeded {
                id: antigravity::FOLLOWED,
                ..
            }
            | Event::Changed {
                id: antigravity::FOLLOWED,
                ..
            }
            | Event::Unanswered {
                id: antigravity::FOLLOWED,
                ..
            }) => antigravity::stopped(&ctx, &event).await,
            Event::Seeded {
                id: antigravity::LEAVING,
                ..
            }
            | Event::Changed {
                id: antigravity::LEAVING,
                ..
            }
            | Event::Unanswered {
                id: antigravity::LEAVING,
                ..
            } => antigravity::left(&ctx).await,
            Event::Changed {
                id: usage::FOLLOWED,
                writes,
                ..
            } => usage::changed(&ctx, writes, None).await,
            Event::Unanswered {
                id: usage::FOLLOWED,
                writes,
                why,
                ..
            } => usage::changed(&ctx, writes, Some(why)).await,
            Event::Seeded {
                id: usage::FOLLOWED,
                entries,
                ..
            } => usage::read(&ctx, entries, None).await,
            event @ (Event::Seeded {
                id: sign_in::FOLLOWED,
                ..
            }
            | Event::Changed {
                id: sign_in::FOLLOWED,
                ..
            }
            | Event::Unanswered {
                id: sign_in::FOLLOWED,
                ..
            }) => {
                let placement = hosted::placement(&ctx).await?;
                sign_in::followed(&ctx, &placement.node, &event).await
            }
            event @ (Event::Seeded {
                id: login::FOLLOWED,
                ..
            }
            | Event::Changed {
                id: login::FOLLOWED,
                ..
            }
            | Event::Unanswered {
                id: login::FOLLOWED,
                ..
            }) => {
                let placement = hosted::placement(&ctx).await?;
                login::followed(&ctx, &placement.node, &event).await
            }
            Event::Lane {
                lane,
                arrived: Arrived::Opened { stream, .. },
            } if lane == contract::feed::lane(&ctx.env().program) => {
                let placement = hosted::placement(&ctx).await?;
                hearing::asked(&ctx, &placement.node, stream).await
            }
            event => match halo_queue::placed_assigned(&ctx, event)? {
                Some(assigned) => answered(&ctx, assigned).await,
                None => Ok(()),
            },
        }
    }
}

#[cfg(test)]
mod answering_tests;
#[cfg(test)]
mod tests;
