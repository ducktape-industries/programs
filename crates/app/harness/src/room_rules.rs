//! A room's rules, as the program it is a resource of answers them (the text itself, or a files
//! path whose file holds them), told to a conversation ahead of the first message it hears from the room, and again once they
//! change or a summary may have left them out. Nothing enforces them: the agent reads them.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, code};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::Address;

use crate::state::RULES_TOLD;
use crate::turns::continue_turn;
use crate::{Body, HarnessNotice, RoomRules, ThreadRow};

// what a conversation was last told of a room's rules: the meta's text, or the file its path named
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Told {
    Text(String),
    File { path: String, file: BlobId },
}

/// None outside where the room is gone, or its program was built with no answer to it.
fn ruled(ctx: &QueryCtx, channel: &str) -> Result<Option<Option<Told>>, Error> {
    let resource = crate::timelines::address_of(channel)?.resource;
    let Some(access) = crate::messages::access(ctx, &resource)?.flatten() else {
        return Ok(None);
    };
    let rules = access.rules.as_deref().map(str::trim);
    let rules = rules.filter(|rules| !rules.is_empty());
    Ok(Some(rules.map(|rules| told(ctx, rules)).transpose()?))
}

fn name(ctx: &QueryCtx, channel: &str) -> Result<String, Error> {
    let at = Address::of(crate::timelines::address_of(channel)?.resource);
    let label = crate::messages::described(ctx, &at)?.and_then(|described| described.label);
    Ok(label.map_or_else(|| channel.to_owned(), |label| label.title))
}

// the file a room's rules are in, if a file holds them
pub(crate) fn file(ctx: &QueryCtx, channel: &str) -> Result<Option<String>, Error> {
    Ok(match ruled(ctx, channel)?.flatten() {
        Some(Told::File { path, .. }) => Some(path),
        Some(Told::Text(_)) | None => None,
    })
}

// what a conversation is told of a room's rules, and whether that is all the file named holds: one
// that did not read, or changed since harness took it, is told again with the next message
struct Words {
    rules: RoomRules,
    read: bool,
}

fn words(ctx: &QueryCtx, told: &Told) -> Result<Words, Error> {
    let (path, text, read) = match told {
        Told::Text(text) => (None, text.clone(), true),
        Told::File { path, file } => {
            let (text, read) = match crate::copies::read(ctx, path, None) {
                Ok((_, bytes)) => {
                    let is_of_it = crate::copies::has(ctx, path, *file)?;
                    (String::from_utf8_lossy(&bytes).into_owned(), is_of_it)
                }
                Err(error) => {
                    let why = crate::calls::refusal(&error);
                    (format!("({path} does not read: {why})"), false)
                }
            };
            (Some(path.clone()), text, read)
        }
    };
    let rules = RoomRules { path, text };
    Ok(Words { rules, read })
}

pub(crate) fn tell(ctx: &ExecCtx, thread: &mut ThreadRow, channel: &str) -> Result<(), Error> {
    let Some(now) = ruled(ctx, channel)? else {
        return Ok(());
    };
    let key = (thread.id, channel.to_owned());
    if RULES_TOLD.get(ctx, &key)? == now {
        return Ok(());
    }
    let words = now.as_ref().map(|told| words(ctx, told)).transpose()?;
    let read = words.as_ref().is_none_or(|words| words.read);
    let notice = HarnessNotice::Rules {
        channel: channel.to_owned(),
        name: name(ctx, channel)?,
        rules: words.map(|words| words.rules),
    };
    match now.filter(|_| read) {
        Some(told) => RULES_TOLD.put(ctx, &key, &told),
        None => RULES_TOLD.remove(ctx, &key),
    }
    continue_turn(ctx, thread, Body::Harness { notice }, Vec::new())?;
    Ok(())
}

fn told(ctx: &QueryCtx, rules: &str) -> Result<Told, Error> {
    let text = || Told::Text(rules.to_owned());
    if !rules.starts_with('/') {
        return Ok(text());
    }
    let entry = match files_trait::stat(ctx, rules, None) {
        Ok(entry) => entry,
        Err(refused) if refused.code == code::INVALID_INPUT => return Ok(text()),
        Err(refused) => return Err(refused),
    };
    Ok(match entry.map(|entry| entry.node) {
        Some(files_trait::Node::File { file, .. }) => Told::File {
            path: rules.to_owned(),
            file,
        },
        Some(files_trait::Node::Dir { .. } | files_trait::Node::Symlink { .. }) | None => text(),
    })
}

pub(crate) fn forget(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    for (key, _) in RULES_TOLD.scan(ctx, RULES_TOLD.prefix_of(&thread))? {
        RULES_TOLD.remove(ctx, &key);
    }
    Ok(())
}
