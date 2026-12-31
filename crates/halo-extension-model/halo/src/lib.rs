//! The model extension's placed code: it answers the calls model assigns to this node as its accounts
//! (one a restart left is lost, one whose run broke fails with why), takes added accounts, renews
//! grants, names a login to its registrant and makes a signed-in account. A call whose words stand
//! encrypted it answers by what an app of the person's told it of their talk (`talking`, `holding`).
mod accounts;
mod adapting;
mod answer;
mod files;
mod hearing;
mod holding;
mod hosted;
mod kept;
mod login;
mod lookups;
mod named;
mod reply;
mod sealing;
mod sending;
mod sign_in;
mod speaking;
mod taking;
mod talking;
mod usage;
mod whom;
mod words;

use abi::role::halo::{Arrived, Event, Heads, Seeding};
use contract::{Ask, Call};
use halo_queue::Assigned;
use program::log::Text;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, log};

use holding::Without;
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
    takes(ctx, &row, &ask);
    let body = answer::parts(ctx, &ask).await;
    let answered = answer::answer(ctx, &row, (&ask, body), &mut replying).await;
    ended(ctx, &row, &mut replying, answered).await
}

fn takes(ctx: &Ctx, row: &Call, ask: &Ask) {
    let (provider, account) = (Text(&ask.provider), Text(&ask.account));
    log!(
        ctx,
        "takes a call",
        call = row.id,
        provider = provider,
        account = account
    );
}

/// Tells why an answer broke off, but not of a call that ended meanwhile: the halo let the provider's
/// answer go then, and nobody is left to tell.
async fn ended(
    ctx: &Ctx,
    row: &Call,
    replying: &mut Replying,
    answered: Result<(), Error>,
) -> Result<(), Error> {
    match answered {
        Ok(()) => {
            log!(ctx, "is done with the call", call = row.id);
            Ok(())
        }
        Err(_) if !halo_queue::placed_still_mine(ctx, row.id, row.assigned)? => {
            log!(ctx, "the network ended the call", call = row.id);
            Ok(())
        }
        Err(error) => {
            log!(
                ctx,
                "the call failed",
                call = row.id,
                code = Text(&error.code)
            );
            replying.failed(ctx, error.message).await
        }
    }
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

async fn opened(ctx: &Ctx) -> Result<(), Error> {
    let lanes = contract::lanes(&ctx.env().program);
    halo_role::placed_opens(ctx, &lanes, &contract::Op::OpenLanes).await
}

// the key that opened screenshots, which each computer that answered models kept: nothing opens with it
async fn opener_forgotten(ctx: &Ctx) -> Result<(), Error> {
    match hosted::keeps_secrets(&hosted::placement(ctx).await?) {
        true => hosted::forget(ctx, "opener").await,
        false => Ok(()),
    }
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
    let told = holding::following(&ctx.env().program, &placement.node);
    halo_queue::placed_follow(ctx, &told).await?;
    whom::followed(ctx, &placement.node).await
}

/// Whether the words of `row` stand encrypted, so that the run which has those of its talk answers it, and
/// ends it (`holding`).
fn is_of_a_talk(row: &Call) -> bool {
    let ask = abi::decode::<Ask>(&row.ask);
    ask.is_ok_and(|ask| ask.own.0.is_some())
}

pub(crate) fn named_to(node: &[u8], mut assigned: Assigned) -> Assigned {
    let is_for_here = |row: &Call| (row.node == node) & !is_of_a_talk(row);
    assigned.due.retain(is_for_here);
    assigned.left.retain(is_for_here);
    assigned.refused.retain(|(row, _)| is_for_here(row));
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
                let forgotten = opener_forgotten(&ctx).await;
                opened.and(forgotten).and(taken_up(&ctx).await)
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
            Event::Seeded {
                id: holding::FOLLOWED,
                entries,
                after,
                ..
            } => match after {
                Seeding::Load => {
                    let rows = entries.into_iter().map(|(key, _)| key);
                    holding::found(&ctx, rows.collect()).await
                }
                Seeding::Cut => {
                    let rows = entries.into_iter().map(|(key, value)| (key, Some(value)));
                    holding::told(&ctx, rows.collect(), Without::HeldAlready).await
                }
            },
            Event::Changed {
                id: holding::FOLLOWED,
                writes,
                ..
            } => holding::told(&ctx, writes, Without::Lost).await,
            Event::Unanswered {
                id: holding::FOLLOWED,
                writes,
                why,
                ..
            } => holding::told(&ctx, writes, Without::Broke(why)).await,
            Event::Lane {
                lane,
                arrived: Arrived::Opened { stream, .. },
            } if lane == contract::login::lane(&ctx.env().program) => {
                let placement = hosted::placement(&ctx).await?;
                login::asked(&ctx, &placement.node, stream).await
            }
            Event::Lane {
                lane,
                arrived: Arrived::Opened { stream, .. },
            } if lane == contract::sign_in::lane(&ctx.env().program) => {
                let placement = hosted::placement(&ctx).await?;
                sign_in::asked(&ctx, &placement.node, stream).await
            }
            Event::Lane {
                lane,
                arrived: Arrived::Opened { stream, .. },
            } if lane == contract::feed::lane(&ctx.env().program) => {
                let placement = hosted::placement(&ctx).await?;
                hearing::asked(&ctx, &placement.node, stream).await
            }
            Event::Lane {
                lane,
                arrived: Arrived::Opened { stream, .. },
            } if lane == contract::talk::lane(&ctx.env().program) => {
                let placement = hosted::placement(&ctx).await?;
                talking::asked(&ctx, &placement, stream).await
            }
            event if followed_trait::is_of(&event, whom::FOLLOWED) => whom::changed(&ctx).await,
            event => match halo_queue::placed_assigned(&ctx, event)? {
                Some(assigned) => answered(&ctx, assigned).await,
                None => Ok(()),
            },
        }
    }
}

#[cfg(test)]
mod adapters_here;
#[cfg(test)]
mod answering_tests;
#[cfg(test)]
mod tests;
