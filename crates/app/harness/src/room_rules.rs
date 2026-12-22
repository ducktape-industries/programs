//! A chat room's rules (its `rules` meta: the text itself, or a files path whose file holds them),
//! told to a conversation ahead of the first message it hears from the room, and again once they
//! change or a summary may have left them out. Nothing enforces them: the agent reads them.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, code, unexpected_reply};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::state::RULES_TOLD;
use crate::turns::continue_turn;
use crate::{Body, HarnessNotice, RoomRules, ThreadRow};

// what a conversation was last told of a room's rules: the meta's text, or the file its path named
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Told {
    Text(String),
    File { path: String, file: BlobId },
}

pub(crate) fn tell(ctx: &ExecCtx, thread: &mut ThreadRow, channel: &str) -> Result<(), Error> {
    let asked = chat_contract::Query::Channel {
        channel_id: channel.to_owned(),
    };
    let info = match ctx.query(chat_contract::PROGRAM, &asked)? {
        chat_contract::Reply::Channel(info) => info,
        other => return Err(unexpected_reply(chat_contract::PROGRAM, "Channel", &other)),
    };
    let Some(info) = info else {
        return Ok(());
    };
    let rules = info
        .meta
        .get(chat_contract::RULES)
        .map(|rules| rules.trim());
    let now = match rules.filter(|rules| !rules.is_empty()) {
        Some(rules) => Some(told(ctx, rules)?),
        None => None,
    };
    let key = (thread.id, channel.to_owned());
    if RULES_TOLD.get(ctx, &key)? == now {
        return Ok(());
    }
    let rules = match &now {
        Some(Told::Text(text)) => Some(RoomRules {
            path: None,
            text: text.clone(),
        }),
        Some(Told::File { path, .. }) => {
            let (_, bytes) = crate::agents::read(ctx, path, None)?;
            Some(RoomRules {
                path: Some(path.clone()),
                text: String::from_utf8_lossy(&bytes).into_owned(),
            })
        }
        None => None,
    };
    let notice = HarnessNotice::Rules {
        channel: channel.to_owned(),
        name: info.channel.name.clone(),
        rules,
    };
    match &now {
        Some(told) => RULES_TOLD.put(ctx, &key, told),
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
    let asked = files_contract::Query::Stat {
        path: rules.to_owned(),
        at: None,
    };
    let entry = match ctx.query(files_contract::PROGRAM, &asked) {
        Ok(files_contract::Reply::Stat { entry, .. }) => entry,
        Ok(other) => return Err(unexpected_reply(files_contract::PROGRAM, "Stat", &other)),
        Err(refused) if refused.code == code::INVALID_INPUT => return Ok(text()),
        Err(refused) => return Err(refused),
    };
    Ok(match entry.map(|entry| entry.node) {
        Some(files_contract::Node::File { file, .. }) => Told::File {
            path: rules.to_owned(),
            file,
        },
        Some(files_contract::Node::Dir { .. } | files_contract::Node::Symlink { .. }) | None => {
            text()
        }
    })
}

pub(crate) fn forget(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    for (key, _) in RULES_TOLD.scan(ctx, RULES_TOLD.prefix_of(&thread))? {
        RULES_TOLD.remove(ctx, &key);
    }
    Ok(())
}
