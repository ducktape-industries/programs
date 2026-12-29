//! A route through a network this one is linked with, named by that network and not by a link to it.
//! Its push is told this network's sending key and answers with the relay it sends through, and that
//! answer is the route. Asked before a link to it is open, it waits for one; asked in vain, it says
//! why until another route is asked for or set.
use abi::open::Open;
use crosspond_trait::{Delivery, Known};
use program::{Ctx, Error, ExecCtx, QueryCtx, not_found, wrong_state};
use push_contract::{Asking, Key, LinkId, NetworkId, RelayAt, RelaySaid, RouteAsked, Routed};
use store::Item;
use subscriber_trait::Announcement;
use subscriptions_trait::{Hears, Place};

use crate::{Op, ROUTED};

pub(crate) const ASKED: Item<RouteAsked> = Item::new("route-asked");

pub(crate) async fn route_through(ctx: &Ctx, network: NetworkId, key: Key) -> Result<(), Error> {
    crate::may_set_route(ctx)?;
    let link = open_link_to(ctx, network)?;
    forget(ctx, link).await?;
    let stands = match link {
        Some(link) => ask(ctx, link, key).await,
        None => {
            hear_of_links(ctx)?;
            Asking::ForALink
        }
    };
    keep(ctx, network, key, stands);
    Ok(())
}

/// What an announcement of the program that keeps the links says to a route that waits for one.
pub(crate) fn heard(ctx: &ExecCtx, activity: &Announcement) -> Result<(), Error> {
    let announcer = activity.program();
    let is_a_link = activity.kind == crosspond_trait::LINKED_KIND;
    if !is_a_link || crosspond_trait::seated(ctx) != announcer {
        return Ok(());
    }
    let Known { link, network } = crosspond_trait::known(&activity.event)?;
    if waiting(ctx)?.is_some_and(|asked| asked.network == network) {
        let asks = Op::AskOver { link };
        ctx.emit(&ctx.env().program, &asks, program::Reply::None);
    }
    Ok(())
}

pub(crate) async fn ask_over(ctx: &Ctx, link: LinkId) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    let Some(RouteAsked { network, key, .. }) = waiting(ctx)? else {
        return Ok(());
    };
    let stands = ask(ctx, link, key).await;
    keep(ctx, network, key, stands);
    Ok(())
}

fn waiting(ctx: &QueryCtx) -> Result<Option<RouteAsked>, Error> {
    let asked = ASKED.get(ctx)?;
    Ok(asked.filter(|asked| asked.stands == Asking::ForALink))
}

pub(crate) async fn relay_said(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
    crosspond_trait::by_the_links_keeper(ctx)?;
    let Delivery { to, seq, result } = delivery;
    let answers = |asked: &RouteAsked| asked.stands == Asking::ForItsAnswer { link: to, seq };
    let Some(RouteAsked { network, key, .. }) = ASKED.get(ctx)?.filter(answers) else {
        return Ok(());
    };
    let was_told = result.is_ok();
    let said = match result {
        Ok(answer) => read(&answer),
        Err(refusal) => Err(refusal.sentence),
    };
    match said {
        Ok(relay) => {
            let link = Some(to);
            let route = Routed { link, key, relay };
            let former = crate::delegation(ctx, Some(&route))?.revoke;
            crate::revoked(ctx, former).await?;
            crate::keep(ctx, Some(&route));
            ASKED.remove(ctx);
        }
        Err(why) => {
            if was_told {
                takes_back(ctx, to, key).await?;
            }
            keep(ctx, network, key, Asking::Ended { why });
        }
    }
    Ok(())
}

/// A network told a key keeps it, whatever it answers. One that said no relay is told the key of the
/// route that goes over the link, or that none does.
async fn takes_back(ctx: &Ctx, link: LinkId, key: Key) -> Result<(), Error> {
    let over_it = ROUTED.get(ctx)?.filter(|route| route.link == Some(link));
    let holds = over_it.map(|route| route.key);
    if holds == Some(key) {
        return Ok(());
    }
    crate::send(ctx, link, holds).await.map(drop)
}

/// Lets go of the route asked for, if one is, as another is set or asked for: a network told the key
/// over a link the next one does not go over is told that it holds no longer.
pub(crate) async fn forget(ctx: &Ctx, next: Option<LinkId>) -> Result<(), Error> {
    let asked = ASKED.get(ctx)?;
    ASKED.remove(ctx);
    let Some(Asking::ForItsAnswer { link, .. }) = asked.map(|asked| asked.stands) else {
        return Ok(());
    };
    let is_still_told = Some(link) == next || Some(link) == crate::former_link(ctx)?;
    match is_still_told {
        true => Ok(()),
        false => crate::revoked(ctx, Some(link)).await.map(drop),
    }
}

/// The relay this network's own sender hands its batches to, as another network reaches it.
pub(crate) fn relay_to_say(ctx: &QueryCtx) -> RelaySaid {
    own_relay(ctx)
        .map(Open::from)
        .map_err(|error| error.message)
}

fn own_relay(ctx: &QueryCtx) -> Result<RelayAt, Error> {
    let own = ROUTED.get(ctx)?.filter(|route| route.link.is_none());
    let Some(Routed { relay, .. }) = own else {
        return Err(not_found(
            "it keeps no sender of its own, so no relay trusts it",
        ));
    };
    let is_a_url = relay.at.contains("://");
    if is_a_url {
        return Ok(relay);
    }
    let base = egress_trait::base(ctx, &relay.at)?;
    let at = base.ok_or_else(|| {
        not_found(format!(
            "it reaches its relay by {}, which has no URL",
            relay.at
        ))
    })?;
    Ok(RelayAt { at, ..relay })
}

fn read(answer: &[u8]) -> Result<RelayAt, String> {
    if answer.is_empty() {
        return Err("its push is older than this one's and does not say its relay".to_owned());
    }
    let said: RelaySaid = abi::decode(answer).map_err(|fault| fault.sentence)?;
    said?
        .read()
        .ok_or_else(|| "it said its relay in a shape this push does not know".to_owned())
}

async fn ask(ctx: &Ctx, link: LinkId, key: Key) -> Asking {
    match told(ctx, link, key).await {
        Ok(seq) => Asking::ForItsAnswer { link, seq },
        Err(error) => Asking::Ended { why: error.message },
    }
}

async fn told(ctx: &Ctx, link: LinkId, key: Key) -> Result<u64, Error> {
    let packet = crosspond_trait::Packet {
        told: Some(answered_by()),
        ..crate::packet(link, Some(key), crate::own_account(ctx)?)
    };
    crosspond_trait::sent(ctx, packet).await
}

fn answered_by() -> Vec<u8> {
    let unknown = Delivery {
        to: 0,
        seq: 0,
        result: Ok(Vec::new()),
    };
    let tail = abi::encode(&unknown).len();
    let whole = abi::encode(&Op::RelaySaid { delivery: unknown });
    whole[..whole.len() - tail].to_vec()
}

fn keep(ctx: &ExecCtx, network: NetworkId, key: Key, stands: Asking) {
    let asked = RouteAsked {
        network,
        key,
        stands,
    };
    ASKED.put(ctx, &asked);
}

fn open_link_to(ctx: &QueryCtx, network: NetworkId) -> Result<Option<LinkId>, Error> {
    for link in crosspond_trait::links_to(ctx, network)? {
        if crate::linked(ctx, link)?.is_some() {
            return Ok(Some(link));
        }
    }
    Ok(None)
}

fn hear_of_links(ctx: &ExecCtx) -> Result<(), Error> {
    if subscriptions_trait::seated(ctx).is_none() {
        return Err(wrong_state(
            "nothing fills the subscriptions role here, so push would never hear that the network is linked: ask again once a link to it is open",
        ));
    }
    let links = Place::at_role::<crosspond_trait::Op>(vec![crosspond_trait::LINK.to_owned()]);
    subscriptions_trait::subscribe(ctx, links, Hears::All).map(drop)
}
