//! What an op an agent sent has set for one account alone, said in the answer to that op: one that
//! sets something of whoever sends it was sent for a person and set the agent's own, and where it has
//! an account listen, whom a message that tags nobody goes to there.
use ::program::{AccountNumber, Error, Principal, QueryCtx};
use messaging_trait::{Resource, Which};

use super::deeds::Deeds;

/// Read off what the writes of a call do before they are sent.
#[derive(Default)]
pub(crate) struct SetFor {
    its_senders: Option<String>,
    now_heard: Option<Resource>,
}

impl SetFor {
    pub(crate) fn of(does: &[Deeds]) -> SetFor {
        SetFor {
            its_senders: does.iter().find_map(Deeds::sets).map(str::to_owned),
            now_heard: does.iter().find_map(Deeds::listens).cloned(),
        }
    }

    pub(crate) fn said(
        self,
        ctx: &QueryCtx,
        thread: u64,
        agent: AccountNumber,
    ) -> Result<Vec<(&'static str, Option<String>)>, Error> {
        let sent_by = match self.its_senders {
            Some(what) => sent_by(ctx, thread, agent, &what)?,
            None => None,
        };
        let heard_by = self.now_heard.and_then(|place| heard_by(ctx, place));
        Ok(vec![("sent_by", sent_by), ("heard_by", heard_by)])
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

fn heard_by(ctx: &QueryCtx, resource: Resource) -> Option<String> {
    let listening = crate::messages::hearers(ctx, &resource, Which::Listening).ok()?;
    let agents = listening
        .into_iter()
        .map(|(account, _)| account)
        .filter(|account| crate::posted::takes_turns(ctx, *account).unwrap_or_default());
    let names: Vec<String> = agents
        .map(|account| crate::agents::name_of(ctx, &Principal::Account(account)))
        .collect();
    (!names.is_empty()).then(|| {
        format!(
            "{}. Those that listen there now, the first first: {}",
            crate::turn::UNTAGGED_IN_A_ROOM,
            names.join(", ")
        )
    })
}
