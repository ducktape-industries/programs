//! What `mls` hears and says: identity's word that a key is gone wakes it, and it wakes whoever seals to
//! that account. Neither carries a fact anybody rests on, since each asks the owner again.
use ::program::{AccountNumber, Error, ExecCtx, invalid};
use identity_contract::{KEY_GONE_KIND, KeyGone};
use scheduler_contract::run_apart;
use subscriber_trait::Announcement;
use subscriptions_trait::{Announced, Hears, Place, announcement, seated};

use crate::{ACCOUNT_KEY_KIND, AccountKeyMoved, keys};

pub(crate) fn hear_identity(ctx: &ExecCtx) -> Result<(), Error> {
    if seated(ctx).is_none() {
        return Ok(());
    }
    let identity = Place::Role {
        role: abi::role::IDENTITY.to_owned(),
        tail: Vec::new(),
    };
    subscriptions_trait::subscribe(ctx, identity, Hears::WhatAnyoneMayRead).map(drop)
}

pub(crate) fn heard(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let is_identitys = match activity.program() {
        Some(program) => ctx.same_program(&program, &identity)?,
        None => false,
    };
    let says_a_key_is_gone = is_identitys && activity.kind == KEY_GONE_KIND;
    if !says_a_key_is_gone {
        return Ok(());
    }
    let gone: KeyGone =
        abi::decode(&activity.event).map_err(|_| invalid("a key-gone activity carries KeyGone"))?;
    match keys::newest(ctx, gone.account)? {
        Some(_) => account_key_moved(ctx, gone.account),
        None => Ok(()),
    }
}

/// Announced in the next block, in a run of its own, so that whoever hears it undoes nothing here.
pub(crate) fn account_key_moved(ctx: &ExecCtx, account: AccountNumber) -> Result<(), Error> {
    let live = keys::newest(ctx, account)?.filter(|newest| newest.is_live);
    let moved = AccountKeyMoved {
        account,
        version: live.map(|newest| newest.version),
        left: keys::highest_left(ctx, account)?,
    };
    let text = match moved.version {
        Some(version) => format!("Account {account} is sealed to version {version} of its key"),
        None => format!("Account {account} has no key until a device of it makes the next"),
    };
    let address = ducklink::path(&ctx.env().program, &[&account.to_string()]);
    let announced = Announced {
        addresses: address.into_iter().collect(),
        kind: ACCOUNT_KEY_KIND.to_owned(),
        by: ctx.sender_account().ok(),
        text,
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&moved),
    };
    if let Some((subscriptions, announce)) = announcement(ctx, announced) {
        run_apart(ctx, subscriptions, announce);
    }
    Ok(())
}
