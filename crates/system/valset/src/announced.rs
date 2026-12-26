//! What valset announces at the subscriptions role: the web app and the core the validators' vote took
//! up, and newer rules as they begin, so whoever waits for one hears of it and need not ask, and that
//! a wait there ends so.
use ::program::{Error, ExecCtx};
use scheduler_contract::run_apart;
use store::ends::WaitEnd;
use subscriptions_contract::{Announced, Op};
use valset_contract::Adopted;

use crate::schedule;

const WEB: &str = "web";
const CORE: &str = "core";
const RULES: &str = "rules";

pub(crate) fn end(path: &[String]) -> Option<WaitEnd> {
    let [adopted] = path else {
        return None;
    };
    [WEB, CORE, RULES]
        .contains(&adopted.as_str())
        .then_some(WaitEnd::Comes)
}

/// Has newer rules announced at the block they begin at.
pub(crate) fn once_they_begin(ctx: &ExecCtx, from: u64) -> Result<(), Error> {
    if subscriptions_contract::seated(ctx.env()).is_none() {
        return Ok(());
    }
    schedule::book(ctx, from, &crate::Op::Begun)
}

pub(crate) fn begun(ctx: &ExecCtx) -> Result<(), Error> {
    if let Some(rules) = schedule::in_force(ctx, ctx.env().height)? {
        announce(ctx, &Adopted::Rules(rules));
    }
    Ok(())
}

pub(crate) fn announce(ctx: &ExecCtx, adopted: &Adopted) {
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return;
    };
    let (below, text) = match adopted {
        Adopted::Web(_) => (WEB, "the validators' vote put up a web app"),
        Adopted::Core(_) => (CORE, "the validators' vote chose what the nodes run"),
        Adopted::Rules(_) => (RULES, "newer rules began"),
    };
    let address = ducklink::path(&ctx.env().program, &[below]);
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: "adopted".to_owned(),
        by: None,
        text: text.to_owned(),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(adopted),
    };
    run_apart(ctx, subscriptions, abi::encode(&Op::Announce(announced)));
}
