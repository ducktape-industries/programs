//! How feeds is announced: at a feed's address, that entries came and that nobody follows it any more.
//! Each goes out in a run of its own, so what whoever hears of it spends never undoes what was read.
use ::program::{AccountNumber, ExecCtx, QueryCtx};
use scheduler_contract::run_apart;
use subscriptions_trait::{Announced, announcement};

use crate::state::FeedRow;
use crate::{CAME, ENDED, Entry};

const TITLES_TOLD: usize = 5;

pub(crate) fn address(ctx: &QueryCtx, row: &FeedRow) -> Option<String> {
    let steps: Vec<&str> = row.name.split('/').collect();
    ducklink::path(&ctx.env().program, &steps)
}

fn announce(ctx: &ExecCtx, row: &FeedRow, said: Announced) {
    let said = Announced {
        addresses: address(ctx, row).into_iter().collect(),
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
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    }
}

/// Tells what came, and answers the words it was told in.
pub(crate) fn came(ctx: &ExecCtx, row: &FeedRow, entries: &[Entry]) -> String {
    let titles = entries.iter().rev().map(|entry| entry.head.title.as_str());
    let mut told: Vec<&str> = titles.take(TITLES_TOLD).collect();
    if entries.len() > TITLES_TOLD {
        told.push("…");
    }
    let text = match entries {
        [one] => format!("New at {}: {}", row.name, one.head.title),
        _ => format!("{} new at {}: {}", entries.len(), row.name, told.join("; ")),
    };
    announce(ctx, row, of(CAME, None, text.clone()));
    text
}

pub(crate) fn ended(ctx: &ExecCtx, row: &FeedRow, by: AccountNumber) {
    let text = format!("{} is followed no more", row.name);
    let said = Announced {
        closed: true,
        ..of(ENDED, Some(by), text)
    };
    announce(ctx, row, said);
}
