//! What crosspond announces at the subscriptions role: that a link's other end is known, so packets go
//! over it from now on, how each packet sent over one goes, and which of them wait because every
//! computer there is away. Each goes in a run of its own in the next block, so nobody who hears of it
//! can undo it.
use ::program::ExecCtx;
use scheduler_contract::run_apart;
use subscriptions_contract::{Announced, Op, Went, seated};

use crate::{AWAY_KIND, LINKED_KIND, LinkId, Linked, MAX_PAGE, NetworkId, Status};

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

fn sent(ctx: &ExecCtx, link: LinkId, seq: u64) -> Option<String> {
    let (over, number) = (link.to_string(), seq.to_string());
    ducklink::path(&ctx.env().program, &["sent", &over, &number])
}

pub(crate) fn moved(ctx: &ExecCtx, link: LinkId, seq: u64, status: &Status) {
    let (went, how) = match status {
        Status::Pending => (Went::Asked, "was sent".to_owned()),
        Status::Done(Ok(_)) => (Went::Ended, "was answered".to_owned()),
        Status::Done(Err(refusal)) => (
            Went::Ended,
            format!("was refused by its program there: {}", refusal.sentence),
        ),
        Status::Refused { reason } => (Went::Errored, format!("never ran there: {reason}")),
        Status::Closed => (
            Went::Errored,
            "has no answer: the link closed before one came".to_owned(),
        ),
    };
    let Some(subscriptions) = seated(ctx.env()) else {
        return;
    };
    let Some(address) = sent(ctx, link, seq) else {
        return;
    };
    let announced = went.at(address, format!("packet {seq} over link {link} {how}"));
    run_apart(ctx, subscriptions, abi::encode(&Op::Announce(announced)));
}

pub(crate) fn away(ctx: &ExecCtx, link: LinkId, waiting: &[u64]) {
    let Some(subscriptions) = seated(ctx.env()) else {
        return;
    };
    for page in waiting.chunks(MAX_PAGE as usize) {
        let addresses = page.iter().filter_map(|seq| sent(ctx, link, *seq));
        let announced = Announced {
            addresses: addresses.collect(),
            kind: AWAY_KIND.to_owned(),
            by: None,
            text: format!("link {link} waits: every computer of the other network is away"),
            settles: false,
            asks: false,
            closed: false,
            related: Vec::new(),
            event: Vec::new(),
        };
        run_apart(
            ctx,
            subscriptions.clone(),
            abi::encode(&Op::Announce(announced)),
        );
    }
}
