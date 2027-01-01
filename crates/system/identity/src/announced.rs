//! What identity announces at an account's own address: that it was made, handed over, suspended or
//! revoked, that a key came or is gone, and that something that could open what its devices seal left.
//! Each goes in a run of its own in the next block, so whoever hears of it neither stops nor undoes it.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, ProgramId};
use scheduler_role::run_apart;
use subscriptions_trait::{Announced, announcement};

use crate::finding::called;
use crate::rules::{shown, standing};
use crate::{
    Account, AccountNumber, HANDED_OVER_KIND, HandedOver, KEY_CAME_KIND, KEY_GONE_KIND, KeyCame,
    KeyGone, OPENERS_LEFT_KIND, OpenersLeft, Standing, StandingMoved, USER_CREATED_KIND,
    UserCreated,
};

pub(crate) fn user_created(ctx: &ExecCtx, account: &Account) {
    let number = account.number;
    let said = Said {
        kind: USER_CREATED_KIND,
        by: None,
        text: format!("{} joined the workspace", account.card.name),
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
    let name = name_of(ctx, number)?;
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

/// A key left the account that could open what its devices sealed for some programs, named with the
/// newest generation of the device group it could open. One that could open nothing is not announced.
pub(crate) fn openers_left(
    ctx: &ExecCtx,
    number: AccountNumber,
    programs: BTreeMap<ProgramId, u64>,
) -> Result<(), Error> {
    if programs.is_empty() {
        return Ok(());
    }
    let name = name_of(ctx, number)?;
    let left = OpenersLeft {
        account: number,
        height: ctx.env().height,
        programs: programs.into_iter().collect(),
    };
    let said = Said {
        kind: OPENERS_LEFT_KIND,
        by: ctx.sender_account().ok(),
        text: format!("A key that could open what {name}'s devices share left the account"),
        event: abi::encode(&left),
    };
    announce(ctx, number, said);
    Ok(())
}

pub(crate) fn key_came(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    let said = Said {
        kind: KEY_CAME_KIND,
        by: ctx.sender_account().ok(),
        text: format!("A key came to {}", name_of(ctx, number)?),
        event: abi::encode(&KeyCame { account: number }),
    };
    announce(ctx, number, said);
    Ok(())
}

pub(crate) fn key_gone(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    let said = Said {
        kind: KEY_GONE_KIND,
        by: ctx.sender_account().ok(),
        text: format!("A key of {} is gone", name_of(ctx, number)?),
        event: abi::encode(&KeyGone { account: number }),
    };
    announce(ctx, number, said);
    Ok(())
}

fn name_of(ctx: &ExecCtx, number: AccountNumber) -> Result<String, Error> {
    let name = shown(ctx, number)?.map(|account| called(ctx, &account));
    Ok(name.transpose()?.unwrap_or_default())
}

struct Said {
    kind: &'static str,
    by: Option<AccountNumber>,
    text: String,
    event: Vec<u8>,
}

fn announce(ctx: &ExecCtx, number: AccountNumber, said: Said) {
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
    if let Some((subscriptions, announce)) = announcement(ctx, announced) {
        run_apart(ctx, subscriptions, announce);
    }
}
