//! The view of the program that keeps a conversation sends a post once its key is here.
use view::Host;
use view::methods::Submitted;

use super::*;

/// Sends `message` as [`send`] does, and one that waits for its key once that is here. `waits` is told so,
/// and is asked to have the conversation's program get a first key made where it has none: held is what it
/// still has none for.
pub async fn send_when_it_can(
    host: &Host,
    keys: &Keys<Host>,
    with: &With,
    message: Message,
    lands: impl AsyncFn(Encrypted) -> Outcome,
    waits: impl AsyncFn(NextKey) -> Result<(), Error>,
) -> Sent {
    let mut had_one_made = false;
    loop {
        let sent = send(host, keys, with, message.clone(), &lands).await;
        let next = match sent {
            Sent::Held(next) if next.is_made | !had_one_made => next,
            sent => return sent,
        };
        if let Err(refused) = waits(next).await {
            return Sent::Refused(refused);
        }
        had_one_made |= !next.is_made;
        if let Err(why) = keys.wait_for_next(&with.at, next.after).await {
            return Sent::Refused(why.into());
        }
    }
}

/// What the answer to its op says became of an encrypted message.
pub fn became(sent: Result<Submitted, Error>) -> Outcome {
    match sent {
        Ok(Submitted::Applied { .. }) => Outcome::Taken,
        Ok(Submitted::InDoubt { .. }) => {
            let nothing_says = "nothing says whether the message was posted";
            Outcome::Unknown(Error::new(code::AWAY, nothing_says))
        }
        Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => Outcome::Refused(refusal),
    }
}

/// Puts an encrypted message in its conversation.
pub async fn post(host: &Host, encrypted: Encrypted) -> Outcome {
    let Encrypted {
        at,
        message_id,
        words,
        files,
    } = encrypted;
    let posts = sealed_posts_trait::act::Post {
        at,
        message_id,
        words,
        files,
    };
    let sent = async {
        let program = host.seat(messaging_trait::NAME).await?;
        host.send_to(&program, posts).await
    };
    became(sent.await)
}
