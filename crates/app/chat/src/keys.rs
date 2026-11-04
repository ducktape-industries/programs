//! Key delivery carried in a room: a request names a one-time X25519 recipient and its answer the
//! key sealed to it as an age file. chat keeps opaque bytes and the bookkeeping; each end does the
//! crypto (core's `delivery`).
use ::program::{Error, ExecCtx, QueryCtx, invalid, not_found, wrong_state};

use crate::message::Status;
use crate::state::{KEYS, MESSAGE_IDS, message};
use crate::{Block, KeyRequestState, KeyRow, Notice, Principal};

const REQUEST: &str = "key-request";
const ANSWER: &str = "key-answer";
const WITHDRAWN: &str = "key-withdrawn";

fn labelled(label: &str) -> Result<String, Error> {
    let label = label.trim();
    if label.is_empty() {
        return Err(invalid("label names the key, like OPENAI_API_KEY"));
    }
    Ok(label.to_owned())
}

fn age_file(sealed: &[u8]) -> Result<(), Error> {
    if sealed.is_empty() {
        return Err(invalid("sealed is the key as an age file"));
    }
    Ok(())
}

fn notice(kind: &str, group: String, label: &str, status: Status, detail: &str) -> Notice {
    Notice {
        kind: kind.into(),
        group,
        subject: label.into(),
        link: None,
        status,
        detail: detail.into(),
        concerns: Vec::new(),
    }
}

fn posted(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: &str,
    message_id: String,
    thread: Option<u64>,
    notice: Notice,
) -> Result<u64, Error> {
    let blocks = vec![Block::Notice(notice)];
    let at = channel_id.to_owned();
    crate::ops::write(ctx, sender, at, message_id.clone(), blocks, thread)?;
    match MESSAGE_IDS.get(ctx, &message_id)? {
        Some((_, seq)) => Ok(seq),
        None => Err(wrong_state(format!("{message_id} was not written"))),
    }
}

fn open_request(
    ctx: &QueryCtx,
    channel_id: &str,
    request: u64,
) -> Result<(String, [u8; 32], crate::AccountNumber), Error> {
    let row = KEYS.get(ctx, &(channel_id.to_owned(), request))?;
    let Some(KeyRow::Request {
        requester,
        label,
        recipient,
        state,
    }) = row
    else {
        return Err(not_found(format!(
            "{channel_id} has no key request at {request}"
        )));
    };
    match state {
        KeyRequestState::Open => Ok((label, recipient, requester)),
        KeyRequestState::Answered { .. } => Err(wrong_state(format!(
            "the key request at {request} is answered already"
        ))),
        KeyRequestState::Withdrawn => Err(wrong_state(format!(
            "the key request at {request} is withdrawn"
        ))),
    }
}

fn group_of(ctx: &QueryCtx, channel_id: &str, request: u64) -> Result<String, Error> {
    Ok(format!(
        "key/{}",
        message(ctx, channel_id, request)?.message_id
    ))
}

pub(crate) fn request(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    message_id: String,
    label: String,
    recipient: [u8; 32],
) -> Result<(), Error> {
    let requester = ctx.sender_account()?;
    let label = labelled(&label)?;
    let group = format!("key/{message_id}");
    let detail = "asks for this key, sealed to a one-time key (AnswerKey)";
    let asked = notice(REQUEST, group, &label, Status::Running, detail);
    let seq = posted(ctx, sender, &channel_id, message_id, None, asked)?;
    let row = KeyRow::Request {
        requester,
        label,
        recipient,
        state: KeyRequestState::Open,
    };
    KEYS.put(ctx, &(channel_id, seq), &row);
    Ok(())
}

pub(crate) fn answer(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    request: u64,
    message_id: String,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    let by = ctx.sender_account()?;
    age_file(&sealed)?;
    let (label, recipient, requester) = open_request(ctx, &channel_id, request)?;
    let group = group_of(ctx, &channel_id, request)?;
    let detail = "answered, sealed to the request's one-time key";
    let answered = notice(ANSWER, group, &label, Status::Passed, detail);
    let seq = posted(
        ctx,
        sender,
        &channel_id,
        message_id,
        Some(request),
        answered,
    )?;
    KEYS.put(ctx, &(channel_id.clone(), seq), &KeyRow::Answer { request });
    let row = KeyRow::Request {
        requester,
        label,
        recipient,
        state: KeyRequestState::Answered { seq, by, sealed },
    };
    KEYS.put(ctx, &(channel_id, request), &row);
    Ok(())
}

pub(crate) fn withdraw(
    ctx: &ExecCtx,
    sender: &Principal,
    channel_id: String,
    request: u64,
    message_id: String,
) -> Result<(), Error> {
    let (label, recipient, requester) = open_request(ctx, &channel_id, request)?;
    let group = group_of(ctx, &channel_id, request)?;
    let withdrawn = notice(WITHDRAWN, group, &label, Status::Failed, "withdrawn");
    posted(
        ctx,
        sender,
        &channel_id,
        message_id,
        Some(request),
        withdrawn,
    )?;
    let row = KeyRow::Request {
        requester,
        label,
        recipient,
        state: KeyRequestState::Withdrawn,
    };
    KEYS.put(ctx, &(channel_id, request), &row);
    Ok(())
}

pub(crate) fn keys(
    ctx: &QueryCtx,
    channel_id: &str,
    seqs: &[u64],
) -> Result<Vec<(u64, KeyRow)>, Error> {
    let mut rows = Vec::new();
    for &seq in seqs {
        if let Some(row) = KEYS.get(ctx, &(channel_id.to_owned(), seq))? {
            rows.push((seq, row));
        }
    }
    Ok(rows)
}
