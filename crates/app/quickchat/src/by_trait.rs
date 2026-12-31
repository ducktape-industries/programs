//! A question opens a quickchat (`questions`), or comes as a post in one already open (`written`).
//! The `ahead` trait says which ops are their sender's own words.
use ::program::implements::Called;
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use ahead_trait::Ahead;
use messaging_trait::Block;
use questions_trait::{Opened, Questions, Resource, Talk};

use crate::program::Quickchat;
use crate::{Op, QUICKCHAT, QuickchatId, rules};

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use questions_trait::Op as Asked;
    use sealed_questions_trait::Op as Sealed;
    if let Some(Sealed::Name { at, words }) = Called::opened::<Sealed, Sealed>(op) {
        return Some(crate::describe(&Op::Name {
            quickchat: at.id.parse().ok()?,
            words,
        }));
    }
    let Asked::Ask {
        agent,
        message_id,
        blocks,
        talk,
    } = Called::opened::<Asked, Asked>(op)?;
    let op = match talk {
        Talk::Own if blocks.is_empty() => Op::OpenFor {
            agent,
            message_id,
            is_aside: false,
        },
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

impl written_trait::Hearer for Quickchat {
    fn hears(ctx: &QueryCtx, kind: &str, id: &str) -> Result<bool, Error> {
        if !messaging_trait::asks(ctx)? {
            return Ok(false);
        }
        Ok(crate::discussed::quickchat_of(ctx, kind, id)?.is_some_and(|row| row.title.is_none()))
    }

    fn written(ctx: &ExecCtx, written: written_trait::Written) -> Result<(), Error> {
        rules::written(ctx, written)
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
            Talk::Own if blocks.is_empty() => rules::open_for(ctx, agent, message_id, false)?,
            Talk::Going if blocks.is_empty() => rules::go_on(ctx, agent, None)?.id,
            Talk::Own => rules::ask(ctx, agent, message_id, blocks)?,
            Talk::Aside => rules::ask_aside(ctx, agent, message_id, blocks)?,
            Talk::Going => rules::say(ctx, agent, message_id, blocks)?,
        };
        Ok(stands_at(ctx, quickchat))
    }
}

impl sealed_questions_trait::SealedQuestions for Quickchat {
    fn name(ctx: &ExecCtx, at: Resource, words: String) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        let quickchat = quickchat_of(ctx, &at)
            .ok_or_else(|| invalid(format!("{} is no quickchat of this program's", at.key())))?;
        rules::name(ctx, quickchat, words)
    }

    fn local_title(ctx: &QueryCtx, path: &[String]) -> Result<bool, Error> {
        crate::things::local_title(ctx, path)
    }
}

fn stands_at(ctx: &QueryCtx, quickchat: QuickchatId) -> Opened {
    let at = crate::resource(ctx.env().program.as_str(), quickchat);
    Opened { at }
}

fn quickchat_of(ctx: &QueryCtx, at: &Resource) -> Option<QuickchatId> {
    let is_ours = (at.program == ctx.env().program.as_str()) & (at.kind == QUICKCHAT);
    is_ours.then(|| at.id.parse().ok()).flatten()
}
