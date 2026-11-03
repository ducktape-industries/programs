//! The asks each account answered, kept by the reply that answered them, newest answer first:
//! noted as that reply closes them, and filled from the messages chat kept before.
use ::program::{Error, ExecCtx, QueryCtx, invalid};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};
use store::{PageRequest, PageResponse};

use crate::open_asks::put_to;
use crate::reader::Reader;
use crate::state::{
    ANSWERS, Answered, MESSAGES, OPEN_ASKS, REPLIES, Stored, messages, newest_first, stored,
};
use crate::{AccountNumber, MsgRow, Op, Principal};

/// A reply of an account's that answered asks put to it: its thread's root, those asks and the reply.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub struct Answer {
    pub channel_id: String,
    pub thread: u64,
    pub root: Option<MsgRow>,
    pub asks: Vec<MsgRow>,
    pub answer: MsgRow,
}

pub(crate) fn note(
    ctx: &ExecCtx,
    replier: AccountNumber,
    reply: &MsgRow,
    root: u64,
    asks: &[u64],
) -> Result<(), Error> {
    if asks.is_empty() {
        return Ok(());
    }
    let key = (
        replier,
        newest_first(reply.time),
        reply.channel_id.clone(),
        reply.seq,
    );
    let noted = ANSWERS.get(ctx, &key)?.map(|noted| noted.asks);
    let mut answered = noted.clone().unwrap_or_default();
    answered.extend_from_slice(asks);
    answered.sort_unstable();
    answered.dedup();
    if noted.as_ref() != Some(&answered) {
        let answered = Answered {
            thread: root,
            asks: answered,
        };
        ANSWERS.put(ctx, &key, &answered);
    }
    Ok(())
}

pub(crate) fn answered(
    ctx: &QueryCtx,
    reader: &Reader,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Answer>, Error> {
    let listed = ANSWERS.range_of(ctx, &account, page)?;
    let mut items = Vec::new();
    for ((_, _, channel_id, seq), Answered { thread, asks }) in listed.items {
        if !reader.may_read(ctx, &channel_id)? {
            continue;
        }
        let Some(answer) = stored(ctx, &(channel_id.clone(), seq))? else {
            continue;
        };
        let asks = messages(ctx, asks.into_iter().map(|ask| (channel_id.clone(), ask)))?;
        items.push(Answer {
            root: stored(ctx, &(channel_id.clone(), thread))?.map(Stored::row),
            asks,
            answer: answer.row(),
            channel_id,
            thread,
        });
    }
    Ok(PageResponse {
        height: listed.height,
        items,
        next: listed.next,
    })
}

pub(crate) fn fill_answered(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid(
            "limit is how many messages a run reads: at least 1",
        ));
    }
    let page = MESSAGES.batch(ctx, after.as_deref(), limit)?;
    for (_, kept) in page.rows {
        answered_before(ctx, &kept.row())?;
    }
    ctx.set_return_data(abi::encode(&page.next));
    let Some(next) = page.next else {
        return Ok(());
    };
    let again = Op::FillAnswered {
        after: Some(next),
        limit,
    };
    ownership::again_next_block(ctx, &again)
}

fn answered_before(ctx: &ExecCtx, ask: &MsgRow) -> Result<(), Error> {
    let root = ask.thread.unwrap_or(ask.seq);
    for addressee in put_to(ask) {
        let asks_themself = ask.author == Principal::Account(addressee);
        let still_open = OPEN_ASKS.has(ctx, &(addressee, ask.channel_id.clone(), root, ask.seq));
        let unanswered = asks_themself || still_open;
        if unanswered {
            continue;
        }
        if let Some(reply) = first_answer(ctx, ask, root, addressee)? {
            note(ctx, addressee, &reply, root, &[ask.seq])?;
        }
    }
    Ok(())
}

fn first_answer(
    ctx: &QueryCtx,
    ask: &MsgRow,
    root: u64,
    addressee: AccountNumber,
) -> Result<Option<MsgRow>, Error> {
    let channel_id = ask.channel_id.clone();
    let after_the_ask = REPLIES
        .prefix_of(&(channel_id.clone(), root))
        .after(REPLIES.key(&(channel_id, root, ask.seq)));
    for (channel_id, _, seq) in REPLIES.scan(ctx, after_the_ask)? {
        let Some(reply) = stored(ctx, &(channel_id, seq))?.map(Stored::row) else {
            continue;
        };
        let by_addressee = reply.author == Principal::Account(addressee);
        let asks_the_asker_back =
            matches!(ask.author, Principal::Account(asker) if put_to(&reply).contains(&asker));
        let answers = by_addressee && reply.notice().is_none() && !asks_the_asker_back;
        if answers {
            return Ok(Some(reply));
        }
    }
    Ok(None)
}
