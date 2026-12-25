//! What became of each write this network sent to a linked room's peer: a post's state, and each
//! edit, delete, reaction and seat the peer did not take, with why, until it takes a later one of
//! the same kind. A sealed room's news the peer refused is conversations' to undo.
use ::program::{Error, ExecCtx, QueryCtx, kernel, unauthorized};

use abi::Refusal;
use conversations_contract::Undone;
use crosspond_contract as role;
use store::{PageRequest, PageResponse};

use crate::linked::by_crosspond;
use crate::state::{DELIVERED_OVER, DELIVERIES, UNTAKEN};

use crate::{AccountNumber, LinkId, Op, PeerDelivery, SentWrite, UntakenWrite};

#[derive(Clone)]
pub(crate) enum Sent {
    Post(String),
    SeatsPage {
        account: AccountNumber,
        after: AccountNumber,
    },
    Write(SentWrite),
    News(Option<Undone>),
}

pub(crate) fn told(channel_id: &str, sent: &Sent) -> Option<Vec<u8>> {
    let delivery = role::Delivery {
        to: 0,
        seq: 0,
        result: Ok(Vec::new()),
    };
    let crosspond_appends = abi::encode(&delivery).len();
    let channel_id = channel_id.to_owned();
    let told = match sent.clone() {
        Sent::Post(message_id) => Op::Delivered {
            channel_id,
            message_id,
            delivery,
        },
        Sent::SeatsPage { account, after } => Op::SeatsDelivered {
            channel_id,
            account,
            after,
            delivery,
        },
        Sent::Write(write) => Op::WriteDelivered {
            channel_id,
            write,
            delivery,
        },
        Sent::News(Some(undone)) => Op::NewsDelivered {
            channel_id,
            undone,
            delivery,
        },
        Sent::News(None) => return None,
    };
    let mut told = abi::encode(&told);
    told.truncate(told.len() - crosspond_appends);
    Some(told)
}

pub(crate) fn owed(ctx: &ExecCtx, channel_id: &str, message_id: &str) {
    let key = (channel_id.to_owned(), message_id.to_owned());
    DELIVERIES.put(ctx, &key, &PeerDelivery::Owed);
}

pub(crate) fn delivered(
    ctx: &ExecCtx,
    channel_id: String,
    sent: Sent,
    delivery: role::Delivery,
) -> Result<(), Error> {
    if by_crosspond(ctx).is_none() {
        return Err(unauthorized(
            "only crosspond tells chat what became of a write it sent to a peer",
        ));
    }
    let next_page = match (&sent, &delivery.result) {
        (Sent::SeatsPage { account, after }, Ok(_)) => Some((*account, *after)),
        _ => None,
    };
    became(
        ctx,
        &channel_id,
        sent,
        delivery.to,
        delivery.result.map(drop),
    )?;
    match next_page {
        Some((account, after)) => {
            crate::linked::seats_page(ctx, &channel_id, account, Some(after), false)
        }
        None => Ok(()),
    }
}

pub(crate) fn became(
    ctx: &ExecCtx,
    channel_id: &str,
    sent: Sent,
    link: LinkId,
    result: Result<(), Refusal>,
) -> Result<(), Error> {
    let room = channel_id.to_owned();
    let write = match sent {
        Sent::Post(message_id) => {
            let key = (room, message_id);
            if DELIVERIES.has(ctx, &key) {
                let state = match result {
                    Ok(()) => PeerDelivery::Delivered,
                    Err(refusal) => PeerDelivery::Refused(refusal),
                };
                DELIVERIES.put(ctx, &key, &state);
                DELIVERED_OVER.put(ctx, &key, &link);
            }
            return Ok(());
        }
        Sent::News(undone) => {
            if let (Some(undone), Err(why)) = (undone, result) {
                let crosspond = ctx.env().role(abi::role::CROSSPOND)?.clone();
                let refused = conversations_contract::Op::NewsRefused {
                    resource: crate::discussed::resource(channel_id),
                    undone,
                    why,
                    told: crate::sealing::has_told(ctx, &crosspond, link)?,
                };
                crate::discussed::send(ctx, &refused);
            }
            return Ok(());
        }
        Sent::SeatsPage { .. } => SentWrite::Seats,
        Sent::Write(write) => write,
    };
    let message_id = write.message_id().unwrap_or_default().to_owned();
    match result {
        Err(refusal) => {
            let key = (room, message_id, abi::encode(&write));
            UNTAKEN.put(ctx, &key, &(link, refusal));
        }
        Ok(()) if matches!(write, SentWrite::Delete { .. }) => {
            for (key, _) in UNTAKEN.scan(ctx, UNTAKEN.prefix_of(&(room, message_id)))? {
                UNTAKEN.remove(ctx, &key);
            }
        }
        Ok(()) => UNTAKEN.remove(ctx, &(room, message_id, abi::encode(&write))),
    }
    Ok(())
}

pub(crate) fn deliveries(
    ctx: &QueryCtx,
    channel_id: &str,
    message_ids: Vec<String>,
) -> Result<Vec<(String, PeerDelivery)>, Error> {
    let mut told = Vec::new();
    for message_id in message_ids {
        let key = (channel_id.to_owned(), message_id);
        let Some(posted) = DELIVERIES.get(ctx, &key)? else {
            continue;
        };
        let state = match posted {
            PeerDelivery::Delivered => since_delivered(ctx, &key)?,
            other => other,
        };
        told.push((key.1, state));
    }
    Ok(told)
}

fn since_delivered(ctx: &QueryCtx, message: &(String, String)) -> Result<PeerDelivery, Error> {
    let first = UNTAKEN.prefix_of(message).limit(1);
    let Some(((_, _, write), (_, refusal))) = UNTAKEN.scan(ctx, first)?.pop() else {
        return Ok(PeerDelivery::Delivered);
    };
    let write = written(&write)?;
    let sentence = format!(
        "the other network has the message but did not take {}: {}",
        write.named(),
        refusal.sentence
    );
    Ok(PeerDelivery::Refused(Refusal::new(
        refusal.reason,
        sentence,
    )))
}

fn written(key: &[u8]) -> Result<SentWrite, Error> {
    abi::decode(key).map_err(kernel::error_from)
}

pub(crate) fn untaken(
    ctx: &QueryCtx,
    channel_id: &String,
    page: &PageRequest,
) -> Result<PageResponse<UntakenWrite>, Error> {
    let PageResponse {
        height,
        items,
        next,
    } = UNTAKEN.range_of(ctx, channel_id, page)?;
    let read = |((_, _, write), (link, refusal)): ((_, _, Vec<u8>), _)| {
        let write = written(&write)?;
        Ok(UntakenWrite {
            write,
            link,
            refusal,
        })
    };
    let items = items.into_iter().map(read).collect::<Result<_, Error>>()?;
    Ok(PageResponse {
        height,
        items,
        next,
    })
}

pub(crate) fn delivered_over(
    ctx: &QueryCtx,
    channel_id: &str,
    message_ids: Vec<String>,
) -> Result<Vec<(String, LinkId)>, Error> {
    let mut over = Vec::new();
    for message_id in message_ids {
        let key = (channel_id.to_owned(), message_id);
        if let Some(link) = DELIVERED_OVER.get(ctx, &key)? {
            over.push((key.1, link));
        }
    }
    Ok(over)
}
