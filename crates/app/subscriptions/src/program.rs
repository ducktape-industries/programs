//! The program: its seeded subscriptions as it is set, every op and query handed to its rule, and
//! each delivery's reply kept by `rules::replied`.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use subscriptions_trait::Hears;

use crate::asks::asks;
use crate::rules::{
    announce, newest, replied, seed, subscribe, subscribers, undelivered, unsubscribe,
};
use crate::state::NAMES;
use crate::{Op, PROGRAM, Query, Reply};

pub struct Subscriptions;

impl Program for Subscriptions {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Subscriptions: subscriptions_trait, figures_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        seed(ctx, params)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Subscribe { address, deliver } => subscribe(ctx, &address, deliver, Hears::All),
            Op::SubscribeToPublic { address, deliver } => {
                subscribe(ctx, &address, deliver, Hears::WhatAnyoneMayRead)
            }
            Op::Unsubscribe { address } => unsubscribe(ctx, &address),
            Op::Announce(announced) => announce(ctx, announced, None),
            Op::AnnounceTo { announced, readers } => announce(ctx, announced, Some(readers)),
        }
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        replied(ctx, id, outcome)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        NAMES.follow(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Subscribers { address, page } => {
                Reply::Subscribers(subscribers(ctx, &address, &page)?)
            }
            Query::Undelivered { subscriber, page } => {
                Reply::Undelivered(undelivered(ctx, &subscriber, &page)?)
            }
            Query::Newest { page } => Reply::Newest(newest(ctx, &page)?),
            Query::Asks { page } => Reply::Asks(asks(ctx, &page)?),
        })
    }
}
