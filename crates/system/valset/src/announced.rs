//! What valset announces at the subscriptions role: the web app and the core the validators' vote took
//! up, so whoever waits for either hears of it and need not ask, and that a wait there ends so.
use ::program::ExecCtx;
use scheduler_contract::run_apart;
use store::ends::WaitEnd;
use subscriptions_contract::{Announced, Op};
use valset_contract::Adopted;

const WEB: &str = "web";
const CORE: &str = "core";

pub(crate) fn end(path: &[String]) -> Option<WaitEnd> {
    let [adopted] = path else {
        return None;
    };
    [WEB, CORE]
        .contains(&adopted.as_str())
        .then_some(WaitEnd::Comes)
}

pub(crate) fn announce(ctx: &ExecCtx, adopted: &Adopted) {
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return;
    };
    let (below, text) = match adopted {
        Adopted::Web(_) => (WEB, "the validators' vote put up a web app"),
        Adopted::Core(_) => (CORE, "the validators' vote chose what the nodes run"),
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
