//! What forge-sync hears through the `subscriber` trait: that a link it asked or was asked over
//! closed, so what waits on that network ends, and that its role shut to a network, so what that one
//! may copy is forgotten.
use ::program::{Error, ExecCtx};
use crosspond_contract::lets::{LET_KIND, let_use};
use subscriber_trait::Announcement;

use crate::program::ForgeSync;
use crate::rules;

impl subscriber_trait::Subscriber for ForgeSync {
    fn heard(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
        match activity.kind.as_str() {
            crosspond_trait::CLOSED_KIND => {
                let link = crosspond_trait::closed(&activity.event)?;
                hears_no_more(ctx, activity.addresses);
                rules::closed(ctx, link)
            }
            LET_KIND => {
                let told = let_use(&activity.event)?;
                let is_shut = told.role == rules::PORT && told.by.is_none();
                if !is_shut {
                    return Ok(());
                }
                hears_no_more(ctx, activity.addresses);
                rules::forgotten(ctx, told.network)
            }
            _ => Ok(()),
        }
    }
}

fn hears_no_more(ctx: &ExecCtx, addresses: Vec<String>) {
    for address in addresses {
        subscriptions_trait::unsubscribe(ctx, address);
    }
}
