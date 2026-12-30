//! What the other programs of the network do through the `subscriptions` trait: announce, and ask to
//! be told, which a subscription by trait then is through the `subscriber` trait.
use ::program::implements::Called;
use ::program::within::{Sealed, Within};
use ::program::{Error, ExecCtx, ProgramId, QueryCtx};
use abi::open::Open;
use subscriptions_trait::{Announced, Hears, Newest, PageRows, Place};

use crate::program::Subscriptions;
use crate::{AccountNumber, Announcement, PageRequest, rules};

type Subscriber = subscriber_trait::Op;

impl subscriptions_trait::Subscriptions for Subscriptions {
    fn announce(
        ctx: &ExecCtx,
        announced: Announced,
        readers: Option<Vec<AccountNumber>>,
    ) -> Result<(), Error> {
        rules::announce(ctx, announced, readers)
    }

    fn subscribe(ctx: &ExecCtx, at: Place, hears: Hears) -> Result<(), Error> {
        match at {
            Place::Address(address) => rules::subscribe(ctx, &address, by_the_trait(), hears),
            Place::Role { role, tail } => rules::subscribe_to_role(ctx, role, &tail, hears),
        }
    }

    fn unsubscribe(ctx: &ExecCtx, at: Place) -> Result<(), Error> {
        match at {
            Place::Address(address) => rules::unsubscribe(ctx, &address),
            Place::Role { role, tail } => rules::unsubscribe_from_role(ctx, role, &tail),
        }
    }

    fn is_heard(ctx: &QueryCtx, address: String, by: Option<ProgramId>) -> Result<bool, Error> {
        let Some(program) = by else {
            let first = rules::subscribers(ctx, &address, &PageRequest::first(1))?;
            return Ok(!first.items.is_empty());
        };
        rules::hears(ctx, &address, &program)
    }

    fn newest(ctx: &QueryCtx, page: PageRequest) -> Result<PageRows<Open<Newest>>, Error> {
        rules::newest(ctx, &page).map(PageRows::from)
    }
}

/// What a subscription by the trait keeps where an op of the subscriber's own would stand.
pub(crate) fn by_the_trait() -> Vec<u8> {
    Sealed::of::<Subscriber>(&()).bytes()
}

/// The op that hands an activity to a subscriber, as it subscribed.
pub(crate) fn handing(deliver: &[u8], activity: &Announcement) -> Vec<u8> {
    let by_trait = Called::read(deliver).is_some_and(|called| called.of == Subscriber::NAME);
    match by_trait {
        true => Sealed::of::<Subscriber>(&Subscriber::Heard(activity.clone())).bytes(),
        false => [deliver, &::program::abi::encode(activity)].concat(),
    }
}
