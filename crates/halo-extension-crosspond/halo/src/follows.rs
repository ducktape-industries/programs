//! What each part of this code's work is read from, followed one by one, so a quiet network starts no run
//! here: rows of crosspond's own, each link's apart, and questions to other programs. A follow names the
//! work it decides, and work that ends refused is handed again at each head until it ends well. A link's work ends so only while this
//! network's own next block brings it on, or another run is writing over the link; what waits on the
//! other end ends well, and crosspond moves one of the link's rows as an epoch opens.
use abi::role::halo::{Event, FollowAsk};
use crosspond::placed;
use crosspond_contract::LinkId;
use followed_trait::{follow, is_of};
use program::awaiting::all;
use program::{Ctx, Error, invalid};

use crate::relay::Run;
use crate::{carried, hosted, relay};

pub(crate) const LINKS: u32 = 1;
pub(crate) const CARRIAGES: u32 = 2;
pub(crate) const NAMED: u32 = 3;
pub(crate) const FIRST_LINK: u32 = 16;

/// The questions to other programs, whose numbers never meet those of the rows above: which code runs here,
/// where crosspond does, and where the network's computers meet.
pub(crate) const PROGRAMS: u32 = 1;
pub(crate) const RUNS: u32 = 2;
pub(crate) const COORDINATORS: u32 = 3;

pub(crate) async fn begin(ctx: &Ctx) -> Result<(), Error> {
    let node = hosted::placement(ctx).await?.node;
    let crosspond = hosted::crosspond(ctx)?;
    let own = [
        (LINKS, placed::rows_of_links()),
        (CARRIAGES, placed::rows_of_carriages(&node)),
        (NAMED, placed::rows_of_halos()),
    ];
    for (id, prefixes) in own {
        let ask = FollowAsk {
            id,
            program: crosspond.clone(),
            prefixes,
        };
        hosted::follow(ctx, &ask).await?;
    }
    for question in [PROGRAMS, RUNS, COORDINATORS] {
        asks(ctx, question).await?;
    }
    Ok(())
}

async fn asks(ctx: &Ctx, question: u32) -> Result<(), Error> {
    match question {
        PROGRAMS => {
            let running = programs_role::Query::Roster;
            let asked = follow::<programs_role::Contract>(ctx, question, &running);
            asked.await.map(drop)
        }
        RUNS => {
            let slots = halo_role::Query::Slots {
                program: hosted::crosspond(ctx)?,
                node: None,
                taking: None,
                after: None,
                limit: None,
            };
            let asked = follow::<halo_role::Contract>(ctx, question, &slots);
            asked.await.map(drop)
        }
        _ => {
            let coordinators = halo_role::Query::Coordinators;
            let asked = follow::<halo_role::Contract>(ctx, question, &coordinators);
            asked.await.map(drop)
        }
    }
}

pub(crate) async fn link(ctx: &Ctx, link: LinkId) -> Result<(), Error> {
    let numbered = u32::try_from(link).ok();
    let Some(id) = numbered.and_then(|link| link.checked_add(FIRST_LINK)) else {
        return Err(invalid(format!(
            "link {link} is past what a follow numbers"
        )));
    };
    let ask = FollowAsk {
        id,
        program: hosted::crosspond(ctx)?,
        prefixes: placed::rows_of_link(link),
    };
    hosted::follow(ctx, &ask).await
}

pub(crate) async fn moved(ctx: &Ctx, event: &Event) -> Result<(), Error> {
    let mut questions = [PROGRAMS, RUNS, COORDINATORS].into_iter();
    if let Some(question) = questions.find(|question| is_of(event, *question)) {
        asks(ctx, question).await?;
        return match question {
            PROGRAMS => carried::speak(ctx).await,
            _ => relay::meet(ctx).await,
        };
    }
    let (Event::Seeded { id, height, .. }
    | Event::Changed { id, height, .. }
    | Event::Unanswered { id, height, .. }) = event
    else {
        return Ok(());
    };
    match *id {
        LINKS => relay::links(ctx).await,
        CARRIAGES => carried::carry(ctx).await,
        NAMED => {
            let both: [Run; 2] = [Box::pin(carried::speak(ctx)), Box::pin(relay::meet(ctx))];
            all(both).await.into_iter().collect()
        }
        id => match id.checked_sub(FIRST_LINK) {
            Some(link) => relay::link(ctx, link.into(), *height).await,
            None => Ok(()),
        },
    }
}
