//! Takes over the turn from conversations and harness's older tables, one bounded page a block:
//! it has conversations tell harness each post (a Set runs no init), carries each bound place, last
//! answerer, message wait and owed answer over, then lets the older rows go.
use ::program::{Ctx, Error, ExecCtx, Principal, QueryCtx, invalid, unexpected_reply};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use scheduler_contract::Schedule as _;
use store::{Item, Map, PageRequest, Set};

use crate::state::{BOUND, MESSAGE_WAITS, MESSAGE_WAITS_AT};
use crate::{Closed, Envelope};

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Stage {
    Answers,
    LastAnswered,
    MessageWaits,
    Owed,
    Stalls,
    HandedOn,
    Floors,
    HeldTags,
    Bridged,
    Done,
}

impl Stage {
    fn next(self) -> Stage {
        match self {
            Stage::Answers => Stage::LastAnswered,
            Stage::LastAnswered => Stage::MessageWaits,
            Stage::MessageWaits => Stage::Owed,
            Stage::Owed => Stage::Stalls,
            Stage::Stalls => Stage::HandedOn,
            Stage::HandedOn => Stage::Floors,
            Stage::Floors => Stage::HeldTags,
            Stage::HeldTags => Stage::Bridged,
            Stage::Bridged | Stage::Done => Stage::Done,
        }
    }
}

pub const TAKEN_OVER: Item<(Stage, Option<Vec<u8>>)> = Item::new("taken-over");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub message_id: String,
    pub channel: String,
    pub root: Option<u64>,
    pub envelope: Envelope,
    pub held_by: Option<u64>,
    pub closed: Option<Closed>,
    pub asked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Floor {
    pub seq: u64,
    pub author: Principal,
    pub tagged: Vec<AccountNumber>,
    pub said_to: Vec<AccountNumber>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HeldTag {
    pub seq: u64,
    pub author: Principal,
    pub text: String,
}

pub const OWED_HELD: Map<(AccountNumber, u64), Held> = Map::new("owed-held/");
pub const OWED_BY: Set<(u64, AccountNumber, u64)> = Set::new("owed-by/");
pub const OWED_UNHEARD: Set<(AccountNumber, u64)> = Set::new("owed-unheard/");
pub const STALL_TOLD: Map<u64, u64> = Map::new("stall-told/");
pub const HANDED_ON: Set<u64> = Set::new("handed-on/");
pub const FLOORS: Map<(String, u64), Floor> = Map::new("floor/");
pub const HELD_TAGS: Map<(AccountNumber, String, u64), Vec<HeldTag>> = Map::new("held-tag/");
pub const BRIDGED: Set<String> = Set::new("bridged/");

pub(crate) fn watch_posts(ctx: &ExecCtx) {
    let watch = ::conversations::Op::WatchPosts {
        deliver: crate::posted_as(),
    };
    ctx.emit(::conversations::PROGRAM, &watch, ::program::Reply::None);
}

pub(crate) fn watching(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(TAKEN_OVER.get(ctx)?.is_some())
}

pub(crate) async fn take_over(ctx: &Ctx, limit: u64) -> Result<(), Error> {
    if page(ctx, limit)? {
        let env = ctx.env();
        let next = crate::Op::TakeOverTurns { limit };
        ctx.schedule(env.height + 1, &env.program, &next).await?;
    }
    Ok(())
}

fn page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("taking over the turn needs a nonzero page limit"));
    }
    let taken = TAKEN_OVER.get(ctx)?;
    if taken.is_none() {
        watch_posts(ctx);
    }
    let (stage, after) = taken.unwrap_or((Stage::Answers, None));
    let page = PageRequest {
        after,
        limit: Some(limit),
    };
    let next = match stage {
        Stage::Answers => answers(ctx, &page)?,
        Stage::LastAnswered => last_answered(ctx, &page)?,
        Stage::MessageWaits => message_waits(ctx, &page)?,
        Stage::Owed => owed(ctx, &page)?,
        Stage::Stalls => {
            let batch = STALL_TOLD.range(ctx, &page)?;
            for (thread, _) in batch.items {
                STALL_TOLD.remove(ctx, &thread);
            }
            batch.next
        }
        Stage::HandedOn => {
            let batch = HANDED_ON.range(ctx, &page)?;
            for thread in batch.items {
                HANDED_ON.remove(ctx, &thread);
            }
            batch.next
        }
        Stage::Floors => {
            let batch = FLOORS.range(ctx, &page)?;
            for (key, _) in batch.items {
                FLOORS.remove(ctx, &key);
            }
            batch.next
        }
        Stage::HeldTags => {
            let batch = HELD_TAGS.range(ctx, &page)?;
            for (key, _) in batch.items {
                HELD_TAGS.remove(ctx, &key);
            }
            batch.next
        }
        Stage::Bridged => {
            let batch = BRIDGED.range(ctx, &page)?;
            for message_id in batch.items {
                BRIDGED.remove(ctx, &message_id);
            }
            batch.next
        }
        Stage::Done => return Ok(false),
    };
    let (stage, after) = match next {
        Some(next) => (stage, Some(next)),
        None => (stage.next(), None),
    };
    TAKEN_OVER.put(ctx, &(stage, after));
    Ok(stage != Stage::Done)
}

fn answers(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let batch = BOUND.range(ctx, page)?;
    for ((agent, _), binding) in batch.items {
        crate::answering::say(ctx, agent, &binding.place, true)?;
    }
    Ok(batch.next)
}

fn last_answered(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let asked = ::conversations::Query::LastResponders { page: page.clone() };
    let batch = match ctx.query(::conversations::PROGRAM, &asked)? {
        ::conversations::Reply::LastResponders(batch) => batch,
        other => {
            return Err(unexpected_reply(
                ::conversations::PROGRAM,
                "LastResponders",
                &other,
            ));
        }
    };
    for last in batch.items {
        let part = (last.at.root_key(), last.thread);
        let newer = crate::posted::LAST_ANSWERED.get(ctx, &part)?;
        if newer.is_none_or(|(_, seq)| seq < last.seq) {
            crate::posted::LAST_ANSWERED.put(ctx, &part, &(last.agent, last.seq));
        }
    }
    Ok(batch.next)
}

fn message_waits(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let batch = MESSAGE_WAITS.range(ctx, page)?;
    for (agent, (channel, wait)) in batch.items {
        MESSAGE_WAITS_AT.insert(ctx, &(channel, agent, wait));
    }
    Ok(batch.next)
}

fn owed(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let batch = OWED_HELD.range(ctx, page)?;
    for ((agent, owed), held) in batch.items {
        OWED_HELD.remove(ctx, &(agent, owed));
        OWED_UNHEARD.remove(ctx, &(agent, owed));
        if let Some(by) = held.held_by {
            OWED_BY.remove(ctx, &(by, agent, owed));
        }
        let asked = ::conversations::Query::OwedFor {
            account: agent,
            message_id: held.message_id.clone(),
        };
        let line = match crate::reading::said_for(ctx, agent, &asked)? {
            ::conversations::Reply::Owed(line) => line,
            other => {
                return Err(unexpected_reply(
                    ::conversations::PROGRAM,
                    "OwedFor",
                    &other,
                ));
            }
        };
        if line.is_none_or(|line| line.id != owed) {
            continue;
        }
        let reader = Principal::Account(agent);
        let Some(row) = crate::posted::said(ctx, reader, &held.message_id)? else {
            continue;
        };
        let id = crate::owed::next_id(ctx)?;
        let carried = crate::owed::Carried {
            envelope: held.envelope,
            held_by: held.held_by,
            closed: held.closed,
            asked: held.asked,
        };
        crate::owed::carry(ctx, id, agent, &row, carried)?;
    }
    Ok(batch.next)
}
