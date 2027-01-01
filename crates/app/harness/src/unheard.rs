//! What an agent is to hear and nobody tells it twice: taken down for whoever brings it, then heard
//! in a run of its own (`Op::HearKept`), once the files that hearing reads are here
//! (`Op::HearOnceRead`). An update that cuts that wait off leaves it to the new code (`cut_off.rs`).
use std::collections::BTreeSet;

use ::program::{Ctx, Error, ExecCtx, QueryCtx, Reply, all};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::AccountNumber;
use messaging_trait::{Posted, Resource};
use notifier_trait::Change;
use store::Map;

use crate::left_to_listeners::Left;
use crate::posted::{Passed, Statuses};
use crate::{Op, copies};

/// The block it was kept at and its place among those kept there.
type At = (u64, u64);

pub(crate) const UNHEARD: Map<At, Unheard> = Map::new("unheard/");

/// What was taken down, by what it tells.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Unheard {
    Change(Box<Change>),
    Post(Box<Passed>),
    Given {
        resource: Resource,
        agent: AccountNumber,
        by: AccountNumber,
    },
    Rest {
        thread: u64,
    },
    Over {
        resource: Resource,
    },
    Statuses(Box<Statuses>),
    Left(Box<Left>),
    /// A post in a room that the settings of an agent name and it listens in from now on.
    Unsettled(Box<Posted>),
}

impl Unheard {
    fn hearers(&self, ctx: &QueryCtx) -> Result<BTreeSet<AccountNumber>, Error> {
        Ok(match self {
            Unheard::Change(change) => BTreeSet::from([change.recipient]),
            Unheard::Post(post) => post.hearers(),
            Unheard::Given { agent, .. } => BTreeSet::from([*agent]),
            Unheard::Rest { thread } => {
                BTreeSet::from([crate::agents::thread(ctx, *thread)?.agent])
            }
            Unheard::Over { .. } => BTreeSet::new(),
            Unheard::Statuses(statuses) => BTreeSet::from([statuses.hearer()]),
            Unheard::Left(left) => BTreeSet::from([left.hearer()]),
            Unheard::Unsettled(posted) => {
                let place = crate::place_names::resource(ctx, posted.resource.clone())?;
                let unsettled = crate::listening::unsettled(ctx, &place)?;
                unsettled.into_iter().map(|(agent, _)| agent).collect()
            }
        })
    }

    fn files(&self, ctx: &QueryCtx) -> Result<Vec<String>, Error> {
        let mut files = copies::settings(ctx, self.hearers(ctx)?)?;
        let room = match self {
            Unheard::Post(post) => Some(post.room()),
            Unheard::Left(left) => Some(left.room()),
            _ => None,
        };
        if let Some(room) = room {
            files.extend(crate::room_rules::files(ctx, room).unwrap_or_default());
        }
        Ok(files)
    }

    async fn reach(self, ctx: &Ctx) -> Result<(), Error> {
        match self {
            Unheard::Change(change) => crate::agents::changed(ctx, *change).await,
            Unheard::Post(post) => post.reach(ctx).await,
            Unheard::Given {
                resource,
                agent,
                by,
            } => {
                if let Some(thread) = crate::conversations::given(ctx, resource, agent, by)? {
                    crate::own_runs::go_on(ctx, thread).await;
                }
                Ok(())
            }
            Unheard::Rest { thread } => crate::at_work::rested(ctx, thread),
            Unheard::Over { resource } => crate::agents::over(ctx, resource).await,
            Unheard::Statuses(statuses) => statuses.reach(ctx).await,
            Unheard::Left(left) => left.reach(ctx).await,
            Unheard::Unsettled(posted) => {
                let place = crate::place_names::resource(ctx, posted.resource.clone())?;
                crate::listening::settle(ctx, &place).await?;
                crate::posted::goes_to_who_hears(ctx, *posted)
            }
        }
    }
}

pub(crate) fn hear(ctx: &ExecCtx, what: Unheard) -> Result<(), Error> {
    let unread = copies::unread(ctx, what.files(ctx)?)?;
    let (height, place) = keep(ctx, &what)?;
    let run = match unread.is_empty() {
        true => Op::HearKept { height, place },
        false => Op::HearOnceRead { height, place },
    };
    ctx.emit(&ctx.env().program, &run, Reply::None);
    Ok(())
}

fn keep(ctx: &ExecCtx, what: &Unheard) -> Result<At, Error> {
    let height = ctx.env().height;
    let here = UNHEARD.scan(ctx, UNHEARD.prefix_of(&height))?;
    let at = (height, here.last().map_or(0, |((_, place), _)| place + 1));
    UNHEARD.put(ctx, &at, what);
    Ok(at)
}

pub(crate) async fn hear_once_read(ctx: &Ctx, at: At) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let Some(what) = UNHEARD.get(ctx, &at)? else {
        return Ok(());
    };
    let files = what.files(ctx)?;
    once_taken(ctx, at, files).await;
    Ok(())
}

// a refusal of this run after its wait would leave the row for a later update to hear again, so
// nothing refuses it: files that did not come leave the hearing to the copies there are, and the
// hearing's own refusal is told no one, whose bringer is long gone
async fn once_taken(ctx: &Ctx, at: At, files: Vec<String>) {
    let _ = copies::ready(ctx, files).await;
    let (height, place) = at;
    let hears = abi::encode(&Op::HearKept { height, place });
    let _ = ctx.call_raw(ctx.env().program.clone(), hears).await;
    UNHEARD.remove(ctx, &at);
}

pub(crate) async fn hear_kept(ctx: &Ctx, at: At) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let Some(what) = UNHEARD.get(ctx, &at)? else {
        return Ok(());
    };
    UNHEARD.remove(ctx, &at);
    what.reach(ctx).await
}

fn left(ctx: &QueryCtx, since: u64) -> Result<Vec<(At, Unheard)>, Error> {
    let mut kept = UNHEARD.all(ctx)?;
    kept.retain(|((height, _), _)| *height < since);
    Ok(kept)
}

pub(crate) fn any_left(ctx: &QueryCtx, since: u64) -> Result<bool, Error> {
    Ok(!left(ctx, since)?.is_empty())
}

// goes on with every hearing the code before `since` left
pub(crate) async fn go_on(ctx: &Ctx, since: u64) -> Result<(), Error> {
    let left = left(ctx, since)?.into_iter();
    all(left.map(|(at, what)| {
        let files = what.files(ctx).unwrap_or_default();
        once_taken(ctx, at, files)
    }))
    .await;
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, since: u64) -> Result<(), Error> {
    for (at, _) in left(ctx, since)? {
        UNHEARD.remove(ctx, &at);
    }
    Ok(())
}
