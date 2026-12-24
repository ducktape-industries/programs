//! What identity announces at the subscriptions role: that a person's account was made, at the
//! account's own address and in a run of its own in the next block, so whoever hears of it neither
//! stops nor undoes it.
use ::program::ExecCtx;
use scheduler_contract::run_apart;
use subscriptions_contract::{Announced, Op, seated};

use crate::{Account, USER_CREATED_KIND, UserCreated};

pub(crate) fn user_created(ctx: &ExecCtx, account: &Account) {
    let Some(subscriptions) = seated(ctx.env()) else {
        return;
    };
    let number = account.number;
    let address = ducklink::path(&ctx.env().program, &[&number.to_string()]);
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: USER_CREATED_KIND.to_owned(),
        by: None,
        text: format!("{} joined the network", account.card.name),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&UserCreated { account: number }),
    };
    run_apart(ctx, subscriptions, abi::encode(&Op::Announce(announced)));
}
