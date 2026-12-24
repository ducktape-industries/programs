//! The program: every op and query handed to its rule. An op that schedules, cancels or asks egress
//! awaits it; attribution's refusal to hear an end is kept on the wake (`rules::replied`).
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, unauthorized,
};

use crate::rules::{
    announced, cancel, due, fanned, marked, overdue, pod_event, pod_wait, replied, subscribe, wake,
    wake_on, wakes,
};
use crate::state::Kept;
use crate::{Marked, Op, PROGRAM, Query, Reply};

pub struct Wake;

impl Program for Wake {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    const REQUIRES: Requires = Requires {
        programs: &[conversations_contract::PROGRAM],
        roles: &[
            notifications_contract::ROLE,
            ::program::abi::role::SCHEDULER,
            ::program::abi::role::EGRESS,
            subscriptions_contract::ROLE,
        ],
        halo: None,
    };

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(ctx: &ExecCtx, _from: ::program::BlobId) -> Result<(), Error> {
        crate::upgrade::upgraded(ctx)
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        replied(ctx, id, outcome)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Wake { id } => Reply::Wake(wake(ctx, id)?.map(Kept::in_words)),
            Query::Wakes { account, page } => {
                Reply::Wakes(wakes(ctx, account, &page)?.map(Kept::in_words))
            }
            Query::Overdue { blocks, page } => Reply::Overdue(overdue(ctx, blocks, &page)?),
            Query::Marked { id } => Reply::Marked(marked(ctx, id)?),
            Query::Alarm { id } => Reply::Alarm(wake(ctx, id)?.map(Kept::whole)),
            Query::Alarms { account, page } => {
                Reply::Alarms(wakes(ctx, account, &page)?.map(Kept::whole))
            }
        })
    }
}

impl Awaiting for Wake {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let armed_for = |listener, mark| Marked { listener, mark };
        match op {
            Op::WakeOn { event } => wake_on(&ctx, event, armed_for(None, None), None).await,
            Op::Cancel { id } => cancel(&ctx, id).await,
            Op::Due => due(&ctx).await,
            Op::PodWait { id } => pod_wait(&ctx, id),
            Op::PodEvent { id, .. } => pod_event(&ctx, id),
            Op::Forged(_) | Op::Filed(_) | Op::Placed(_) => Err(unauthorized(
                "wake hears forge, files and conversations at the subscriptions role",
            )),
            Op::Fan { firing } => fanned(&ctx, firing),
            Op::WakeListener { listener, event } => {
                wake_on(&ctx, event, armed_for(Some(listener), None), None).await
            }
            Op::WakeSince {
                listener,
                event,
                seen,
            } => wake_on(&ctx, event, armed_for(listener, None), Some(seen)).await,
            Op::WakeMarked {
                listener,
                mark,
                event,
                seen,
            } => wake_on(&ctx, event, armed_for(listener, mark), seen).await,
            Op::Announced(activity) => announced(&ctx, activity),
            Op::Subscribe { limit } => subscribe(&ctx, limit).map(|_| ()),
            Op::CarryOn => crate::upgrade::carry_on(&ctx),
        }
    }
}
