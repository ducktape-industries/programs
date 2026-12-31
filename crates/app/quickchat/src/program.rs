//! The program: one match over every op and one over every query, each handed to its rule.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::discussed::{access, label, may_post};
use crate::rules::{
    ask, ask_aside, go_on, going, link_previews, listed, make_key, mine, name, names, open,
    open_for, quickchat, renew, retitle, say, titles,
};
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
        programs: &[],
        roles: &[messaging_trait::NAME],
        halo: None,
    };
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Quickchat: ahead_trait,
        questions_trait,
        sealed_questions_trait,
        resource_trait,
        written_trait
    ));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        crate::upgrade::upgraded(ctx)
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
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
            Op::Say {
                agent,
                message_id,
                blocks,
            } => say(ctx, agent, message_id, blocks).map(|_| ()),
            Op::GoOn { agent } => go_on(ctx, agent, None).map(|_| ()),
            Op::Renew { quickchat } => renew(ctx, quickchat),
            Op::OpenFor {
                agent,
                message_id,
                is_aside,
            } => open_for(ctx, agent, message_id, is_aside).map(|_| ()),
            Op::MakeKey { quickchat } => make_key(ctx, quickchat),
            Op::Name { quickchat, words } => name(ctx, quickchat, words),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            #[allow(deprecated)]
            Op::Register => Ok(()),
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
            Query::Discussable { kind, id } => {
                Reply::Discussable(access(ctx, &kind, &id)?.map(Into::into))
            }
            Query::MayPost { kind, id, sender } => {
                Reply::MayPost(may_post(ctx, &kind, &id, &sender)?)
            }
            Query::Label { kind, id } => Reply::Label(label(ctx, &kind, &id)?),
            Query::Hearing { kind, id } => {
                let access = access(ctx, &kind, &id)?;
                Reply::Hearing(access.and_then(|access| access.hearing))
            }
            Query::LinkPreviews(ask) => Reply::LinkPreviews(link_previews(ctx, ask)?),
            Query::LinkThings(ask) => {
                Reply::LinkThings(::store::things::answer(ctx, ask, |path| {
                    crate::things::thing(ctx, path)
                })?)
            }
            Query::LinksListed(ask) => Reply::LinksListed(::store::things::listing(ask, |page| {
                crate::things::listed(ctx, &page)
            })?),
            Query::Going { account, agent } => Reply::Going(going(ctx, account, agent)?),
            Query::Names { quickchats, page } => Reply::Names(names(ctx, &quickchats, &page)?),
        })
    }
}
