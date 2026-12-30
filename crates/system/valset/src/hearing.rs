//! What valset hears from identity: that somebody may have come to vote for a validator, by a key, by an
//! account handed to them or by one that acts again. They are asked for what is open then, however they came
//! to it.
use ::program::within::Sealed;
use ::program::{AccountNumber, Error, ExecCtx, invalid};
use identity_role::{
    HANDED_OVER_KIND, HandedOver, KEY_CAME_KIND, KeyCame, Standing, StandingMoved,
    USER_CREATED_KIND, UserCreated,
};
use scheduler_role::run_apart;
use subscriber_trait::{Announcement, Subscriber};
use subscriptions_trait::{Hears, Op as Subscriptions, Place, seated};

use crate::program::Valset;
use crate::rules::validators;
use crate::voters::votes_by;

impl Subscriber for Valset {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        let Some(account) = may_vote_now(&activity)? else {
            return Ok(());
        };
        if votes_by(ctx, &validators(ctx)?, account)? {
            crate::notices::tell_apart(ctx);
        }
        Ok(())
    }
}

/// Has the subscriptions role hand over what identity announces, in a run of its own: what refuses there
/// costs no vote.
pub(crate) fn hear_identity(ctx: &ExecCtx) {
    let Some(subscriptions) = seated(ctx) else {
        return;
    };
    let identity = Place::Role {
        role: abi::role::IDENTITY.to_owned(),
        tail: Vec::new(),
    };
    let subscribe = Subscriptions::Subscribe {
        at: identity,
        hears: Hears::WhatAnyoneMayRead,
    };
    let subscribe = Sealed::of::<Subscriptions>(&subscribe).bytes();
    run_apart(ctx, subscriptions, subscribe);
}

fn may_vote_now(activity: &Announcement) -> Result<Option<AccountNumber>, Error> {
    let event = activity.event.as_slice();
    let kind = activity.kind.as_str();
    let account = match kind {
        KEY_CAME_KIND => abi::decode(event).map(|KeyCame { account }| account),
        USER_CREATED_KIND => abi::decode(event).map(|UserCreated { account }| account),
        HANDED_OVER_KIND => abi::decode(event).map(|HandedOver { account, .. }| account),
        _ if kind == Standing::Active.kind() => {
            abi::decode(event).map(|StandingMoved { account, .. }| account)
        }
        _ => return Ok(None),
    };
    let unread = |_| {
        invalid(format!(
            "a {kind} activity carries the event the identity role gives it"
        ))
    };
    account.map(Some).map_err(unread)
}
