//! What crosspond announces at the subscriptions role: that a link's other end is known, so packets go
//! over it from now on, once at the link's own address and in a run of its own in the next block, so
//! nobody who hears of it can undo it.
use ::program::ExecCtx;
use scheduler_contract::run_apart;
use subscriptions_contract::{Announced, Op, seated};

use crate::{LINKED_KIND, LinkId, Linked, NetworkId};

pub(crate) fn linked(ctx: &ExecCtx, link: LinkId, network: NetworkId) {
    let Some(subscriptions) = seated(ctx.env()) else {
        return;
    };
    let address = ducklink::path(&ctx.env().program, &["link", &link.to_string()]);
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: LINKED_KIND.to_owned(),
        by: None,
        text: format!("link {link} is confirmed: packets go over it both ways"),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&Linked { link, network }),
    };
    run_apart(ctx, subscriptions, abi::encode(&Op::Announce(announced)));
}
