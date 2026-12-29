//! The program: one match over every op and one over every query, each handed to its rule; at
//! init it registers its hooks with conversations and turns threads off there.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::discussed::{discussable, hearing, label, may_post, register};
use crate::rules::{ask, ask_aside, link_previews, listed, mine, open, quickchat, retitle, titles};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Quickchat;

impl Program for Quickchat {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[conversations_contract::PROGRAM, harness_contract::PROGRAM],
        roles: &[],
        halo: None,
    };
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        register(ctx);
        Ok(())
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        register(upgrade.ctx());
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Open { agent } => open(ctx, agent).map(|_| ()),
            Op::Retitle { quickchat, title } => retitle(ctx, quickchat, title),
            Op::Ask {
                agent,
                message_id,
                blocks,
            } => ask(ctx, agent, message_id, blocks).map(|_| ()),
            Op::AskAside {
                agent,
                message_id,
                blocks,
            } => ask_aside(ctx, agent, message_id, blocks).map(|_| ()),
            Op::Register => {
                register(ctx);
                Ok(())
            }
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Quickchat { quickchat: id } => Reply::Quickchat(quickchat(ctx, id)?),
            Query::Mine { account, page } => Reply::Quickchats(mine(ctx, account, &page)?),
            Query::Listed {
                account,
                quickchats,
            } => Reply::Listed(listed(ctx, account, &quickchats)?),
            Query::Titles { quickchats } => Reply::Titles(titles(ctx, &quickchats)?),
            Query::Discussable { kind, id } => Reply::Discussable(discussable(ctx, &kind, &id)?),
            Query::MayPost { kind, id, sender } => {
                Reply::MayPost(may_post(ctx, &kind, &id, &sender)?)
            }
            Query::Label { kind, id } => Reply::Label(label(ctx, &kind, &id)?),
            Query::Hearing { kind, id } => Reply::Hearing(hearing(ctx, &kind, &id)?),
            Query::LinkPreviews(ask) => Reply::LinkPreviews(link_previews(ctx, ask)?),
        })
    }
}
