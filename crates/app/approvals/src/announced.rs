//! What approvals announces at the subscriptions role, at each request's own duck:// path: that it was
//! asked, and that nobody is waited on for it any more. Each goes in a run of its own in the next
//! block, so nobody who hears of it can undo it.
use ::program::ExecCtx;
use scheduler_role::run_apart;
use subscriptions_trait::{Announced, Went, announcement};

use crate::rules::how_it_stands;
use crate::{AccountNumber, Request, State};

fn went(before: Option<&Request>, now: &Request) -> Option<Went> {
    let stood = before.map(|before| &before.state);
    match (stood, &now.state) {
        (None, _) => Some(Went::Asked),
        (Some(State::Open), State::Withdrawn) => Some(Went::Withdrawn),
        (Some(State::Open), State::Closed | State::Decided { .. }) => Some(Went::Ended),
        (Some(_), _) => None,
    }
}

pub(crate) fn moved(ctx: &ExecCtx, before: Option<&Request>, now: &Request, actor: AccountNumber) {
    let Some(went) = went(before, now) else {
        return;
    };
    send(ctx, now.n, went, now, actor);
}

pub(crate) fn ended_at(ctx: &ExecCtx, n: u64, last: &Request) {
    if let Some(answer) = last.answers.last() {
        send(ctx, n, Went::Ended, last, answer.by);
    } else if last.state == State::Withdrawn {
        send(ctx, n, Went::Withdrawn, last, last.asker);
    }
}

fn send(ctx: &ExecCtx, n: u64, went: Went, now: &Request, actor: AccountNumber) {
    let Some(address) = ducklink::path(&ctx.env().program, &[&n.to_string()]) else {
        return;
    };
    let announced = Announced {
        by: Some(actor),
        ..went.at(address, how_it_stands(now))
    };
    if let Some((subscriptions, announce)) = announcement(ctx, announced) {
        run_apart(ctx, subscriptions, announce);
    }
}
