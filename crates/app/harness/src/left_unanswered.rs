//! Which messages of a place an agent left without an answer, said in the answer of a tool that reads
//! the place (a tool file's `unanswered_at`), as the app shows people beside the message. harness runs
//! the tool, so it says this itself: a program it reads the messages from can't ask it meanwhile.
use std::collections::BTreeMap;

use ::program::{Error, Principal, QueryCtx};
use abi::open::Open;
use messaging_trait::{Address, Resource};
use serde_json::{Value, json};
use store::PageRequest;
use tool_answers::Names;

use crate::public_activity::{ActivityState, Mark};
use crate::state::ASKED_IN;
use crate::{failures, model_program, place_names, provider_waits, public_activity};

/// Those at `resource`, or in its `thread` alone.
pub(crate) fn at(
    ctx: &QueryCtx,
    resource: Resource,
    thread: Option<u64>,
) -> Result<Vec<Value>, Error> {
    let here = place_names::resource(ctx, resource)?;
    let place = Address::of(here.clone());
    let marks = public_activity::marks(ctx, &place, &PageRequest::every())?.items;
    let marked: Vec<u64> = marks.iter().map(|mark| mark.conversation).collect();
    let waits = provider_waits::waits(ctx, &marked)?;
    let waits: BTreeMap<u64, String> = (waits.iter().filter_map(Open::read))
        .map(|wait| (wait.conversation, wait.provider))
        .collect();
    let mut left = Vec::new();
    for mark in marks {
        let provider = waits.get(&mark.conversation);
        let Some(state) = stands_still(ctx, &mark, provider.map(String::as_str)) else {
            continue;
        };
        let asked = asked_by(ctx, &mark, &here)?;
        if let Some(asked) = asked.filter(|asked| thread.is_none_or(|read| read == asked.thread)) {
            left.push((mark, asked, state));
        }
    }
    let agents: Vec<Principal> = left
        .iter()
        .map(|(mark, ..)| Principal::Account(mark.agent))
        .collect();
    let names = Names::of(ctx, &agents);
    (left.iter().zip(&agents))
        .map(|((mark, asked, state), agent)| {
            let failed = failures::of_thread(ctx, mark.conversation)?;
            Ok(json!({
                "agent": names.said(agent),
                "conversation": mark.conversation,
                "message": asked.message,
                "state": state,
                "thread": asked.thread,
                "why": failed.map(|failed| failed.text),
            }))
        })
        .collect()
}

fn stands_still(ctx: &QueryCtx, mark: &Mark, provider: Option<&str>) -> Option<String> {
    if mark.state == ActivityState::Held {
        return None;
    }
    if let Some(provider) = provider {
        let provider = model_program::called(ctx, provider);
        return Some(format!("waits for an AI account of {provider} to answer"));
    }
    match mark.state {
        ActivityState::Retrying => Some("its model is asked again after a failure".to_owned()),
        ActivityState::Stopped => Some("stopped".to_owned()),
        _ => None,
    }
}

struct Asked {
    message: u64,
    thread: u64,
}

// The message that asked it last, where that is the one it answers here. An agent asked elsewhere
// since is known here by the thread it answers in alone, which its first message names.
fn asked_by(ctx: &QueryCtx, mark: &Mark, here: &Resource) -> Result<Option<Asked>, Error> {
    let root = mark.place.root();
    let asked = ASKED_IN.get(ctx, &mark.conversation)?;
    let asked = asked
        .filter(|asked| asked.at.resource == *here)
        .map(|asked| Asked {
            message: asked.seq,
            thread: asked.thread.unwrap_or(asked.seq),
        })
        .filter(|asked| root.is_none_or(|root| root == asked.thread));
    Ok(asked.or(root.map(|root| Asked {
        message: root,
        thread: root,
    })))
}
