//! What harness asks whoever keeps the network's conversations (`messaging`), and each program of a
//! resource of its own that is talked about (`resource`). A place goes out by its program's name of
//! now and comes back as harness's rows spell it (place_names.rs).
use ::program::within::wait_as;
use ::program::{AccountNumber, Ctx, Error, ExecCtx, Principal, ProgramId, QueryCtx, wrong_state};
use messaging_trait::{
    Address, Block, Hears, Message, Notice, PageRequest, PageResponse, Post, Resource, Said, Which,
};
use resource_trait::{Access, Described, To, What};
use sealed_posts_trait::AgentWords;

use crate::place_names::{self, now_at, now_named};

fn keeper(ctx: &QueryCtx) -> Result<ProgramId, Error> {
    messaging_trait::seated(ctx)
        .ok_or_else(|| wrong_state("no program keeps this network's conversations"))
}

/// As its author reads it, who reads what they said wherever it stands.
pub(crate) fn said_by(
    ctx: &QueryCtx,
    author: &Principal,
    message_id: &str,
) -> Result<Option<Message>, Error> {
    let said = messaging_trait::message(ctx, message_id.to_owned(), author.account())?;
    said.map(|said| place_names::message(ctx, said)).transpose()
}

pub(crate) fn links_in(said: &Message) -> Vec<String> {
    links_of(&said.blocks)
}

/// Each duck:// link in a text about to be posted.
pub(crate) fn links_said(text: &str) -> Vec<String> {
    links_of(&messaging_trait::parse_message(text))
}

pub(crate) fn links_of(blocks: &[Block]) -> Vec<String> {
    messaging_trait::duck_links(blocks)
        .map(str::to_owned)
        .collect()
}

pub(crate) fn said_to(
    ctx: &QueryCtx,
    agent: AccountNumber,
    message_id: &str,
) -> Result<Option<Message>, Error> {
    let said = crate::readers::read(ctx, agent, &keeper(ctx)?, |ctx| {
        messaging_trait::message(ctx, message_id.to_owned(), Some(agent))
    })?;
    said.map(|said| place_names::message(ctx, said)).transpose()
}

/// None too where the agent doesn't read it.
pub(crate) fn said_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    resource: &Resource,
    seq: u64,
) -> Option<Message> {
    read_at(ctx, agent, resource, seq).ok().flatten()
}

pub(crate) fn read_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    resource: &Resource,
    seq: u64,
) -> Result<Option<Message>, Error> {
    let resource = now_named(ctx, resource)?;
    let said = crate::readers::read(ctx, agent, &keeper(ctx)?, |ctx| {
        messaging_trait::at(ctx, resource, seq, Some(agent))
    })?;
    said.map(|said| place_names::message(ctx, said)).transpose()
}

pub(crate) fn newest_first(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
    page: PageRequest,
) -> Result<PageResponse<Message>, Error> {
    let at = now_at(ctx, at)?;
    crate::readers::read(ctx, agent, &keeper(ctx)?, |ctx| {
        messaging_trait::messages(ctx, at, None, Some(agent), page)
    })
}

pub(crate) fn named(ctx: &QueryCtx, link: &str) -> Result<Option<(Address, Option<u64>)>, Error> {
    let Some((at, seq)) = messaging_trait::named(ctx, link)? else {
        return Ok(None);
    };
    Ok(Some((place_names::address(ctx, at)?, seq)))
}

pub(crate) fn hearers(
    ctx: &QueryCtx,
    resource: &Resource,
    which: Which,
) -> Result<Vec<(AccountNumber, Hears)>, Error> {
    messaging_trait::hearers(ctx, now_named(ctx, resource)?, which)
}

/// What was said after a seq in the encrypted conversation of one person and one agent, as one of the two
/// reads it; none for any other conversation.
pub(crate) fn agent_words(
    ctx: &QueryCtx,
    reader: AccountNumber,
    resource: &Resource,
    page: (u64, u32),
) -> Result<Option<AgentWords>, Error> {
    let resource = now_named(ctx, resource)?;
    crate::readers::read(ctx, reader, &keeper(ctx)?, |ctx| {
        sealed_posts_trait::agent_words(ctx, resource, page, Some(reader))
    })
}

/// None outside where its program was built with no answer to this, inside where it has none such.
pub(crate) fn access(ctx: &QueryCtx, resource: &Resource) -> Result<Option<Option<Access>>, Error> {
    resource_trait::access_said(ctx, &now_named(ctx, resource)?)
}

/// Whether its program says there is such a thing, or runs and cannot tell.
pub(crate) fn is_there(ctx: &QueryCtx, resource: &Resource) -> Result<bool, Error> {
    match access(ctx, resource)? {
        Some(said) => Ok(said.is_some()),
        None => Ok(ctx.code_of(&now_named(ctx, resource)?.program)?.is_some()),
    }
}

/// The path of a link that opens a message.
pub(crate) fn link(ctx: &QueryCtx, said: &Message) -> Option<String> {
    link_of(ctx, &said.at, said.seq)
}

/// The path of a link that opens message `seq` at a place, on a room's own screen where it stands in
/// one, else on that of whoever keeps the network's conversations.
pub(crate) fn link_of(ctx: &QueryCtx, at: &Address, seq: u64) -> Option<String> {
    link_in_its_room(ctx, at, seq).or_else(|| kept_link(ctx, at, Some(seq)))
}

pub(crate) fn link_in_its_room(ctx: &QueryCtx, at: &Address, seq: u64) -> Option<String> {
    let room = harness_contract::rooms::id_of(&at.resource);
    let room = room.filter(|_| at.timeline().is_empty())?;
    path_in(ctx, &at.resource, &rooms_trait::link_tail(room, Some(seq)))
}

/// A path as the program of a resource answered it, to its screen.
pub(crate) fn path_in(ctx: &QueryCtx, resource: &Resource, tail: &[String]) -> Option<String> {
    let program = now_named(ctx, resource).ok()?.program;
    let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
    ducklink::path(&program, &tail)
}

pub(crate) fn kept_link(ctx: &QueryCtx, at: &Address, seq: Option<u64>) -> Option<String> {
    let path = messaging_trait::link::path(&now_at(ctx, at).ok()?, seq);
    let path: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::path(&messaging_trait::seated(ctx)?, &path)
}

/// Whether `agent` answers there what a person says to nobody by name.
pub(crate) fn answers_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    resource: &Resource,
) -> Result<bool, Error> {
    let who = vec![Principal::Account(agent)];
    let answers = resource_trait::admits(ctx, &now_named(ctx, resource)?, To::Answer, who)?;
    Ok(answers.is_none_or(|answers| !answers.is_empty()))
}

pub(crate) fn described(ctx: &QueryCtx, at: &Address) -> Result<Option<Described>, Error> {
    let Address { resource, anchor } = now_at(ctx, at)?;
    let what = What::Object {
        kind: resource.kind,
        id: resource.id,
        part: anchor,
    };
    let described = resource_trait::describe(ctx, &resource.program, what)?.flatten();
    let spelled = |described: Described| {
        let at = place_names::address(ctx, described.at)?;
        Ok(Described { at, ..described })
    };
    described.map(spelled).transpose()
}

pub(crate) fn link_path(ctx: &QueryCtx, resource: &Resource) -> Option<Vec<String>> {
    let described = described(ctx, &Address::of(resource.clone())).ok()??;
    Some(described.label?.path)
}

pub(crate) fn listen(
    ctx: &ExecCtx,
    agent: AccountNumber,
    resource: &Resource,
    listening: bool,
) -> Result<(), Error> {
    messaging_trait::listen_as(ctx, agent, now_named(ctx, resource)?, listening).map(drop)
}

/// The same, once it has landed there.
pub(crate) async fn listens(
    ctx: &Ctx,
    agent: AccountNumber,
    resource: &Resource,
) -> Result<(), Error> {
    let listen = messaging_trait::Op::Listen {
        resource: now_named(ctx, resource)?,
        listening: true,
    };
    wait_as(ctx, agent, &listen).await.map(drop)
}

pub(crate) fn notice(
    ctx: &QueryCtx,
    at: &Address,
    message_id: String,
    notice: Notice,
) -> Result<Post, Error> {
    Ok(Post {
        at: now_at(ctx, at)?,
        message_id,
        said: Said::Notice {
            notice,
            text: None,
            by: None,
        },
        author: None,
    })
}
