//! The program: every op and every query, each handed to its rule.
use ::program::requires::{Halo, Requires};
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, invalid};
use abi::role::halo::Capability;

use crate::rules::{
    answer, assign, assigned, coded, end_stream, endpoint, events, expire, hear, lost, open_web,
    register, request, request_row, sender, servers, service, services, serving, set_endpoint,
    set_servers, unregister,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Egress;

impl Program for Egress {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[::program::abi::role::EGRESS];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = crate::tools::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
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

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        open_web(ctx);
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(ctx: &ExecCtx, from: ::program::BlobId) -> Result<(), Error> {
        moves::upgraded(ctx, crate::upgrade::MOVES, from);
        crate::upgrade::carry_on(ctx)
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
            Query::Coded { code, page } => Ok(Reply::Coded(coded(ctx, code, &page)?)),
            Query::Servers { service: name } => Ok(Reply::Servers(servers(ctx, &name)?)),
            Query::Injects { .. } => Ok(Reply::Injects(Vec::new())),
        }
    }
}

impl Awaiting for Egress {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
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
            Op::Migrate { .. } => store::Renamed::migrate(),
            Op::Endpoint {
                service: name,
                endpoint: set,
            } => set_endpoint(&ctx, name, set),
            Op::Servers {
                service: name,
                servers: set,
            } => set_servers(&ctx, name, set),
            Op::RequestInjecting { .. } => Err(invalid(
                "RequestInjecting is retired: no request takes a secret; send Request",
            )),
            Op::Rejoin { delivery } => halo_queue::rejoin(&ctx, &delivery).map(drop),
            Op::Withdraw { delivery } => halo_queue::withdraw_delivering(&ctx, &delivery)
                .await
                .map(drop),
            Op::Lost { node, limit } => lost(&ctx, node, limit).await,
            Op::Hear => hear(&ctx),
            Op::CarryOn => crate::upgrade::carry_on(&ctx),
        }
    }
}
