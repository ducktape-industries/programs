//! What programs announces at the subscriptions role: that a change was scheduled, and that one ended,
//! landed or not, each once at the address of every name it moves (a rename's two), and that the vote
//! let an account update what runs, at programs' own; each in a run of its own in the next block, so
//! nobody who hears of it can undo it; and what ends a wait there.
use ::program::{AccountNumber, ExecCtx, is_id};
use scheduler_role::run_apart;
use store::ends::WaitEnd;
use subscriptions_trait::{Announced, announcement};

use crate::{
    Change, ChangeEnded, ENDED_KIND, LET_UPDATE_KIND, Pending, SCHEDULED_KIND, Why, address_of,
    name_in, own_address,
};

pub(crate) fn scheduled(ctx: &ExecCtx, pending: &Pending) {
    let program = pending.change.program();
    let said = Announced {
        addresses: Vec::new(),
        kind: SCHEDULED_KIND.to_owned(),
        by: pending.by,
        text: format!(
            "{program}'s change for block {} was scheduled",
            pending.height
        ),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(pending),
    };
    announce(ctx, &pending.change, said);
}

pub(crate) fn ended(
    ctx: &ExecCtx,
    change: &Change,
    scheduled_by: Option<AccountNumber>,
    ended: &ChangeEnded,
) {
    let said = Announced {
        addresses: Vec::new(),
        kind: ENDED_KIND.to_owned(),
        by: match &ended.unlanded {
            None | Some(Why::Refused(_)) => scheduled_by,
            Some(Why::Cancelled { by }) => *by,
            Some(Why::Overruled) => None,
        },
        text: words(ended),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(ended),
    };
    announce(ctx, change, said);
}

pub(crate) fn let_update(ctx: &ExecCtx, account: AccountNumber) {
    let said = Announced {
        addresses: own_address(&ctx.env().program).into_iter().collect(),
        kind: LET_UPDATE_KIND.to_owned(),
        by: None,
        text: format!("account {account} may update what runs from now on"),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&account),
    };
    say(ctx, said);
}

pub(crate) fn end(path: &[String]) -> Option<WaitEnd> {
    let name = name_in(path).filter(|name| is_id(name));
    name.map(|_| WaitEnd::Comes)
}

fn announce(ctx: &ExecCtx, change: &Change, said: Announced) {
    let programs = &ctx.env().program;
    let names = change.names().into_iter();
    let addresses: Vec<String> = names
        .filter_map(|name| address_of(programs, &name))
        .collect();
    if addresses.is_empty() {
        return;
    }
    say(ctx, Announced { addresses, ..said });
}

fn say(ctx: &ExecCtx, announced: Announced) {
    if let Some((subscriptions, announce)) = announcement(ctx, announced) {
        run_apart(ctx, subscriptions, announce);
    }
}

pub(crate) const OVERRULED: &str = "was overruled by the people who approve changes here";

fn words(ended: &ChangeEnded) -> String {
    let how = match &ended.unlanded {
        None => "landed".to_owned(),
        Some(Why::Refused(refusal)) => format!("did not land: {}", refusal.sentence),
        Some(Why::Cancelled { .. }) => "was cancelled".to_owned(),
        Some(Why::Overruled) => OVERRULED.to_owned(),
    };
    let ChangeEnded {
        height, program, ..
    } = ended;
    format!("{program}'s change for block {height} {how}")
}
