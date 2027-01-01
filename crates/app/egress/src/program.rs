//! The program: every op and every query, each handed to its rule.
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::role::halo::Capability;

use crate::rules::{
    answer, assign, assigned, end_stream, endpoint, events, expire, lost, open_web, register,
    request, request_row, sender, servers, service, services, serving, set_endpoint, set_servers,
    unregister, withdraw,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Egress;

impl Program for Egress {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = crate::tools::ENDS;
    const OWNS: &'static [::program::owns::Owns] = &[egress_contract::state::SERVICES
        .owned(sentence::in_each!(crate::sentences::external_services))];
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Egress: egress_trait, pending_trait, placed_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const LANDS_AFTER: &'static [&'static str] = &["halo"];
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            ::program::abi::role::SCHEDULER,
            ::program::abi::role::OWNERSHIP,
        ],
        halo: Some(Halo {
            grants: &[Capability::Submit],
            targets: &[],
            optional: &[Capability::Http],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Web access",
        says: "Talks to websites and other services for apps and agents.",
        works_for: WorksFor::Named,
    });

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        open_web(ctx);
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }

    fn tools() -> Tools {
        Tools::of::<crate::tools::Ops, Query>()
    }

    fn access(ctx: &QueryCtx, op: &Op) -> Result<Vec<::program::Need>, Error> {
        crate::rules::needs(ctx, op)
    }

    fn resource(ctx: &QueryCtx, key: &str) -> Result<::program::Resource, Error> {
        crate::rules::resource(ctx, key)
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        halo_queue::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Assigned { key, page } => Ok(Reply::Assigned(assigned(ctx, &key, &page)?)),
            Query::Request { id } => Ok(Reply::Request(request_row(ctx, id)?)),
            Query::Service { name } => Ok(Reply::Service(service(ctx, &name)?)),
            Query::Services { page } => Ok(Reply::Services(services(ctx, &page)?)),
            Query::ServingPage {
                service: name,
                page,
            } => Ok(Reply::ServingPage(serving(ctx, &name, &page)?)),
            Query::Sender { id } => Ok(Reply::Sender(sender(ctx, id)?)),
            Query::Endpoint { service: name } => Ok(Reply::Endpoint(endpoint(ctx, &name)?)),
            Query::Servers { service: name } => Ok(Reply::Servers(servers(ctx, &name)?)),
            #[allow(deprecated)]
            Query::Injects { .. } => Ok(Reply::Injects(Vec::new())),
        }
    }
}

impl Awaiting for Egress {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Register { service: name } => register(&ctx, name),
            Op::Assign {
                service: name,
                nodes: keys,
            } => assign(&ctx, name, keys),
            Op::Request {
                request: asked,
                delivery,
                wait,
            } => request(&ctx, asked, delivery, wait).await,
            Op::Answer { id, answer: given } => answer(&ctx, id, given).await,
            Op::Events(given) => events(&ctx, given).await,
            Op::EndStream { id, events, end } => end_stream(&ctx, id, events, end).await,
            Op::Expire { id } => expire(&ctx, id),
            Op::Unregister { service: name } => unregister(&ctx, name),
            Op::Endpoint {
                service: name,
                endpoint: set,
            } => set_endpoint(&ctx, name, set),
            Op::Servers {
                service: name,
                servers: set,
            } => set_servers(&ctx, name, set),
            Op::Rejoin { delivery } => halo_queue::rejoin(&ctx, &delivery).map(drop),
            Op::Withdraw { delivery } => withdraw(&ctx, delivery).await,
            Op::Lost { node, limit } => lost(&ctx, node, limit).await,
            Op::Hear => Ok(()),
            Op::CarryOn => crate::upgrade::carry_on(&ctx),
        }
    }
}
