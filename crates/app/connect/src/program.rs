//! The program: init opens the door's lane once, then one match over every op and one over every
//! query, each handed to its rule.
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, Reply as Wanted, unexpected_reply,
};
use halo_contract::Class;

use crate::rules::{
    act, approve, disconnect, issue, live, reader, register_client, renew, request, revoke,
};
use crate::state::{CLIENTS, REQUESTS, TABLES};
use crate::{LANE, Op, PROGRAM, Query, Reply, TokenView};

pub struct Connect;

impl Program for Connect {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [::program::schema::Table] = TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        let halo = ctx.env().role(abi::role::HALO)?.clone();
        let asked = halo_contract::Query::Lane {
            name: LANE.to_owned(),
        };
        match ctx.query(halo.clone(), &asked)? {
            halo_contract::Reply::Lane(Some(_)) => Ok(()),
            halo_contract::Reply::Lane(None) => {
                let open = halo_contract::Op::Open {
                    name: LANE.to_owned(),
                    cap: Class::Client,
                };
                ctx.emit(halo, &open, Wanted::None);
                Ok(())
            }
            other => Err(unexpected_reply(&halo, "Lane", &other)),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Client { id } => Ok(Reply::Client(CLIENTS.get(ctx, &id)?)),
            Query::Request { id } => Ok(Reply::Request(REQUESTS.get(ctx, &id)?.map(Box::new))),
            Query::Token { hash } => {
                let asker = ctx.env().signer().unwrap_or_default();
                Ok(Reply::Token(live(ctx, &hash, &asker)?.map(TokenView::of)))
            }
        }
    }
}

impl Awaiting for Connect {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::RegisterClient {
                name,
                redirect_uris,
            } => register_client(&ctx, name, redirect_uris),
            Op::Request(asking) => request(ctx, asking).await,
            Op::Approve { id } => approve(ctx, id).await,
            Op::Issue(issuing) => issue(&ctx, issuing),
            Op::Refresh {
                refresh,
                client,
                access,
                new_refresh,
            } => renew(&ctx, refresh, client, access, new_refresh),
            Op::Act {
                token,
                resource,
                target,
                payload,
            } => act(ctx, token, resource, target, payload).await,
            Op::Disconnect { account } => disconnect(ctx, account).await,
            Op::Revoke { token } => revoke(&ctx, token),
            Op::Reader {
                token,
                resource,
                key,
            } => reader(ctx, token, resource, key).await,
        }
    }
}
