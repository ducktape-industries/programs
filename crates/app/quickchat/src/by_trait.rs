//! A question put to an agent, by the `questions` trait: a quickchat of the two. And by the `ahead` trait,
//! which ops are their sender's own words.
use ::program::implements::Called;
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use ahead_trait::Ahead;
use messaging_trait::Block;
use questions_trait::{Opened, Questions, Talk};

use crate::program::Quickchat;
use crate::{Op, QUICKCHAT, QuickchatId, rules};

fn opened(ctx: &QueryCtx, quickchat: QuickchatId) -> Opened {
    Opened {
        at: crate::resource(ctx.env().program.as_str(), quickchat),
        path: vec![quickchat.to_string()],
    }
}

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use questions_trait::Op as Asked;
    let op = match Called::opened::<Asked, Asked>(op)? {
        Asked::Ask {
            agent,
            message_id,
            blocks,
            talk,
        } => match talk {
            Talk::Own => Op::Ask {
                agent,
                message_id,
                blocks,
            },
            Talk::Aside => Op::AskAside {
                agent,
                message_id,
                blocks,
            },
            Talk::Going => Op::Say {
                agent,
                message_id,
                blocks,
            },
        },
        Asked::Open { agent } => Op::GoOn { agent },
    };
    Some(crate::describe(&op))
}

impl Ahead for Quickchat {
    fn in_person(_: AccountNumber, op: &Op) -> bool {
        rules::says(op)
    }
}

impl Questions for Quickchat {
    fn ask(
        ctx: &ExecCtx,
        agent: AccountNumber,
        message_id: String,
        blocks: Vec<Block>,
        talk: Talk,
    ) -> Result<Opened, Error> {
        ctx.signed_by_an_account()?;
        let asked = match talk {
            Talk::Own => rules::ask(ctx, agent, message_id, blocks),
            Talk::Aside => rules::ask_aside(ctx, agent, message_id, blocks),
            Talk::Going => rules::say(ctx, agent, message_id, blocks),
        };
        asked.map(|quickchat| opened(ctx, quickchat))
    }

    fn open(ctx: &ExecCtx, agent: AccountNumber) -> Result<Opened, Error> {
        ctx.signed_by_an_account()?;
        rules::go_on(ctx, agent, None).map(|going| opened(ctx, going.id))
    }

    fn put(ctx: &QueryCtx, message_id: String) -> Result<Option<Opened>, Error> {
        let Some(said) = messaging_trait::message(ctx, message_id, None)? else {
            return Ok(None);
        };
        let at = said.at.resource;
        let is_ours = (at.program == ctx.env().program.as_str()) & (at.kind == QUICKCHAT);
        let quickchat = is_ours.then(|| at.id.parse().ok()).flatten();
        Ok(quickchat.map(|quickchat| opened(ctx, quickchat)))
    }
}
