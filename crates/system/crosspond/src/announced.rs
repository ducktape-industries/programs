//! What crosspond announces at the subscriptions role: at a link's own address, that its other end is
//! known, so packets go over it from now on, and that it closed for good; at another network's, that a
//! role opened to it here or shut, however it did; and at each packet's, how it
//! goes, and that it waits because every computer there is away. Each goes in a run of its own in the
//! next block, so nobody who hears of it can undo it.
use ::program::ExecCtx;
use crosspond_contract::lets::{LET_KIND, Let, network_at};
use crosspond_trait::{CLOSED_KIND, Known, LINKED_KIND, announced_at};
use scheduler_role::run_apart;
use subscriptions_trait::{Announced, Went, announcement};

use crate::rules::ends::refused_there;
use crate::{AWAY_KIND, LinkId, MAX_PAGE, NetworkId, OpenedBy, Status};

pub(crate) fn linked(ctx: &ExecCtx, link: LinkId, network: NetworkId) {
    let text = format!("link {link} is confirmed: packets go over it both ways");
    let event = abi::encode(&Known { link, network });
    let address = announced_at(&ctx.env().program, link);
    announce(ctx, address, LINKED_KIND, text, event);
}

pub(crate) fn closed(ctx: &ExecCtx, link: LinkId, name: &str) {
    let text = format!("The link to {name} closed");
    let address = announced_at(&ctx.env().program, link);
    announce(ctx, address, CLOSED_KIND, text, abi::encode(&link));
}

/// A role came to be open to a network, came to be so by another word, or was shut to it.
pub(crate) fn lets(ctx: &ExecCtx, network: NetworkId, role: &str, by: Option<OpenedBy>) {
    let text = match by {
        Some(_) => format!("this workspace lets another use {role}"),
        None => format!("this workspace lets another use {role} no more"),
    };
    let event = abi::encode(&Let {
        network,
        role: role.to_owned(),
        by,
    });
    let address = network_at(&ctx.env().program, &network);
    announce(ctx, address, LET_KIND, text, event);
}

fn announce(ctx: &ExecCtx, address: Option<String>, kind: &str, text: String, event: Vec<u8>) {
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
            text: format!("link {link} waits: every computer of the other workspace is away"),
            settles: false,
            asks: false,
            closed: false,
            related: Vec::new(),
            event: Vec::new(),
        };
        say(ctx, announced);
    }
}
