//! The conversation of one person and one agent, encrypted. What is said there stands
//! under the key that the program in the role `encryption` has the person's devices make for it, the
//! agent's answers too, so it is text whose parts they alone open (`sealed_words`). The agent may also
//! post there in the clear, from work that hears none of it, and that stands in the same line.
use ::program::{
    AccountNumber, Error, ExecCtx, Principal, QueryCtx, invalid, unauthorized, wrong_state,
};
use conversations_contract::{EncryptedWords, PostedFile};
use encryption_role::{chain, in_thing};
use mls_groups::{Asked, Registry};
use sealed_posts_trait::{EncryptedWord, Kept};
use store::Map;

use crate::names::Names;
use crate::state::{MESSAGE_IDS, MESSAGES, RootKey, Seq};
use crate::{Block, MsgRow, Resource};

pub const AGENT_WORDS: Map<(RootKey, Seq), String> = Map::new("agent-words/");
/// The newest message from before each such conversation was encrypted.
pub const ENCRYPTED: Map<RootKey, Seq> = Map::new("agent-talk/");

pub(crate) struct Pair {
    pub(crate) person: AccountNumber,
    pub(crate) agent: AccountNumber,
}

pub(crate) struct Post {
    pub(crate) message_id: String,
    pub(crate) words: String,
    pub(crate) files: Vec<PostedFile>,
    pub(crate) in_timeline: bool,
}

fn pair(ctx: &QueryCtx, peers: &[AccountNumber]) -> Result<Option<Pair>, Error> {
    let [one, other] = *peers else {
        return Ok(None);
    };
    if [one, other].into_iter().any(crate::is_foreign) {
        return Ok(None);
    }
    let people = (Asked::holds_keys(ctx, one)?, Asked::holds_keys(ctx, other)?);
    Ok(match people {
        (true, false) => Some(Pair {
            person: one,
            agent: other,
        }),
        (false, true) => Some(Pair {
            person: other,
            agent: one,
        }),
        (true, true) | (false, false) => None,
    })
}

pub(crate) fn pair_at(ctx: &QueryCtx, root_key: &str) -> Result<Option<Pair>, Error> {
    match crate::opened::peers(ctx, root_key)? {
        Some(peers) => pair(ctx, &peers),
        None => Ok(None),
    }
}

fn talk(ctx: &QueryCtx, root_key: &str) -> Result<Pair, Error> {
    pair_at(ctx, root_key)?.ok_or_else(|| {
        invalid(format!(
            "{root_key} is no direct conversation of one person and one agent of this network: an encrypted post elsewhere is PostAccountMls"
        ))
    })
}

pub(crate) fn is_encrypted(ctx: &QueryCtx, root_key: &str) -> bool {
    ENCRYPTED.has(ctx, &root_key.to_owned())
}

/// Whether `sender` is the agent of the encrypted conversation `root_key` is, which alone writes there in
/// the clear.
pub(crate) fn is_its_agent(
    ctx: &QueryCtx,
    root_key: &str,
    sender: &Principal,
) -> Result<bool, Error> {
    let pair = pair_at(ctx, root_key)?.filter(|_| is_encrypted(ctx, root_key));
    Ok(pair.is_some_and(|pair| *sender == Principal::Account(pair.agent)))
}

/// The conversation as the network names it now, which is how its key is found.
fn thing(ctx: &QueryCtx, root_key: &str) -> Result<Resource, Error> {
    let mut thing = Resource::of_key(root_key)
        .ok_or_else(|| invalid(format!("{root_key} names no resource")))?;
    Names::current(ctx).resource(&mut thing)?;
    Ok(thing)
}

fn may_stand(ctx: &QueryCtx, root_key: &str, name: &str, words: &str) -> Result<(), Error> {
    if !sealed_words::is_sealed(words) {
        return Err(invalid(format!(
            "the words are parts of text encrypted by a name like {name}, whose letters are a to z, digits and hyphens, and nothing beside them: nothing is said here in the clear"
        )));
    }
    sealed_words::landing::check(ctx, &thing(ctx, root_key)?, name, words)
}

pub(crate) fn post(
    ctx: &ExecCtx,
    sender: &Principal,
    (root_key, thread): (RootKey, Option<Seq>),
    post: Post,
) -> Result<(), Error> {
    let Pair { person, agent } = talk(ctx, &root_key)?;
    let is_its_agent = *sender == Principal::Account(agent);
    if !is_its_agent & (*sender != Principal::Account(person)) {
        return Err(unauthorized(format!(
            "{root_key} is between account {person} and its agent, account {agent}, and nobody else says anything there"
        )));
    }
    let Post {
        message_id,
        words,
        files,
        in_timeline,
    } = post;
    if thread.is_some() | in_timeline {
        return Err(invalid(format!(
            "a person and an agent talk in one line in {root_key}: nothing encrypted is said there in a thread"
        )));
    }
    if is_its_agent {
        if !files.is_empty() {
            return Err(invalid(format!(
                "account {agent} answers in {root_key} in words alone: a file there comes from a device of its person's"
            )));
        }
        return answer(ctx, sender, (&root_key, agent), &message_id, &words);
    }
    may_stand(ctx, &root_key, &format!("{person}/{message_id}"), &words)?;
    crate::sealed_files::may_attach(ctx, &root_key, &files)?;
    let seq = write(ctx, sender, &root_key, &message_id, &words)?;
    begun(ctx, &root_key, seq)?;
    crate::sealed_files::attach(ctx, sender, (root_key, message_id), files)
}

fn begun(ctx: &ExecCtx, root_key: &str, seq: Seq) -> Result<(), Error> {
    if is_encrypted(ctx, root_key) {
        return Ok(());
    }
    ENCRYPTED.put(ctx, &root_key.to_owned(), &seq.saturating_sub(1));
    crate::live::refresh(ctx, root_key)
}

/// The agent's words are encrypted before a message has them, so they go by its number alone.
fn answer(
    ctx: &ExecCtx,
    sender: &Principal,
    (root_key, agent): (&str, AccountNumber),
    message_id: &String,
    words: &String,
) -> Result<(), Error> {
    if !is_encrypted(ctx, root_key) {
        return Err(wrong_state(format!(
            "nothing encrypted was said in {root_key} yet: its person says the first"
        )));
    }
    may_stand(ctx, root_key, &agent.to_string(), words)?;
    write(ctx, sender, root_key, message_id, words).map(|_| ())
}

fn write(
    ctx: &ExecCtx,
    sender: &Principal,
    root_key: &str,
    message_id: &String,
    words: &String,
) -> Result<Seq, Error> {
    let shown = vec![Block::paragraph(crate::SEALED)];
    crate::ops::write_placed(
        ctx,
        sender,
        root_key.to_owned(),
        message_id.clone(),
        shown,
        None,
        false,
    )?;
    let Some(at) = MESSAGE_IDS.get(ctx, message_id)? else {
        return Err(wrong_state(format!("{message_id} was not written")));
    };
    AGENT_WORDS.put(ctx, &at, words);
    Ok(at.1)
}

/// The notice that came with an answer, for a device of the person to open.
pub(crate) fn noted(
    ctx: &QueryCtx,
    at: &(RootKey, Seq),
) -> Result<Option<notifier_trait::Sealed>, Error> {
    let Some(words) = AGENT_WORDS.get(ctx, at)? else {
        return Ok(None);
    };
    let mut parts = sealed_words::parts(&words).into_iter();
    let Some((item, notice)) = parts.find_map(|part| Some((part.item, part.notice??))) else {
        return Ok(None);
    };
    let named = in_thing(&thing(ctx, &at.0)?, &item);
    chain::noted(ctx, &named, notice).map(Some)
}

fn kept(ctx: &QueryCtx, at: &(RootKey, Seq), row: &MsgRow) -> Result<Kept, Error> {
    if row.deleted {
        return Ok(Kept::Deleted);
    }
    Ok(match AGENT_WORDS.get(ctx, at)? {
        Some(words) => Kept::Sealed(words),
        None => Kept::Clear(crate::typed_text(&row.blocks)),
    })
}

/// The most messages one answer holds.
const MOST_WORDS: u32 = 100;

/// What was said after a seq in an encrypted conversation. A line of status told there is nobody's words,
/// and left out.
pub(crate) fn since(
    ctx: &QueryCtx,
    root_key: &str,
    after: u64,
    limit: u32,
) -> Result<Option<EncryptedWords>, Error> {
    let id = root_key.to_owned();
    let Some(since) = ENCRYPTED.get(ctx, &id)? else {
        return Ok(None);
    };
    let most = limit.clamp(1, MOST_WORDS) as usize;
    let mut said = Vec::new();
    let mut from = after.saturating_add(1);
    while said.len() < most {
        let mut range = MESSAGES.prefix_of(&id);
        range.start = MESSAGES.key(&(id.clone(), from));
        let rows = MESSAGES.scan(ctx, range.limit((most - said.len()) as u64))?;
        let Some(((_, newest), _)) = rows.last() else {
            break;
        };
        from = newest.saturating_add(1);
        for (at, stored) in rows {
            let row = stored.row();
            if row.notice().is_some() {
                continue;
            }
            said.push(EncryptedWord {
                seq: row.seq,
                words: kept(ctx, &at, &row)?,
                message_id: row.message_id,
                author: row.author,
            });
        }
    }
    Ok(Some(EncryptedWords { since, said }))
}
