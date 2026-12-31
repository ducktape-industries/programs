//! How promises are announced: that one was proposed, agreed to or ended at its own address, and at
//! `break/<n>` below it that it broke and how that was over. Each goes out in a run of its own, so
//! what whoever hears of it spends never undoes what was counted.
use ::program::{AccountNumber, ExecCtx, QueryCtx};
use scheduler_role::run_apart;
use subscriptions_trait::{Announced, announcement};

use crate::{
    AGREED, BACK, BREAK, BROKEN, Break, ENDED, Over, PROPOSED, Promise, PromiseId, Stamp, Tally,
    work,
};

pub(crate) fn address(ctx: &QueryCtx, path: &[&str]) -> Option<String> {
    ducklink::path(&ctx.env().program, path)
}

/// The whole link of an address here, its network's name and salt included.
pub(crate) fn link(ctx: &QueryCtx, address: &str) -> Option<String> {
    let chain = crosspond_trait::this_chain(ctx)?;
    ducklink::on_chain(&chain.authority(), address)
}

pub(crate) fn of_a_promise(ctx: &QueryCtx, promise: PromiseId) -> Option<String> {
    address(ctx, &[&promise.to_string()])
}

pub(crate) fn of_a_break(ctx: &QueryCtx, promise: PromiseId, n: u64) -> Option<String> {
    address(ctx, &[&promise.to_string(), BREAK, &n.to_string()])
}

fn announce(ctx: &ExecCtx, address: Option<String>, said: Announced) {
    let Some(address) = address else {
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

pub(crate) fn proposed(ctx: &ExecCtx, promise: &Promise) {
    let text = format!("Proposed to keep: {}", promise.terms.words);
    let said = Announced {
        event: abi::encode(promise),
        ..of(PROPOSED, Some(promise.proposed.by), text)
    };
    announce(ctx, of_a_promise(ctx, promise.id), said);
}

pub(crate) fn agreed(ctx: &ExecCtx, promise: &Promise, at: Stamp) {
    let text = format!("Agreed to keep: {}", promise.terms.words);
    let said = Announced {
        settles: true,
        event: abi::encode(promise),
        ..of(AGREED, Some(at.by), text)
    };
    announce(ctx, of_a_promise(ctx, promise.id), said);
}

pub(crate) fn ended(ctx: &ExecCtx, promise: &Promise, at: Stamp) {
    let said = Announced {
        settles: true,
        closed: true,
        event: abi::encode(promise),
        ..of(ENDED, Some(at.by), kept_no_more(promise))
    };
    announce(ctx, of_a_promise(ctx, promise.id), said);
}

fn kept_no_more(promise: &Promise) -> String {
    let words = &promise.terms.words;
    match promise.agreed {
        Some(_) => format!("Kept no more: {words}"),
        None => format!("Proposed no more: {words}"),
    }
}

pub(crate) fn how_it_stood(tally: &Tally) -> String {
    let Tally { kept, broken, .. } = tally;
    format!("{kept} of the last {}", kept + broken)
}

fn nth(n: u64) -> String {
    let ending = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{ending}")
}

/// Which time it broke and where the times before were worked on, for the brief of its task.
pub(crate) fn which_time(ctx: &QueryCtx, promise: PromiseId, n: u64) -> String {
    if n == 1 {
        return "It broke.".to_owned();
    }
    let mut said = format!("It broke for the {} time.", nth(n));
    let tasks = work::earlier_tasks(ctx, promise, n).unwrap_or_default();
    let mut links = Vec::new();
    for (number, address) in tasks {
        if let Some(link) = link(ctx, &address) {
            links.push(format!("[break {number}]({link})"));
        }
    }
    if !links.is_empty() {
        said.push_str(&format!(" Earlier work: {}.", links.join(", ")));
    }
    said
}

/// What a brief asks about the breaks as a whole, also for those that come while its task is open.
pub(crate) fn what_they_share(n: u64) -> String {
    let fix = "Fix any shared cause. If that is too much to do now, open a separate task for it. Record the fix or link the task here.";
    match n {
        1 | 2 => format!(
            "If it breaks again while this task is open, you read here which time that is. From the third time on, ask first what the breaks have in common. {fix}"
        ),
        _ => format!(
            "What do these breaks have in common? {fix} Ask this again each time it breaks while this task is open."
        ),
    }
}

pub(crate) fn broke(ctx: &ExecCtx, promise: &Promise, broke: &Break) {
    let share = promise.terms.share;
    let again = match broke.n {
        1 => String::new(),
        n => format!("broken for the {} time, ", nth(n)),
    };
    let text = format!(
        "{}: {again}only {} were kept, and {} of {} have to be",
        promise.terms.words,
        how_it_stood(&broke.stood),
        share.kept,
        share.of
    );
    let said = Announced {
        asks: true,
        event: abi::encode(broke),
        ..of(BROKEN, None, text)
    };
    announce(ctx, of_a_break(ctx, promise.id, broke.n), said);
}

pub(crate) fn over(ctx: &ExecCtx, promise: &Promise, broke: &Break) {
    let (kind, text) = match broke.over {
        Some(Over::Ended { .. }) => (ENDED, kept_no_more(promise)),
        Some(Over::Back { .. }) | None => (
            BACK,
            format!(
                "{}: it holds again, {} were kept",
                promise.terms.words,
                how_it_stood(&promise.tally)
            ),
        ),
    };
    let said = Announced {
        settles: true,
        asks: true,
        closed: true,
        event: abi::encode(broke),
        ..of(kind, None, text)
    };
    announce(ctx, of_a_break(ctx, promise.id, broke.n), said);
}
