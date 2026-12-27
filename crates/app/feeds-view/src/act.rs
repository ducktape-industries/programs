//! What the view sends: each answer to a person's press as one run of ops, ending in the words of
//! the first refusal.
use feeds_contract::{Contract, FeedId, Op, PROGRAM};
use view::methods::{Submit, Submitted};
use view::prelude::*;

/// A feed's address on this network, as chat's Hear names it.
pub(crate) fn address(feed: FeedId) -> String {
    format!("@{PROGRAM}/{feed}")
}

fn output(answer: Result<Submitted, Error>) -> Result<Vec<u8>, String> {
    match answer {
        Ok(Submitted::Applied { output, .. }) => Ok(output),
        answer => Err(design::failure(&answer).unwrap_or_default()),
    }
}

pub(crate) async fn send(host: Host, op: Op) -> Result<(), String> {
    let answer = host.ask::<Submit<Contract>>(op).await;
    output(answer).map(|_| ())
}

pub(crate) async fn try_an_address(host: Host, address: String) -> Result<FeedId, String> {
    let op = Op::Try {
        address,
        recipe: None,
    };
    let answer = host.ask::<Submit<Contract>>(op).await;
    let opened = output(answer)?;
    abi::decode(&opened).map_err(|unread: abi::Refusal| unread.sentence)
}

pub(crate) async fn tell(host: Host, feed: FeedId, room: String, on: bool) -> Result<(), String> {
    let op = chat_contract::Op::Hear {
        channel_id: room,
        address: address(feed),
        on,
    };
    let answer = host.ask::<Submit<chat_contract::Contract>>(op).await;
    output(answer).map(|_| ())
}

/// Follows a feed and has a room told of it: why the room is not told, where that alone is refused.
pub(crate) async fn follow(
    host: Host,
    feed: FeedId,
    confirm: Op,
    room: Option<String>,
) -> Result<Option<String>, String> {
    send(host.clone(), confirm).await?;
    let Some(room) = room else {
        return Ok(None);
    };
    Ok(tell(host, feed, room, true).await.err())
}
