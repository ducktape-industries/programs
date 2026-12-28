//! What identity announces at the subscriptions role, at the account's own address: that a person's
//! account was made, that an account was suspended, acts again or was revoked, and that another
//! account manages one. Each goes in a run of its own in the next block, so whoever hears of it
//! neither stops nor undoes it.
use ::program::{Error, ExecCtx};
use scheduler_contract::run_apart;
use subscriptions_contract::{Announced, Op, seated};

use crate::finding::called;
use crate::rules::{shown, standing};
use crate::{
    Account, AccountNumber, HANDED_OVER_KIND, HandedOver, Standing, StandingMoved,
    USER_CREATED_KIND, UserCreated,
};

pub(crate) fn user_created(ctx: &ExecCtx, account: &Account) {
    let number = account.number;
    let said = Said {
        kind: USER_CREATED_KIND,
        by: None,
        text: format!("{} joined the network", account.card.name),
        event: abi::encode(&UserCreated { account: number }),
    };
    announce(ctx, number, said);
}

/// Does what may stop accounts or let them act again, and announces each whose own standing it moved.
/// The accounts one of them manages stop and come back with it, and are not announced one by one: that
/// would make stopping an account cost what all it manages do.
pub(crate) fn telling_who_stops(
    ctx: &ExecCtx,
    accounts: Vec<AccountNumber>,
    act: impl FnOnce() -> Result<(), Error>,
) -> Result<(), Error> {
    let stood = accounts
        .into_iter()
        .map(|number| Ok((number, standing(ctx, number)?)))
        .collect::<Result<std::collections::BTreeMap<_, _>, Error>>()?;
    act()?;
    for (number, before) in stood {
        let now = standing(ctx, number)?;
        if let Some(now) = now.filter(|_| now != before) {
            standing_moved(ctx, number, now)?;
        }
    }
    Ok(())
}

fn standing_moved(ctx: &ExecCtx, number: AccountNumber, now: Standing) -> Result<(), Error> {
    let name = shown(ctx, number)?.map(|account| called(ctx, &account));
    let name = name.transpose()?.unwrap_or_default();
    let text = match now {
        Standing::Active => format!("{name} acts again"),
        Standing::Suspended => format!("{name} was suspended"),
        Standing::Revoked => format!("{name} was revoked"),
    };
    let moved = StandingMoved {
        account: number,
        now,
    };
    let said = Said {
        kind: now.kind(),
        by: ctx.sender_account().ok(),
        text,
        event: abi::encode(&moved),
    };
    announce(ctx, number, said);
    Ok(())
}

/// Whoever listens above an account, to hear that it stops, listens above another from here on.
pub(crate) fn handed_over(
    ctx: &ExecCtx,
    account: &Account,
    manager: &Account,
) -> Result<(), Error> {
    let (number, name) = (account.number, called(ctx, account)?);
    let moved = HandedOver {
        account: number,
        manager: manager.number,
    };
    let said = Said {
        kind: HANDED_OVER_KIND,
        by: ctx.sender_account().ok(),
        text: match moved.manager == number {
            true => format!("{name} manages itself now"),
            false => format!("{} manages {name} now", called(ctx, manager)?),
        },
        event: abi::encode(&moved),
    };
    announce(ctx, number, said);
    Ok(())
}

struct Said {
    kind: &'static str,
    by: Option<AccountNumber>,
    text: String,
    event: Vec<u8>,
}

fn announce(ctx: &ExecCtx, number: AccountNumber, said: Said) {
    let Some(subscriptions) = seated(ctx.env()) else {
        return;
    };
    let address = ducklink::path(&ctx.env().program, &[&number.to_string()]);
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: said.kind.to_owned(),
        by: said.by,
        text: said.text,
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: said.event,
    };
    run_apart(ctx, subscriptions, abi::encode(&Op::Announce(announced)));
}
