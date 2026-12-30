//! What encryption hears: the program at the role `mls` says that an account's own key moved, and each
//! thing that account opens is looked at again. It carries no fact, since each look asks the owner.
use ::program::{Error, ExecCtx, invalid};
use mls_contract::{ACCOUNT_KEY_KIND, AccountKeyMoved, ROLE};
use subscriber_trait::Announcement;
use subscriptions_trait::{Hears, Place, seated};

use crate::owing;

pub(crate) fn hear_mls(ctx: &ExecCtx) -> Result<(), Error> {
    if seated(ctx).is_none() {
        return Ok(());
    }
    let mls = Place::Role {
        role: ROLE.to_owned(),
        tail: Vec::new(),
    };
    subscriptions_trait::subscribe(ctx, mls, Hears::WhatAnyoneMayRead).map(drop)
}

pub(crate) fn heard(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let mls = ctx.env().role(ROLE)?.clone();
    let is_of_mls = match activity.program() {
        Some(program) => ctx.same_program(&program, &mls)?,
        None => false,
    };
    let says_a_key_moved = is_of_mls & (activity.kind == ACCOUNT_KEY_KIND);
    if !says_a_key_moved {
        return Ok(());
    }
    let moved: AccountKeyMoved = abi::decode(&activity.event)
        .map_err(|_| invalid("an account-key activity carries AccountKeyMoved: announce it so"))?;
    owing::look_at_all_of(ctx, moved.account)
}
