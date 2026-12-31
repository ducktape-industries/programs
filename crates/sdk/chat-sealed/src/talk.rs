//! An encrypted conversation of one person and one agent (`conversations_sealed::talk`), as chat's rooms are sent to: which
//! one a direct room is, and a post to one.
use conversations_contract::{Address, Op};
use conversations_sealed::Post;
use conversations_sealed::talk::{
    self, Encrypted, Message, NextKey, Outcome as Landing, Sent as Told, With,
};
use encryption_role::device::{Asks, Keys};

use crate::{Awaits, Holder, Sent, Unsent};

/// The conversation of `me` with the other of a direct room; None of any other room, and of one between
/// others.
pub fn with(channel: &str, me: u64) -> Option<With> {
    let (one, other) = chat_contract::dm_peers(channel)?;
    let agent = match (one == me, other == me) {
        (true, _) => other,
        (_, true) => one,
        (false, false) => return None,
    };
    let at = chat_contract::address_of_place(channel).resource;
    Some(With { at, agent })
}

async fn lands<S: Holder>(host: &S::Host, encrypted: Encrypted) -> Landing {
    let Encrypted {
        at,
        message_id,
        words,
        files,
    } = encrypted;
    let op = Op::PostSealed {
        at: Address::of(at),
        in_timeline: false,
        message_id,
        words,
        files,
    };
    S::submit(host, op).await
}

/// Sends a post encrypted where the agent of the conversation answers there what is (`talk::send`).
/// One to any other agent comes back (`Sent::Unsealed`).
pub async fn send<S, A>(
    host: &S::Host,
    keys: &Keys<A>,
    (with, sender): (&With, u64),
    post: Post,
) -> Sent
where
    S: Holder,
    A: Asks,
{
    if !post.at.anchor.is_empty() {
        return match talk::answers(host, with).await {
            Ok(true) => Sent::Unsent(Unsent::TakesNoThreads),
            Ok(false) => Sent::Unsealed(post),
            Err(refused) => Sent::Unsent(Unsent::Refused(refused)),
        };
    }
    let Post {
        at,
        message_id,
        blocks,
        in_timeline,
        files,
    } = post;
    let message = Message {
        sender,
        message_id,
        blocks,
        files,
    };
    let lands = async |encrypted| lands::<S>(host, encrypted).await;
    match talk::send(host, keys, with, message, lands).await {
        Told::Landed => Sent::Landed,
        Told::Unknown(why) => Sent::Unknown(why),
        Told::Held(NextKey { after, is_made }) => Sent::Held(Awaits::Key { after, is_made }),
        Told::Refused(why) => Sent::Unsent(Unsent::Refused(why)),
        Told::InTheClear(message) => Sent::Unsealed(Post {
            at,
            message_id: message.message_id,
            blocks: message.blocks,
            in_timeline,
            files: message.files,
        }),
    }
}
