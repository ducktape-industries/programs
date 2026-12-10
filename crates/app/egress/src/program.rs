//! The program: every op and every query, each handed to its rule.
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::rules::{
    answer, assign, assigned, coded, end_stream, endpoint, events, expire, injects, migrate, node,
    nodes, register, request, request_injecting, request_row, sender, serve, servers, service,
    services, serving, set_endpoint, set_servers, unregister,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Egress;

impl Program for Egress {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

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
        crate::rules::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Assigned { key, page } => Ok(Reply::Assigned(assigned(ctx, &key, &page)?)),
            Query::Node { key } => Ok(Reply::Node(node(ctx, &key)?)),
            Query::Request { id } => Ok(Reply::Request(request_row(ctx, id)?)),
            Query::Nodes { page } => Ok(Reply::Nodes(nodes(ctx, &page)?)),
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
            Query::Injects { id } => Ok(Reply::Injects(injects(ctx, id)?)),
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
            Op::Serve { services: names } => serve(&ctx, names),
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
            Op::Migrate {
                height,
                first,
                last,
            } => migrate(&ctx, height, first, last),
            Op::Endpoint {
                service: name,
                endpoint: set,
            } => set_endpoint(&ctx, name, set),
            Op::Servers {
                service: name,
                servers: set,
            } => set_servers(&ctx, name, set),
            Op::RequestInjecting {
                request: asked,
                delivery,
                wait,
                inject,
            } => request_injecting(&ctx, asked, delivery, wait, inject).await,
        }
    }
}
