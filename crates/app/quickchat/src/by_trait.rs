//! A question put to an agent, by the `questions` trait: a quickchat of the two. And by the `ahead` trait,
//! which ops are their sender's own words.
use ::program::implements::Called;
use ::program::{AccountNumber, Error, ExecCtx};
use ahead_trait::Ahead;
use messaging_trait::Block;
use questions_trait::{Opened, Questions, Talk};

use crate::program::Quickchat;
use crate::{Op, rules};

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use questions_trait::Op as Asked;
    let Asked::Ask {
        agent,
        message_id,
        blocks,
        talk,
    } = Called::opened::<Asked, Asked>(op)?;
    let op = match talk {
        Talk::Own if blocks.is_empty() => Op::Open { agent },
        Talk::Going if blocks.is_empty() => Op::GoOn { agent },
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
        let quickchat = match talk {
            Talk::Own if blocks.is_empty() => rules::open(ctx, agent)?,
            Talk::Going if blocks.is_empty() => rules::go_on(ctx, agent, None)?.id,
            Talk::Own => rules::ask(ctx, agent, message_id, blocks)?,
            Talk::Aside => rules::ask_aside(ctx, agent, message_id, blocks)?,
            Talk::Going => rules::say(ctx, agent, message_id, blocks)?,
        };
        let at = crate::resource(ctx.env().program.as_str(), quickchat);
        Ok(Opened { at })
    }
}
