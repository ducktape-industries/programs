//! How much of a person's plan is used, as the command they approved last told their computer once an answer
//! was over (`Op::Left`). The plan is the person's, whichever of their agents answered, so what was read
//! stands by the computer and the command, and counts while the same approval does. An answer that ended
//! after it is said beside it, and nothing here is ever reckoned.
use ::program::{Error, ExecCtx, QueryCtx, invalid, wrong_state};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_queue::Call;
use harness_provider_trait::{Left, Plan};
use store::Map;

use crate::commands::{self, Place, Stands};
use crate::{AccountNumber, LONGEST_NAME, Limit, MOST_LIMITS, Told, turns};

/// What a command told last, and for whom it did: who had approved it then, the file it started and the
/// folder it ran in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LastRead {
    pub by: AccountNumber,
    pub file: String,
    pub folder: String,
    /// The session it was asked in, and is asked in again.
    pub session: Option<String>,
    /// An answer ended since.
    pub used_since: bool,
    pub said: Said,
}

/// Times are in ms.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Said {
    Unsaid = 0,
    Unread { at: u64 } = 1,
    Read { at: u64, limits: Vec<Open<Limit>> } = 2,
}

/// By computer and command.
pub const PLANS: Map<(Vec<u8>, String), LastRead> = Map::new("plans/");

impl LastRead {
    pub fn is_of(&self, by: AccountNumber, file: &str, folder: &str) -> bool {
        (self.by, self.file.as_str(), self.folder.as_str()) == (by, file, folder)
    }
}

fn last_read(ctx: &QueryCtx, place: &Place) -> Result<Option<LastRead>, Error> {
    let Place { node, command } = place;
    let last = PLANS.get(ctx, &(node.clone(), command.name.clone()))?;
    let approved = &command.command;
    Ok(last.filter(|last| last.is_of(command.by, &approved.file, &approved.folder)))
}

fn bounded(limits: &[Open<Limit>]) -> Result<(), Error> {
    if limits.len() > MOST_LIMITS {
        return Err(invalid(format!(
            "a plan has at most {MOST_LIMITS} limits here, not {}",
            limits.len()
        )));
    }
    for limit in limits {
        let limit = limit
            .read()
            .ok_or_else(|| invalid("a limit does not read"))?;
        let names = limit.name.iter().chain(&limit.part);
        for name in names {
            if name.chars().count() > LONGEST_NAME {
                return Err(invalid(format!(
                    "a limit's name has at most {LONGEST_NAME} letters: {name:?} has more"
                )));
            }
        }
    }
    Ok(())
}

/// What the computer read of a plan. Where it could not, what was read before stays, as of then.
pub(crate) fn read(
    ctx: &ExecCtx,
    command: String,
    session: Option<String>,
    told: Told,
) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    let Some(approved) = commands::approved(ctx, &node, &command)? else {
        return Err(wrong_state(format!(
            "nobody approved a command named {command:?} on computer {}, so it says nothing of a plan",
            abi::hex(&node)
        )));
    };
    let place = Place {
        node,
        command: approved,
    };
    let at = ctx.env().time;
    let (used_since, said) = match told {
        Told::Unsaid => (false, Said::Unsaid),
        Told::Read(limits) => {
            bounded(&limits)?;
            (false, Said::Read { at, limits })
        }
        Told::Unread => match last_read(ctx, &place)?.map(|last| last.said) {
            Some(read @ Said::Read { .. }) => (true, read),
            Some(Said::Unsaid | Said::Unread { .. }) | None => (false, Said::Unread { at }),
        },
    };
    let Place { node, command } = place;
    let last = LastRead {
        by: command.by,
        file: command.command.file,
        folder: command.command.folder,
        session,
        used_since,
        said,
    };
    PLANS.put(ctx, &(node, command.name), &last);
    Ok(())
}

/// An answer by this command is over, however it ended, and may have used of the plan.
pub(crate) fn used(ctx: &ExecCtx, call: &Call) -> Result<(), Error> {
    let of_the_command = (call.node.clone(), turns::handed_of(call)?.command);
    match PLANS.get(ctx, &of_the_command)? {
        Some(last) if !last.used_since => {
            let used_since = true;
            PLANS.put(ctx, &of_the_command, &LastRead { used_since, ..last });
        }
        Some(_) | None => {}
    }
    Ok(())
}

/// The plans this agent's answers use up, one for each computer that may give the next one.
pub(crate) fn of(ctx: &QueryCtx, agent: AccountNumber, provider: &str) -> Result<Vec<Plan>, Error> {
    let (product, places) = match commands::stands(ctx, agent, provider, None)? {
        Stands::AnyOf { product, places } => (product, places),
        Stands::At(_) | Stands::Awaits(_) | Stands::Refused(_) => return Ok(Vec::new()),
    };
    let plan = |place: &Place| {
        let left = match last_read(ctx, place)? {
            None => Left::NotYet,
            Some(LastRead {
                said, used_since, ..
            }) => match said {
                Said::Unsaid => Left::Unsaid,
                Said::Unread { at } => Left::Unread { at },
                Said::Read { at, limits } => Left::Read {
                    at,
                    used_since,
                    limits,
                },
            },
        };
        Ok(Plan {
            owner: place.command.by,
            name: product.clone(),
            left,
        })
    };
    places.iter().map(plan).collect()
}
