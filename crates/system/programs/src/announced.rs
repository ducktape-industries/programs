//! What programs announces at the subscriptions role: that a scheduled change ended, landed or not,
//! once, at the address of every name it moves (a rename's two), so whoever waits for one is told.
use std::collections::BTreeSet;

use ::program::{AccountNumber, ExecCtx, Reply};
use subscriptions_contract::{Announced, Op, seated};

use crate::{Change, ChangeEnded, ENDED_KIND, Why, address_of};

pub(crate) fn announce(
    ctx: &ExecCtx,
    change: &Change,
    scheduled_by: Option<AccountNumber>,
    ended: &ChangeEnded,
) {
    let Some(subscriptions) = seated(ctx.env()) else {
        return;
    };
    let names: BTreeSet<&str> = std::iter::once(change.program())
        .chain(change.lands())
        .collect();
    let programs = ctx.env().program.clone();
    let addresses: Vec<String> = names
        .into_iter()
        .filter_map(|name| address_of(&programs, name))
        .collect();
    if addresses.is_empty() {
        return;
    }
    let announced = Announced {
        addresses,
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
    ctx.emit(subscriptions, &Op::Announce(announced), Reply::Wanted);
}

fn words(ended: &ChangeEnded) -> String {
    let how = match &ended.unlanded {
        None => "landed".to_owned(),
        Some(Why::Refused(refusal)) => format!("did not land: {}", refusal.sentence),
        Some(Why::Cancelled { .. }) => "was cancelled".to_owned(),
        Some(Why::Overruled) => "was overruled by the validators' vote".to_owned(),
    };
    let ChangeEnded {
        height, program, ..
    } = ended;
    format!("{program}'s change for block {height} {how}")
}
