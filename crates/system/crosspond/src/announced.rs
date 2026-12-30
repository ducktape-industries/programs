//! What crosspond announces at the subscriptions role: at a link's own address, that its other end is
//! known, so packets go over it from now on, and that it closed for good; and at each packet's, how it
//! goes, and that it waits because every computer there is away. Each goes in a run of its own in the
//! next block, so nobody who hears of it can undo it.
use ::program::ExecCtx;
use crosspond_trait::{CLOSED_KIND, Known, LINKED_KIND, announced_at};
use scheduler_role::run_apart;
use subscriptions_trait::{Announced, Went, announcement};

use crate::rules::ends::refused_there;
use crate::{AWAY_KIND, LinkId, MAX_PAGE, NetworkId, Status};

pub(crate) fn linked(ctx: &ExecCtx, link: LinkId, network: NetworkId) {
    let text = format!("link {link} is confirmed: packets go over it both ways");
    let event = abi::encode(&Known { link, network });
    announce(ctx, link, LINKED_KIND, text, event);
}

pub(crate) fn closed(ctx: &ExecCtx, link: LinkId, name: &str) {
    let text = format!("The link to {name} closed");
    announce(ctx, link, CLOSED_KIND, text, abi::encode(&link));
}

fn announce(ctx: &ExecCtx, link: LinkId, kind: &str, text: String, event: Vec<u8>) {
    let address = announced_at(&ctx.env().program, link);
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: kind.to_owned(),
        by: None,
        text,
        settles: true,
        asks: false,
        closed: kind == CLOSED_KIND,
        related: Vec::new(),
        event,
    };
    say(ctx, announced);
}

fn say(ctx: &ExecCtx, announced: Announced) {
    if let Some((subscriptions, announce)) = announcement(ctx, announced) {
        run_apart(ctx, subscriptions, announce);
    }
}

fn sent(ctx: &ExecCtx, link: LinkId, seq: u64) -> Option<String> {
    let (over, number) = (link.to_string(), seq.to_string());
    ducklink::path(&ctx.env().program, &["sent", &over, &number])
}

pub(crate) fn moved(ctx: &ExecCtx, link: LinkId, name: &str, seq: u64, status: &Status) {
    let (went, how) = match status {
        Status::Pending => (Went::Asked, "was sent".to_owned()),
        Status::Done(Ok(_)) => (Went::Ended, "was answered".to_owned()),
        Status::Done(Err(refusal)) => (
            Went::Ended,
            format!("was answered: {}", refused_there(name, refusal)),
        ),
        Status::Refused { reason } => (Went::Errored, format!("never ran there: {reason}")),
        Status::Closed => (
            Went::Withdrawn,
            "needs no answer any more: the link closed before one came".to_owned(),
        ),
    };
    let Some(address) = sent(ctx, link, seq) else {
        return;
    };
    say(
        ctx,
        went.at(address, format!("packet {seq} over link {link} {how}")),
    );
}

pub(crate) fn away(ctx: &ExecCtx, link: LinkId, waiting: &[u64]) {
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
        say(ctx, announced);
    }
}
