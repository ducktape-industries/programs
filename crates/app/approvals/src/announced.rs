//! What approvals announces at the subscriptions role, at each request's own duck:// path: that it was
//! asked, and that nobody is waited on for it any more. Each goes in a run of its own in the next
//! block, so nobody who hears of it can undo it.
use ::program::ExecCtx;
use scheduler_contract::run_apart;
use subscriptions_contract::{Announced, Op, Went, seated};

use crate::rules::how_it_stands;
use crate::{AccountNumber, Approval, State};

fn went(before: Option<&Approval>, now: &Approval) -> Option<Went> {
    let stood = before.map(|before| &before.state);
    match (stood, &now.state) {
        (None, _) => Some(Went::Asked),
        (Some(State::Open), State::Withdrawn) => Some(Went::Withdrawn),
        (Some(State::Open), State::Closed | State::Decided { .. }) => Some(Went::Ended),
        (Some(_), _) => None,
    }
}

pub(crate) fn moved(
    ctx: &ExecCtx,
    before: Option<&Approval>,
    now: &Approval,
    actor: AccountNumber,
) {
    let Some(went) = went(before, now) else {
        return;
    };
    let Some(subscriptions) = seated(ctx.env()) else {
        return;
    };
    let Some(address) = ducklink::path(&ctx.env().program, &[&now.n.to_string()]) else {
        return;
    };
    let announced = Announced {
        by: Some(actor),
        ..went.at(address, how_it_stands(now))
    };
    run_apart(ctx, subscriptions, abi::encode(&Op::Announce(announced)));
}
