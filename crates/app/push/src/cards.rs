//! The cards this network's devices raised, each kept under its device and found by the address of
//! the thing it shows; `MOVED` keeps when that thing last moved on, which is what the sender follows.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{
    AccountNumber, Error, ExecCtx, QueryCtx, Reply as Answered, corrupt, invalid, unauthorized,
    wrong_state,
};
pub use push_contract::cards::*;
use push_contract::{Enrollment, Registration, Sealed};
use store::progress::{Progress, ProgressAsk};
use store::{Map, PageRequest, PageResponse, Set};
use subscriptions_contract::{Announcement, Op as Subscription};

use crate::devices::{Retired, Standing, next_order, registered, signing};
use crate::send::sending;
use crate::{Key, announced_as};

type Raising = (AccountNumber, Vec<u8>, String);

pub(crate) const RAISED: Map<Raising, Raised> = Map::new("cards/");
pub(crate) const AT: Set<(String, AccountNumber, Vec<u8>)> = Set::new("cards-at/");
pub(crate) const MOVED: Map<String, u64> = Map::new("moved/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Raised {
    asks: ProgressAsk,
    registration: Registration,
}

fn canonical(ctx: &QueryCtx, address: &str) -> Result<String, Error> {
    subscriptions_contract::canonical(ctx, address)?
        .ok_or_else(|| invalid(format!("{address} is no address on this network: write it without duck:// and the network, as in @ducktape-industries/task/12")))
}

fn progress(ctx: &QueryCtx, address: &str, asks: &ProgressAsk) -> Result<Option<Progress>, Error> {
    let Some((program, path)) = ducklink::parts(address) else {
        return Ok(None);
    };
    let answer = ctx.query_raw(program, asks.asked(path))?;
    Ok(asks.read(&answer).flatten())
}

fn shown_at(ctx: &QueryCtx, address: &String) -> Result<bool, Error> {
    let first = PageRequest::first(1);
    Ok(!AT.range_of(ctx, address, &first)?.items.is_empty())
}

pub(crate) fn raise(
    ctx: &ExecCtx,
    address: &str,
    asks: ProgressAsk,
    sender: Key,
    sealed: Sealed<Open<Enrollment>>,
) -> Result<(), Error> {
    let (account, key) = signing(ctx)?;
    let address = canonical(ctx, address)?;
    let Some(shown) = progress(ctx, &address, &asks)? else {
        return Err(wrong_state(format!(
            "nothing anyone may read says how far along {address} is, so no card can show it"
        )));
    };
    if shown.over.is_some() {
        return Err(wrong_state(format!(
            "{address} is over, so a card of it would show nothing more"
        )));
    }
    let Some(seat) = subscriptions_contract::seated(ctx.env()) else {
        return Err(wrong_state(
            "a card moves as its program announces, and no program is at the subscriptions role here",
        ));
    };
    let registration = registered(ctx, &key, sender, sealed)?;
    if !shown_at(ctx, &address)? {
        let subscribe = Subscription::Subscribe {
            address: address.clone(),
            deliver: announced_as(),
        };
        ctx.emit(seat, &subscribe, Answered::None);
    }
    MOVED.put(ctx, &address, &registration.order);
    AT.insert(ctx, &(address.clone(), account, key.clone()));
    let raised = Raised { asks, registration };
    RAISED.put(ctx, &(account, key, address), &raised);
    Ok(())
}

pub(crate) fn lower(ctx: &ExecCtx, address: &str) -> Result<(), Error> {
    let (account, key) = signing(ctx)?;
    drop_card(ctx, (account, key, address.to_owned()))
}

fn drop_card(ctx: &ExecCtx, card: Raising) -> Result<(), Error> {
    if !RAISED.has(ctx, &card) {
        return Ok(());
    }
    RAISED.remove(ctx, &card);
    let (account, key, address) = card;
    AT.remove(ctx, &(address.clone(), account, key));
    if shown_at(ctx, &address)? {
        return Ok(());
    }
    MOVED.remove(ctx, &address);
    if let Some(seat) = subscriptions_contract::seated(ctx.env()) {
        ctx.emit(
            seat,
            &Subscription::Unsubscribe { address },
            Answered::Wanted,
        );
    }
    Ok(())
}

pub(crate) fn drop_device(ctx: &ExecCtx, device: &(AccountNumber, Vec<u8>)) -> Result<(), Error> {
    for (card, _) in RAISED.scan(ctx, RAISED.prefix_of(device))? {
        drop_card(ctx, card)?;
    }
    Ok(())
}

pub(crate) fn drop_sealed(
    ctx: &ExecCtx,
    device: &(AccountNumber, Vec<u8>),
    sealed: &[u8; 32],
) -> Result<(), Error> {
    for (card, raised) in RAISED.scan(ctx, RAISED.prefix_of(device))? {
        if ctx.sha256(raised.registration.sealed.as_slice()) == *sealed {
            drop_card(ctx, card)?;
        }
    }
    Ok(())
}

pub(crate) fn dropped(ctx: &ExecCtx, cards: &[Retired]) -> Result<(), Error> {
    sending(ctx)?;
    for card in cards {
        drop_sealed(ctx, &(card.account, card.key.clone()), &card.sealed)?;
    }
    Ok(())
}

pub(crate) fn announced(ctx: &ExecCtx, activity: Announcement) -> Result<(), Error> {
    let from_the_role = match subscriptions_contract::seated(ctx.env()) {
        Some(seat) => ctx.sent_by_program(&seat)?,
        None => false,
    };
    if !from_the_role {
        return Err(unauthorized(
            "the subscriptions role alone hands push an activity",
        ));
    }
    for address in activity.addresses {
        if MOVED.has(ctx, &address) {
            MOVED.put(ctx, &address, &next_order(ctx)?);
        }
    }
    Ok(())
}

fn read(ctx: &QueryCtx, (account, key, address): Raising, raised: Raised) -> Result<Card, Error> {
    let Raised { asks, registration } = raised;
    let stands = match Standing::of(ctx, account)? {
        Some(standing) => standing.holds(ctx, &key, &registration)?,
        None => false,
    };
    Ok(Card {
        account,
        key,
        address,
        asks,
        registration,
        stands,
    })
}

pub(crate) fn cards(
    ctx: &QueryCtx,
    device: &(AccountNumber, Vec<u8>),
    page: &PageRequest,
) -> Result<PageResponse<Open<Card>>, Error> {
    RAISED
        .range_of(ctx, device, page)?
        .try_map(|(card, raised)| read(ctx, card, raised).map(Open::from))
}

pub(crate) fn cards_at(
    ctx: &QueryCtx,
    address: &str,
    page: &PageRequest,
) -> Result<PageResponse<Open<Card>>, Error> {
    let address = canonical(ctx, address)?;
    AT.range_of(ctx, &address, page)?
        .try_map(|(address, account, key)| {
            let card = (account, key, address);
            let raised = RAISED.get(ctx, &card)?.ok_or_else(|| {
                let at = card.2.as_bytes();
                corrupt(AT.prefix(), at, "a card found by its address is not kept")
            })?;
            read(ctx, card, raised).map(Open::from)
        })
}
