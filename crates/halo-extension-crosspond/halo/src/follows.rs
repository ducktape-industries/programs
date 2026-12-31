//! What each part of this code's work is read from, followed, so a quiet network starts no run here:
//! rows of crosspond's own and questions to other programs. A follow names the work it decides, and work
//! that ends refused is handed again at each head until it ends well. A link's work ends so only while this
//! network's own next block brings it on, or another run is writing over the link; what waits on the
//! other end ends well, and crosspond moves one of the link's rows as an epoch opens.
//! A link is followed while it is open or its other end is still to be told that it closed. A node bounds
//! both how many follows it holds for a halo and how many prefixes one of them names, and refuses what is
//! past either, so neither may grow with a network's links: they are spread by their number over `SHARES`
//! follows, and the links a share has no room for are heard by `REST` (`Spread`).
use std::collections::{BTreeMap, BTreeSet};

use abi::role::halo::{Event, FollowAsk, MAX_PAGE};
use crosspond::placed;
use crosspond_contract::LinkId;
use followed_trait::{follow, is_of};
use program::awaiting::all;
use program::{Ctx, Error};

use crate::relay::Run;
use crate::{carried, hosted, pairing, relay};

pub(crate) const LINKS: u32 = 1;
pub(crate) const CARRIAGES: u32 = 2;
pub(crate) const NAMED: u32 = 3;
const REST: u32 = 4;
pub(crate) const SOUGHT: u32 = 5;
const FIRST_SHARE: u32 = 16;
const SHARES: u64 = 64;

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
        (SOUGHT, placed::rows_of_sought()),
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

/// The share a link is of, which hears its rows while it has room for them.
pub(crate) fn share_of(link: LinkId) -> u32 {
    FIRST_SHARE + (link % SHARES) as u32
}

/// What the follows of links name. A node takes `MAX_PAGE` prefixes in one, so a share names the rows of its
/// first links up to that many, and `REST` the tables of all links whole, for the links left over.
#[derive(Default)]
struct Spread {
    shares: BTreeMap<u32, BTreeSet<Vec<u8>>>,
    left_over: Vec<LinkId>,
}

impl Spread {
    fn of(live: &[LinkId]) -> Spread {
        let most = usize::try_from(MAX_PAGE).unwrap_or(usize::MAX);
        let mut spread = Spread::default();
        for link in live {
            let share = spread.shares.entry(share_of(*link)).or_default();
            let mut rows = share.clone();
            rows.extend(placed::rows_of_link(*link));
            match rows.len() <= most {
                true => *share = rows,
                false => spread.left_over.push(*link),
            }
        }
        spread
    }
}

pub(crate) async fn links(ctx: &Ctx, live: &[LinkId]) -> Result<(), Error> {
    let Spread { shares, left_over } = Spread::of(live);
    let mut named: Vec<(u32, Vec<Vec<u8>>)> = (shares.into_iter())
        .map(|(id, rows)| (id, rows.into_iter().collect()))
        .collect();
    if !left_over.is_empty() {
        named.push((REST, placed::rows_of_any_link()));
    }
    let crosspond = hosted::crosspond(ctx)?;
    for (id, prefixes) in named {
        let ask = FollowAsk {
            id,
            program: crosspond.clone(),
            prefixes,
        };
        hosted::follow(ctx, &ask).await?;
    }
    Ok(())
}

/// The links a follow's run goes on with. A share takes those of its number that it has no room for too: a
/// closed link that is to be told of again takes a later one's room, and until `REST` is asked for that one
/// the share alone is handed its rows.
pub(crate) fn links_of(follow: u32, live: Vec<LinkId>) -> Vec<LinkId> {
    match follow {
        REST => Spread::of(&live).left_over,
        share => {
            let of_it = live.into_iter().filter(|link| share_of(*link) == share);
            of_it.collect()
        }
    }
}

/// The follow an event is of, the height it was read at and the keys of the rows it hands.
fn handed(event: &Event) -> Option<(u32, u64, Vec<&[u8]>)> {
    let (id, height, rows): (&u32, &u64, Vec<&[u8]>) = match event {
        Event::Seeded {
            id,
            height,
            entries,
            ..
        } => (
            id,
            height,
            entries.iter().map(|(key, _)| &key[..]).collect(),
        ),
        Event::Changed {
            id, height, writes, ..
        }
        | Event::Unanswered {
            id, height, writes, ..
        } => (id, height, writes.iter().map(|(key, _)| &key[..]).collect()),
        Event::Placed { .. }
        | Event::Head { .. }
        | Event::Lane { .. }
        | Event::Unfinished { .. }
        | Event::Cut { .. } => return None,
    };
    Some((*id, *height, rows))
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
    let Some((id, height, rows)) = handed(event) else {
        return Ok(());
    };
    match id {
        LINKS => relay::links(ctx).await,
        CARRIAGES => carried::carry(ctx).await,
        SOUGHT => pairing::find(ctx).await,
        NAMED => {
            let both: [Run; 2] = [Box::pin(carried::speak(ctx)), Box::pin(relay::meet(ctx))];
            all(both).await.into_iter().collect()
        }
        of_links => relay::moved(ctx, of_links, &rows, height).await,
    }
}
