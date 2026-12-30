//! The program: init keeps the service, owner and setup a network names, if it names any; every op and query goes to `rules.rs`.
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, decoded};
use abi::role::halo::Capability;

use crate::rules::{
    self, OPENERS, Opening, RINGS, SESSIONS, answered, bill, close, decline, expire, lost, manages,
    open, relay, reword_setup, ring, ringing, serve, serving, set_budget, set_opener, set_openers,
    set_setup, spending, spent, write_setup,
};
use crate::{Config, Op, PROGRAM, Query, Reply};

pub struct Speech;

impl Program for Speech {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Speech: notifier_trait, placed_trait, resource_trait, voice_agents_trait
    ));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const LANDS_AFTER: &'static [&'static str] = &["halo"];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            notifications_trait::NAME,
            ::program::abi::role::SCHEDULER,
            ::program::abi::role::OWNERSHIP,
        ],
        halo: Some(Halo {
            grants: &[Capability::Http, Capability::Secrets, Capability::Submit],
            targets: &[],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Voice",
        says: "Starts voice talks between a person and an agent.",
        works_for: WorksFor::Unasked,
    });

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        if !params.is_empty() {
            let config: Config = decoded(PROGRAM, "Config", params)?;
            rules::init(ctx, config)?;
        }
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Session { id } => Reply::Session(SESSIONS.get(ctx, &id)?),
            Query::Ring { id } => Reply::Ring(RINGS.get(ctx, &id)?),
            Query::Ringing { account, page } => Reply::Rings(ringing(ctx, account, &page)?),
            Query::Setup => Reply::Setup(rules::setup(ctx)?),
            Query::Spending => Reply::Spending(spending(ctx)?),
            Query::Spent => Reply::Spent(spent(ctx)?),
            Query::Manages { account } => Reply::Manages(manages(ctx, account)?),
            Query::Openers => Reply::Openers(OPENERS.get(ctx)?),
            Query::Serving { page } => Reply::Serving(serving(ctx, &page)?),
            Query::Pending { node, page } => {
                Reply::Pending(halo_queue::pending(ctx, &node, &page)?)
            }
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    rules::link_label(ctx, path)
                })?)
            }
            Query::Discussable { kind, id } => {
                Reply::Discussable(crate::told::access(ctx, &kind, &id)?.map(Into::into))
            }
            Query::MayPost { kind, id, sender } => {
                Reply::MayPost(crate::told::may_post(ctx, &kind, &id, &sender)?)
            }
            Query::Hearing { kind, id } => {
                let access = crate::told::access(ctx, &kind, &id)?;
                Reply::Hearing(access.and_then(|access| access.hearing))
            }
            Query::Label { kind, id } => Reply::Label(crate::told::label(ctx, &kind, &id)?),
            Query::Words { change } => {
                notifier_trait::for_the_seat(ctx)?;
                Reply::Words(crate::told::words(ctx, &change.0)?.map(Box::new))
            }
        })
    }
}

impl Awaiting for Speech {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Open {
                session,
                room,
                with,
                node,
                offer,
                to,
                answers,
            } => {
                let opening = Opening {
                    session,
                    room,
                    with,
                    node,
                    offer,
                    to,
                    answers,
                };
                open(ctx, opening).await
            }
            Op::Close { session } => close(&ctx, session).await,
            Op::Ring {
                ring: id,
                to,
                room,
                reason,
            } => ring(ctx, id, to, room, reason).await,
            Op::Decline { ring } => decline(&ctx, ring),
            Op::SetSetup { setup } => set_setup(&ctx, setup),
            Op::Expire { ring } => expire(&ctx, ring),
            Op::Bill { session, seconds } => bill(&ctx, session, seconds),
            Op::SetBudget { cents } => set_budget(&ctx, cents),
            Op::SetOpeners { accounts } => set_openers(&ctx, accounts),
            Op::WriteSetup { setup, over } => write_setup(&ctx, setup, over),
            Op::RewordSetup { find, with } => reword_setup(&ctx, &find, &with),
            Op::SetOpener { account, may } => set_opener(&ctx, account, may),
            Op::Serve { node, endpoint } => serve(&ctx, node, endpoint),
            Op::Relay { node, asked } => relay(ctx, node, asked).await,
            Op::Answer { id, answer } => answered(&ctx, id, answer).await,
            Op::Lapse { id } => halo_queue::expire(&ctx, id),
            Op::Lost { node, limit } => lost(&ctx, node, limit).await,
            #[allow(deprecated)]
            Op::Hear => Ok(()),
        }
    }
}
