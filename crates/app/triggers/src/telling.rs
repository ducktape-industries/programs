//! How triggers are announced: at its own address that one was set or ended, and at the address of a time
//! it was met that something crossed it and how that was over. Each goes out in a run of its own, so
//! what whoever hears of it spends never undoes what was judged.
use ::program::{AccountNumber, ExecCtx, QueryCtx};
use scheduler_contract::run_apart;
use subscriptions_trait::{Announced, announcement};

use crate::{BACK, CROSSED, ENDED, Firing, Over, SET, Stamp, Trigger, TriggerId, firing_step};

fn address(ctx: &QueryCtx, step: &str) -> Option<String> {
    ducklink::path(&ctx.env().program, &[step])
}

/// The whole link of one time a trigger was met, its network's name and salt included.
pub(crate) fn link(ctx: &QueryCtx, trigger: TriggerId, n: u64) -> Option<String> {
    let address = address(ctx, &firing_step(trigger, n))?;
    let chain = crosspond_trait::this_chain(ctx)?;
    ducklink::on_chain(&chain.authority(), &address)
}

fn announce(ctx: &ExecCtx, step: &str, said: Announced) {
    let Some(address) = address(ctx, step) else {
        return;
    };
    let said = Announced {
        addresses: vec![address],
        ..said
    };
    if let Some((subscriptions, announce)) = announcement(ctx, said) {
        run_apart(ctx, subscriptions, announce);
    }
}

fn of(kind: &str, by: Option<AccountNumber>, text: String) -> Announced {
    Announced {
        addresses: Vec::new(),
        kind: kind.to_owned(),
        by,
        text,
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    }
}

pub(crate) fn set(ctx: &ExecCtx, trigger: &Trigger) {
    let text = format!("Set to tell of: {}", trigger.terms.words);
    let said = Announced {
        event: abi::encode(trigger),
        ..of(SET, Some(trigger.set.by), text)
    };
    announce(ctx, &trigger.id.to_string(), said);
}

pub(crate) fn ended(ctx: &ExecCtx, trigger: &Trigger, at: Stamp) {
    let text = format!("Tells no more of: {}", trigger.terms.words);
    let said = Announced {
        settles: true,
        closed: true,
        event: abi::encode(trigger),
        ..of(ENDED, Some(at.by), text)
    };
    announce(ctx, &trigger.id.to_string(), said);
}

pub(crate) fn crossed(ctx: &ExecCtx, trigger: &Trigger, firing: &Firing) {
    let said = Announced {
        asks: true,
        event: abi::encode(firing),
        ..of(CROSSED, None, trigger.terms.words.clone())
    };
    announce(ctx, &firing_step(firing.trigger, firing.n), said);
}

pub(crate) fn over(ctx: &ExecCtx, trigger: &Trigger, firing: &Firing, how: Over) {
    let words = &trigger.terms.words;
    let (kind, text) = match how {
        Over::Back { .. } => (BACK, format!("Back to how it was: {words}")),
        Over::Ended { .. } => (ENDED, format!("Its trigger ended: {words}")),
    };
    let said = Announced {
        settles: true,
        closed: true,
        event: abi::encode(firing),
        ..of(kind, None, text)
    };
    announce(ctx, &firing_step(firing.trigger, firing.n), said);
}
