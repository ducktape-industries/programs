//! Where an agent's late word goes. A thread is buried once `NEWER_POSTS` posts were started at its
//! place's top level after a person last wrote in it: an agent's post there is refused, and its post
//! at the top level that links the thread carries it on, counted as its answer there.
use ::program::{AccountNumber, Error, QueryCtx, wrong_state};
use messaging_trait::{Address, Block, Message, duck_links};
use store::PageRequest;

use crate::Place;
use crate::tools::saying::{Saying, saying};

pub(crate) const NEWER_POSTS: u64 = 5;

pub(crate) fn refused(
    ctx: &QueryCtx,
    agent: AccountNumber,
    target: &str,
    payload: &[u8],
) -> Result<(), Error> {
    let Some(Saying { at, .. }) = saying(ctx, target, payload)? else {
        return Ok(());
    };
    match is_buried(ctx, agent, &at, None)? {
        true => Err(wrong_state(format!(
            "nothing was sent: {}",
            instead(ctx, &at)?
        ))),
        false => Ok(()),
    }
}

pub(crate) fn instead(ctx: &QueryCtx, thread: &Address) -> Result<String, Error> {
    Ok(format!(
        "{} is buried: {NEWER_POSTS} or more newer posts were started at the top level since a \
         person last wrote there, so a word there would not be found. Say it at the top level: \
         {}, which counts as said in that thread",
        Place::of(thread.clone(), thread.thread()).words(),
        above(ctx, thread)?
    ))
}

/// How a word for a thread is said at the top level of its place.
fn above(ctx: &QueryCtx, thread: &Address) -> Result<String, Error> {
    let top = serde_json::to_string(&Address::of(thread.resource.clone())).unwrap_or_default();
    let link = match link_to(ctx, thread)? {
        Some(link) => format!("the link {link}"),
        None => "a duck:// link to that thread".to_owned(),
    };
    Ok(format!(
        "post at {top} with no reply_to and {link} in the text"
    ))
}

pub(crate) fn is_buried(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
    before: Option<u64>,
) -> Result<bool, Error> {
    if at.anchor.is_empty() {
        return Ok(false);
    }
    let Some(newer) = started_since(ctx, agent, at, before)? else {
        return Ok(false);
    };
    match at.thread() {
        Some(root) if root >= newer => return Ok(false),
        Some(_) | None => {}
    }
    let mut page = PageRequest::default();
    loop {
        let said = crate::messages::newest_first(ctx, agent, at, page)?;
        for message in said.items {
            if message.seq < newer {
                return Ok(true);
            }
            if is_a_persons_word(ctx, &message)? {
                return Ok(false);
            }
        }
        let Some(next) = said.next else {
            return Ok(at.thread().is_some());
        };
        page = PageRequest {
            after: Some(next),
            limit: None,
        };
    }
}

/// The oldest of the `NEWER_POSTS` newest posts at its top level: whatever no person wrote in since
/// is buried.
fn started_since(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
    before: Option<u64>,
) -> Result<Option<u64>, Error> {
    let top = Address::of(at.resource.clone());
    let mut left = NEWER_POSTS;
    let mut page = PageRequest::first(NEWER_POSTS);
    loop {
        let posts = crate::messages::newest_first(ctx, agent, &top, page)?;
        for post in posts.items {
            let is_older = before.is_none_or(|before| post.seq < before);
            let counts = is_older && !post.deleted && post.notice().is_none();
            left -= u64::from(counts);
            if left == 0 {
                return Ok(Some(post.seq));
            }
        }
        let Some(next) = posts.next else {
            return Ok(None);
        };
        page = PageRequest {
            after: Some(next),
            limit: Some(NEWER_POSTS),
        };
    }
}

fn is_a_persons_word(ctx: &QueryCtx, message: &Message) -> Result<bool, Error> {
    match message.author.account().filter(|_| !message.deleted) {
        Some(account) => crate::posted::is_person(ctx, account),
        None => Ok(false),
    }
}

pub(crate) fn spoken_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
    blocks: &[Block],
    before: Option<u64>,
) -> Vec<Address> {
    let mut threads = linked(ctx, at, blocks);
    threads.retain(|thread| is_buried(ctx, agent, thread, before).unwrap_or(false));
    threads
}

/// The threads of its own place that a post at the top level links.
pub(crate) fn linked(ctx: &QueryCtx, at: &Address, blocks: &[Block]) -> Vec<Address> {
    let mut threads = Vec::new();
    if !at.anchor.is_empty() {
        return threads;
    }
    for link in duck_links(blocks) {
        let Ok(Some((thread, _))) = crate::messages::named(ctx, link) else {
            continue;
        };
        let new_here = thread.resource == at.resource && !threads.contains(&thread);
        if new_here && !thread.anchor.is_empty() {
            threads.push(thread);
        }
    }
    threads
}

pub(crate) fn link_on(network: &str, program: &str, tail: &[String]) -> Option<String> {
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(program, &tail).map(|path| format!("duck://{network}/{path}"))
}

pub(crate) fn link_to(ctx: &QueryCtx, thread: &Address) -> Result<Option<String>, Error> {
    let Ok(network) = crate::agents::network(ctx) else {
        return Ok(None);
    };
    let Some(seat) = messaging_trait::seated(ctx) else {
        return Ok(None);
    };
    let link = |program: &str, tail: &[String]| link_on(&network, program, tail);
    let in_chat = chat_contract::room_of(&thread.root_key()).zip(thread.thread());
    if let Some((room, root)) = in_chat {
        let message = [room, root.to_string()];
        return Ok(link(chat_contract::PROGRAM, &message));
    }
    let labelled = match thread.thread() {
        Some(_) => None,
        None => crate::messages::described(ctx, thread)?.and_then(|described| described.label),
    };
    Ok(match labelled {
        Some(label) => link(&thread.resource.program, &label.path),
        None => link(&seat, &messaging_trait::link::path(thread, None)),
    })
}
