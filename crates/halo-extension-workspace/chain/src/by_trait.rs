//! What workspace does for the other programs of its network: the `workspace` trait, by which one asks
//! a tool of it for an agent, the `pending` trait, by which one that did waits for the answer again or
//! stops the call, and the `placed` trait, by which halo tells it of a computer that takes less of its work.
use std::future::Future;

use ::program::kernel::error_from;
use ::program::{Ctx, Error, QueryCtx, invalid};
use abi::role::halo::MAX_PAGE;
use pending_trait::Pending;
use placed_trait::Placed;
use workspace_trait::{AsAgent, Call, Command, Does};

use crate::{
    Calling, Delivery, Routing, ToolCall, Want, Workspace, expiring, lost, routed, runs_a_command,
    said, tools, withdrawn,
};

impl workspace_trait::Workspace for Workspace {
    fn call(ctx: &Ctx, call: Call) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { routed(&ctx, asked(call)?, expiring).await }
    }

    fn tools(_: &QueryCtx) -> Result<Vec<workspace_trait::Tool>, Error> {
        Ok(tools::all())
    }

    fn does(_: &QueryCtx, tool: String, input: Vec<u8>) -> Result<Does, Error> {
        let read = tools::read(&tool, &input)?;
        tools::offered(&read)?;
        Ok(tools::does(&tool, &read))
    }

    fn command(ctx: &QueryCtx, call: u64) -> Result<Option<Command>, Error> {
        let Some(row) = halo_queue::row(ctx, call)? else {
            return Ok(None);
        };
        let calling: Calling = abi::decode(&row.ask).map_err(error_from)?;
        let command = Command {
            agent: calling.agent,
            node: row.node,
            asked_by: row.requester,
        };
        Ok(runs_a_command(&calling.call.tool).then_some(command))
    }

    fn acting(_: &QueryCtx, op: Vec<u8>, as_agent: AsAgent) -> Result<Option<Vec<u8>>, Error> {
        let routing = abi::decode(&op).ok().and_then(Routing::of);
        Ok(routing.map(|routing| abi::encode(&routing.acting(Some(as_agent)).op())))
    }

    fn said(_: &QueryCtx, op: Vec<u8>, output: Vec<u8>) -> Result<Option<String>, Error> {
        Ok(said::said(&op, &output).map(|said| said.to_string()))
    }
}

fn asked(call: Call) -> Result<Routing, Error> {
    let Call {
        tool,
        input,
        labels,
        node,
        delivery,
        as_agent,
        longest: _,
    } = call;
    let tool = tools::read(&tool, &input)?;
    let routing = Routing {
        node,
        want: Want { labels },
        call: ToolCall { tool, every: None },
        delivery,
        wait: None,
        carry: None,
        reads: None,
    };
    Ok(routing.acting(as_agent))
}

impl Pending for Workspace {
    fn named(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        under(ctx.clone(), name, answered_whole(&op))
    }

    fn sent_on(
        ctx: &Ctx,
        name: Vec<u8>,
        op: Vec<u8>,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let alone = answered_whole(&op).map(|whole| whole.acting(None));
        under(ctx.clone(), name, alone)
    }

    fn names(_: &QueryCtx, op: &[u8]) -> Result<bool, Error> {
        Ok(answered_whole(op).is_some())
    }

    fn rejoin(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
        halo_queue::rejoin(ctx, &delivery).map(drop)
    }

    fn withdraw(
        ctx: &Ctx,
        delivery: Delivery,
    ) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { withdrawn(&ctx, delivery).await }
    }
}

impl Placed for Workspace {
    fn takes_less(ctx: &Ctx, node: Vec<u8>) -> impl Future<Output = Result<(), Error>> + 'static {
        let ctx = ctx.clone();
        async move { lost(&ctx, node, u64::from(MAX_PAGE)).await }
    }
}

async fn under(ctx: Ctx, name: Vec<u8>, whole: Option<Routing>) -> Result<(), Error> {
    let Some(whole) = whole else {
        return Err(invalid(
            "a name is given to a tool call that is answered whole",
        ));
    };
    let delivery = Delivery::Named { name };
    routed(&ctx, Routing { delivery, ..whole }, expiring).await
}

fn answered_whole(op: &[u8]) -> Option<Routing> {
    let routing = Routing::of(abi::decode(op).ok()?)?;
    routing.delivery.whole().then_some(routing)
}
