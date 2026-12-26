//! What an op an agent sent has set for one account alone, said in the answer to that op: one that
//! sets something of whoever sends it was sent for a person and set the agent's own, and where it has
//! an account listen, whom a message that tags nobody goes to there.
use ::program::{AccountNumber, Error, Principal, QueryCtx};
use conversations_contract::{Op as Said, Query, Reply, Resource};
use identity_contract::Op as Identity;
use ownership_contract::Op as Ownership;
use store::PageRequest;

use crate::tools::Write;

/// Read off the writes of a call before they are sent.
#[derive(Default)]
pub(crate) struct SetFor {
    its_senders: Option<&'static str>,
    now_heard: Option<Resource>,
}

impl SetFor {
    pub(crate) fn of(ctx: &QueryCtx, writes: &[Write]) -> SetFor {
        let mut set = SetFor::default();
        for Write {
            target, payload, ..
        } in writes
        {
            set.its_senders = set
                .its_senders
                .or_else(|| its_senders(ctx, target, payload));
            set.now_heard = set.now_heard.or_else(|| now_heard(target, payload));
        }
        set
    }

    pub(crate) fn said(
        self,
        ctx: &QueryCtx,
        thread: u64,
        agent: AccountNumber,
    ) -> Result<Vec<(&'static str, Option<String>)>, Error> {
        let sent_by = match self.its_senders {
            Some(what) => sent_by(ctx, thread, agent, what)?,
            None => None,
        };
        let heard_by = self.now_heard.and_then(|place| heard_by(ctx, place));
        Ok(vec![("sent_by", sent_by), ("heard_by", heard_by)])
    }
}

// An op of these names no account: what it sets is its sender's.
fn its_senders(ctx: &QueryCtx, program: &str, payload: &[u8]) -> Option<&'static str> {
    let env = ctx.env();
    let fills = |role: &str| env.role(role).is_ok_and(|filled| **filled == *program);
    if fills(abi::role::IDENTITY) {
        let op = abi::decode(payload).ok()?;
        return matches!(op, Identity::Block { .. }).then_some("whom an account blocks");
    }
    if fills(abi::role::OWNERSHIP) {
        let op = abi::decode(payload).ok()?;
        let default = "the policy an account's new things start on";
        return matches!(op, Ownership::SetDefault { .. }).then_some(default);
    }
    match program {
        conversations_contract::PROGRAM => match abi::decode(payload).ok()? {
            Said::Listen { .. } | Said::SetNotices { .. } | Said::Watch { .. } => {
                Some("what an account hears")
            }
            Said::Save { .. } => Some("what an account saves"),
            _ => None,
        },
        chat_contract::PROGRAM => match abi::decode(payload).ok()? {
            chat_contract::Op::Join { .. } => Some("an account's seat in a room"),
            _ => None,
        },
        _ => None,
    }
}

// said while a person who asked for something still waits: an agent asked to do a thing for someone
// did it as itself and told them it was theirs
fn sent_by(
    ctx: &QueryCtx,
    thread: u64,
    agent: AccountNumber,
    what: &str,
) -> Result<Option<String>, Error> {
    let waiting = crate::owed::to_people(ctx, thread)?;
    let Some((person, _)) = waiting.last() else {
        return Ok(None);
    };
    let person = crate::agents::name_of(ctx, &Principal::Account(*person));
    let asked = match ctx.env().role(abi::role::APPROVALS) {
        Ok(approvals) => format!(", as a request in {approvals}"),
        Err(_) => String::new(),
    };
    Ok(Some(format!(
        "you, account {agent}, not {person}, who asked: {what} is set for whoever sends the op, so this set yours and nobody else's. Where they meant themselves or another agent, take yours back and ask whoever it is for to sign the op{asked}"
    )))
}

fn now_heard(program: &str, payload: &[u8]) -> Option<Resource> {
    if program != conversations_contract::PROGRAM {
        return None;
    }
    match abi::decode(payload).ok()? {
        Said::Listen {
            resource,
            listening: true,
        }
        | Said::ChooseForMany {
            resource,
            listening: true,
            ..
        } => Some(resource),
        _ => None,
    }
}

fn heard_by(ctx: &QueryCtx, resource: Resource) -> Option<String> {
    let asked = Query::Hearers {
        resource,
        page: PageRequest {
            after: None,
            limit: None,
        },
    };
    let Ok(Reply::Hearers(page)) = crate::place_names::ask(ctx, &asked) else {
        return None;
    };
    let listening = page.items.into_iter().filter(|hearer| hearer.listening);
    let agents = listening
        .filter(|hearer| crate::posted::takes_turns(ctx, hearer.account).unwrap_or_default());
    let names: Vec<String> = agents
        .map(|hearer| crate::agents::name_of(ctx, &Principal::Account(hearer.account)))
        .collect();
    (!names.is_empty()).then(|| {
        format!(
            "{}. Those that listen there now, the first first: {}",
            crate::turn::UNTAGGED_IN_A_ROOM,
            names.join(", ")
        )
    })
}
