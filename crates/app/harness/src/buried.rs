//! Where an agent's late word goes. A thread is buried once `NEWER_POSTS` posts were started at its
//! place's top level after a person last wrote in it: an agent's post there is refused, and its post
//! at the top level that links the thread carries it on, counted as its answer there.
use ::program::{AccountNumber, Error, Principal, QueryCtx, unexpected_reply, wrong_state};
use conversations_contract::{
    Address, Block, Op, PROGRAM, Query, Reply, duck_links, parse_message,
};
use store::PageRequest;

use crate::Place;
use crate::tools::Write;

pub(crate) const NEWER_POSTS: u64 = 5;

pub(crate) struct Saying {
    pub(crate) at: Address,
    pub(crate) blocks: Vec<Block>,
}

pub(crate) fn saying(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
) -> Result<Option<Saying>, Error> {
    if !ctx.same_program(target, PROGRAM)? {
        return Ok(None);
    }
    let Ok(op) = abi::decode::<Op>(payload) else {
        return Ok(None);
    };
    let (at, blocks) = match op {
        Op::Post { at, blocks, .. } => (at, blocks),
        Op::PostText { at, text, .. } => (at, parse_message(&text)),
        Op::Notify { at, text, .. } => (at, parse_message(&text.unwrap_or_default())),
        _ => return Ok(None),
    };
    let at = crate::place_names::address(ctx, at)?;
    Ok(Some(Saying { at, blocks }))
}

pub(crate) fn said_first(ctx: &QueryCtx, writes: &[Write]) -> Result<Option<Saying>, Error> {
    for write in writes {
        if let Some(said) = saying(ctx, &write.target, &write.payload)? {
            return Ok(Some(said));
        }
    }
    Ok(None)
}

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
            instead(ctx, agent, &at)?
        ))),
        false => Ok(()),
    }
}

pub(crate) fn instead(
    ctx: &QueryCtx,
    agent: AccountNumber,
    thread: &Address,
) -> Result<String, Error> {
    let top = serde_json::to_string(&Address::of(thread.resource.clone())).unwrap_or_default();
    let link = match link_to(ctx, agent, thread)? {
        Some(link) => format!("the link {link}"),
        None => "a duck:// link to that thread".to_owned(),
    };
    Ok(format!(
        "{} is buried: {NEWER_POSTS} or more newer posts were started at the top level since a \
         person last wrote there, so a word there would not be found. Say it at the top level: \
         post at {top} with no reply_to and {link} in the text, which counts as said in that \
         thread",
        Place::of(thread.clone(), thread.thread()).words()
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
    let Some(after) = last_word_of_a_person(ctx, agent, at)? else {
        return Ok(false);
    };
    let started = Query::Started {
        at: Address::of(at.resource.clone()),
        after,
        before,
        limit: NEWER_POSTS,
    };
    match asked_as(ctx, agent, &started)? {
        Reply::Started(started) => Ok(started.len() as u64 >= NEWER_POSTS),
        other => Err(unexpected_reply(PROGRAM, "Started", &other)),
    }
}

fn last_word_of_a_person(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
) -> Result<Option<u64>, Error> {
    let mut page = PageRequest::default();
    loop {
        let speakers = Query::Speakers {
            at: at.clone(),
            page,
        };
        let read = match asked_as(ctx, agent, &speakers)? {
            Reply::Speakers(speakers) => speakers.read(),
            other => return Err(unexpected_reply(PROGRAM, "Speakers", &other)),
        };
        let Some(said) = read else {
            return Ok(None);
        };
        for speaker in &said.speakers.items {
            if let Some(account) = speaker.account
                && crate::posted::is_person(ctx, account)?
            {
                return Ok(Some(speaker.seq));
            }
        }
        let Some(next) = said.speakers.next else {
            return Ok(said.opened);
        };
        page = PageRequest {
            after: Some(next),
            limit: None,
        };
    }
}

/// The threads of its own place that a post at the top level links.
pub(crate) fn linked(ctx: &QueryCtx, at: &Address, blocks: &[Block]) -> Vec<Address> {
    let mut threads = Vec::new();
    if !at.anchor.is_empty() {
        return threads;
    }
    for link in duck_links(blocks) {
        let linked = Query::LinkedAt { link: link.into() };
        let Ok(Reply::LinkedAt(Some((thread, _)))) = crate::place_names::ask(ctx, &linked) else {
            continue;
        };
        let new_here = thread.resource == at.resource && !threads.contains(&thread);
        if new_here && !thread.anchor.is_empty() {
            threads.push(thread);
        }
    }
    threads
}

pub(crate) fn carried_on(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
    blocks: &[Block],
    before: Option<u64>,
) -> Result<Vec<Address>, Error> {
    let mut carried = linked(ctx, at, blocks);
    carried.retain(|thread| is_buried(ctx, agent, thread, before).unwrap_or(false));
    Ok(carried)
}

pub(crate) fn link_on(network: &str, program: &str, tail: &[String]) -> Option<String> {
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(program, &tail).map(|path| format!("duck://{network}/{path}"))
}

pub(crate) fn link_to(
    ctx: &QueryCtx,
    agent: AccountNumber,
    thread: &Address,
) -> Result<Option<String>, Error> {
    let Ok(network) = crate::agents::network(ctx) else {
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
        None => {
            let label = Query::PlaceLabel { at: thread.clone() };
            match asked_as(ctx, agent, &label)? {
                Reply::Label(label) => label,
                other => return Err(unexpected_reply(PROGRAM, "PlaceLabel", &other)),
            }
        }
    };
    Ok(match labelled {
        Some(label) => link(&thread.resource.program, &label.path),
        None => link(PROGRAM, &conversations_contract::link::path(thread, None)),
    })
}

fn asked_as(ctx: &QueryCtx, agent: AccountNumber, query: &Query) -> Result<Reply, Error> {
    let asked = Query::As {
        reader: Principal::Account(agent),
        query: abi::encode(query),
    };
    crate::place_names::ask(ctx, &asked)
}
